//! De taak van de leiding staat los van de uitzending door het toestel.
use crate::{
    db::Db,
    hub,
    web::{err, Auth},
    App,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use crate::db::punt;
use skirmtak_api::{CotNotice, InDeBuurt, SosTaak, User};
use std::sync::Arc;

fn zichtbaar(u: &User, groepen: &str) -> bool {
    u.sos_leiding()
        && (u.is_admin()
            || serde_json::from_str::<Vec<String>>(groepen)
                .is_ok_and(|g| hub::shares(&g, &hub::effective_groups(&u.groups))))
}

impl Db {
    pub fn sos_ontvang(&self, n: &CotNotice) -> anyhow::Result<()> {
        let Some((soort, cancel)) = &n.emergency else {
            return Ok(());
        };
        if n.private || n.uid.is_empty() {
            return Ok(());
        }
        let tijd = chrono::DateTime::parse_from_rfc3339(&n.time)?.timestamp_micros();
        let stale = chrono::DateTime::parse_from_rfc3339(&n.stale)?.timestamp_micros();
        if !cancel && stale <= chrono::Utc::now().timestamp_micros() {
            return Ok(());
        }
        let mut groepen = hub::effective_groups(&n.groups);
        groepen.sort();
        groepen.dedup();
        let bron = serde_json::to_string(&(&n.uid, &groepen))?;
        let groepen = serde_json::to_string(&groepen)?;
        let naam = n.callsign.as_deref().unwrap_or(&n.uid);
        #[derive(serde::Deserialize)]
        struct Vorige {
            id: i64,
            laatste: i64,
            vervalt: i64,
            annulering: bool,
            soort: String,
            klaar: bool,
        }
        let tx = self.vast();
        let vorige: Option<Vorige> = tx.rij(
            "SELECT record::id(id) AS id, laatste, vervalt, annulering, soort, afgerond != NONE AND afgerond != NULL AS klaar
             FROM sos_taken WHERE bron = $bron ORDER BY id DESC LIMIT 1",
            json!({ "bron": bron }),
        )?;
        if let Some(v) = vorige {
            // Op gelijke tijd wint annulering, ook na herstart.
            if tijd < v.laatste || (tijd == v.laatste && (v.annulering || !cancel)) {
                return Ok(());
            }
            if *cancel || (!v.annulering && !v.klaar && tijd < v.vervalt && v.soort == *soort) {
                return tx.doe(
                    "UPDATE type::record('sos_taken', $id) SET laatste = $t, vervalt = $s, annulering = $c, lat = $lat, lon = $lon, pos = $pos",
                    json!({ "id": v.id, "t": tijd, "s": stale, "c": cancel, "lat": n.lat, "lon": n.lon, "pos": punt(Some(n.lat), Some(n.lon)) }),
                );
            }
        }
        tx.doe(
            "LET $n = fn::volgend('sos_taken');
             CREATE type::record('sos_taken', $n) CONTENT { bron: $bron, groepen: $groepen, naam: $naam, soort: $soort, sinds: $sinds,
                 laatste: $t, vervalt: $s, annulering: $c, bevestigd: NULL, bevestigd_op: NULL, afgerond: NULL, afgerond_op: NULL,
                 uid: $uid, lat: $lat, lon: $lon, pos: $pos };",
            json!({
                "bron": bron, "groepen": groepen, "naam": naam, "soort": soort, "sinds": n.time, "t": tijd, "s": stale, "c": cancel,
                "uid": n.uid, "lat": n.lat, "lon": n.lon, "pos": punt(Some(n.lat), Some(n.lon)),
            }),
        )
    }

    fn open_sos(&self, u: &User) -> anyhow::Result<Vec<SosTaak>> {
        #[derive(serde::Deserialize)]
        struct Rij {
            #[serde(flatten)]
            taak: SosTaak,
            groepen: String,
        }
        let rijen: Vec<Rij> = self.rijen(
            "SELECT record::id(id) AS id, naam, soort, sinds, bevestigd, groepen, uid, lat, lon FROM sos_taken
             WHERE annulering = false AND (afgerond = NONE OR afgerond = NULL) ORDER BY id",
            json!({}),
        )?;
        Ok(rijen.into_iter().filter(|r| zichtbaar(u, &r.groepen)).map(|r| r.taak).collect())
    }

    fn sos_actie(&self, u: &User, id: i64, actie: &str) -> anyhow::Result<bool> {
        #[derive(serde::Deserialize)]
        struct Rij {
            groepen: String,
            bevestigd: Option<String>,
            afgerond: Option<String>,
        }
        {
            let tx = self.vast();
            let Some(Rij { groepen, bevestigd: wie, afgerond: klaar }) = tx.rij(
                "SELECT groepen, bevestigd, afgerond FROM type::record('sos_taken', $id) WHERE annulering = false",
                json!({ "id": id }),
            )?
            else {
                return Ok(false);
            };
            if !zichtbaar(u, &groepen) {
                return Ok(false);
            }
            let actor = &u.username;
            let sql = match actie {
                "bevestig" if wie.is_some() => {
                    return Ok(wie.as_ref() == Some(actor) && klaar.is_none())
                }
                "bevestig" => {
                    "UPDATE type::record('sos_taken', $id) SET bevestigd = $wie, bevestigd_op = $nu"
                }
                "afronden" if klaar.is_some() => return Ok(klaar.as_ref() == Some(actor)),
                "afronden" if wie.is_some() && (wie.as_ref() == Some(actor) || u.is_admin()) => {
                    "UPDATE type::record('sos_taken', $id) SET afgerond = $wie, afgerond_op = $nu"
                }
                _ => return Ok(false),
            };
            tx.doe(sql, json!({ "wie": actor, "id": id, "nu": chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string() }))?;
            Ok(true)
        }
    }
}

impl Db {
    /// Geo: verbonden spelers in de buurt van een (zichtbare, open) SOS, zonder het toestel zelf; hoogstens 6.
    fn sos_dichtbij(&self, u: &User, id: i64) -> anyhow::Result<Option<Vec<InDeBuurt>>> {
        let Some(taak) = self.open_sos(u)?.into_iter().find(|t| t.id == id) else { return Ok(None) };
        let (Some(lat), Some(lon)) = (taak.lat, taak.lon) else { return Ok(Some(vec![])) };
        let mut uit = self.sql(
            "LET $p = { type: 'Point', coordinates: [<float>$lon, <float>$lat] };
             SELECT uid, callsign, username, role, lat, lon, math::round(geo::distance(pos, $p)) AS afstand_m FROM euds
             WHERE connected = true AND uid != $uid AND pos != NONE AND pos != NULL AND geo::distance(pos, $p) <= 5000
             ORDER BY afstand_m LIMIT 6",
            json!({ "lat": lat, "lon": lon, "uid": taak.uid }),
        )?;
        Ok(Some(uit.alle(1)?))
    }
}

/// `GET /api/sos/{id}/dichtbij`: wie is het dichtst bij deze SOS (voor de spelleiding)?
pub async fn dichtbij(State(app): State<Arc<App>>, Auth(u): Auth, Path(id): Path<i64>) -> Response {
    if !u.sos_leiding() {
        return StatusCode::FORBIDDEN.into_response();
    }
    match app.db.sos_dichtbij(&u, id) {
        Ok(Some(v)) => Json(v).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

pub async fn lijst(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    if !u.sos_leiding() {
        return StatusCode::FORBIDDEN.into_response();
    }
    match app.db.open_sos(&u) {
        Ok(v) => Json(v).into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

pub async fn wijzig(
    State(app): State<Arc<App>>,
    Auth(u): Auth,
    Path((id, actie)): Path<(i64, String)>,
) -> Response {
    if !u.sos_leiding() {
        return StatusCode::FORBIDDEN.into_response();
    }
    match app.db.sos_actie(&u, id, &actie) {
        Ok(true) => Json(serde_json::json!({"ok":true})).into_response(),
        Ok(false) => err(StatusCode::CONFLICT, "SOS niet beschikbaar of al gewijzigd"),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cot;

    fn marshal(naam: &str, groep: &str) -> User {
        User {
            username: naam.into(),
            role: "marshal".into(),
            groups: vec![groep.into()],
            active: true,
            created: String::new(),
        }
    }

    fn stuur(db: &Db) -> CotNotice {
        let hub = hub::Hub::new(db.clone(), None, false);
        let xml = cot::emergency("test", "oefening", "911", 52., 5., "", false);
        let groups = vec!["veld".into()];
        hub.publish(hub::Envelope {
            from: None,
            sender: None,
            groups: groups.clone(),
            event: cot::Event::parse(&xml).unwrap(),
            xml: xml.into(),
        });
        hub.snapshot(&groups).pop().unwrap()
    }

    #[test]
    fn herstart_en_herhaling() {
        let dir = tempfile::tempdir().unwrap();
        let pad = dir.path().join("test.db");
        let db = Db::open(&pad).unwrap();
        let a = marshal("a", "veld");
        let mut n = stuur(&db);
        let id = db.open_sos(&a).unwrap()[0].id;
        assert!(!db.sos_actie(&a, id, "afronden").unwrap());
        assert!(db.sos_actie(&a, id, "bevestig").unwrap());
        drop(db);
        let db = Db::open(&pad).unwrap();
        db.sos_ontvang(&n).unwrap();
        n.time = cot::ts(2);
        db.sos_ontvang(&n).unwrap();
        let taken = db.open_sos(&a).unwrap();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].bevestigd.as_deref(), Some("a"));
        assert!(db.sos_actie(&a, id, "bevestig").unwrap());
        assert!(db.sos_actie(&a, id, "afronden").unwrap());
        assert!(db.sos_actie(&a, id, "afronden").unwrap());
        db.sos_ontvang(&n).unwrap();
        assert!(db.open_sos(&a).unwrap().is_empty());
        n.time = cot::ts(4);
        db.sos_ontvang(&n).unwrap();
        assert_ne!(db.open_sos(&a).unwrap()[0].id, id);
        let mut cancel = n.clone();
        cancel.emergency = Some(("".into(), true));
        db.sos_ontvang(&cancel).unwrap();
        db.sos_ontvang(&n).unwrap();
        assert!(db.open_sos(&a).unwrap().is_empty());
    }

    #[test]
    fn dichtstbijzijnde_spelers() {
        let db = Db::memory();
        let n = stuur(&db); // SOS van uid "test-9-1-1" op 52, 5
        let a = marshal("a", "veld");
        let id = db.open_sos(&a).unwrap()[0].id;
        assert_eq!(db.open_sos(&a).unwrap()[0].lat, Some(52.0));
        let eud = |uid: &str, lat: f64, verbonden: bool| skirmtak_api::Eud {
            uid: uid.into(), callsign: Some(uid.into()), username: None, device: None, os: None, platform: None, version: None,
            team: None, role: None, lat: Some(lat), lon: Some(5.0), last_seen: None, connected: verbonden,
        };
        db.upsert_eud(&eud(&n.uid, 52.0, true));
        db.upsert_eud(&eud("ver", 52.01, true));
        db.upsert_eud(&eud("dichtbij", 52.001, true));
        db.upsert_eud(&eud("weg", 52.0005, false));
        db.upsert_eud(&eud("te-ver", 53.0, true));
        let v = db.sos_dichtbij(&a, id).unwrap().unwrap();
        let uids: Vec<_> = v.iter().map(|b| b.uid.as_str()).collect();
        assert_eq!(uids, ["dichtbij", "ver"], "{v:?}");
        assert!((v[0].afstand_m - 111.0).abs() < 2.0, "{}", v[0].afstand_m);
        assert!(db.sos_dichtbij(&marshal("c", "ander"), id).unwrap().is_none(), "andere groep");
    }

    #[test]
    fn afscherming_en_twee_marshals() {
        let db = Db::memory();
        let mut n = stuur(&db);
        n.uid = "prive".into();
        n.private = true;
        db.sos_ontvang(&n).unwrap();
        let a = marshal("a", "veld");
        let b = marshal("b", "veld");
        let taken = db.open_sos(&a).unwrap();
        assert_eq!(taken.len(), 1);
        let id = taken[0].id;
        for u in [
            marshal("c", "ander"),
            User {
                role: "kijker".into(),
                ..a.clone()
            },
            User {
                active: false,
                ..a.clone()
            },
        ] {
            assert!(db.open_sos(&u).unwrap().is_empty());
            assert!(!db.sos_actie(&u, id, "bevestig").unwrap());
        }
        assert!(db.sos_actie(&a, id, "bevestig").unwrap());
        assert!(!db.sos_actie(&b, id, "bevestig").unwrap());
        assert!(!db.sos_actie(&b, id, "afronden").unwrap());
        assert!(db
            .sos_actie(
                &User {
                    role: "admin".into(),
                    ..b
                },
                id,
                "afronden"
            )
            .unwrap());
    }
}

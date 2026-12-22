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
use rusqlite::{params, OptionalExtension};
use skirmtak_api::{CotNotice, SosTaak, User};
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
        self.met(|db| {
            let tx = db.unchecked_transaction()?;
            let vorige = tx.query_row("SELECT id,laatste,vervalt,annulering,soort,afgerond IS NOT NULL FROM sos_taken WHERE bron=? ORDER BY id DESC LIMIT 1",
                [&bron], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,bool>(3)?,r.get::<_,String>(4)?,r.get::<_,bool>(5)?))).optional()?;
            if let Some((id,last,end,weg,kind,klaar)) = vorige {
                // Op gelijke tijd wint annulering, ook na herstart.
                if tijd < last || (tijd == last && (weg || !cancel)) { return Ok(()) }
                if *cancel || (!weg && !klaar && tijd < end && kind == *soort) {
                    tx.execute("UPDATE sos_taken SET laatste=?,vervalt=?,annulering=? WHERE id=?",params![tijd,stale,cancel,id])?;
                    return tx.commit()
                }
            }
            tx.execute("INSERT INTO sos_taken(bron,groepen,naam,soort,sinds,laatste,vervalt,annulering) VALUES(?,?,?,?,?,?,?,?)",
                params![bron,groepen,naam,soort,n.time,tijd,stale,cancel])?;
            tx.commit()
        })
    }

    fn open_sos(&self, u: &User) -> anyhow::Result<Vec<SosTaak>> {
        self.met(|db| {
            let mut q=db.prepare("SELECT id,naam,soort,sinds,bevestigd,groepen FROM sos_taken WHERE annulering=0 AND afgerond IS NULL ORDER BY id")?;
            let mut rows=q.query([])?;
            let mut out=vec![];
            while let Some(r)=rows.next()? {
                if zichtbaar(u,&r.get::<_,String>(5)?) {
                    out.push(SosTaak{id:r.get(0)?,naam:r.get(1)?,soort:r.get(2)?,sinds:r.get(3)?,bevestigd:r.get(4)?});
                }
            }
            Ok(out)
        })
    }

    fn sos_actie(&self, u: &User, id: i64, actie: &str) -> anyhow::Result<bool> {
        self.met(|db| {
            let tx = db.unchecked_transaction()?;
            let Some((groepen, wie, klaar)) = tx
                .query_row(
                    "SELECT groepen,bevestigd,afgerond FROM sos_taken WHERE id=? AND annulering=0",
                    [id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, Option<String>>(2)?,
                        ))
                    },
                )
                .optional()?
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
                    "UPDATE sos_taken SET bevestigd=?,bevestigd_op=CURRENT_TIMESTAMP WHERE id=?"
                }
                "afronden" if klaar.is_some() => return Ok(klaar.as_ref() == Some(actor)),
                "afronden" if wie.is_some() && (wie.as_ref() == Some(actor) || u.is_admin()) => {
                    "UPDATE sos_taken SET afgerond=?,afgerond_op=CURRENT_TIMESTAMP WHERE id=?"
                }
                _ => return Ok(false),
            };
            tx.execute(sql, params![actor, id])?;
            tx.commit()?;
            Ok(true)
        })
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

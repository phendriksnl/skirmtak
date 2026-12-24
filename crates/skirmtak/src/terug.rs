//! Terugkijken: de opgeslagen CoT-geschiedenis van een periode, compact voor de webapp (tijdlijn op de kaart)
//! en als GPX (sporen per speler) voor de nabespreking of Google Earth/Strava/QGIS.
//!
//! De `cot`-tabel bewaart geen groepen, dus alleen beheerders en kijkers mogen terugkijken.

use crate::cot::{esc, Event};
use crate::web::{bad, Admin};
use crate::App;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use skirmtak_api::{TerugDag, TerugRij};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

/// Meer rijen geven we niet in één keer (een hele speldag met 20 spelers is zo'n 50 000).
const MAX_RIJEN: usize = 400_000;

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/terugkijken", get(rijen))
        .route("/api/terugkijken/dagen", get(dagen))
        .route("/api/terugkijken/gpx", get(gpx))
}

#[derive(serde::Deserialize)]
struct Periode {
    van: String,
    tot: String,
    /// alleen deze uid (GPX)
    uid: Option<String>,
}

fn ms(t: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp_millis())
}

/// Dagen met geschiedenis.
pub fn dag_lijst(app: &App) -> Vec<TerugDag> {
    app.db
        .rijen(
            // SurrealDB staat geen geneste aggregaten toe: eerst per dag groeperen, dan samenvatten
            "SELECT dag, berichten, array::min(r) AS van, array::max(r) AS tot, array::len(array::distinct(array::flatten(p))) AS uids
             FROM (SELECT dag, count() AS berichten, array::group(received) AS r, array::group(posuid) AS p
                   FROM (SELECT string::slice(received, 0, 10) AS dag, received,
                           (IF string::starts_with(type, 'a-') THEN [uid] ELSE [] END) AS posuid FROM cot)
                   GROUP BY dag)
             ORDER BY dag DESC",
            json!({}),
        )
        .unwrap_or_default()
}

/// Rijen tussen `van` en `tot` (RFC 3339), oudste eerst. Posities hoogstens één per 2 s per uid.
pub fn lees(app: &App, van: &str, tot: &str, uid: Option<&str>) -> Vec<TerugRij> {
    #[derive(serde::Deserialize)]
    struct R {
        received: String,
        xml: String,
    }
    let ruw: Vec<(String, String)> = app
        .db
        .rijen::<R>(
            "SELECT received, xml, id FROM cot WHERE received >= $van AND received <= $tot AND ($uid = NULL OR uid = $uid) ORDER BY id LIMIT $max",
            json!({ "van": van, "tot": tot, "uid": uid, "max": MAX_RIJEN as i64 }),
        )
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.received, r.xml))
        .collect();
    let mut laatst: HashMap<String, i64> = HashMap::new();
    let mut uit = Vec::with_capacity(ruw.len());
    for (ontvangen, xml) in ruw {
        let Some(t) = ms(&ontvangen) else { continue };
        let Some(e) = Event::parse(&xml) else { continue };
        let ty = e.cot_type.as_str();
        if ty.starts_with("t-x-c-t") || ty.starts_with("t-x-takp") || (ty.starts_with("b-t-f-") && e.chat.is_none()) {
            continue;
        }
        let speler = ty.starts_with("a-") && e.group.is_some();
        if speler && e.chat.is_none() && e.emergency.is_none() {
            if laatst.get(&e.uid).is_some_and(|v| t - v < 2000) {
                continue;
            }
            laatst.insert(e.uid.clone(), t);
        }
        // geldig tot: zelfde duur als in het bericht, gerekend vanaf ontvangst
        let duur = match (ms(&e.time), ms(&e.stale)) {
            (Some(a), Some(b)) if b > a => b - a,
            _ => 300_000,
        };
        uit.push(TerugRij {
            t,
            stale: t + duur,
            uid: e.uid.clone(),
            cot_type: e.cot_type.clone(),
            callsign: e.callsign.clone(),
            team: e.group.as_ref().map(|g| g.0.clone()),
            role: e.group.as_ref().map(|g| g.1.clone()),
            lat: e.lat,
            lon: e.lon,
            course: e.course,
            chat: e.chat.as_ref().map(|c| c.chatroom.clone()),
            chat_sender: e.chat.as_ref().map(|c| c.sender.clone()),
            remarks: e.remarks.clone(),
            emergency: e.emergency.clone(),
            links: e.links.clone(),
        });
    }
    uit
}

async fn dagen(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    let a = app.clone();
    Json(tokio::task::spawn_blocking(move || dag_lijst(&a)).await.unwrap_or_default()).into_response()
}

async fn rijen(State(app): State<Arc<App>>, Admin(_): Admin, Query(p): Query<Periode>) -> Response {
    if ms(&p.van).is_none() || ms(&p.tot).is_none() {
        return bad("van en tot als RFC 3339, bijv. 2026-12-21T09:00:00Z");
    }
    let a = app.clone();
    let v = tokio::task::spawn_blocking(move || lees(&a, &p.van, &p.tot, p.uid.as_deref())).await.unwrap_or_default();
    Json(v).into_response()
}

/// GPX 1.1: één `<trk>` per speler, met tijden.
pub fn naar_gpx(rijen: &[TerugRij], naam: &str) -> String {
    let mut sporen: Vec<(String, String, Vec<&TerugRij>)> = vec![];
    let mut idx: HashMap<&str, usize> = HashMap::new();
    for r in rijen.iter().filter(|r| r.cot_type.starts_with("a-") && r.chat.is_none() && (r.lat != 0.0 || r.lon != 0.0)) {
        let i = *idx.entry(r.uid.as_str()).or_insert_with(|| {
            sporen.push((r.uid.clone(), String::new(), vec![]));
            sporen.len() - 1
        });
        if let Some(cs) = &r.callsign {
            sporen[i].1 = cs.clone();
        }
        sporen[i].2.push(r);
    }
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="skirmtak" xmlns="http://www.topografix.com/GPX/1/1"><metadata><name>{}</name></metadata>
"#,
        esc(naam)
    );
    for (uid, cs, pts) in sporen.iter().filter(|s| s.2.len() > 1) {
        let team = pts.iter().rev().find_map(|p| p.team.clone()).unwrap_or_default();
        s.push_str(&format!("<trk><name>{}</name><desc>{} {}</desc><trkseg>", esc(if cs.is_empty() { uid } else { cs }), esc(uid), esc(&team)));
        for p in pts {
            let tijd = chrono::DateTime::from_timestamp_millis(p.t).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)).unwrap_or_default();
            s.push_str(&format!(r#"<trkpt lat="{:.7}" lon="{:.7}"><time>{tijd}</time></trkpt>"#, p.lat, p.lon));
        }
        s.push_str("</trkseg></trk>\n");
    }
    s.push_str("</gpx>\n");
    s
}

async fn gpx(State(app): State<Arc<App>>, Admin(_): Admin, Query(p): Query<Periode>) -> Response {
    if ms(&p.van).is_none() || ms(&p.tot).is_none() {
        return bad("van en tot als RFC 3339");
    }
    let naam = format!("skirmtak {}", &p.van[..10.min(p.van.len())]);
    let a = app.clone();
    let v = tokio::task::spawn_blocking(move || lees(&a, &p.van, &p.tot, p.uid.as_deref())).await.unwrap_or_default();
    let bestand = format!("skirmtak-{}.gpx", naam.replace(' ', "-").trim_start_matches("skirmtak-"));
    (
        [(header::CONTENT_TYPE, "application/gpx+xml".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{bestand}\""))],
        naar_gpx(&v, &naam),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpx_per_speler() {
        let r = |t: i64, uid: &str, lat: f64| TerugRij {
            t,
            stale: t + 1000,
            uid: uid.into(),
            cot_type: "a-f-G-U-C".into(),
            callsign: Some(uid.to_uppercase()),
            team: Some("Blue".into()),
            lat,
            lon: 5.0,
            ..Default::default()
        };
        let g = naar_gpx(&[r(1_800_000_000_000, "viper", 52.0), r(1_800_000_002_000, "hawk", 52.1), r(1_800_000_004_000, "viper", 52.01)], "test");
        assert!(roxmltree::Document::parse(&g).is_ok());
        assert_eq!(g.matches("<trk>").count(), 1, "hawk heeft maar één punt");
        assert!(g.contains("<name>VIPER</name>") && g.contains("<time>2027-01-15T08:00:00Z</time>"));
    }
}

//! SurrealDB-functies die SQLite niet had, als API voor de webapp en voor koppelingen (Node-RED, wallboards):
//!
//! - `GET /api/live/{tabel}`: **live query** als Server-Sent Events. Elke wijziging in de tabel (aanmaken,
//!   bijwerken, verwijderen) komt direct binnen, zonder te pollen. Alleen tabellen zonder geheimen.
//! - `GET /api/geo/euds?lat=..&lon=..&straal=..`: **geo-query**, apparaten binnen een straal (meter),
//!   dichtstbijzijnde eerst.
//! - `GET /api/graaf` en `GET /api/graaf/{groep}`: **graaf**, groepen met leden en hun apparaten via
//!   `groepen <- lid_van <- users -> bezit -> euds`.
//!
//! Alles vraagt een beheerder- of kijkersaccount (sessiecookie werkt ook voor `EventSource`).

use crate::web::{bad, err, Admin};
use crate::App;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::StreamExt;
use serde_json::json;
use std::convert::Infallible;
use std::sync::Arc;

/// Tabellen die live gevolgd mogen worden (geen wachtwoorden, sessies, tokens of certificaten).
pub const LIVE_TABELLEN: &[&str] = &[
    "euds",
    "sos_taken",
    "checklists",
    "speler_status",
    "blokkades",
    "skirms",
    "skirm_stemmen",
    "skirm_rijders",
    "account_aanvragen",
    "todo_items",
    "files",
    "wallboard_projecten",
];

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/live/{tabel}", get(live))
        .route("/api/geo/euds", get(geo_euds))
        .route("/api/graaf", get(graaf))
        .route("/api/graaf/{groep}", get(graaf_groep))
}

/// Live query starten; de taak stopt zodra de ontvanger weg is (de SDK beëindigt dan de LIVE SELECT).
pub fn volg(db: &crate::db::Db, tabel: &'static str) -> tokio::sync::mpsc::Receiver<serde_json::Value> {
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let sdb = db.surreal();
    db.spawn(async move {
        let stroom = async {
            let mut r = sdb.query(format!("LIVE SELECT * FROM {tabel}")).await?.check()?;
            r.stream::<surrealdb::types::Value>(0)
        }
        .await;
        let mut stroom = match stroom {
            Ok(s) => s,
            Err(e) => {
                let _ = tx.send(json!({ "actie": "fout", "fout": e.to_string() })).await;
                return;
            }
        };
        loop {
            tokio::select! {
                _ = tx.closed() => break,
                n = stroom.next() => match n {
                    Some(Ok(n)) => {
                        let bericht = json!({
                            "actie": format!("{:?}", n.action).to_lowercase(),
                            "tabel": tabel,
                            "data": n.data.into_json_value(),
                        });
                        if tx.send(bericht).await.is_err() {
                            break;
                        }
                    }
                    Some(Err(e)) => {
                        tracing::warn!("live query {tabel}: {e}");
                        break;
                    }
                    None => break,
                },
            }
        }
    });
    rx
}

async fn live(State(app): State<Arc<App>>, Admin(_): Admin, Path(tabel): Path<String>) -> Response {
    let Some(tabel) = LIVE_TABELLEN.iter().find(|t| **t == tabel) else {
        return err(StatusCode::NOT_FOUND, format!("live volgen kan voor: {}", LIVE_TABELLEN.join(", ")));
    };
    let rx = volg(&app.db, tabel);
    let stroom = futures_util::stream::unfold(rx, |mut rx| async move {
        let v = rx.recv().await?;
        Some((Ok::<_, Infallible>(Event::default().event("wijziging").data(v.to_string())), rx))
    });
    Sse::new(stroom).keep_alive(KeepAlive::default()).into_response()
}

#[derive(serde::Deserialize)]
struct Straal {
    lat: f64,
    lon: f64,
    #[serde(default = "standaard_straal")]
    straal: f64,
}

fn standaard_straal() -> f64 {
    500.0
}

async fn geo_euds(State(app): State<Arc<App>>, Admin(_): Admin, Query(q): Query<Straal>) -> Response {
    if !(-90.0..=90.0).contains(&q.lat) || !(-180.0..=180.0).contains(&q.lon) || !(1.0..=100_000.0).contains(&q.straal) {
        return bad("lat/lon buiten bereik of straal niet tussen 1 en 100000 meter");
    }
    match app.db.euds_in_straal(q.lat, q.lon, q.straal) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn graaf(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    match app.db.graaf_overzicht() {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn graaf_groep(State(app): State<Arc<App>>, Admin(_): Admin, Path(groep): Path<String>) -> Response {
    match app.db.graaf_groep(&groep) {
        Ok(serde_json::Value::Null) => err(StatusCode::NOT_FOUND, "onbekende groep"),
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn live_query_meldt_wijzigingen() {
        let db = crate::db::Db::memory();
        let mut rx = volg(&db, "checklists");
        // even wachten tot de LIVE SELECT staat
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let db2 = db.clone();
        tokio::task::spawn_blocking(move || db2.checklist_add("Radio's opladen", "test").unwrap()).await.unwrap();
        let v = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
        assert_eq!(v["actie"], "create", "{v}");
        assert_eq!(v["data"]["tekst"], "Radio's opladen");
    }
}

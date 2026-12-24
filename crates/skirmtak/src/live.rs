//! SurrealDB-functies die SQLite niet had, als API voor de webapp en voor koppelingen (Node-RED, wallboards):
//!
//! - `GET /api/live/{tabel}`: **live query** als Server-Sent Events. Elke wijziging in de tabel (aanmaken,
//!   bijwerken, verwijderen) komt direct binnen, zonder te pollen. Alleen tabellen zonder geheimen.
//! - `GET /api/geo/euds?lat=..&lon=..&straal=..`: **geo-query**, apparaten binnen een straal (meter),
//!   dichtstbijzijnde eerst.
//! - `GET /api/graaf` en `GET /api/graaf/{groep}`: **graaf**, groepen met leden en hun apparaten via
//!   `groepen <- lid_van <- users -> bezit -> euds`.
//!
//! - `GET /api/live/wijzigingen?tabellen=a,b` (WebSocket): alleen **signalen** "tabel X is gewijzigd", zonder inhoud,
//!   samengevoegd per 400 ms. Voor elke ingelogde gebruiker: de webapp haalt daarna zelf op via de gewone API (met
//!   de gewone rechten), in plaats van te pollen.
//!
//! De rest vraagt een beheerder- of kijkersaccount (sessiecookie werkt ook voor `EventSource`).

use crate::web::{bad, err, Admin, Auth};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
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
        .route("/api/live/wijzigingen", get(wijzigingen))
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
struct Tabellen {
    #[serde(default)]
    tabellen: String,
}

async fn wijzigingen(State(app): State<Arc<App>>, Auth(_): Auth, Query(q): Query<Tabellen>, ws: WebSocketUpgrade) -> Response {
    let tabellen: Vec<&'static str> =
        q.tabellen.split(',').filter_map(|t| LIVE_TABELLEN.iter().copied().find(|l| *l == t.trim())).collect();
    if tabellen.is_empty() {
        return bad(format!("tabellen: een of meer van {}", LIVE_TABELLEN.join(", ")));
    }
    ws.on_upgrade(move |s| signalen(app, s, tabellen))
}

/// Live queries per tabel samenvoegen tot korte signalen `{"tabel": "...", "acties": n}`.
async fn signalen(app: Arc<App>, mut s: WebSocket, tabellen: Vec<&'static str>) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<&'static str>(512);
    let mut taken = vec![];
    for t in tabellen {
        let mut l = volg(&app.db, t);
        let tx = tx.clone();
        taken.push(tokio::spawn(async move {
            while let Some(v) = l.recv().await {
                if v["actie"] == "fout" || tx.send(t).await.is_err() {
                    break;
                }
            }
        }));
    }
    drop(tx);
    let mut wachtend: std::collections::BTreeMap<&'static str, u32> = Default::default();
    let mut tik = tokio::time::interval(std::time::Duration::from_millis(400));
    let mut ping = tokio::time::interval(std::time::Duration::from_secs(25));
    loop {
        tokio::select! {
            t = rx.recv() => match t {
                Some(t) => *wachtend.entry(t).or_default() += 1,
                None => break,
            },
            _ = tik.tick() => {
                for (t, n) in std::mem::take(&mut wachtend) {
                    if s.send(Message::Text(json!({ "tabel": t, "acties": n }).to_string().into())).await.is_err() {
                        break;
                    }
                }
            }
            _ = ping.tick() => {
                if s.send(Message::Ping(Default::default())).await.is_err() {
                    break;
                }
            }
            m = s.recv() => match m {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            },
        }
    }
    for t in taken {
        t.abort();
    }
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
    match app.db.graaf_alles() {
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

    /// Hele keten: echte HTTP-server, WebSocket met `?token=`, een wijziging komt binnen als signaal (zonder inhoud).
    #[tokio::test(flavor = "multi_thread")]
    async fn signalen_via_websocket() {
        use futures_util::StreamExt;
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = skirmtak_api::Config { data_dir: dir.path().to_path_buf(), ..Default::default() };
        cfg.mumble.enabled = false;
        let db = crate::db::Db::memory();
        db.add_user("speler", "geheim123", "user", &["Blauw".into()]).unwrap();
        let token = db.new_session("speler", 1);
        let app = crate::make_app(cfg, dir.path().join("skirmtak.toml"), db.clone(), false).unwrap();
        let luister = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adres = luister.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(luister, crate::web::router(app)).await.unwrap() });
        let fout = tokio_tungstenite::client_async(format!("ws://{adres}/api/live/wijzigingen?tabellen=users&token={token}"), tokio::net::TcpStream::connect(adres).await.unwrap()).await;
        assert!(fout.is_err(), "users mag niet (geheimen)");
        let (mut ws, _) = tokio_tungstenite::client_async(
            format!("ws://{adres}/api/live/wijzigingen?tabellen=checklists,sos_taken&token={token}"),
            tokio::net::TcpStream::connect(adres).await.unwrap(),
        )
        .await
        .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let db2 = db.clone();
        tokio::task::spawn_blocking(move || {
            db2.checklist_add("Een", "test").unwrap();
            db2.checklist_add("Twee", "test").unwrap();
        })
        .await
        .unwrap();
        // signalen tot er twee acties binnen zijn (meestal één samengevoegd bericht, onder belasting twee)
        let mut berichten = vec![];
        let mut acties = 0;
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while acties < 2 {
                if let Some(Ok(tokio_tungstenite::tungstenite::Message::Text(t))) = ws.next().await {
                    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
                    acties += v["acties"].as_i64().unwrap();
                    berichten.push(v);
                }
            }
        })
        .await
        .unwrap();
        assert!(berichten.len() <= 2, "{berichten:?}");
        for v in &berichten {
            assert_eq!(v["tabel"], "checklists", "{v}");
            assert!(v.get("data").is_none(), "geen inhoud in signalen");
        }
    }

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

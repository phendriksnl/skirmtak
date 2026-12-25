//! Drone-link: een drone-app verbindt **uitgaand** via WebSocket met skirmtak; spelers kijken mee en één piloot
//! tegelijk bestuurt de drone vanuit de webapp.
//!
//! - **Drone** (bijv. een telefoon naast een wifi-drone): `GET /api/drone/{naam}/link` als WebSocket, met een
//!   speleraccount (Basic-auth, sessie of `?token=`). Kijkers mogen geen drone koppelen. De drone stuurt regels als
//!   `toegestaan on|off`, `video <stream>`, `armed`, `disarmed`, `link up|lost`, `failsafe neutral|landing|ok`,
//!   `status <hex> model=…` en `error …`. Hij ontvangt gecontroleerde besturingsregels (zie [`geldige_regel`]).
//! - **Piloot/kijker**: `GET /api/drone/{naam}/pilot` als WebSocket. `claim` neemt de besturing over (als niemand
//!   bestuurt), `release` geeft hem vrij. Alleen de piloot mag besturingsregels sturen, en alleen als de drone
//!   `toegestaan on` meldt. Verbreekt de piloot de verbinding, dan stuurt skirmtak `land`.
//! - `GET /drone/{naam}/?t=<kijktoken>`: vliegpagina met livebeeld (WHEP) en besturing.
//!
//! De veiligheid ligt bij de drone-kant: zonder verse invoer gaat die naar neutraal, landt hij en schakelt hij uit
//! (zie de crate `kyufo`). Skirmtak geeft alleen door en begrenst het aantal regels per seconde.

use crate::web::{err, user_for, Auth};
use crate::App;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, RawQuery, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use skirmtak_api::DroneInfo;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/drone", get(lijst))
        .route("/api/drone/{naam}/link", get(link))
        .route("/api/drone/{naam}/pilot", get(piloot))
        .route("/drone/{naam}/", get(pagina))
}

/// Maximaal aantal besturingsregels per seconde van de piloot (de drone-kant stuurt met 20 Hz).
const MAX_PER_SECONDE: u32 = 60;

static VOLGNUMMER: AtomicU64 = AtomicU64::new(1);
static DRONES: LazyLock<Mutex<HashMap<String, Arc<Drone>>>> = LazyLock::new(Default::default);

struct Drone {
    /// Verbinding; een nieuwe link met dezelfde naam vervangt de oude.
    id: u64,
    naar_drone: mpsc::UnboundedSender<String>,
    events: broadcast::Sender<String>,
    staat: Mutex<Staat>,
}

#[derive(Clone, Default)]
struct Staat {
    info: DroneInfo,
    piloot_id: u64,
}

fn nu() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Geldige streamnaam of dronenaam: kleine letters, cijfers, `-` en `_`.
fn geldige_naam(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 48
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Alleen deze besturingsregels gaan naar de drone.
pub fn geldige_regel(regel: &str) -> bool {
    let w: Vec<&str> = regel.split_whitespace().collect();
    let byte = |s: &str| s.parse::<u8>().is_ok();
    match w.as_slice() {
        ["arm" | "disarm" | "ping" | "takeoff" | "land" | "stop" | "calibrate"] => true,
        ["sticks", r, p, t, y] => byte(r) && byte(p) && byte(t) && byte(y),
        ["flip", "forward" | "back" | "left" | "right"] => true,
        ["headless" | "hold", "on" | "off"] => true,
        ["lens", "front" | "bottom"] => true,
        _ => false,
    }
}

impl Drone {
    fn staat_json(&self) -> String {
        let s = self.staat.lock().unwrap();
        json!({"t": "staat", "drone": s.info, "piloot_id": s.piloot_id}).to_string()
    }
    fn melden(&self) {
        let _ = self.events.send(self.staat_json());
    }
    /// Verwerk een regel van de drone-kant.
    fn van_drone(&self, regel: &str) {
        {
            let mut s = self.staat.lock().unwrap();
            let i = &mut s.info;
            let mut w = regel.splitn(2, ' ');
            match (w.next().unwrap_or(""), w.next().unwrap_or("").trim()) {
                ("toegestaan", v) => i.toegestaan = v == "on",
                ("video", v) if geldige_naam(v) => i.video = Some(v.to_string()),
                ("armed", _) => i.gewapend = true,
                ("disarmed", _) => i.gewapend = false,
                ("link", "up") => i.link = true,
                ("link", "lost") => i.link = false,
                ("failsafe", v) => i.failsafe = v.chars().take(20).collect(),
                ("status", rest) => {
                    i.link = true;
                    i.model = rest
                        .split_whitespace()
                        .find_map(|x| x.strip_prefix("model="))
                        .map(|m| m.chars().take(8).collect());
                }
                _ => {}
            }
            i.laatste = regel.chars().take(160).collect();
            i.bijgewerkt = nu();
        }
        let _ = self.events.send(
            json!({"t": "regel", "tekst": regel.chars().take(160).collect::<String>()}).to_string(),
        );
        self.melden();
    }
}

fn info_lijst() -> Vec<DroneInfo> {
    let mut v: Vec<DroneInfo> = DRONES
        .lock()
        .unwrap()
        .values()
        .map(|d| d.staat.lock().unwrap().info.clone())
        .collect();
    v.sort_by(|a, b| a.naam.cmp(&b.naam));
    v
}

/// Voor het Video-overzicht.
pub fn lijst_voor_video() -> Vec<DroneInfo> {
    info_lijst()
}

async fn lijst(Auth(_u): Auth) -> Response {
    Json(info_lijst()).into_response()
}

// ---------------- drone-kant ----------------

async fn link(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(naam): Path<String>,
    RawQuery(q): RawQuery,
    ws: WebSocketUpgrade,
) -> Response {
    if !geldige_naam(&naam) {
        return err(
            StatusCode::BAD_REQUEST,
            "ongeldige dronenaam (kleine letters, cijfers, - _)",
        );
    }
    let mut user = user_for(&app, &headers, q.as_deref());
    if user.is_none() {
        // Basic-auth met naam en wachtwoord, zoals bij streamen.
        let basic = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Basic "))
            .and_then(|b| {
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b.trim()).ok()
            })
            .and_then(|b| String::from_utf8(b).ok());
        if let Some((n, p)) = basic
            .as_deref()
            .and_then(|s| s.split_once(':'))
            .map(|(n, p)| (n.to_string(), p.to_string()))
        {
            let a = app.clone();
            user = tokio::task::spawn_blocking(move || a.db.verify(&n, &p).filter(|u| u.active))
                .await
                .ok()
                .flatten();
        }
    }
    let Some(u) = user else {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"skirmtak\"")],
            "inloggen nodig",
        )
            .into_response();
    };
    if u.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkers mogen geen drone koppelen");
    }
    tracing::info!("drone: '{naam}' gekoppeld door {}", u.username);
    ws.on_upgrade(move |s| drone_socket(s, naam, u.username))
}

async fn drone_socket(socket: WebSocket, naam: String, eigenaar: String) {
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let id = VOLGNUMMER.fetch_add(1, Ordering::Relaxed);
    let oud = DRONES.lock().unwrap().get(&naam).cloned();
    let events = oud
        .as_ref()
        .map(|d| d.events.clone())
        .unwrap_or_else(|| broadcast::channel(256).0);
    let drone = Arc::new(Drone {
        id,
        naar_drone: tx,
        events,
        staat: Mutex::new(Staat {
            info: DroneInfo {
                naam: naam.clone(),
                eigenaar,
                verbonden: true,
                bijgewerkt: nu(),
                failsafe: "ok".into(),
                ..Default::default()
            },
            piloot_id: 0,
        }),
    });
    DRONES.lock().unwrap().insert(naam.clone(), drone.clone());
    drone.melden();
    let (mut uit, mut inn) = socket.split();
    let mut ping = tokio::time::interval(Duration::from_secs(10));
    let mut laatst = Instant::now();
    loop {
        tokio::select! {
            m = inn.next() => match m {
                Some(Ok(Message::Text(t))) => {
                    laatst = Instant::now();
                    for regel in t.lines().map(str::trim).filter(|r| !r.is_empty()).take(32) {
                        drone.van_drone(regel);
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => laatst = Instant::now(),
            },
            r = rx.recv() => match r {
                Some(regel) => if uit.send(Message::Text(regel.into())).await.is_err() { break },
                None => break,
            },
            _ = ping.tick() => {
                if laatst.elapsed() > Duration::from_secs(30) || uit.send(Message::Ping(Default::default())).await.is_err() {
                    break;
                }
            }
        }
    }
    let mut map = DRONES.lock().unwrap();
    if map.get(&naam).is_some_and(|d| d.id == id) {
        map.remove(&naam);
        drop(map);
        let mut s = drone.staat.lock().unwrap();
        s.info.verbonden = false;
        s.info.link = false;
        s.info.piloot = None;
        s.piloot_id = 0;
        drop(s);
        drone.melden();
    }
    tracing::info!("drone: '{naam}' verbroken");
}

// ---------------- piloot- en kijkerkant ----------------

async fn piloot(
    State(app): State<Arc<App>>,
    Auth(u): Auth,
    Path(naam): Path<String>,
    ws: WebSocketUpgrade,
) -> Response {
    if !geldige_naam(&naam) {
        return err(StatusCode::BAD_REQUEST, "ongeldige dronenaam");
    }
    let _ = app;
    let mag = !u.is_viewer();
    ws.on_upgrade(move |s| piloot_socket(s, naam, u.username, mag))
}

fn zoek(naam: &str) -> Option<Arc<Drone>> {
    DRONES.lock().unwrap().get(naam).cloned()
}

async fn piloot_socket(socket: WebSocket, naam: String, wie: String, mag_vliegen: bool) {
    let id = VOLGNUMMER.fetch_add(1, Ordering::Relaxed);
    let (mut uit, mut inn) = socket.split();
    let _ = uit
        .send(Message::Text(
            json!({"t": "hallo", "id": id, "wie": wie, "mag_vliegen": mag_vliegen})
                .to_string()
                .into(),
        ))
        .await;
    // Wacht op de drone; herverbinden van de drone geeft een nieuw Drone-object.
    let mut drone = zoek(&naam);
    let mut events = drone.as_ref().map(|d| d.events.subscribe());
    let geen = json!({"t": "staat", "drone": DroneInfo { naam: naam.clone(), ..Default::default() }, "piloot_id": 0}).to_string();
    let _ = uit
        .send(Message::Text(
            drone
                .as_ref()
                .map(|d| d.staat_json())
                .unwrap_or_else(|| geen.clone())
                .into(),
        ))
        .await;
    let mut tik = tokio::time::interval(Duration::from_secs(1));
    let (mut venster, mut aantal) = (Instant::now(), 0u32);
    loop {
        tokio::select! {
            m = inn.next() => {
                let t = match m {
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => continue,
                };
                let t = t.trim();
                if let Some(n) = t.strip_prefix("echo ") {
                    let _ = uit.send(Message::Text(json!({"t": "echo", "n": n.chars().take(24).collect::<String>()}).to_string().into())).await;
                    continue;
                }
                let Some(d) = drone.clone() else { continue };
                match t {
                    "claim" if mag_vliegen => {
                        let mut s = d.staat.lock().unwrap();
                        if s.piloot_id == 0 {
                            s.piloot_id = id;
                            s.info.piloot = Some(wie.clone());
                            tracing::info!("drone: {wie} bestuurt '{naam}'");
                        }
                        drop(s);
                        d.melden();
                    }
                    "release" => {
                        if vrijgeven(&d, id) {
                            d.melden();
                        }
                    }
                    regel => {
                        let (piloot, toegestaan) = {
                            let s = d.staat.lock().unwrap();
                            (s.piloot_id == id, s.info.toegestaan)
                        };
                        if !piloot || !geldige_regel(regel) {
                            continue;
                        }
                        if venster.elapsed() >= Duration::from_secs(1) {
                            (venster, aantal) = (Instant::now(), 0);
                        }
                        aantal += 1;
                        if aantal > MAX_PER_SECONDE {
                            continue;
                        }
                        if toegestaan {
                            let _ = d.naar_drone.send(regel.to_string());
                        }
                    }
                }
            }
            e = async { match events.as_mut() { Some(e) => e.recv().await.ok(), None => std::future::pending().await } } => {
                if let Some(e) = e {
                    if uit.send(Message::Text(e.into())).await.is_err() { break }
                } else {
                    // Achterstand of drone weg: opnieuw aanmelden.
                    events = drone.as_ref().map(|d| d.events.subscribe());
                }
            }
            _ = tik.tick() => {
                let nieuw = zoek(&naam);
                if nieuw.as_ref().map(|d| d.id) != drone.as_ref().map(|d| d.id) {
                    events = nieuw.as_ref().map(|d| d.events.subscribe());
                    let s = nieuw.as_ref().map(|d| d.staat_json()).unwrap_or_else(|| geen.clone());
                    drone = nieuw;
                    if uit.send(Message::Text(s.into())).await.is_err() { break }
                }
            }
        }
    }
    if let Some(d) = drone {
        if vrijgeven(&d, id) {
            d.melden();
        }
    }
}

/// Besturing vrijgeven; was deze verbinding piloot en de drone gewapend, dan eerst landen.
fn vrijgeven(d: &Drone, id: u64) -> bool {
    let mut s = d.staat.lock().unwrap();
    if s.piloot_id != id {
        return false;
    }
    if s.info.gewapend {
        let _ = d.naar_drone.send("land".into());
    }
    tracing::info!("drone: besturing van '{}' vrijgegeven", s.info.naam);
    s.piloot_id = 0;
    s.info.piloot = None;
    true
}

// ---------------- vliegpagina ----------------

async fn pagina(Path(naam): Path<String>) -> Response {
    if !geldige_naam(&naam) {
        return err(StatusCode::NOT_FOUND, "onbekende drone");
    }
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(PAGINA.replace("{{NAAM}}", &naam)),
    )
        .into_response()
}

const PAGINA: &str = include_str!("drone.html");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regels() {
        for r in [
            "arm",
            "disarm",
            "ping",
            "sticks 128 128 0 255",
            "flip left",
            "headless on",
            "lens bottom",
            "stop",
        ] {
            assert!(geldige_regel(r), "{r}");
        }
        for r in [
            "",
            "sticks 1 2 3",
            "sticks 1 2 3 256",
            "sticks -1 2 3 4",
            "flip up",
            "rm -rf",
            "arm now",
            "lens side",
        ] {
            assert!(!geldige_regel(r), "{r}");
        }
    }

    #[test]
    fn namen() {
        assert!(geldige_naam("wonky-air") && geldige_naam("drone_1"));
        assert!(
            !geldige_naam("")
                && !geldige_naam("Wonky")
                && !geldige_naam("a/b")
                && !geldige_naam(&"x".repeat(49))
        );
    }

    #[test]
    fn staat_van_drone() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let d = Drone {
            id: 1,
            naar_drone: tx,
            events: broadcast::channel(4).0,
            staat: Mutex::new(Staat::default()),
        };
        for r in [
            "toegestaan on",
            "video wonky-air",
            "status 48 02 00 00 00 model=72 format=Short",
            "armed",
            "failsafe landing",
        ] {
            d.van_drone(r);
        }
        let s = d.staat.lock().unwrap().info.clone();
        assert!(s.toegestaan && s.gewapend && s.link);
        assert_eq!(s.video.as_deref(), Some("wonky-air"));
        assert_eq!(s.model.as_deref(), Some("72"));
        assert_eq!(s.failsafe, "landing");
        d.van_drone("video ../x");
        assert_eq!(
            d.staat.lock().unwrap().info.video.as_deref(),
            Some("wonky-air")
        );
    }

    #[test]
    fn vrijgeven_landt_als_gewapend() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let d = Drone {
            id: 1,
            naar_drone: tx,
            events: broadcast::channel(4).0,
            staat: Mutex::new(Staat::default()),
        };
        {
            let mut s = d.staat.lock().unwrap();
            s.piloot_id = 7;
            s.info.gewapend = true;
        }
        assert!(!vrijgeven(&d, 8));
        assert!(vrijgeven(&d, 7));
        assert_eq!(rx.try_recv().as_deref(), Ok("land"));
        assert!(d.staat.lock().unwrap().info.piloot.is_none());
    }
}

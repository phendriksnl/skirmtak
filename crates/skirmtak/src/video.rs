//! Video (drones, bodycams, telefooncamera's): skirmtak start MediaMTX als hulpprogramma en regelt eromheen
//! de logins, de webapp en de links voor ATAK.
//!
//! - Streamen: RTMP (DJI Fly/RC, OBS, Larix) of RTSP met je eigen skirmtak-naam en -wachtwoord
//!   (`rtmp://host:1935/drone?user=naam&pass=wachtwoord`). Kijkers mogen niet streamen.
//! - Kijken: in de webapp (WebRTC; skirmtak stuurt de WHEP-aanvraag door, de media gaan over TCP-poort
//!   `webrtc_tcp` en, als `webrtc_udp` is ingesteld, ook over UDP), of met RTSP in ATAK/VLC (`rtsp://video:<kijktoken>@host:8554/drone`).
//! - MediaMTX vraagt bij elke actie aan skirmtak of het mag (`authMethod: http` → `POST /api/video/auth`).

use crate::web::{bad, err, Auth};
use crate::App;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use skirmtak_api::i18n::vertaal;
use skirmtak_api::{VideoOverzicht, VideoStream};
use rusqlite::OptionalExtension;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// (draait, laatste fout)
static STATUS: RwLock<(bool, Option<String>)> = RwLock::new((false, None));

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/video", get(overzicht))
        .route("/api/video/auth", post(auth))
        .route("/api/video/token", post(nieuw_token))
        .route("/video/{*rest}", get(speler).post(whep))
}

/// Kijktoken (in `team_meta`); wordt aangemaakt als het er nog niet is.
pub fn token(app: &App) -> String {
    let t = app.db.met(|c| c.query_row("SELECT v FROM team_meta WHERE k = 'videotoken'", [], |r| r.get::<_, String>(0)).optional()).ok().flatten();
    if let Some(t) = t {
        return t;
    }
    zet_token(app)
}

fn zet_token(app: &App) -> String {
    use rand::Rng;
    const TEKENS: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let t: String = (0..20).map(|_| TEKENS[rand::thread_rng().gen_range(0..TEKENS.len())] as char).collect();
    let _ = app.db.met(|c| c.execute("INSERT INTO team_meta (k, v) VALUES ('videotoken', ?1) ON CONFLICT(k) DO UPDATE SET v = ?1", [&t]));
    t
}

fn publiek(app: &App) -> String {
    let p = app.cfg.video.publiek.trim();
    if p.is_empty() { app.cfg.hostname.clone() } else { p.to_string() }
}

/// Eigen RTSP-poort op 127.0.0.1 (federatie-tunnel).
pub fn rtsp_lokaal(app: &App) -> String {
    format!("127.0.0.1:{}", poort(&app.cfg.video.rtsp).unwrap_or("8554"))
}

fn poort(addr: &str) -> Option<&str> {
    let a = addr.trim();
    (!a.is_empty()).then(|| a.rsplit(':').next()).flatten()
}

/// Streamnamen: kleine letters, cijfers, `-`, `_` en `/` (bijv. `live/drone`).
pub fn geldig_pad(p: &str) -> bool {
    !p.is_empty() && p.len() <= 64 && !p.starts_with('/') && !p.contains("//") && !p.contains("..")
        && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '/'))
}

fn query_t(q: &str) -> Option<String> {
    q.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("t=")).map(|s| s.to_string())
}

// ---------------- MediaMTX starten ----------------

/// Versie van MediaMTX (`mediamtx --version` → "v1.18.2"), om alleen bekende instellingen te schrijven.
fn versie(bin: &str) -> Option<(u32, u32)> {
    let o = std::process::Command::new(bin).arg("--version").output().ok()?;
    parse_versie(&String::from_utf8_lossy(&o.stdout))
}

fn parse_versie(s: &str) -> Option<(u32, u32)> {
    let mut d = s.trim().trim_start_matches('v').split('.');
    Some((d.next()?.parse().ok()?, d.next()?.parse().ok()?))
}

/// Configuratie voor MediaMTX (YAML). `versie`: (major, minor) van MediaMTX, voor instellingen die er pas later zijn.
pub fn mediamtx_yml(app: &App, versie: Option<(u32, u32)>) -> String {
    let v = &app.cfg.video;
    let web = poort(&app.cfg.listen.web).unwrap_or("8080");
    let ice: Vec<String> = if v.ice_hosts.is_empty() { vec![publiek(app)] } else { v.ice_hosts.clone() };
    let lijst = |l: &[String]| format!("[{}]", l.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", "));
    format!(
        r#"# Geschreven door skirmtak bij elke start; niet met de hand wijzigen (zie [video] in skirmtak.toml).
logLevel: info
logDestinations: [stdout]
authMethod: http
authHTTPAddress: http://127.0.0.1:{web}/api/video/auth
authHTTPExclude:
  - action: api
  - action: metrics
  - action: pprof
api: true
apiAddress: 127.0.0.1:{api}
metrics: false
pprof: false
playback: false
rtsp: {rtsp_aan}
rtspTransports: [tcp]
rtspAddress: "{rtsp}"
rtmp: {rtmp_aan}
rtmpAddress: "{rtmp}"
hls: false
srt: false
{moq}webrtc: true
webrtcAddress: 127.0.0.1:{webrtc}
webrtcLocalUDPAddress: "{wudp}"
webrtcLocalTCPAddress: "{wtcp}"
webrtcIPsFromInterfaces: false
webrtcAdditionalHosts: {ice}
paths:
  all_others:
"#,
        api = v.api_poort,
        rtsp_aan = !v.rtsp.trim().is_empty(),
        rtsp = if v.rtsp.trim().is_empty() { ":8554" } else { v.rtsp.trim() },
        rtmp_aan = !v.rtmp.trim().is_empty(),
        rtmp = if v.rtmp.trim().is_empty() { ":1935" } else { v.rtmp.trim() },
        webrtc = v.webrtc_poort,
        wtcp = v.webrtc_tcp.trim(),
        wudp = v.webrtc_udp.trim(),
        ice = lijst(&ice),
        // MoQ (sinds 1.19) luistert anders op alle adressen
        moq = if versie.is_some_and(|v| v >= (1, 19)) { "moq: false\n" } else { "" },
    )
}

/// MediaMTX starten en bij een crash opnieuw starten.
pub fn spawn(app: Arc<App>) {
    if !app.cfg.video.enabled {
        return;
    }
    tokio::spawn(async move {
        let yml = app.cfg.data_dir.join("mediamtx.yml");
        loop {
            let bin = app.cfg.video.mediamtx.clone();
            let v = tokio::task::spawn_blocking(move || versie(&bin)).await.ok().flatten();
            if let Err(e) = std::fs::write(&yml, mediamtx_yml(&app, v)) {
                tracing::warn!("video: {}: {e}", yml.display());
            }
            let fout = match draai(&app, &yml).await {
                Ok(code) => format!("MediaMTX gestopt ({code})"),
                Err(e) => format!("MediaMTX starten ({}): {e:#}", app.cfg.video.mediamtx),
            };
            tracing::warn!("video: {fout}");
            *STATUS.write().unwrap() = (false, Some(fout));
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    });
}

async fn draai(app: &App, yml: &std::path::Path) -> anyhow::Result<std::process::ExitStatus> {
    use tokio::io::AsyncBufReadExt;
    let mut kind = tokio::process::Command::new(&app.cfg.video.mediamtx)
        .arg(yml)
        .current_dir(&app.cfg.data_dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    tracing::info!("video: MediaMTX started (RTMP {}, RTSP {}, WebRTC-TCP {}, WebRTC-UDP {})", app.cfg.video.rtmp, app.cfg.video.rtsp, app.cfg.video.webrtc_tcp, if app.cfg.video.webrtc_udp.trim().is_empty() { "off" } else { app.cfg.video.webrtc_udp.trim() });
    *STATUS.write().unwrap() = (true, None);
    for s in [kind.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), kind.stderr.take().map(|s| Box::new(s) as _)]
        .into_iter()
        .flatten()
    {
        tokio::spawn(async move {
            let mut r = tokio::io::BufReader::new(s).lines();
            while let Ok(Some(l)) = r.next_line().await {
                // "2026/12/21 19:00:00 INF [RTMP] [conn 1.2.3.4:5] is publishing to path 'drone'"
                let tekst = l.splitn(3, ' ').nth(2).unwrap_or(&l);
                if tekst.starts_with("ERR") || tekst.starts_with("WAR") {
                    tracing::warn!("mediamtx: {tekst}");
                } else if tekst.starts_with("DEB") {
                    tracing::debug!("mediamtx: {tekst}");
                } else {
                    tracing::info!("mediamtx: {tekst}");
                }
            }
        });
    }
    Ok(kind.wait().await?)
}

// ---------------- toestemming (MediaMTX vraagt het per actie) ----------------

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct AuthVraag {
    user: String,
    password: String,
    token: String,
    action: String,
    path: String,
    protocol: String,
    query: String,
    ip: String,
}

/// Mag deze actie? Streamen: een speler met naam en wachtwoord. Kijken: een account of het kijktoken.
fn toegestaan(app: &App, v: &AuthVraag) -> Result<String, &'static str> {
    let speler = || app.db.verify(&v.user, &v.password).or_else(|| app.db.verify(&v.user.to_lowercase(), &v.password)).filter(|u| u.active);
    match v.action.as_str() {
        "publish" => {
            if !geldig_pad(&v.path) {
                return Err("ongeldige streamnaam (kleine letters, cijfers, - _ /)");
            }
            match speler() {
                Some(u) if !u.is_viewer() => Ok(u.username),
                Some(_) => Err("kijkers mogen niet streamen"),
                None => Err("onbekende gebruiker of fout wachtwoord"),
            }
        }
        "read" | "playback" => {
            let t = token(app);
            if v.password == t || v.token == t || query_t(&v.query).as_deref() == Some(t.as_str()) {
                return Ok("kijktoken".into());
            }
            speler().map(|u| u.username).ok_or("geen kijktoken of account")
        }
        _ => Err("niet toegestaan"),
    }
}

async fn auth(State(app): State<Arc<App>>, Json(v): Json<AuthVraag>) -> Response {
    match toegestaan(&app, &v) {
        Ok(wie) => {
            if v.action == "publish" {
                tracing::info!("video: {wie} streaming to '{}' ({}, {})", v.path, v.protocol, v.ip);
            }
            StatusCode::OK.into_response()
        }
        Err(r) => {
            // MediaMTX vraagt eerst zonder inlog (dan vraagt de client om een wachtwoord): niet loggen
            if !(v.user.is_empty() && v.password.is_empty() && v.query.is_empty()) {
                tracing::info!("video: {} '{}' by {:?} ({}, {}) rejected: {r}", v.action, v.path, v.user, v.protocol, v.ip);
            }
            err(StatusCode::UNAUTHORIZED, r)
        }
    }
}

// ---------------- overzicht voor de webapp ----------------

fn api_get(app: &App, pad: &str) -> anyhow::Result<serde_json::Value> {
    let url = format!("http://127.0.0.1:{}{pad}", app.cfg.video.api_poort);
    let s = ureq::get(&url).timeout(std::time::Duration::from_secs(3)).call()?.into_string()?;
    Ok(serde_json::from_str(&s)?)
}

/// Federatie (veldkant): namen van de streams die hier live zijn (zonder doorgestuurde streams van elders).
pub fn lokale_paden(app: &App) -> anyhow::Result<Vec<String>> {
    let v = api_get(app, "/v3/paths/list?itemsPerPage=200")?;
    let mut uit: Vec<String> = v["items"]
        .as_array()
        .map(|a| a.iter().filter(|p| p["ready"].as_bool() == Some(true)).filter_map(|p| p["name"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    uit.retain(|n| !n.starts_with("veld-"));
    uit.sort();
    Ok(uit)
}

/// Federatie (centrale kant): stream van een veldserver aanbieden; MediaMTX haalt hem pas op als iemand kijkt.
pub fn pad_aanbieden(app: &App, naam: &str, bron: &str) -> anyhow::Result<()> {
    let url = format!("http://127.0.0.1:{}/v3/config/paths/replace/{naam}", app.cfg.video.api_poort);
    let body = serde_json::json!({"source": bron, "sourceOnDemand": true, "rtspTransport": "tcp"}).to_string();
    ureq::post(&url).timeout(std::time::Duration::from_secs(3)).set("Content-Type", "application/json").send_string(&body)?;
    Ok(())
}

pub fn pad_weg(app: &App, naam: &str) {
    let url = format!("http://127.0.0.1:{}/v3/config/paths/delete/{naam}", app.cfg.video.api_poort);
    let _ = ureq::delete(&url).timeout(std::time::Duration::from_secs(3)).call();
}

fn streams(app: &App, token: &str) -> anyhow::Result<Vec<VideoStream>> {
    let v = api_get(app, "/v3/paths/list?itemsPerPage=200")?;
    let host = publiek(app);
    let rtsp_poort = poort(&app.cfg.video.rtsp).map(str::to_string);
    let mut uit = vec![];
    for p in v["items"].as_array().cloned().unwrap_or_default() {
        let naam = p["name"].as_str().unwrap_or_default().to_string();
        let sporen = p["tracks"]
            .as_array()
            .or(p["tracks2"].as_array())
            .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string).or_else(|| t["codec"].as_str().map(str::to_string))).collect())
            .unwrap_or_default();
        uit.push(VideoStream {
            live: p["ready"].as_bool().unwrap_or(false),
            sporen,
            kijkers: p["readers"].as_array().map(|a| a.len()).unwrap_or(0),
            bron: p["source"]["type"].as_str().unwrap_or_default().to_string(),
            op_afroep: p["confName"].as_str().is_some_and(|c| c != "all_others"),
            sinds: p["readyTime"].as_str().map(str::to_string),
            speler: format!("/video/{naam}/?t={token}"),
            rtsp: rtsp_poort.as_ref().map(|pt| format!("rtsp://video:{token}@{host}:{pt}/{naam}")),
            naam,
        });
    }
    uit.sort_by(|a, b| a.naam.cmp(&b.naam));
    Ok(uit)
}

async fn overzicht(State(app): State<Arc<App>>, Auth(_u): Auth) -> Response {
    let v = &app.cfg.video;
    let (draait, fout) = STATUS.read().unwrap().clone();
    let mut o = VideoOverzicht { enabled: v.enabled, draait, fout, ..Default::default() };
    if !v.enabled {
        return Json(o).into_response();
    }
    let t = token(&app);
    let host = publiek(&app);
    o.rtmp_url = poort(&v.rtmp).map(|p| format!("rtmp://{host}:{p}/{{naam}}?user={{gebruiker}}&pass={{wachtwoord}}"));
    o.rtsp_publiceer = poort(&v.rtsp).map(|p| format!("rtsp://{{gebruiker}}:{{wachtwoord}}@{host}:{p}/{{naam}}"));
    o.rtsp_kijk = poort(&v.rtsp).map(|p| format!("rtsp://video:{t}@{host}:{p}/{{naam}}"));
    let app2 = app.clone();
    let t2 = t.clone();
    match tokio::task::spawn_blocking(move || streams(&app2, &t2)).await {
        Ok(Ok(s)) => o.streams = s,
        Ok(Err(e)) if o.draait => o.fout = Some(format!("MediaMTX-API: {e}")),
        _ => {}
    }
    o.token = t;
    o.drones = crate::drone::lijst_voor_video();
    Json(o).into_response()
}

/// Nieuw kijktoken (oude links en RTSP-adressen in ATAK werken daarna niet meer). Alleen beheerders.
async fn nieuw_token(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    if !u.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen beheerders");
    }
    zet_token(&app);
    tracing::info!("video: {} creates a new viewing token", u.username);
    crate::web::ok()
}

// ---------------- webspeler (WebRTC/WHEP via skirmtak) ----------------

async fn speler(State(app): State<Arc<App>>, headers: HeaderMap, Path(rest): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let pad = rest.trim_end_matches('/');
    if !geldig_pad(pad) {
        return err(StatusCode::NOT_FOUND, "onbekende stream");
    }
    if !rest.ends_with('/') {
        // relatieve "whep" moet onder de stream vallen
        let mut qs = q.get("t").map(|t| format!("?t={t}")).unwrap_or_default();
        if let Some(l) = q.get("lang").filter(|l| *l == "en" || *l == "nl") {
            qs += &format!("{}lang={l}", if qs.is_empty() { '?' } else { '&' });
        }
        return (StatusCode::FOUND, [(header::LOCATION, format!("/video/{pad}/{qs}"))]).into_response();
    }
    if q.get("t").map(String::as_str) != Some(token(&app).as_str()) {
        return err(StatusCode::FORBIDDEN, "kijklink ongeldig of verlopen; open de video vanuit de webapp");
    }
    let lang = q.get("lang").map(|l| format!("lang={l}"));
    let en = crate::web::taal_engels(app.cfg.en(), &headers, lang.as_deref());
    Html(speler_html(en, pad)).into_response()
}

/// De webspeler met taal en teksten ingevuld.
fn speler_html(en: bool, pad: &str) -> String {
    let t: serde_json::Map<String, serde_json::Value> = [
        ("verbinden", vertaal(en, "verbinden…")),
        ("live", vertaal(en, "live")),
        ("weg", vertaal(en, "verbinding weg, opnieuw…")),
        ("wacht", vertaal(en, "nog geen beeld: wacht op de stream…")),
        ("fout", vertaal(en, "fout")),
        ("ophalen", vertaal(en, "beeld ophalen…")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), serde_json::Value::from(v)))
    .collect();
    let t = serde_json::Value::from(t).to_string().replace("</", "<\\/");
    SPELER
        .replace("{{LANG}}", if en { "en" } else { "nl" })
        .replace("{{GELUID}}", vertaal(en, "▶ geluid aan"))
        .replace("{{VERBINDEN}}", vertaal(en, "verbinden…"))
        .replace("{{T}}", &t)
        .replace("{{PAD}}", &html_escape(pad))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `POST /video/{pad}/whep?t=…`: SDP-aanbod doorsturen naar MediaMTX, antwoord terug.
async fn whep(State(app): State<Arc<App>>, Path(rest): Path<String>, Query(q): Query<HashMap<String, String>>, body: String) -> Response {
    let Some(pad) = rest.strip_suffix("/whep").filter(|p| geldig_pad(p)) else {
        return err(StatusCode::NOT_FOUND, "onbekend");
    };
    let t = token(&app);
    if q.get("t") != Some(&t) {
        return err(StatusCode::FORBIDDEN, "kijklink ongeldig");
    }
    if !app.cfg.video.enabled {
        return bad("video staat uit");
    }
    let url = format!("http://127.0.0.1:{}/{pad}/whep?t={t}", app.cfg.video.webrtc_poort);
    let r = tokio::task::spawn_blocking(move || {
        match ureq::post(&url).timeout(std::time::Duration::from_secs(15)).set("Content-Type", "application/sdp").send_string(&body) {
            Ok(r) => (r.status(), r.into_string().unwrap_or_default()),
            Err(ureq::Error::Status(c, r)) => (c, r.into_string().unwrap_or_default()),
            Err(e) => (502, format!("MediaMTX niet bereikbaar: {e}")),
        }
    })
    .await
    .unwrap_or((500, String::new()));
    let code = StatusCode::from_u16(r.0).unwrap_or(StatusCode::BAD_GATEWAY);
    let ct = if code.is_success() { "application/sdp" } else { "text/plain; charset=utf-8" };
    (code, [(header::CONTENT_TYPE, ct)], r.1).into_response()
}

const SPELER: &str = r#"<!doctype html>
<html lang="{{LANG}}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><title>🎥 {{PAD}} · SkirmTAK</title>
<style>
html,body{margin:0;height:100%;background:#000;color:#e3e7ea;font:15px system-ui,sans-serif}
video{width:100%;height:100%;object-fit:contain;background:#000}
#balk{position:fixed;left:0;right:0;top:0;padding:8px 12px;background:linear-gradient(#000c,#0000);display:flex;gap:10px;align-items:center}
#status{color:#9aa6ae;font-size:13px} b{color:#f2a541}
#knop{position:fixed;left:50%;top:50%;transform:translate(-50%,-50%);font-size:18px;padding:12px 20px;border-radius:10px;border:0;background:#f2a541;color:#1a1205;display:none}
</style></head><body>
<div id="balk"><b>🎥 {{PAD}}</b><span id="status">{{VERBINDEN}}</span></div>
<video id="v" autoplay muted playsinline controls></video>
<button id="knop">{{GELUID}}</button>
<script>
const T = {{T}};
const v = document.getElementById('v'), st = document.getElementById('status'), knop = document.getElementById('knop');
let pc = null, opnieuw = null;
function status(t) { st.textContent = t; }
function later(s) { clearTimeout(opnieuw); opnieuw = setTimeout(start, s * 1000); }
async function start() {
  if (pc) { try { pc.close(); } catch (e) {} }
  pc = new RTCPeerConnection();
  pc.addTransceiver('video', { direction: 'recvonly' });
  pc.addTransceiver('audio', { direction: 'recvonly' });
  pc.ontrack = e => { if (v.srcObject !== e.streams[0]) v.srcObject = e.streams[0]; };
  pc.onconnectionstatechange = () => {
    const s = pc.connectionState;
    if (s === 'connected') { status(T.live); const geluid = v.srcObject && v.srcObject.getAudioTracks().length > 0; knop.style.display = v.muted && geluid ? 'block' : 'none'; }
    else if (s === 'failed' || s === 'disconnected' || s === 'closed') { status(T.weg); later(3); }
  };
  try {
    await pc.setLocalDescription(await pc.createOffer());
    await new Promise(r => { if (pc.iceGatheringState === 'complete') return r(); pc.onicegatheringstatechange = () => pc.iceGatheringState === 'complete' && r(); setTimeout(r, 1500); });
    const res = await fetch('whep' + location.search, { method: 'POST', headers: { 'Content-Type': 'application/sdp' }, body: pc.localDescription.sdp });
    if (res.status === 404 || res.status === 400) { status(T.wacht); return later(4); }
    if (!res.ok) { status(T.fout + ' ' + res.status + ': ' + (await res.text()).slice(0, 120)); return later(6); }
    await pc.setRemoteDescription({ type: 'answer', sdp: await res.text() });
    status(T.ophalen);
  } catch (e) { status(T.fout + ': ' + e); later(5); }
}
knop.onclick = () => { v.muted = false; v.play(); knop.style.display = 'none'; };
start();
</script></body></html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paden_en_query() {
        assert!(geldig_pad("drone") && geldig_pad("live/drone-1") && geldig_pad("team_blauw/cam2"));
        assert!(!geldig_pad("") && !geldig_pad("/x") && !geldig_pad("a//b") && !geldig_pad("../x") && !geldig_pad("Drone") && !geldig_pad("a b"));
        assert_eq!(query_t("?t=abc&x=1").as_deref(), Some("abc"));
        assert_eq!(query_t("x=1&t=def").as_deref(), Some("def"));
        assert_eq!(query_t("tt=1"), None);
        assert_eq!(poort("0.0.0.0:1935"), Some("1935"));
        assert_eq!(poort(""), None);
        assert_eq!(parse_versie("v1.18.2\n"), Some((1, 18)));
        assert_eq!(parse_versie("v1.21.1"), Some((1, 21)));
        assert_eq!(parse_versie("onzin"), None);
    }

    #[test]
    fn speler_tweetalig() {
        let en = speler_html(true, "drone");
        assert!(en.contains(r#"<html lang="en">"#) && en.contains("connecting…") && en.contains("▶ sound on") && !en.contains("{{"));
        let nl = speler_html(false, "drone");
        assert!(nl.contains(r#"<html lang="nl">"#) && nl.contains("verbinden…") && nl.contains("▶ geluid aan"));
    }
}

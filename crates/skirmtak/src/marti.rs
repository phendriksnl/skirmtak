//! Marti-API zoals ATAK/iTAK/WinTAK die verwachten: certificaat-inschrijving (8446), data packages,
//! contacten, groepen, versie en spoorexport (8443, clientcertificaat).

use crate::ca::Ca;
use crate::config::Paths;
use crate::App;
use axum::body::Bytes;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use base64::Engine;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

/// Wie er via TLS binnenkomt (uit het clientcertificaat), door de accept-lus in elk verzoek gezet.
#[derive(Clone, Debug, Default)]
pub struct Peer {
    pub user: Option<String>,
}

type Q = Query<HashMap<String, String>>;

fn text(s: impl Into<String>) -> Response {
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], s.into()).into_response()
}

fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"success": false, "error": msg.into()}))).into_response()
}

/// Inschrijven: gebruikersnaam + wachtwoord, of gebruikersnaam + koppelcode (QR/link). Geeft (gebruiker, code).
/// Hoofdletters in de naam mogen (iOS zet vaak een hoofdletter vooraan).
/// Blokkerend (Argon2): alleen via `basic_auth_code`/`basic_auth` hieronder aanroepen.
fn basic_auth_code_blokkerend(app: &App, headers: &HeaderMap) -> Option<(String, Option<String>)> {
    let h = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let b = h.strip_prefix("Basic ").or_else(|| h.strip_prefix("basic "))?;
    let dec = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b.trim()).ok()?).ok()?;
    let (u, p) = dec.split_once(':')?;
    let u = u.trim();
    // kijkers krijgen geen certificaat
    if let Some(user) = app.db.verify(u, p).or_else(|| app.db.verify(&u.to_lowercase(), p)).filter(|u| !u.is_viewer()) {
        return Some((user.username, None));
    }
    app.db.koppelcode_user(p).filter(|k| k.username.eq_ignore_ascii_case(u)).map(|k| (k.username, Some(p.to_string())))
}

async fn basic_auth_code(app: &Arc<App>, headers: &HeaderMap) -> Option<(String, Option<String>)> {
    headers.get(header::AUTHORIZATION)?;
    let (app, headers) = (app.clone(), headers.clone());
    tokio::task::spawn_blocking(move || basic_auth_code_blokkerend(&app, &headers)).await.ok().flatten()
}

async fn basic_auth(app: &Arc<App>, headers: &HeaderMap) -> Option<String> {
    basic_auth_code(app, headers).await.map(|(u, _)| u)
}

fn base_url(app: &App, headers: &HeaderMap, scheme: &str, default_port: &str) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}:{default_port}", app.cfg.hostname));
    format!("{scheme}://{host}")
}

// ---------- inschrijving (8446) ----------

pub fn enroll_router(app: Arc<App>) -> Router {
    Router::new()
        .route("/Marti/api/tls/config", get(tls_config))
        .route("/Marti/api/tls/signClient", post(sign_client_v1))
        .route("/Marti/api/tls/signClient/", post(sign_client_v1))
        .route("/Marti/api/tls/signClient/v2", post(sign_client_v2))
        .route("/Marti/api/tls/profile/enrollment", get(enrollment_profile))
        .merge(common_routes())
        .with_state(app)
}

async fn tls_config(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if basic_auth(&app, &headers).await.is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    text(format!(
        r#"<ns2:certificateConfig xmlns="http://bbn.com/marti/xml/config" xmlns:ns2="com.bbn.marti.config"><nameEntries><nameEntry name="O" value="{}"/><nameEntry name="OU" value="{}"/></nameEntries></ns2:certificateConfig>"#,
        crate::cot::esc(&app.cfg.ca.organization),
        crate::cot::esc(&app.cfg.ca.org_unit)
    ))
}

async fn sign_client_v1(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if basic_auth(&app, &headers).await.is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    StatusCode::OK.into_response()
}

async fn sign_client_v2(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Q, body: Bytes) -> Response {
    let Some((user, code)) = basic_auth_code(&app, &headers).await else {
        tracing::warn!("enrollment rejected: wrong password");
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let uid = q.get("clientUID").or_else(|| q.get("clientUid")).cloned();
    if uid.as_deref().is_some_and(|u| app.blok.is(u)) {
        tracing::warn!("enrollment for {user} rejected: device {uid:?} is blocked");
        return err(StatusCode::FORBIDDEN, "deze telefoon is geblokkeerd");
    }
    let csr = String::from_utf8_lossy(&body).to_string();
    let issued = match app.ca.sign_csr(&app.db, &csr, &user, uid.as_deref()) {
        Ok(i) => i,
        Err(e) => {
            tracing::warn!("enrollment for {user}: {e:#}");
            return err(StatusCode::BAD_REQUEST, format!("{e:#}"));
        }
    };
    tracing::info!("certificate {} issued to {user} (uid {:?}{})", issued.serial, uid, if code.is_some() { ", pairing code" } else { "" });
    if let Some(c) = code {
        app.db.use_koppelcode(&c);
    }
    let signed = Ca::strip_pem(&issued.cert_pem);
    let ca = Ca::strip_pem(&app.ca.ca_pem);
    let accept = headers.get(header::ACCEPT).and_then(|a| a.to_str().ok()).unwrap_or("");
    // iTAK wil JSON (met text/plain), ATAK XML
    if accept.is_empty() || accept == "*/*" || accept.contains("json") || accept == "text/plain" {
        let body = json!({"signedCert": signed, "ca0": ca, "ca1": ca}).to_string();
        let ct = if accept == "text/plain" { "text/plain" } else { "application/json" };
        ([(header::CONTENT_TYPE, ct)], body).into_response()
    } else {
        (
            [(header::CONTENT_TYPE, "application/xml")],
            format!(r#"<?xml version="1.0" encoding="UTF-8"?><enrollment><signedCert>{signed}</signedCert><ca>{ca}</ca></enrollment>"#),
        )
            .into_response()
    }
}

/// Bij inschrijven (8446, gebruikersnaam/wachtwoord): het profiel van deze speler.
async fn enrollment_profile(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Q) -> Response {
    let Some(user) = basic_auth(&app, &headers).await else { return StatusCode::NO_CONTENT.into_response() };
    let uid = q.iter().find(|(k, _)| k.eq_ignore_ascii_case("clientUid")).map(|(_, v)| v.clone()).unwrap_or_else(|| "*".into());
    if app.blok.is(&uid) {
        return StatusCode::FORBIDDEN.into_response();
    }
    crate::profiel::voor_atak(&app, &user, &uid, None)
}

/// Bij elke verbinding (8443, clientcertificaat): het profiel, als het sinds de vorige keer veranderd is.
async fn connection_profile(State(app): State<Arc<App>>, peer: Option<Extension<Peer>>, Query(q): Q) -> Response {
    let Some(user) = peer.and_then(|p| p.user.clone()) else { return StatusCode::NO_CONTENT.into_response() };
    let get = |n: &str| q.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.clone());
    let uid = get("clientUid").unwrap_or_else(|| "*".into());
    let sinds = get("syncSecago").and_then(|s| s.parse::<i64>().ok());
    if app.blok.is(&uid) {
        return StatusCode::FORBIDDEN.into_response();
    }
    crate::profiel::voor_atak(&app, &user, &uid, sinds)
}

// ---------- Marti (8443, en eventueel anoniem op de webpoort) ----------

pub fn marti_router(app: Arc<App>) -> Router {
    Router::new()
        .route("/Marti/api/clientEndPoints", get(client_endpoints))
        .route("/Marti/api/contacts/all", get(contacts))
        .route("/Marti/api/groups/all", get(groups))
        .route("/Marti/api/groups", get(groups))
        .route("/Marti/api/groups/user", get(groups))
        .route("/Marti/api/groups/groupCacheEnabled", get(|| async { Json(json!({"version":"3","type":"java.lang.Boolean","data":false})) }))
        .route("/Marti/api/cot/xml/{uid}", get(cot_xml))
        .route("/Marti/api/missions", get(missions))
        .route("/Marti/api/missions/invitations", get(missions))
        .route("/Marti/api/device/profile/connection", get(connection_profile))
        .route("/Marti/api/tls/profile/enrollment", get(enrollment_profile))
        .route("/Marti/sync/missionupload", post(mission_upload))
        .route("/Marti/sync/upload", post(sync_upload))
        .route("/Marti/sync/missionquery", get(mission_query))
        .route("/Marti/sync/content", get(content))
        .route("/Marti/sync/search", get(search))
        .route("/Marti/api/sync/search", get(search))
        .route("/Marti/api/sync/metadata/{hash}/tool", put(set_tool).get(get_tool))
        .route("/Marti/vcm", get(|| async { ([(header::CONTENT_TYPE, "application/xml")], "<videoConnections/>") }))
        .route("/Marti/ExportMissionKML", get(export_kml))
        .merge(common_routes())
        .merge(crate::plugins::atak_routes())
        .layer(axum::extract::DefaultBodyLimit::max(200 << 20))
        .with_state(app)
}

fn common_routes() -> Router<Arc<App>> {
    Router::new()
        .route("/Marti/api/version", get(|| async { text(format!("SkirmTAK {}", env!("CARGO_PKG_VERSION"))) }))
        .route("/Marti/api/version/config", get(version_config))
}

fn node_id(app: &App) -> String {
    crate::db::sha256_hex(app.ca.ca_pem.as_bytes())[..32].to_string()
}

async fn version_config(State(app): State<Arc<App>>) -> Response {
    Json(json!({
        "version": "3", "type": "ServerConfig",
        "data": {"version": env!("CARGO_PKG_VERSION"), "api": "3", "hostname": app.cfg.hostname},
        "nodeId": node_id(&app)
    }))
    .into_response()
}

async fn client_endpoints(State(app): State<Arc<App>>) -> Response {
    let data: Vec<_> = app
        .db
        .euds()
        .into_iter()
        .filter(|e| e.callsign.is_some())
        .map(|e| {
            json!({
                "callsign": e.callsign, "uid": e.uid, "username": e.username.unwrap_or_else(|| "anonymous".into()),
                "lastEventTime": e.last_seen, "lastStatus": if e.connected {"Connected"} else {"Disconnected"}
            })
        })
        .collect();
    Json(json!({"version": 3, "type": "com.bbn.marti.remote.ClientEndpoint", "data": data, "nodeId": node_id(&app)})).into_response()
}

async fn contacts(State(app): State<Arc<App>>) -> Response {
    let data: Vec<_> = app
        .db
        .euds()
        .into_iter()
        .map(|e| {
            json!({
                "filterGroups": [], "notes": e.username.unwrap_or_default(), "callsign": e.callsign,
                "team": e.team.unwrap_or_else(|| "Cyan".into()), "role": e.role.unwrap_or_else(|| "Team Member".into()),
                "takv": format!("{} {}", e.platform.unwrap_or_default(), e.version.unwrap_or_default()), "uid": e.uid
            })
        })
        .collect();
    Json(data).into_response()
}

async fn groups(State(app): State<Arc<App>>, peer: Option<Extension<Peer>>) -> Response {
    let user = peer.and_then(|p| p.0.user);
    let groups = crate::hub::effective_groups(&user.and_then(|u| app.db.user(&u)).map(|u| u.groups).unwrap_or_default());
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut data = vec![];
    for (i, g) in groups.iter().enumerate() {
        for dir in ["IN", "OUT"] {
            data.push(json!({"name": g, "direction": dir, "created": now, "type": "SYSTEM", "bitpos": i + 2, "active": true, "description": ""}));
        }
    }
    Json(json!({"version": "3", "type": "com.bbn.marti.remote.groups.Group", "data": data, "nodeId": node_id(&app)})).into_response()
}

async fn cot_xml(State(app): State<Arc<App>>, Path(uid): Path<String>) -> Response {
    match app.db.latest_cot(&uid) {
        Some(x) => ([(header::CONTENT_TYPE, "application/xml")], x).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn missions(State(app): State<Arc<App>>) -> Response {
    Json(json!({"version": "3", "type": "Mission", "data": [], "nodeId": node_id(&app)})).into_response()
}

// ---------- bestanden / data packages ----------

/// Bestand opslaan onder zijn sha256 in `bestanden/`.
pub fn store_file(app: &App, data: &[u8], name: &str, mime: &str, uploader: Option<&str>, creator_uid: Option<&str>, keywords: &str) -> anyhow::Result<String> {
    let hash = crate::db::sha256_hex(data);
    let dir = app.cfg.files_dir();
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(&hash), data)?;
    app.db.add_file(&hash, name, mime, data.len() as i64, uploader, creator_uid, keywords)?;
    tracing::info!("file {name} ({} bytes) uploaded by {}", data.len(), uploader.unwrap_or("anonymous"));
    Ok(hash)
}

fn safe_name(s: &str) -> String {
    let n: String = s.chars().filter(|c| !matches!(c, '/' | '\\' | '\0' | '"')).take(200).collect();
    if n.is_empty() {
        "bestand".into()
    } else {
        n
    }
}

async fn mission_upload(State(app): State<Arc<App>>, peer: Option<Extension<Peer>>, headers: HeaderMap, Query(q): Q, mut mp: Multipart) -> Response {
    let user = peer.and_then(|p| p.0.user);
    let mut data = None;
    let mut fname = q.get("filename").cloned();
    while let Ok(Some(field)) = mp.next_field().await {
        if field.name() == Some("assetfile") || data.is_none() {
            if fname.is_none() {
                fname = field.file_name().map(str::to_string);
            }
            match field.bytes().await {
                Ok(b) => data = Some(b),
                Err(e) => return err(StatusCode::BAD_REQUEST, e.to_string()),
            }
        }
    }
    let Some(data) = data else { return err(StatusCode::BAD_REQUEST, "geen bestand") };
    let name = safe_name(&fname.unwrap_or_else(|| "datapackage.zip".into()));
    let mime = if name.ends_with(".zip") { "application/x-zip-compressed" } else { "application/octet-stream" };
    let creator = q.get("creatorUid").or_else(|| q.get("CreatorUid")).map(String::as_str); // iTAK: CreatorUid
    match store_file(&app, &data, &name, mime, user.as_deref(), creator, "missionpackage") {
        Ok(hash) => {
            if q.get("hash").is_some_and(|h| !h.eq_ignore_ascii_case(&hash)) {
                tracing::warn!("hash of {name} differs from what the client reported");
            }
            text(format!("{}/Marti/sync/content?hash={hash}", base_url(&app, &headers, "https", "8443")))
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn sync_upload(State(app): State<Arc<App>>, peer: Option<Extension<Peer>>, headers: HeaderMap, Query(q): Q, body: Bytes) -> Response {
    let user = peer.and_then(|p| p.0.user);
    let name = safe_name(q.get("name").map(String::as_str).unwrap_or("upload"));
    let mime = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").to_string();
    let kw = q.get("keywords").cloned().unwrap_or_default();
    match store_file(&app, &body, &name, &mime, user.as_deref(), q.get("creatorUid").map(String::as_str), &kw) {
        Ok(hash) => Json(file_json(&app.db.file(&hash).unwrap())).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn mission_query(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Q) -> Response {
    match q.get("hash").and_then(|h| app.db.file(h)) {
        Some(f) => text(format!("{}/Marti/sync/content?hash={}", base_url(&app, &headers, "https", "8443"), f.hash)),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn content(State(app): State<Arc<App>>, Query(q): Q) -> Response {
    let Some(f) = q.get("hash").and_then(|h| app.db.file(h)) else { return StatusCode::NOT_FOUND.into_response() };
    match tokio::fs::read(app.cfg.files_dir().join(&f.hash)).await {
        Ok(d) => (
            [
                (header::CONTENT_TYPE, f.mime.clone()),
                (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", f.name)),
            ],
            d,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Zoals TAK Server/OTS (getallen als tekst). ATAK (MissionPackageQueryResult) leest `PrimaryKey` met `getInt`
/// (tekst met cijfers mag) en verwerpt bij een fout de héle lijst; `SubmissionDateTime` met milliseconden.
/// Geen `null`-velden.
fn file_json(f: &crate::db::FileRow) -> serde_json::Value {
    let pk = i64::from_str_radix(f.hash.get(..7).unwrap_or("0"), 16).unwrap_or(0);
    let tijd = match f.created.strip_suffix('Z') {
        Some(t) if !t.contains('.') => format!("{t}.000Z"),
        _ => f.created.clone(),
    };
    json!({
        "UID": f.hash, "Name": f.name, "Hash": f.hash, "PrimaryKey": pk.to_string(), "SubmissionDateTime": tijd,
        "SubmissionUser": f.uploader.clone().unwrap_or_else(|| "anonymous".into()),
        "CreatorUid": f.creator_uid.clone().unwrap_or_else(|| "SKIRMTAK-HQ".into()),
        // als array, zoals TAK Server (iTAK); ATAK leest het met getString en dat gaat ook goed
        "Keywords": [if f.keywords.is_empty() { "missionpackage".to_string() } else { f.keywords.clone() }],
        "MIMEType": f.mime, "Size": f.size.to_string(), "Expiration": -1, "EXPIRATION": "-1", "Tool": f.tool
    })
}

async fn search(State(app): State<Arc<App>>, Query(q): Q) -> Response {
    let kw = q.get("keywords").filter(|k| !k.is_empty() && *k != "missionpackage");
    let files = app.db.files(kw.map(String::as_str), q.get("tool").map(|t| t != "private").unwrap_or(true));
    let results: Vec<_> = files.iter().map(file_json).collect();
    Json(json!({"resultCount": results.len(), "results": results})).into_response()
}

async fn set_tool(State(app): State<Arc<App>>, Path(hash): Path<String>, body: String) -> StatusCode {
    let tool = if body.trim() == "private" { "private" } else { "public" };
    if app.db.set_file_tool(&hash, tool) {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn get_tool(State(app): State<Arc<App>>, Path(hash): Path<String>) -> Response {
    match app.db.file(&hash) {
        Some(f) => text(f.tool),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---------- spoorexport ----------

#[derive(Deserialize)]
struct KmlQuery {
    uid: String,
    #[serde(rename = "startTime")]
    start: Option<String>,
    #[serde(rename = "endTime")]
    end: Option<String>,
}

pub fn track_kml(name: &str, pts: &[(String, f64, f64)]) -> String {
    let esc = crate::cot::esc;
    let whens: String = pts.iter().map(|(t, _, _)| format!("<when>{}</when>", esc(t))).collect();
    let coords: String = pts.iter().map(|(_, la, lo)| format!("<gx:coord>{lo} {la} 0</gx:coord>")).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2"><Document><name>{n}</name><Placemark><name>{n}</name><gx:Track>{whens}{coords}</gx:Track></Placemark></Document></kml>"#,
        n = esc(name)
    )
}

async fn export_kml(State(app): State<Arc<App>>, Query(q): Query<KmlQuery>) -> Response {
    let pts = app.db.track(&q.uid, q.start.as_deref(), q.end.as_deref());
    if pts.is_empty() {
        return err(StatusCode::NOT_FOUND, format!("geen spoor voor {}", q.uid));
    }
    (
        [
            (header::CONTENT_TYPE, "application/vnd.google-earth.kml+xml".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.kml\"", safe_name(&q.uid))),
        ],
        track_kml(&q.uid, &pts),
    )
        .into_response()
}

#[cfg(test)]
mod atak_tests {
    use super::*;

    /// Zoals ATAK's MissionPackageQueryResult.fromJSON: PrimaryKey met getInt, verplichte strings, isValid().
    #[test]
    fn zoekresultaat_is_leesbaar_voor_atak() {
        let f = crate::db::FileRow {
            hash: "a7e9348037c6dc730d90c5c81114a1bdb392b0e81ded2b2789b66e44f25eafb0".into(),
            name: "kaart-balls-and-arrows-lelystad.zip".into(),
            mime: "application/x-zip-compressed".into(),
            size: 16206295,
            uploader: None,
            creator_uid: None,
            keywords: "kaartpakket".into(),
            tool: "public".into(),
            created: "2026-12-20T06:45:46Z".into(),
        };
        let j = file_json(&f);
        // Android org.json getInt/getLong accepteert tekst met cijfers
        let pk: i64 = j["PrimaryKey"].as_str().unwrap().parse().expect("PrimaryKey must be a number");
        assert!((0..=i32::MAX as i64).contains(&pk));
        for k in ["UID", "Name", "Hash", "SubmissionDateTime", "SubmissionUser", "CreatorUid", "MIMEType"] {
            assert!(j[k].as_str().is_some_and(|s| !s.is_empty()), "{k}");
        }
        assert_eq!(j["Keywords"][0], "kaartpakket");
        assert_eq!(j["SubmissionDateTime"], "2026-12-20T06:45:46.000Z");
        assert_eq!(j["Size"].as_str().unwrap().parse::<i64>().unwrap(), 16206295);
    }
}

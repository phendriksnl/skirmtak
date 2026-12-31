//! Webpoort: de ingebakken webapp (egui/WebAssembly), de JSON-API voor beheer en commandopost,
//! WebSockets voor live (en vertraagd openbaar) beeld, en een REST-API in FreeTAKServer-stijl.

use crate::config::Paths;
use crate::cot::{self, Event};
use crate::cot::haversine_m;
use crate::hub::{shares, Envelope, ALL};
use crate::App;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Multipart, Path, Query, RawQuery, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use skirmtak_api::i18n::{vertaal, vertaalf};
use skirmtak_api::*;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const HQ_UID: &str = "SKIRMTAK-HQ";
pub(crate) const COOKIE: &str = "pp_sessie";

#[derive(rust_embed::RustEmbed)]
#[folder = "../skirmtak-ui/dist"]
struct Assets;

// ---------- authenticatie ----------

/// Ingelogde gebruiker (sessiecookie, Bearer-sessie, API-token of vertrouwde proxyheader).
pub struct Auth(pub User);
/// Ingelogde beheerder.
pub struct Admin(pub User);

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

fn user_from_headers(app: &App, headers: &HeaderMap) -> Option<User> {
    if let Some(t) = cookie(headers, COOKIE) {
        if let Some(u) = app.db.session_user(&t) {
            return Some(u);
        }
    }
    if let Some(b) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")) {
        let b = b.trim();
        if let Some(u) = app.db.session_user(b) {
            return Some(u);
        }
        if let Some(u) = api_user(app, b) {
            return Some(u);
        }
    }
    let h = &app.cfg.web.proxy_user_header;
    if !h.is_empty() {
        if let Some(name) = headers.get(h.as_str()).and_then(|v| v.to_str().ok()) {
            return app.db.user(name).filter(|u| u.active);
        }
    }
    None
}

/// Logged-in user from cookie/header, or `?token=`.
#[allow(dead_code)]
pub fn user_for(app: &App, headers: &HeaderMap, query: Option<&str>) -> Option<User> {
    user_from_headers(app, headers).or_else(|| user_from_query(app, query))
}

/// `?token=` (sessie) voor WebSockets en downloadlinks, waar geen header mee kan.
fn user_from_query(app: &App, query: Option<&str>) -> Option<User> {
    let t = query?.split('&').find_map(|kv| kv.strip_prefix("token="))?;
    app.db.session_user(t).or_else(|| api_user(app, t))
}

/// Gebruiker achter een API-token: beheerder, ziet alles.
pub fn api_user(app: &App, token: &str) -> Option<User> {
    let name = app.db.api_token_name(token)?;
    Some(User { username: format!("api:{name}"), role: "admin".into(), groups: vec![ALL.into()], active: true, created: String::new() })
}

impl FromRequestParts<Arc<App>> for Auth {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, Self::Rejection> {
        let u = user_from_headers(app, &parts.headers)
            .or_else(|| user_from_query(app, parts.uri.query()))
            .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "niet ingelogd"))?;
        if u.is_viewer() && !viewer_allowed(&parts.method, parts.uri.path()) {
            return Err(err(StatusCode::FORBIDDEN, "kijkmodus: alleen bekijken"));
        }
        Ok(Auth(u))
    }
}

/// Kijkers mogen alleen lezen, en niets met sleutels of certificaten (pakketten, tokens, bestanden).
fn viewer_allowed(method: &axum::http::Method, path: &str) -> bool {
    if path == "/api/logout" {
        return true;
    }
    method == axum::http::Method::GET
        && !path.ends_with("/package")
        && path != "/api/enrollment-package"
        && !path.starts_with("/api/tokens")
        && !path.starts_with("/api/files/")
        && !path.ends_with("/pakket")
        && !path.ends_with("/itak")
}

impl FromRequestParts<Arc<App>> for Admin {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, Self::Rejection> {
        let Auth(u) = Auth::from_request_parts(parts, app).await?;
        if u.can_view() {
            Ok(Admin(u))
        } else {
            Err(err(StatusCode::FORBIDDEN, "alleen voor beheerders"))
        }
    }
}

pub(crate) fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"error": msg.into()}))).into_response()
}

pub(crate) fn bad(e: impl std::fmt::Display) -> Response {
    err(StatusCode::BAD_REQUEST, e.to_string())
}

pub(crate) fn ok() -> Response {
    Json(json!({"ok": true})).into_response()
}

// ---------- router ----------

pub fn router(app: Arc<App>) -> Router {
    let mut r = Router::new()
        .route("/api/status", get(status))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/clients", get(clients))
        .route("/api/clients/{id}/kick", post(kick))
        .route("/api/euds", get(euds))
        .route("/api/setup", get(setup_info).post(setup))
        .route("/api/users", get(users).post(add_user))
        .route("/api/users/bulk", post(bulk_users))
        .route("/api/users/{u}", delete(delete_user).patch(update_user))
        .route("/api/users/{u}/password", post(reset_password))
        .route("/api/users/{u}/rename", post(rename_user))
        .route("/api/users/{u}/package", get(user_package))
        .route("/api/users/{u}/itak", get(user_itak))
        .route("/api/me/itak", get(my_itak))
        .route("/api/me/package", get(my_package))
        .route("/api/me/password", post(my_password))
        .route("/api/me/profiel", get(my_profiel).put(set_my_profiel))
        .route("/api/me/avatar", post(upload_my_avatar).layer(axum::extract::DefaultBodyLimit::max(2 << 20)))
        .route("/avatar", get(avatar_upload_html))
        .route("/api/avatar/{username}", get(serve_avatar))
        .route("/api/spelerprofielen", get(profielen_lijst))
        .route("/api/spelerprofielen/{username}", get(profiel_een).put(set_profiel_admin))
        .route("/speler/{username}", get(speler_kaart_html))
        .route("/team", get(team_publiek_html))
        .route("/welkom", get(welkom_html))
        .route("/todo", get(todo_html))
        .route("/api/todo", get(todo_lijst_api).post(todo_add_api))
        .route("/api/todo/{id}/status", post(todo_status_api))
        .route("/api/todo/{id}", axum::routing::delete(todo_delete_api))
        .route("/aanvraag", get(aanvraag_pagina))
        .route("/api/aanvraag", post(nieuwe_aanvraag_api))
        .route("/api/aanvragen", get(aanvragen_lijst))
        .route("/api/aanvragen/{id}/goedkeuren", post(aanvraag_goedkeuren))
        .route("/api/aanvragen/{id}/afwijzen", post(aanvraag_afwijzen))
        .route("/api/rollen", get(rollen_lijst))
        .route("/api/rollen/{rol}", axum::routing::put(rollen_opslaan))
        .route("/api/wallboards", get(wallboards_get).put(wallboards_put))
        .route("/api/lifestate", get(lifestate_get))
        .route("/api/me/status", post(lifestate_me_set))
        .route("/api/me/location", post(me_location_post))
        .route("/api/users/{u}/status", post(lifestate_user_set))
        .route("/api/checklists", get(checklist_get).post(checklist_post))
        .route("/api/checklists/{id}/toggle", post(checklist_toggle_post))
        .route("/api/checklists/{id}", axum::routing::delete(checklist_delete_api))
        .route("/wallboard", get(wallboard_kiosk_default))
        .route("/wallboard/{scherm}", get(wallboard_kiosk_html))
        .route("/api/enrollment-package", get(enrollment_package))
        .route("/api/koppel", post(koppel_nieuw))
        .route("/koppel/{code}", get(koppel_pagina))
        .route("/koppel/{code}/atak.zip", get(koppel_atak))
        .route("/koppel/{code}/itak.zip", get(koppel_itak))
        .route("/api/certs", get(certs))
        .route("/api/certs/{serial}/revoke", post(revoke))
        .route("/api/files", get(files).post(upload))
        .route("/api/files/{hash}", get(file_content).delete(delete_file))
        .route("/api/files/{hash}/zip", get(file_zip_list))
        .route("/api/chat", post(chat))
        .route("/api/marker", post(marker))
        .route("/api/emergency", post(emergency))
        .route("/api/sos", get(crate::sos::lijst))
        .route("/api/sos/{id}/{actie}", post(crate::sos::wijzig))
        .route("/api/delete", post(delete_item))
        .route("/api/track/{uid}", get(track))
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/restart", post(restart))
        .merge(crate::update::router())
        .merge(crate::evenement::router())
        .merge(crate::gast::router())
        .merge(crate::ingest::router())
        .merge(crate::iroh_net::router())
        .merge(crate::zenoh_bus::router())
        .merge(crate::scripts::router())
        .route("/api/tokens", get(tokens).post(new_token))
        .route("/api/tokens/{name}", delete(delete_token))
        .route("/api/live", get(live))
        .route("/api/kaartpakketten", get(kaart_lijst))
        .route("/api/kaartpakketten/{slug}/luchtfoto", post(kaart_luchtfoto))
        .route("/api/kaartpakketten/{slug}/pakket", get(kaart_pakket))
        .route("/api/kaartpakketten/{slug}/objecten", get(kaart_objecten))
        .route("/api/kaartpakketten/{slug}/publiceer", post(kaart_publiceer))
        .route("/tegels/veld/{slug}/{z}/{x}/{y}", get(veld_tegel))
        .route("/api/mesh", get(mesh_status))
        .route("/api/meshcore", get(meshcore_status))
        .route("/api/mumble", get(mumble_status))
        .route("/api/mumble/move", post(mumble_move))
        .route("/api/mumble/mute", post(mumble_mute))
        .route("/api/mumble/kick", post(mumble_kick))
        .route("/api/mumble/pmr_spreken", post(mumble_pmr_spreken))
        .route("/api/mesh/send", post(mesh_send))
        .route("/api/pmr/status", get(pmr_status))
        .route("/api/pmr/transcript", post(pmr_transcript))
        .route("/api/pmr/recordings", get(pmr_recordings))
        .route("/api/pmr/recordings/{name}", get(pmr_recording).delete(pmr_delete))
        .route("/api/pmr/listen", get(pmr_listen))
        .route("/api/public/live", get(public_live))
        .route("/api/public/summary", get(public_summary))
        .route("/api/live/queries", get(live_queries))
        .route("/publiek", get(publiek_pagina))
        // FreeTAKServer-compatibele REST-API (Bearer API-token)
        .route("/ManageChat/postChatToAll", post(fts_chat))
        .route("/ManageGeoObject/postGeoObject", post(fts_geo))
        .route("/ManageEmergency/postEmergency", post(fts_emergency))
        .route("/ManageEmergency/deleteEmergency", delete(fts_delete_emergency))
        .route("/ManageEmergency/getEmergency", get(fts_get_emergency))
        .route("/ManagePresence/postPresence", post(fts_presence))
        .merge(crate::team::routes())
        .merge(crate::prik::routes())
        .merge(crate::video::routes())
        .merge(crate::federatie::routes())
        .merge(crate::plugins::routes())
        .merge(crate::ideeen::routes())
        .merge(crate::events::routes())
        .merge(crate::mqtt::routes())
        .merge(crate::profiel::routes())
        .merge(crate::terug::routes())
        .merge(crate::blok::routes())
        .merge(crate::metrics::routes())
        .route("/api/cot", post(raw_cot))
        .fallback(get(asset))
        .with_state(app.clone());
    if app.cfg.web.marti_anonymous {
        r = r.merge(crate::marti::marti_router(app));
    }
    r
}

async fn asset(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if path == "skirmtak-ui_bg.wasm" {
        if let Some(f) = Assets::get("skirmtak-ui_bg.wasm.gz") {
            return (
                [
                    (header::CONTENT_TYPE, "application/wasm"),
                    (header::CONTENT_ENCODING, "gzip"),
                    (header::VARY, "Accept-Encoding"),
                ],
                f.data,
            )
                .into_response();
        }
    }
    match Assets::get(path).or_else(|| (!path.contains('.')).then(|| Assets::get("index.html")).flatten()) {
        Some(f) => ([(header::CONTENT_TYPE, f.metadata.mimetype().to_string())], f.data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---------- status en login ----------

async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> Json<Status> {
    Json(Status {
        version: env!("CARGO_PKG_VERSION").into(),
        hostname: app.cfg.hostname.clone(),
        started: app.started.clone(),
        clients: app.hub.clients().len(),
        users: app.db.users().len(),
        files: app.db.files(None, false).len(),
        me: user_from_headers(&app, &headers),
        ports: app.cfg.listen.clone(),
        fields: app.cfg.web.fields.clone(),
        restart_needed: app.restart_needed.load(Ordering::Relaxed),
        login_hint: app.cfg.web.login_hint.clone(),
        naam: app.cfg.web.naam.clone(),
    })
}

async fn login(State(app): State<Arc<App>>, Json(req): Json<LoginRequest>) -> Response {
    let Some(u) = app.db.verify_los(&req.username, &req.password, false).await else {
        tracing::warn!("web login {} rejected", req.username);
        return err(StatusCode::UNAUTHORIZED, "onbekende gebruiker of fout wachtwoord");
    };
    let token = app.db.new_session(&u.username, 24 * 7);
    let c = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", 7 * 86400);
    ([(header::SET_COOKIE, c)], Json(json!({"user": u, "token": token}))).into_response()
}

async fn logout(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(t) = cookie(&headers, COOKIE) {
        app.db.end_session(&t);
    }
    ([(header::SET_COOKIE, format!("{COOKIE}=; Path=/; Max-Age=0"))], ok()).into_response()
}

// ---------- verbindingen en apparaten ----------

async fn clients(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<ClientInfo>> {
    Json(app.hub.clients())
}

async fn kick(State(app): State<Arc<App>>, Admin(a): Admin, Path(id): Path<u64>) -> Response {
    tracing::info!("{} closes connection {id}", a.username);
    app.hub.kick(id);
    ok()
}

async fn euds(State(app): State<Arc<App>>, Auth(_): Auth) -> Json<Vec<Eud>> {
    Json(app.db.euds())
}

// ---------- gebruikers ----------

fn random_password() -> String {
    use rand::Rng;
    const W: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut r = rand::thread_rng();
    (0..12).map(|i| if i % 4 == 3 && i < 11 { '-' } else { W[r.gen_range(0..W.len())] as char }).collect()
}

fn credentials(app: &App, username: &str, password: String) -> Credentials {
    let quick = crate::package::quick_connect(app, username, &password);
    let en = app.cfg.en();
    let welcome = vertaalf(
        en,
        "Welkom bij SkirmTAK!\n\nATAK/iTAK: server {0}, poort {1}, SSL, \"enroll for client certificate\".\nGebruikersnaam: {2}\nWachtwoord: {3}\n\nOf scan de QR-code in ATAK (Network Preferences → Quick Connect).\nCallsign = gebruikersnaam in kleine letters.",
        &[&app.cfg.hostname, &app.cfg.listen.cot_tls.rsplit(':').next().unwrap_or("8089"), &username, &password],
    );
    Credentials { username: username.into(), password, quick_connect: quick, itak_qr: crate::package::itak_qr(app), welcome }
}

async fn users(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<User>> {
    Json(app.db.users())
}

async fn add_user(State(app): State<Arc<App>>, Admin(a): Admin, Json(n): Json<NewUser>) -> Response {
    let pw = if n.password.is_empty() { random_password() } else { n.password.clone() };
    if let Err(e) = app.db.add_user(&n.username, &pw, &n.role, &n.groups) {
        return bad(e);
    }
    tracing::info!("{} creates user {} ({})", a.username, n.username, n.role);
    Json(credentials(&app, &n.username, pw)).into_response()
}

async fn update_user(State(app): State<Arc<App>>, Admin(a): Admin, Path(u): Path<String>, Json(up): Json<UpdateUser>) -> Response {
    if app.db.user(&u).is_none() {
        return err(StatusCode::NOT_FOUND, "onbekende gebruiker");
    }
    if a.username == u && (up.active == Some(false) || up.role.as_deref() == Some("user")) {
        return bad("je kunt jezelf niet uitzetten of je beheerrechten afnemen");
    }
    if let Err(e) = app.db.update_user(&u, up.role.as_deref(), up.groups.as_deref(), up.active) {
        return bad(e);
    }
    // nieuwe groepen of uitgezet: opnieuw laten verbinden
    if up.groups.is_some() || up.active == Some(false) {
        app.hub.kick_user(&u);
    }
    ok()
}

async fn delete_user(State(app): State<Arc<App>>, Admin(a): Admin, Path(u): Path<String>) -> Response {
    if a.username == u {
        return bad("je kunt jezelf niet verwijderen");
    }
    if let Err(e) = app.db.delete_user(&u) {
        return bad(e);
    }
    let n = app.hub.kick_user(&u);
    tracing::info!("{} deletes user {u} (certificates revoked, {n} connections closed)", a.username);
    ok()
}

#[derive(serde::Deserialize)]
struct Hernoem {
    nieuw: String,
}

/// Gebruikersnaam wijzigen; open verbindingen worden verbroken en komen terug onder de nieuwe naam.
async fn rename_user(State(app): State<Arc<App>>, Admin(a): Admin, Path(u): Path<String>, Json(h): Json<Hernoem>) -> Response {
    let nieuw = h.nieuw.trim().to_lowercase();
    if let Err(e) = app.db.rename_user(&u, &nieuw) {
        return bad(e);
    }
    let n = app.hub.kick_user(&u);
    tracing::info!("{} renames user {u} → {nieuw} ({n} connections reset)", a.username);
    ok()
}

async fn reset_password(State(app): State<Arc<App>>, Admin(_): Admin, Path(u): Path<String>) -> Response {
    let pw = random_password();
    match app.db.set_password(&u, &pw) {
        Ok(()) => Json(credentials(&app, &u, pw)).into_response(),
        Err(e) => bad(e),
    }
}

#[derive(serde::Deserialize)]
struct PasswordChange {
    old: String,
    new: String,
}

async fn my_password(State(app): State<Arc<App>>, Auth(u): Auth, Json(p): Json<PasswordChange>) -> Response {
    if p.new.len() < 8 {
        return bad("nieuw wachtwoord: minstens 8 tekens");
    }
    if app.db.verify_los(&u.username, &p.old, false).await.is_none() {
        return err(StatusCode::FORBIDDEN, "huidig wachtwoord klopt niet");
    }
    match app.db.set_password(&u.username, &p.new) {
        Ok(()) => ok(),
        Err(e) => bad(e),
    }
}

fn zip_response(name: &str, data: Vec<u8>) -> Response {
    (
        [(header::CONTENT_TYPE, "application/zip".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))],
        data,
    )
        .into_response()
}

async fn user_package(State(app): State<Arc<App>>, Admin(a): Admin, Path(u): Path<String>) -> Response {
    if app.db.user(&u).is_none() {
        return err(StatusCode::NOT_FOUND, "onbekende gebruiker");
    }
    tracing::info!("{} creates connection package for {u}", a.username);
    match crate::package::connection_package(&app, &u) {
        Ok(z) => zip_response(&format!("skirmtak-{u}.zip"), z),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn my_package(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    if u.username.starts_with("api:") {
        return bad("niet voor API-tokens");
    }
    match crate::package::connection_package(&app, &u.username) {
        Ok(z) => zip_response(&format!("skirmtak-{}.zip", u.username), z),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn user_itak(State(app): State<Arc<App>>, Admin(a): Admin, Path(u): Path<String>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkers kunnen geen pakketten maken");
    }
    if app.db.user(&u).is_none() {
        return err(StatusCode::NOT_FOUND, "onbekende gebruiker");
    }
    tracing::info!("{} creates iTAK package for {u}", a.username);
    match crate::package::itak_package(&app, &u) {
        Ok(z) => zip_response(&format!("skirmtak-{u}-itak.zip"), z),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn my_itak(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    if u.username.starts_with("api:") || u.is_viewer() {
        return bad("niet voor API-tokens of kijkers");
    }
    match crate::package::itak_package(&app, &u.username) {
        Ok(z) => zip_response(&format!("skirmtak-{}-itak.zip", u.username), z),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ---------- telefoon koppelen (QR, link) ----------

/// Basis-URL zoals de browser de server ziet (achter Caddy: X-Forwarded-Proto).
pub(crate) fn web_basis(app: &App, headers: &HeaderMap) -> String {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).map(str::to_string).unwrap_or_else(|| app.cfg.hostname.clone());
    let proto = headers.get("x-forwarded-proto").and_then(|h| h.to_str().ok()).unwrap_or(if host.contains(':') { "http" } else { "https" });
    format!("{proto}://{host}")
}

fn koppeling(app: &App, headers: &HeaderMap, username: &str, code: &str, exp: i64, keer: i64) -> Koppeling {
    let enc = |s: &str| -> String {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    };
    Koppeling {
        username: username.into(),
        code: code.into(),
        verloopt: chrono::DateTime::from_timestamp(exp, 0)
            .unwrap_or_default()
            .with_timezone(&chrono::Local)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        keer,
        server: app.cfg.hostname.clone(),
        poort: crate::package::tls_poort(app),
        atak_qr: format!("tak://com.atakmap.app/enroll?host={}&username={}&token={}", enc(&app.cfg.hostname), enc(username), enc(code)),
        itak_qr: crate::package::itak_qr(app),
        link: format!("{}/koppel/{code}", web_basis(app, headers)),
        publiek_cert: app.cfg.ca.public_cert.is_some(),
        mumble: mumble_link(app, username),
    }
}

async fn koppel_nieuw(State(app): State<Arc<App>>, headers: HeaderMap, Auth(u): Auth, Json(v): Json<KoppelVraag>) -> Response {
    if u.is_viewer() || u.username.starts_with("api:") && v.username.is_empty() {
        return err(StatusCode::FORBIDDEN, "kijkers kunnen geen telefoon koppelen");
    }
    let wie = if v.username.is_empty() { u.username.clone() } else { v.username.to_lowercase() };
    if wie != u.username && !u.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen beheerders kunnen een ander koppelen");
    }
    match app.db.user(&wie) {
        Some(t) if t.active && !t.is_viewer() => {}
        Some(_) => return bad("dit account is uitgezet of een kijker"),
        None => return err(StatusCode::NOT_FOUND, "onbekende gebruiker"),
    }
    let uren = v.uren.unwrap_or(24).clamp(1, 24 * 14);
    let keer = v.keer.unwrap_or(3).clamp(1, 20);
    match app.db.new_koppelcode(&wie, uren, keer) {
        Ok((code, exp)) => {
            tracing::info!("{} creates pairing code for {wie} ({uren} h, {keer}×)", u.username);
            Json(koppeling(&app, &headers, &wie, &code, exp, keer)).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Taal van een pagina voor de browser: `?lang=en|nl` gaat voor, anders `Accept-Language`,
/// en zonder `Accept-Language` `standaard` (de taal van de server, `language`).
pub(crate) fn taal_engels(standaard: bool, headers: &HeaderMap, query: Option<&str>) -> bool {
    for (k, v) in query.unwrap_or("").split('&').filter_map(|d| d.split_once('=')) {
        if k == "lang" {
            if v.starts_with("en") {
                return true;
            }
            if v.starts_with("nl") {
                return false;
            }
        }
    }
    match headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok()).map(str::trim).filter(|h| !h.is_empty() && *h != "*") {
        Some(h) => skirmtak_api::i18n::accept_engels(h),
        None => standaard,
    }
}

fn koppel_fout(en: bool) -> Response {
    let inhoud = format!(
        "<h1>{}</h1><p>{}</p>",
        vertaal(en, "Deze koppellink werkt niet meer"),
        vertaal(en, "Hij is verlopen of al te vaak gebruikt. Vraag een nieuwe aan de beheerder, of maak er zelf een in de webapp: <b>Mijn account → 📱 Telefoon koppelen</b>.")
    );
    let html = pagina(en, vertaal(en, "Link verlopen"), &inhoud);
    (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}

async fn koppel_pakket(app: Arc<App>, en: bool, code: String, itak: bool) -> Response {
    let Some(u) = app.db.koppelcode_user(&code) else { return koppel_fout(en) };
    let r = if itak { crate::package::itak_package(&app, &u.username) } else { crate::package::connection_package(&app, &u.username) };
    match r {
        Ok(z) => {
            app.db.use_koppelcode(&code);
            tracing::info!("pairing link: {} package for {}", if itak { "iTAK" } else { "ATAK" }, u.username);
            let naam = if itak { format!("skirmtak-{}-itak.zip", u.username) } else { format!("skirmtak-{}.zip", u.username) };
            let mut r = zip_response(&naam, z);
            r.headers_mut().insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
            r
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn koppel_atak(State(app): State<Arc<App>>, headers: HeaderMap, RawQuery(q): RawQuery, Path(code): Path<String>) -> Response {
    let en = taal_engels(app.cfg.en(), &headers, q.as_deref());
    koppel_pakket(app, en, code, false).await
}

async fn koppel_itak(State(app): State<Arc<App>>, headers: HeaderMap, RawQuery(q): RawQuery, Path(code): Path<String>) -> Response {
    let en = taal_engels(app.cfg.en(), &headers, q.as_deref());
    koppel_pakket(app, en, code, true).await
}

/// QR-code als inline SVG.
fn qr_svg(tekst: &str) -> String {
    let Ok(code) = qrcode::QrCode::new(tekst.as_bytes()) else { return String::new() };
    let w = code.width();
    let kleuren = code.to_colors();
    let mut pad = String::new();
    for y in 0..w {
        for x in 0..w {
            if kleuren[y * w + x] == qrcode::Color::Dark {
                pad.push_str(&format!("M{} {}h1v1h-1z", x + 4, y + 4));
            }
        }
    }
    let n = w + 8;
    format!(r##"<svg class="qr" viewBox="0 0 {n} {n}" xmlns="http://www.w3.org/2000/svg" shape-rendering="crispEdges"><rect width="{n}" height="{n}" fill="#fff"/><path d="{pad}" fill="#000"/></svg>"##)
}

fn pagina(en: bool, titel: &str, inhoud: &str) -> String {
    format!(
        r#"<!doctype html><html lang="{taal}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="robots" content="noindex"><title>{titel} · SkirmTAK</title><style>
body{{font-family:system-ui,-apple-system,sans-serif;background:#16181c;color:#e6e6e6;margin:0;padding:16px;max-width:760px;margin:auto;line-height:1.45}}
h1{{font-size:1.4em}} h2{{font-size:1.15em;margin-top:0}} a{{color:#7fb4ff}}
.kaart{{background:#22252b;border-radius:10px;padding:14px 16px;margin:14px 0}}
.knop{{display:inline-block;background:#2f6fde;color:#fff;text-decoration:none;padding:11px 16px;border-radius:8px;margin:4px 6px 4px 0;font-weight:600}}
.knop.grijs{{background:#3a3e46}} .qr{{width:210px;height:210px;border-radius:6px}} .rij{{display:flex;gap:18px;flex-wrap:wrap;align-items:flex-start}}
code{{background:#30343b;padding:2px 6px;border-radius:4px;font-size:1.05em;user-select:all}} small,.zwak{{color:#9aa0a8}} .let{{color:#f0be3c}}
ol{{padding-left:20px}} li{{margin:4px 0}}
</style></head><body>{inhoud}</body></html>"#,
        taal = if en { "en" } else { "nl" },
        titel = crate::cot::esc(titel)
    )
}

async fn koppel_pagina(State(app): State<Arc<App>>, headers: HeaderMap, RawQuery(q): RawQuery, Path(code): Path<String>) -> Response {
    let en = taal_engels(app.cfg.en(), &headers, q.as_deref());
    let Some(u) = app.db.koppelcode_user(&code) else { return koppel_fout(en) };
    let (_, exp, keer) = app.db.koppelcode_info(&code).unwrap_or_default();
    let k = koppeling(&app, &headers, &u.username, &code.trim().to_lowercase(), exp, keer);
    let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], koppel_html(&app, &k, en, exp)).into_response();
    r.headers_mut().insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    r.headers_mut().insert("referrer-policy", "no-referrer".parse().unwrap());
    r
}

/// De koppelpagina (Nederlands of Engels).
fn koppel_html(app: &App, k: &Koppeling, en: bool, exp: i64) -> String {
    let e = crate::cot::esc;
    let verloopt = chrono::DateTime::from_timestamp(exp, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%d-%m-%Y %H:%M").to_string())
        .unwrap_or_default();
    let user = e(&k.username);
    let server = e(&k.server);
    let code = e(&k.code);
    let c = |s: &str| format!("<code>{s}</code>");
    let qr_waarschuwing = if k.publiek_cert {
        String::new()
    } else {
        format!("<p class=let>{}</p>", vertaal(en, "Lukt inschrijven via QR niet (certificaatfout)? Gebruik dan het pakket hierboven: dat werkt altijd."))
    };
    let spraak = match &k.mumble {
        Some(m) => format!(
            r#"<div class=kaart><h2>{kop}</h2>
<p>{installeer}</p>
<p><a class=knop href="{m}">{openen}</a></p>
<p class=zwak>{hand}
{accepteer}</p></div>"#,
            kop = vertaal(en, "🎧 Spraak (Mumble)"),
            installeer = vertaal(en, "Installeer <b>Mumla</b> (Android, F-Droid/Play Store) of <b>Mumble</b> (iPhone, App Store) en tik op:"),
            m = e(m),
            openen = vertaal(en, "🎧 Openen in Mumla/Mumble"),
            hand = vertaalf(
                en,
                "Of met de hand: server {}, poort {}, gebruikersnaam {}, wachtwoord: je SkirmTAK-wachtwoord.",
                &[&c(&server), &c(&e(app.cfg.mumble.listen.rsplit(':').next().unwrap_or("64738"))), &c(&user)]
            ),
            accepteer = vertaal(en, "Accepteer het certificaat als de app erom vraagt. Kanalen per team; onder <b>PMR446</b> hoor je de portofoons live mee. Zet push-to-talk aan."),
        ),
        None => String::new(),
    };
    let inhoud = format!(
        r#"<h1>{titel}</h1>
<p>{voor}</p>

<div class=kaart><h2>🤖 Android – ATAK</h2>
<p><a class=knop href="/koppel/{code}/atak.zip">{atak_pakket}</a></p>
<ol><li>{atak_1}</li>
<li>{atak_2}</li></ol>
<p class=zwak>{atak_zelf}</p>
<div class=rij>{atak_svg}</div>{qr_waarschuwing}</div>

<div class=kaart><h2>🍏 iPhone/iPad – iTAK</h2>
<p><a class=knop href="/koppel/{code}/itak.zip">{itak_pakket}</a></p>
<ol><li>{itak_1}</li>
<li>{itak_2}</li>
<li>{itak_3}</li></ol>
<p class=zwak>{itak_qr}</p>
<div class=rij>{itak_svg}</div>{qr_waarschuwing}</div>

{spraak}
<div class=kaart><h2>{hand_kop}</h2>
<p>{hand_1}<br>
{hand_2}</p></div>

<div class=kaart><h2>{door_kop}</h2>
<p>{door}</p><div class=rij>{link_svg}</div>
<p><small>{link}</small></p></div>
<p class=zwak><small>{voet}</small></p>"#,
        titel = vertaal(en, "📱 Telefoon koppelen"),
        voor = vertaalf(
            en,
            "Voor <b>{}</b> op <b>{}</b>. Deze link werkt tot {} en nog {}×. Stuur hem alleen naar {} zelf.",
            &[&user, &server, &verloopt, &k.keer, &user]
        ),
        atak_pakket = vertaal(en, "📦 Verbindingspakket downloaden"),
        atak_1 = vertaal(en, "Tik op de download en kies <b>Openen met ATAK</b> (of ATAK → ☰ → Import Manager → Local SD → het bestand)."),
        atak_2 = vertaal(en, "ATAK verbindt meteen; het groene bolletje rechtsonder betekent verbonden."),
        atak_zelf = vertaalf(
            en,
            "Of laat ATAK zichzelf inschrijven: {} of scan de QR in ATAK → Settings → Network → Quick Connect / Scan QR.",
            &[&format!(r#"<a class="knop grijs" href="{}">{}</a>"#, e(&k.atak_qr), vertaal(en, "Openen in ATAK"))]
        ),
        atak_svg = qr_svg(&k.atak_qr),
        itak_pakket = vertaal(en, "📦 iTAK-pakket downloaden"),
        itak_1 = vertaal(en, "Tik op de download; Safari zet hem in <b>Bestanden → Downloads</b>."),
        itak_2 = vertaal(
            en,
            "Houd het bestand ingedrukt → <b>Deel</b> → <b>iTAK</b>. Of in iTAK: Settings → Network → Servers → <b>+</b> → <b>Upload Server Package</b> → kies het bestand."
        ),
        itak_3 = vertaalf(en, "Wachtwoord van de certificaten (als iTAK erom vraagt): {}", &[&c(&e(&app.cfg.ca.p12_password))]),
        itak_qr = vertaalf(
            en,
            "Of met QR: iTAK → Settings → Network → Servers → <b>+</b> → <b>Scan QR</b>, scan deze code en vul bij de vraag om inloggegevens gebruikersnaam {} en als wachtwoord de koppelcode {} in.",
            &[&c(&user), &c(&code)]
        ),
        itak_svg = qr_svg(&k.itak_qr),
        hand_kop = vertaal(en, "⌨ Met de hand (ATAK, iTAK, WinTAK)"),
        hand_1 = vertaalf(
            en,
            "Server {} · poort {} · protocol <b>SSL/TLS</b> · <i>Enroll for client certificate</i> / <i>Use authentication</i> aan",
            &[&c(&server), &c(&e(&k.poort))]
        ),
        hand_2 = vertaalf(en, "Gebruikersnaam {} · wachtwoord: je SkirmTAK-wachtwoord of koppelcode {}", &[&c(&user), &c(&code)]),
        door_kop = vertaal(en, "🔗 Doorsturen naar je telefoon"),
        door = vertaal(en, "Open deze pagina op de telefoon: scan deze code met de camera."),
        link_svg = qr_svg(&k.link),
        link = e(&k.link),
        voet = vertaal(en, "SkirmTAK · na gebruik kan de beheerder de link intrekken door het certificaat in te trekken."),
    );
    pagina(en, vertaal(en, "Telefoon koppelen"), &inhoud)
}

async fn enrollment_package(State(app): State<Arc<App>>, Auth(_): Auth) -> Response {
    match crate::package::enrollment_package(&app) {
        Ok(z) => zip_response("skirmtak-inschrijven.zip", z),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ---------- certificaten ----------

async fn certs(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<CertRow>> {
    Json(app.db.certs(None))
}

async fn revoke(State(app): State<Arc<App>>, Admin(a): Admin, Path(serial): Path<String>) -> Response {
    let user = app.db.certs(None).into_iter().find(|c| c.serial == serial).map(|c| c.username);
    match app.db.revoke_cert(&serial) {
        Ok(true) => {
            // verbindingen van die gebruiker verbreken; met een ander geldig certificaat kunnen ze terug
            if let Some(u) = &user {
                app.hub.kick_user(u);
            }
            tracing::info!("{} revokes certificate {serial} ({user:?})", a.username);
            ok()
        }
        Ok(false) => err(StatusCode::NOT_FOUND, "onbekend of al ingetrokken"),
        Err(e) => bad(e),
    }
}

// ---------- bestanden ----------

async fn files(State(app): State<Arc<App>>, Auth(_): Auth) -> Json<Vec<FileRow>> {
    Json(app.db.files(None, false))
}

async fn file_content(State(app): State<Arc<App>>, Auth(_): Auth, Path(hash): Path<String>) -> Response {
    let q = Query(HashMap::from([("hash".to_string(), hash)]));
    crate::marti::content(State(app), q).await
}

async fn delete_file(State(app): State<Arc<App>>, Admin(_): Admin, Path(hash): Path<String>) -> Response {
    if app.db.delete_file(&hash) {
        let _ = std::fs::remove_file(app.cfg.files_dir().join(&hash));
        ok()
    } else {
        err(StatusCode::NOT_FOUND, "onbekend bestand")
    }
}

async fn file_zip_list(State(app): State<Arc<App>>, Auth(_u): Auth, Path(hash): Path<String>) -> Response {
    let Some(f) = app.db.file(&hash) else {
        return err(StatusCode::NOT_FOUND, "onbekend bestand");
    };
    let pad = app.cfg.data_dir.join("bestanden").join(&f.hash);
    let res = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<serde_json::Value>> {
        let file = std::fs::File::open(pad)?;
        let mut zip = zip::ZipArchive::new(file)?;
        let mut out = Vec::new();
        for i in 0..zip.len().min(500) {
            if let Ok(entry) = zip.by_index_raw(i) {
                out.push(serde_json::json!({
                    "name": entry.name(),
                    "size": entry.size(),
                    "compressed": entry.compressed_size(),
                    "is_dir": entry.is_dir(),
                }));
            }
        }
        Ok(out)
    })
    .await;
    match res {
        Ok(Ok(entries)) => Json(entries).into_response(),
        Ok(Err(e)) => bad(format!("geen geldig zip-bestand: {e}")),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn upload(State(app): State<Arc<App>>, Admin(a): Admin, mut mp: Multipart) -> Response {
    let mut stored = vec![];
    while let Ok(Some(f)) = mp.next_field().await {
        let name = f.file_name().unwrap_or("bestand").to_string();
        let mime = f.content_type().unwrap_or("application/octet-stream").to_string();
        let Ok(data) = f.bytes().await else { return bad("upload afgebroken") };
        match crate::marti::store_file(&app, &data, &name, &mime, Some(&a.username), Some(HQ_UID), "web") {
            Ok(h) => stored.push(h),
            Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        }
    }
    Json(stored).into_response()
}

// ---------- commandopost: berichten naar de telefoons ----------

/// Bericht van de server de bus op, naar iedereen, een groep of één callsign.
pub fn send(app: &App, xml: String, target: &Target, sender: &str) {
    let (xml, groups) = match target {
        Target::All => (xml, vec![ALL.to_string()]),
        Target::Group { group } => (xml, vec![group.clone()]),
        Target::Callsign { callsign } => (cot::with_dest(&xml, callsign), vec![ALL.to_string()]),
    };
    let Some(event) = Event::parse(&xml) else {
        tracing::error!("generated CoT is invalid: {xml}");
        return;
    };
    app.hub.publish(Envelope { from: None, sender: Some(sender.to_string()), groups, event, xml: xml.into() });
}

fn hq_callsign(req: Option<&str>) -> String {
    req.filter(|s| !s.trim().is_empty()).unwrap_or("HQ").to_string()
}

pub fn do_chat(app: &App, req: &ChatRequest, by: &str) {
    let cs = hq_callsign(req.sender.as_deref());
    let (room, room_id) = match &req.target {
        Target::All => ("All Chat Rooms".to_string(), "All Chat Rooms".to_string()),
        Target::Group { group } => (group.clone(), group.clone()),
        Target::Callsign { callsign } => {
            let uid = app.db.euds().into_iter().find(|e| e.callsign.as_deref() == Some(callsign)).map(|e| e.uid).unwrap_or_else(|| callsign.clone());
            (callsign.clone(), uid)
        }
    };
    send(app, cot::chat(HQ_UID, &cs, &room, &room_id, &req.text), &req.target, by);
}

async fn chat(State(app): State<Arc<App>>, Admin(a): Admin, Json(req): Json<ChatRequest>) -> Response {
    tracing::info!("{} chat to {:?}: {}", a.username, req.target, req.text);
    do_chat(&app, &req, &a.username);
    ok()
}

async fn marker(State(app): State<Arc<App>>, Admin(a): Admin, Json(m): Json<MarkerRequest>) -> Response {
    let uid = do_marker(&app, &m, &a.username);
    Json(json!({"uid": uid})).into_response()
}

async fn emergency(State(app): State<Arc<App>>, Admin(a): Admin, Json(e): Json<EmergencyRequest>) -> Response {
    tracing::info!("{} broadcast {} {}: {}", a.username, e.kind, if e.cancel { "off" } else { "on" }, e.text);
    do_emergency(&app, &e, &a.username);
    ok()
}

/// `POST /api/cot`: ruw CoT-XML de bus op (naar iedereen, of `?group=`/`?callsign=`).
async fn raw_cot(State(app): State<Arc<App>>, Admin(a): Admin, Query(q): Query<HashMap<String, String>>, body: String) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    match publish_cot(&app, &body, q.get("group").map(String::as_str), q.get("callsign").map(String::as_str), &a.username) {
        Ok(uid) => Json(json!({ "uid": uid })).into_response(),
        Err(e) => bad(e),
    }
}

/// Ruw CoT van een koppeling (REST of MQTT) publiceren.
pub fn publish_cot(app: &App, xml: &str, group: Option<&str>, callsign: Option<&str>, by: &str) -> Result<String, String> {
    let xml = xml.trim();
    let e = Event::parse(xml).ok_or("geen geldig CoT-event")?;
    if e.uid.is_empty() || e.cot_type.is_empty() {
        return Err("uid en type zijn verplicht".into());
    }
    let target = match (group, callsign) {
        (_, Some(c)) if !c.is_empty() => Target::Callsign { callsign: c.to_string() },
        (Some(g), _) if !g.is_empty() => Target::Group { group: g.to_string() },
        _ => Target::All,
    };
    send(app, xml.to_string(), &target, by);
    Ok(e.uid)
}

pub fn do_marker(app: &App, m: &MarkerRequest, by: &str) -> String {
    let uid = m.uid.clone().filter(|u| !u.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let xml = cot::marker(&uid, &m.cot_type, &m.name, m.lat, m.lon, &m.remarks, m.stale_s.unwrap_or(86400));
    send(app, xml, &m.target, by);
    uid
}

pub fn do_emergency(app: &App, e: &EmergencyRequest, by: &str) {
    let xml = cot::emergency(HQ_UID, "HQ", &e.kind, e.lat, e.lon, &e.text, e.cancel);
    send(app, xml, &Target::All, by);
}

pub fn do_delete(app: &App, uid: &str, by: &str) {
    send(app, cot::delete(HQ_UID, uid), &Target::All, by);
    app.hub.forget(uid);
}

async fn delete_item(State(app): State<Arc<App>>, Admin(a): Admin, Json(d): Json<DeleteRequest>) -> Response {
    do_delete(&app, &d.uid, &a.username);
    ok()
}

#[derive(serde::Deserialize)]
struct TrackQuery {
    since: Option<String>,
    until: Option<String>,
    format: Option<String>,
}

async fn track(State(app): State<Arc<App>>, Auth(_): Auth, Path(uid): Path<String>, Query(q): Query<TrackQuery>) -> Response {
    let pts = app.db.track(&uid, q.since.as_deref(), q.until.as_deref());
    if q.format.as_deref() == Some("gpx") {
        let rijen: Vec<TerugRij> = pts
            .iter()
            .filter_map(|(t, la, lo)| Some(TerugRij { t: chrono::DateTime::parse_from_rfc3339(t).ok()?.timestamp_millis(), uid: uid.clone(), cot_type: "a-".into(), lat: *la, lon: *lo, ..Default::default() }))
            .collect();
        return ([(header::CONTENT_TYPE, "application/gpx+xml")], crate::terug::naar_gpx(&rijen, &uid)).into_response();
    }
    if q.format.as_deref() == Some("kml") {
        return ([(header::CONTENT_TYPE, "application/vnd.google-earth.kml+xml")], crate::marti::track_kml(&uid, &pts)).into_response();
    }
    Json(pts).into_response()
}

// ---------- instellingen ----------

async fn get_config(State(app): State<Arc<App>>, Admin(a): Admin) -> Response {
    // actuele inhoud van het bestand (kan al gewijzigd zijn, maar nog niet actief)
    let mut cfg = crate::config::load(&app.cfg_path).unwrap_or_else(|_| app.cfg.clone());
    if !a.is_server_admin() {
        cfg.meshcore.clear();
    }
    if a.is_viewer() {
        cfg.ca.p12_password = "••••".into();
    }
    Json(cfg).into_response()
}

async fn put_config(State(app): State<Arc<App>>, Admin(a): Admin, Json(mut new): Json<Config>) -> Response {
    if !a.is_server_admin() {
        if !new.meshcore.is_empty() {
            return err(StatusCode::FORBIDDEN, "alleen serverbeheerders mogen MeshCore instellen");
        }
        new.meshcore = crate::config::load(&app.cfg_path).unwrap_or_else(|_| app.cfg.clone()).meshcore;
    }
    if let Err(e) = crate::meshcore::gateways(&new.meshcore) {
        return bad(e);
    }
    if new.hostname.trim().is_empty() {
        return bad("hostname mag niet leeg zijn");
    }
    for addr in [&new.listen.cot_tcp, &new.listen.cot_tls, &new.listen.marti, &new.listen.enroll, &new.listen.web] {
        if let Some(a) = crate::config::enabled(addr) {
            if a.parse::<std::net::SocketAddr>().is_err() {
                return bad(format!("ongeldig adres: {a} (verwacht ip:poort)"));
            }
        }
    }
    if let Err(e) = crate::config::save(&app.cfg_path, &new) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    // alles wordt pas actief na een herstart; meld of dat nodig is t.o.v. wat nu draait
    let restart = new != app.cfg;
    app.restart_needed.store(restart, Ordering::Relaxed);
    tracing::info!("{} saves settings (restart needed: {restart})", a.username);
    let message = if restart { "Opgeslagen. Herstart de server om de wijzigingen te laten werken." } else { "Opgeslagen, geen wijzigingen." };
    Json(ConfigSaved { restart_needed: restart, message: message.into() }).into_response()
}

async fn restart(State(app): State<Arc<App>>, Admin(a): Admin) -> Response {
    tracing::warn!("{} restarts the server", a.username);
    app.restart.notify_one();
    ok()
}

// ---------- API-tokens ----------

async fn tokens(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<ApiToken>> {
    Json(app.db.api_tokens().into_iter().map(|(name, created)| ApiToken { name, created }).collect())
}

#[derive(serde::Deserialize)]
struct NewToken {
    name: String,
}

async fn new_token(State(app): State<Arc<App>>, Admin(_): Admin, Json(t): Json<NewToken>) -> Response {
    match app.db.new_api_token(&t.name) {
        Ok(token) => Json(json!({"name": t.name, "token": token})).into_response(),
        Err(e) => bad(e),
    }
}

async fn delete_token(State(app): State<Arc<App>>, Admin(_): Admin, Path(name): Path<String>) -> Response {
    if app.db.delete_api_token(&name) {
        ok()
    } else {
        err(StatusCode::NOT_FOUND, "onbekend token")
    }
}

// ---------- live ----------

async fn live(State(app): State<Arc<App>>, Auth(u): Auth, RawQuery(q): RawQuery, ws: WebSocketUpgrade) -> Response {
    let groups = if u.is_admin() { vec![ALL.to_string()] } else { crate::hub::effective_groups(&u.groups) };
    let snapshot = q.as_deref().is_some_and(|s| s.split('&').any(|p| p == "snapshot=1"));
    ws.on_upgrade(move |s| live_socket(app, s, groups, None, snapshot))
}

/// Privacy-vriendelijk aantal: 1..=4 wordt `"<5"`, daarboven afgerond naar een bandbreedte van 5.
pub fn privacy_aantal(n: usize) -> String {
    match n {
        0 => "0".into(),
        1..=4 => "<5".into(),
        n => {
            let low = (n / 5) * 5;
            format!("{low}–{}", low + 5)
        }
    }
}

/// Publieke live-samenvatting (F9): alleen aantallen per team en grove sector (~200 m), nooit callsigns of uid's.
async fn public_summary(State(app): State<Arc<App>>) -> Response {
    if !app.cfg.web.public_view {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut per_team: std::collections::BTreeMap<String, usize> = Default::default();
    let mut per_sector: std::collections::BTreeMap<(i32, i32, String), usize> = Default::default();
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    for c in app.hub.snapshot(&[ALL.to_string()]) {
        if !c.cot_type.starts_with("a-") || c.team.is_none() || (!c.stale.is_empty() && c.stale < now) {
            continue;
        }
        let team = c.team.unwrap_or_default();
        *per_team.entry(team.clone()).or_default() += 1;
        let sl = (c.lat / 0.002).floor() as i32;
        let so = (c.lon / 0.002).floor() as i32;
        *per_sector.entry((sl, so, team)).or_default() += 1;
    }
    let teams: serde_json::Map<String, serde_json::Value> = per_team.into_iter().map(|(k, v)| (k, json!(privacy_aantal(v)))).collect();
    let sectoren: Vec<serde_json::Value> = per_sector
        .into_iter()
        .map(|((sl, so, team), n)| {
            json!({
                "lat": (sl as f64 + 0.5) * 0.002,
                "lon": (so as f64 + 0.5) * 0.002,
                "team": team,
                "count": privacy_aantal(n),
            })
        })
        .collect();
    Json(json!({ "privacy": "aggregated", "teams": teams, "sectors": sectoren })).into_response()
}


/// Detecteer veilige afbeeldingsformaten op magic bytes (PNG, JPEG, WebP).
fn avatar_mime_ext(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(("image/png", "png"))
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("image/jpeg", "jpg"))
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

/// Mobielvriendelijke pagina (`/avatar`) met `<input type="file">` om je eigen avatar-foto te uploaden.
async fn avatar_upload_html(State(app): State<Arc<App>>) -> Response {
    let srv = esc(&app.cfg.hostname);
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Profielfoto uploaden · {srv}</title>
<style>
body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;padding:20px}}
.card{{width:100%;max-width:400px;background:#1b2228;border:1px solid #2e3a42;border-radius:14px;padding:24px;text-align:center}}
h1{{margin:0 0 6px;font-size:20px;color:#f2a541}}
p{{color:#9aa6ae;font-size:13.5px;margin:0 0 16px}}
input[type=file]{{width:100%;background:#12161a;border:1px dashed #2e3a42;border-radius:10px;padding:18px 10px;color:#e3e7ea;box-sizing:border-box}}
button{{margin-top:14px;width:100%;background:#f2a541;color:#1a1205;border:0;border-radius:8px;padding:11px;font-weight:700;font-size:14px;cursor:pointer}}
#msg{{margin-top:12px;font-size:13px}}
img{{width:96px;height:96px;border-radius:50%;object-fit:cover;border:2px solid #f2a541;margin:10px auto;display:none}}
a{{color:#9aa6ae;font-size:13px;display:inline-block;margin-top:14px}}
</style></head><body><div class="card">
<h1>Profielfoto uploaden</h1>
<p>Kies een PNG, JPEG of WebP (max. 1 MB). Zorg dat je ingelogd bent op {srv}.</p>
<img id="prev" alt="preview">
<input id="f" type="file" accept="image/png,image/jpeg,image/webp">
<button onclick="up()">Uploaden</button>
<div id="msg"></div>
<a href="/">← Terug naar webapp</a>
<script>
const fi = document.getElementById('f'), pr = document.getElementById('prev'), msg = document.getElementById('msg');
const params = new URLSearchParams(location.search);
const tok = params.get('token') || '';
if (tok) {{ history.replaceState(null, '', location.pathname); }}
fi.onchange = () => {{ if (fi.files[0]) {{ pr.src = URL.createObjectURL(fi.files[0]); pr.style.display='block'; }} }};
async function up(){{
  const file = fi.files[0]; if (!file) return;
  if (file.size > 1048576) {{ msg.style.color='#e5534b'; msg.textContent='Bestand is groter dan 1 MB.'; return; }}
  msg.style.color='#9aa6ae'; msg.textContent='Uploaden…';
  const buf = await file.arrayBuffer();
  const headers = {{'Content-Type': file.type || 'image/jpeg'}};
  if (tok) headers['Authorization'] = 'Bearer ' + tok;
  const r = await fetch('/api/me/avatar', {{ method:'POST', credentials:'same-origin', headers, body: buf }});
  const d = await r.json().catch(()=>({{}}));
  if (r.ok) {{ msg.style.color='#7fb069'; msg.textContent='Opgeslagen! Je nieuwe avatar staat live.'; }}
  else {{ msg.style.color='#e5534b'; msg.textContent=d.error || 'Mislukt (log eerst in).'; }}
}}
</script></div></body></html>"#
    );
    axum::response::Html(html).into_response()
}

async fn upload_my_avatar(State(app): State<Arc<App>>, Auth(u): Auth, body: axum::body::Bytes) -> Response {
    if body.is_empty() || body.len() > 1_048_576 {
        return bad("avatar moet tussen 1 byte en 1 MB groot zijn");
    }
    let Some((_, ext)) = avatar_mime_ext(&body) else {
        return bad("alleen PNG, JPEG of WebP afbeeldingen toegestaan");
    };
    let dir = app.cfg.data_dir.join("avatars");
    let _ = std::fs::create_dir_all(&dir);
    for old_ext in ["png", "jpg", "webp"] {
        let _ = std::fs::remove_file(dir.join(format!("{}.{old_ext}", u.username)));
    }
    let pad = dir.join(format!("{}.{ext}", u.username));
    if let Err(e) = std::fs::write(&pad, &body) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    let ver = chrono::Utc::now().timestamp();
    let url = format!("/api/avatar/{}?v={ver}", u.username);
    let mut prof = app.db.speler_profiel(&u.username);
    prof.avatar_url = url.clone();
    match app.db.set_speler_profiel(&prof) {
        Ok(p) => Json(p).into_response(),
        Err(e) => bad(e.to_string()),
    }
}

async fn serve_avatar(State(app): State<Arc<App>>, Path(username): Path<String>) -> Response {
    let u = username.trim().to_lowercase();
    if crate::db::valid_username(&u).is_err() {
        return err(StatusCode::NOT_FOUND, "niet gevonden");
    }
    let dir = app.cfg.data_dir.join("avatars");
    for (ext, mime) in [("png", "image/png"), ("jpg", "image/jpeg"), ("webp", "image/webp")] {
        let pad = dir.join(format!("{u}.{ext}"));
        if let Ok(bytes) = std::fs::read(&pad) {
            return (
                [
                    (header::CONTENT_TYPE, mime),
                    (header::CACHE_CONTROL, "public, max-age=300"),
                ],
                bytes,
            )
                .into_response();
        }
    }
    err(StatusCode::NOT_FOUND, "geen avatar")
}

async fn my_profiel(State(app): State<Arc<App>>, Auth(u): Auth) -> Json<skirmtak_api::SpelerProfiel> {
    Json(app.db.speler_profiel(&u.username))
}

async fn set_my_profiel(State(app): State<Arc<App>>, Auth(u): Auth, Json(mut body): Json<skirmtak_api::SpelerProfiel>) -> Response {
    body.username = u.username;
    match app.db.set_speler_profiel(&body) {
        Ok(p) => Json(p).into_response(),
        Err(e) => bad(e.to_string()),
    }
}

async fn profielen_lijst(State(app): State<Arc<App>>, Auth(_u): Auth) -> Json<Vec<skirmtak_api::SpelerProfiel>> {
    Json(app.db.alle_speler_profielen())
}

async fn profiel_een(State(app): State<Arc<App>>, Auth(_u): Auth, Path(username): Path<String>) -> Json<skirmtak_api::SpelerProfiel> {
    Json(app.db.speler_profiel(&username))
}

async fn set_profiel_admin(State(app): State<Arc<App>>, Admin(_a): Admin, Path(username): Path<String>, Json(mut body): Json<skirmtak_api::SpelerProfiel>) -> Response {
    body.username = username;
    match app.db.set_speler_profiel(&body) {
        Ok(p) => Json(p).into_response(),
        Err(e) => bad(e.to_string()),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// Mooie responsive HTML-profielkaart voor een speler (`/speler/{username}`), direct te openen vanuit ATAK of de webapp.
/// Toont alleen wat de speler zelf heeft ingevuld — geen wachtwoorden, geen GPS-coördinaten.
async fn speler_kaart_html(State(app): State<Arc<App>>, Path(username): Path<String>) -> Response {
    let u_low = username.trim().to_lowercase();
    let Some(user) = app.db.user(&u_low) else {
        return err(StatusCode::NOT_FOUND, "speler niet gevonden");
    };
    let p = app.db.speler_profiel(&u_low);
    let titel = if p.display.is_empty() { user.username.clone() } else { p.display.clone() };
    let initialen: String = titel
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let initialen = if initialen.is_empty() { user.username.chars().take(2).collect::<String>().to_uppercase() } else { initialen };
    let avatar = if !p.avatar_url.is_empty() {
        format!(r#"<img class="av-img" src="{}" alt="avatar" referrerpolicy="no-referrer">"#, esc(&p.avatar_url))
    } else {
        format!(r#"<div class="av" style="background:{}">{}</div>"#, esc(&p.avatar_kleur), esc(&initialen))
    };
    let mut badges = String::new();
    for g in &user.groups {
        badges.push_str(&format!(r#"<span class="badge">{}</span>"#, esc(g)));
    }
    if !p.rol_voorkeur.is_empty() {
        badges.push_str(&format!(r#"<span class="badge acc">{}</span>"#, esc(&p.rol_voorkeur)));
    }
    let bio = if p.bio.is_empty() { "Nog geen bio ingevuld.".into() } else { esc(&p.bio).replace('\n', "<br>") };
    let replica = if p.replica.is_empty() { String::new() } else { format!(r#"<div class="row"><span>Replica</span><b>{}</b></div>"#, esc(&p.replica)) };
    let og_desc = if p.bio.is_empty() {
        format!("Spelerkaart op {} ({})", app.cfg.hostname, user.groups.join(", "))
    } else {
        p.bio.chars().take(160).collect()
    };
    let og_img = if !p.avatar_url.is_empty() {
        let abs = if p.avatar_url.starts_with('/') {
            format!("https://{}{}", app.cfg.hostname, p.avatar_url)
        } else {
            p.avatar_url.clone()
        };
        format!(r#"<meta property="og:image" content="{}">"#, esc(&abs))
    } else {
        String::new()
    };
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{} · {}</title>
<meta property="og:type" content="profile">
<meta property="og:title" content="{} · {}">
<meta property="og:description" content="{}">
{og_img}
<script type="application/ld+json">{{"@context":"https://schema.org","@type":"Person","name":"{}","alternateName":"@{}","description":"{}"}}</script>
<style>
body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;padding:20px}}
.card{{width:100%;max-width:420px;background:#1b2228;border:1px solid #2e3a42;border-radius:16px;padding:28px;box-shadow:0 18px 44px rgba(0,0,0,.45);text-align:center}}
.av,.av-img{{width:104px;height:104px;border-radius:50%;margin:0 auto 14px;display:flex;align-items:center;justify-content:center;font-size:36px;font-weight:800;color:#12161a;border:3px solid #f2a541;object-fit:cover}}
h1{{margin:0;font-size:24px}}
.cs{{color:#9aa6ae;font-family:monospace;font-size:13px;margin:4px 0 12px}}
.badges{{display:flex;gap:6px;justify-content:center;flex-wrap:wrap;margin-bottom:16px}}
.badge{{background:#232c33;border:1px solid #2e3a42;color:#e3e7ea;padding:4px 10px;border-radius:999px;font-size:12px;font-weight:600}}
.badge.acc{{background:#2b2418;border-color:#f2a541;color:#f2a541}}
.bio{{text-align:left;background:#161c21;border:1px solid #2e3a42;border-radius:10px;padding:12px 14px;font-size:14px;line-height:1.5;margin-bottom:12px}}
.row{{display:flex;justify-content:space-between;background:#161c21;border:1px solid #2e3a42;border-radius:10px;padding:10px 14px;font-size:14px;margin-bottom:8px}}
.row span{{color:#9aa6ae}}
.foot{{color:#6e7b84;font-size:12px;margin-top:16px}}
</style></head><body><div class="card">
{avatar}<h1>{}</h1><div class="cs">@{}</div>
<div class="badges">{badges}</div>
<div class="bio">{bio}</div>
{replica}
<div class="foot">{} · SkirmTAK Spelerkaart</div>
</div></body></html>"#,
        esc(&titel),
        esc(&app.cfg.hostname),
        esc(&titel),
        esc(&app.cfg.hostname),
        esc(&og_desc),
        esc(&titel),
        esc(&user.username),
        esc(&og_desc),
        esc(&titel),
        esc(&user.username),
        esc(&app.cfg.hostname),
    );
    axum::response::Html(html).into_response()
}

/// Publiek teamoverzicht (`/team`) met Open Graph metadata voor WhatsApp/Signal/Discord.
/// Toont **uitsluitend** spelers die zelf `publiek = true` hebben aangezet.
async fn team_publiek_html(State(app): State<Arc<App>>) -> Response {
    let srv = esc(&app.cfg.hostname);
    let leden: Vec<_> = app.db.alle_speler_profielen().into_iter().filter(|p| p.publiek).collect();
    let mut kaarten = String::new();
    for p in &leden {
        let titel = if p.display.is_empty() { p.username.clone() } else { p.display.clone() };
        let init: String = titel.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
        let init = if init.is_empty() { p.username.chars().take(2).collect::<String>().to_uppercase() } else { init };
        let av = if !p.avatar_url.is_empty() {
            format!(r#"<img class="av" src="{}" alt="" referrerpolicy="no-referrer">"#, esc(&p.avatar_url))
        } else {
            format!(r#"<div class="av" style="background:{}">{}</div>"#, esc(&p.avatar_kleur), esc(&init))
        };
        let rol = if p.rol_voorkeur.is_empty() { String::new() } else { format!(r#"<span class="badge">{}</span>"#, esc(&p.rol_voorkeur)) };
        let bio = if p.bio.is_empty() { String::new() } else { format!(r#"<p>{}</p>"#, esc(&p.bio)) };
        kaarten.push_str(&format!(
            r#"<a class="tile" href="/speler/{}">{av}<b>{}</b><small>@{}</small>{rol}{bio}</a>"#,
            esc(&p.username),
            esc(&titel),
            esc(&p.username),
        ));
    }
    if kaarten.is_empty() {
        kaarten = r#"<div class="empty">Nog geen spelers hebben hun profiel op publiek gezet.</div>"#.into();
    }
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Team · {srv}</title>
<meta property="og:type" content="website">
<meta property="og:title" content="Ons team op {srv}">
<meta property="og:description" content="{} speler(s) met een publieke SkirmTAK-spelerkaart.">
<style>
body{{margin:0;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;padding:24px}}
h1{{margin:0 0 6px;color:#f2a541}}.sub{{color:#9aa6ae;margin:0 0 20px;font-size:14px}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(210px,1fr));gap:14px;max-width:980px}}
.tile{{display:flex;flex-direction:column;align-items:center;text-align:center;text-decoration:none;color:inherit;background:#1b2228;border:1px solid #2e3a42;border-radius:14px;padding:18px 14px}}
.tile:hover{{border-color:#f2a541}}
.av{{width:68px;height:68px;border-radius:50%;display:flex;align-items:center;justify-content:center;font-weight:800;font-size:22px;color:#12161a;border:2px solid #f2a541;object-fit:cover;margin-bottom:10px}}
.tile small{{color:#9aa6ae;font-family:monospace;margin:2px 0 6px}}
.badge{{background:#2b2418;color:#f2a541;border:1px solid #f2a541;border-radius:999px;padding:2px 9px;font-size:11px;font-weight:600;margin-bottom:6px}}
.tile p{{margin:4px 0 0;color:#9aa6ae;font-size:12.5px;line-height:1.4}}
.empty{{color:#9aa6ae;background:#1b2228;border:1px dashed #2e3a42;border-radius:12px;padding:28px;max-width:520px}}
</style></head><body><h1>Teamoverzicht</h1><div class="sub">{srv} · alleen spelers met een publiek profiel</div><div class="grid">{kaarten}</div></body></html>"#,
        leden.len(),
    );
    axum::response::Html(html).into_response()
}

/// Handige onboarding-pagina (`/welkom`) om vast te pinnen in WhatsApp/Signal/Discord.
/// Met Open Graph preview-kaart en directe knoppen naar `/aanvraag`, `/team`, `/publiek` en de webapp.
async fn welkom_html(State(app): State<Arc<App>>) -> Response {
    let srv = esc(&app.cfg.hostname);
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Welkom · {srv}</title>
<meta property="og:type" content="website">
<meta property="og:title" content="Welkom bij {srv} — SkirmTAK">
<meta property="og:description" content="Alles voor nieuwe spelers op één plek: account aanvragen, teamoverzicht, live stand en ATAK/iTAK instellen.">
<style>
body{{margin:0;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;padding:24px}}
.wrap{{max-width:680px;margin:0 auto}}
h1{{margin:0 0 6px;color:#f2a541;font-size:28px}}
.sub{{color:#9aa6ae;margin:0 0 22px;font-size:15px;line-height:1.5}}
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:12px;margin-bottom:20px}}
.card{{display:block;text-decoration:none;color:inherit;background:#1b2228;border:1px solid #2e3a42;border-radius:12px;padding:16px}}
.card:hover{{border-color:#f2a541}}
.card b{{display:block;font-size:15px;margin-bottom:4px;color:#f2a541}}
.card span{{color:#9aa6ae;font-size:13px;line-height:1.4}}
.steps{{background:#1b2228;border:1px solid #2e3a42;border-radius:12px;padding:18px 20px}}
.steps h2{{margin:0 0 10px;font-size:16px}}
.steps li{{margin:6px 0;color:#cfd6db;font-size:14px;line-height:1.45}}
.foot{{color:#6e7b84;font-size:12px;margin-top:18px;text-align:center}}
</style></head><body><div class="wrap">
<h1>Welkom bij {srv}</h1>
<p class="sub">Pin deze pagina in de team-WhatsApp! Hier vind je alles om mee te doen aan een speeldag met SkirmTAK, ATAK/iTAK en Mumble.</p>
<div class="grid">
  <a class="card" href="/aanvraag"><b>1. Account aanvragen →</b><span>Nog geen login? Kies je callsign en team; een beheerder keurt je aanvraag goed.</span></a>
  <a class="card" href="/team"><b>Teamoverzicht →</b><span>Maak kennis met spelers die hun profiel publiek hebben gezet.</span></a>
  <a class="card" href="/publiek"><b>Live stand (publiek) →</b><span>Privacy-veilig overzicht per team/sector (zonder exacte locaties).</span></a>
  <a class="card" href="/"><b>Webapp openen →</b><span>Log in voor de kaart, chat, spelerprofiel, datumprikker en ATAK/iTAK-downloads.</span></a>
  <a class="card" href="/todo"><b>Beta TODO &amp; ideeën →</b><span>Checklist voor testers: vink af wat werkt of voeg zelf bugs en ideeën toe.</span></a>
</div>
<div class="steps">
  <h2>Snel starten in 3 stappen</h2>
  <ol>
    <li>Vraag een account aan via <b>/aanvraag</b> en stel je eigen profiel + avatar in onder <i>Account</i>.</li>
    <li>Scan je persoonlijke QR-code of download het <b>ATAK / iTAK-pakket</b> voor live kaart &amp; chat op het veld.</li>
    <li>Installeer <b>Mumla</b> (Android) of <b>Mumble</b> (iPhone/pc) met dezelfde inloggegevens voor teamspraak.</li>
  </ol>
</div>
<div class="foot">Powered by SkirmTAK · {srv}</div>
</div></body></html>"#
    );
    axum::response::Html(html).into_response()
}

async fn todo_lijst_api(State(app): State<Arc<App>>) -> Json<Vec<serde_json::Value>> {
    Json(app.db.todo_lijst())
}

async fn todo_add_api(State(app): State<Arc<App>>, Json(body): Json<serde_json::Value>) -> Response {
    let titel = body["titel"].as_str().unwrap_or("");
    let beschr = body["beschrijving"].as_str().unwrap_or("");
    let auteur = body["auteur"].as_str().unwrap_or("tester");
    let cat = body["categorie"].as_str().unwrap_or("idee");
    match app.db.add_todo(titel, beschr, auteur, cat) {
        Ok(id) => Json(json!({"ok": true, "id": id})).into_response(),
        Err(e) => bad(e.to_string()),
    }
}

async fn todo_status_api(State(app): State<Arc<App>>, Path(id): Path<i64>, Json(body): Json<serde_json::Value>) -> Response {
    let status = body["status"].as_str().unwrap_or("");
    match app.db.set_todo_status(id, status) {
        Ok(()) => ok(),
        Err(e) => bad(e.to_string()),
    }
}

async fn todo_delete_api(State(app): State<Arc<App>>, Admin(_a): Admin, Path(id): Path<i64>) -> Response {
    match app.db.delete_todo(id) {
        Ok(()) => ok(),
        Err(e) => bad(e.to_string()),
    }
}

/// Interactieve Beta-tester TODO / ideeën-pagina (`/todo`) — handig voor testers vanaf telefoon of desktop.
async fn todo_html(State(app): State<Arc<App>>) -> Response {
    let srv = esc(&app.cfg.hostname);
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Beta TODO &amp; ideeën · {srv}</title>
<meta property="og:type" content="website">
<meta property="og:title" content="Beta TODO &amp; ideeën · {srv}">
<meta property="og:description" content="Checklist voor testers: vink af, zet op bezig, of voeg nieuwe bugs en ideeën toe.">
<style>
body{{margin:0;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;padding:22px}}
.wrap{{max-width:760px;margin:0 auto}}
h1{{margin:0 0 4px;color:#f2a541}}.sub{{color:#9aa6ae;font-size:14px;margin:0 0 18px}}
.form,.item{{background:#1b2228;border:1px solid #2e3a42;border-radius:12px;padding:14px;margin-bottom:10px}}
.form input,.form textarea,.form select{{width:100%;box-sizing:border-box;background:#12161a;border:1px solid #2e3a42;color:#e3e7ea;border-radius:8px;padding:9px 11px;margin-top:6px;font-size:14px}}
.row{{display:flex;gap:8px;flex-wrap:wrap;margin-top:8px;align-items:center}}
button{{background:#232c33;border:1px solid #2e3a42;color:#e3e7ea;border-radius:7px;padding:6px 11px;font-size:13px;cursor:pointer;font-weight:600}}
button.prim{{background:#f2a541;color:#1a1205;border:0}}
button.on{{border-color:#7fb069;color:#7fb069}}
.item.klaar{{opacity:.6}}.item.klaar b{{text-decoration:line-through}}
.badge{{font-size:11px;font-weight:700;border-radius:999px;padding:2px 8px;background:#232c33;color:#9aa6ae;text-transform:uppercase}}
.badge.bug{{background:#3a1f1e;color:#e5534b}}.badge.test{{background:#1c2d3a;color:#4aa3df}}.badge.ui{{background:#2b2418;color:#f2a541}}.badge.bezig{{background:#2b2418;color:#f2a541}}.badge.klaar{{background:#1f3020;color:#7fb069}}
p{{margin:6px 0 0;color:#b8c2c9;font-size:13.5px;line-height:1.4}}
</style></head><body><div class="wrap">
<h1>Beta TODO &amp; ideeën</h1>
<p class="sub">{srv} · Testchecklist voor vandaag — klik op een status of voeg je eigen idee/bug toe.</p>
<div class="form">
  <b>Nieuw idee, bug of verbeterpunt</b>
  <input id="titel" placeholder="Korte titel (bijv. Knop op mobiel valt half weg)">
  <textarea id="beschr" rows="2" placeholder="Optionele toelichting…"></textarea>
  <div class="row">
    <input id="auteur" style="flex:1;min-width:120px;margin:0" placeholder="Jouw naam (bijv. ian)">
    <select id="cat" style="width:auto;margin:0">
      <option value="idee">Idee</option>
      <option value="bug">Bug</option>
      <option value="ui">UI</option>
      <option value="test">Test</option>
    </select>
    <button class="prim" onclick="add()">Toevoegen</button>
  </div>
</div>
<div id="lijst">Laden…</div>
<script>
const esc = s => (s||'').replace(/[&<>"']/g, c => ({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}}[c]));
async function laad(){{
  const r = await fetch('/api/todo'); const items = await r.json();
  document.getElementById('lijst').innerHTML = items.map(i => `
    <div class="item ${{esc(i.status)}}">
      <div class="row" style="margin:0;justify-content:space-between">
        <div><span class="badge ${{esc(i.categorie)}}">${{esc(i.categorie)}}</span> <b>${{esc(i.titel)}}</b></div>
        <span class="badge ${{esc(i.status)}}">${{esc(i.status)}}</span>
      </div>
      ${{i.beschrijving ? `<p>${{esc(i.beschrijving)}}</p>` : ''}}
      <div class="row">
        <small style="color:#6e7b84;margin-right:auto">door ${{esc(i.auteur||'tester')}}</small>
        <button class="${{i.status==='open'?'on':''}}" onclick="setSt(${{i.id}},'open')">Open</button>
        <button class="${{i.status==='bezig'?'on':''}}" onclick="setSt(${{i.id}},'bezig')">Bezig</button>
        <button class="${{i.status==='klaar'?'on':''}}" onclick="setSt(${{i.id}},'klaar')">Klaar ✓</button>
      </div>
    </div>`).join('');
}}
async function setSt(id, status){{
  await fetch('/api/todo/'+id+'/status', {{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{status}})}});
  laad();
}}
async function add(){{
  const titel = document.getElementById('titel').value.trim(); if(!titel) return;
  await fetch('/api/todo', {{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{
    titel, beschrijving: document.getElementById('beschr').value.trim(),
    auteur: document.getElementById('auteur').value.trim() || 'tester',
    categorie: document.getElementById('cat').value
  }})}});
  document.getElementById('titel').value=''; document.getElementById('beschr').value='';
  laad();
}}
laad();
</script></div></body></html>"#
    );
    axum::response::Html(html).into_response()
}

/// Publieke aanvraag voor een nieuw account (`POST /api/aanvraag`). Wordt door een beheerder goedgekeurd.
async fn nieuwe_aanvraag_api(State(app): State<Arc<App>>, Json(body): Json<serde_json::Value>) -> Response {
    let username = body["username"].as_str().unwrap_or("");
    let naam = body["naam"].as_str().unwrap_or("");
    let opmerking = body["opmerking"].as_str().unwrap_or("");
    let team = body["team"].as_str().unwrap_or("");
    match app.db.nieuwe_aanvraag(username, naam, opmerking, team) {
        Ok(id) => {
            tracing::info!("nieuwe accountaanvraag #{id} voor '{}'", username.trim().to_lowercase());
            Json(json!({"ok": true, "id": id})).into_response()
        }
        Err(e) => bad(e.to_string()),
    }
}

async fn aanvragen_lijst(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    if !app.db.mag(&u, "aanvragen") {
        return err(StatusCode::FORBIDDEN, "geen recht voor aanvragen");
    }
    Json(app.db.account_aanvragen()).into_response()
}

async fn aanvraag_goedkeuren(State(app): State<Arc<App>>, Auth(a): Auth, Path(id): Path<i64>) -> Response {
    if !app.db.mag(&a, "aanvragen") {
        return err(StatusCode::FORBIDDEN, "geen recht voor aanvragen");
    }
    let Some((username, team, status)) = app.db.aanvraag_by_id(id) else {
        return err(StatusCode::NOT_FOUND, "aanvraag niet gevonden");
    };
    if status != "open" {
        return bad("aanvraag is al behandeld");
    }
    let pw = random_password();
    let groups: Vec<String> = if team.trim().is_empty() { vec![] } else { vec![team.trim().to_string()] };
    if let Err(e) = app.db.add_user(&username, &pw, "user", &groups) {
        return bad(e.to_string());
    }
    let _ = app.db.set_aanvraag_status(id, "goedgekeurd");
    tracing::info!("accountaanvraag #{id} ({username}) goedgekeurd door {}", a.username);
    Json(json!({"ok": true, "username": username, "password": pw, "groups": groups})).into_response()
}

async fn aanvraag_afwijzen(State(app): State<Arc<App>>, Auth(a): Auth, Path(id): Path<i64>) -> Response {
    if !app.db.mag(&a, "aanvragen") {
        return err(StatusCode::FORBIDDEN, "geen recht voor aanvragen");
    }
    let Some((username, _, _)) = app.db.aanvraag_by_id(id) else {
        return err(StatusCode::NOT_FOUND, "aanvraag niet gevonden");
    };
    let _ = app.db.set_aanvraag_status(id, "afgewezen");
    tracing::info!("accountaanvraag #{id} ({username}) afgewezen door {}", a.username);
    ok()
}

async fn rollen_lijst(State(app): State<Arc<App>>, Auth(_u): Auth) -> Json<Vec<serde_json::Value>> {
    Json(app.db.alle_rol_rechten())
}

async fn rollen_opslaan(State(app): State<Arc<App>>, Admin(a): Admin, Path(rol): Path<String>, Json(body): Json<serde_json::Value>) -> Response {
    match app.db.set_rol_rechten(&rol, &body) {
        Ok(()) => {
            tracing::info!("rolrechten voor '{rol}' bijgewerkt door {}", a.username);
            Json(app.db.alle_rol_rechten()).into_response()
        }
        Err(e) => bad(e.to_string()),
    }
}

async fn wallboards_get(State(app): State<Arc<App>>, Auth(_u): Auth) -> Response {
    Json(app.db.wallboards_load()).into_response()
}

async fn lifestate_get(State(app): State<Arc<App>>, Auth(_u): Auth) -> Response {
    Json(app.db.lifestate_lijst()).into_response()
}

async fn lifestate_me_set(State(app): State<Arc<App>>, Auth(u): Auth, Json(body): Json<serde_json::Value>) -> Response {
    let raw = body["status"].as_str().unwrap_or("actief");
    let st = skirmtak_api::SpelerStatus::from_key(raw);
    match app.db.lifestate_set(&u.username, st) {
        Ok(rij) => Json(rij).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    }
}

async fn lifestate_user_set(State(app): State<Arc<App>>, Auth(u): Auth, Path(target): Path<String>, Json(body): Json<serde_json::Value>) -> Response {
    if !u.is_admin() && u.role != "marshal" {
        return err(StatusCode::FORBIDDEN, "alleen voor beheerders en marshals");
    }
    let raw = body["status"].as_str().unwrap_or("actief");
    let st = skirmtak_api::SpelerStatus::from_key(raw);
    match app.db.lifestate_set(&target, st) {
        Ok(rij) => Json(rij).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    }
}

/// WebTAK-stijl browser-GPS (`Track Location`): zet een browsergebruiker live als CoT-positie op de kaart.
async fn me_location_post(State(app): State<Arc<App>>, Auth(u): Auth, Json(body): Json<serde_json::Value>) -> Response {
    let (Some(lat), Some(lon)) = (body["lat"].as_f64(), body["lon"].as_f64()) else {
        return bad("lat en lon zijn verplicht");
    };
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return bad("ongeldige coördinaten");
    }
    let uid = format!("WEB-{}", u.username);
    let team = u.groups.first().map(String::as_str).unwrap_or("Cyan");
    let detail = format!(
        r#"<contact callsign="{cs}"/><__group name="{team}" role="Team Member"/><remarks>Browser-GPS</remarks>"#,
        cs = esc(&u.username),
        team = esc(team),
    );
    let xml = cot::event(&uid, "a-f-G-U-C", "m-g", lat, lon, 90, &detail);
    let groups = if u.groups.is_empty() { vec![ALL.to_string()] } else { u.groups.clone() };
    let Some(event) = Event::parse(&xml) else {
        return err(StatusCode::INTERNAL_SERVER_ERROR, "ongeldig CoT-event");
    };
    app.hub.publish(Envelope { from: None, sender: Some(u.username), groups, event, xml: xml.into() });
    ok()
}

async fn checklist_get(State(app): State<Arc<App>>, Auth(_u): Auth) -> Response {
    Json(app.db.checklist_lijst()).into_response()
}

async fn checklist_post(State(app): State<Arc<App>>, Auth(u): Auth, Json(body): Json<serde_json::Value>) -> Response {
    let tekst = body["tekst"].as_str().unwrap_or("");
    match app.db.checklist_add(tekst, &u.username) {
        Ok(item) => Json(item).into_response(),
        Err(e) => bad(format!("{e}")),
    }
}

async fn checklist_toggle_post(State(app): State<Arc<App>>, Auth(u): Auth, Path(id): Path<i64>) -> Response {
    match app.db.checklist_toggle(id, &u.username) {
        Ok(Some(item)) => Json(item).into_response(),
        Ok(None) => err(StatusCode::NOT_FOUND, "checklist-item niet gevonden"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    }
}

async fn checklist_delete_api(State(app): State<Arc<App>>, Auth(u): Auth, Path(id): Path<i64>) -> Response {
    if !u.is_admin() && u.role != "marshal" {
        return err(StatusCode::FORBIDDEN, "alleen voor beheerders en marshals");
    }
    match app.db.checklist_delete(id) {
        Ok(true) => ok(),
        Ok(false) => err(StatusCode::NOT_FOUND, "checklist-item niet gevonden"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    }
}

async fn wallboards_put(State(app): State<Arc<App>>, Admin(_a): Admin, Json(body): Json<Vec<skirmtak_api::WallboardProject>>) -> Response {
    if body.len() > 32 {
        return bad("maximaal 32 wallboard-projecten");
    }
    match app.db.wallboards_save(&body) {
        Ok(()) => Json(json!({ "ok": true, "aantal": body.len() })).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")),
    }
}

async fn wallboard_kiosk_default(State(app): State<Arc<App>>) -> Response {
    wallboard_kiosk_render(&app, "")
}

async fn wallboard_kiosk_html(State(app): State<Arc<App>>, Path(scherm): Path<String>) -> Response {
    wallboard_kiosk_render(&app, &scherm)
}

fn wallboard_kiosk_render(app: &App, scherm: &str) -> Response {
    let projecten = app.db.wallboards_load();
    let gekozen = if scherm.trim().is_empty() {
        projecten.first()
    } else {
        projecten
            .iter()
            .find(|p| p.schermen.iter().any(|s| s.eq_ignore_ascii_case(scherm)))
            .or_else(|| projecten.iter().find(|p| p.naam.eq_ignore_ascii_case(scherm)))
            .or_else(|| projecten.first())
    };
    let srv = esc(&app.cfg.hostname);
    let titel = gekozen.map(|p| p.naam.as_str()).unwrap_or("Wallboard");
    let dias_json = gekozen
        .map(|p| serde_json::to_string(&p.dias).unwrap_or_else(|_| "[]".into()))
        .unwrap_or_else(|| "[]".into())
        .replace('<', "\\u003c");
    let scherm_lbl = if scherm.trim().is_empty() { "standaard" } else { scherm };
    let online = app.hub.clients().len();
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{titel_esc} · {srv}</title>
<style>
body{{margin:0;min-height:100vh;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;display:flex;flex-direction:column}}
header{{background:#161c21;border-bottom:1px solid #2e3a42;padding:14px 24px;display:flex;justify-content:space-between;align-items:center}}
.brand{{font-size:24px;font-weight:800;letter-spacing:.03em}} .brand span{{color:#f2a541}}
.meta{{color:#9aa6ae;font-size:15px}} .klok{{color:#f2a541;font-size:26px;font-weight:700;font-variant-numeric:tabular-nums}}
main{{flex:1;display:flex;align-items:center;justify-content:center;padding:32px}}
.card{{max-width:1100px;width:100%;background:#1b2228;border:1px solid #2e3a42;border-left:5px solid #f2a541;border-radius:14px;padding:38px 44px;box-shadow:0 12px 36px rgba(0,0,0,.35)}}
h1{{margin:0 0 18px;font-size:40px;color:#f2a541}} pre{{margin:0;white-space:pre-wrap;font-family:inherit;font-size:28px;line-height:1.45;color:#e3e7ea}}
footer{{background:#161c21;border-top:1px solid #2e3a42;padding:10px 24px;display:flex;justify-content:space-between;color:#9aa6ae;font-size:14px}}
.dots span{{display:inline-block;width:10px;height:10px;border-radius:50%;background:#2e3a42;margin:0 4px}} .dots .on{{background:#f2a541}}
</style></head><body>
<header><div class="brand">SKIRM<span>TAK</span> · {titel_esc}</div><div class="meta">Scherm: {scherm_esc} · Online: <b id="on">{online}</b></div><div class="klok" id="klok">--:--:--</div></header>
<main><div class="card"><h1 id="dt">Wallboard</h1><pre id="db">Geen dia’s opgeslagen. Open de webapp → Wallboard → Bewerken → Opslaan naar server.</pre></div></main>
<footer><div>{srv}</div><div class="dots" id="dots"></div><div>Auto-rotatie</div></footer>
<script>
const dias = {dias_json};
let idx = 0;
function klok(){{ const d = new Date(); document.getElementById('klok').textContent = d.toTimeString().slice(0,8); }}
setInterval(klok, 1000); klok();
function render(){{
  if (!dias.length) return;
  const d = dias[idx % dias.length];
  document.getElementById('dt').textContent = d.titel || 'Dia';
  const txt = (d.tekst || (d.soort==='kaart_chat' ? 'Open de webapp voor de live kaart & chat.' : d.soort==='stand' ? 'Live teamstand · Online: ' + document.getElementById('on').textContent : ''))
    .replaceAll('{{{{naam}}}}', {srv_json}).replaceAll('{{{{online}}}}', document.getElementById('on').textContent).replaceAll('{{{{tijd}}}}', document.getElementById('klok').textContent);
  document.getElementById('db').textContent = txt;
  document.getElementById('dots').innerHTML = dias.map((_,i)=>'<span class="'+(i===idx?'on':'')+'"></span>').join('');
  const duur = Math.max(3, Number(d.seconden)||12) * 1000;
  setTimeout(()=>{{ idx = (idx + 1) % dias.length; render(); }}, duur);
}}
render();
setInterval(()=>location.reload(), 300000);
</script></body></html>"#,
        titel_esc = esc(titel),
        scherm_esc = esc(scherm_lbl),
        srv_json = serde_json::to_string(&app.cfg.hostname).unwrap_or_else(|_| "\"SkirmTAK\"".into()),
    );
    axum::response::Html(html).into_response()
}

/// Eenvoudig publiek aanvraagformulier (`/aanvraag`) om te delen in Signal/WhatsApp/Discord.
async fn aanvraag_pagina(State(app): State<Arc<App>>) -> Response {
    let srv = esc(&app.cfg.hostname);
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Account aanvragen · {srv}</title>
<meta property="og:type" content="website">
<meta property="og:title" content="Account aanvragen · {srv}">
<meta property="og:description" content="Vraag eenvoudig een spelersaccount aan voor {srv} (SkirmTAK).">
<style>
body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#12161a;color:#e3e7ea;font-family:system-ui,-apple-system,sans-serif;padding:20px}}
.card{{width:100%;max-width:420px;background:#1b2228;border:1px solid #2e3a42;border-radius:14px;padding:26px;box-shadow:0 16px 40px rgba(0,0,0,.4)}}
h1{{margin:0 0 6px;font-size:22px;color:#f2a541}}
p{{margin:0 0 18px;color:#9aa6ae;font-size:14px;line-height:1.45}}
label{{display:block;font-size:12px;color:#9aa6ae;margin:10px 0 4px;font-weight:600}}
input,textarea{{width:100%;box-sizing:border-box;background:#12161a;border:1px solid #2e3a42;border-radius:8px;padding:10px 12px;color:#e3e7ea;font-size:14px}}
button{{margin-top:16px;width:100%;background:#f2a541;color:#1a1205;border:0;border-radius:8px;padding:11px;font-weight:700;font-size:14px;cursor:pointer}}
#msg{{margin-top:12px;font-size:13px;min-height:18px}}
</style></head><body><div class="card">
<h1>Account aanvragen</h1>
<p>Vraag hier een account aan voor <b>{srv}</b>. Een beheerder beoordeelt je aanvraag en stuurt je de inloggegevens.</p>
<form id="f">
<label>Gewenst callsign (kleine letters, cijfers, - of _)</label>
<input id="u" required pattern="[a-z0-9_-]{{1,32}}" placeholder="bijv. viper">
<label>Je naam (optioneel)</label>
<input id="n" placeholder="bijv. Jan">
<label>Team / groep (optioneel)</label>
<input id="t" placeholder="bijv. Blauw of Rood">
<label>Opmerking (optioneel)</label>
<textarea id="o" rows="3" placeholder="Wie ben je / via wie speel je mee?"></textarea>
<button type="submit">Aanvraag versturen</button>
</form>
<div id="msg"></div>
<script>
document.getElementById('f').onsubmit = async (e) => {{
  e.preventDefault();
  const msg = document.getElementById('msg');
  msg.style.color = '#9aa6ae'; msg.textContent = 'Versturen…';
  const r = await fetch('/api/aanvraag', {{
    method: 'POST', headers: {{'Content-Type':'application/json'}},
    body: JSON.stringify({{
      username: document.getElementById('u').value.trim().toLowerCase(),
      naam: document.getElementById('n').value.trim(),
      team: document.getElementById('t').value.trim(),
      opmerking: document.getElementById('o').value.trim()
    }})
  }});
  const d = await r.json().catch(() => ({{}}));
  if (r.ok) {{ msg.style.color = '#7fb069'; msg.textContent = 'Aanvraag verstuurd! Een beheerder bekijkt hem snel.'; document.getElementById('f').reset(); }}
  else {{ msg.style.color = '#e5534b'; msg.textContent = d.error || 'Mislukt, probeer het opnieuw.'; }}
}};
</script></div></body></html>"#
    );
    axum::response::Html(html).into_response()
}

/// Live veiligheids- en tactiekqueries (dichtstbijzijnde hulp bij SOS, contact verloren, rollen).
async fn live_queries(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    let groups = if u.can_view() { vec![ALL.to_string()] } else { u.groups.clone() };
    let now = chrono::Utc::now();
    let snap = app.hub.snapshot(&groups);
    let spelers: Vec<_> = snap.iter().filter(|c| c.cot_type.starts_with("a-") && c.team.is_some()).collect();
    let sos_list: Vec<_> = snap.iter().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).collect();

    let mut per_rol: std::collections::BTreeMap<String, usize> = Default::default();
    let mut contact_verloren = Vec::new();
    for s in &spelers {
        if let Some(rol) = s.role.as_deref().filter(|r| !r.is_empty()) {
            *per_rol.entry(rol.to_string()).or_default() += 1;
        }
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&s.time) {
            let oud_s = (now - t.with_timezone(&chrono::Utc)).num_seconds();
            if oud_s > 300 {
                contact_verloren.push(json!({
                    "callsign": s.callsign.as_deref().unwrap_or(&s.uid),
                    "team": s.team,
                    "age_s": oud_s,
                }));
            }
        }
    }

    let dichtstbij: Vec<_> = sos_list
        .iter()
        .map(|ev| {
            let mut cands: Vec<_> = spelers
                .iter()
                .filter(|s| s.uid != ev.uid && (s.lat != 0.0 || s.lon != 0.0))
                .map(|s| {
                    let m = haversine_m(ev.lat, ev.lon, s.lat, s.lon);
                    (m, s)
                })
                .collect();
            cands.sort_by(|a, b| a.0.total_cmp(&b.0));
            let top: Vec<_> = cands
                .into_iter()
                .take(3)
                .map(|(m, s)| {
                    json!({
                        "callsign": s.callsign.as_deref().unwrap_or(&s.uid),
                        "team": s.team,
                        "role": s.role,
                        "distance_m": m.round() as i64,
                    })
                })
                .collect();
            json!({
                "uid": ev.uid,
                "callsign": ev.callsign.as_deref().unwrap_or("?"),
                "kind": ev.emergency.as_ref().map(|e| e.0.as_str()).unwrap_or("SOS"),
                "nearest": top,
            })
        })
        .collect();

    Json(json!({
        "nearest_to_sos": dichtstbij,
        "stale_players": contact_verloren,
        "roles": per_rol,
    }))
    .into_response()
}

/// Publieke privacy-pagina (`/publiek`, F9): toont alleen aantallen per team/sector (`<5` / bandbreedtes).
async fn publiek_pagina(State(app): State<Arc<App>>) -> Response {
    if !app.cfg.web.public_view {
        return StatusCode::NOT_FOUND.into_response();
    }
    let html = r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Live stand · SkirmTAK</title>
<meta property="og:type" content="website">
<meta property="og:title" content="Live stand · SkirmTAK">
<meta property="og:description" content="Privacyvriendelijk live overzicht van aantallen per team en sector (zonder exacte posities).">
<style>body{margin:0;background:#12161a;color:#e3e7ea;font:16px/1.5 system-ui,sans-serif;padding:20px;max-width:720px;margin:auto}
h1{margin:0 0 4px}h1 span{color:#f2a541}.sub{color:#9aa6ae;font-size:14px;margin:0 0 20px}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:12px}
.kaart{background:#1b2228;border:1px solid #2e3a42;border-radius:10px;padding:16px}
.n{font-size:36px;font-weight:800;margin:4px 0}.t{color:#9aa6ae;font-size:13px;text-transform:uppercase}</style></head>
<body><h1>SKIRM<span>TAK</span> live stand</h1><p class="sub">Privacyvriendelijk overzicht: alleen bandbreedtes (&lt;5, 5–10…), geen namen of exacte posities.</p>
<div id="teams" class="grid"><div class="kaart">Laden…</div></div>
<h2 style="margin-top:26px;font-size:18px">Sectoren</h2><div id="sec" class="grid"></div>
<script>async function laad(){try{const r=await fetch('/api/public/summary');const d=await r.json();
const tm=Object.entries(d.teams||{});document.getElementById('teams').innerHTML=tm.length?tm.map(([k,v])=>`<div class="kaart"><div class="t">${k}</div><div class="n">${v}</div></div>`).join(''):'<div class="kaart">Geen actieve spelers</div>';
document.getElementById('sec').innerHTML=(d.sectors||[]).map(s=>`<div class="kaart"><div class="t">${s.team}</div><div class="n">${s.count}</div><div class="sub">${s.lat.toFixed(3)}, ${s.lon.toFixed(3)}</div></div>`).join('');}catch(e){}}
laad();setInterval(laad,5000);</script></body></html>"#;
    axum::response::Html(html).into_response()
}

async fn public_live(State(app): State<Arc<App>>, ws: WebSocketUpgrade) -> Response {
    if !app.cfg.web.public_view {
        return err(StatusCode::NOT_FOUND, "openbaar meekijken staat uit");
    }
    let delay = app.cfg.web.public_delay_s;
    ws.on_upgrade(move |s| live_socket(app, s, vec![ALL.to_string()], Some(delay), false))
}

/// Openbaar: alleen posities, markers en tekeningen; geen chat, privé of noodmeldingen.
fn public_ok(n: &Notice) -> bool {
    match n {
        Notice::Cot(c) => !c.private && c.chat.is_none() && c.emergency.is_none() && !c.cot_type.starts_with("b-t-f") && !c.cot_type.starts_with("t-x-c"),
        _ => false,
    }
}

/// Maximaal aantal wachtende berichten per openbare kijker (bij 300 s vertraging ruim 30 posities/s).
const VERTRAGING_MAX: usize = 10_000;

/// Vertraagde aflevering voor openbaar meekijken: FIFO met vaste vertraging en een bovengrens.
/// Is de rij vol, dan valt het oudste bericht weg (een kijker hoeft niet elke tussenpositie te zien).
struct Vertraging {
    vertraging: std::time::Duration,
    max: usize,
    rij: std::collections::VecDeque<(tokio::time::Instant, String)>,
    weggevallen: u64,
}

impl Vertraging {
    fn new(vertraging: std::time::Duration, max: usize) -> Self {
        Self { vertraging, max: max.max(1), rij: Default::default(), weggevallen: 0 }
    }

    fn zet(&mut self, nu: tokio::time::Instant, txt: String) {
        if self.rij.len() >= self.max {
            self.rij.pop_front();
            self.weggevallen += 1;
            if self.weggevallen.is_power_of_two() {
                tracing::debug!(weggevallen = self.weggevallen, "public live view: delay queue full");
            }
        }
        self.rij.push_back((nu + self.vertraging, txt));
    }

    fn volgende(&self) -> Option<tokio::time::Instant> {
        self.rij.front().map(|(t, _)| *t)
    }

    fn klaar(&mut self, nu: tokio::time::Instant) -> Option<String> {
        if self.volgende()? <= nu {
            self.rij.pop_front().map(|(_, t)| t)
        } else {
            None
        }
    }
}

async fn live_socket(app: Arc<App>, mut ws: WebSocket, groups: Vec<String>, public_delay: Option<u64>, snapshot: bool) {
    let public = public_delay.is_some();
    let delay_s = public_delay.unwrap_or_default();
    let mut rx = app.hub.notices();
    // eerst de huidige stand (openbaar: pas na de vertraging, via de stroom hieronder)
    if !public {
        for c in app.hub.snapshot(&groups).into_iter().chain(app.hub.recent_chats(&groups)) {
            let txt = serde_json::to_string(&Notice::Cot(c)).unwrap_or_default();
            if ws.send(Message::Text(txt.into())).await.is_err() {
                return;
            }
        }
        for c in app.hub.clients() {
            let txt = serde_json::to_string(&Notice::Connected { client: c }).unwrap_or_default();
            if ws.send(Message::Text(txt.into())).await.is_err() { return; }
        }
        if snapshot && ws.send(Message::Text(skirmtak_api::LIVE_READY.into())).await.is_err() {
            return;
        }
    }
    let (tx, mut out) = tokio::sync::mpsc::channel::<String>(1024);
    let feeder = tokio::spawn(async move {
        // Openbaar: één begrensde rij per kijker in plaats van een taak per bericht.
        let mut rij = Vertraging::new(std::time::Duration::from_secs(delay_s), VERTRAGING_MAX);
        loop {
            let volgende = rij.volgende();
            let n = tokio::select! {
                r = rx.recv() => match r {
                    Ok(n) => n,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(k)) => {
                        crate::metrics::lagged("live_websocket", k);
                        // De webapp vraagt na verbreken vanzelf een volledige nieuwe stand.
                        if snapshot { break; }
                        continue;
                    }
                    Err(_) => break,
                },
                _ = tokio::time::sleep_until(volgende.unwrap_or_else(tokio::time::Instant::now)), if volgende.is_some() => {
                    let mut weg = false;
                    while let Some(txt) = rij.klaar(tokio::time::Instant::now()) {
                        if tx.send(txt).await.is_err() { weg = true; break; }
                    }
                    if weg { break; }
                    continue;
                }
            };
            let visible = match &*n {
                Notice::Cot(c) => {
                    if public {
                        public_ok(&n)
                    } else {
                        // privéberichten alleen voor de commandopost (groep *)
                        shares(&c.groups, &groups) && (!c.private || groups.iter().any(|g| g == ALL))
                    }
                }
                _ => !public,
            };
            if !visible {
                continue;
            }
            let txt = serde_json::to_string(&*n).unwrap_or_default();
            if public {
                rij.zet(tokio::time::Instant::now(), txt);
            } else if tx.send(txt).await.is_err() {
                break;
            }
        }
    });
    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(10));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = heartbeat.tick(), if snapshot => {
                if ws.send(Message::Text(skirmtak_api::LIVE_HEARTBEAT.into())).await.is_err() { break; }
            }
            m = out.recv() => {
                let Some(m) = m else { break };
                if ws.send(Message::Text(m.into())).await.is_err() { break; }
            }
            r = ws.recv() => {
                match r { Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break, _ => {} }
            }
        }
    }
    feeder.abort();
}

// ---------- FreeTAKServer-compatibel ----------

#[derive(serde::Deserialize)]
struct FtsChat {
    message: String,
    #[serde(default)]
    sender: Option<String>,
}

async fn fts_chat(State(app): State<Arc<App>>, Admin(a): Admin, Json(c): Json<FtsChat>) -> Response {
    do_chat(&app, &ChatRequest { target: Target::All, text: c.message, sender: c.sender }, &a.username);
    ok()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FtsGeo {
    #[serde(default)]
    attitude: String,
    #[serde(default)]
    geo_object: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    timeout: Option<i64>,
    #[serde(default)]
    uid: Option<String>,
}

/// FTS: attitude (friendly/hostile/neutral/unknown/...) + omschrijving → CoT-type.
fn fts_type(attitude: &str, geo: &str) -> String {
    let a = match attitude.to_lowercase().as_str() {
        "friend" | "friendly" => "f",
        "hostile" | "enemy" => "h",
        "neutral" => "n",
        "suspect" => "s",
        "assumed friend" => "a",
        _ => "u",
    };
    let g = geo.to_lowercase();
    let rest = if g.contains("infantry") || g.contains("combat") {
        "G-U-C-I"
    } else if g.contains("vehicle") || g.contains("armor") {
        "G-E-V"
    } else if g.contains("air") || g.contains("drone") || g.contains("uav") {
        "A"
    } else {
        "G"
    };
    format!("a-{a}-{rest}")
}

async fn fts_geo(State(app): State<Arc<App>>, Admin(a): Admin, Json(g): Json<FtsGeo>) -> Response {
    let uid = g.uid.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let name = if g.name.is_empty() { g.geo_object.clone() } else { g.name.clone() };
    let xml = cot::marker(&uid, &fts_type(&g.attitude, &g.geo_object), &name, g.latitude, g.longitude, "", g.timeout.unwrap_or(600));
    send(&app, xml, &Target::All, &a.username);
    Json(json!({"uid": uid})).into_response()
}

#[derive(serde::Deserialize)]
struct FtsEmergency {
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    kind: String,
    latitude: f64,
    longitude: f64,
}

async fn fts_emergency(State(app): State<Arc<App>>, Admin(a): Admin, Json(e): Json<FtsEmergency>) -> Response {
    let kind = if e.kind.is_empty() { "911 Alert".to_string() } else { e.kind };
    let uid = format!("api-{}", uuid::Uuid::new_v4());
    let name = if e.name.is_empty() { "HQ".to_string() } else { e.name };
    send(&app, cot::emergency(&uid, &name, &kind, e.latitude, e.longitude, "", false), &Target::All, &a.username);
    Json(json!({"uid": format!("{uid}-9-1-1")})).into_response()
}

#[derive(serde::Deserialize)]
struct FtsUid {
    uid: String,
}

async fn fts_delete_emergency(State(app): State<Arc<App>>, Admin(a): Admin, Json(d): Json<FtsUid>) -> Response {
    send(&app, cot::delete(HQ_UID, &d.uid), &Target::All, &a.username);
    app.hub.forget(&d.uid);
    ok()
}

async fn fts_get_emergency(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    let list: Vec<_> = app.hub.snapshot(&[ALL.into()]).into_iter().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).collect();
    Json(json!({"json_list": list})).into_response()
}

#[derive(serde::Deserialize)]
struct FtsPresence {
    #[serde(default)]
    uid: Option<String>,
    #[serde(default)]
    how: Option<String>,
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    team: Option<String>,
}

async fn fts_presence(State(app): State<Arc<App>>, Admin(a): Admin, Json(p): Json<FtsPresence>) -> Response {
    let uid = p.uid.clone().unwrap_or_else(|| format!("api-{}", uuid::Uuid::new_v4()));
    let d = format!(
        r#"<contact callsign="{}"/><__group name="{}" role="{}"/><takv platform="SkirmTAK-API" version="{}" device="api" os="rust"/>"#,
        cot::esc(&p.name),
        cot::esc(p.team.as_deref().unwrap_or("White")),
        cot::esc(p.role.as_deref().unwrap_or("Team Member")),
        env!("CARGO_PKG_VERSION")
    );
    let xml = cot::event(&uid, "a-f-G-U-C", p.how.as_deref().unwrap_or("h-e"), p.latitude, p.longitude, 300, &d);
    send(&app, xml, &Target::All, &a.username);
    Json(json!({"uid": uid})).into_response()
}

// ---------- installatiewizard ----------

fn admin_exists(app: &App) -> bool {
    app.db.users().iter().any(|u| u.is_admin())
}

async fn setup_info(State(app): State<Arc<App>>) -> Json<SetupInfo> {
    let cfg = crate::config::load(&app.cfg_path).unwrap_or_else(|_| app.cfg.clone());
    Json(SetupInfo { needed: !admin_exists(&app), hostname: cfg.hostname, organization: cfg.ca.organization, fields: cfg.web.fields })
}

fn create_users(app: &App, list: &[NewUser]) -> BulkResult {
    let mut r = BulkResult::default();
    for n in list {
        let name = n.username.trim().to_lowercase();
        if name.is_empty() {
            continue;
        }
        let pw = if n.password.is_empty() { random_password() } else { n.password.clone() };
        let role = if n.role.is_empty() { "user" } else { n.role.as_str() };
        match app.db.add_user(&name, &pw, role, &n.groups) {
            Ok(()) => r.created.push(credentials(app, &name, pw)),
            Err(e) => r.errors.push(format!("{name}: {e}")),
        }
    }
    r
}

async fn setup(State(app): State<Arc<App>>, Json(req): Json<SetupRequest>) -> Response {
    if admin_exists(&app) {
        return err(StatusCode::CONFLICT, "de installatie is al gedaan");
    }
    if app.setup_code.is_empty() || req.code.trim() != app.setup_code {
        tracing::warn!("setup attempted with wrong code");
        return err(StatusCode::FORBIDDEN, "installatiecode klopt niet (zie het serverlog of data/installatiecode)");
    }
    if req.admin_password.len() < 8 {
        return bad("beheerderswachtwoord: minstens 8 tekens");
    }
    if req.hostname.trim().is_empty() {
        return bad("vul de servernaam in");
    }
    if let Err(e) = app.db.add_user(&req.admin_username.trim().to_lowercase(), &req.admin_password, "admin", &[ALL.to_string()]) {
        return bad(e);
    }
    let mut cfg = crate::config::load(&app.cfg_path).unwrap_or_else(|_| app.cfg.clone());
    cfg.hostname = req.hostname.trim().to_string();
    if !req.organization.trim().is_empty() {
        cfg.ca.organization = req.organization.trim().to_string();
    }
    cfg.web.public_view = req.public_view;
    cfg.web.public_delay_s = req.public_delay_s;
    cfg.pmr.enabled = req.pmr_enabled;
    if !req.pmr_source.trim().is_empty() {
        cfg.pmr.source = req.pmr_source.trim().to_string();
    }
    if !req.fields.is_empty() {
        cfg.web.fields = req.fields.clone();
    }
    if let Err(e) = crate::config::save(&app.cfg_path, &cfg) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    let restart = cfg != app.cfg;
    app.restart_needed.store(restart, Ordering::Relaxed);
    let _ = std::fs::remove_file(app.cfg.data_dir.join("installatiecode"));
    let players = create_users(&app, &req.players);
    let admin = req.admin_username.trim().to_lowercase();
    tracing::info!("setup complete: admin {admin}, {} players", players.created.len());
    let token = app.db.new_session(&admin, 24 * 7);
    let c = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", 7 * 86400);
    ([(header::SET_COOKIE, c)], Json(SetupDone { token, players, restart_needed: restart })).into_response()
}

async fn bulk_users(State(app): State<Arc<App>>, Admin(a): Admin, Json(list): Json<Vec<NewUser>>) -> Json<BulkResult> {
    let r = create_users(&app, &list);
    tracing::info!("{} adds {} players ({} errors)", a.username, r.created.len(), r.errors.len());
    Json(r)
}

// ---------- PMR446 ----------

async fn pmr_status(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<PmrStatus> {
    Json(app.pmr.status.read().unwrap().clone())
}

#[derive(serde::Deserialize)]
struct Transcript {
    source_id: u64,
    text: String,
}

async fn pmr_transcript(State(app): State<Arc<App>>, Admin(user): Admin, Json(body): Json<Transcript>) -> Response {
    if !user.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen voor beheerders");
    }
    if !app.events.pmr_transcript(body.source_id, &body.text, &user.username) {
        return bad("ongeldige tekst of verlopen PMR-uitzending");
    }
    ok()
}

async fn pmr_recordings(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<PmrRecording>> {
    Json(app.pmr.recordings())
}

fn safe_recording(name: &str) -> bool {
    name.ends_with(".wav") && !name.contains('/') && !name.contains("..")
}

async fn pmr_recording(State(app): State<Arc<App>>, Admin(_): Admin, Path(name): Path<String>) -> Response {
    if !safe_recording(&name) {
        return bad("ongeldige naam");
    }
    match tokio::fs::read(app.pmr.dir.join(&name)).await {
        Ok(d) => ([(header::CONTENT_TYPE, "audio/wav")], d).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn pmr_delete(State(app): State<Arc<App>>, Admin(_): Admin, Path(name): Path<String>) -> Response {
    if !safe_recording(&name) {
        return bad("ongeldige naam");
    }
    match std::fs::remove_file(app.pmr.dir.join(&name)) {
        Ok(()) => ok(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(serde::Deserialize)]
struct ListenQuery {
    /// Kanalen, komma-gescheiden; leeg = alle.
    #[serde(default)]
    ch: String,
}

/// Live meeluisteren: binaire berichten = [kanaal (1 byte)] + 8 kHz mono PCM16 little-endian.
async fn pmr_listen(State(app): State<Arc<App>>, Admin(_): Admin, Query(q): Query<ListenQuery>, ws: WebSocketUpgrade) -> Response {
    let chans: Vec<u8> = q.ch.split(',').filter_map(|c| c.trim().parse().ok()).collect();
    let mut rx = app.pmr.audio.subscribe();
    ws.on_upgrade(move |mut ws| async move {
        loop {
            tokio::select! {
                a = rx.recv() => {
                    let (ch, pcm) = match a {
                        Ok(a) => a,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    };
                    if !chans.is_empty() && !chans.contains(&ch) { continue; }
                    let mut b = Vec::with_capacity(1 + pcm.len() * 2);
                    b.push(ch);
                    b.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
                    if ws.send(Message::Binary(b.into())).await.is_err() { break; }
                }
                r = ws.recv() => {
                    match r { Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break, _ => {} }
                }
            }
        }
    })
}

// ---------- Meshtastic ----------

/// Spraakserver: kanalen en wie er in zit (iedereen die is ingelogd, ook kijkers).
async fn mumble_move(State(app): State<Arc<App>>, Auth(a): Auth, Json(body): Json<serde_json::Value>) -> Response {
    if !app.db.mag(&a, "mumble_admin") {
        return err(StatusCode::FORBIDDEN, "geen recht voor mumble-beheer");
    }
    let Some(m) = &app.mumble else { return err(StatusCode::NOT_FOUND, "spraakserver staat uit") };
    let naam = body["name"].as_str().unwrap_or("");
    let Some(ch) = body["channel_id"].as_u64() else { return bad("channel_id ontbreekt") };
    if m.admin_move(naam, ch as u32) {
        tracing::info!("mumble: {} moved {} to channel {}", a.username, naam, ch);
        ok()
    } else {
        err(StatusCode::NOT_FOUND, "gebruiker of kanaal niet gevonden")
    }
}

async fn mumble_mute(State(app): State<Arc<App>>, Auth(a): Auth, Json(body): Json<serde_json::Value>) -> Response {
    if !app.db.mag(&a, "mumble_admin") {
        return err(StatusCode::FORBIDDEN, "geen recht voor mumble-beheer");
    }
    let Some(m) = &app.mumble else { return err(StatusCode::NOT_FOUND, "spraakserver staat uit") };
    let naam = body["name"].as_str().unwrap_or("");
    let mute = body["mute"].as_bool().unwrap_or(false);
    let deaf = body["deaf"].as_bool().unwrap_or(false);
    if m.admin_mute(naam, mute, deaf) {
        tracing::info!("mumble: {} set {naam} mute={mute} deaf={deaf}", a.username);
        ok()
    } else {
        err(StatusCode::NOT_FOUND, "gebruiker niet gevonden")
    }
}

async fn mumble_kick(State(app): State<Arc<App>>, Auth(a): Auth, Json(body): Json<serde_json::Value>) -> Response {
    if !app.db.mag(&a, "mumble_admin") {
        return err(StatusCode::FORBIDDEN, "geen recht voor mumble-beheer");
    }
    let Some(m) = &app.mumble else { return err(StatusCode::NOT_FOUND, "spraakserver staat uit") };
    let naam = body["name"].as_str().unwrap_or("");
    if m.admin_kick(naam) {
        tracing::info!("mumble: {} kicked {naam}", a.username);
        ok()
    } else {
        err(StatusCode::NOT_FOUND, "gebruiker niet gevonden")
    }
}

async fn mumble_pmr_spreken(State(app): State<Arc<App>>, Auth(a): Auth, Json(body): Json<serde_json::Value>) -> Response {
    if !app.db.mag(&a, "mumble_admin") {
        return err(StatusCode::FORBIDDEN, "geen recht voor mumble-beheer");
    }
    let Some(m) = &app.mumble else { return err(StatusCode::NOT_FOUND, "spraakserver staat uit") };
    let (Some(id), Some(aan)) = (body["channel_id"].as_u64().and_then(|v| u32::try_from(v).ok()), body["enabled"].as_bool()) else {
        return err(StatusCode::BAD_REQUEST, "channel_id en enabled zijn verplicht");
    };
    if !m.set_pmr_spreken(id, aan) {
        return err(StatusCode::NOT_FOUND, "geen lokaal PMR-kanaal");
    }
    tracing::info!("mumble: {} zette pmr_spreken voor kanaal {id} op {aan}", a.username);
    Json(json!({ "ok": true, "pmr_spreken": aan })).into_response()
}

async fn mumble_status(State(app): State<Arc<App>>, Auth(a): Auth) -> Json<MumbleStatus> {
    let poort = app.cfg.mumble.listen.rsplit(':').next().unwrap_or("64738").to_string();
    Json(match &app.mumble {
        Some(m) => MumbleStatus { host: app.cfg.hostname.clone(), port: poort, mag_beheren: app.db.mag(&a, "mumble_admin"), ..m.status() },
        None => MumbleStatus { enabled: false, listen: app.cfg.mumble.listen.clone(), host: app.cfg.hostname.clone(), port: poort, ..Default::default() },
    })
}

/// `mumble://naam@server:poort/?title=…`: Mumla (Android) en Mumble (iOS/desktop) openen dit als nieuwe server.
pub fn mumble_link(app: &App, username: &str) -> Option<String> {
    app.mumble.as_ref()?;
    let poort = app.cfg.mumble.listen.rsplit(':').next().unwrap_or("64738");
    Some(format!("mumble://{username}@{}:{poort}/?title=SkirmTAK&version=1.2.0", app.cfg.hostname))
}

async fn meshcore_status(State(app): State<Arc<App>>, Auth(u): Auth) -> Json<Vec<skirmtak_api::MeshCoreStatus>> {
    Json(app.meshcore.iter().filter_map(|g| g.status(&app.hub, &u)).collect())
}

async fn mesh_status(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<skirmtak_api::MeshStatus>> {
    Json(app.mesh.status())
}

async fn mesh_send(State(app): State<Arc<App>>, Admin(a): Admin, Json(req): Json<skirmtak_api::MeshSend>) -> Response {
    let text = req.text.trim();
    if text.is_empty() {
        return bad("lege tekst");
    }
    let gws: Vec<_> = app.mesh.gateways.iter().filter(|g| req.gateway.as_ref().is_none_or(|n| *n == g.cfg.name)).collect();
    if gws.is_empty() {
        return err(StatusCode::NOT_FOUND, "geen Meshtastic-gateway actief");
    }
    tracing::info!("{} to mesh: {text}", a.username);
    for g in gws {
        g.send_text(text);
    }
    ok()
}

// ---------- kaartpakketten ----------

fn gepubliceerd(app: &App) -> impl Fn(&str) -> Option<String> {
    let files = app.db.files(Some("kaartpakket"), false);
    move |naam: &str| files.iter().filter(|f| f.name == naam).max_by(|a, b| a.created.cmp(&b.created)).map(|f| f.hash.clone())
}

async fn kaart_lijst(State(app): State<Arc<App>>, Admin(_): Admin) -> Json<Vec<skirmtak_api::KaartKit>> {
    Json(app.kaarten.overzicht(gepubliceerd(&app)))
}

async fn kaart_luchtfoto(State(app): State<Arc<App>>, Admin(a): Admin, Path(slug): Path<String>) -> Response {
    match app.kaarten.start_luchtfoto(&slug) {
        Ok(true) => {
            tracing::info!("{} downloads aerial imagery for {slug}", a.username);
            ok()
        }
        Ok(false) => bad("wordt al opgehaald"),
        Err(e) => err(StatusCode::NOT_FOUND, e.to_string()),
    }
}

async fn veld_tegel(
    State(app): State<Arc<App>>,
    Path((slug, z, x, y_ext)): Path<(String, u32, u32, String)>,
) -> Response {
    let y_str = y_ext.split('.').next().unwrap_or(&y_ext);
    let Ok(y) = y_str.parse::<u32>() else { return StatusCode::BAD_REQUEST.into_response() };
    let kaarten = app.kaarten.clone();
    let Some(data) = tokio::task::spawn_blocking(move || kaarten.tegel(&slug, z, x, y)).await.ok().flatten() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = if data.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "public, max-age=86400")], data).into_response()
}

async fn kaart_pakket(State(app): State<Arc<App>>, Admin(_): Admin, Path(slug): Path<String>) -> Response {
    let k = app.kaarten.clone();
    match tokio::task::spawn_blocking(move || k.pakket(&slug)).await {
        Ok(Ok((naam, zip))) => (
            [(header::CONTENT_TYPE, "application/zip".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{naam}\""))],
            zip,
        )
            .into_response(),
        Ok(Err(e)) => err(StatusCode::NOT_FOUND, e.to_string()),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn kaart_objecten(State(app): State<Arc<App>>, Auth(_): Auth, Path(slug): Path<String>) -> Response {
    match app.kaarten.objecten(&slug) {
        Some(g) => Json(g).into_response(),
        None => err(StatusCode::NOT_FOUND, "onbekend veld"),
    }
}

/// Pakket op de server zetten (ATAK: Data Packages → server) en eventueel naar alle telefoons sturen.
async fn kaart_publiceer(State(app): State<Arc<App>>, Admin(a): Admin, Path(slug): Path<String>, Json(p): Json<skirmtak_api::Publiceer>) -> Response {
    let k = app.kaarten.clone();
    let s = slug.clone();
    let (naam, zip) = match tokio::task::spawn_blocking(move || k.pakket(&s)).await {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return err(StatusCode::NOT_FOUND, e.to_string()),
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let hash = match crate::marti::store_file(&app, &zip, &naam, "application/x-zip-compressed", Some(&a.username), Some(HQ_UID), "kaartpakket") {
        Ok(h) => h,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    if p.push {
        let port = app.cfg.listen.marti.rsplit(':').next().unwrap_or("8443");
        let url = format!("https://{}:{port}/Marti/sync/content?hash={hash}", app.cfg.hostname);
        send(&app, cot::fileshare(HQ_UID, "HQ", &naam, &url, &hash, zip.len()), &Target::All, &a.username);
        tracing::info!("{} sends {naam} to all devices", a.username);
    }
    Json(json!({"ok": true, "hash": hash, "size": zip.len()})).into_response()
}

#[cfg(test)]
mod taal_tests {
    use super::*;

    #[test]
    fn taal_kiezen_en_koppelfout() {
        let mut h = HeaderMap::new();
        assert!(!taal_engels(false, &h, None));
        h.insert(header::ACCEPT_LANGUAGE, "en-GB,en;q=0.9".parse().unwrap());
        assert!(taal_engels(false, &h, None));
        assert!(!taal_engels(false, &h, Some("x=1&lang=nl")));
        assert!(taal_engels(false, &HeaderMap::new(), Some("lang=en")));
        assert!(taal_engels(true, &HeaderMap::new(), None));
        assert!(!taal_engels(false, &HeaderMap::new(), None));
        let p = pagina(true, vertaal(true, "Link verlopen"), "");
        assert!(p.contains(r#"<html lang="en">"#) && p.contains("<title>Link expired · SkirmTAK</title>"));
        assert!(pagina(false, "x", "").contains(r#"<html lang="nl">"#));
    }

    #[test]
    fn haversine_afstand_test() {
        let d = haversine_m(52.52905, 5.52870, 52.52995, 5.52870);
        assert!((95.0..=105.0).contains(&d), "verwacht ~100 m, kreeg {d}");
        assert_eq!(privacy_aantal(0), "0");
        assert_eq!(privacy_aantal(3), "<5");
        assert_eq!(privacy_aantal(7), "5–10");
    }
}

#[cfg(test)]
mod vertraging_tests {
    use super::Vertraging;
    use std::time::Duration;
    use tokio::time::Instant;

    #[test]
    fn vaste_vertraging_en_bovengrens() {
        let mut v = Vertraging::new(Duration::from_secs(300), 3);
        let t0 = Instant::now();
        for i in 0..5 {
            v.zet(t0 + Duration::from_secs(i), format!("m{i}"));
        }
        assert_eq!(v.weggevallen, 2, "oudste twee vallen weg");
        assert_eq!(v.klaar(t0 + Duration::from_secs(301)), None, "m2 is pas na 302 s aan de beurt");
        assert_eq!(v.volgende(), Some(t0 + Duration::from_secs(302)));
        let alles: Vec<_> = std::iter::from_fn(|| v.klaar(t0 + Duration::from_secs(400))).collect();
        assert_eq!(alles, ["m2", "m3", "m4"]);
        assert_eq!(v.volgende(), None);
    }
}

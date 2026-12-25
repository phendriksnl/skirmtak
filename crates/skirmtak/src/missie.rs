//! Mission Maker en kaartacties voor spelers (branch `ian`, feedback van Ian v0.1).
//!
//! - **Mission Maker:** een beheerder bereidt een tactisch plan voor (doelen, POI's, markers, routes, verwachte
//!   opfor, voorgestelde FOB). Elke stap komt pas op de kaart (web en ATAK) als hij aan de beurt is: op een tijd na
//!   de start, of met de hand. Daarna verdwijnt hij weer (duur) of als hij is afgerond. Spelers zien alleen wat nu
//!   actief is, nooit het hele plan.
//! - **Kaartacties:** iedere speler kan een marker zetten en pingen (team, iedereen of spelers in de buurt), met
//!   een timer; een route- of flanklijn tekenen (aanval, verdediging, escorte); SOS sturen (onder vuur, geraakt);
//!   en zichzelf dempen of stil zetten in de spraak.
//!
//! Markers met een timer gaan in de ingebouwde missie `kaart`, zodat dezelfde planner ze op tijd laat verschijnen
//! en weer weghaalt.

use crate::cot;
use crate::hub::ALL;
use crate::web::{bad, do_chat, do_delete, err, ok, send, Admin, Auth};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::params;
use skirmtak_api::{ChatRequest, CotNotice, Missie, MissieLopend, MissieStap, SpelerMarker, SpelerRoute, SpelerSos, Target, User, MISSIE_SOORTEN, ROUTE_SOORTEN};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS missies (id TEXT PRIMARY KEY, data TEXT NOT NULL);";

/// Id van de ingebouwde missie voor markers met een timer van de kaart.
const KAART: &str = "kaart";

/// uid's die de planner nu op de kaart heeft gezet (om ze weer weg te halen).
static GEPUBLICEERD: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/missies", get(api_lijst))
        .route("/api/missies/status", get(api_status))
        .route("/api/missies/{id}", put(api_opslaan).delete(api_weg))
        .route("/api/missies/{id}/start", post(api_start))
        .route("/api/missies/{id}/stap/{stap}", post(api_stap))
        .route("/api/me/marker", post(api_marker))
        .route("/api/me/route", post(api_route))
        .route("/api/me/sos", post(api_sos))
        .route("/api/me/spraak", post(api_spraak))
}

// ---------------- opslag ----------------

pub fn alle(app: &App) -> Vec<Missie> {
    app.db
        .met(|c| {
            let mut q = c.prepare("SELECT data FROM missies ORDER BY id")?;
            let v: Vec<String> = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(v)
        })
        .unwrap_or_default()
        .iter()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect()
}

fn een(app: &App, id: &str) -> Option<Missie> {
    alle(app).into_iter().find(|m| m.id == id)
}

fn bewaar(app: &App, m: &Missie) -> anyhow::Result<()> {
    let s = serde_json::to_string(m)?;
    app.db.met(|c| c.execute("INSERT INTO missies(id, data) VALUES(?1, ?2) ON CONFLICT(id) DO UPDATE SET data = excluded.data", params![m.id, s]))?;
    Ok(())
}

fn nu() -> DateTime<Utc> {
    Utc::now()
}

fn rfc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Minuten sinds de start van de missie (`None` als hij niet loopt).
pub fn minuten(m: &Missie, nu: DateTime<Utc>) -> Option<f64> {
    let s = DateTime::parse_from_rfc3339(m.gestart.as_deref()?).ok()?;
    Some((nu - s.with_timezone(&Utc)).num_milliseconds() as f64 / 60_000.0)
}

fn uid(m: &Missie, s: &MissieStap) -> String {
    format!("MISSIE-{}-{}", m.id, s.id)
}

fn kort_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

fn doel_van(m: &Missie) -> Target {
    if m.groep.trim().is_empty() {
        Target::All
    } else {
        Target::Group { group: m.groep.trim().to_string() }
    }
}

fn argb(route: &str) -> u32 {
    ROUTE_SOORTEN.iter().find(|r| r.0 == route).map(|r| r.1).unwrap_or(ROUTE_SOORTEN[0].1)
}

fn route_label(soort: &str) -> &'static str {
    match soort {
        "verdediging" => "VERDEDIG",
        "escorte" => "ESCORTE",
        _ => "AANVAL",
    }
}

/// CoT-bericht voor een stap (zonder ontvanger). `rest_s` = seconden tot hij verdwijnt.
fn stap_cot(m: &Missie, s: &MissieStap, rest_s: i64) -> Option<String> {
    let [la, lo] = *s.punten.first()?;
    let id = uid(m, s);
    let stale = rest_s.clamp(60, 7 * 86400);
    let opm = s.opmerking.as_str();
    Some(match s.soort.as_str() {
        "route" if s.punten.len() >= 2 => cot::lijn(&id, &format!("{} {}", route_label(&s.route), s.naam), &s.punten, argb(&s.route), opm, stale),
        "doel" => cot::marker(&id, "b-m-p-s-m", &format!("DOEL {}", s.naam), la, lo, opm, stale),
        "poi" => cot::marker(&id, "b-m-p-s-m", &format!("POI {}", s.naam), la, lo, opm, stale),
        "opfor" => cot::marker(&id, "a-h-G", &format!("OPFOR? {}", s.naam), la, lo, opm, stale),
        "fob" => cot::marker(&id, "a-f-G-U-C-H", &format!("FOB {}", s.naam), la, lo, opm, stale),
        _ => {
            let t = if s.route.starts_with("a-") || s.route.starts_with("b-") { s.route.as_str() } else { "b-m-p-s-m" };
            let opm = match s.timer.as_str() {
                "vasthouden" => format!("HOLD · {opm}"),
                _ => opm.to_string(),
            };
            cot::marker(&id, t, &s.naam, la, lo, opm.trim_end_matches(" · "), stale)
        }
    })
}

/// Seconden tot de stap verdwijnt (duur of einde van de dag).
fn rest_s(s: &MissieStap, min: f64) -> i64 {
    match (s.na_min, s.duur_min, s.hand) {
        (Some(na), Some(d), false) => (((na + d) as f64 - min) * 60.0) as i64,
        _ => 12 * 3600,
    }
}

/// Melding in de chat als een stap verschijnt.
fn aankondiging(s: &MissieStap) -> Option<String> {
    let pos = s.punten.first().map(|[a, b]| format!(" ({a:.5}, {b:.5})")).unwrap_or_default();
    Some(match s.soort.as_str() {
        "doel" => format!("🎯 Nieuw doel: {}{pos}", s.naam),
        "poi" => format!("📍 POI: {}{pos}", s.naam),
        "route" => format!("➜ Route {}: {}", route_label(&s.route), s.naam),
        "opfor" => format!("⚠ Verwachte opfor: {}{pos}", s.naam),
        "fob" => format!("⛺ Voorgestelde FOB: {}{pos}", s.naam),
        _ if s.timer == "vasthouden" => format!("⏱ Vasthouden: {}{pos}", s.naam),
        _ => return None,
    })
}

/// Eén ronde van de planner: wat nu actief is publiceren, wat niet meer actief is weghalen.
pub fn ronde(app: &App) {
    let t = nu();
    let mut nu_aan: HashSet<String> = HashSet::new();
    let mut nieuw: Vec<(Missie, MissieStap, f64)> = vec![];
    let mut vorige_guard = GEPUBLICEERD.lock().unwrap();
    let eerste = vorige_guard.is_none();
    let vorige = vorige_guard.get_or_insert_with(HashSet::new);
    for m in alle(app) {
        let min = minuten(&m, t);
        for s in m.stappen.iter().filter(|s| s.actief(min)) {
            let u = uid(&m, s);
            if !vorige.contains(&u) {
                nieuw.push((m.clone(), s.clone(), min.unwrap_or(0.0)));
            }
            nu_aan.insert(u);
        }
    }
    let weg: Vec<String> = vorige.difference(&nu_aan).cloned().collect();
    *vorige = nu_aan;
    drop(vorige_guard);
    for u in weg {
        do_delete(app, &u, "missie");
    }
    for (m, s, min) in nieuw {
        if let Some(xml) = stap_cot(&m, &s, rest_s(&s, min)) {
            send(app, xml, &doel_van(&m), "missie");
        }
        // na een herstart niet alles opnieuw aankondigen
        if !eerste {
            if let Some(tekst) = aankondiging(&s) {
                let afz = if m.kaart && !s.door.is_empty() { s.door.clone() } else { "Missie".into() };
                do_chat(app, &ChatRequest { target: doel_van(&m), text: tekst, sender: Some(afz) }, "missie");
            }
        }
    }
}

/// Achtergrondtaak: elke 5 seconden een ronde; ruimt ook verlopen kaartmarkers op.
pub async fn achtergrond(app: Arc<App>) {
    let mut tik = tokio::time::interval(std::time::Duration::from_secs(5));
    let mut n = 0u32;
    loop {
        tik.tick().await;
        ronde(&app);
        n += 1;
        if n.is_multiple_of(60) {
            opruimen(&app);
        }
    }
}

/// Kaartmarkers waarvan de tijd om is uit de ingebouwde missie halen.
fn opruimen(app: &App) {
    let Some(mut m) = een(app, KAART) else { return };
    let min = minuten(&m, nu());
    let voor = m.stappen.len();
    m.stappen.retain(|s| match (min, s.na_min, s.duur_min) {
        (Some(min), Some(na), Some(d)) => min < (na + d) as f64 + 1.0,
        _ => true,
    });
    if m.stappen.len() != voor {
        let _ = bewaar(app, &m);
    }
}

// ---------------- Mission Maker (beheer) ----------------

async fn api_lijst(State(app): State<Arc<App>>, Admin(_a): Admin) -> Response {
    Json(alle(&app).into_iter().filter(|m| !m.kaart).collect::<Vec<_>>()).into_response()
}

fn controleer(m: &Missie) -> Result<(), String> {
    if m.naam.trim().is_empty() {
        return Err("geef de missie een naam".into());
    }
    if m.id.is_empty() || m.id.starts_with(KAART) || !m.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("ongeldig missie-id".into());
    }
    for s in &m.stappen {
        if !MISSIE_SOORTEN.contains(&s.soort.as_str()) {
            return Err(format!("onbekende soort stap: {}", s.soort));
        }
        if s.punten.is_empty() {
            return Err(format!("stap '{}' heeft nog geen plek op de kaart", s.naam));
        }
        if s.soort == "route" && s.punten.len() < 2 {
            return Err(format!("route '{}' heeft minstens twee punten nodig", s.naam));
        }
        if s.punten.iter().any(|[a, b]| !(-90.0..=90.0).contains(a) || !(-180.0..=180.0).contains(b)) {
            return Err("ongeldige coördinaten".into());
        }
    }
    Ok(())
}

async fn api_opslaan(State(app): State<Arc<App>>, Admin(a): Admin, Path(id): Path<String>, Json(mut m): Json<Missie>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    m.id = id;
    m.kaart = false;
    for s in m.stappen.iter_mut().filter(|s| s.id.is_empty()) {
        s.id = kort_id();
    }
    // looptoestand (gestart, hand, klaar) blijft van de server
    if let Some(oud) = een(&app, &m.id) {
        m.gestart = oud.gestart;
    }
    if let Err(e) = controleer(&m) {
        return bad(e);
    }
    match bewaar(&app, &m) {
        Ok(()) => {
            tracing::info!("{} saves mission {} ({} steps)", a.username, m.naam, m.stappen.len());
            ronde(&app);
            Json(m).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_weg(State(app): State<Arc<App>>, Admin(a): Admin, Path(id): Path<String>) -> Response {
    if a.is_viewer() || id.starts_with(KAART) {
        return err(StatusCode::FORBIDDEN, "niet toegestaan");
    }
    let _ = app.db.met(|c| c.execute("DELETE FROM missies WHERE id = ?1", [&id]));
    tracing::info!("{} deletes mission {id}", a.username);
    ronde(&app);
    ok()
}

#[derive(serde::Deserialize)]
struct StartVraag {
    aan: bool,
}

async fn api_start(State(app): State<Arc<App>>, Admin(a): Admin, Path(id): Path<String>, Json(v): Json<StartVraag>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    let Some(mut m) = een(&app, &id) else { return err(StatusCode::NOT_FOUND, "onbekende missie") };
    m.gestart = v.aan.then(|| rfc(nu()));
    if !v.aan {
        for s in m.stappen.iter_mut() {
            s.hand = false;
            s.klaar = false;
        }
    }
    if let Err(e) = bewaar(&app, &m) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    tracing::info!("{} {} mission {}", a.username, if v.aan { "starts" } else { "stops" }, m.naam);
    if v.aan {
        do_chat(&app, &ChatRequest { target: doel_van(&m), text: format!("▶ Missie gestart: {}", m.naam), sender: Some("Missie".into()) }, &a.username);
    }
    ronde(&app);
    Json(m).into_response()
}

#[derive(serde::Deserialize)]
struct StapVraag {
    hand: Option<bool>,
    klaar: Option<bool>,
}

async fn api_stap(State(app): State<Arc<App>>, Admin(a): Admin, Path((id, stap)): Path<(String, String)>, Json(v): Json<StapVraag>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    let Some(mut m) = een(&app, &id) else { return err(StatusCode::NOT_FOUND, "onbekende missie") };
    if m.gestart.is_none() {
        return bad("start eerst de missie");
    }
    let Some(s) = m.stappen.iter_mut().find(|s| s.id == stap) else { return err(StatusCode::NOT_FOUND, "onbekende stap") };
    if let Some(h) = v.hand {
        s.hand = h;
    }
    if let Some(k) = v.klaar {
        s.klaar = k;
    }
    if let Err(e) = bewaar(&app, &m) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    ronde(&app);
    Json(m).into_response()
}

/// Wat er voor deze gebruiker nu loopt: alleen actieve stappen en het huidige doel.
pub fn lopend(app: &App, u: &User) -> Vec<MissieLopend> {
    let t = nu();
    alle(app)
        .into_iter()
        .filter(|m| m.gestart.is_some() && (m.groep.trim().is_empty() || u.groups.iter().any(|g| g == m.groep.trim()) || u.can_view()))
        .filter(|m| !(m.kaart && m.stappen.is_empty()))
        .map(|m| {
            let min = minuten(&m, t);
            let actief: Vec<MissieStap> = m.stappen.iter().filter(|s| s.actief(min)).cloned().collect();
            let nog = m.stappen.iter().filter(|s| !s.klaar && !s.actief(min) && s.na_min.is_some_and(|na| min.is_some_and(|x| x < na as f64))).count();
            MissieLopend { id: m.id.clone(), naam: m.naam.clone(), gestart: m.gestart.clone(), doel: m.huidig_doel(min).cloned(), actief, nog }
        })
        .collect()
}

async fn api_status(State(app): State<Arc<App>>, Auth(u): Auth) -> Response {
    Json(lopend(&app, &u)).into_response()
}

// ---------------- kaartacties van spelers ----------------

fn geen_kijker(u: &User) -> Result<(), Response> {
    if u.is_viewer() {
        Err(err(StatusCode::FORBIDDEN, "kijkmodus: alleen bekijken"))
    } else {
        Ok(())
    }
}

/// Eigen groepen als ontvanger (of iedereen als je in geen groep zit).
fn team_doel(u: &User) -> Vec<Target> {
    if u.groups.is_empty() {
        vec![Target::All]
    } else {
        u.groups.iter().map(|g| Target::Group { group: g.clone() }).collect()
    }
}

/// Afstand in meters (groot-cirkel).
pub fn afstand_m(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (f1, f2) = (a[0].to_radians(), b[0].to_radians());
    let (df, dl) = ((b[0] - a[0]).to_radians(), (b[1] - a[1]).to_radians());
    let h = (df / 2.0).sin().powi(2) + f1.cos() * f2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().atan2((1.0 - h).sqrt())
}

/// Spelers (callsigns) binnen `straal` meter van een punt, op basis van hun laatste positie.
fn in_de_buurt(app: &App, punt: [f64; 2], straal: f64) -> Vec<String> {
    let mut v: Vec<String> = app
        .hub
        .snapshot(&[ALL.to_string()])
        .into_iter()
        .filter(|c| c.cot_type.starts_with("a-") && c.team.is_some())
        .filter(|c| afstand_m(punt, [c.lat, c.lon]) <= straal)
        .filter_map(|c| c.callsign)
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Laatste eigen positie van een gebruiker (telefoon of browser-GPS).
fn eigen_positie(app: &App, username: &str) -> Option<CotNotice> {
    app.hub
        .snapshot(&[ALL.to_string()])
        .into_iter()
        .filter(|c| c.sender.as_deref() == Some(username) && c.cot_type.starts_with("a-") && c.team.is_some())
        .max_by(|a, b| a.time.cmp(&b.time))
}

fn ontvangers(app: &App, u: &User, naar: &str, punt: [f64; 2], straal: f64) -> Vec<Target> {
    match naar {
        "iedereen" => vec![Target::All],
        "dichtbij" => in_de_buurt(app, punt, straal).into_iter().map(|callsign| Target::Callsign { callsign }).collect(),
        _ => team_doel(u),
    }
}

async fn api_marker(State(app): State<Arc<App>>, Auth(u): Auth, Json(m): Json<SpelerMarker>) -> Response {
    if let Err(r) = geen_kijker(&u) {
        return r;
    }
    if !(-90.0..=90.0).contains(&m.lat) || !(-180.0..=180.0).contains(&m.lon) || (m.lat == 0.0 && m.lon == 0.0) {
        return bad("ongeldige coördinaten");
    }
    let naam = if m.naam.trim().is_empty() { format!("{} ping", u.username) } else { m.naam.trim().chars().take(60).collect() };
    let punt = [m.lat, m.lon];
    let straal = m.straal_m.unwrap_or(250.0).clamp(25.0, 5000.0);
    let cot_type = if m.cot_type.starts_with("a-") || m.cot_type.starts_with("b-") { m.cot_type.clone() } else { "b-m-p-s-m".into() };
    let doelen = ontvangers(&app, &u, &m.naar, punt, straal);
    if doelen.is_empty() {
        return bad("niemand in de buurt");
    }
    let timer = m.timer.as_str();
    if matches!(timer, "enkel" | "vasthouden" | "start-eind") {
        // via de planner: verschijnt (eventueel later) en verdwijnt vanzelf
        let duur = m.duur_min.clamp(1, 24 * 60);
        let over = if timer == "start-eind" { m.over_min.min(24 * 60) } else { 0 };
        let groep = match (m.naar.as_str(), u.groups.first()) {
            ("iedereen", _) | (_, None) => String::new(),
            (_, Some(g)) => g.clone(),
        };
        // één ingebouwde kaartmissie per ontvangende groep
        let id = if groep.is_empty() { KAART.to_string() } else { format!("{KAART}-{}", groep.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "")) };
        let mut k = een(&app, &id).unwrap_or_else(|| Missie { id: id.clone(), naam: format!("Kaartmarkers {groep}").trim().to_string(), groep: groep.clone(), kaart: true, ..Default::default() });
        k.gestart.get_or_insert_with(|| rfc(nu()));
        let min = minuten(&k, nu()).unwrap_or(0.0).max(0.0).floor() as u32;
        let stap = MissieStap {
            id: kort_id(),
            soort: "marker".into(),
            naam: naam.clone(),
            opmerking: m.opmerking.clone(),
            punten: vec![punt],
            route: cot_type,
            na_min: Some(min + over),
            duur_min: Some(duur + 1),
            timer: timer.into(),
            door: u.username.clone(),
            ..Default::default()
        };
        k.stappen.push(stap);
        if let Err(e) = bewaar(&app, &k) {
            return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
        ronde(&app);
    } else {
        let uid = uuid::Uuid::new_v4().to_string();
        let xml = cot::marker(&uid, &cot_type, &naam, m.lat, m.lon, &m.opmerking, 6 * 3600);
        for d in &doelen {
            send(&app, xml.clone(), d, &u.username);
        }
    }
    if m.ping {
        let tekst = format!("📍 {naam} ({:.5}, {:.5}){}", m.lat, m.lon, if m.opmerking.trim().is_empty() { String::new() } else { format!(": {}", m.opmerking.trim()) });
        for d in &doelen {
            do_chat(&app, &ChatRequest { target: d.clone(), text: tekst.clone(), sender: Some(u.username.clone()) }, &u.username);
        }
    }
    tracing::info!("{} places marker {naam} for {} ({} recipients)", u.username, m.naar, doelen.len());
    Json(serde_json::json!({"ok": true, "ontvangers": doelen.len()})).into_response()
}

async fn api_route(State(app): State<Arc<App>>, Auth(u): Auth, Json(r): Json<SpelerRoute>) -> Response {
    if let Err(e) = geen_kijker(&u) {
        return e;
    }
    if r.punten.len() < 2 || r.punten.len() > 50 {
        return bad("een route heeft 2 tot 50 punten");
    }
    if r.punten.iter().any(|[a, b]| !(-90.0..=90.0).contains(a) || !(-180.0..=180.0).contains(b)) {
        return bad("ongeldige coördinaten");
    }
    let soort = if ROUTE_SOORTEN.iter().any(|x| x.0 == r.soort) { r.soort.as_str() } else { "aanval" };
    let naam = format!("{} {}", route_label(soort), if r.naam.trim().is_empty() { u.username.as_str() } else { r.naam.trim() });
    let duur = if r.duur_min == 0 { 60 } else { r.duur_min.min(24 * 60) } as i64;
    let xml = cot::lijn(&uuid::Uuid::new_v4().to_string(), &naam, &r.punten, argb(soort), &format!("{soort} · {}", u.username), duur * 60);
    let doelen = if r.naar == "iedereen" { vec![Target::All] } else { team_doel(&u) };
    for d in &doelen {
        send(&app, xml.clone(), d, &u.username);
        do_chat(&app, &ChatRequest { target: d.clone(), text: format!("➜ {naam}"), sender: Some(u.username.clone()) }, &u.username);
    }
    tracing::info!("{} draws route {naam} ({} points)", u.username, r.punten.len());
    ok()
}

async fn api_sos(State(app): State<Arc<App>>, Auth(u): Auth, Json(s): Json<SpelerSos>) -> Response {
    if let Err(e) = geen_kijker(&u) {
        return e;
    }
    let pos = match (s.lat, s.lon) {
        (Some(a), Some(b)) => Some([a, b]),
        _ => eigen_positie(&app, &u.username).map(|c| [c.lat, c.lon]),
    };
    let Some([la, lo]) = pos else {
        return bad("je positie is onbekend: zet GPS aan (telefoon of browser)");
    };
    let (soort, tekst) = match s.soort.as_str() {
        "geraakt" => ("Ring The Bell", format!("💥 {} is GERAAKT", u.username)),
        _ => ("In Contact", format!("🔥 {} ONDER VUUR / onderdrukt", u.username)),
    };
    let xml = cot::emergency(&format!("SOS-{}", u.username), &u.username, soort, la, lo, &tekst, s.intrekken);
    for d in team_doel(&u) {
        send(&app, xml.clone(), &d, &u.username);
        let t = if s.intrekken { format!("✓ {}: SOS ingetrokken", u.username) } else { format!("{tekst} ({la:.5}, {lo:.5})") };
        do_chat(&app, &ChatRequest { target: d, text: t, sender: Some(u.username.clone()) }, &u.username);
    }
    if s.soort == "geraakt" && !s.intrekken {
        let _ = app.db.lifestate_set(&u.username, skirmtak_api::SpelerStatus::Hit);
    }
    tracing::info!("{} SOS {} {}", u.username, s.soort, if s.intrekken { "cancelled" } else { "" });
    ok()
}

#[derive(serde::Deserialize)]
struct SpraakVraag {
    #[serde(default)]
    mute: bool,
    #[serde(default)]
    deaf: bool,
}

/// Jezelf dempen (mute) of stil zetten (niets horen en niets zeggen) in de ingebouwde Mumble-spraak.
async fn api_spraak(State(app): State<Arc<App>>, Auth(u): Auth, Json(v): Json<SpraakVraag>) -> Response {
    let Some(m) = &app.mumble else { return err(StatusCode::NOT_FOUND, "spraakserver staat uit") };
    if m.admin_mute(&u.username, v.mute, v.deaf) {
        ok()
    } else {
        err(StatusCode::NOT_FOUND, "je bent niet verbonden met de spraak (Mumla/Mumble)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn afstand() {
        let d = afstand_m([52.0, 5.0], [52.001, 5.0]);
        assert!((d - 111.2).abs() < 1.0, "{d}");
    }

    #[test]
    fn stap_naar_cot() {
        let m = Missie { id: "m1".into(), ..Default::default() };
        let r = MissieStap { id: "r".into(), soort: "route".into(), naam: "Flank".into(), route: "escorte".into(), punten: vec![[52.0, 5.0], [52.1, 5.1]], ..Default::default() };
        let x = stap_cot(&m, &r, 600).unwrap();
        let e = cot::Event::parse(&x).unwrap();
        assert_eq!(e.uid, "MISSIE-m1-r");
        assert_eq!(e.cot_type, "u-d-f");
        assert_eq!(e.callsign.as_deref(), Some("ESCORTE Flank"));
        let d = MissieStap { id: "d".into(), soort: "doel".into(), naam: "Brug".into(), punten: vec![[52.0, 5.0]], ..Default::default() };
        let e = cot::Event::parse(&stap_cot(&m, &d, 600).unwrap()).unwrap();
        assert_eq!(e.callsign.as_deref(), Some("DOEL Brug"));
    }

    #[test]
    fn missie_controle() {
        let mut m = Missie { id: "m1".into(), naam: "Test".into(), ..Default::default() };
        assert!(controleer(&m).is_ok());
        m.stappen.push(MissieStap { soort: "route".into(), naam: "x".into(), punten: vec![[52.0, 5.0]], ..Default::default() });
        assert!(controleer(&m).is_err());
        m.id = KAART.into();
        assert!(controleer(&m).is_err());
    }
}

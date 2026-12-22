//! Evenementmodus (eerste bouwblok): regels per teamserver-koppeling en kanten (rood/blauw).
//!
//! Basis voor federatie tussen een evenementserver (bijv. Balls & Arrows) en teamservers:
//! - Veiligheid (`emergency`, `cease_fire`, `sos`, `endex`) gaat **altijd** door.
//! - Interne teamchat verlaat de teamserver nooit.
//! - Naar de **andere kant** gaat nooit een positie of tactische marker.
//! - Binnen dezelfde kant wordt alleen gedeeld als **beide** teams dat aan hebben staan.

use crate::web::Admin;
use crate::App;
use axum::extract::State;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KoppelRegel {
    /// Kant van dit team, bijv. `"Rood"`, `"Blauw"`, of leeg (geen kant).
    pub kant: String,
    /// Deelt spelersposities met spelleiding en marshals (voor veiligheid).
    pub deel_posities_met_leiding: bool,
    /// Deelt spelersposities met andere teams op dezelfde kant (vereist wederzijdse toestemming).
    pub deel_posities_met_kant: bool,
    /// Deelt kant-chat met andere teams op dezelfde kant.
    pub deel_chat_met_kant: bool,
    /// Is deze koppeling spelleiding / marshal?
    pub is_leiding: bool,
}

impl Default for KoppelRegel {
    fn default() -> Self {
        Self {
            kant: String::new(),
            deel_posities_met_leiding: true,
            deel_posities_met_kant: false,
            deel_chat_met_kant: false,
            is_leiding: false,
        }
    }
}

/// Soort bericht voor het filteren tussen gekoppelde servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventSoort {
    Veiligheid,
    Positie,
    MarkerKant,
    ChatKant,
    ChatIntern,
}

/// Besluit of een bericht van `van` doorgestuurd mag worden naar `naar`.
pub fn mag_doorsturen(van: &KoppelRegel, naar: &KoppelRegel, soort: EventSoort) -> bool {
    match soort {
        // Veiligheid (SOS, medic, CEASE FIRE, ENDEX) gaat ALTIJD door.
        EventSoort::Veiligheid => true,
        // Interne teamchat verlaat de teamserver nooit.
        EventSoort::ChatIntern => false,
        EventSoort::Positie => {
            if naar.is_leiding {
                return van.deel_posities_met_leiding;
            }
            let zelfde_kant = !van.kant.is_empty() && van.kant.eq_ignore_ascii_case(&naar.kant);
            zelfde_kant && van.deel_posities_met_kant && naar.deel_posities_met_kant
        }
        EventSoort::MarkerKant => {
            if naar.is_leiding {
                return true;
            }
            let zelfde_kant = !van.kant.is_empty() && van.kant.eq_ignore_ascii_case(&naar.kant);
            zelfde_kant && van.deel_posities_met_kant && naar.deel_posities_met_kant
        }
        EventSoort::ChatKant => {
            if naar.is_leiding {
                return true;
            }
            let zelfde_kant = !van.kant.is_empty() && van.kant.eq_ignore_ascii_case(&naar.kant);
            zelfde_kant && van.deel_chat_met_kant && naar.deel_chat_met_kant
        }
    }
}

#[derive(Default)]
pub struct EvenementRegels {
    regels: Mutex<BTreeMap<String, KoppelRegel>>,
}

impl EvenementRegels {
    pub fn snapshot(&self) -> BTreeMap<String, KoppelRegel> {
        self.regels.lock().unwrap().clone()
    }

    pub fn zet(&self, team: String, regel: KoppelRegel) {
        self.regels.lock().unwrap().insert(team.to_lowercase(), regel);
    }
}

async fn lees(State(app): State<Arc<App>>, _admin: Admin) -> Json<BTreeMap<String, KoppelRegel>> {
    Json(app.evenement.snapshot())
}

async fn bewaar(State(app): State<Arc<App>>, _admin: Admin, Json(regels): Json<BTreeMap<String, KoppelRegel>>) -> Json<BTreeMap<String, KoppelRegel>> {
    for (team, regel) in regels {
        app.evenement.zet(team, regel);
    }
    Json(app.evenement.snapshot())
}

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/api/evenement/regels", get(lees))
        .route("/api/evenement/regels", put(bewaar))
        .route("/api/evenement/verbinden", axum::routing::post(verbinden))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VeldKoppel {
    pub url: String,
    pub host: String,
    pub code: String,
    pub kant: String,
}

/// Parse een veldserver-koppelcode (`skirmtak://koppel?...`, `CODE@host` of `https://host`).
pub fn parse_koppelcode(invoer: &str, standaard_kant: &str) -> Result<VeldKoppel, String> {
    let s = invoer.trim();
    if s.is_empty() {
        return Err("vul een code of adres van de veldserver in".into());
    }
    if let Some(q) = s.strip_prefix("skirmtak://koppel?") {
        let mut host = String::new();
        let mut code = String::new();
        let mut kant = standaard_kant.to_string();
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                match k {
                    "server" | "host" => host = v.trim().to_string(),
                    "code" | "token" => code = v.trim().to_string(),
                    "kant" => kant = v.trim().to_string(),
                    _ => {}
                }
            }
        }
        if host.is_empty() {
            return Err("server-adres ontbreekt in koppelcode".into());
        }
        let url = format!("wss://{}/api/federatie", host.trim_end_matches('/'));
        return Ok(VeldKoppel { url, host, code, kant });
    }
    if let Some((code, host)) = s.split_once('@') {
        let host = host.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
        if host.is_empty() || code.trim().is_empty() {
            return Err("ongeldige code@adres-notatie".into());
        }
        let url = format!("wss://{host}/api/federatie");
        return Ok(VeldKoppel { url, host: host.to_string(), code: code.trim().to_string(), kant: standaard_kant.to_string() });
    }
    let clean = s
        .trim_start_matches("wss://")
        .trim_start_matches("ws://")
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .trim_end_matches("/api/federatie");
    if clean.is_empty() || clean.contains(char::is_whitespace) {
        return Err("ongeldig veldserver-adres".into());
    }
    let scheme = if s.starts_with("http://") || s.starts_with("ws://") { "ws" } else { "wss" };
    Ok(VeldKoppel {
        url: format!("{scheme}://{clean}/api/federatie"),
        host: clean.to_string(),
        code: String::new(),
        kant: standaard_kant.to_string(),
    })
}

async fn verbinden(State(app): State<Arc<App>>, crate::web::Auth(u): crate::web::Auth, Json(body): Json<serde_json::Value>) -> axum::response::Response {
    use axum::response::IntoResponse;
    if !app.db.mag(&u, "veld_koppelen") {
        return (axum::http::StatusCode::FORBIDDEN, Json(serde_json::json!({"error": "geen recht voor veldserver koppelen"}))).into_response();
    }
    let invoer = body["code"].as_str().unwrap_or("");
    let kant = body["kant"].as_str().unwrap_or("");
    let deel_leiding = body["deel_posities_met_leiding"].as_bool().unwrap_or(true);
    match parse_koppelcode(invoer, kant) {
        Ok(k) => {
            app.evenement.zet(
                k.host.clone(),
                KoppelRegel {
                    kant: k.kant.clone(),
                    deel_posities_met_leiding: deel_leiding,
                    ..Default::default()
                },
            );
            tracing::info!("evenement: koppeling met veldserver '{}' opgeslagen (kant '{}')", k.host, k.kant);
            Json(serde_json::json!({
                "ok": true,
                "host": k.host,
                "url": k.url,
                "kant": k.kant,
                "has_code": !k.code.is_empty(),
            }))
            .into_response()
        }
        Err(e) => (axum::http::StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn veiligheid_en_kanten_regels() {
        let blauw_a = KoppelRegel { kant: "Blauw".into(), deel_posities_met_kant: true, deel_chat_met_kant: true, ..Default::default() };
        let blauw_b = KoppelRegel { kant: "blauw".into(), deel_posities_met_kant: true, deel_chat_met_kant: false, ..Default::default() };
        let rood = KoppelRegel { kant: "Rood".into(), deel_posities_met_kant: true, deel_chat_met_kant: true, ..Default::default() };
        let leiding = KoppelRegel { is_leiding: true, ..Default::default() };

        // Veiligheid gaat altijd door
        assert!(mag_doorsturen(&blauw_a, &rood, EventSoort::Veiligheid));
        assert!(mag_doorsturen(&blauw_a, &leiding, EventSoort::Veiligheid));
        // Interne chat gaat nooit weg
        assert!(!mag_doorsturen(&blauw_a, &leiding, EventSoort::ChatIntern));
        assert!(!mag_doorsturen(&blauw_a, &blauw_b, EventSoort::ChatIntern));
        // Leiding ziet posities als het team deelt
        assert!(mag_doorsturen(&blauw_a, &leiding, EventSoort::Positie));
        // Zelfde kant + wederzijdse toestemming = OK; andere kant = NOOIT
        assert!(mag_doorsturen(&blauw_a, &blauw_b, EventSoort::Positie));
        assert!(!mag_doorsturen(&blauw_a, &rood, EventSoort::Positie));
        assert!(!mag_doorsturen(&blauw_a, &rood, EventSoort::MarkerKant));
        // Chat met kant vereist wederzijdse toestemming
        assert!(!mag_doorsturen(&blauw_a, &blauw_b, EventSoort::ChatKant));
    }

    #[test]
    fn koppelcode_parser() {
        let a = parse_koppelcode("skirmtak://koppel?server=veld.nl&code=ABC123&kant=Rood", "Blauw").unwrap();
        assert_eq!(a.url, "wss://veld.nl/api/federatie");
        assert_eq!(a.code, "ABC123");
        assert_eq!(a.kant, "Rood");
        let b = parse_koppelcode("XYZ@balls.pewpatrol.nl", "Blauw").unwrap();
        assert_eq!(b.url, "wss://balls.pewpatrol.nl/api/federatie");
        assert_eq!(b.code, "XYZ");
        let c = parse_koppelcode("https://veld.example.org/", "Blauw").unwrap();
        assert_eq!(c.url, "wss://veld.example.org/api/federatie");
        assert!(parse_koppelcode("", "Blauw").is_err());
    }
}

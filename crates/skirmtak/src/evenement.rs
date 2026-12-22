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
}

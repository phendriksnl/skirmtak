//! Functies uit de SurrealDB-versie van de server in de webapp:
//!
//! - **Live verversen:** één WebSocket naar `/api/live/wijzigingen` geeft een seintje als een tabel verandert
//!   (live query op de server). De webapp haalt dan alleen dat onderdeel opnieuw op, via de gewone API en dus met
//!   de gewone rechten. SOS-taken komen zo direct binnen; pollen gebeurt alleen nog als vangnet.
//! - **Dichtstbij bij een SOS:** geo-query op de server (`/api/sos/{id}/dichtbij`): welke verbonden spelers zijn het
//!   dichtst bij, met afstand; klikken toont en volgt die speler op de kaart.
//! - **Teamgraaf:** groepen met leden en hun toestellen (`/api/graaf`), met verbonden/niet verbonden.

use super::{App, Msg, Tab};
use crate::i18n::{t, tf};
use crate::kaart;
use egui::RichText;
use skirmtak_api::{GraafGroep, InDeBuurt, SosTaak};
use std::collections::{BTreeMap, BTreeSet};

/// Tabellen waarvoor de webapp een seintje wil.
const TABELLEN: &str = "sos_taken,checklists,speler_status,skirms,skirm_stemmen,skirm_rijders,blokkades,account_aanvragen,files,euds";

#[derive(Default)]
pub struct LiveUi {
    ws: Option<(ewebsock::WsSender, ewebsock::WsReceiver)>,
    /// volgende verbindpoging (egui-tijd)
    opnieuw: f64,
    /// tabellen met een seintje die nog verwerkt moeten worden
    wachtend: BTreeSet<String>,
    /// posities veranderen vaak: hoogstens om de paar seconden opnieuw ophalen
    euds_na: f64,
    /// per SOS: opgehaald op (egui-tijd, negatief = verouderd) en de spelers in de buurt
    pub dichtbij: BTreeMap<i64, (f64, Vec<InDeBuurt>)>,
    pub graaf: Vec<GraafGroep>,
    pub graaf_open: bool,
    graaf_na: f64,
}

impl LiveUi {
    /// Verbonden met de wijzigingsstroom (dan hoeft er nauwelijks gepolld te worden).
    pub fn verbonden(&self) -> bool {
        self.ws.is_some()
    }
}

impl App {
    /// Elke frame: wijzigingsstroom bijhouden en seintjes omzetten in gerichte verversingen.
    pub(super) fn live_signalen(&mut self, ctx: &egui::Context) {
        let nu = ctx.input(|i| i.time);
        if self.me().is_none() {
            self.live_ui.ws = None;
            self.live_ui.wachtend.clear();
            return;
        }
        if self.live_ui.ws.is_none() && nu >= self.live_ui.opnieuw {
            self.live_ui.opnieuw = nu + 10.0;
            let ctx2 = ctx.clone();
            let url = self.net.ws_url(&format!("/api/live/wijzigingen?tabellen={TABELLEN}"));
            self.live_ui.ws = ewebsock::connect_with_wakeup(url, ewebsock::Options::default(), move || ctx2.request_repaint()).ok();
        }
        let mut weg = false;
        if let Some((_, r)) = &self.live_ui.ws {
            while let Some(e) = r.try_recv() {
                match e {
                    ewebsock::WsEvent::Message(ewebsock::WsMessage::Text(tekst)) => {
                        if let Some(tabel) = serde_json::from_str::<serde_json::Value>(&tekst).ok().and_then(|v| v["tabel"].as_str().map(str::to_string)) {
                            self.live_ui.wachtend.insert(tabel);
                        }
                    }
                    ewebsock::WsEvent::Error(_) | ewebsock::WsEvent::Closed => weg = true,
                    _ => {}
                }
            }
        }
        if weg {
            self.live_ui.ws = None;
            self.live_ui.opnieuw = nu + 5.0;
        }
        if self.live_ui.wachtend.is_empty() {
            return;
        }
        let admin = self.admin();
        let tab = self.v.tab;
        for tabel in std::mem::take(&mut self.live_ui.wachtend) {
            match tabel.as_str() {
                "sos_taken" if self.me().is_some_and(skirmtak_api::User::sos_leiding) => {
                    if self.sos_wacht || self.sos_bezig {
                        // er loopt al een aanvraag: straks nog eens
                        self.live_ui.wachtend.insert(tabel);
                    } else {
                        self.sos_volgende = 0.0;
                    }
                }
                "checklists" if admin => self.net.get("/api/checklists", Msg::Checklists),
                "speler_status" if admin => self.net.get("/api/lifestate", Msg::Lifestates),
                "skirms" | "skirm_stemmen" | "skirm_rijders" if tab == Tab::Team => self.ververs(Tab::Team),
                "blokkades" if admin && tab == Tab::Verbindingen => self.net.get("/api/blokkades", Msg::Blokkades),
                "account_aanvragen" if self.me().is_some_and(|u| u.is_admin()) => self.net.get("/api/aanvragen", Msg::Aanvragen),
                "files" if tab == Tab::Bestanden => self.net.get("/api/files", Msg::Files),
                "euds" => {
                    if nu < self.live_ui.euds_na {
                        self.live_ui.wachtend.insert(tabel);
                        continue;
                    }
                    self.live_ui.euds_na = nu + 3.0;
                    if admin && matches!(tab, Tab::Verbindingen | Tab::Commandopost) {
                        self.net.get("/api/euds", Msg::Euds);
                    }
                    // afstanden bij SOS'en en de graaf kloppen niet meer
                    for (t, _) in self.live_ui.dichtbij.values_mut() {
                        *t = -1.0;
                    }
                    if self.live_ui.graaf_open && tab == Tab::Spelers {
                        self.live_ui.graaf_na = 0.0;
                    }
                }
                _ => {}
            }
        }
        if !self.live_ui.wachtend.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Kaart centreren op een speler en hem volgen.
    fn toon_speler(&mut self, uid: &str, lat: f64, lon: f64) {
        self.kaart.center_at(kaart::positie(lat, lon));
        let _ = self.kaart.set_zoom(18.0);
        self.volg = Some(uid.to_string());
        self.v.tab = Tab::Kaart;
    }

    /// Onder een SOS-taak: de SOS op de kaart en wie het dichtst bij is.
    pub(super) fn sos_dichtbij_ui(&mut self, ui: &mut egui::Ui, taak: &SosTaak) {
        let nu = ui.input(|i| i.time);
        let p = crate::stijl::Palet::van(ui);
        let (Some(lat), Some(lon)) = (taak.lat, taak.lon) else { return };
        let verouderd = self.live_ui.dichtbij.get(&taak.id).is_none_or(|(t, _)| *t < 0.0 || nu - t > 30.0);
        if verouderd {
            // markeren als opgehaald, anders vraagt elke frame het opnieuw
            let oud = self.live_ui.dichtbij.remove(&taak.id).map(|(_, v)| v).unwrap_or_default();
            self.live_ui.dichtbij.insert(taak.id, (nu, oud));
            let id = taak.id;
            self.net.get(&format!("/api/sos/{id}/dichtbij"), move |r| Msg::Dichtbij(id, r));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(format!("{} {}", egui_phosphor::regular::MAP_PIN, t("Op de kaart"))).clicked() {
                let uid = taak.uid.clone().unwrap_or_default();
                self.toon_speler(&uid, lat, lon);
            }
        });
        let lijst = self.live_ui.dichtbij.get(&taak.id).map(|(_, v)| v.clone()).unwrap_or_default();
        if lijst.is_empty() {
            ui.label(RichText::new(t("Geen verbonden spelers binnen 5 km.")).small().color(p.zacht));
            return;
        }
        ui.label(RichText::new(t("Dichtstbij:")).small().strong());
        for b in lijst.iter().take(4) {
            let naam = b.callsign.clone().or(b.username.clone()).unwrap_or_else(|| b.uid.clone());
            let rol = b.role.as_deref().map(|r| format!(" · {r}")).unwrap_or_default();
            let tekst = format!("{naam}{rol} · {}", afstand(b.afstand_m));
            if ui.add(egui::Button::new(RichText::new(tekst).small()).frame(false)).on_hover_text(t("Toon en volg op de kaart")).clicked() {
                self.toon_speler(&b.uid, b.lat, b.lon);
            }
        }
    }

    /// Paneel in Spelers: teams met leden en toestellen uit de graaf op de server.
    pub(super) fn teamgraaf_paneel(&mut self, ui: &mut egui::Ui) {
        let nu = ui.input(|i| i.time);
        if nu >= self.live_ui.graaf_na {
            // vangnet: ook zonder seintjes af en toe verversen
            self.live_ui.graaf_na = nu + 60.0;
            self.net.get("/api/graaf", Msg::Graaf);
        }
        let p = crate::stijl::Palet::van(ui);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.strong(format!("{} {}", egui_phosphor::regular::GRAPH, t("Teamgraaf")));
            let status = if self.live_ui.verbonden() { t("live") } else { t("niet live") };
            ui.label(RichText::new(status).small().color(if self.live_ui.verbonden() { p.groen } else { p.zacht }));
        });
        ui.label(RichText::new(t("Groepen, hun leden en de toestellen die ze gebruiken. Groen = nu verbonden.")).small().color(p.zacht));
        if self.live_ui.graaf.is_empty() {
            ui.label(RichText::new(t("Nog geen groepen.")).small());
            return;
        }
        let mut toon: Option<(String, f64, f64)> = None;
        for g in &self.live_ui.graaf {
            let toestellen: usize = g.leden.iter().map(|l| l.apparaten.len()).sum();
            let verbonden: usize = g.leden.iter().map(|l| l.apparaten.iter().filter(|a| a.connected).count()).sum();
            let kop = tf("{} · {} leden · {}/{} toestellen verbonden", &[&g.naam, &g.leden.len(), &verbonden, &toestellen]);
            egui::CollapsingHeader::new(RichText::new(kop).strong()).id_salt(("graaf", &g.naam)).show(ui, |ui| {
                for l in &g.leden {
                    ui.horizontal_wrapped(|ui| {
                        let actief = l.active != Some(false);
                        ui.label(RichText::new(&l.username).strong().color(if actief { p.tekst } else { p.zacht }));
                        if let Some(r) = &l.role {
                            ui.label(RichText::new(r).small().color(p.zacht));
                        }
                        if l.apparaten.is_empty() {
                            ui.label(RichText::new(t("geen toestel")).small().color(p.zacht));
                        }
                        for a in &l.apparaten {
                            let kleur = if a.connected { p.groen } else { p.zacht };
                            let naam = a.callsign.clone().unwrap_or_else(|| a.uid.clone());
                            let knop = egui::Button::new(RichText::new(format!("● {naam}")).small().color(kleur)).frame(false);
                            let r = ui.add(knop).on_hover_text(a.last_seen.as_deref().map(|s| tf("laatst gezien {}", &[&s])).unwrap_or_default());
                            if let (true, Some(la), Some(lo)) = (r.clicked(), a.lat, a.lon) {
                                toon = Some((a.uid.clone(), la, lo));
                            }
                        }
                    });
                }
            });
        }
        if let Some((uid, la, lo)) = toon {
            self.toon_speler(&uid, la, lo);
        }
    }
}

fn afstand(m: f64) -> String {
    if m >= 1000.0 {
        format!("{:.1} km", m / 1000.0)
    } else {
        format!("{m:.0} m")
    }
}

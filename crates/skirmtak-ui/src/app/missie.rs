//! Mission Maker (branch `ian`): een tactisch plan vooraf klaarzetten. Stappen (doel, POI, marker, route,
//! verwachte opfor, voorgestelde FOB) krijgen een plek op de kaart en een tijd na de start, of worden met de hand
//! aangezet. De server zet ze pas op de kaart (web en ATAK) als ze aan de beurt zijn.

use super::{App, Msg, MARKERSOORTEN};
use crate::i18n::{t, tf};
use egui::{Color32, RichText};
use skirmtak_api::{Missie, MissieStap, MISSIE_SOORTEN, ROUTE_SOORTEN};

#[derive(Default)]
pub struct MissieUi {
    pub open: bool,
    pub lijst: Vec<Missie>,
    /// Missie die nu bewerkt wordt.
    pub bewerk: Option<Missie>,
    /// Stap (index) die een plek op de kaart krijgt.
    pub plaats: Option<usize>,
}

pub fn soort_label(s: &str) -> &'static str {
    match s {
        "doel" => "🎯 doel",
        "poi" => "📍 POI-ping",
        "marker" => "◆ marker",
        "route" => "➜ route",
        "opfor" => "⚠ verwachte opfor",
        "fob" => "⛺ voorgestelde FOB",
        _ => "?",
    }
}

fn soort_kleur(s: &MissieStap) -> Color32 {
    match s.soort.as_str() {
        "doel" => Color32::from_rgb(255, 70, 70),
        "route" => crate::kaart::route_kleur(match s.route.as_str() {
            "verdediging" => "VERDEDIG",
            "escorte" => "ESCORTE",
            _ => "AANVAL",
        }),
        "opfor" => Color32::from_rgb(240, 60, 60),
        "fob" => Color32::from_rgb(70, 150, 255),
        _ => Color32::from_rgb(255, 200, 0),
    }
}

/// Minuten sinds de start van een missie.
fn minuten(m: &Missie) -> Option<f64> {
    let s = chrono::DateTime::parse_from_rfc3339(m.gestart.as_deref()?).ok()?;
    Some((chrono::Utc::now() - s.with_timezone(&chrono::Utc)).num_milliseconds() as f64 / 60_000.0)
}

fn kort_id() -> String {
    let n = (js_tijd() * 1000.0) as u64;
    format!("m{:x}", n % 0xffff_ffff)
}

fn js_tijd() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

impl MissieUi {
    pub fn plaatst(&self) -> bool {
        self.open && self.plaats.is_some() && self.bewerk.is_some()
    }

    /// Klik op de kaart: plek van de gekozen stap (bij een route: punt erbij).
    pub fn klik(&mut self, q: [f64; 2]) {
        let (Some(i), Some(m)) = (self.plaats, &mut self.bewerk) else { return };
        let Some(s) = m.stappen.get_mut(i) else { return };
        if s.soort == "route" {
            if s.punten.len() < 50 {
                s.punten.push(q);
            }
        } else {
            s.punten = vec![q];
            self.plaats = None;
        }
    }

    /// Voorbeeld van de missie die bewerkt wordt: alle stappen op de kaart.
    pub fn schetsen(&self) -> Vec<(Vec<[f64; 2]>, Color32)> {
        if !self.open {
            return vec![];
        }
        self.bewerk.iter().flat_map(|m| m.stappen.iter()).filter(|s| !s.punten.is_empty()).map(|s| (s.punten.clone(), soort_kleur(s))).collect()
    }

    pub fn bijwerken(&mut self, m: Missie) {
        match self.lijst.iter_mut().find(|x| x.id == m.id) {
            Some(x) => *x = m,
            None => self.lijst.push(m),
        }
    }
}

impl App {
    pub(super) fn missie_paneel(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        if !self.veld.missie.open || !self.me().is_some_and(|u| u.can_view()) {
            return;
        }
        let kijker = self.me().is_some_and(|u| u.is_viewer());
        let mut open = true;
        let mut acties: Vec<(&'static str, String, Option<serde_json::Value>)> = vec![];
        let mut weg: Option<(String, String)> = None;
        let w = (rect.width() - 40.0).clamp(260.0, 400.0);
        egui::Window::new(t("🗺 Mission Maker"))
            .id(egui::Id::unique("missiemaker"))
            .open(&mut open)
            .default_pos(rect.left_top() + egui::vec2(8.0, 120.0))
            .default_width(w)
            .max_height((rect.height() - 160.0).max(240.0))
            .resizable(true)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    let mu = &mut self.veld.missie;
                    match &mut mu.bewerk {
                        None => {
                            ui.label(RichText::new(t("Bereid het tactische plan vooraf voor. Elke stap verschijnt pas op de kaart (web en ATAK) als hij aan de beurt is.")).small().weak());
                            ui.add_space(4.0);
                            if mu.lijst.is_empty() {
                                ui.label(t("Nog geen missies."));
                            }
                            for m in &mu.lijst {
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let min = minuten(m);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(&m.naam).strong());
                                        if let Some(x) = min {
                                            crate::stijl::badge(ui, &tf("loopt {} min", &[&format!("{x:.0}")]), Color32::WHITE, Color32::from_rgb(40, 140, 60));
                                        }
                                        if !m.groep.is_empty() {
                                            crate::stijl::badge(ui, &m.groep, Color32::BLACK, crate::kaart::team_kleur(&m.groep));
                                        }
                                    });
                                    if !kijker {
                                        ui.horizontal_wrapped(|ui| {
                                            if min.is_none() {
                                                if ui.button(t("▶ start")).clicked() {
                                                    acties.push(("POST", format!("/api/missies/{}/start", m.id), Some(serde_json::json!({"aan": true}))));
                                                }
                                            } else if ui.button(t("■ stop")).on_hover_text(t("Alles van deze missie verdwijnt van de kaart")).clicked() {
                                                acties.push(("POST", format!("/api/missies/{}/start", m.id), Some(serde_json::json!({"aan": false}))));
                                            }
                                            if ui.button(t("✎ bewerken")).clicked() {
                                                // na deze lus
                                                acties.push(("BEWERK", m.id.clone(), None));
                                            }
                                            if ui.button("🗑").on_hover_text(t("Missie verwijderen")).clicked() {
                                                weg = Some((m.id.clone(), m.naam.clone()));
                                            }
                                        });
                                    }
                                    if min.is_some() {
                                        for s in &m.stappen {
                                            ui.horizontal_wrapped(|ui| {
                                                let aan = s.actief(min);
                                                let (tekst, k) = if s.klaar {
                                                    (t("klaar"), Color32::GRAY)
                                                } else if aan {
                                                    (t("op de kaart"), Color32::from_rgb(60, 200, 80))
                                                } else {
                                                    (t("gepland"), Color32::from_rgb(200, 170, 60))
                                                };
                                                ui.label(RichText::new(tekst).small().color(k));
                                                ui.label(format!("{} {}", t(soort_label(&s.soort)), s.naam));
                                                if let Some(na) = s.na_min {
                                                    ui.label(RichText::new(format!("+{na}m")).small().weak());
                                                }
                                                if !kijker {
                                                    if !s.klaar && !aan && ui.small_button(t("nu tonen")).clicked() {
                                                        acties.push(("POST", format!("/api/missies/{}/stap/{}", m.id, s.id), Some(serde_json::json!({"hand": true}))));
                                                    }
                                                    if s.hand && ui.small_button(t("verbergen")).clicked() {
                                                        acties.push(("POST", format!("/api/missies/{}/stap/{}", m.id, s.id), Some(serde_json::json!({"hand": false}))));
                                                    }
                                                    if aan && ui.small_button(t("✓ klaar")).on_hover_text(t("Afgerond: het volgende doel wordt het huidige")).clicked() {
                                                        acties.push(("POST", format!("/api/missies/{}/stap/{}", m.id, s.id), Some(serde_json::json!({"klaar": true}))));
                                                    }
                                                    if s.klaar && ui.small_button("↺").on_hover_text(t("Niet klaar")).clicked() {
                                                        acties.push(("POST", format!("/api/missies/{}/stap/{}", m.id, s.id), Some(serde_json::json!({"klaar": false}))));
                                                    }
                                                }
                                            });
                                        }
                                    }
                                });
                            }
                            if !kijker && ui.button(t("➕ nieuwe missie")).clicked() {
                                mu.bewerk = Some(Missie { id: kort_id(), ..Default::default() });
                            }
                        }
                        Some(m) => {
                            egui::Grid::new("missie-kop").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                ui.label(t("Naam"));
                                ui.add(egui::TextEdit::singleline(&mut m.naam).hint_text(t("bijv. Operatie Dageraad")).desired_width(220.0));
                                ui.end_row();
                                ui.label(t("Groep"));
                                ui.add(egui::TextEdit::singleline(&mut m.groep).hint_text(t("leeg = iedereen")).desired_width(220.0));
                                ui.end_row();
                                ui.label(t("Notitie"));
                                ui.add(egui::TextEdit::multiline(&mut m.notitie).desired_rows(2).desired_width(220.0));
                                ui.end_row();
                            });
                            ui.separator();
                            let mut verwijder = None;
                            let mut omhoog = None;
                            let n = m.stappen.len();
                            for (i, s) in m.stappen.iter_mut().enumerate() {
                                egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.5, soort_kleur(s))).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        egui::ComboBox::from_id_salt(("soort", i)).selected_text(t(soort_label(&s.soort))).width(150.0).show_ui(ui, |ui| {
                                            for k in MISSIE_SOORTEN {
                                                ui.selectable_value(&mut s.soort, k.to_string(), t(soort_label(k)));
                                            }
                                        });
                                        ui.add(egui::TextEdit::singleline(&mut s.naam).hint_text(t("naam")).desired_width(120.0));
                                        if i > 0 && ui.small_button("↑").clicked() {
                                            omhoog = Some(i);
                                        }
                                        if i + 1 < n && ui.small_button("↓").clicked() {
                                            omhoog = Some(i + 1);
                                        }
                                        if ui.small_button("🗑").clicked() {
                                            verwijder = Some(i);
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        let mut hand = s.na_min.is_none();
                                        if ui.checkbox(&mut hand, t("met de hand")).changed() {
                                            s.na_min = if hand { None } else { Some(0) };
                                        }
                                        if let Some(na) = &mut s.na_min {
                                            ui.label(t("na"));
                                            ui.add(egui::DragValue::new(na).range(0..=1440).suffix(" min"));
                                        }
                                        let mut altijd = s.duur_min.is_none();
                                        if ui.checkbox(&mut altijd, t("tot het einde")).changed() {
                                            s.duur_min = if altijd { None } else { Some(15) };
                                        }
                                        if let Some(d) = &mut s.duur_min {
                                            ui.label(t("duur"));
                                            ui.add(egui::DragValue::new(d).range(1..=1440).suffix(" min"));
                                        }
                                    });
                                    if s.soort == "route" {
                                        ui.horizontal_wrapped(|ui| {
                                            for (k, l) in ROUTE_SOORTEN.iter().map(|r| r.0).zip(super::veld::ROUTE_LABELS) {
                                                ui.selectable_value(&mut s.route, k.to_string(), t(l));
                                            }
                                        });
                                        if s.route.is_empty() {
                                            s.route = "aanval".into();
                                        }
                                    }
                                    if s.soort == "marker" {
                                        let huidig = MARKERSOORTEN.iter().find(|m| m.1 == s.route).map(|m| t(m.0)).unwrap_or(t("doel (spot)"));
                                        egui::ComboBox::from_id_salt(("mtype", i)).selected_text(huidig).show_ui(ui, |ui| {
                                            for (naam, tp) in MARKERSOORTEN {
                                                ui.selectable_value(&mut s.route, tp.to_string(), t(naam));
                                            }
                                        });
                                    }
                                    ui.add(egui::TextEdit::singleline(&mut s.opmerking).hint_text(t("opmerking (komt mee in ATAK)")).desired_width(f32::INFINITY));
                                    ui.horizontal_wrapped(|ui| {
                                        let bezig = mu.plaats == Some(i);
                                        let label = if bezig {
                                            if s.soort == "route" { t("tik punten op de kaart…") } else { t("tik op de kaart…") }
                                        } else if s.punten.is_empty() {
                                            t("📍 plek kiezen")
                                        } else {
                                            t("📍 opnieuw")
                                        };
                                        if ui.selectable_label(bezig, label).clicked() {
                                            if bezig {
                                                mu.plaats = None;
                                            } else {
                                                if s.soort == "route" {
                                                    s.punten.clear();
                                                }
                                                mu.plaats = Some(i);
                                            }
                                        }
                                        if bezig && s.soort == "route" && ui.small_button(t("✓ klaar")).clicked() {
                                            mu.plaats = None;
                                        }
                                        match s.punten.as_slice() {
                                            [] => ui.label(RichText::new(t("nog geen plek")).small().color(Color32::from_rgb(230, 120, 60))),
                                            [[a, b]] => ui.label(RichText::new(format!("{a:.5}, {b:.5}")).small().monospace().weak()),
                                            p => ui.label(RichText::new(tf("{} punten", &[&p.len()])).small().weak()),
                                        };
                                    });
                                });
                            }
                            if let Some(i) = verwijder {
                                m.stappen.remove(i);
                                mu.plaats = None;
                            }
                            if let Some(i) = omhoog {
                                m.stappen.swap(i - 1, i);
                                mu.plaats = None;
                            }
                            ui.horizontal_wrapped(|ui| {
                                if ui.button(t("➕ stap")).clicked() {
                                    let na = m.stappen.iter().filter_map(|s| s.na_min).max().map(|x| x + 10).unwrap_or(0);
                                    m.stappen.push(MissieStap { soort: "doel".into(), na_min: Some(na), ..Default::default() });
                                    mu.plaats = Some(m.stappen.len() - 1);
                                }
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                let ok = !m.naam.trim().is_empty() && m.stappen.iter().all(|s| !s.punten.is_empty() && (s.soort != "route" || s.punten.len() >= 2));
                                if ui.add_enabled(ok, egui::Button::new(RichText::new(t("💾 opslaan")).strong())).on_disabled_hover_text(t("Geef de missie een naam en elke stap een plek (een route minstens twee punten).")).clicked() {
                                    acties.push(("PUT", format!("/api/missies/{}", m.id), serde_json::to_value(&*m).ok()));
                                }
                                if ui.button(t("Annuleren")).clicked() {
                                    acties.push(("TERUG", String::new(), None));
                                }
                            });
                        }
                    }
                });
            });
        if !open {
            self.veld.missie.open = false;
            self.veld.missie.plaats = None;
        }
        for (method, pad, body) in acties {
            match method {
                "BEWERK" => {
                    self.veld.missie.bewerk = self.veld.missie.lijst.iter().find(|m| m.id == pad).cloned();
                    self.veld.missie.plaats = None;
                }
                "TERUG" => {
                    self.veld.missie.bewerk = None;
                    self.veld.missie.plaats = None;
                }
                "PUT" => self.net.put(&pad, body.unwrap_or_default(), Msg::MissieOpgeslagen),
                _ => self.net.post(&pad, body.unwrap_or_default(), Msg::MissieBijgewerkt),
            }
        }
        if let Some((id, naam)) = weg {
            self.vraag = Some((
                t("Missie verwijderen?").to_string(),
                tf("{} en alles wat ervan op de kaart staat verdwijnt.", &[&naam]),
                Box::new(move |app: &App| app.net.delete(&format!("/api/missies/{id}"), Msg::Stil)),
            ));
            self.veld.lopend_ververst = 0.0;
        }
    }
}

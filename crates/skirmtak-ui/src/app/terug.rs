//! ⏪ Terugkijken: een speldag opnieuw afspelen op de kaart (tijdlijn, afspeelsnelheid, chat van dat moment),
//! en de sporen als GPX downloaden.

use super::{App, Msg};
use crate::i18n::tf;
use egui::{Color32, RichText};
use skirmtak_api::{CotNotice, TerugDag, TerugRij};
use std::collections::HashMap;

#[derive(Default)]
pub struct Terug {
    pub dagen: Vec<TerugDag>,
    pub dag: Option<usize>,
    pub rijen: Vec<TerugRij>,
    pub laden: bool,
    /// huidige tijd (ms)
    pub t: i64,
    pub speelt: bool,
    pub snelheid: f64,
    /// tot waar `units`/`sporen` zijn bijgewerkt (index in `rijen`)
    pub tot: usize,
    pub units: HashMap<String, CotNotice>,
    pub sporen: HashMap<String, Vec<[f64; 2]>>,
    /// Toon zachte heatmap per team over de luchtfoto (F5).
    pub heatmap: bool,
}

pub fn rfc(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)).unwrap_or_default()
}

fn klok(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%H:%M:%S").to_string()).unwrap_or_default()
}

fn notice(r: &TerugRij) -> CotNotice {
    CotNotice {
        uid: r.uid.clone(),
        cot_type: r.cot_type.clone(),
        callsign: r.callsign.clone(),
        team: r.team.clone(),
        role: r.role.clone(),
        lat: r.lat,
        lon: r.lon,
        time: rfc(r.t),
        stale: rfc(r.stale),
        sender: None,
        groups: vec![],
        chat: r.chat.clone(),
        chat_sender: r.chat_sender.clone(),
        remarks: r.remarks.clone(),
        emergency: r.emergency.clone(),
        private: false,
        links: r.links.clone(),
        course: r.course,
        speed: None,
        punten: r.punten.clone(),
    }
}

impl Terug {
    pub fn begin(&self) -> i64 {
        self.rijen.first().map(|r| r.t).unwrap_or(0)
    }
    pub fn eind(&self) -> i64 {
        self.rijen.last().map(|r| r.t).unwrap_or(0)
    }

    /// Kaart op tijd `t` brengen (vooruit: alleen de nieuwe rijen; terug: opnieuw opbouwen).
    pub fn bereken(&mut self) {
        let eind = self.rijen.partition_point(|r| r.t <= self.t);
        if eind < self.tot {
            self.tot = 0;
            self.units.clear();
            self.sporen.clear();
        }
        for r in &self.rijen[self.tot..eind] {
            if r.cot_type == "t-x-d-d" {
                for l in &r.links {
                    self.units.remove(l);
                }
                continue;
            }
            if r.chat.is_some() {
                continue; // chat staat in het paneel, niet op de kaart
            }
            if r.cot_type.starts_with("a-") && r.team.is_some() && (r.lat != 0.0 || r.lon != 0.0) {
                self.sporen.entry(r.uid.clone()).or_default().push([r.lon, r.lat]);
            }
            self.units.insert(r.uid.clone(), notice(r));
        }
        self.tot = eind;
    }

    /// Laatste chat- en noodberichten tot nu.
    fn recent(&self, n: usize) -> Vec<&TerugRij> {
        self.rijen[..self.tot].iter().rev().filter(|r| r.chat.is_some() || r.emergency.is_some()).take(n).collect()
    }
}

impl App {
    pub(super) fn terug_aan(&mut self) {
        let mut t = Terug { snelheid: 30.0, laden: true, ..Default::default() };
        if let Some(oud) = self.terug.take() {
            t.dagen = oud.dagen;
        }
        self.terug = Some(t);
        self.net.get("/api/terugkijken/dagen", Msg::TerugDagen);
    }

    pub(super) fn terug_dag(&mut self, i: usize) {
        let Some(t) = &mut self.terug else { return };
        let Some(d) = t.dagen.get(i).cloned() else { return };
        t.dag = Some(i);
        t.laden = true;
        t.rijen.clear();
        let url = format!("/api/terugkijken?van={}&tot={}", d.van, d.tot);
        self.net.get(&url, Msg::TerugRijen);
    }

    pub(super) fn terug_rijen(&mut self, rijen: Vec<TerugRij>) {
        let Some(t) = &mut self.terug else { return };
        t.laden = false;
        t.rijen = rijen;
        t.tot = 0;
        t.units.clear();
        t.sporen.clear();
        t.t = t.begin();
        t.speelt = false;
        // kaart naar het midden van de posities
        let pos: Vec<&TerugRij> = t.rijen.iter().filter(|r| r.cot_type.starts_with("a-") && (r.lat != 0.0 || r.lon != 0.0)).collect();
        if !pos.is_empty() {
            let (la, lo) = pos.iter().fold((0.0, 0.0), |a, r| (a.0 + r.lat, a.1 + r.lon));
            self.kaart.center_at(crate::kaart::positie(la / pos.len() as f64, lo / pos.len() as f64));
            let _ = self.kaart.set_zoom(16.0);
        }
    }

    /// Bedieningspaneel onderaan de kaart.
    pub(super) fn terug_paneel(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let dt = ui.input(|i| i.stable_dt as f64).min(0.2);
        let mut dag = None;
        let mut stoppen = false;
        let net_url = |p: &str| self.net.url_token(p);
        let Some(t) = &mut self.terug else { return };
        if t.speelt && !t.rijen.is_empty() {
            t.t = (t.t + (dt * t.snelheid * 1000.0) as i64).min(t.eind());
            if t.t >= t.eind() {
                t.speelt = false;
            }
            ui.ctx().request_repaint();
        }
        t.bereken();
        let breed = (rect.width() - 40.0).min(900.0);
        egui::Area::new(egui::Id::unique("terugpaneel")).fixed_pos(rect.left_bottom() + egui::vec2(12.0, -170.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(8).show(ui, |ui| {
                ui.set_width(breed);
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::t("⏪ Terugkijken"));
                    let tekst = t.dag.and_then(|i| t.dagen.get(i)).map(|d| tf("{} ({} spelers/markers)", &[&d.dag, &d.uids])).unwrap_or_else(|| crate::i18n::t("kies een dag…").into());
                    egui::ComboBox::from_id_salt("terugdag").selected_text(tekst).width(240.0).show_ui(ui, |ui| {
                        for (i, d) in t.dagen.iter().enumerate() {
                            if ui.selectable_label(t.dag == Some(i), tf("{}  ·  {} berichten  ·  {}–{}", &[&d.dag, &d.berichten, &d.van.get(11..16).unwrap_or(""), &d.tot.get(11..16).unwrap_or("")])).clicked() {
                                dag = Some(i);
                            }
                        }
                    });
                    if t.laden {
                        ui.spinner();
                    }
                    if let Some(d) = t.dag.and_then(|i| t.dagen.get(i)) {
                        if ui.small_button("⬇ GPX").on_hover_text(crate::i18n::t("Sporen van alle spelers (Google Earth, QGIS, Strava)")).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(net_url(&format!("/api/terugkijken/gpx?van={}&tot={}", d.van, d.tot))));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✕ live").clicked() {
                            stoppen = true;
                        }
                    });
                });
                if t.rijen.is_empty() {
                    if !t.laden {
                        ui.label(RichText::new(if t.dagen.is_empty() { crate::i18n::t("Nog geen opgeslagen geschiedenis.") } else { crate::i18n::t("Kies een dag.") }).weak());
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    if ui.button(if t.speelt { "⏸" } else { "▶" }).clicked() {
                        if t.t >= t.eind() {
                            t.t = t.begin();
                        }
                        t.speelt = !t.speelt;
                    }
                    for (s, l) in [(1.0, "1×"), (10.0, "10×"), (30.0, "30×"), (120.0, "2 min/s"), (600.0, "10 min/s")] {
                        ui.selectable_value(&mut t.snelheid, s, l);
                    }
                    ui.separator();
                    crate::stijl::schakelaar(ui, &mut t.heatmap, crate::i18n::t("heatmap"));
                    ui.label(RichText::new(klok(t.t)).monospace().strong());
                });
                let (b, e) = (t.begin(), t.eind());
                let mut pos = (t.t - b) as f64 / 1000.0;
                ui.spacing_mut().slider_width = breed - 120.0;
                let r = ui.add(egui::Slider::new(&mut pos, 0.0..=((e - b) as f64 / 1000.0).max(1.0)).show_value(false));
                if r.changed() {
                    t.t = b + (pos * 1000.0) as i64;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(klok(b)).small().weak());
                    ui.add_space(breed - 140.0);
                    ui.label(RichText::new(klok(e)).small().weak());
                });
                for r in t.recent(3).into_iter().rev() {
                    let (kleur, wat) = match (&r.emergency, &r.chat) {
                        (Some((s, false)), _) => (Color32::from_rgb(255, 90, 90), format!("⚠ {s} {}", r.callsign.as_deref().unwrap_or(""))),
                        (Some((_, true)), _) => (Color32::GRAY, tf("✓ opgeheven {}", &[&r.callsign.as_deref().unwrap_or("")])),
                        (_, Some(kamer)) => (Color32::LIGHT_GRAY, format!("{} → {kamer}: {}", r.chat_sender.as_deref().unwrap_or("?"), r.remarks)),
                        _ => continue,
                    };
                    ui.label(RichText::new(format!("{}  {wat}", klok(r.t))).small().color(kleur));
                }
            });
        });
        if let Some(i) = dag {
            self.terug_dag(i);
        }
        if stoppen {
            self.terug = None;
        }
    }
}

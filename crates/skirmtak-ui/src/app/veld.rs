//! Kaart als veldscherm (branch `ian`, feedback van Ian v0.1): LifeState en browser-GPS op de kaart, snel naar
//! veld/doel/speler/POI, het huidige missiedoel volgen (bloodhound-lijn), markers met ping en timer, route- en
//! flanklijnen, de teamleider altijd in beeld, SOS (onder vuur, geraakt), spraak dempen/stil en een
//! verplaatsbaar beeld-in-beeld van een live drone- of camerastream.

use super::{App, Msg, NieuweMarker, Tab, MARKERSOORTEN};
use crate::i18n::{t, tf};
use crate::kaart;
use egui::{Color32, RichText};
use skirmtak_api::{CotNotice, MissieLopend, MissieStap, SpelerStatus, ROUTE_SOORTEN};
use std::collections::HashSet;
use walkers::Position;

/// Labels van de routesoorten (zelfde volgorde als `ROUTE_SOORTEN`).
pub const ROUTE_LABELS: [&str; 3] = ["⚔ aanval", "🛡 verdediging", "🚶 escorte"];
/// Timers voor markers: (sleutel, label).
pub const TIMERS: [(&str, &str); 4] = [("", "geen timer"), ("enkel", "doel (verloopt)"), ("vasthouden", "vasthouden"), ("start-eind", "start en eind")];

#[derive(Default)]
pub struct VeldUi {
    /// Zoektekst van "snel naar".
    pub zoek: String,
    /// Browser-GPS staat aan (`watchPosition`).
    pub gps: bool,
    pub gps_post: f64,
    /// De kaart volgt het huidige doel van de missie.
    pub volg_doel: bool,
    /// Id van het laatst bekende doel (om een nieuw doel te melden en in te zoomen).
    pub doel_id: Option<String>,
    pub lopend: Vec<MissieLopend>,
    pub lopend_ververst: f64,
    pub video_ververst: f64,
    /// Route of flanklijn tekenen.
    pub route: Option<RouteTeken>,
    /// Volgende klik op de kaart = plek voor een nieuwe marker.
    pub marker_kiezen: bool,
    /// Spraak: (gedempt, stil).
    pub spraak: (bool, bool),
    /// Laatst gestuurde SOS (om in te trekken).
    pub sos: Option<String>,
    /// Streams die de gebruiker in het beeld-in-beeld heeft weggeklikt.
    pub pip_gesloten: HashSet<String>,
    /// Plek van de iframe dit frame (alleen op de kaart).
    pub pip_vak: Option<egui::Rect>,
    /// Actieknoppen ingeklapt (telefoon).
    pub balk_dicht: bool,
    pub missie: super::missie::MissieUi,
}

pub struct RouteTeken {
    pub punten: Vec<[f64; 2]>,
    pub soort: usize,
    pub naam: String,
    pub iedereen: bool,
    pub duur_min: u32,
}

/// Browser-GPS starten of stoppen. De positie komt in `window.ppGpsPos` ([lat, lon, nauwkeurigheid]).
fn gps_js(aan: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        let js = if aan {
            "if (navigator.geolocation && window.ppGpsId == null) { window.ppGpsFout = null; window.ppGpsId = navigator.geolocation.watchPosition(function (p) { window.ppGpsPos = [p.coords.latitude, p.coords.longitude, p.coords.accuracy]; }, function (e) { window.ppGpsFout = e.message || 'GPS'; }, { enableHighAccuracy: true, maximumAge: 5000, timeout: 30000 }); }"
        } else {
            "if (window.ppGpsId != null) { navigator.geolocation.clearWatch(window.ppGpsId); } window.ppGpsId = null; window.ppGpsPos = null;"
        };
        let _ = js_sys::eval(js);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = aan;
}

/// Laatste browserpositie: (lat, lon, nauwkeurigheid in m).
#[cfg(target_arch = "wasm32")]
fn gps_pos() -> Option<[f64; 3]> {
    let w = web_sys::window()?;
    let v = js_sys::Reflect::get(&w, &"ppGpsPos".into()).ok()?;
    if !js_sys::Array::is_array(&v) {
        return None;
    }
    let a = js_sys::Array::from(&v);
    Some([a.get(0).as_f64()?, a.get(1).as_f64()?, a.get(2).as_f64()?])
}

#[cfg(not(target_arch = "wasm32"))]
fn gps_pos() -> Option<[f64; 3]> {
    None
}

#[cfg(target_arch = "wasm32")]
fn gps_fout() -> Option<String> {
    let w = web_sys::window()?;
    js_sys::Reflect::get(&w, &"ppGpsFout".into()).ok()?.as_string()
}

#[cfg(not(target_arch = "wasm32"))]
fn gps_fout() -> Option<String> {
    None
}

/// Coördinaten uit tekst ("52.123, 5.456").
fn coordinaten(s: &str) -> Option<(f64, f64)> {
    let (a, b) = s.split_once([',', ' ', ';'])?;
    let (la, lo): (f64, f64) = (a.trim().parse().ok()?, b.trim().trim_start_matches(',').trim().parse().ok()?);
    ((-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo)).then_some((la, lo))
}

impl App {
    /// Eigen eenheid op de kaart (telefoon of browser-GPS), de nieuwste.
    fn mijn_eenheid(&self) -> Option<&CotNotice> {
        let me = &self.me()?.username;
        let web = format!("WEB-{me}");
        self.units.values().filter(|c| kaart::is_speler(c) && (c.sender.as_deref() == Some(me.as_str()) || c.uid == web)).max_by(|a, b| a.time.cmp(&b.time))
    }

    /// Eigen positie: browser-GPS als die aan staat, anders de laatste positie van je telefoon.
    pub(super) fn veld_ik(&self) -> Option<[f64; 2]> {
        if self.veld.gps {
            if let Some([la, lo, _]) = gps_pos() {
                return Some([la, lo]);
            }
        }
        self.mijn_eenheid().map(|c| [c.lat, c.lon])
    }

    /// Teamleider(s) van je eigen team (rol "Team Lead"), behalve jijzelf.
    pub(super) fn teamleiders(&self) -> Vec<([f64; 2], String)> {
        let Some(ik) = self.mijn_eenheid() else { return vec![] };
        let Some(team) = ik.team.clone() else { return vec![] };
        let nu = super::now_rfc();
        self.units
            .values()
            .filter(|c| kaart::is_speler(c) && c.uid != ik.uid && c.team.as_deref() == Some(team.as_str()))
            .filter(|c| c.role.as_deref().is_some_and(|r| r.eq_ignore_ascii_case("Team Lead")))
            .filter(|c| c.stale.is_empty() || c.stale > nu)
            .map(|c| ([c.lat, c.lon], c.callsign.clone().unwrap_or_else(|| c.uid.clone())))
            .collect()
    }

    /// Het huidige doel van de lopende missie(s).
    pub(super) fn huidig_doel(&self) -> Option<&MissieStap> {
        self.veld.lopend.iter().find_map(|m| m.doel.as_ref())
    }

    /// Verversen op de achtergrond zolang de kaart open is.
    pub(super) fn veld_poll(&mut self, ctx: &egui::Context) {
        let nu = ctx.input(|i| i.time);
        let Some(me) = self.me().cloned() else { return };
        if nu - self.veld.lopend_ververst > 5.0 {
            self.veld.lopend_ververst = nu;
            self.net.get("/api/missies/status", Msg::MissieStatus);
            self.net.get("/api/lifestate", Msg::Lifestates);
            if self.veld.missie.open && me.can_view() {
                self.net.get("/api/missies", Msg::Missies);
            }
        }
        let video_aan = self.video.as_ref().is_none_or(|v| v.enabled);
        if nu - self.veld.video_ververst > if video_aan { 10.0 } else { 120.0 } {
            self.veld.video_ververst = nu;
            self.net.get("/api/video", Msg::PipVideo);
        }
        // browserpositie elke 10 s naar de server (blijft 90 s geldig)
        if self.veld.gps && !me.is_viewer() && nu - self.veld.gps_post > 10.0 {
            if let Some([la, lo, _]) = gps_pos() {
                self.veld.gps_post = nu;
                self.net.post("/api/me/location", serde_json::json!({"lat": la, "lon": lo}), Msg::Stil);
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
    }

    /// Nieuwe status van de missies: een nieuw doel melden en erheen zoomen als we het volgen.
    pub(super) fn missie_status(&mut self, lopend: Vec<MissieLopend>, ctx: &egui::Context) {
        self.veld.lopend = lopend;
        let doel = self.huidig_doel().cloned();
        let id = doel.as_ref().map(|d| d.id.clone());
        if id != self.veld.doel_id {
            self.veld.doel_id = id;
            if let Some(d) = doel {
                self.melden(tf("🎯 Nieuw doel: {}", &[&d.naam]), false, ctx);
                if self.veld.volg_doel {
                    self.zoom_op_doel(&d);
                }
            }
        }
    }

    /// Zoomen zodat jij en het doel allebei in beeld zijn.
    fn zoom_op_doel(&mut self, d: &MissieStap) {
        let Some([la, lo]) = d.punten.first().copied() else { return };
        let zoom = match self.veld_ik() {
            Some([a, b]) => {
                let m = kaart::afstand_richting(a, b, la, lo).0.max(50.0);
                // ±600 px breed beeld: meters per pixel = 156543 · cos(lat) / 2^zoom
                (156_543.0 * la.to_radians().cos() * 500.0 / (m * 1.4)).log2().clamp(12.0, 19.0)
            }
            None => 17.0,
        };
        let _ = self.kaart.set_zoom(zoom);
    }

    /// Kaart centreren op het doel (en jezelf) als "doel volgen" aan staat.
    pub(super) fn volg_doel_centreren(&mut self) {
        if !self.veld.volg_doel {
            return;
        }
        let Some([la, lo]) = self.huidig_doel().and_then(|d| d.punten.first().copied()) else { return };
        let (la, lo) = match self.veld_ik() {
            Some([a, b]) => ((a + la) / 2.0, (b + lo) / 2.0),
            None => (la, lo),
        };
        self.kaart.center_at(kaart::positie(la, lo));
    }

    /// Gegevens voor de extra kaartlagen (zonder klik).
    pub(super) fn veld_extra<'a>(&self) -> kaart::Extra<'a> {
        let mut schets = vec![];
        if let Some(r) = &self.veld.route {
            let soort = ROUTE_SOORTEN.get(r.soort).map(|s| s.0).unwrap_or("aanval");
            let naam = match soort {
                "verdediging" => "VERDEDIG",
                "escorte" => "ESCORTE",
                _ => "AANVAL",
            };
            schets.push((r.punten.clone(), kaart::route_kleur(naam)));
        }
        schets.extend(self.veld.missie.schetsen());
        kaart::Extra {
            ik: self.veld_ik(),
            doel: self.huidig_doel().and_then(|d| Some((*d.punten.first()?, d.naam.clone()))),
            teamleiders: self.teamleiders(),
            schets,
            plaatsen: self.veld.route.is_some() || self.veld.marker_kiezen || self.veld.missie.plaatst(),
            klik_pos: None,
        }
    }

    /// Klik op de kaart in een plaatsmodus.
    pub(super) fn veld_klik(&mut self, pos: Position) {
        let q = [pos.y(), pos.x()];
        if self.veld.missie.plaatst() {
            self.veld.missie.klik(q);
        } else if let Some(r) = &mut self.veld.route {
            if r.punten.len() < 50 {
                r.punten.push(q);
            }
        } else if self.veld.marker_kiezen {
            self.veld.marker_kiezen = false;
            self.nieuw = Some(NieuweMarker { pos: Some(pos), ..Default::default() });
        }
    }

    /// Kandidaten voor "snel naar": (label, lat, lon, zoom).
    pub(super) fn snel_naar_kandidaten(&self) -> Vec<(String, f64, f64, f64)> {
        let mut v = vec![];
        if let Some(d) = self.huidig_doel() {
            if let Some([a, b]) = d.punten.first() {
                v.push((format!("🎯 {} {}", t("doel"), d.naam), *a, *b, 18.0));
            }
        }
        for m in &self.veld.lopend {
            for s in m.actief.iter().filter(|s| s.soort != "doel") {
                if let Some([a, b]) = s.punten.first() {
                    let icoon = match s.soort.as_str() {
                        "poi" => "📍",
                        "route" => "➜",
                        "opfor" => "⚠",
                        "fob" => "⛺",
                        _ => "◆",
                    };
                    v.push((format!("{icoon} {}", s.naam), *a, *b, 18.0));
                }
            }
        }
        if let Some(s) = &self.status {
            for f in &s.fields {
                v.push((format!("🗺 {}", f.name), f.lat, f.lon, f.zoom));
            }
        }
        for f in self.velden.iter().filter(|f| f.actief()) {
            v.push((format!("🗺 {} ({})", f.naam, f.plaats), f.lat, f.lon, 16.0));
        }
        let mut spelers: Vec<_> = self.units.values().filter(|c| kaart::is_speler(c)).collect();
        spelers.sort_by(|a, b| a.callsign.cmp(&b.callsign));
        for c in spelers {
            let tl = if c.role.as_deref().is_some_and(|r| r.eq_ignore_ascii_case("Team Lead")) { " ★" } else { "" };
            v.push((format!("👤 {}{tl}", c.callsign.as_deref().unwrap_or(&c.uid)), c.lat, c.lon, 18.0));
        }
        for c in self.units.values().filter(|c| !kaart::is_speler(c) && c.chat.is_none() && c.emergency.is_none() && c.callsign.is_some() && (c.lat != 0.0 || c.lon != 0.0)) {
            let icoon = if c.punten.len() >= 2 { "➜" } else { "📍" };
            v.push((format!("{icoon} {}", c.callsign.as_deref().unwrap_or_default()), c.lat, c.lon, 18.0));
        }
        v
    }

    /// Zoekveld "snel naar" (in de kaartbalk).
    pub(super) fn snel_naar(&mut self, ui: &mut egui::Ui, breed: f32, naar: &mut Option<(f64, f64, f64)>) {
        let kandidaten = self.snel_naar_kandidaten();
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.veld.zoek).hint_text(t("🔍 snel naar: veld, doel, speler, POI of 52.1, 5.2")).desired_width(breed));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some((la, lo)) = coordinaten(&self.veld.zoek) {
                    *naar = Some((la, lo, 18.0));
                    self.veld.zoek.clear();
                } else if let Some(k) = zoek(&kandidaten, &self.veld.zoek).first() {
                    *naar = Some((k.1, k.2, k.3));
                    self.veld.zoek.clear();
                }
            }
            if let Some(d) = self.huidig_doel().cloned() {
                if ui.small_button("🎯").on_hover_text(tf("Naar het huidige doel: {}", &[&d.naam])).clicked() {
                    if let Some([a, b]) = d.punten.first() {
                        *naar = Some((*a, *b, 18.0));
                    }
                }
            }
        });
        let q = self.veld.zoek.trim().to_string();
        if q.is_empty() {
            return;
        }
        if let Some((la, lo)) = coordinaten(&q) {
            if ui.button(tf("📌 naar {}, {}", &[&format!("{la:.5}"), &format!("{lo:.5}")])).clicked() {
                *naar = Some((la, lo, 18.0));
                self.veld.zoek.clear();
            }
            return;
        }
        let gevonden = zoek(&kandidaten, &q);
        if gevonden.is_empty() {
            ui.label(RichText::new(t("niets gevonden")).small().weak());
        }
        for k in gevonden.into_iter().take(8) {
            if ui.add(egui::Button::new(&k.0).frame(false)).clicked() {
                *naar = Some((k.1, k.2, k.3));
                self.veld.zoek.clear();
            }
        }
    }

    /// Actiebalk linksonder op de kaart: LifeState, SOS, GPS, spraak, marker, route en doel volgen.
    pub(super) fn veld_balk(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let Some(me) = self.me().cloned() else { return };
        let p = crate::stijl::Palet::van(ui);
        let smal = crate::stijl::smal(ui.ctx());
        let mut acties: Vec<(String, serde_json::Value, String)> = vec![];
        egui::Area::new(egui::Id::unique("veldbalk")).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(rect.left_bottom() + egui::vec2(8.0, -26.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).fill(p.vlak).stroke(egui::Stroke::new(1.0, p.rand)).inner_margin(6).corner_radius(egui::CornerRadius::same(p.radius)).show(ui, |ui| {
                ui.set_max_width((rect.width() - 80.0).clamp(220.0, 560.0));
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                ui.horizontal_wrapped(|ui| {
                    let pijl = if self.veld.balk_dicht { "▲" } else { "▼" };
                    if ui.small_button(pijl).on_hover_text(t("Veldknoppen in- of uitklappen")).clicked() {
                        self.veld.balk_dicht = !self.veld.balk_dicht;
                    }
                    let doel = self.huidig_doel().map(|d| d.naam.clone());
                    let label = match &doel {
                        Some(n) => tf("🎯 volg doel: {}", &[n]),
                        None => t("🎯 volg doel").to_string(),
                    };
                    if ui.selectable_label(self.veld.volg_doel, label).on_hover_text(t("De kaart volgt het huidige missiedoel, met een lijn vanaf jouw positie. Een nieuw doel neemt het vanzelf over.")).clicked() {
                        self.veld.volg_doel = !self.veld.volg_doel;
                        if self.veld.volg_doel {
                            self.volg = None;
                            if let Some(d) = self.huidig_doel().cloned() {
                                self.zoom_op_doel(&d);
                            }
                        }
                    }
                    if let Some(label) = super::PROEFTUIN {
                        crate::stijl::badge(ui, label, Color32::BLACK, Color32::from_rgb(255, 196, 0)).on_hover_text(t("Proeftuin van Ian (branch ian): deze knoppen zijn nieuw en nog in test."));
                    }
                });
                if self.veld.balk_dicht {
                    return;
                }
                if !me.is_viewer() {
                    // LifeState
                    ui.horizontal_wrapped(|ui| {
                        let huidig = self.lifestates.get(&me.username).copied().unwrap_or(SpelerStatus::Actief);
                        for st in SpelerStatus::ALL {
                            if ui.add(fastframe_ui::Button::new(st.label()).small().selected(huidig == st)).clicked() {
                                self.lifestates.insert(me.username.clone(), st);
                                acties.push(("/api/me/status".into(), serde_json::json!({"status": st.as_key()}), st.label().to_string()));
                            }
                        }
                    });
                    // SOS
                    ui.horizontal_wrapped(|ui| {
                        let pos = self.veld_ik();
                        let sos = |soort: &str, intrekken: bool| {
                            let mut b = serde_json::json!({"soort": soort, "intrekken": intrekken});
                            if let Some([a, o]) = pos {
                                b["lat"] = a.into();
                                b["lon"] = o.into();
                            }
                            b
                        };
                        let rood = Color32::from_rgb(200, 40, 40);
                        if ui.add(egui::Button::new(RichText::new(t("🔥 Onder vuur")).color(Color32::WHITE).strong()).fill(rood)).on_hover_text(t("Waarschuw je team: onder vuur of onderdrukt (met je positie)")).clicked() {
                            acties.push(("/api/me/sos".into(), sos("vuur", false), t("SOS verstuurd: onder vuur").into()));
                            self.veld.sos = Some("vuur".into());
                        }
                        if ui.add(egui::Button::new(RichText::new(t("💥 Geraakt")).color(Color32::WHITE).strong()).fill(Color32::from_rgb(150, 60, 160))).on_hover_text(t("Waarschuw je team dat je geraakt bent (zet ook je LifeState op HIT)")).clicked() {
                            acties.push(("/api/me/sos".into(), sos("geraakt", false), t("SOS verstuurd: geraakt").into()));
                            self.lifestates.insert(me.username.clone(), SpelerStatus::Hit);
                            self.veld.sos = Some("geraakt".into());
                        }
                        if let Some(s) = self.veld.sos.clone() {
                            if ui.small_button(t("✓ SOS intrekken")).clicked() {
                                acties.push(("/api/me/sos".into(), sos(&s, true), t("SOS ingetrokken").into()));
                                self.veld.sos = None;
                            }
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    // browser-GPS
                    if !me.is_viewer() {
                        let mut gps = self.veld.gps;
                        let label = match (self.veld.gps, gps_pos(), gps_fout()) {
                            (true, _, Some(f)) => format!("🛰 GPS: {f}"),
                            (true, Some([_, _, n]), _) => format!("🛰 GPS ±{n:.0} m"),
                            (true, None, _) => t("🛰 GPS zoekt…").to_string(),
                            _ => t("🛰 GPS").to_string(),
                        };
                        if crate::stijl::schakelaar(ui, &mut gps, &label).on_hover_text(t("Deel je positie uit de browser (zonder ATAK). Elke 10 seconden een update.")).changed() {
                            self.veld.gps = gps;
                            gps_js(gps);
                            self.veld.gps_post = 0.0;
                        }
                    }
                    // spraak
                    if !me.is_viewer() && self.mumble.as_ref().is_none_or(|m| m.enabled) {
                        let (mute, deaf) = self.veld.spraak;
                        if ui.selectable_label(mute, if mute { t("🎙 gedempt") } else { t("🎙 dempen") }).on_hover_text(t("Je microfoon in de spraak (Mumla/Mumble) uit of aan")).clicked() {
                            self.veld.spraak.0 = !mute;
                            acties.push(("/api/me/spraak".into(), serde_json::json!({"mute": !mute, "deaf": deaf}), if mute { t("microfoon aan") } else { t("gedempt") }.into()));
                        }
                        if ui.selectable_label(deaf, if deaf { t("🔇 stil") } else { t("🔈 stil") }).on_hover_text(t("Stil: je hoort niets en zegt niets (bijv. bij het sluipen)")).clicked() {
                            self.veld.spraak.1 = !deaf;
                            acties.push(("/api/me/spraak".into(), serde_json::json!({"mute": mute || !deaf, "deaf": !deaf}), if deaf { t("spraak weer aan") } else { t("stil") }.into()));
                        }
                    }
                    if !me.is_viewer() {
                        if ui.selectable_label(self.veld.marker_kiezen, t("📍 marker")).on_hover_text(t("Tik daarna op de kaart (of rechtsklik ergens)")).clicked() {
                            self.veld.marker_kiezen = !self.veld.marker_kiezen;
                            self.veld.route = None;
                        }
                        if let Some(pos) = self.veld_ik() {
                            if ui.small_button(t("📍 hier")).on_hover_text(t("Marker op je eigen positie")).clicked() {
                                self.nieuw = Some(NieuweMarker { pos: Some(kaart::positie(pos[0], pos[1])), ..Default::default() });
                            }
                        }
                        if ui.selectable_label(self.veld.route.is_some(), t("➜ route")).on_hover_text(t("Teken een aanvals-, verdedigings- of escorteroute: tik de punten op de kaart")).clicked() {
                            self.veld.route = if self.veld.route.is_some() { None } else { Some(RouteTeken { punten: vec![], soort: 0, naam: String::new(), iedereen: false, duur_min: 60 }) };
                            self.veld.marker_kiezen = false;
                        }
                    }
                    if me.can_view() && ui.selectable_label(self.veld.missie.open, t("🗺 missies")).on_hover_text(t("Mission Maker: tactisch plan voorbereiden en op tijd tonen")).clicked() {
                        self.veld.missie.open = !self.veld.missie.open;
                        self.veld.lopend_ververst = 0.0;
                    }
                });
                if !smal {
                    if let Some(m) = self.veld.lopend.iter().find(|m| m.doel.is_some() || m.nog > 0) {
                        ui.label(RichText::new(tf("Missie {}: {} actief, {} gepland", &[&m.naam, &m.actief.len(), &m.nog])).small().color(p.zacht));
                    }
                }
            });
        });
        for (pad, body, wat) in acties {
            self.actie("POST", &pad, Some(body), &wat, None);
        }
    }

    /// Paneel onderaan tijdens het tekenen van een route.
    pub(super) fn route_paneel(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let Some(r) = &mut self.veld.route else { return };
        let mut stuur = false;
        let mut stop = false;
        let p = crate::stijl::Palet::van(ui);
        egui::Area::new(egui::Id::unique("route-teken")).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(rect.center_bottom() + egui::vec2(0.0, -30.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).fill(p.vlak).inner_margin(8).corner_radius(egui::CornerRadius::same(p.radius)).show(ui, |ui| {
                ui.set_max_width(rect.width().min(460.0) - 20.0);
                ui.label(RichText::new(tf("➜ Route tekenen: tik de punten op de kaart ({} gezet)", &[&r.punten.len()])).strong());
                ui.horizontal_wrapped(|ui| {
                    for (i, l) in ROUTE_LABELS.iter().enumerate() {
                        ui.selectable_value(&mut r.soort, i, t(l));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut r.naam).hint_text(t("naam (bijv. flank links)")).desired_width(150.0));
                    ui.selectable_value(&mut r.iedereen, false, t("team"));
                    ui.selectable_value(&mut r.iedereen, true, t("iedereen"));
                    ui.add(egui::DragValue::new(&mut r.duur_min).range(5..=600).suffix(" min"));
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(!r.punten.is_empty(), egui::Button::new(t("↶ punt terug"))).clicked() {
                        r.punten.pop();
                    }
                    stuur = ui.add_enabled(r.punten.len() >= 2, egui::Button::new(RichText::new(t("✓ versturen")).strong())).clicked();
                    stop = ui.button(t("✕ stoppen")).clicked();
                });
            });
        });
        if stuur {
            let body = serde_json::json!({
                "naam": r.naam.trim(), "soort": ROUTE_SOORTEN[r.soort.min(2)].0, "punten": r.punten,
                "naar": if r.iedereen { "iedereen" } else { "team" }, "duur_min": r.duur_min,
            });
            self.veld.route = None;
            self.actie("POST", "/api/me/route", Some(body), t("route verstuurd"), None);
        } else if stop {
            self.veld.route = None;
        }
    }

    /// Beeld-in-beeld van een live stream (drone, bodycam), verplaatsbaar; verschijnt vanzelf zodra er een
    /// stream live gaat. De video zelf is een `<iframe>` (webspeler) boven het egui-canvas.
    pub(super) fn pip_venster(&mut self, ctx: &egui::Context) {
        self.veld.pip_vak = None;
        if self.v.tab != Tab::Kaart || self.terug.is_some() {
            return;
        }
        let Some(s) = self.video.as_ref().and_then(|v| v.streams.iter().find(|s| s.live && !self.veld.pip_gesloten.contains(&s.naam))).cloned() else { return };
        let mut open = true;
        let w = if crate::stijl::smal(ctx) { 220.0 } else { 340.0 };
        egui::Window::new(format!("🎥 {}", s.naam))
            .id(egui::Id::unique("pip"))
            .open(&mut open)
            .collapsible(true)
            .resizable(false)
            .default_pos(ctx.content_rect().right_top() + egui::vec2(-w - 30.0, 120.0))
            .show(ctx, |ui| {
                let (vak, _) = ui.allocate_exact_size(egui::vec2(w, w * 9.0 / 16.0), egui::Sense::hover());
                ui.painter().rect_filled(vak, 4.0, Color32::BLACK);
                ui.painter().text(vak.center(), egui::Align2::CENTER_CENTER, t("laden…"), egui::FontId::proportional(13.0), Color32::GRAY);
                self.veld.pip_vak = Some(vak);
                ui.horizontal(|ui| {
                    if ui.small_button(t("groot openen")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url(&s.speler)));
                    }
                    ui.label(RichText::new(tf("{} kijkers", &[&s.kijkers])).small().weak());
                });
            });
        if !open {
            self.veld.pip_gesloten.insert(s.naam.clone());
        }
        // stream weer weg en later terug: dan mag hij opnieuw verschijnen
        if let Some(v) = &self.video {
            let live: HashSet<&str> = v.streams.iter().filter(|s| s.live).map(|s| s.naam.as_str()).collect();
            self.veld.pip_gesloten.retain(|n| live.contains(n.as_str()));
        }
        let _ = s;
    }

    /// Na het frame: de iframe van het beeld-in-beeld op zijn plek zetten (of weghalen).
    pub(super) fn pip_iframe(&mut self, ctx: &egui::Context, bedekt: bool) {
        let src = self.video.as_ref().and_then(|v| v.streams.iter().find(|s| s.live && !self.veld.pip_gesloten.contains(&s.naam))).map(|s| self.net.url(&s.speler));
        let vak = self.veld.pip_vak.filter(|_| !bedekt);
        #[cfg(target_arch = "wasm32")]
        {
            let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
            let bestaand = doc.get_element_by_id("skirmtak-pip");
            let (Some(r), Some(src)) = (vak, src) else {
                if let Some(el) = bestaand {
                    // alleen verbergen als het venster even bedekt is; weg als er geen stream meer is
                    if self.veld.pip_vak.is_some() {
                        let _ = el.set_attribute("style", "display:none;");
                    } else {
                        el.remove();
                    }
                }
                return;
            };
            let el = match bestaand {
                Some(el) => el,
                None => {
                    let Ok(el) = doc.create_element("iframe") else { return };
                    let _ = el.set_attribute("id", "skirmtak-pip");
                    let _ = el.set_attribute("allow", "autoplay; fullscreen");
                    let Some(body) = doc.body() else { return };
                    let _ = body.append_child(&el);
                    el
                }
            };
            if el.get_attribute("src").as_deref() != Some(src.as_str()) {
                let _ = el.set_attribute("src", &src);
            }
            let z = ctx.zoom_factor();
            let stijl = format!("position:fixed;border:0;z-index:9;background:#000;left:{}px;top:{}px;width:{}px;height:{}px;", r.left() * z, r.top() * z, r.width() * z, r.height() * z);
            if el.get_attribute("style").as_deref() != Some(stijl.as_str()) {
                let _ = el.set_attribute("style", &stijl);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (ctx, vak, src);
    }
}

/// Kandidaten die bij de zoektekst passen (alle woorden moeten voorkomen).
fn zoek<'a>(k: &'a [(String, f64, f64, f64)], q: &str) -> Vec<&'a (String, f64, f64, f64)> {
    let woorden: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
    k.iter().filter(|(l, ..)| {
        let l = l.to_lowercase();
        woorden.iter().all(|w| l.contains(w.as_str()))
    }).collect()
}

/// Marker-venster: soort, naam, ontvangers (team, iedereen, in de buurt), ping en timer.
impl App {
    pub(super) fn nieuwe_marker_veld(&mut self, ctx: &egui::Context) {
        let admin = self.admin();
        let Some(n) = &mut self.nieuw else { return };
        let mut sluit = false;
        let mut plaats = false;
        let mut wijs = false;
        if n.naar.is_empty() {
            n.naar = "team".into();
            n.straal = 250;
            n.duur = 15;
        }
        let modal = egui::Modal::new(egui::Id::unique("marker-modal-veld")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.heading(t("📍 Nieuwe marker"));
            if let Some(p) = n.pos {
                ui.label(RichText::new(format!("{:.5}, {:.5}", p.y(), p.x())).monospace().weak());
            }
            ui.horizontal_wrapped(|ui| {
                for (i, (naam, _)) in MARKERSOORTEN.iter().enumerate() {
                    ui.selectable_value(&mut n.soort, i, t(naam));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut n.naam).hint_text(t("naam (bijv. Doel Alpha)")).desired_width(f32::INFINITY));
            ui.add(egui::TextEdit::singleline(&mut n.opmerking).hint_text(t("opmerking")).desired_width(f32::INFINITY));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Naar:"));
                ui.selectable_value(&mut n.naar, "team".to_string(), t("mijn team"));
                ui.selectable_value(&mut n.naar, "iedereen".to_string(), t("iedereen"));
                ui.selectable_value(&mut n.naar, "dichtbij".to_string(), t("spelers in de buurt"));
                if n.naar == "dichtbij" {
                    ui.add(egui::DragValue::new(&mut n.straal).range(25..=2000).suffix(" m"));
                }
            });
            ui.checkbox(&mut n.ping, t("📣 ping: ook een chatbericht met de positie"));
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Timer:"));
                for (i, (_, l)) in TIMERS.iter().enumerate() {
                    ui.selectable_value(&mut n.timer, i, t(l));
                }
            });
            if n.timer > 0 {
                ui.horizontal_wrapped(|ui| {
                    if TIMERS[n.timer].0 == "start-eind" {
                        ui.label(t("verschijnt over"));
                        ui.add(egui::DragValue::new(&mut n.over).range(0..=600).suffix(" min"));
                        ui.label(t("en blijft"));
                    } else {
                        ui.label(t("blijft"));
                    }
                    ui.add(egui::DragValue::new(&mut n.duur).range(1..=600).suffix(" min"));
                    ui.label(RichText::new(match TIMERS[n.timer].0 {
                        "vasthouden" => t("(punt vasthouden tot de tijd om is)"),
                        "start-eind" => t("(bijv. een doel dat pas later opengaat)"),
                        _ => t("(verdwijnt daarna vanzelf)"),
                    }).small().weak());
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                plaats = ui.button(RichText::new(t("Plaatsen")).strong()).clicked();
                if admin {
                    ui.separator();
                    wijs = ui.button(t("👉 Aanwijzen")).on_hover_text(t("Digitale aanwijzer (SPI): verschijnt 5 minuten bij iedereen, vorige verdwijnt. Geen naam nodig.")).clicked();
                }
                if ui.button(t("Annuleren")).clicked() {
                    sluit = true;
                }
            });
        });
        if modal.should_close() {
            sluit = true;
        }
        if wijs {
            if let Some(p) = n.pos {
                let body = serde_json::json!({"uid": "SKIRMTAK-HQ.SPI1", "name": "HQ aanwijzer", "cot_type": "b-m-p-s-p-i", "lat": p.y(), "lon": p.x(), "remarks": n.opmerking, "stale_s": 300, "to": "all"});
                self.actie("POST", "/api/marker", Some(body), t("aangewezen op alle telefoons"), None);
            }
            self.nieuw = None;
            return;
        }
        if plaats {
            if let Some(p) = n.pos {
                let body = serde_json::json!({
                    "naam": n.naam.trim(), "cot_type": MARKERSOORTEN[n.soort].1, "lat": p.y(), "lon": p.x(), "opmerking": n.opmerking,
                    "naar": n.naar, "straal_m": n.straal as f64, "ping": n.ping,
                    "timer": TIMERS[n.timer].0, "over_min": n.over, "duur_min": n.duur,
                });
                self.actie("POST", "/api/me/marker", Some(body), t("marker geplaatst"), None);
            }
            self.nieuw = None;
        } else if sluit {
            self.nieuw = None;
        }
    }
}

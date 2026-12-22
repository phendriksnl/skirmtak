//! Visuele 16:9 Wallboard-UI-builder (geïnspireerd op vertoon, MIT).
//!
//! Genormaliseerde coördinaten (0.0..=1.0), zodat elke dia op elke tv of beamer strak schaalt:
//! - Sleep blokken direct over het canvas om ze te verplaatsen (met optioneel snappen op raster).
//! - Sleep de hoek-handgreep rechtsonder om een blok te schalen.
//! - Eigenschappenpaneel rechts: tekst/sjabloon (`{{variabelen}}`), kleur, lettergrootte, laagvolgorde, dupliceren/verwijderen.
//! - Undo/Redo voor het bewerken van blokken.

use super::*;
use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum BlokSoort {
    Tekst,
    Klok,
    Blauw,
    Rood,
    Online,
    Sos,
    Pmr,
    Weer,
    Chat,
    Kaart,
    Vlak,
}

impl BlokSoort {
    pub fn naam(self) -> &'static str {
        match self {
            BlokSoort::Tekst => "Tekst",
            BlokSoort::Klok => "Klok",
            BlokSoort::Blauw => "Blauw",
            BlokSoort::Rood => "Rood",
            BlokSoort::Online => "Online",
            BlokSoort::Sos => "SOS",
            BlokSoort::Pmr => "PMR446",
            BlokSoort::Weer => "Weer",
            BlokSoort::Chat => "Laatste chat",
            BlokSoort::Kaart => "Live kaart",
            BlokSoort::Vlak => "Vlak",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct WbBlok {
    pub id: u64,
    pub soort: BlokSoort,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub tekst: String,
    pub grootte: f32,
    pub kleur: [u8; 3],
    pub achtergrond: [u8; 4],
    pub rand: [u8; 3],
}

impl WbBlok {
    pub fn nieuw(id: u64, soort: BlokSoort) -> Self {
        match soort {
            BlokSoort::Tekst => Self { id, soort, x: 0.05, y: 0.05, w: 0.40, h: 0.14, tekst: "Welkom bij {{naam}}".into(), grootte: 28.0, kleur: [227, 231, 234], achtergrond: [27, 34, 40, 230], rand: [46, 58, 66] },
            BlokSoort::Klok => Self { id, soort, x: 0.72, y: 0.04, w: 0.24, h: 0.14, tekst: "{{tijd}}".into(), grootte: 40.0, kleur: [242, 165, 65], achtergrond: [22, 28, 33, 240], rand: [242, 165, 65] },
            BlokSoort::Blauw => Self { id, soort, x: 0.04, y: 0.22, w: 0.28, h: 0.30, tekst: "BLAUW".into(), grootte: 64.0, kleur: [74, 163, 223], achtergrond: [27, 34, 40, 240], rand: [74, 163, 223] },
            BlokSoort::Rood => Self { id, soort, x: 0.36, y: 0.22, w: 0.28, h: 0.30, tekst: "ROOD".into(), grootte: 64.0, kleur: [229, 83, 75], achtergrond: [27, 34, 40, 240], rand: [229, 83, 75] },
            BlokSoort::Online => Self { id, soort, x: 0.68, y: 0.22, w: 0.28, h: 0.14, tekst: "ONLINE".into(), grootte: 36.0, kleur: [127, 176, 105], achtergrond: [27, 34, 40, 240], rand: [127, 176, 105] },
            BlokSoort::Sos => Self { id, soort, x: 0.68, y: 0.38, w: 0.28, h: 0.14, tekst: "SOS".into(), grootte: 36.0, kleur: [229, 83, 75], achtergrond: [58, 31, 30, 240], rand: [229, 83, 75] },
            BlokSoort::Pmr => Self { id, soort, x: 0.04, y: 0.56, w: 0.28, h: 0.14, tekst: "PMR446".into(), grootte: 28.0, kleur: [242, 165, 65], achtergrond: [27, 34, 40, 240], rand: [46, 58, 66] },
            BlokSoort::Weer => Self { id, soort, x: 0.36, y: 0.56, w: 0.28, h: 0.14, tekst: "WEER".into(), grootte: 22.0, kleur: [227, 231, 234], achtergrond: [27, 34, 40, 240], rand: [46, 58, 66] },
            BlokSoort::Chat => Self { id, soort, x: 0.68, y: 0.56, w: 0.28, h: 0.38, tekst: "CHAT".into(), grootte: 18.0, kleur: [227, 231, 234], achtergrond: [27, 34, 40, 240], rand: [46, 58, 66] },
            BlokSoort::Kaart => Self { id, soort, x: 0.04, y: 0.72, w: 0.60, h: 0.24, tekst: "KAART".into(), grootte: 20.0, kleur: [227, 231, 234], achtergrond: [18, 22, 26, 240], rand: [46, 58, 66] },
            BlokSoort::Vlak => Self { id, soort, x: 0.10, y: 0.10, w: 0.30, h: 0.20, tekst: String::new(), grootte: 16.0, kleur: [227, 231, 234], achtergrond: [35, 44, 51, 200], rand: [242, 165, 65] },
        }
    }

    pub fn rect_in(&self, canvas: Rect) -> Rect {
        Rect::from_min_size(
            Pos2::new(canvas.left() + self.x * canvas.width(), canvas.top() + self.y * canvas.height()),
            Vec2::new((self.w * canvas.width()).max(24.0), (self.h * canvas.height()).max(20.0)),
        )
    }
}

pub(super) struct BuilderState {
    pub open: bool,
    pub blokken: Vec<WbBlok>,
    pub gekozen: Option<u64>,
    pub next_id: u64,
    pub snap: bool,
    pub raster: bool,
    pub undo: Vec<Vec<WbBlok>>,
    pub redo: Vec<Vec<WbBlok>>,
}

impl Default for BuilderState {
    fn default() -> Self {
        let blokken = vec![
            WbBlok { id: 1, soort: BlokSoort::Tekst, x: 0.04, y: 0.04, w: 0.64, h: 0.13, tekst: "SKIRMTAK  ·  {{naam}}".into(), grootte: 32.0, kleur: [227, 231, 234], achtergrond: [22, 28, 33, 240], rand: [242, 165, 65] },
            WbBlok::nieuw(2, BlokSoort::Klok),
            WbBlok::nieuw(3, BlokSoort::Blauw),
            WbBlok::nieuw(4, BlokSoort::Rood),
            WbBlok::nieuw(5, BlokSoort::Online),
            WbBlok::nieuw(6, BlokSoort::Sos),
            WbBlok::nieuw(7, BlokSoort::Pmr),
            WbBlok::nieuw(8, BlokSoort::Weer),
            WbBlok::nieuw(9, BlokSoort::Chat),
        ];
        Self { open: false, blokken, gekozen: Some(1), next_id: 20, snap: true, raster: true, undo: vec![], redo: vec![] }
    }
}

impl BuilderState {
    fn leg_vast(&mut self) {
        self.undo.push(self.blokken.clone());
        if self.undo.len() > 30 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

fn vul(sjabloon: &str, vars: &[(&str, String)]) -> String {
    let mut out = sjabloon.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

impl App {
    pub(super) fn wallboard_builder(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::donker();
        let nu_tijd = chrono::Local::now().format("%H:%M:%S").to_string();
        let online = self.clients_live.len().max(self.status.as_ref().map(|s| s.clients).unwrap_or(0));
        let mut per_team: BTreeMap<String, usize> = BTreeMap::new();
        for c in self.units.values().filter(|c| kaart::is_speler(c)) {
            let team = c.team.as_deref().filter(|s| !s.is_empty()).unwrap_or("–").to_string();
            *per_team.entry(team).or_default() += 1;
        }
        let blauw = per_team.iter().filter(|(k, _)| k.eq_ignore_ascii_case("blue") || k.eq_ignore_ascii_case("blauw")).map(|(_, v)| *v).sum::<usize>();
        let rood = per_team.iter().filter(|(k, _)| k.eq_ignore_ascii_case("red") || k.eq_ignore_ascii_case("rood")).map(|(_, v)| *v).sum::<usize>();
        let sos = self.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).count();
        let pmr_txt = self.pmr_act.values().find(|a| a.active).map(|a| format!("CH{}", a.channel)).unwrap_or_else(|| t("stil").to_string());
        let mesh_n: usize = self.mesh.as_ref().map(|gs| gs.iter().map(|g| g.nodes.len()).sum()).unwrap_or(0);
        let weer_txt = self.weer.as_ref().map(|(_, s)| s.clone()).unwrap_or_else(|| "–".into());
        let laatste_chat = self
            .chat
            .last()
            .map(|c| format!("{}: {}", c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("?"), c.remarks))
            .unwrap_or_else(|| "Nog geen berichten.".into());
        let vars = [
            ("naam", self.naam()),
            ("online", online.to_string()),
            ("blauw", blauw.to_string()),
            ("rood", rood.to_string()),
            ("sos", sos.to_string()),
            ("tijd", nu_tijd.clone()),
            ("pmr", pmr_txt.clone()),
            ("mesh", mesh_n.to_string()),
            ("weer", weer_txt.clone()),
            ("laatste_bericht", laatste_chat.clone()),
        ];

        // Bovenbalk van de builder
        egui::Panel::top("wbb-top")
            .frame(egui::Frame::new().fill(p.chrome).stroke(Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::symmetric(12, 8)))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Wallboard-builder").size(17.0).strong().color(p.accent));
                    ui.separator();
                    if ui.add_enabled(!self.wb_builder.undo.is_empty(), egui::Button::new("↶")).on_hover_text("Ongedaan maken").clicked() {
                        if let Some(prev) = self.wb_builder.undo.pop() {
                            let cur = std::mem::replace(&mut self.wb_builder.blokken, prev);
                            self.wb_builder.redo.push(cur);
                        }
                    }
                    if ui.add_enabled(!self.wb_builder.redo.is_empty(), egui::Button::new("↷")).on_hover_text("Opnieuw").clicked() {
                        if let Some(next) = self.wb_builder.redo.pop() {
                            let cur = std::mem::replace(&mut self.wb_builder.blokken, next);
                            self.wb_builder.undo.push(cur);
                        }
                    }
                    ui.separator();
                    crate::stijl::schakelaar(ui, &mut self.wb_builder.raster, "Raster");
                    crate::stijl::schakelaar(ui, &mut self.wb_builder.snap, "Snap");
                    ui.separator();
                    for s in [
                        BlokSoort::Tekst,
                        BlokSoort::Klok,
                        BlokSoort::Blauw,
                        BlokSoort::Rood,
                        BlokSoort::Online,
                        BlokSoort::Sos,
                        BlokSoort::Pmr,
                        BlokSoort::Weer,
                        BlokSoort::Chat,
                        BlokSoort::Vlak,
                    ] {
                        if ui.small_button(format!("+ {}", s.naam())).clicked() {
                            self.wb_builder.leg_vast();
                            let id = self.wb_builder.next_id;
                            self.wb_builder.next_id += 1;
                            self.wb_builder.blokken.push(WbBlok::nieuw(id, s));
                            self.wb_builder.gekozen = Some(id);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("✕ Sluiten")).clicked() {
                            self.wb_builder.open = false;
                        }
                        if ui.small_button("📋 JSON").on_hover_text("Lay-out als JSON kopiëren").clicked() {
                            if let Ok(j) = serde_json::to_string_pretty(&self.wb_builder.blokken) {
                                ui.ctx().copy_text(j);
                                self.melden("Wallboard JSON gekopieerd", false, ui.ctx());
                            }
                        }
                    });
                });
            });

        // Eigenschappenpaneel rechts
        egui::Panel::right("wbb-prop")
            .exact_size(270.0)
            .frame(egui::Frame::new().fill(p.chrome).stroke(Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::same(12)))
            .show(ui, |ui| {
                ui.heading(RichText::new("Eigenschappen").color(p.tekst));
                ui.add_space(4.0);
                let Some(sel_id) = self.wb_builder.gekozen else {
                    ui.label(RichText::new("Klik op een blok op het 16:9-canvas om het te bewerken of te verslepen.").color(p.zacht));
                    return;
                };
                let mut actie_laag: Option<i8> = None;
                let mut dup = false;
                let mut del = false;
                if let Some(b) = self.wb_builder.blokken.iter_mut().find(|b| b.id == sel_id) {
                    ui.label(RichText::new(b.soort.naam()).strong().color(p.accent));
                    ui.add_space(4.0);
                    ui.label(RichText::new("Tekst / titel").small().color(p.zacht));
                    ui.add(egui::TextEdit::multiline(&mut b.tekst).desired_rows(2).desired_width(f32::INFINITY));
                    ui.add_space(6.0);
                    egui::Grid::new("wbb-geom").num_columns(2).show(ui, |ui| {
                        ui.label("X");
                        ui.add(egui::DragValue::new(&mut b.x).speed(0.01).range(0.0..=0.95));
                        ui.end_row();
                        ui.label("Y");
                        ui.add(egui::DragValue::new(&mut b.y).speed(0.01).range(0.0..=0.95));
                        ui.end_row();
                        ui.label("Breedte");
                        ui.add(egui::DragValue::new(&mut b.w).speed(0.01).range(0.05..=1.0));
                        ui.end_row();
                        ui.label("Hoogte");
                        ui.add(egui::DragValue::new(&mut b.h).speed(0.01).range(0.05..=1.0));
                        ui.end_row();
                        ui.label("Grootte");
                        ui.add(egui::DragValue::new(&mut b.grootte).speed(0.5).range(10.0..=160.0).suffix(" px"));
                        ui.end_row();
                        ui.label("Tekstkleur");
                        ui.color_edit_button_srgb(&mut b.kleur);
                        ui.end_row();
                        ui.label("Randkleur");
                        ui.color_edit_button_srgb(&mut b.rand);
                        ui.end_row();
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("↑ Voor").clicked() {
                            actie_laag = Some(1);
                        }
                        if ui.small_button("↓ Achter").clicked() {
                            actie_laag = Some(-1);
                        }
                        if ui.small_button("⧉ Dupliceren").clicked() {
                            dup = true;
                        }
                        if ui.small_button(RichText::new("🗑 Weg").color(p.rood)).clicked() {
                            del = true;
                        }
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("Variabelen: {{naam}} {{online}} {{blauw}} {{rood}} {{sos}} {{tijd}} {{pmr}} {{mesh}} {{weer}} {{laatste_bericht}}").small().color(p.zacht));
                }
                if let Some(dir) = actie_laag {
                    if let Some(i) = self.wb_builder.blokken.iter().position(|b| b.id == sel_id) {
                        self.wb_builder.leg_vast();
                        let len = self.wb_builder.blokken.len();
                        let j = (i as isize + dir as isize).clamp(0, len as isize - 1) as usize;
                        self.wb_builder.blokken.swap(i, j);
                    }
                }
                if dup {
                    if let Some(orig) = self.wb_builder.blokken.iter().find(|b| b.id == sel_id).cloned() {
                        self.wb_builder.leg_vast();
                        let id = self.wb_builder.next_id;
                        self.wb_builder.next_id += 1;
                        let mut k = orig;
                        k.id = id;
                        k.x = (k.x + 0.03).min(0.9);
                        k.y = (k.y + 0.03).min(0.9);
                        self.wb_builder.blokken.push(k);
                        self.wb_builder.gekozen = Some(id);
                    }
                }
                if del {
                    self.wb_builder.leg_vast();
                    self.wb_builder.blokken.retain(|b| b.id != sel_id);
                    self.wb_builder.gekozen = None;
                }
            });

        // 16:9 canvas in het midden
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(0x0b, 0x0e, 0x11)).inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                let avail = ui.available_size();
                let cw = avail.x.min(avail.y * 16.0 / 9.0).max(200.0);
                let ch = cw * 9.0 / 16.0;
                let (canvas, bg_resp) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click());
                let scale = cw / 1280.0;
                let painter = ui.painter();
                painter.rect_filled(canvas, CornerRadius::same(8), p.achtergrond);
                painter.rect_stroke(canvas, CornerRadius::same(8), Stroke::new(1.5, p.rand), egui::StrokeKind::Inside);

                if self.wb_builder.raster {
                    for step in 1..20 {
                        let fx = step as f32 / 20.0;
                        let x = canvas.left() + fx * cw;
                        painter.line_segment([Pos2::new(x, canvas.top()), Pos2::new(x, canvas.bottom())], Stroke::new(1.0, Color32::from_white_alpha(10)));
                    }
                    for step in 1..10 {
                        let fy = step as f32 / 10.0;
                        let y = canvas.top() + fy * ch;
                        painter.line_segment([Pos2::new(canvas.left(), y), Pos2::new(canvas.right(), y)], Stroke::new(1.0, Color32::from_white_alpha(10)));
                    }
                }
                if bg_resp.clicked() {
                    self.wb_builder.gekozen = None;
                }

                let gekozen = self.wb_builder.gekozen;
                let snap = self.wb_builder.snap;
                let snap_v = |v: f32| if snap { (v * 50.0).round() / 50.0 } else { v };
                let len = self.wb_builder.blokken.len();
                for i in 0..len {
                    let b = self.wb_builder.blokken[i].clone();
                    let r = b.rect_in(canvas);
                    let id = ui.scope_id().with(("wbb-blk", b.id));
                    let resp = ui.interact(r, id, Sense::click_and_drag());

                    let bg = Color32::from_rgba_unmultiplied(b.achtergrond[0], b.achtergrond[1], b.achtergrond[2], b.achtergrond[3]);
                    let fg = Color32::from_rgb(b.kleur[0], b.kleur[1], b.kleur[2]);
                    let rand_c = if gekozen == Some(b.id) { p.accent } else { Color32::from_rgb(b.rand[0], b.rand[1], b.rand[2]) };

                    painter.rect_filled(r, CornerRadius::same(8), bg);
                    painter.rect_stroke(r, CornerRadius::same(8), Stroke::new(if gekozen == Some(b.id) { 2.0 } else { 1.0 }, rand_c), egui::StrokeKind::Inside);

                    let display = match b.soort {
                        BlokSoort::Tekst => vul(&b.tekst, &vars),
                        BlokSoort::Klok => nu_tijd.clone(),
                        BlokSoort::Blauw => format!("{}\n{blauw}", b.tekst),
                        BlokSoort::Rood => format!("{}\n{rood}", b.tekst),
                        BlokSoort::Online => format!("{}: {online}", b.tekst),
                        BlokSoort::Sos => format!("{}: {sos}", b.tekst),
                        BlokSoort::Pmr => format!("{}: {pmr_txt}", b.tekst),
                        BlokSoort::Weer => format!("{}: {weer_txt}", b.tekst),
                        BlokSoort::Chat => format!("{}\n{laatste_chat}", b.tekst),
                        BlokSoort::Kaart => "LIVE KAART (16:9)".into(),
                        BlokSoort::Vlak => String::new(),
                    };
                    if !display.is_empty() {
                        let clipped = painter.with_clip_rect(r.shrink(8.0));
                        let galley = clipped.layout(
                            display,
                            FontId::proportional((b.grootte * scale).clamp(10.0, 96.0)),
                            fg,
                            (r.width() - 18.0).max(20.0),
                        );
                        let pos = Align2::CENTER_CENTER.anchor_size(r.center(), galley.size()).min;
                        clipped.galley(pos, galley, fg);
                    }

                    if resp.clicked() || resp.drag_started() {
                        self.wb_builder.gekozen = Some(b.id);
                    }
                    if resp.drag_started() {
                        self.wb_builder.leg_vast();
                    }
                    if resp.dragged() {
                        let d = resp.drag_delta();
                        let bm = &mut self.wb_builder.blokken[i];
                        bm.x = snap_v((bm.x + d.x / cw).clamp(0.0, 1.0 - bm.w));
                        bm.y = snap_v((bm.y + d.y / ch).clamp(0.0, 1.0 - bm.h));
                    }

                    // Hoek-handgreep rechtsonder om het blok te schalen
                    if gekozen == Some(b.id) {
                        let hrect = Rect::from_min_size(r.right_bottom() - Vec2::splat(14.0), Vec2::splat(14.0));
                        let hresp = ui.interact(hrect, ui.scope_id().with(("wbb-rs", b.id)), Sense::drag());
                        painter.rect_filled(hrect, CornerRadius::same(3), p.accent);
                        if hresp.drag_started() {
                            self.wb_builder.leg_vast();
                        }
                        if hresp.dragged() {
                            let d = hresp.drag_delta();
                            let bm = &mut self.wb_builder.blokken[i];
                            bm.w = snap_v((bm.w + d.x / cw).clamp(0.06, 1.0 - bm.x));
                            bm.h = snap_v((bm.h + d.y / ch).clamp(0.06, 1.0 - bm.y));
                        }
                    }
                }
            });
    }
}

//! Kaart: PDOK-tegels (luchtfoto/BRT) met lagen voor velden, markers, spelers (met spoor) en noodmeldingen.

use crate::velden::Veld;
use crate::i18n::t;
use egui::{Align2, Color32, FontId, Mesh, Pos2, Shape, Stroke};
use skirmtak_api::CotNotice;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use walkers::sources::{Attribution, TileSource};
use walkers::{lon_lat, MapMemory, Plugin, Position, Projector, TileId};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum Bron {
    #[default]
    Luchtfoto,
    Kaart,
    Offline,
}

/// Offline luchtfoto-tegels uit de bestaande veld-MBTiles op de eigen server (`/tegels/veld/{slug}/{z}/{x}/{y}`).
pub struct VeldTegels {
    pub basis: String,
    pub slug: String,
}

impl TileSource for VeldTegels {
    fn tile_url(&self, t: TileId) -> String {
        format!("{}/tegels/veld/{}/{}/{}/{}", self.basis.trim_end_matches('/'), self.slug, t.zoom, t.x, t.y)
    }
    fn attribution(&self) -> Attribution {
        Attribution { text: t("Offline veldkaart (Kadaster / PDOK)"), url: "https://www.pdok.nl", logo_light: None, logo_dark: None }
    }
    fn max_zoom(&self) -> u8 {
        20
    }
}

pub struct Pdok(pub Bron);

impl TileSource for Pdok {
    fn tile_url(&self, t: TileId) -> String {
        match self.0 {
            Bron::Luchtfoto | Bron::Offline => format!("https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0/Actueel_orthoHR/EPSG:3857/{}/{}/{}.jpeg", t.zoom, t.x, t.y),
            Bron::Kaart => format!("https://service.pdok.nl/brt/achtergrondkaart/wmts/v2_0/standaard/EPSG:3857/{}/{}/{}.png", t.zoom, t.x, t.y),
        }
    }
    fn attribution(&self) -> Attribution {
        Attribution { text: t("Kadaster / PDOK · velden: OSM (ODbL)"), url: "https://www.pdok.nl", logo_light: None, logo_dark: None }
    }
    fn max_zoom(&self) -> u8 {
        match self.0 {
            Bron::Luchtfoto | Bron::Offline => 21,
            Bron::Kaart => 19,
        }
    }
}

/// ATAK-teamkleuren.
pub fn team_kleur(team: &str) -> Color32 {
    match team.to_lowercase().as_str() {
        "white" => Color32::from_rgb(240, 240, 240),
        "yellow" => Color32::from_rgb(250, 220, 40),
        "orange" => Color32::from_rgb(255, 150, 30),
        "magenta" => Color32::from_rgb(240, 60, 220),
        "red" | "rood" => Color32::from_rgb(235, 50, 50),
        "maroon" => Color32::from_rgb(150, 30, 50),
        "purple" => Color32::from_rgb(150, 80, 220),
        "dark blue" => Color32::from_rgb(40, 60, 200),
        "blue" | "blauw" => Color32::from_rgb(60, 130, 255),
        "cyan" => Color32::from_rgb(40, 220, 230),
        "teal" => Color32::from_rgb(30, 160, 150),
        "green" | "groen" => Color32::from_rgb(60, 200, 80),
        "dark green" => Color32::from_rgb(30, 120, 50),
        "brown" => Color32::from_rgb(140, 90, 50),
        _ => Color32::from_rgb(200, 200, 200),
    }
}

/// Kant uit het CoT-type (`a-f-…` vriend, `a-h-…` vijand, …).
pub fn kant(cot_type: &str) -> Option<char> {
    let mut d = cot_type.split('-');
    (d.next()? == "a").then_some(())?;
    d.next()?.chars().next()
}

pub fn kant_kleur(k: Option<char>) -> Color32 {
    match k {
        Some('f') | Some('a') => Color32::from_rgb(70, 150, 255),
        Some('h') | Some('s') | Some('j') | Some('k') => Color32::from_rgb(240, 50, 50),
        Some('n') => Color32::from_rgb(60, 200, 90),
        Some('u') | Some('p') => Color32::from_rgb(250, 220, 40),
        _ => Color32::from_rgb(250, 160, 40),
    }
}

fn label(p: &egui::Painter, pos: Pos2, t: &str, k: Color32) {
    let f = FontId::proportional(12.0);
    let galley = p.layout_no_wrap(t.to_string(), f, k);
    let rect = Align2::LEFT_CENTER.anchor_size(pos, galley.size()).expand2(egui::vec2(5.0, 2.0));
    p.rect_filled(rect, egui::CornerRadius::same(4), Color32::from_black_alpha(180));
    p.galley(rect.min + egui::vec2(5.0, 2.0), galley, k);
}

fn vlak(p: &egui::Painter, pts: &[Pos2], vul: Color32) {
    let data: Vec<f64> = pts.iter().flat_map(|q| [q.x as f64, q.y as f64]).collect();
    let Ok(tri) = earcutr::earcut(&data, &[], 2) else { return };
    let mut mesh = Mesh::default();
    for q in pts {
        mesh.colored_vertex(*q, vul);
    }
    mesh.indices = tri.into_iter().map(|i| i as u32).collect();
    p.add(Shape::mesh(mesh));
}

pub fn is_speler(c: &CotNotice) -> bool {
    c.cot_type.starts_with("a-") && c.team.is_some()
}

/// Extra lagen voor het veldscherm: eigen positie, huidig doel (bloodhound), teamleider, schetsen en klikken om
/// iets te plaatsen.
#[derive(Default)]
pub struct Extra<'a> {
    /// Eigen positie (lat, lon).
    pub ik: Option<[f64; 2]>,
    /// Huidig doel van de missie: positie en naam. Met `ik` erbij: lijn met afstand en richting.
    pub doel: Option<([f64; 2], String)>,
    /// Teamleider(s) van het eigen team: altijd aanwijzen, ook buiten beeld.
    pub teamleiders: Vec<([f64; 2], String)>,
    /// Lijnen in aanbouw (route tekenen, missiestap plaatsen).
    pub schets: Vec<(Vec<[f64; 2]>, Color32)>,
    /// Klik op de kaart = een plek kiezen (niet selecteren).
    pub plaatsen: bool,
    pub klik_pos: Option<&'a mut Option<Position>>,
}

/// Kleur van een route- of flanklijn aan de hand van de naam (AANVAL, VERDEDIG, ESCORTE).
pub fn route_kleur(naam: &str) -> Color32 {
    let n = naam.to_uppercase();
    if n.starts_with("VERDEDIG") {
        Color32::from_rgb(30, 136, 229)
    } else if n.starts_with("ESCORTE") {
        Color32::from_rgb(67, 160, 71)
    } else if n.starts_with("AANVAL") {
        Color32::from_rgb(229, 57, 53)
    } else {
        Color32::from_rgb(255, 170, 40)
    }
}

/// Pijl op de rand van de kaart naar iets buiten beeld, met tekst.
fn rand_pijl(p: &egui::Painter, vak: egui::Rect, doel: Pos2, tekst: &str, k: Color32) {
    let c = vak.center();
    let d = doel - c;
    if d.length() < 1.0 {
        return;
    }
    let binnen = vak.shrink(26.0);
    // schaal tot de rand
    let sx = if d.x.abs() > 0.0 { (binnen.width() / 2.0) / d.x.abs() } else { f32::INFINITY };
    let sy = if d.y.abs() > 0.0 { (binnen.height() / 2.0) / d.y.abs() } else { f32::INFINITY };
    let punt = c + d * sx.min(sy);
    let r = d.normalized();
    let dwars = egui::vec2(-r.y, r.x);
    let pts = vec![punt + r * 12.0, punt - r * 6.0 + dwars * 8.0, punt - r * 6.0 - dwars * 8.0];
    p.add(Shape::convex_polygon(pts, k, Stroke::new(1.5, Color32::BLACK)));
    let g = p.layout_no_wrap(tekst.to_string(), FontId::proportional(12.0), Color32::WHITE);
    let at = punt - r * 22.0 - g.size() / 2.0;
    let rect = egui::Rect::from_min_size(at, g.size()).expand2(egui::vec2(4.0, 2.0));
    p.rect_filled(rect, egui::CornerRadius::same(4), Color32::from_black_alpha(190));
    p.galley(at, g, Color32::WHITE);
}

fn afstand_tekst(m: f64) -> String {
    if m < 1000.0 {
        format!("{m:.0} m")
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

/// Resterende tijd tot `stale` (RFC 3339) als korte tekst, alleen als het binnen drie uur is.
fn timer_tekst(stale: &str) -> Option<String> {
    let s = chrono::DateTime::parse_from_rfc3339(stale).ok()?;
    let rest = (s.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_seconds();
    if !(0..3 * 3600).contains(&rest) {
        return None;
    }
    Some(if rest < 3600 { format!("⏱ {}m", (rest + 59) / 60) } else { format!("⏱ {}u{:02}", rest / 3600, (rest % 3600) / 60) })
}

pub struct Lagen<'a> {
    pub units: &'a HashMap<String, CotNotice>,
    pub meshcore: &'a [skirmtak_api::MeshCoreStatus],
    pub sporen: &'a HashMap<String, Vec<[f64; 2]>>,
    pub velden: &'a [Veld],
    pub objecten: &'a [VeldObject],
    pub toon_velden: bool,
    pub toon_sporen: bool,
    pub toon_heatmap: bool,
    pub nu: String,
    pub tijd: f64,
    pub gekozen: Option<String>,
    /// meetlint: `Some` = meetstand aan, met punt A (en B als die vast staat)
    pub meten: Option<(Option<Position>, Option<Position>)>,
    pub meet_klik: &'a mut Option<Position>,
    pub klik: &'a mut Option<String>,
    pub rechts: &'a mut Option<Position>,
    pub extra: Extra<'a>,
}

impl Plugin for Lagen<'_> {
    fn run(self: Box<Self>, ui: &mut egui::Ui, response: &egui::Response, projector: &Projector, mem: &MapMemory) {
        let painter = ui.painter().clone();
        let p = |lat: f64, lon: f64| projector.project(lon_lat(lon, lat)).to_pos2();
        let mut raak: Option<(f32, String)> = None;
        let muis = response.hover_pos();
        let mut kandidaat = |pos: Pos2, uid: &str| {
            if let Some(m) = muis {
                let d = m.distance(pos);
                if d < 14.0 && raak.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    raak = Some((d, uid.to_string()));
                }
            }
        };

        if self.toon_velden {
            let zoom = mem.zoom();
            if zoom < 10.5 {
                // Cluster velden op lage zoom zodat de kaart overzichtelijk blijft.
                const CEL: f32 = 46.0;
                let mut clusters: HashMap<(i32, i32), (Pos2, usize, bool)> = HashMap::new();
                for v in self.velden {
                    let c = p(v.lat, v.lon);
                    let key = ((c.x / CEL).floor() as i32, (c.y / CEL).floor() as i32);
                    let entry = clusters.entry(key).or_insert((Pos2::ZERO, 0, false));
                    let n = entry.1 as f32;
                    entry.0 = egui::pos2((entry.0.x * n + c.x) / (n + 1.0), (entry.0.y * n + c.y) / (n + 1.0));
                    entry.1 += 1;
                    entry.2 |= v.actief();
                }
                for (pos, n, actief) in clusters.into_values() {
                    let k = if actief { Color32::from_rgb(242, 165, 65) } else { Color32::GRAY };
                    if n == 1 {
                        painter.circle(pos, 4.5, k, Stroke::new(1.2, Color32::BLACK));
                    } else {
                        let r = 10.0 + (n as f32).sqrt().min(6.0);
                        painter.circle(pos, r, k.gamma_multiply(0.92), Stroke::new(1.5, Color32::from_black_alpha(200)));
                        painter.text(pos, Align2::CENTER_CENTER, n.to_string(), FontId::proportional(11.5), Color32::from_rgb(20, 16, 10));
                    }
                }
            } else {
                for v in self.velden {
                    if !v.vlak.is_empty() && zoom > 12.0 {
                        let pts: Vec<Pos2> = v.vlak.iter().map(|c| p(c[1], c[0])).collect();
                        vlak(&painter, &pts, Color32::from_rgba_unmultiplied(255, 200, 0, 25));
                        painter.add(Shape::closed_line(pts, Stroke::new(2.0, Color32::from_rgb(255, 200, 0))));
                    }
                    let c = p(v.lat, v.lon);
                    let k = if v.actief() { Color32::from_rgb(255, 200, 0) } else { Color32::GRAY };
                    painter.circle(c, 4.5, k, Stroke::new(1.0, Color32::BLACK));
                    label(&painter, c + egui::vec2(7.0, 0.0), &v.naam, k);
                }
            }
        }

        // objecten van veldkits (spawns, safe zone, objecten van de geprinte veldkaart)
        if self.toon_velden && mem.zoom() > 15.5 {
            let zoom = mem.zoom();
            for o in self.objecten {
                let k = match o.soort.as_str() {
                    "spawn-blauw" => Color32::from_rgb(60, 120, 255),
                    "spawn-rood" => Color32::from_rgb(240, 60, 60),
                    "safezone" | "safezone-vlak" => Color32::from_rgb(80, 230, 80),
                    _ => Color32::from_rgb(255, 215, 0),
                };
                if o.vlak.len() > 2 {
                    if o.soort == "safezone-vlak" {
                        let pts: Vec<Pos2> = o.vlak.iter().map(|c| p(c[1], c[0])).collect();
                        vlak(&painter, &pts, Color32::from_rgba_unmultiplied(80, 230, 80, 30));
                        painter.add(Shape::closed_line(pts, Stroke::new(1.5, k)));
                    }
                    continue;
                }
                let c = p(o.lat, o.lon);
                let d = 4.5;
                painter.add(Shape::convex_polygon(vec![c + egui::vec2(0.0, -d), c + egui::vec2(d, 0.0), c + egui::vec2(0.0, d), c + egui::vec2(-d, 0.0)], k, Stroke::new(1.0, Color32::BLACK)));
                if zoom > 16.8 || o.soort.starts_with("spawn") {
                    label(&painter, c + egui::vec2(6.0, 0.0), &o.naam, k);
                }
            }
        }

        let now = chrono::Utc::now().timestamp();
        for g in self.meshcore {
            let color = if g.connected { Color32::from_rgb(60, 222, 220) } else { Color32::GRAY };
            for m in g.positions.iter().filter(|m| m.stale > now) {
                let pos = p(m.lat, m.lon);
                painter.circle_filled(pos, 6.0, color);
                painter.circle_stroke(pos, 6.0, Stroke::new(1.5, Color32::BLACK));
                let state = if g.connected { "MC" } else { "MC offline" };
                label(&painter, pos + egui::vec2(9.0, 0.0), &format!("{state} · {} · {}s", m.callsign, (now - m.received).max(0)), color);
            }
        }
        let stale = |c: &CotNotice| !c.stale.is_empty() && c.stale < self.nu;
        // markers (geen spelers, geen chat)
        // routes en flanklijnen (lijnen over meerdere punten)
        for c in self.units.values().filter(|c| c.punten.len() >= 2 && !stale(c)) {
            let k = route_kleur(c.callsign.as_deref().unwrap_or(""));
            let pts: Vec<Pos2> = c.punten.iter().map(|q| p(q[0], q[1])).collect();
            painter.add(Shape::line(pts.clone(), Stroke::new(6.0, Color32::from_black_alpha(160))));
            painter.add(Shape::line(pts.clone(), Stroke::new(3.5, k)));
            if let [.., a, b] = pts.as_slice() {
                let r = (*b - *a).normalized();
                let dwars = egui::vec2(-r.y, r.x);
                painter.add(Shape::convex_polygon(vec![*b + r * 4.0, *b - r * 12.0 + dwars * 8.0, *b - r * 12.0 - dwars * 8.0], k, Stroke::new(1.2, Color32::BLACK)));
            }
            let midden = pts[pts.len() / 2];
            if let Some(n) = &c.callsign {
                label(&painter, midden + egui::vec2(8.0, -10.0), n, k);
            }
            kandidaat(midden, &c.uid);
        }
        for c in self.units.values().filter(|c| !is_speler(c) && c.chat.is_none() && c.emergency.is_none() && c.punten.len() < 2 && (c.lat != 0.0 || c.lon != 0.0)) {
            let pos = p(c.lat, c.lon);
            let k = kant_kleur(kant(&c.cot_type));
            symbool(&painter, pos, &c.cot_type, k);
            if let Some(n) = &c.callsign {
                let tekst = match timer_tekst(&c.stale) {
                    Some(tm) => format!("{n} {tm}"),
                    None => n.clone(),
                };
                label(&painter, pos + egui::vec2(11.0, 0.0), &tekst, if stale(c) { Color32::GRAY } else { k });
            }
            kandidaat(pos, &c.uid);
        }
        // Heatmap (F5): zachte teamkleur-gloed over de gelopen routes in Terugkijken.
        if self.toon_heatmap {
            for (uid, sp) in self.sporen {
                let k = self
                    .units
                    .get(uid)
                    .and_then(|c| c.team.as_deref())
                    .map(team_kleur)
                    .unwrap_or_else(|| Color32::from_rgb(242, 165, 65));
                let gloed_buiten = Color32::from_rgba_unmultiplied(k.r(), k.g(), k.b(), 14);
                let gloed_kern = Color32::from_rgba_unmultiplied(k.r(), k.g(), k.b(), 28);
                for q in sp.iter().step_by(2) {
                    let pos = p(q[1], q[0]);
                    painter.circle_filled(pos, 22.0, gloed_buiten);
                    painter.circle_filled(pos, 10.0, gloed_kern);
                }
            }
        }

        // spelers (met clustering op lage zoom en SOS-badge)
        if mem.zoom() < 13.0 {
            const CEL: f32 = 40.0;
            let mut clusters: HashMap<(i32, i32), (Pos2, usize, bool, Color32)> = HashMap::new();
            for c in self.units.values().filter(|c| is_speler(c)) {
                let pos = p(c.lat, c.lon);
                let k = if stale(c) { Color32::from_gray(120) } else { team_kleur(c.team.as_deref().unwrap_or("")) };
                let sos = c.emergency.as_ref().is_some_and(|e| !e.1) && !stale(c);
                let key = ((pos.x / CEL).floor() as i32, (pos.y / CEL).floor() as i32);
                let entry = clusters.entry(key).or_insert((Pos2::ZERO, 0, false, k));
                let n = entry.1 as f32;
                entry.0 = egui::pos2((entry.0.x * n + pos.x) / (n + 1.0), (entry.0.y * n + pos.y) / (n + 1.0));
                entry.1 += 1;
                entry.2 |= sos;
            }
            for (pos, n, sos, k) in clusters.into_values() {
                if n == 1 {
                    painter.circle(pos, 7.0, k, Stroke::new(2.0, Color32::WHITE));
                } else {
                    let r = 12.0 + (n as f32).sqrt().min(7.0);
                    painter.circle(pos, r, k, Stroke::new(2.0, Color32::WHITE));
                    painter.text(pos, Align2::CENTER_CENTER, n.to_string(), FontId::proportional(12.0), Color32::WHITE);
                }
                if sos {
                    let b = pos + egui::vec2(10.0, -10.0);
                    painter.circle(b, 7.0, Color32::from_rgb(229, 83, 75), Stroke::new(1.5, Color32::WHITE));
                    painter.text(b, Align2::CENTER_CENTER, "!", FontId::proportional(11.0), Color32::WHITE);
                }
            }
        } else {
            for c in self.units.values().filter(|c| is_speler(c)) {
                let k = team_kleur(c.team.as_deref().unwrap_or(""));
                let oud = stale(c);
                if self.toon_sporen {
                    if let Some(sp) = self.sporen.get(&c.uid).filter(|s| s.len() > 1) {
                        painter.add(Shape::line(sp.iter().map(|q| p(q[1], q[0])).collect(), Stroke::new(2.0, k.gamma_multiply(0.55))));
                    }
                }
                let pos = p(c.lat, c.lon);
                let kleur = if oud { Color32::from_gray(120) } else { k };
                if let Some(koers) = c.course {
                    let r = (koers as f32).to_radians();
                    let punt = pos + egui::vec2(r.sin(), -r.cos()) * 16.0;
                    painter.line_segment([pos, punt], Stroke::new(3.0, Color32::BLACK));
                    painter.line_segment([pos, punt], Stroke::new(1.8, kleur));
                }
                let gekozen = self.gekozen.as_deref() == Some(&c.uid);
                painter.circle(pos, if gekozen { 9.0 } else { 7.0 }, kleur, Stroke::new(if gekozen { 3.0 } else { 2.0 }, Color32::WHITE));
                label(&painter, pos + egui::vec2(11.0, -1.0), c.callsign.as_deref().unwrap_or("?"), if oud { Color32::GRAY } else { Color32::WHITE });
                kandidaat(pos, &c.uid);
            }
        }
        // noodmeldingen: pulserende ring
        for c in self.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1) && !stale(c)) {
            let pos = p(c.lat, c.lon);
            let f = (self.tijd * 2.0).fract() as f32;
            painter.circle_stroke(pos, 12.0 + 28.0 * f, Stroke::new(3.0, Color32::from_rgb(255, 40, 40).gamma_multiply(1.0 - f)));
            let wat = c.emergency.as_ref().map(|e| e.0.as_str()).unwrap_or(t("nood"));
            label(&painter, pos + egui::vec2(14.0, 14.0), &format!("⚠ {wat} {}", c.callsign.as_deref().unwrap_or("")), Color32::from_rgb(255, 90, 90));
            ui.ctx().request_repaint();
        }
        // veldscherm: teamleider, huidig doel met bloodhound-lijn, eigen positie en schetsen
        let vak = response.rect;
        let ex = &self.extra;
        let goud = Color32::from_rgb(255, 196, 0);
        for (q, naam) in &ex.teamleiders {
            let pos = p(q[0], q[1]);
            let afst = ex.ik.map(|i| afstand_tekst(afstand_richting(i[0], i[1], q[0], q[1]).0)).unwrap_or_default();
            if vak.contains(pos) {
                painter.circle_stroke(pos, 14.0, Stroke::new(2.5, goud));
                label(&painter, pos + egui::vec2(-12.0, -24.0), &format!("★ TL {naam}"), goud);
            } else {
                rand_pijl(&painter, vak, pos, &format!("★ TL {naam} {afst}"), goud);
            }
        }
        if let Some((q, naam)) = &ex.doel {
            let pos = p(q[0], q[1]);
            let rood = Color32::from_rgb(255, 70, 70);
            if let Some(i) = ex.ik {
                let pi = p(i[0], i[1]);
                // bloodhound: stippellijn van jou naar het doel, met afstand en richting
                painter.extend(Shape::dashed_line(&[pi, pos], Stroke::new(3.0, Color32::from_black_alpha(170)), 10.0, 6.0));
                painter.extend(Shape::dashed_line(&[pi, pos], Stroke::new(2.0, rood), 10.0, 6.0));
                let (m, r) = afstand_richting(i[0], i[1], q[0], q[1]);
                let midden = pi + (pos - pi) * 0.5;
                if vak.contains(midden) {
                    label(&painter, midden + egui::vec2(6.0, 0.0), &format!("{} · {r:.0}°", afstand_tekst(m)), Color32::WHITE);
                }
            }
            if vak.contains(pos) {
                let f = (self.tijd * 1.2).fract() as f32;
                painter.circle_stroke(pos, 10.0, Stroke::new(3.0, rood));
                painter.circle_stroke(pos, 16.0 + 14.0 * f, Stroke::new(2.0, rood.gamma_multiply(1.0 - f)));
                label(&painter, pos + egui::vec2(14.0, 12.0), &format!("🎯 {naam}"), rood);
                ui.ctx().request_repaint();
            } else {
                let afst = ex.ik.map(|i| afstand_tekst(afstand_richting(i[0], i[1], q[0], q[1]).0)).unwrap_or_default();
                rand_pijl(&painter, vak, pos, &format!("🎯 {naam} {afst}"), rood);
            }
        }
        if let Some(i) = ex.ik {
            let pos = p(i[0], i[1]);
            painter.circle(pos, 6.0, Color32::from_rgb(40, 140, 255), Stroke::new(2.5, Color32::WHITE));
        }
        for (pts, k) in &ex.schets {
            let pts: Vec<Pos2> = pts.iter().map(|q| p(q[0], q[1])).collect();
            if pts.len() > 1 {
                painter.extend(Shape::dashed_line(&pts, Stroke::new(3.0, *k), 8.0, 5.0));
            }
            for (i, q) in pts.iter().enumerate() {
                painter.circle(*q, 5.0, *k, Stroke::new(1.5, Color32::WHITE));
                painter.text(*q + egui::vec2(0.0, -11.0), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(11.0), Color32::WHITE);
            }
        }
        if ex.plaatsen {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let plaatsen = ex.plaatsen;
        if let (true, true, Some(kp)) = (plaatsen, response.clicked(), self.extra.klik_pos) {
            if let Some(m) = response.interact_pointer_pos() {
                *kp = Some(projector.unproject(m.to_vec2()));
            }
            return;
        }
        // meetlint (afstand en richting)
        if let Some((a, b)) = self.meten {
            let b = b.or_else(|| muis.map(|m| projector.unproject(m.to_vec2())));
            if let Some(a) = a {
                let pa = p(a.y(), a.x());
                painter.circle(pa, 4.0, Color32::from_rgb(255, 60, 60), Stroke::new(1.5, Color32::WHITE));
                if let Some(b) = b {
                    let pb = p(b.y(), b.x());
                    painter.line_segment([pa, pb], Stroke::new(4.0, Color32::BLACK));
                    painter.line_segment([pa, pb], Stroke::new(2.0, Color32::from_rgb(255, 60, 60)));
                    painter.circle(pb, 4.0, Color32::from_rgb(255, 60, 60), Stroke::new(1.5, Color32::WHITE));
                    let (m, r) = afstand_richting(a.y(), a.x(), b.y(), b.x());
                    let tekst = if m < 1000.0 { format!("{m:.0} m · {r:.0}°") } else { format!("{:.2} km · {r:.0}°", m / 1000.0) };
                    let f = FontId::proportional(14.0);
                    let at = pb + egui::vec2(10.0, -12.0);
                    let g = painter.layout_no_wrap(tekst, f, Color32::WHITE);
                    painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(4.0, 2.0), g.size() + egui::vec2(8.0, 4.0)), 3.0, Color32::from_black_alpha(200));
                    painter.galley(at, g, Color32::WHITE);
                }
            }
            if response.clicked() {
                if let Some(m) = response.interact_pointer_pos() {
                    *self.meet_klik = Some(projector.unproject(m.to_vec2()));
                }
            }
        } else if response.clicked() {
            *self.klik = raak.map(|r| r.1);
        }
        if response.secondary_clicked() {
            if let Some(m) = response.interact_pointer_pos() {
                *self.rechts = Some(projector.unproject(m.to_vec2()));
            }
        }
    }
}

/// Afstand (m, groot-cirkel) en ware richting (graden) van A naar B.
pub fn afstand_richting(la1: f64, lo1: f64, la2: f64, lo2: f64) -> (f64, f64) {
    let (f1, f2) = (la1.to_radians(), la2.to_radians());
    let (df, dl) = ((la2 - la1).to_radians(), (lo2 - lo1).to_radians());
    let a = (df / 2.0).sin().powi(2) + f1.cos() * f2.cos() * (dl / 2.0).sin().powi(2);
    let d = 2.0 * 6_371_000.0 * a.sqrt().atan2((1.0 - a).sqrt());
    let y = dl.sin() * f2.cos();
    let x = f1.cos() * f2.sin() - f1.sin() * f2.cos() * dl.cos();
    (d, (y.atan2(x).to_degrees() + 360.0) % 360.0)
}

/// Marker als MIL-STD-2525-kader: vriend rechthoek, vijand ruit, neutraal vierkant, onbekend klaverblad;
/// lucht (`a-?-A`) een open koepel; infanterie (`…-U-C-I`) met kruis. Overige typen een rondje.
fn symbool(p: &egui::Painter, pos: Pos2, cot_type: &str, k: Color32) {
    let s = Stroke::new(1.5, Color32::BLACK);
    let delen: Vec<&str> = cot_type.split('-').collect();
    let lucht = delen.get(2) == Some(&"A");
    let kader = match kant(cot_type) {
        Some('f') | Some('a') => {
            let r = egui::Rect::from_center_size(pos, egui::vec2(18.0, 12.0));
            if lucht {
                let pts: Vec<Pos2> = (0..=12).map(|i| {
                    let t = std::f32::consts::PI * i as f32 / 12.0;
                    pos + egui::vec2(-9.0 * t.cos(), 3.0 - 11.0 * t.sin())
                }).collect();
                p.add(Shape::convex_polygon(pts, k, s));
                None
            } else {
                p.rect(r, 1.0, k, s, egui::StrokeKind::Middle);
                Some(r.shrink(1.5))
            }
        }
        Some('h') | Some('s') | Some('j') | Some('k') => {
            let d = 9.0;
            p.add(Shape::convex_polygon(vec![pos + egui::vec2(0.0, -d), pos + egui::vec2(d, 0.0), pos + egui::vec2(0.0, d), pos + egui::vec2(-d, 0.0)], k, s));
            Some(egui::Rect::from_center_size(pos, egui::vec2(8.0, 8.0)))
        }
        Some('n') => {
            let r = egui::Rect::from_center_size(pos, egui::vec2(13.0, 13.0));
            p.rect(r, 0.0, k, s, egui::StrokeKind::Middle);
            Some(r.shrink(1.5))
        }
        Some('u') | Some('p') => {
            for o in [egui::vec2(0.0, -4.5), egui::vec2(4.5, 0.0), egui::vec2(0.0, 4.5), egui::vec2(-4.5, 0.0)] {
                p.circle(pos + o, 5.0, k, s);
            }
            for o in [egui::vec2(0.0, -4.5), egui::vec2(4.5, 0.0), egui::vec2(0.0, 4.5), egui::vec2(-4.5, 0.0)] {
                p.circle_filled(pos + o, 3.8, k);
            }
            p.circle_filled(pos, 4.0, k);
            Some(egui::Rect::from_center_size(pos, egui::vec2(8.0, 8.0)))
        }
        _ => {
            p.circle(pos, 6.0, k, s);
            None
        }
    };
    if let Some(r) = kader {
        let ks = Stroke::new(1.3, Color32::BLACK);
        if cot_type.contains("-U-C-I") {
            // Infanterie: kruis
            p.line_segment([r.left_top(), r.right_bottom()], ks);
            p.line_segment([r.right_top(), r.left_bottom()], ks);
        } else if cot_type.contains("-U-C-R") {
            // Verkenning: schuine streep (cavalry / recon)
            p.line_segment([r.left_bottom(), r.right_top()], ks);
        } else if cot_type.contains("-U-C-A") || cot_type.contains("-E-V") {
            // Pantser / voertuig: ovaal
            p.rect_stroke(r.shrink2(egui::vec2(2.0, 2.0)), 4.0, ks, egui::StrokeKind::Middle);
        } else if cot_type.contains("-U-C-F") {
            // Vuursteun / mortier: stip in het midden
            p.circle_filled(r.center(), 2.4, Color32::BLACK);
        } else if cot_type.contains("-U-S-M") || cot_type.contains("-M-") {
            // Medic / geneeskundig: kruis
            let c = r.center();
            p.line_segment([c + egui::vec2(-3.5, 0.0), c + egui::vec2(3.5, 0.0)], Stroke::new(1.8, Color32::BLACK));
            p.line_segment([c + egui::vec2(0.0, -3.5), c + egui::vec2(0.0, 3.5)], Stroke::new(1.8, Color32::BLACK));
        } else if cot_type.contains("-U-C-H") {
            // HQ / commandopost: vlaggenmast links onderaan
            p.line_segment([r.left_top(), r.left_bottom() + egui::vec2(0.0, 10.0)], Stroke::new(1.6, Color32::BLACK));
        } else if cot_type.contains("-A-M-F-Q") {
            // Drone / UAV: vleugels
            let c = r.center();
            p.line_segment([c + egui::vec2(-5.0, -1.5), c + egui::vec2(5.0, -1.5)], Stroke::new(1.5, Color32::BLACK));
            p.line_segment([c + egui::vec2(0.0, -3.0), c + egui::vec2(0.0, 2.5)], Stroke::new(1.5, Color32::BLACK));
        }
    }
    // Squad/HQ-staf linksboven bij bekende headquarters-eenheden
    if cot_type.contains("-U-C-H") && kader.is_none() {
        p.line_segment([pos + egui::vec2(-6.0, -6.0), pos + egui::vec2(-6.0, 12.0)], Stroke::new(1.6, Color32::WHITE));
    }
}

pub fn positie(lat: f64, lon: f64) -> Position {
    lon_lat(lon, lat)
}

/// Object uit een veldkit (GeoJSON van /api/kaartpakketten/{slug}/objecten).
#[derive(Clone, Debug)]
pub struct VeldObject {
    pub naam: String,
    pub soort: String,
    pub lat: f64,
    pub lon: f64,
    /// [lon, lat]-ring bij vlakken
    pub vlak: Vec<[f64; 2]>,
}

pub fn veld_objecten(g: &serde_json::Value) -> Vec<VeldObject> {
    let mut v = vec![];
    for f in g["features"].as_array().into_iter().flatten() {
        let p = &f["properties"];
        let naam = p["naam"].as_str().unwrap_or_default().to_string();
        let soort = p["soort"].as_str().unwrap_or("object").to_string();
        let geo = &f["geometry"];
        match geo["type"].as_str() {
            Some("Point") => v.push(VeldObject {
                naam,
                soort,
                lon: geo["coordinates"][0].as_f64().unwrap_or_default(),
                lat: geo["coordinates"][1].as_f64().unwrap_or_default(),
                vlak: vec![],
            }),
            Some("Polygon") => {
                let ring: Vec<[f64; 2]> = geo["coordinates"][0]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| Some([c[0].as_f64()?, c[1].as_f64()?]))
                    .collect();
                v.push(VeldObject { naam, soort, lat: 0.0, lon: 0.0, vlak: ring });
            }
            _ => {}
        }
    }
    v
}

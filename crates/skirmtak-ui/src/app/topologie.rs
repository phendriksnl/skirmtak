//! Interactieve netwerk- & node-topologieweergave (puur `egui::Painter`, geen extra crates).
//!
//! Toont de SkirmTAK-server in het midden met daaromheen alle verbonden clients, federatie-links,
//! Meshtastic (LoRa) gateways/nodes, Mumble, MQTT en PMR446 in één live graaf.

use super::*;
use egui::{Align2, FontId, Pos2, Sense, Stroke, Vec2};

#[derive(Clone)]
struct TopoNode {
    label: String,
    detail: String,
    kleur: Color32,
    groep: &'static str,
}

impl App {
    pub(super) fn topologie_widget(&self, ui: &mut egui::Ui, hoogte: f32) {
        let p = crate::stijl::Palet::van(ui);
        let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), hoogte), Sense::hover());
        let rect = resp.rect;
        painter.rect_filled(rect, egui::CornerRadius::same(10), if p.donker { Color32::from_rgb(0x0f, 0x13, 0x17) } else { p.vlak2 });
        painter.rect_stroke(rect, egui::CornerRadius::same(10), Stroke::new(1.0, p.rand), egui::StrokeKind::Inside);

        let center = rect.center();
        let rx = (rect.width() * 0.40).max(90.0);
        let ry = (rect.height() * 0.37).max(70.0);

        let mut nodes: Vec<TopoNode> = Vec::new();
        // Federatie-links
        for f in &self.federatie {
            nodes.push(TopoNode {
                label: f.naam.clone(),
                detail: format!("Federatie ({}) · {} in / {} uit", f.rol, f.cot_in, f.cot_uit),
                kleur: if f.verbonden { p.groen } else { p.rood },
                groep: "FED",
            });
        }
        // Verbonden CoT-clients
        for c in self.clients_live.values().take(16) {
            let cs = c.callsign.as_deref().or(c.username.as_deref()).unwrap_or("client");
            let kleur = c
                .team
                .as_deref()
                .filter(|t| !t.is_empty())
                .map(kaart::team_kleur)
                .unwrap_or(p.groen);
            nodes.push(TopoNode {
                label: cs.to_string(),
                detail: format!("CoT {} · {}", c.transport, c.addr),
                kleur,
                groep: "COT",
            });
        }
        // Meshtastic gateways & nodes
        if let Some(gws) = &self.mesh {
            for g in gws {
                nodes.push(TopoNode {
                    label: g.name.clone(),
                    detail: format!("LoRa gateway · {} nodes ({})", g.nodes.len(), g.source),
                    kleur: if g.connected { p.blauw } else { p.rood },
                    groep: "LORA",
                });
                for n in g.nodes.iter().take(8) {
                    let lbl = if !n.callsign.is_empty() { n.callsign.clone() } else if !n.short_name.is_empty() { n.short_name.clone() } else { n.id.clone() };
                    nodes.push(TopoNode {
                        label: lbl,
                        detail: format!("Mesh node {} · {} hops", n.id, n.hops.map(|h| h.to_string()).unwrap_or_else(|| "?".into())),
                        kleur: p.blauw.gamma_multiply(0.85),
                        groep: "NODE",
                    });
                }
            }
        }
        // Kernmodules (Mumble / PMR)
        if let Some(m) = &self.mumble {
            if m.enabled {
                let n: usize = m.kanalen.iter().map(|k| k.gebruikers.iter().filter(|g| !g.bot).count()).sum();
                nodes.push(TopoNode { label: format!("Mumble ({n})"), detail: format!("Spraakserver :{}", m.port), kleur: p.accent, groep: "VOIP" });
            }
        }
        if self.pmr_act.values().any(|a| a.active) {
            let ch = self.pmr_act.values().find(|a| a.active).map(|a| a.channel).unwrap_or(0);
            nodes.push(TopoNode { label: format!("PMR CH{ch}"), detail: "Actief PMR446-kanaal (ontvangst)".into(), kleur: p.accent, groep: "PMR" });
        }

        let muis = resp.hover_pos();
        let mut hovered: Option<(Pos2, &TopoNode)> = None;
        let count = nodes.len().max(1);
        let tijd = ui.input(|i| i.time);

        // Lijnen + nodes tekenen
        for (i, node) in nodes.iter().enumerate() {
            let angle = (i as f32 / count as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let ring = if node.groep == "NODE" { 1.0 } else { 0.78 };
            let pos = Pos2::new(center.x + angle.cos() * rx * ring, center.y + angle.sin() * ry * ring);
            painter.line_segment([center, pos], Stroke::new(1.5, node.kleur.gamma_multiply(0.45)));
            // Subtiele bewegende puls langs de lijn
            let f = ((tijd * 0.45 + i as f64 * 0.17).fract()) as f32;
            let pulse = Pos2::new(center.x + (pos.x - center.x) * f, center.y + (pos.y - center.y) * f);
            painter.circle_filled(pulse, 2.3, node.kleur.gamma_multiply(0.85));

            painter.circle(pos, 15.0, p.vlak, Stroke::new(2.0, node.kleur));
            painter.text(pos, Align2::CENTER_CENTER, node.groep, FontId::proportional(8.5), node.kleur);
            painter.text(pos + Vec2::new(0.0, 21.0), Align2::CENTER_TOP, &node.label, FontId::proportional(11.0), p.tekst);

            if let Some(m) = muis {
                if m.distance(pos) < 20.0 {
                    hovered = Some((pos, node));
                }
            }
        }

        // Centrale server-node
        let srv_naam = self.naam();
        painter.circle(center, 30.0, p.accent_bg, Stroke::new(2.5, p.accent));
        painter.text(center, Align2::CENTER_CENTER, "SERVER", FontId::proportional(9.5), p.accent);
        painter.text(center + Vec2::new(0.0, 36.0), Align2::CENTER_TOP, srv_naam, FontId::proportional(12.0), p.tekst);

        if nodes.is_empty() {
            painter.text(center + Vec2::new(0.0, 60.0), Align2::CENTER_TOP, t("Geen actieve nodes of verbindingen."), FontId::proportional(12.0), p.zacht);
        }

        if let Some((pos, node)) = hovered {
            let tip = format!("{}\n{}", node.label, node.detail);
            let galley = painter.layout_no_wrap(tip, FontId::proportional(11.5), p.tekst);
            let box_r = egui::Rect::from_min_size(pos + Vec2::new(14.0, -galley.size().y * 0.5), galley.size() + Vec2::new(14.0, 10.0));
            painter.rect_filled(box_r, egui::CornerRadius::same(6), p.chrome);
            painter.rect_stroke(box_r, egui::CornerRadius::same(6), Stroke::new(1.0, node.kleur), egui::StrokeKind::Inside);
            painter.galley(box_r.min + Vec2::new(7.0, 5.0), galley, p.tekst);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }
}

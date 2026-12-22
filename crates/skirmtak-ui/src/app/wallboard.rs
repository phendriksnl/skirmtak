//! Wallboard-modus (F1): schermvullende tv-weergave voor de commandopost.
//!
//! Toont een grote klok, online-teller per team, opvallende SOS-banner, de live kaart,
//! recente grote berichten en radio/mesh-status. Sluit met Esc of de knop rechtsboven.

use super::*;

impl App {
    pub(super) fn wallboard_scherm(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.wallboard = false;
            return;
        }
        let p = crate::stijl::Palet::donker();
        let nu_tijd = chrono::Local::now().format("%H:%M:%S").to_string();
        let online = self.clients_live.len().max(self.status.as_ref().map(|s| s.clients).unwrap_or(0));
        let mut per_team: BTreeMap<String, usize> = BTreeMap::new();
        for c in self.units.values().filter(|c| kaart::is_speler(c)) {
            let team = c.team.as_deref().filter(|s| !s.is_empty()).unwrap_or("–").to_string();
            *per_team.entry(team).or_default() += 1;
        }
        let actief_sos: Vec<_> = self.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).cloned().collect();
        let pmr_open = self.pmr_act.values().find(|a| a.active).map(|a| a.channel);
        let mesh_nodes: usize = self.mesh.as_ref().map(|gs| gs.iter().map(|g| g.nodes.len()).sum()).unwrap_or(0);
        let mumble_n: usize = self.mumble.as_ref().map(|m| m.kanalen.iter().map(|k| k.gebruikers.iter().filter(|g| !g.bot).count()).sum()).unwrap_or(0);

        // Bovenbalk: merknaam, teambadges, grote klok, sluitknop
        egui::Panel::top("wb-top")
            .frame(egui::Frame::new().fill(p.chrome).stroke(egui::Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::symmetric(16, 10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let naam = self.naam();
                    if naam == "SkirmTAK" {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new("SKIRM").size(26.0).strong().color(p.tekst));
                        ui.label(RichText::new("TAK").size(26.0).strong().color(p.accent));
                        ui.spacing_mut().item_spacing.x = 12.0;
                    } else {
                        ui.label(RichText::new(naam).size(26.0).strong().color(p.accent));
                    }
                    ui.separator();
                    crate::stijl::stip(ui, if matches!(self.live, Live::Open(..)) { p.groen } else { p.zacht }, 5.5);
                    ui.label(RichText::new(tf("{} online", &[&online])).size(20.0).strong().color(p.tekst));
                    for (team, n) in &per_team {
                        let k = kaart::team_kleur(team);
                        crate::stijl::badge(ui, &format!("{team} {n}"), crate::stijl::leesbaar_op(k), k);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new(t("✕ Sluiten")).size(15.0)).clicked() {
                            self.wallboard = false;
                        }
                        ui.add_space(12.0);
                        ui.label(RichText::new(&nu_tijd).size(30.0).monospace().strong().color(p.accent));
                    });
                });
            });

        // Opvallende rode SOS-balk zodra er een noodmelding actief is
        if !actief_sos.is_empty() {
            egui::Panel::top("wb-sos")
                .frame(egui::Frame::new().fill(Color32::from_rgb(0x5a, 0x16, 0x16)).stroke(egui::Stroke::new(2.0, p.rood)).inner_margin(egui::Margin::symmetric(16, 8)))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("⚠  {} SOS:", actief_sos.len())).size(22.0).strong().color(Color32::WHITE));
                        for s in &actief_sos {
                            let soort = s.emergency.as_ref().map(|e| e.0.as_str()).unwrap_or("SOS");
                            let wie = s.callsign.as_deref().unwrap_or("?");
                            ui.label(RichText::new(format!("{soort} — {wie} ({})", klok(&s.time))).size(20.0).strong().color(Color32::from_rgb(0xff, 0xd4, 0xd2)));
                        }
                    });
                });
        }

        // Onderbalk: compacte radio/mesh-status
        egui::Panel::bottom("wb-bot")
            .frame(egui::Frame::new().fill(p.chrome).stroke(egui::Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::symmetric(16, 7)))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let pmr_txt = match pmr_open {
                        Some(ch) => format!("PMR446: CH{ch}"),
                        None => format!("PMR446: {}", t("stil")),
                    };
                    ui.label(RichText::new(pmr_txt).size(15.0).strong().color(if pmr_open.is_some() { p.accent } else { p.zacht }));
                    ui.separator();
                    ui.label(RichText::new(format!("Mesh (LoRa): {mesh_nodes} nodes")).size(15.0).color(p.zacht));
                    ui.separator();
                    ui.label(RichText::new(tf("Mumble: {} gebruikers", &[&mumble_n])).size(15.0).color(p.zacht));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(t("Esc om te sluiten")).small().color(p.zacht));
                    });
                });
            });

        // Hoofdvlak: links de live kaart (55 %), rechts de grote chatberichten (45 %)
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.achtergrond).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                let breedte = ui.available_width();
                let links_w = (breedte * 0.56).max(320.0);
                let rechts_w = (breedte - links_w - 14.0).max(260.0);
                let h = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(links_w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        let (mut klik, mut rechts, mut meet_klik) = (None, None, None);
                        let lagen = Lagen {
                            units: &self.units,
                            sporen: &self.sporen,
                            velden: &self.velden,
                            objecten: &self.veld_objecten,
                            toon_velden: true,
                            toon_sporen: true,
                            toon_heatmap: false,
                            nu: now_rfc(),
                            tijd: ui.input(|i| i.time),
                            gekozen: None,
                            meten: None,
                            meet_klik: &mut meet_klik,
                            klik: &mut klik,
                            rechts: &mut rechts,
                        };
                        let midden = kaart::positie(52.52905, 5.52870);
                        ui.add(Map::new(Some(&mut self.luchtfoto), &mut self.kaart, midden).with_plugin(lagen));
                    });
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(egui::vec2(rechts_w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        ui.label(RichText::new(t("Recente berichten")).size(18.0).strong().color(p.zacht));
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().id_salt("wb-chat").auto_shrink([false, false]).show(ui, |ui| {
                            if self.chat.is_empty() {
                                crate::stijl::kaartje(ui, None, |ui| {
                                    ui.label(RichText::new(t("Nog geen berichten.")).size(18.0).color(p.zacht));
                                });
                            } else {
                                for c in self.chat.iter().rev().take(12) {
                                    let afz = c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("?");
                                    let rand = self.chat_randkleur(c, p);
                                    crate::stijl::kaartje(ui, Some(rand), |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(afz).size(16.0).strong().color(p.tekst));
                                            if c.private {
                                                crate::stijl::badge(ui, t("privé"), p.geel, p.accent_bg);
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(RichText::new(klok(&c.time)).size(14.0).monospace().color(p.zacht));
                                            });
                                        });
                                        ui.add(egui::Label::new(RichText::new(&c.remarks).size(19.0).color(p.tekst)).wrap());
                                    });
                                    ui.add_space(6.0);
                                }
                            }
                        });
                    });
                });
            });
    }
}

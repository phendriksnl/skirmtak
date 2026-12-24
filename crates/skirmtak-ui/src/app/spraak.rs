//! Tabblad Spraak: kanalen van de ingebouwde Mumble-server, wie er in zit en wie praat; hoe je verbindt.

use super::*;

impl App {
    /// Spraak (ingebouwde Mumble-server): kanalen, wie er in zit en wie praat; hoe je verbindt.
    pub(super) fn spraak_tab(&mut self, ui: &mut egui::Ui) {
        let nu = ui.input(|i| i.time);
        if nu - self.mumble_ververs > 2.0 {
            self.mumble_ververs = nu;
            self.ververs(Tab::Spraak);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        let p = crate::stijl::Palet::van(ui);
        crate::stijl::pagina_kop(ui, egui_phosphor::regular::HEADPHONES, t("Spraak (Mumble)"), Some(t("Teamkanalen zijn alleen voor groepsleden. Onder PMR446 zie je per kanaal of spraak aanstaat.")));
        let Some(m) = self.mumble.clone() else {
            ui.label(RichText::new(t("laden…")).color(p.zacht));
            return;
        };
        if !m.enabled {
            crate::stijl::lege_staat(ui, egui_phosphor::regular::MICROPHONE_SLASH, t("Spraakserver staat uit"), t("Zet hem aan onder Instellingen → Spraak (Mumble) en herstart de server."));
            return;
        }
        let me = self.me().map(|u| u.username.clone()).unwrap_or_default();
        let aantal: usize = m.kanalen.iter().map(|k| k.gebruikers.iter().filter(|g| !g.bot).count()).sum();
        crate::stijl::kaartje(ui, Some(p.accent), |ui| {
            ui.horizontal_wrapped(|ui| {
                crate::stijl::badge(ui, &format!("{aantal} {}", t("verbonden")), if aantal > 0 { crate::stijl::leesbaar_op(p.groen) } else { p.zacht }, if aantal > 0 { p.groen } else { p.vlak2 });
                ui.label(RichText::new(tf("Server {}:{} · Mumla (Android) / Mumble (iPhone, pc)", &[&m.host, &m.port])).color(p.tekst));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !me.is_empty() && ui.button(format!("{} {}", egui_phosphor::regular::HEADPHONES, t("Openen in Mumla/Mumble"))).on_hover_text(t("Op de telefoon: opent de app met deze server")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mumble://{me}@{}:{}/?title=SkirmTAK&version=1.2.0", m.host, m.port)));
                    }
                });
            });
            if m.mag_beheren {
                ui.label(RichText::new(t("Admin-tip: sleep spelers direct tussen kanalen om ze te verplaatsen.")).small().color(p.zacht));
                if m.kanalen.iter().any(|k| k.pmr_spreken.is_some()) {
                    ui.small(t("PMR-schakelaars gelden voor iedereen tot de server herstart."));
                }
            }
        });
        ui.add_space(8.0);
        let is_admin = m.mag_beheren;
        let mut acties: Vec<(&'static str, serde_json::Value, String)> = vec![];
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut boom = |ui: &mut egui::Ui, alle: &[MumbleKanaal]| {
                fn rec(
                    ui: &mut egui::Ui,
                    alle: &[MumbleKanaal],
                    ouder: Option<u32>,
                    diepte: usize,
                    is_admin: bool,
                    p: crate::stijl::Palet,
                    acties: &mut Vec<(&'static str, serde_json::Value, String)>,
                ) {
                    for k in alle.iter().filter(|k| k.parent == ouder) {
                        let (_, dropped) = ui.dnd_drop_zone::<String, ()>(
                            egui::Frame::new()
                                .fill(if diepte == 0 { p.vlak2 } else { p.vlak })
                                .stroke(egui::Stroke::new(1.0, p.rand))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6)),
                            |ui| {
                                ui.set_width((ui.available_width() - diepte as f32 * 18.0).max(200.0));
                                ui.horizontal(|ui| {
                                    let icoon = if k.pmr.is_some() {
                                        egui_phosphor::regular::RADIO
                                    } else if ouder.is_none() {
                                        egui_phosphor::regular::HOUSE
                                    } else {
                                        egui_phosphor::regular::HASH
                                    };
                                    ui.label(RichText::new(format!("{icoon} {}", k.naam)).strong().color(p.tekst));
                                    if let Some(c) = k.pmr {
                                        ui.label(RichText::new(format!("{:.5} MHz", 446.00625 + (c as f64 - 1.0) * 0.0125)).small().color(p.zacht));
                                    }
                                    let cnt = k.gebruikers.iter().filter(|g| !g.bot).count();
                                    if cnt > 0 {
                                        crate::stijl::badge(ui, &cnt.to_string(), p.accent, p.accent_bg);
                                    }
                                });
                                if let Some(mut aan) = k.pmr_spreken {
                                    ui.horizontal_wrapped(|ui| {
                                        let label = |aan| if aan { t("Spraak aan") } else { t("Alleen luisteren") };
                                        if is_admin {
                                            let tekst = label(aan);
                                            if crate::stijl::schakelaar(ui, &mut aan, tekst).changed() {
                                                acties.push((
                                                    "/api/mumble/pmr_spreken",
                                                    serde_json::json!({"channel_id": k.id, "enabled": aan}),
                                                    format!("{} · {}", k.naam, label(aan)),
                                                ));
                                            }
                                        } else {
                                            ui.label(label(aan));
                                        }
                                        if k.pmr_zender {
                                            ui.label(RichText::new(t("Spraak aan = ook uitzenden via de portofoon")).small().color(p.rood));
                                        }
                                    });
                                }
                                for g in &k.gebruikers {
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        let (icoon, kleur) = if g.praat {
                                            (egui_phosphor::regular::SPEAKER_HIGH, p.groen)
                                        } else if g.deaf {
                                            (egui_phosphor::regular::SPEAKER_SLASH, p.zacht)
                                        } else if g.mute {
                                            (egui_phosphor::regular::MICROPHONE_SLASH, p.zacht)
                                        } else {
                                            ("•", p.tekst)
                                        };
                                        let row = |ui: &mut egui::Ui| {
                                            ui.label(RichText::new(icoon).color(kleur));
                                            let lbl = RichText::new(&g.naam).color(kleur);
                                            ui.label(if g.bot { lbl.italics() } else { lbl });
                                        };
                                        if is_admin && !g.bot {
                                            let id = ui.scope_id().with(("mbl-u", k.id, &g.naam));
                                            ui.dnd_drag_source(id, g.naam.clone(), |ui| {
                                                ui.horizontal(row);
                                            });
                                        } else {
                                            row(ui);
                                        }
                                        if is_admin && !g.bot {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button(egui_phosphor::regular::USER_MINUS).on_hover_text(t("Uit spraak kicken")).clicked() {
                                                    acties.push(("/api/mumble/kick", serde_json::json!({"name": g.naam}), format!("{} gekickt", g.naam)));
                                                }
                                                let d_ico = egui_phosphor::regular::SPEAKER_SLASH;
                                                if ui.small_button(RichText::new(d_ico).color(if g.deaf { p.rood } else { p.zacht })).on_hover_text("Deafen / Undeafen").clicked() {
                                                    acties.push(("/api/mumble/mute", serde_json::json!({"name": g.naam, "mute": !g.deaf, "deaf": !g.deaf}), format!("{} bijgewerkt", g.naam)));
                                                }
                                                let m_ico = egui_phosphor::regular::MICROPHONE_SLASH;
                                                if ui.small_button(RichText::new(m_ico).color(if g.mute { p.accent } else { p.zacht })).on_hover_text("Mute / Unmute").clicked() {
                                                    acties.push(("/api/mumble/mute", serde_json::json!({"name": g.naam, "mute": !g.mute, "deaf": g.deaf}), format!("{} bijgewerkt", g.naam)));
                                                }
                                            });
                                        }
                                    });
                                }
                            },
                        );
                        if is_admin {
                            if let Some(wie) = dropped {
                                acties.push(("/api/mumble/move", serde_json::json!({"name": (*wie).clone(), "channel_id": k.id}), format!("{} → {}", *wie, k.naam)));
                            }
                        }
                        ui.add_space(4.0);
                        rec(ui, alle, Some(k.id), diepte + 1, is_admin, p, acties);
                    }
                }
                rec(ui, alle, None, 0, is_admin, p, &mut acties);
            };
            boom(ui, &m.kanalen);
        });
        for (path, body, msg) in acties {
            self.actie("POST", path, Some(body), &msg, Some(Tab::Spraak));
        }
    }
}

//! Tabblad 🎥 Video: live streams (drones, bodycams) bekijken en uitleg om zelf te streamen.

use super::{App, Tab};
use crate::i18n::t;
use egui::{Color32, RichText};

impl App {
    pub(super) fn video_tab(&mut self, ui: &mut egui::Ui) {
        let nu = ui.input(|i| i.time);
        if nu - self.video_ververst > 5.0 {
            self.video_ververst = nu;
            self.ververs(Tab::Video);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
        let p = crate::stijl::Palet::van(ui);
        ui.horizontal(|ui| {
            crate::stijl::pagina_kop(ui, egui_phosphor::regular::VIDEO_CAMERA, t("Video"), Some(t("Live streams van drones, bodycams en veldservers via MediaMTX.")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(egui_phosphor::regular::ARROW_CLOCKWISE).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Video);
                }
            });
        });
        let Some(o) = self.video.clone() else {
            ui.label(RichText::new(t("laden…")).color(p.zacht));
            return;
        };
        if !o.enabled {
            crate::stijl::lege_staat(ui, egui_phosphor::regular::VIDEO_CAMERA_SLASH, t("Video staat uit"), t("Zet hem aan in skirmtak.toml onder [video] (MediaMTX nodig)."));
            return;
        }
        if let Some(f) = &o.fout {
            crate::stijl::kaartje(ui, Some(p.rood), |ui| {
                ui.label(RichText::new(f).color(p.rood));
            });
            ui.add_space(6.0);
        }
        let mut gekopieerd = false;
        let me = self.me().map(|u| (u.username.clone(), u.is_admin(), u.is_viewer())).unwrap_or_default();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(4.0);
            if o.streams.is_empty() {
                crate::stijl::lege_staat(ui, egui_phosphor::regular::BROADCAST, t("Er is nu geen stream"), t("Zodra een drone of camera streamt, verschijnt hij hier."));
            } else {
                ui.horizontal_wrapped(|ui| {
                    let live_n = o.streams.iter().filter(|s| s.live).count();
                    let kijkers_n: usize = o.streams.iter().map(|s| s.kijkers).sum();
                    crate::stijl::kpi_kaart(ui, "STREAMS", &o.streams.len().to_string(), p.tekst, None);
                    crate::stijl::kpi_kaart(ui, "LIVE", &live_n.to_string(), if live_n > 0 { p.rood } else { p.zacht }, None);
                    crate::stijl::kpi_kaart(ui, "KIJKERS", &kijkers_n.to_string(), p.blauw, None);
                });
                ui.add_space(8.0);
                for s in &o.streams {
                    let accent = if s.live { p.rood } else if s.op_afroep { p.accent } else { p.rand };
                    crate::stijl::kaartje(ui, Some(accent), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&s.naam).strong().color(p.tekst));
                            if s.live {
                                crate::stijl::badge(ui, "LIVE", Color32::WHITE, p.rood);
                            } else if s.op_afroep {
                                crate::stijl::badge(ui, t("VELD"), crate::stijl::leesbaar_op(p.accent), p.accent);
                            } else {
                                crate::stijl::badge(ui, t("WACHT"), p.zacht, p.vlak2);
                            }
                            if !s.sporen.is_empty() {
                                crate::stijl::badge(ui, &s.sporen.join(" + "), p.tekst, p.vlak2);
                            }
                            crate::stijl::badge(ui, &format!("{} {}", egui_phosphor::regular::EYE, s.kijkers), p.zacht, p.vlak2);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let Some(r) = &s.rtsp {
                                    if ui.small_button(format!("{} RTSP", egui_phosphor::regular::COPY)).on_hover_text(r).clicked() {
                                        ui.ctx().copy_text(r.clone());
                                        gekopieerd = true;
                                    }
                                }
                                if ui.add_enabled(s.live || s.op_afroep, egui::Button::new(format!("{} {}", egui_phosphor::regular::PLAY, t("Bekijken")))).clicked() {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url(&s.speler)));
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            }
            ui.add_space(14.0);
            ui.separator();
            ui.heading(t("Zelf streamen"));
            if me.2 {
                ui.label(t("Met een kijkaccount kun je alleen kijken."));
                return;
            }
            ui.label(t("Kies een naam voor je stream (kleine letters, bijv. drone of cam-1) en gebruik je eigen SkirmTAK-naam en -wachtwoord."));
            let vul = |t: &str| t.replace("{gebruiker}", &me.0).replace("{naam}", "drone");
            if let Some(u) = &o.rtmp_url {
                ui.add_space(6.0);
                ui.label(RichText::new(t("RTMP: DJI Fly / DJI RC (Live streamen → RTMP), OBS, Larix Broadcaster")).strong());
                let t = vul(u);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&t).monospace());
                    if ui.small_button("📋").clicked() {
                        ui.ctx().copy_text(t.clone());
                    }
                });
            }
            if let Some(u) = &o.rtsp_publiceer {
                ui.add_space(6.0);
                ui.label(RichText::new(t("RTSP: camera's, ffmpeg, IP Camera-apps")).strong());
                let t = vul(u);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&t).monospace());
                    if ui.small_button("📋").clicked() {
                        ui.ctx().copy_text(t.clone());
                    }
                });
            }
            ui.label(RichText::new(t("Vervang {wachtwoord} door je eigen wachtwoord. Tip: 720p en 2-3 Mbit/s is genoeg via 4G.")).small().weak());
            ui.add_space(10.0);
            ui.label(RichText::new(t("Kijken in ATAK")).strong());
            ui.label(t("Kopieer bij een stream het RTSP-adres en voeg het toe in ATAK onder Video Player → + (Add Stream). Het adres bevat het kijktoken van het team: deel het alleen binnen het team."));
            if me.1 {
                ui.add_space(6.0);
                if ui.button(t("🔄 nieuw kijktoken")).on_hover_text(t("Oude kijklinks en RTSP-adressen in ATAK werken daarna niet meer")).clicked() {
                    self.actie("POST", "/api/video/token", None, t("nieuw kijktoken: deel de RTSP-adressen opnieuw"), Some(Tab::Video));
                }
            }
        });
        if gekopieerd {
            let ctx = ui.ctx().clone();
            self.melden(t("RTSP-adres gekopieerd: in ATAK → Video Player → + → plakken"), false, &ctx);
        }
    }
}

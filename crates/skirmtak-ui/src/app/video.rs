//! Tabblad 🎥 Video: live streams (drones, bodycams) bekijken en uitleg om zelf te streamen.

use super::{rood, App, Tab};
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
        ui.horizontal(|ui| {
            ui.heading(t("🎥 Video"));
            if ui.button("⟳").clicked() {
                self.ververs(Tab::Video);
            }
        });
        let Some(o) = self.video.clone() else {
            ui.label(t("laden…"));
            return;
        };
        if !o.enabled {
            ui.label(t("Video staat uit. Zet hem aan in skirmtak.toml onder [video] (MediaMTX nodig)."));
            return;
        }
        if let Some(f) = &o.fout {
            ui.label(RichText::new(f).color(rood()));
        }
        let mut gekopieerd = false;
        let me = self.me().map(|u| (u.username.clone(), u.is_admin(), u.is_viewer())).unwrap_or_default();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(4.0);
            if o.streams.is_empty() {
                ui.label(RichText::new(t("Er is nu geen stream. Zodra een drone of camera streamt, verschijnt hij hier.")).weak());
            } else {
                egui::Grid::new("video").striped(true).num_columns(5).spacing([12.0, 6.0]).show(ui, |ui| {
                    for h in [t("stream"), "", t("beeld/geluid"), t("kijkers"), ""] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for s in &o.streams {
                        ui.label(RichText::new(&s.naam).strong());
                        if s.live {
                            ui.label(RichText::new("● live").color(Color32::from_rgb(230, 70, 60)));
                        } else if s.op_afroep {
                            ui.label(RichText::new(t("veld")).color(Color32::from_rgb(230, 180, 60))).on_hover_text(t("Van een veldserver: wordt opgehaald zodra je kijkt"));
                        } else {
                            ui.label(RichText::new(t("wacht")).weak());
                        }
                        ui.label(s.sporen.join(" + "));
                        ui.label(s.kijkers.to_string());
                        ui.horizontal(|ui| {
                            if ui.add_enabled(s.live || s.op_afroep, egui::Button::new(t("▶ bekijken"))).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url(&s.speler)));
                            }
                            if let Some(r) = &s.rtsp {
                                if ui.small_button("📋 RTSP (ATAK/VLC)").on_hover_text(r).clicked() {
                                    ui.ctx().copy_text(r.clone());
                                    gekopieerd = true;
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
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

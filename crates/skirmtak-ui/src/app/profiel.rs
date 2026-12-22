//! Spelerprofielen: avatar (initialen + kleur of URL), bio, replica, voorkeursrol.
//! Zowel als bewerkkaart in *Account* als in een nette `egui::Modal` spelerkaart,
//! en direct opvraagbaar in ATAK/browser via `/speler/{username}`.

use super::*;

pub fn initialen(naam: &str) -> String {
    let i: String = naam
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if i.is_empty() {
        naam.chars().take(2).collect::<String>().to_uppercase()
    } else {
        i
    }
}

pub fn hex_kleur(hex: &str, fallback: Color32) -> Color32 {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else { return fallback };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else { return fallback };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else { return fallback };
    Color32::from_rgb(r, g, b)
}

/// Teken een ronde avatar-badge met initialen en rand in de gekozen profielkleur.
pub fn avatar_cirkel(ui: &mut egui::Ui, tekst: &str, kleur_hex: &str, diameter: f32) {
    let p = crate::stijl::Palet::van(ui);
    let bg = hex_kleur(kleur_hex, p.accent);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::hover());
    let c = rect.center();
    let r = diameter * 0.5;
    ui.painter().circle_filled(c, r, bg);
    ui.painter().circle_stroke(c, r, egui::Stroke::new(2.0, p.accent));
    ui.painter().text(
        c,
        egui::Align2::CENTER_CENTER,
        initialen(tekst),
        egui::FontId::proportional(diameter * 0.36),
        crate::stijl::leesbaar_op(bg),
    );
}

const KLEUREN: &[(&str, &str)] = &[
    ("#f2a541", "Amber"),
    ("#4aa3df", "Blauw"),
    ("#e5534b", "Rood"),
    ("#7fb069", "Groen"),
    ("#a371f7", "Paars"),
    ("#9aa6ae", "Grijs"),
];

impl App {
    /// Bewerken van het eigen profiel in *Account*.
    pub(super) fn eigen_profiel_kaart(&mut self, ui: &mut egui::Ui, username: &str) {
        let p = crate::stijl::Palet::van(ui);
        if self.mijn_profiel.username != username {
            self.mijn_profiel.username = username.to_string();
            self.net.get("/api/me/profiel", Msg::MijnProfiel);
        }
        let titel = if self.mijn_profiel.display.is_empty() {
            username.to_string()
        } else {
            self.mijn_profiel.display.clone()
        };
        crate::stijl::kaartje(ui, Some(p.accent), |ui| {
            ui.horizontal(|ui| {
                avatar_cirkel(ui, &titel, &self.mijn_profiel.avatar_kleur, 58.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::IDENTIFICATION_CARD, t("Spelerprofiel & avatar"))).strong().color(p.tekst));
                    ui.label(RichText::new(t("Zichtbaar in de app en op /speler/<callsign> (handig om in ATAK te delen).")).small().color(p.zacht));
                    ui.horizontal_wrapped(|ui| {
                        for (hex, naam) in KLEUREN {
                            let c = hex_kleur(hex, p.accent);
                            let actief = self.mijn_profiel.avatar_kleur.eq_ignore_ascii_case(hex);
                            let btn = egui::Button::new("")
                                .fill(c)
                                .stroke(egui::Stroke::new(if actief { 2.5 } else { 1.0 }, if actief { Color32::WHITE } else { p.rand }))
                                .corner_radius(egui::CornerRadius::same(99))
                                .min_size(egui::vec2(18.0, 18.0));
                            if ui.add(btn).on_hover_text(*naam).clicked() {
                                self.mijn_profiel.avatar_kleur = (*hex).to_string();
                            }
                        }
                    });
                });
            });
            ui.add_space(6.0);
            egui::Grid::new("profiel-form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new(t("Weergavenaam")).color(p.zacht));
                ui.add(egui::TextEdit::singleline(&mut self.mijn_profiel.display).desired_width(300.0).hint_text(username));
                ui.end_row();
                ui.label(RichText::new(t("Voorkeursrol")).color(p.zacht));
                ui.add(egui::TextEdit::singleline(&mut self.mijn_profiel.rol_voorkeur).desired_width(300.0).hint_text("bijv. Medic, Team Lead, Scout"));
                ui.end_row();
                ui.label(RichText::new(t("Replica / loadout")).color(p.zacht));
                ui.add(egui::TextEdit::singleline(&mut self.mijn_profiel.replica).desired_width(300.0).hint_text("bijv. MK18 Mod 1 · AAP-01"));
                ui.end_row();
                ui.label(RichText::new(t("Avatar-foto URL")).color(p.zacht));
                ui.add(egui::TextEdit::singleline(&mut self.mijn_profiel.avatar_url).desired_width(300.0).hint_text("https://… (optioneel)"));
                ui.end_row();
                ui.label(RichText::new(t("Bio")).color(p.zacht));
                ui.add(egui::TextEdit::multiline(&mut self.mijn_profiel.bio).desired_width(300.0).desired_rows(3).hint_text(t("Korte intro over je speelstijl…")));
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.checkbox(&mut self.mijn_profiel.publiek, t("Toon mijn profiel in het publieke teamoverzicht (/team)"));
            ui.add_space(6.0);
            let url = format!("{}/speler/{}", self.net.basis, username);
            let wa_url = format!("https://wa.me/?text={}", format!("Bekijk mijn SkirmTAK spelerkaart ({}): {}", titel, url).replace(' ', "%20"));
            ui.label(RichText::new(t("Tip: sleep een PNG-, JPEG- of WebP-foto (max. 1 MB) op dit venster om je avatar direct te uploaden.")).small().color(p.zacht));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new(format!("{} {}", egui_phosphor::regular::FLOPPY_DISK, t("Profiel opslaan"))).strong()).clicked() {
                    let payload = self.mijn_profiel.clone();
                    self.net.put("/api/me/profiel", serde_json::to_value(&payload).unwrap_or_default(), Msg::MijnProfielOpgeslagen);
                }
                if ui.button(format!("{} {}", egui_phosphor::regular::ARROW_SQUARE_OUT, t("Bekijk kaart"))).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                }
                if ui.button(format!("{} {}", egui_phosphor::regular::CAMERA, t("Foto kiezen"))).on_hover_text(t("Mobielvriendelijke pagina om een PNG/JPG/WebP-foto te uploaden")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/avatar", self.net.basis)));
                }
                if ui.button(format!("{} {}", egui_phosphor::regular::WHATSAPP_LOGO, "WhatsApp")).on_hover_text(t("Deel je spelerkaart via WhatsApp (met preview)")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(wa_url));
                }
                if ui.button(format!("{} {}", egui_phosphor::regular::COPY, t("ATAK-link"))).on_hover_text(&url).clicked() {
                    ui.ctx().copy_text(url);
                    self.melden(t("profiellink gekopieerd (voor ATAK remarks)"), false, ui.ctx());
                }
            });
            // Sleep-en-zet-neer voor eigen avatar-foto (PNG/JPEG/WebP, max 1 MB)
            let gevallen: Vec<_> = ui.ctx().input(|i| i.raw.dropped_files.clone());
            for f in gevallen {
                let naam = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let low = naam.to_lowercase();
                if !(low.ends_with(".png") || low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".webp")) {
                    continue;
                }
                let (tx, ctx) = self.net.inbox();
                #[cfg(target_arch = "wasm32")]
                wasm_bindgen_futures::spawn_local(async move {
                    let r = f.bytes_async().await;
                    let _ = tx.send(Msg::AvatarGelezen(naam, r));
                    ctx.request_repaint();
                });
                #[cfg(not(target_arch = "wasm32"))]
                let _ = (tx, ctx, naam);
            }
        });
    }

    /// Mooie modal om de spelerkaart van iemand anders te bekijken.
    pub(super) fn profiel_modal(&mut self, ctx: &egui::Context) {
        let Some(u) = self.profiel_open.clone() else { return };
        let p = crate::stijl::Palet::van_ctx(ctx);
        let prof = self.profiel_bekijk.clone().unwrap_or_else(|| SpelerProfiel { username: u.clone(), ..Default::default() });
        let titel = if prof.display.is_empty() { u.clone() } else { prof.display.clone() };
        let mut sluit = false;
        let modal = egui::Modal::new(egui::Id::unique("speler-profiel-modal")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.vertical_centered(|ui| {
                avatar_cirkel(ui, &titel, &prof.avatar_kleur, 82.0);
                ui.add_space(6.0);
                ui.heading(RichText::new(&titel).strong().color(p.tekst));
                ui.label(RichText::new(format!("@{u}")).monospace().small().color(p.zacht));
                if !prof.rol_voorkeur.is_empty() {
                    ui.add_space(4.0);
                    crate::stijl::badge(ui, &prof.rol_voorkeur, crate::stijl::leesbaar_op(p.accent), p.accent);
                }
            });
            ui.add_space(8.0);
            crate::stijl::kaartje(ui, None, |ui| {
                let bio = if prof.bio.is_empty() { t("Nog geen bio ingevuld.") } else { prof.bio.as_str() };
                ui.label(RichText::new(bio).color(if prof.bio.is_empty() { p.zacht } else { p.tekst }));
            });
            if !prof.replica.is_empty() {
                ui.add_space(6.0);
                crate::stijl::kaartje(ui, None, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("Replica")).color(p.zacht));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&prof.replica).strong().color(p.tekst));
                        });
                    });
                });
            }
            if !prof.avatar_url.is_empty() {
                ui.add_space(4.0);
                ui.hyperlink_to(format!("{} {}", egui_phosphor::regular::IMAGE, t("Avatar-foto openen")), &prof.avatar_url);
            }
            ui.add_space(8.0);
            let url = format!("{}/speler/{u}", self.net.basis);
            ui.horizontal(|ui| {
                if ui.button(format!("{} {}", egui_phosphor::regular::ARROW_SQUARE_OUT, t("Open kaart"))).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                }
                if ui.button(format!("{} {}", egui_phosphor::regular::COPY, t("ATAK-link"))).clicked() {
                    ui.ctx().copy_text(url);
                    self.melden(t("profiellink gekopieerd"), false, ui.ctx());
                }
                if ui.button(t("Sluiten")).clicked() {
                    sluit = true;
                }
            });
        });
        if sluit || modal.should_close() {
            self.profiel_open = None;
        }
    }
}

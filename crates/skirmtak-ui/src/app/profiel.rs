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

/// Gecachede avatar-textuurstatus per URL.
#[derive(Clone)]
enum AvatarStaat {
    Laden,
    Klaar(egui::TextureHandle),
    Fout,
}

/// Wachtrij voor gedecodeerde avatar-afbeeldingen zodat we nooit `ctx.data_mut` of
/// `ctx.load_texture` aanroepen vanuit een `ehttp`-callback (voorkomt wasm parking_lot panic).
fn avatar_inbox() -> &'static std::sync::Mutex<Vec<(String, Option<egui::ColorImage>)>> {
    static INBOX: std::sync::OnceLock<std::sync::Mutex<Vec<(String, Option<egui::ColorImage>)>>> = std::sync::OnceLock::new();
    INBOX.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// Verwerk eventueel gereedgekomen avatar-downloads op de normale UI-thread.
fn verwerk_avatar_inbox(ctx: &egui::Context, cache_id: egui::Id) {
    let klaar: Vec<(String, Option<egui::ColorImage>)> = {
        let Ok(mut q) = avatar_inbox().try_lock() else { return };
        if q.is_empty() {
            return;
        }
        std::mem::take(&mut *q)
    };
    for (key, img) in klaar {
        let staat = match img {
            Some(color_img) => {
                let tex = ctx.load_texture(format!("av-{key}"), color_img, egui::TextureOptions::LINEAR);
                AvatarStaat::Klaar(tex)
            }
            None => AvatarStaat::Fout,
        };
        ctx.data_mut(|d| {
            let m = d.get_temp_mut_or_default::<std::collections::HashMap<String, AvatarStaat>>(cache_id);
            m.insert(key, staat);
        });
    }
}

/// Zet een geladen PNG/JPEG/WebP-afbeelding om in een rond uitgesneden 128×128 RGBA-textuur.
fn rond_avatar_image(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    let zijde = w.min(h);
    if zijde == 0 {
        return None;
    }
    let crop = img.crop_imm((w - zijde) / 2, (h - zijde) / 2, zijde, zijde);
    let klein = crop.resize_exact(128, 128, image::imageops::FilterType::Triangle).to_rgba8();
    let mut pixels = klein.into_raw();
    let c = 63.5f32;
    let r = 63.0f32;
    for y in 0..128usize {
        for x in 0..128usize {
            let dx = x as f32 - c;
            let dy = y as f32 - c;
            let d = (dx * dx + dy * dy).sqrt();
            let idx = (y * 128 + x) * 4 + 3;
            if d > r + 0.5 {
                pixels[idx] = 0;
            } else if d > r - 0.5 {
                let a = (r + 0.5 - d).clamp(0.0, 1.0);
                pixels[idx] = (pixels[idx] as f32 * a) as u8;
            }
        }
    }
    Some(egui::ColorImage::from_rgba_unmultiplied([128, 128], &pixels))
}

/// Teken een ronde avatar met echte geüploade foto (indien aanwezig), anders initialen als fallback.
pub fn avatar_foto(ui: &mut egui::Ui, basis: &str, url: &str, tekst: &str, kleur_hex: &str, diameter: f32) {
    let url = url.trim();
    if url.is_empty() {
        avatar_cirkel(ui, tekst, kleur_hex, diameter);
        return;
    }
    let full_url = if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!("{basis}{url}")
    };
    let cache_id = egui::Id::unique("skirmtak-avatar-cache");
    verwerk_avatar_inbox(ui.ctx(), cache_id);
    let staat = ui.ctx().data(|d| {
        d.get_temp::<std::collections::HashMap<String, AvatarStaat>>(cache_id)
            .and_then(|m| m.get(&full_url).cloned())
    });
    match staat {
        Some(AvatarStaat::Klaar(tex)) => {
            let p = crate::stijl::Palet::van(ui);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::hover());
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
            ui.painter().circle_stroke(rect.center(), diameter * 0.5, egui::Stroke::new(2.0, p.accent));
        }
        Some(AvatarStaat::Laden) | Some(AvatarStaat::Fout) => {
            avatar_cirkel(ui, tekst, kleur_hex, diameter);
        }
        None => {
            ui.ctx().data_mut(|d| {
                let m = d.get_temp_mut_or_default::<std::collections::HashMap<String, AvatarStaat>>(cache_id);
                m.insert(full_url.clone(), AvatarStaat::Laden);
            });
            let ctx = ui.ctx().clone();
            let key = full_url.clone();
            ehttp::fetch(ehttp::Request::get(full_url), move |resp| {
                let img = resp.ok().filter(|r| r.ok).and_then(|r| rond_avatar_image(&r.bytes));
                if let Ok(mut q) = avatar_inbox().lock() {
                    q.push((key, img));
                }
                ctx.request_repaint();
            });
            avatar_cirkel(ui, tekst, kleur_hex, diameter);
        }
    }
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
                        let mut eigen_kleur = hex_kleur(&self.mijn_profiel.avatar_kleur, p.accent);
                        let presets: Vec<Color32> = KLEUREN.iter().map(|(h, _)| hex_kleur(h, p.accent)).collect();
                        if ui
                            .add(
                                fastframe_ui::ColorPicker::new(&mut eigen_kleur)
                                    .id_salt("profiel-avatar-kleur")
                                    .featured_colors(presets)
                                    .no_alpha()
                                    .size(fastframe_ui::Size::Small),
                            )
                            .changed()
                        {
                            self.mijn_profiel.avatar_kleur = format!("#{:02x}{:02x}{:02x}", eigen_kleur.r(), eigen_kleur.g(), eigen_kleur.b());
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
            crate::stijl::schakelaar(ui, &mut self.mijn_profiel.publiek, t("Toon mijn profiel in het publieke teamoverzicht (/team)"));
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
                    ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token("/avatar")));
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
        let _p = crate::stijl::Palet::van_ctx(ctx);
        let prof = self.profiel_bekijk.clone().unwrap_or_else(|| SpelerProfiel { username: u.clone(), ..Default::default() });
        let titel = if prof.display.is_empty() { u.clone() } else { prof.display.clone() };
        let mut open = true;
        let mut sluit = false;
        let modal = fastframe_ui::Dialog::new("speler-profiel-modal")
            .title(&titel)
            .description(format!("@{u}"))
            .width(420.0)
            .centered()
            .overlay_closable(true)
            .show(ctx, &mut open, |ui| {
                ui.vertical_centered(|ui| {
                    avatar_foto(ui, &self.net.basis, &prof.avatar_url, &titel, &prof.avatar_kleur, 82.0);
                    if !prof.rol_voorkeur.is_empty() {
                        ui.add_space(6.0);
                        crate::stijl::rol_badge(ui, &prof.rol_voorkeur);
                    }
                });
                ui.add_space(8.0);
                let bio = if prof.bio.is_empty() { t("Nog geen bio ingevuld.") } else { prof.bio.as_str() };
                let mut dl = fastframe_ui::DescriptionList::new()
                    .bordered(true)
                    .size(fastframe_ui::Size::Small)
                    .label_width(96.0)
                    .item(t("Gebruiker"), format!("@{u}"), 1);
                if !prof.rol_voorkeur.is_empty() {
                    dl = dl.item(t("Rol"), format!("{} {}", crate::stijl::rol_icoon(&prof.rol_voorkeur), prof.rol_voorkeur), 1);
                }
                if !prof.replica.is_empty() {
                    dl = dl.item(t("Replica"), &prof.replica, 1);
                }
                dl = dl.item(t("Publiek"), if prof.publiek { t("Ja") } else { t("Nee") }, 1);
                dl = dl.separator().item(t("Bio"), bio, 1);
                ui.add(dl);
                if !prof.avatar_url.is_empty() {
                    ui.add_space(4.0);
                    ui.hyperlink_to(format!("{} {}", egui_phosphor::regular::IMAGE, t("Avatar-foto openen")), &prof.avatar_url);
                }
                ui.add_space(10.0);
                let url = format!("{}/speler/{u}", self.net.basis);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(fastframe_ui::Button::primary(format!("{} {}", egui_phosphor::regular::ARROW_SQUARE_OUT, t("Open kaart"))).small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                    if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::COPY, t("ATAK-link"))).small()).clicked() {
                        ui.ctx().copy_text(url);
                        self.melden(t("profiellink gekopieerd"), false, ui.ctx());
                    }
                    if ui.add(fastframe_ui::Button::ghost(t("Sluiten")).small()).clicked() {
                        sluit = true;
                    }
                });
            });
        if sluit || modal.closed || !open {
            self.profiel_open = None;
        }
    }
}

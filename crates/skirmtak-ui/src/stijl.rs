//! Huisstijl, FastFrame-thema's/looks en herbruikbare UI-bouwstenen voor SkirmTAK.
//!
//! Powered by `fastframe-ui` (MIT): 4 looks (`fastframe`, `signal`, `shadcn`, `studio`)
//! en 30+ kleurthema's (eigen `SkirmTAK` amber-on-slate + built-in + presets zoals
//! Catppuccin, Gruvbox, Tokyo Night, Solarized, Everforest, Flexoki en macOS Classic).

use egui::{Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use fastframe_ui::{BaseColors, Colors, Look, Theme};

/// Beschikbare FastFrame looks: `(id, label)`.
pub const LOOKS: &[(&str, &str)] = &[
    ("fastframe", "FastFrame"),
    ("signal", "Signal"),
    ("shadcn", "shadcn"),
    ("studio", "Studio"),
];

/// Kleur-iconen als standaard (`true`); `false` = rustigere grijze/monochrome iconen.
pub fn zet_kleur_iconen(ctx: &egui::Context, aan: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("skirmtak-kleur-iconen"), aan));
}

pub fn kleur_iconen(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("skirmtak-kleur-iconen"))).unwrap_or(true)
}

/// Kleurenpalet voor het actieve FastFrame-thema (afgeleid van `fastframe_ui::tokens(ctx)`).
#[derive(Clone, Copy, Debug)]
pub struct Palet {
    pub donker: bool,
    pub achtergrond: Color32,
    pub chrome: Color32,
    pub vlak: Color32,
    pub vlak2: Color32,
    pub rand: Color32,
    pub tekst: Color32,
    pub zacht: Color32,
    pub accent: Color32,
    pub accent_bg: Color32,
    pub groen: Color32,
    pub rood: Color32,
    pub rood_bg: Color32,
    pub blauw: Color32,
    pub geel: Color32,
    pub radius: u8,
}

impl Palet {
    pub fn uit_tokens(t: &fastframe_ui::Tokens) -> Self {
        let dark = t.dark;
        let accent = t.primary.background;
        let bg = t.background;
        let accent_bg = bg.lerp_to_gamma(accent, if dark { 0.22 } else { 0.14 });
        let rood = t.danger.background;
        let rood_bg = bg.lerp_to_gamma(rood, if dark { 0.26 } else { 0.12 });
        let groen = if dark { t.hues.green_light } else { t.hues.green };
        let blauw = if dark { t.hues.blue_light } else { t.hues.blue };
        let geel = t.warning.background;
        let r = t.shape.radius.clamp(2.0, 14.0).round() as u8;
        Self {
            donker: dark,
            achtergrond: t.background,
            chrome: t.sidebar.background,
            vlak: t.popover,
            vlak2: t.secondary.background,
            rand: t.border,
            tekst: t.foreground,
            zacht: t.muted_foreground,
            accent,
            accent_bg,
            groen,
            rood,
            rood_bg,
            blauw,
            geel,
            radius: r,
        }
    }

    pub fn van(ui: &egui::Ui) -> Self {
        Self::van_ctx(ui.ctx())
    }

    pub fn van_ctx(ctx: &egui::Context) -> Self {
        let t = fastframe_ui::tokens(ctx);
        Self::uit_tokens(&t)
    }

    /// Donker SkirmTAK-palet (bijv. voor het fullscreen Wallboard).
    pub fn donker() -> Self {
        let t = Look::fastframe().with_theme(skirmtak_theme()).tokens(true);
        Self::uit_tokens(&t)
    }
}

/// Standaard SkirmTAK-thema: donker leisteen met amber accent (`#f2a541`), plus heldere lichte variant.
pub fn skirmtak_theme() -> Theme {
    huisstijl(false)
}

fn huisstijl(grijs: bool) -> Theme {
    let dark = Colors::from_base(
        "SkirmTAK",
        true,
        &BaseColors {
            window: Color32::from_rgb(0x12, 0x16, 0x1a),
            panel: Color32::from_rgb(0x16, 0x1c, 0x21),
            surface: Color32::from_rgb(0x23, 0x2c, 0x33),
            surface_hover: Color32::from_rgb(0x2c, 0x37, 0x40),
            surface_active: Color32::from_rgb(0x33, 0x3f, 0x4a),
            outline: Color32::from_rgb(0x2e, 0x3a, 0x42),
            text: Color32::from_rgb(0xe3, 0xe7, 0xea),
            secondary: Color32::from_rgb(0x9a, 0xa6, 0xae),
            accent: Color32::from_rgb(0xf2, 0xa5, 0x41),
            accent_hover: Color32::from_rgb(0xf7, 0xb8, 0x62),
            on_accent: Color32::from_rgb(0x1a, 0x12, 0x05),
            danger: Color32::from_rgb(0xe5, 0x53, 0x4b),
            warning: Color32::from_rgb(0xf0, 0xbe, 0x3c),
            popover: Color32::from_rgb(0x1b, 0x22, 0x28),
            scrim: Color32::from_black_alpha(150),
        },
    );
    let mut basis = BaseColors {
        window: Color32::from_rgb(0xf3, 0xf5, 0xf7),
        panel: Color32::from_rgb(0xf8, 0xfa, 0xfc),
        surface: Color32::from_rgb(0xea, 0xee, 0xf2),
        surface_hover: Color32::from_rgb(0xdf, 0xe5, 0xeb),
        surface_active: Color32::from_rgb(0xd4, 0xdc, 0xe4),
        outline: Color32::from_rgb(0xa0, 0xab, 0xb5),
        text: Color32::from_rgb(0x1d, 0x26, 0x2c),
        secondary: Color32::from_rgb(0x45, 0x52, 0x5c),
        accent: Color32::from_rgb(0x94, 0x50, 0x04),
        accent_hover: Color32::from_rgb(0x79, 0x40, 0x03),
        on_accent: Color32::WHITE,
        danger: Color32::from_rgb(0xac, 0x2f, 0x29),
        warning: Color32::from_rgb(0x80, 0x50, 0x00),
        popover: Color32::WHITE,
        scrim: Color32::from_black_alpha(80),
    };
    if grijs {
        basis.window = Color32::from_rgb(211, 216, 221);
        basis.panel = Color32::from_rgb(226, 230, 234);
        basis.surface = Color32::from_rgb(203, 210, 217);
        basis.surface_hover = Color32::from_rgb(190, 201, 210);
        basis.surface_active = Color32::from_rgb(177, 190, 202);
        basis.outline = Color32::from_rgb(123, 136, 148);
        basis.popover = basis.panel;
        basis.accent = Color32::from_rgb(24, 76, 105);
        basis.accent_hover = Color32::from_rgb(14, 57, 82);
    }
    let light = Colors::from_base("SkirmTAK", false, &basis);
    Theme::new("SkirmTAK", light, dark)
}

/// Alle beschikbare kleurthema-namen (eigen `SkirmTAK` + built-in + 21 presets).
pub fn kleurthema_lijst() -> Vec<String> {
    let mut out = vec!["SkirmTAK".to_string()];
    for th in Theme::built_in() {
        let name = th.name.to_string();
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    for th in fastframe_ui::presets::themes() {
        let name = th.name.to_string();
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    out
}

/// Zoek een `Theme` op naam; valt terug op `SkirmTAK`.
pub fn vind_theme(naam: &str) -> Theme {
    let n = naam.trim();
    if n.is_empty() || n.eq_ignore_ascii_case("SkirmTAK") {
        return skirmtak_theme();
    }
    Theme::named(n).unwrap_or_else(skirmtak_theme)
}

/// Maak de gekozen `Look` aan (`fastframe`, `signal`, `shadcn`, `studio`).
pub fn vind_look(look_id: &str) -> Look {
    match look_id.trim().to_ascii_lowercase().as_str() {
        "signal" => Look::signal(),
        "shadcn" => Look::shadcn(),
        "studio" => Look::studio(),
        _ => Look::fastframe(),
    }
}

/// Zet Phosphor-iconen en het actieve FastFrame look + kleurthema in `ctx`.
pub fn pas_toe(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    pas_look_en_thema(ctx, "fastframe", "SkirmTAK", "");
}

/// Pas look en kleurthema live toe op zowel alle FastFrame-componenten als egui-widgets.
pub fn pas_look_en_thema(ctx: &egui::Context, look_id: &str, theme_name: &str, modus: &str) {
    ctx.set_theme(match modus {
        "licht" | "zachtgrijs" => egui::ThemePreference::Light,
        "systeem" => egui::ThemePreference::System,
        _ => egui::ThemePreference::Dark,
    });
    let theme = if modus == "zachtgrijs" { huisstijl(true) } else { vind_theme(theme_name) };
    let look = vind_look(look_id).with_theme(theme).egui_visuals(true);
    let licht = Palet::uit_tokens(&look.tokens(false));
    let donker = Palet::uit_tokens(&look.tokens(true));
    fastframe_ui::set_look(ctx, look);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        let p = if v.dark_mode { donker } else { licht };
        v.panel_fill = p.achtergrond;
        v.window_fill = p.vlak;
        v.faint_bg_color = p.vlak2;
        v.extreme_bg_color = if p.donker { p.achtergrond.gamma_multiply(0.75) } else { p.vlak };
        v.window_stroke = Stroke::new(1.0, p.rand);
        v.window_corner_radius = CornerRadius::same(p.radius.saturating_add(2));
        v.menu_corner_radius = CornerRadius::same(p.radius);
        v.override_text_color = Some(p.tekst);
        v.hyperlink_color = p.accent;
        v.warn_fg_color = p.geel;
        v.error_fg_color = p.rood;
        v.selection.bg_fill = p.accent_bg;
        v.selection.stroke = Stroke::new(1.0, p.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.5, p.tekst);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.window_margin = Margin::same(14);
        style.spacing.interact_size.y = 26.0;
    });
}

/// Vertaalde labels voor de zoekbalk in `fastframe_ui_editor::CodeEditor`.
pub fn editor_find_labels<'a>() -> fastframe_ui_editor::FindLabels<'a> {
    fastframe_ui_editor::FindLabels {
        placeholder: crate::i18n::t("Zoeken"),
        no_results: crate::i18n::t("Geen resultaten"),
        of: if crate::i18n::t("Zoeken") == "Find" { "of" } else { "van" },
        previous: crate::i18n::t("Vorige"),
        next: crate::i18n::t("Volgende"),
        close: crate::i18n::t("Sluiten"),
    }
}

/// Kleurenbolletje voor een thema in de themakiezer.
pub fn thema_swatch(ui: &mut egui::Ui, theme_name: &str, dark: bool) {
    let th = vind_theme(theme_name);
    let c = th.colors(dark);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(28.0, 12.0), egui::Sense::hover());
    let p = ui.painter();
    p.circle_filled(egui::pos2(rect.left() + 6.0, rect.center().y), 5.0, c.background);
    p.circle_stroke(egui::pos2(rect.left() + 6.0, rect.center().y), 5.0, Stroke::new(1.0, c.border));
    p.circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 5.0, c.primary.background);
    p.circle_filled(egui::pos2(rect.left() + 22.0, rect.center().y), 5.0, c.hues.blue);
}

/// Herbruikbare FastFrame Look-, Kleurthema- en Icoon-kiezer (met live previews).
pub fn thema_kiezer(
    ui: &mut egui::Ui,
    thema_mode: &mut String,
    look_id: &mut String,
    kleurthema: &mut String,
    iconen_in_kleur: &mut bool,
) -> bool {
    let mut gewijzigd = false;
    let p = Palet::van(ui);
    let dark = ui.visuals().dark_mode;

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(crate::i18n::t("Modus")).small().strong().color(p.zacht));
        for (val, icoon, lbl) in [
            ("donker", egui_phosphor::regular::MOON, "Donker"),
            ("licht", egui_phosphor::regular::SUN, "Licht"),
            ("zachtgrijs", egui_phosphor::regular::CIRCLE, "Zachtgrijs"),
            ("systeem", egui_phosphor::regular::CIRCLE_HALF, "Systeem"),
        ] {
            let actief = thema_mode.as_str() == val || (val == "donker" && thema_mode.is_empty());
            let btn = fastframe_ui::Button::new(format!("{icoon} {}", crate::i18n::t(lbl))).small().selected(actief);
            if ui.add(btn).clicked() {
                *thema_mode = val.into();
                gewijzigd = true;
            }
        }
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(crate::i18n::t("Look")).small().strong().color(p.zacht));
        let huidig = if look_id.is_empty() { "fastframe".to_string() } else { look_id.clone() };
        for (id, label) in LOOKS {
            let actief = huidig.eq_ignore_ascii_case(id);
            if ui.add(fastframe_ui::Button::new(*label).small().selected(actief)).clicked() {
                *look_id = (*id).into();
                gewijzigd = true;
            }
        }
    });

    ui.add_space(4.0);
    let huidig_thema = if kleurthema.is_empty() { "SkirmTAK".to_string() } else { kleurthema.clone() };
    ui.horizontal(|ui| {
        if thema_mode == "zachtgrijs" {
            return;
        }
        ui.label(RichText::new(crate::i18n::t("Kleurthema")).small().strong().color(p.zacht));
        thema_swatch(ui, &huidig_thema, dark);
        egui::ComboBox::from_id_salt("ff-kleurthema-kiezer")
            .selected_text(&huidig_thema)
            .width(200.0)
            .show_ui(ui, |ui| {
                for naam in kleurthema_lijst() {
                    let sel = huidig_thema.eq_ignore_ascii_case(&naam);
                    ui.horizontal(|ui| {
                        thema_swatch(ui, &naam, dark);
                        if ui.selectable_label(sel, &naam).clicked() {
                            *kleurthema = naam;
                            gewijzigd = true;
                        }
                    });
                }
            });
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(crate::i18n::t("Iconen")).small().strong().color(p.zacht));
        if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::SPARKLE, crate::i18n::t("Kleur"))).small().selected(*iconen_in_kleur)).clicked() {
            *iconen_in_kleur = true;
            zet_kleur_iconen(ui.ctx(), true);
            gewijzigd = true;
        }
        if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::CIRCLE, crate::i18n::t("Grijs"))).small().selected(!*iconen_in_kleur)).clicked() {
            *iconen_in_kleur = false;
            zet_kleur_iconen(ui.ctx(), false);
            gewijzigd = true;
        }
    });

    if gewijzigd {
        let l = if look_id.is_empty() { "fastframe" } else { look_id.as_str() };
        let th = if kleurthema.is_empty() { "SkirmTAK" } else { kleurthema.as_str() };
        pas_look_en_thema(ui.ctx(), l, th, thema_mode);
    }
    gewijzigd
}

/// Smal scherm (telefoon): compacte navigatie.
pub fn smal(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < 640.0
}

/// Kleine ronde statusstip.
pub fn stip(ui: &mut egui::Ui, kleur: Color32, straal: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(straal * 2.0 + 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), straal, kleur);
}

/// Pill-badge met eigen voor- en achtergrondkleur.
pub fn badge(ui: &mut egui::Ui, tekst: &str, kleur: Color32, achtergrond: Color32) -> egui::Response {
    let r = egui::Frame::new()
        .fill(achtergrond)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(tekst).size(11.5).strong().color(kleur));
        });
    r.response
}

/// Phosphor-icoon voor server- en veldrollen (voor snelle visuele herkenning).
pub fn rol_icoon(rol: &str) -> &'static str {
    match rol.trim().to_ascii_lowercase().as_str() {
        "server_admin" => egui_phosphor::regular::CROWN,
        "admin" => egui_phosphor::regular::SHIELD_CHECK,
        "marshal" => egui_phosphor::regular::FLAG,
        "team_lead" | "team lead" => egui_phosphor::regular::STAR,
        "medic" => egui_phosphor::regular::FIRST_AID,
        "sniper" => egui_phosphor::regular::CROSSHAIR,
        "hq" => egui_phosphor::regular::BROADCAST,
        "rto" => egui_phosphor::regular::RADIO,
        "forward observer" => egui_phosphor::regular::BINOCULARS,
        "k9" => egui_phosphor::regular::PAW_PRINT,
        "kijker" | "viewer" => egui_phosphor::regular::EYE,
        _ => egui_phosphor::regular::USER,
    }
}

/// Consistente LifeState-badge met icoon en duidelijke statuskleur.
pub fn lifestate_badge(ui: &mut egui::Ui, status: skirmtak_api::SpelerStatus) -> egui::Response {
    let p = Palet::van(ui);
    let (icoon, fg, bg) = match status {
        skirmtak_api::SpelerStatus::Actief => (egui_phosphor::regular::CHECK_CIRCLE, leesbaar_op(p.groen), p.groen),
        skirmtak_api::SpelerStatus::Hit => (egui_phosphor::regular::SKULL, Color32::WHITE, p.rood),
        skirmtak_api::SpelerStatus::Spawn => (egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE, leesbaar_op(p.blauw), p.blauw),
        skirmtak_api::SpelerStatus::Medic => (egui_phosphor::regular::FIRST_AID, leesbaar_op(p.geel), p.geel),
        skirmtak_api::SpelerStatus::Pauze => (egui_phosphor::regular::PAUSE_CIRCLE, p.zacht, p.vlak2),
    };
    badge(ui, &format!("{icoon} {}", status.label()), fg, bg)
}

/// Consistente rol-badge met icoon en onderscheidende kleur uit het actieve FastFrame-thema.
pub fn rol_badge(ui: &mut egui::Ui, rol: &str) -> egui::Response {
    let p = Palet::van(ui);
    let kleur = kleur_iconen(ui.ctx());
    let r = rol.trim();
    let icoon = rol_icoon(r);
    let label = if r.eq_ignore_ascii_case("kijker") { crate::i18n::t("kijker") } else { r };
    let (fg, bg) = if kleur {
        match r.to_ascii_lowercase().as_str() {
            "server_admin" => (leesbaar_op(p.accent), p.accent),
            "admin" => (leesbaar_op(p.blauw), p.blauw),
            "marshal" => (leesbaar_op(p.groen), p.groen),
            "team_lead" | "team lead" => (leesbaar_op(p.geel), p.geel),
            "kijker" | "viewer" => (p.zacht, p.vlak2),
            _ => (p.tekst, p.vlak2),
        }
    } else {
        (p.zacht, p.vlak2)
    };
    badge(ui, &format!("{icoon} {label}"), fg, bg)
}

/// Kopje van een navigatiegroep (kleine hoofdletters, zacht).
pub fn sectie_kop(ui: &mut egui::Ui, tekst: &str) {
    let p = Palet::van(ui);
    ui.add_space(6.0);
    ui.label(RichText::new(tekst.to_uppercase()).size(10.5).strong().color(p.zacht));
    ui.add_space(2.0);
}

/// Kaartje met zachte rand en optionele gekleurde linkerrand (bijv. teamkleur of SOS).
pub fn kaartje<R>(ui: &mut egui::Ui, randkleur: Option<Color32>, inhoud: impl FnOnce(&mut egui::Ui) -> R) -> R {
    kaartje_vers(ui, randkleur, 0.0, inhoud)
}

/// Kaartje met optionele subtiele oplichting (`vers` in 0.0..=1.0) voor net binnengekomen berichten.
pub fn kaartje_vers<R>(ui: &mut egui::Ui, randkleur: Option<Color32>, vers: f32, inhoud: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = Palet::van(ui);
    let fill = if vers > 0.0 { p.vlak.lerp_to_gamma(p.accent_bg, (vers * 0.85).clamp(0.0, 1.0)) } else { p.vlak };
    let r = p.radius;
    let inner = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, if vers > 0.2 { p.accent.gamma_multiply(0.5 + vers * 0.5) } else { p.rand }))
        .corner_radius(CornerRadius::same(r))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            inhoud(ui)
        });
    if let Some(k) = randkleur {
        let rect = inner.response.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + 4.0, rect.bottom())),
            CornerRadius { nw: r, sw: r, ne: 0, se: 0 },
            k,
        );
    }
    inner.inner
}

/// Kies een leesbare tekstkleur (zwart of wit) op een gegeven achtergrond.
#[allow(dead_code)]
pub fn leesbaar_op(bg: Color32) -> Color32 {
    let l = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if l > 150.0 { Color32::from_rgb(0x12, 0x16, 0x1a) } else { Color32::WHITE }
}

/// Eén tijdelijke melding rechtsonder (toast).
#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u64,
    pub tekst: String,
    pub fout: bool,
    pub start: f64,
    pub eind: f64,
}

/// Toon gestapelde toasts rechtsonder (op mobiel boven de onderste navigatiebalk).
pub fn toon_toasts(ctx: &egui::Context, toasts: &mut Vec<Toast>) {
    let nu = ctx.input(|i| i.time);
    toasts.retain(|t| nu < t.eind);
    if toasts.is_empty() {
        return;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
    let p = Palet::van_ctx(ctx);
    let bottom_offset = if smal(ctx) { -76.0 } else { -16.0 };
    let mut sluit: Option<u64> = None;
    egui::Area::new(egui::Id::unique("skirmtak-toasts"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, bottom_offset))
        .show(ctx, |ui| {
            ui.set_max_width((ctx.content_rect().width() - 32.0).clamp(200.0, 360.0));
            for t in toasts.iter().rev().take(4) {
                let k = if t.fout { p.rood } else { p.groen };
                let bg = if t.fout { p.rood_bg } else { p.vlak };
                let rest = ((t.eind - nu) / (t.eind - t.start).max(0.1)).clamp(0.0, 1.0) as f32;
                let frame = egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, k.gamma_multiply(0.6)))
                    .corner_radius(CornerRadius::same(p.radius))
                    .inner_margin(Margin::symmetric(12, 8))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(if p.donker { 120 } else { 40 }),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            stip(ui, k, 4.0);
                            ui.add(egui::Label::new(RichText::new(&t.tekst).color(p.tekst)).wrap());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    sluit = Some(t.id);
                                }
                            });
                        });
                    });
                let r = frame.response.rect;
                let bar = egui::Rect::from_min_max(
                    egui::pos2(r.left() + 6.0, r.bottom() - 2.5),
                    egui::pos2(r.left() + 6.0 + (r.width() - 12.0) * rest, r.bottom() - 0.5),
                );
                ui.painter().rect_filled(bar, CornerRadius::same(1), k);
                ui.add_space(6.0);
            }
        });
    if let Some(id) = sluit {
        toasts.retain(|t| t.id != id);
    }
}

/// FastFrame schuifschakelaar (toggle switch) in plaats van een klassiek vinkje.
pub fn schakelaar(ui: &mut egui::Ui, aan: &mut bool, label: &str) -> egui::Response {
    if label.is_empty() {
        ui.add(fastframe_ui::Toggle::without_label(aan).small())
    } else {
        ui.add(fastframe_ui::Toggle::new(aan, label).small())
    }
}

/// FastFrame breadcrumb-pad voor diepere subpagina's; geeft de aangeklikte stap terug.
pub fn breadcrumb(ui: &mut egui::Ui, id_salt: impl std::hash::Hash + std::fmt::Debug + 'static, items: &[&str]) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let last = items.len() - 1;
    let mut bc = fastframe_ui::Breadcrumb::new().id_salt(id_salt);
    for (i, label) in items.iter().enumerate() {
        bc = bc.item(fastframe_ui::BreadcrumbItem::new(*label).clickable(i < last));
    }
    let res = bc.show(ui);
    ui.add_space(4.0);
    res.clicked
}

/// Consistente paginakop met Phosphor-icoon, titel, optionele subtekst en subtiele `i`-info-link naar de handleiding.
pub fn pagina_kop(ui: &mut egui::Ui, icoon: &str, titel: &str, sub: Option<&str>) {
    let p = Palet::van(ui);
    let ik = if kleur_iconen(ui.ctx()) { p.accent } else { p.zacht };
    ui.horizontal(|ui| {
        ui.label(RichText::new(icoon).size(22.0).color(ik));
        ui.heading(RichText::new(titel).strong().color(p.tekst));
        ui.add_space(4.0);
        if ui
            .add(egui::Button::new(RichText::new(egui_phosphor::regular::INFO).size(16.0).color(p.zacht)).frame(false))
            .on_hover_text("Open uitgebreide handleiding (skirmtak.com / beta-testgids)")
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/phendriksnl/skirmtak/blob/main/docs/nl/TESTGIDS-BETA.md"));
        }
    });
    if let Some(s) = sub {
        ui.label(RichText::new(s).small().color(p.zacht));
    }
    ui.add_space(4.0);
}

/// Compacte KPI-kaart voor dashboards en statusoverzichten.
pub fn kpi_kaart(ui: &mut egui::Ui, label: &str, waarde: &str, kleur: Color32, sub: Option<&str>) {
    let p = Palet::van(ui);
    egui::Frame::new()
        .fill(p.vlak)
        .stroke(Stroke::new(1.0, p.rand))
        .corner_radius(CornerRadius::same(p.radius.saturating_add(1)))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(105.0);
                ui.label(RichText::new(label).small().strong().color(p.zacht));
                ui.label(RichText::new(waarde).size(22.0).strong().color(kleur));
                if let Some(s) = sub {
                    ui.label(RichText::new(s).small().color(p.zacht));
                }
            });
        });
}

/// Rustige lege-staat kaart met icoon, korte titel en uitleg.
pub fn lege_staat(ui: &mut egui::Ui, icoon: &str, titel: &str, uitleg: &str) {
    let p = Palet::van(ui);
    kaartje(ui, None, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(icoon).size(28.0).color(p.zacht));
            ui.add_space(4.0);
            ui.label(RichText::new(titel).strong().color(p.tekst));
            ui.label(RichText::new(uitleg).small().color(p.zacht));
            ui.add_space(10.0);
        });
    });
}

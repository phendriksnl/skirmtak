//! Huisstijl, palet en kleine UI-bouwstenen voor de SkirmTAK-webapp.
//!
//! Kleuren volgen het ontwerp uit `docs/img/roadmap/ui-refresh.svg`: donker leisteen
//! met amber accent (`#f2a541`), plus een leesbaar licht thema als optie.

use egui::{Color32, CornerRadius, Margin, RichText, Stroke, Vec2};

/// Kleurenpalet voor het actieve thema.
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
    pub accent_tekst: Color32,
    pub groen: Color32,
    pub rood: Color32,
    pub rood_bg: Color32,
    pub blauw: Color32,
    pub geel: Color32,
}

impl Palet {
    pub fn donker() -> Self {
        Self {
            donker: true,
            achtergrond: Color32::from_rgb(0x12, 0x16, 0x1a),
            chrome: Color32::from_rgb(0x16, 0x1c, 0x21),
            vlak: Color32::from_rgb(0x1b, 0x22, 0x28),
            vlak2: Color32::from_rgb(0x23, 0x2c, 0x33),
            rand: Color32::from_rgb(0x2e, 0x3a, 0x42),
            tekst: Color32::from_rgb(0xe3, 0xe7, 0xea),
            zacht: Color32::from_rgb(0x9a, 0xa6, 0xae),
            accent: Color32::from_rgb(0xf2, 0xa5, 0x41),
            accent_bg: Color32::from_rgb(0x2b, 0x24, 0x18),
            accent_tekst: Color32::from_rgb(0x1a, 0x12, 0x05),
            groen: Color32::from_rgb(0x7f, 0xb0, 0x69),
            rood: Color32::from_rgb(0xe5, 0x53, 0x4b),
            rood_bg: Color32::from_rgb(0x3a, 0x1f, 0x1e),
            blauw: Color32::from_rgb(0x4a, 0xa3, 0xdf),
            geel: Color32::from_rgb(0xf0, 0xbe, 0x3c),
        }
    }

    pub fn licht() -> Self {
        Self {
            donker: false,
            achtergrond: Color32::from_rgb(0xf3, 0xf5, 0xf7),
            chrome: Color32::from_rgb(0xff, 0xff, 0xff),
            vlak: Color32::from_rgb(0xff, 0xff, 0xff),
            vlak2: Color32::from_rgb(0xea, 0xee, 0xf2),
            rand: Color32::from_rgb(0xd0, 0xd7, 0xde),
            tekst: Color32::from_rgb(0x1d, 0x26, 0x2c),
            zacht: Color32::from_rgb(0x5b, 0x67, 0x70),
            accent: Color32::from_rgb(0xc9, 0x7a, 0x12),
            accent_bg: Color32::from_rgb(0xfd, 0xf2, 0xe1),
            accent_tekst: Color32::WHITE,
            groen: Color32::from_rgb(0x3d, 0x7e, 0x2f),
            rood: Color32::from_rgb(0xc9, 0x3c, 0x37),
            rood_bg: Color32::from_rgb(0xfc, 0xe8, 0xe7),
            blauw: Color32::from_rgb(0x21, 0x71, 0xb5),
            geel: Color32::from_rgb(0x9a, 0x67, 0x00),
        }
    }

    pub fn van(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode { Self::donker() } else { Self::licht() }
    }

    pub fn van_ctx(ctx: &egui::Context) -> Self {
        if ctx.global_style().visuals.dark_mode { Self::donker() } else { Self::licht() }
    }
}

/// Zet beide thema's (donker en licht) en Phosphor-iconen eenmalig netjes in egui.
pub fn pas_toe(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        let p = if style.visuals.dark_mode { Palet::donker() } else { Palet::licht() };
        let v = &mut style.visuals;
        v.panel_fill = p.achtergrond;
        v.window_fill = p.vlak;
        v.faint_bg_color = p.vlak2;
        v.extreme_bg_color = if p.donker { Color32::from_rgb(0x0d, 0x11, 0x14) } else { Color32::from_rgb(0xf8, 0xfa, 0xfc) };
        v.window_stroke = Stroke::new(1.0, p.rand);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.popup_shadow = egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(if p.donker { 110 } else { 40 }),
        };
        v.window_shadow = v.popup_shadow;
        v.override_text_color = Some(p.tekst);
        v.hyperlink_color = p.accent;
        v.warn_fg_color = p.geel;
        v.error_fg_color = p.rood;
        v.selection.bg_fill = p.accent_bg;
        v.selection.stroke = Stroke::new(1.0, p.accent);

        v.widgets.noninteractive.bg_fill = p.vlak;
        v.widgets.noninteractive.weak_bg_fill = p.vlak;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.rand);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.tekst);
        v.widgets.noninteractive.corner_radius = CornerRadius::same(6);

        v.widgets.inactive.bg_fill = p.vlak2;
        v.widgets.inactive.weak_bg_fill = p.vlak2;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.rand);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.tekst);
        v.widgets.inactive.corner_radius = CornerRadius::same(6);

        v.widgets.hovered.bg_fill = if p.donker { Color32::from_rgb(0x2c, 0x37, 0x40) } else { Color32::from_rgb(0xdf, 0xe5, 0xeb) };
        v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.tekst);
        v.widgets.hovered.corner_radius = CornerRadius::same(6);

        v.widgets.active.bg_fill = p.accent_bg;
        v.widgets.active.weak_bg_fill = p.accent_bg;
        v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
        // egui gebruikt `widgets.active.fg_stroke.color` voor `ui.strong()` / `strong_text_color()`.
        v.widgets.active.fg_stroke = Stroke::new(1.5, p.tekst);
        v.widgets.active.corner_radius = CornerRadius::same(6);

        v.widgets.open.bg_fill = p.vlak2;
        v.widgets.open.weak_bg_fill = p.vlak2;
        v.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.open.fg_stroke = Stroke::new(1.0, p.tekst);
        v.widgets.open.corner_radius = CornerRadius::same(6);

        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.window_margin = Margin::same(14);
        style.spacing.interact_size.y = 26.0;
    });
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
    let inner = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, if vers > 0.2 { p.accent.gamma_multiply(0.5 + vers * 0.5) } else { p.rand }))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            inhoud(ui)
        });
    if let Some(k) = randkleur {
        let r = inner.response.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_max(r.left_top(), egui::pos2(r.left() + 4.0, r.bottom())),
            CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 },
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

/// Toon gestapelde toasts rechtsonder zonder de layout te laten verspringen.
pub fn toon_toasts(ctx: &egui::Context, toasts: &mut Vec<Toast>) {
    let nu = ctx.input(|i| i.time);
    toasts.retain(|t| nu < t.eind);
    if toasts.is_empty() {
        return;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
    let p = Palet::van_ctx(ctx);
    let mut sluit: Option<u64> = None;
    egui::Area::new(egui::Id::unique("skirmtak-toasts"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
        .show(ctx, |ui| {
            ui.set_max_width(360.0);
            for t in toasts.iter().rev().take(4) {
                let k = if t.fout { p.rood } else { p.groen };
                let bg = if t.fout { p.rood_bg } else { p.vlak };
                let rest = ((t.eind - nu) / (t.eind - t.start).max(0.1)).clamp(0.0, 1.0) as f32;
                let frame = egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, k.gamma_multiply(0.6)))
                    .corner_radius(CornerRadius::same(8))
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

/// Consistente paginakop met Phosphor-icoon, titel, optionele subtekst en subtiele `i`-info-link naar de handleiding.
pub fn pagina_kop(ui: &mut egui::Ui, icoon: &str, titel: &str, sub: Option<&str>) {
    let p = Palet::van(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new(icoon).size(22.0).color(p.accent));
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
        .corner_radius(CornerRadius::same(9))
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

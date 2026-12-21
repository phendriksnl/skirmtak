//! QR-code tekenen met egui (voor ATAK quick connect en iTAK).

use egui::{Color32, Rect, Sense, Vec2};
use crate::i18n::t;

pub fn show(ui: &mut egui::Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        ui.label(t("QR-code te lang"));
        return;
    };
    let w = code.width();
    let colors = code.to_colors();
    let quiet = 2;
    let n = w + 2 * quiet;
    let cell = (size / n as f32).floor().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(cell * n as f32), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::WHITE);
    for y in 0..w {
        for x in 0..w {
            if colors[y * w + x] == qrcode::Color::Dark {
                let min = rect.min + Vec2::new((x + quiet) as f32 * cell, (y + quiet) as f32 * cell);
                p.rect_filled(Rect::from_min_size(min, Vec2::splat(cell)), 0.0, Color32::BLACK);
            }
        }
    }
}

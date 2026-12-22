//! Tab Flows: the built-in flow editor (EdgeLink, Node-RED compatible) at `/flows/`.
//!
//! Uses `egui_webview` (built on egui 0.38's `EmbeddedView`): on the web it places an `<iframe>`
//! *below* the egui canvas and punches a transparent hole for it, so modals, popups, tooltips
//! and the notification bell naturally paint right over the Flows editor.

use super::*;
use egui_webview::{WebViewInstance, WebViewSource};

impl App {
    pub(super) fn flows_tab(&mut self, ui: &mut egui::Ui) {
        if !self.me().is_some_and(|u| u.is_admin()) {
            ui.label(t("Flows zijn alleen voor beheerders (ze kunnen wachtwoorden bevatten)."));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Flows")).strong());
            ui.label(RichText::new(t("Koppel SkirmTAK aan alles: blokjes slepen, Deploy, en het draait in de server.")).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to(t("↗ in een nieuw tabblad"), format!("{}/flows/", web_basis()));
                ui.hyperlink_to(t("voorbeelden"), "https://github.com/phendriksnl/skirmtak/blob/main/docs/FLOWS.md");
            });
        });
        ui.add_space(4.0);

        if self.flows_view.is_none() {
            let src_url = match &self.v.token {
                Some(tok) => format!("{}/flows/?token={tok}", web_basis()),
                None => format!("{}/flows/", web_basis()),
            };
            match src_url.parse().ok().and_then(|u| {
                WebViewInstance::new(ui.ctx(), egui::Id::unique("skirmtak-flows"), &WebViewSource::Url(u), &self.embedded_views).ok()
            }) {
                Some(mut v) => {
                    // /flows/ is our own same-origin editor inside SkirmTAK (needs cookies + JS).
                    v.set_trust(egui_webview::PageTrust::Full);
                    self.flows_view = Some(v);
                }
                None => {
                    self.flows_fout = Some(src_url);
                }
            }
        }

        if let Some(view) = &mut self.flows_view {
            view.ui(ui, ui.available_size());
        } else {
            let url = self.flows_fout.as_deref().unwrap_or("/flows/");
            ui.hyperlink_to(t("↗ in een nieuw tabblad"), url);
        }
    }
}

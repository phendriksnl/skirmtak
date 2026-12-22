//! Tab Flows: the built-in flow editor (EdgeLink, Node-RED compatible) at `/flows/`.
//!
//! In the browser the editor is an `<iframe>` laid over the central panel; egui reserves the space and moves the
//! iframe to it every frame. The iframe is hidden on other tabs and while an egui window is open (it would cover it).

use super::*;

impl App {
    pub(super) fn flows_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        if !self.me().is_some_and(|u| u.is_admin()) {
            ui.label(t("Flows zijn alleen voor beheerders (ze kunnen wachtwoorden bevatten)."));
            return;
        }
        let ctx = ui.ctx().clone();
        fastframe_ui::Toolbar::new()
            .id_salt("flows-toolbar")
            .size(fastframe_ui::Size::Small)
            .bordered(true)
            .show(ui, |bar| {
                bar.add(egui::Label::new(RichText::new(t("Flows")).strong().color(p.tekst)));
                bar.separator();
                bar.add(egui::Label::new(RichText::new(t("Koppel SkirmTAK aan alles: blokjes slepen, Deploy, en het draait in de server.")).small().color(p.zacht)));
                bar.right(|bar| {
                    if bar.button(fastframe_ui::Button::ghost("⟳").small()).on_hover_text(t("Verversen")).clicked() {
                        #[cfg(target_arch = "wasm32")]
                        if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("skirmtak-flows")) {
                            let src = match &self.net.token {
                                Some(tok) => format!("/flows/?token={tok}"),
                                None => "/flows/".into(),
                            };
                            let _ = el.set_attribute("src", &src);
                        }
                    }
                    if bar.button(fastframe_ui::Button::new(t("voorbeelden")).small()).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab("https://github.com/phendriksnl/skirmtak/blob/main/docs/FLOWS.md"));
                    }
                    if bar.button(fastframe_ui::Button::primary(t("↗ in een nieuw tabblad")).small()).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(format!("{}/flows/", web_basis())));
                    }
                });
            });
        ui.add_space(4.0);
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, egui::Sense::hover());
        self.flows_vak = Some(rect);
        #[cfg(not(target_arch = "wasm32"))]
        ui.put(rect, egui::Label::new(format!("{}/flows/", web_basis())));
    }

    /// After the frame: put the iframe on the reserved spot, or hide it.
    pub(super) fn flows_iframe(&mut self, ctx: &egui::Context, venster_open: bool) {
        let p = crate::stijl::Palet::van_ctx(ctx);
        let vak = self.flows_vak.take().filter(|_| !venster_open && !self.cmd_open);
        #[cfg(target_arch = "wasm32")]
        {
            let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
            let el = match doc.get_element_by_id("skirmtak-flows") {
                Some(el) => el,
                None => {
                    let Some(r) = vak else { return };
                    let Ok(el) = doc.create_element("iframe") else { return };
                    let _ = el.set_attribute("id", "skirmtak-flows");
                    let _ = el.set_attribute("title", "Flows");
                    // the session token once in the URL; the server turns it into a cookie for /flows
                    let src = match self.net.token.as_ref().or(self.v.token.as_ref()) {
                        Some(t) => format!("/flows/?token={t}"),
                        None => "/flows/".into(),
                    };
                    let _ = el.set_attribute("src", &src);
                    let Some(body) = doc.body() else { return };
                    let _ = body.append_child(&el);
                    let _ = r;
                    el
                }
            };
            let bg = format!("#{:02x}{:02x}{:02x}", p.achtergrond.r(), p.achtergrond.g(), p.achtergrond.b());
            let stijl = match vak {
                Some(r) => {
                    let z = ctx.zoom_factor();
                    format!(
                        "position:fixed;border:0;z-index:10;background:{bg};left:{}px;top:{}px;width:{}px;height:{}px;",
                        r.left() * z,
                        r.top() * z,
                        r.width() * z,
                        r.height() * z
                    )
                }
                None => "display:none;".into(),
            };
            if el.get_attribute("style").as_deref() != Some(stijl.as_str()) {
                let _ = el.set_attribute("style", &stijl);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (ctx, vak, p);
    }
}

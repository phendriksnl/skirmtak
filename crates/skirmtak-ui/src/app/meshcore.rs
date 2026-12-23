use super::*;

impl App {
    pub(super) fn meshcore_refresh(&mut self, ui: &egui::Ui) {
        if !self.me().is_some_and(User::is_admin) {
            self.meshcore.clear();
            return;
        }
        let now = ui.input(|i| i.time);
        if now >= self.meshcore_next {
            self.meshcore_next = now + 5.0;
            self.meshcore_request += 1;
            let seq = self.meshcore_request;
            self.net.get("/api/meshcore", move |r| Msg::MeshCore(seq, r));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
    }

    pub(super) fn meshcore_panel(&mut self, ui: &mut egui::Ui) {
        if !self.me().is_some_and(User::is_admin) {
            return;
        }
        let p = crate::stijl::Palet::van(ui);
        let now = chrono::Utc::now().timestamp();
        let mut focus = None;
        if self.meshcore_error {
            ui.colored_label(p.rood, t("MeshCore-status niet beschikbaar"));
        } else if self.meshcore.is_empty() {
            if self.me().is_some_and(User::is_server_admin) && ui.small_button(t("MeshCore Open TAK instellen")).clicked() {
                self.inst_tab = 4;
                self.v.tab = Tab::Instellingen;
                self.ververs(Tab::Instellingen);
            }
        } else {
            ui.strong("MeshCore Open TAK · β");
            egui::ScrollArea::vertical().id_salt("meshcore-list").max_height(ui.available_height() * 0.4).show(ui, |ui| {
                for g in &self.meshcore {
                    let color = if g.connected { p.groen } else { p.zacht };
                    crate::stijl::kaartje(ui, Some(color), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            crate::stijl::stip(ui, color, 4.5);
                            ui.strong(format!("{} · {}", g.gateway.event, g.gateway.group));
                            ui.label(&g.gateway.username);
                            ui.colored_label(color, if g.connected { t("VERBONDEN") } else { t("OFFLINE") });
                        });
                        ui.small(tf("{} verwerkt · {} dubbel of ouder · {} geweigerd", &[
                            &g.accepted.to_string(), &g.duplicates.to_string(), &g.rejected.to_string(),
                        ]));
                        for pos in g.positions.iter().filter(|v| v.stale > now) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(&pos.callsign);
                                ui.weak(tf("{} s geleden ontvangen", &[&(now - pos.received).max(0).to_string()]));
                                if let Some(battery) = pos.battery {
                                    ui.label(format!("{battery}%"));
                                }
                                if ui.small_button(t("Toon op kaart")).clicked() {
                                    focus = Some((pos.lat, pos.lon));
                                }
                            });
                        }
                    });
                }
            });
        }
        if let Some((lat, lon)) = focus {
            self.volg = None;
            self.terug = None;
            self.kaart.center_at(kaart::positie(lat, lon));
            let _ = self.kaart.set_zoom(16.0);
            self.v.tab = Tab::Kaart;
        }
        ui.separator();
    }
}

pub(super) fn settings(ui: &mut egui::Ui, gateways: &mut Vec<MeshCoreGateway>) {
    egui::CollapsingHeader::new("MeshCore Open TAK · β").default_open(true).show(ui, |ui| {
        ui.label(t("Alleen posities via TAK/TLS. Gebruik per privékanaal een apart user-account met precies één groep. Zet GeoChat en terugsturen in de app uit."));
        ui.small(t("Gebruik 1–48 letters, cijfers, - of _. Opslaan en daarna herstarten."));
        gateways.retain_mut(|gateway| {
            let mut keep = true;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                for (title, value) in [
                    (t("Account"), &mut gateway.username),
                    (t("Groep"), &mut gateway.group),
                    (t("Evenement"), &mut gateway.event),
                ] {
                    ui.label(title);
                    ui.text_edit_singleline(value);
                }
                keep = !ui.small_button(t("Verwijderen")).clicked();
            });
            keep
        });
        if ui.button(t("MeshCore-gateway toevoegen")).clicked() {
            gateways.push(MeshCoreGateway { username: String::new(), group: String::new(), event: String::new() });
        }
    });
}

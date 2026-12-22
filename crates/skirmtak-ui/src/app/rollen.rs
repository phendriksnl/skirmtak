//! Subtab *Instellingen → Rollen & rechten*: rechtenmatrix per rol
//! (`server_admin`, `admin`, `marshal`, `team_lead`, `user`, `kijker`).

use super::*;

const RECHTEN: &[(&str, &str)] = &[
    ("zie_alles", "Alle teams zien (*)"),
    ("omroep", "Omroep / ENDEX"),
    ("aanvragen", "Aanvragen behandelen"),
    ("spelers", "Spelers & certs beheren"),
    ("mumble_admin", "Mumble admin"),
    ("flows_scripts", "Flows & Rhai"),
    ("veld_koppelen", "Veldserver koppelen"),
    ("server_beheer", "Serverbeheer (TLS/updates/API)"),
];

impl App {
    pub(super) fn rollen_instellingen(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        if self.rollen_data.is_empty() && !self.rollen_geladen {
            self.rollen_geladen = true;
            self.net.get("/api/rollen", Msg::Rollen);
        }
        crate::stijl::pagina_kop(
            ui,
            egui_phosphor::regular::SHIELD_CHECK,
            t("Rollen & rechten"),
            Some(t("Scheid dagelijkse speeldag-admins (admin) van serverbeheer/onderhoud (server_admin). Serverbeheerder behoudt altijd volledige toegang.")),
        );
        ui.add_space(4.0);
        let mut opslaan: Option<(String, serde_json::Value)> = None;
        for row in &mut self.rollen_data {
            let rol = row["rol"].as_str().unwrap_or("?").to_string();
            let label = row["label"].as_str().unwrap_or(&rol).to_string();
            let locked = rol == "server_admin";
            let accent = match rol.as_str() {
                "server_admin" => Some(p.accent),
                "admin" => Some(p.blauw),
                "marshal" => Some(p.groen),
                "team_lead" => Some(p.geel),
                _ => None,
            };
            crate::stijl::kaartje(ui, accent, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&label).strong().color(p.tekst));
                    crate::stijl::rol_badge(ui, &rol);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !locked
                            && ui.small_button(format!("{} {}", egui_phosphor::regular::FLOPPY_DISK, t("Opslaan"))).clicked()
                        {
                            opslaan = Some((rol.clone(), row.clone()));
                        }
                    });
                });
                ui.add_space(4.0);
                let mut gekozen: Vec<String> = RECHTEN
                    .iter()
                    .filter(|(key, _)| locked || row[*key].as_bool().unwrap_or(false))
                    .map(|(key, _)| (*key).to_string())
                    .collect();
                let resp = ui.add(
                    fastframe_ui::Combobox::multiple(("rol-rechten", rol.as_str()), &mut gekozen)
                        .items(RECHTEN.iter().map(|(key, lbl)| ((*key).to_string(), t(lbl))))
                        .placeholder(t("Kies rechten…"))
                        .width((ui.available_width() - 8.0).clamp(220.0, 680.0))
                        .size(fastframe_ui::Size::Small)
                        .disabled(locked)
                        .cleanable(!locked),
                );
                if !locked && resp.changed() {
                    for (key, _) in RECHTEN {
                        row[*key] = serde_json::json!(gekozen.iter().any(|g| g == key));
                    }
                }
            });
            ui.add_space(6.0);
        }
        if let Some((rol, payload)) = opslaan {
            self.net.put(&format!("/api/rollen/{rol}"), payload, Msg::RollenOpgeslagen);
        }
    }
}

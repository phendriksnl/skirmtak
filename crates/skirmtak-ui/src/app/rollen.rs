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
                    crate::stijl::badge(ui, &rol, p.zacht, p.vlak2);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !locked
                            && ui.small_button(format!("{} {}", egui_phosphor::regular::FLOPPY_DISK, t("Opslaan"))).clicked()
                        {
                            opslaan = Some((rol.clone(), row.clone()));
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (key, lbl) in RECHTEN {
                        let mut val = if locked { true } else { row[*key].as_bool().unwrap_or(false) };
                        if ui.add_enabled(!locked, egui::Checkbox::new(&mut val, t(lbl))).changed() {
                            row[*key] = serde_json::json!(val);
                        }
                    }
                });
            });
            ui.add_space(6.0);
        }
        if let Some((rol, payload)) = opslaan {
            self.net.put(&format!("/api/rollen/{rol}"), payload, Msg::RollenOpgeslagen);
        }
    }
}

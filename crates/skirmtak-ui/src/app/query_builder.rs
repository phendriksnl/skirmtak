//! Live Query-Builder (puur Rust, `MIT OR Apache-2.0`): filtert live spelers realtime
//! én genereert meteen een kopieerbare **SurrealQL** (`SELECT` / `LIVE SELECT`) query voor
//! `experiments/surrealdb-poc/` of een externe SurrealDB-instantie.

use super::*;

#[derive(Default, Clone)]
pub struct QueryBuilder {
    pub open: bool,
    pub live: bool,
    pub team: String,
    pub rol: String,
    pub alleen_sos: bool,
    pub zoek: String,
}

impl QueryBuilder {
    /// Genereer een leesbare SurrealQL-query op basis van de gekozen filters.
    pub fn surrealql(&self) -> String {
        let mut where_parts: Vec<String> = vec![];
        if !self.team.is_empty() {
            where_parts.push(format!("team = '{}'", self.team.replace('\'', "")));
        }
        if !self.rol.is_empty() {
            where_parts.push(format!("role = '{}'", self.rol.replace('\'', "")));
        }
        if self.alleen_sos {
            where_parts.push("emergency != NONE".into());
        }
        let q = self.zoek.trim();
        if !q.is_empty() {
            where_parts.push(format!("string::lowercase(callsign) CONTAINS '{}'", q.to_lowercase().replace('\'', "")));
        }
        let prefix = if self.live { "LIVE SELECT * FROM position" } else { "SELECT callsign, team, role, lat, lon FROM position" };
        if where_parts.is_empty() {
            format!("{prefix};")
        } else {
            format!("{prefix} WHERE {};", where_parts.join(" AND "))
        }
    }
}

impl App {
    pub(super) fn query_builder_modal(&mut self, ctx: &egui::Context) {
        if !self.qb.open {
            return;
        }
        let p = crate::stijl::Palet::van_ctx(ctx);
        let mut sluit = false;
        let mut spring: Option<(f64, f64)> = None;
        let mut teams: Vec<String> = self
            .units
            .values()
            .filter_map(|c| c.team.clone())
            .filter(|t| !t.is_empty())
            .collect();
        teams.sort();
        teams.dedup();
        let mut rollen: Vec<String> = self
            .units
            .values()
            .filter_map(|c| c.role.clone())
            .filter(|r| !r.is_empty())
            .collect();
        rollen.sort();
        rollen.dedup();

        let q = self.qb.zoek.trim().to_lowercase();
        let treffers: Vec<CotNotice> = self
            .units
            .values()
            .filter(|c| kaart::is_speler(c))
            .filter(|c| self.qb.team.is_empty() || c.team.as_deref() == Some(self.qb.team.as_str()))
            .filter(|c| self.qb.rol.is_empty() || c.role.as_deref() == Some(self.qb.rol.as_str()))
            .filter(|c| !self.qb.alleen_sos || c.emergency.as_ref().is_some_and(|e| !e.1))
            .filter(|c| q.is_empty() || c.callsign.as_deref().unwrap_or("").to_lowercase().contains(&q))
            .cloned()
            .collect();

        let sql = self.qb.surrealql();
        let mut open = true;
        let modal = fastframe_ui::Dialog::new("surreal-qb-modal")
            .title("Live Query-Builder (SurrealQL)")
            .description(t("Filter live spelers realtime en kopieer de gegenereerde SurrealQL-query voor experiments/surrealdb-poc/."))
            .width(640.0)
            .centered()
            .overlay_closable(true)
            .show(ctx, &mut open, |ui| {
            ui.horizontal_wrapped(|ui| {
                crate::stijl::schakelaar(ui, &mut self.qb.live, "LIVE SELECT");
                crate::stijl::schakelaar(ui, &mut self.qb.alleen_sos, t("Alleen SOS"));
                egui::ComboBox::from_id_salt("qb-team")
                    .selected_text(if self.qb.team.is_empty() { t("Alle teams") } else { self.qb.team.as_str() })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.qb.team, String::new(), t("Alle teams"));
                        for tm in &teams {
                            ui.selectable_value(&mut self.qb.team, tm.clone(), tm);
                        }
                    });
                egui::ComboBox::from_id_salt("qb-rol")
                    .selected_text(if self.qb.rol.is_empty() { t("Alle rollen") } else { self.qb.rol.as_str() })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.qb.rol, String::new(), t("Alle rollen"));
                        for rl in &rollen {
                            ui.selectable_value(&mut self.qb.rol, rl.clone(), rl);
                        }
                    });
                ui.add(egui::TextEdit::singleline(&mut self.qb.zoek).desired_width(140.0).hint_text(t("Callsign…")));
            });
            ui.add_space(6.0);
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SurrealQL").small().strong().color(p.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(fastframe_ui::Button::ghost(format!("{} {}", egui_phosphor::regular::COPY, t("Kopiëren"))).small()).clicked() {
                            ui.ctx().copy_text(sql.clone());
                            self.melden(t("SurrealQL gekopieerd"), false, ui.ctx());
                        }
                    });
                });
                let mut sql_buf = sql.clone();
                fastframe_ui_editor::CodeEditor::new(&mut sql_buf)
                    .id_salt("qb-surrealql")
                    .language(fastframe_ui_editor::Language::Rust)
                    .readonly(true)
                    .line_numbers(false)
                    .rows(sql.lines().count().clamp(2, 6))
                    .max_height(140.0)
                    .show(ui);
            });
            ui.add_space(6.0);
            ui.strong(format!("Live resultaten ({})", treffers.len()));
            egui::ScrollArea::vertical().id_salt("qb-res").max_height(220.0).show(ui, |ui| {
                if treffers.is_empty() {
                    ui.label(RichText::new(t("Geen spelers komen overeen met dit filter.")).color(p.zacht));
                } else {
                    for c in &treffers {
                        let k = c.team.as_deref().map(kaart::team_kleur).unwrap_or(p.zacht);
                        ui.horizontal(|ui| {
                            crate::stijl::stip(ui, k, 4.0);
                            ui.label(RichText::new(c.callsign.as_deref().unwrap_or(&c.uid)).strong());
                            if let Some(rl) = c.role.as_deref().filter(|r| !r.is_empty()) {
                                crate::stijl::rol_badge(ui, rl);
                            }
                            if c.emergency.as_ref().is_some_and(|e| !e.1) {
                                crate::stijl::badge(ui, "SOS", Color32::WHITE, p.rood);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if (c.lat != 0.0 || c.lon != 0.0)
                                    && ui.small_button(format!("{} Kaart", egui_phosphor::regular::MAP_PIN)).clicked()
                                {
                                    spring = Some((c.lat, c.lon));
                                }
                            });
                        });
                    }
                }
            });
            ui.add_space(8.0);
            if ui.button(t("Sluiten")).clicked() {
                sluit = true;
            }
        });
        if let Some((la, lo)) = spring {
            self.kaart.center_at(kaart::positie(la, lo));
            let _ = self.kaart.set_zoom(17.5);
            self.v.tab = Tab::Kaart;
            self.qb.open = false;
        } else if sluit || modal.closed || !open {
            self.qb.open = false;
        }
    }
}

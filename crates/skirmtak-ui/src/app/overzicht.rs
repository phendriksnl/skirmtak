//! Tab Overzicht: live dashboardkaartjes en snelle sprongen (volgens `docs/img/roadmap/ui-refresh.svg`).

use super::*;

impl App {
    pub(super) fn overzicht_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("overzicht-scroll").show(ui, |ui| self.veld_overzicht(ui));
    }

    fn veld_overzicht(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let smal = crate::stijl::smal(ui.ctx());
        let mut spring: Option<Tab> = None;

        let mut locatie = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading(RichText::new(t("Overzicht")).color(p.tekst));
            if let Some((veld, info)) = &self.weer {
                ui.label(RichText::new(format!("{}  {info}", egui_phosphor::regular::CLOUD_SUN)).small().color(p.zacht))
                    .on_hover_text(veld);
            }
            ui.menu_button(t("Meer"), |ui| {
                if ui.button("⟳").on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Overzicht);
                }
                if ui.button(t("📺 Wallboard")).on_hover_text(t("Schermvullende tv-weergave voor de commandopost")).clicked() {
                    self.wallboard = true;
                }
                if !self.v.basis_modus
                    && ui.button(format!("{} Builder", egui_phosphor::regular::SQUARES_FOUR)).on_hover_text(t("Visuele 16:9 Wallboard-builder (slepen en schalen)")).clicked()
                {
                    self.wb_builder.open = true;
                }
                if ui.button(format!("{} Query", egui_phosphor::regular::MAGNIFYING_GLASS)).on_hover_text(t("Live Query-Builder met SurrealQL-export")).clicked() {
                    self.qb.open = true;
                }
                if ui.button(format!("{} Welkom", egui_phosphor::regular::WHATSAPP_LOGO)).on_hover_text(t("Open de /welkom onboarding-pagina (handig om in WhatsApp te pinnen)")).clicked() {
                    let url = format!("{}/welkom", self.net.basis);
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            });
        });
        ui.add_space(6.0);

        if !self.live_actueel() {
            crate::stijl::kaartje(ui, Some(p.geel), |ui| {
                ui.label(RichText::new(t("Verbinding herstellen · de getoonde stand kan verouderd zijn.")).color(p.geel).strong());
            });
        }
        let online = self.clients_live.len();
        let nu = now_rfc();
        let geldig = |c: &&CotNotice| c.stale.is_empty() || c.stale > nu;
        let spelers_live: Vec<_> = self.units.values().filter(geldig).filter(|c| kaart::is_speler(c)).collect();
        let mut per_team: BTreeMap<String, usize> = BTreeMap::new();
        for c in &spelers_live {
            let team = c.team.as_deref().filter(|s| !s.is_empty()).unwrap_or("–").to_string();
            *per_team.entry(team).or_default() += 1;
        }
        let mut actief_sos: Vec<_> = self.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).collect();
        actief_sos.sort_by_key(|c| &c.time);
        let mesh_nodes: usize = self.mesh.as_ref().map(|gs| gs.iter().map(|g| g.nodes.len()).sum()).unwrap_or(0);
        let mesh_gw = self.mesh.as_ref().map(|gs| gs.iter().filter(|g| g.connected).count()).unwrap_or(0);
        let pmr_open = self.pmr_act.values().find(|a| a.active).map(|a| a.channel);
        let mumble_n: usize = self.mumble.as_ref().map(|m| m.kanalen.iter().map(|k| k.gebruikers.iter().filter(|g| !g.bot).count()).sum()).unwrap_or(0);

        let kpi_online = |ui: &mut egui::Ui| {
            crate::stijl::kaartje(ui, Some(p.groen), |ui| {
                ui.label(RichText::new(t("VERBINDINGEN")).size(11.0).strong().color(p.zacht));
                ui.label(RichText::new(if self.live_actueel() { online.to_string() } else { "—".into() }).size(32.0).strong().color(p.tekst))
                    .on_hover_text(self.status.as_ref().map(|s| s.hostname.as_str()).unwrap_or("–"));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tf("Spelerposities: {}", &[&spelers_live.len()])).small().color(p.zacht));
                    for (team, n) in &per_team {
                        let k = kaart::team_kleur(team);
                        crate::stijl::badge(ui, &format!("{team} {n}"), crate::stijl::leesbaar_op(k), k);
                    }
                });
                if !spelers_live.is_empty() {
                    ui.add_space(4.0);
                    let mut group = fastframe_ui::AvatarGroup::new().small();
                    for s in spelers_live.iter().take(6) {
                        let naam = s.callsign.as_deref().unwrap_or(&s.uid);
                        group = group.child(fastframe_ui::Avatar::new().name(naam).small());
                    }
                    ui.add(group);
                }
            });
        };

        let kpi_sos = |ui: &mut egui::Ui| {
            let rand = if actief_sos.is_empty() { p.rand } else { p.rood };
            crate::stijl::kaartje(ui, Some(rand), |ui| {
                ui.label(RichText::new(t("NOODMELDINGEN")).size(11.0).strong().color(if actief_sos.is_empty() { p.zacht } else { p.rood }));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(actief_sos.len().to_string()).size(32.0).strong().color(if actief_sos.is_empty() { p.tekst } else { p.rood }));
                    if let Some(e) = actief_sos.first() {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(e.emergency.as_ref().unwrap().0.as_str()).strong().color(p.rood));
                            ui.label(RichText::new(e.callsign.as_deref().unwrap_or("?")).small().color(p.zacht));
                        });
                    }
                });
                ui.label(RichText::new(if actief_sos.is_empty() { t("Geen actieve noodmeldingen.") } else { t("Open Commandopost om te reageren.") }).small().color(p.zacht));
            });
        };

        let kpi_mesh = |ui: &mut egui::Ui| {
            crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                ui.label(RichText::new("MESH (LORA)").size(11.0).strong().color(p.zacht));
                ui.label(RichText::new(mesh_nodes.to_string()).size(32.0).strong().color(p.tekst));
                ui.label(RichText::new(tf("{} gateways verbonden", &[&mesh_gw])).small().color(p.zacht));
            });
        };

        let kpi_radio = |ui: &mut egui::Ui| {
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.label(RichText::new(t("PMR446 · SPRAAK")).size(11.0).strong().color(p.zacht));
                let titel = match pmr_open {
                    Some(ch) => format!("CH{ch}"),
                    None => t("stil").to_string(),
                };
                ui.label(RichText::new(titel).size(32.0).strong().color(if pmr_open.is_some() { p.accent } else { p.tekst }));
                ui.label(RichText::new(tf("Mumble: {} gebruikers", &[&mumble_n])).small().color(p.zacht));
            });
        };

        if !smal {
            ui.columns(4, |cols| {
                kpi_online(&mut cols[0]);
                kpi_sos(&mut cols[1]);
                kpi_mesh(&mut cols[2]);
                kpi_radio(&mut cols[3]);
            });
        }

        ui.add_space(14.0);

        let recente_chat = |app: &App, ui: &mut egui::Ui, spring: &mut Option<Tab>| {
            ui.horizontal(|ui| {
                ui.heading(RichText::new(t("Recente berichten")).color(p.tekst));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(t("Commandopost →")).clicked() {
                        *spring = Some(Tab::Commandopost);
                    }
                });
            });
            ui.add_space(4.0);
            if app.chat.is_empty() {
                crate::stijl::kaartje(ui, None, |ui| {
                    ui.label(RichText::new(t("Nog geen berichten.")).color(p.zacht));
                });
            } else {
                for c in app.chat.iter().rev().take(6) {
                    let afzender = c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("?");
                    let rand = app.chat_randkleur(c, p);
                    crate::stijl::kaartje(ui, Some(rand), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(afzender).strong().color(p.tekst));
                            if c.private {
                                crate::stijl::badge(ui, t("privé"), p.geel, p.accent_bg);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(klok(&c.time)).small().monospace().color(p.zacht));
                            });
                        });
                        ui.add(egui::Label::new(RichText::new(&c.remarks).color(p.tekst)).wrap());
                    });
                    ui.add_space(4.0);
                }
            }
        };

        let snelle_acties = |ui: &mut egui::Ui, spring: &mut Option<Tab>| {
            ui.heading(RichText::new(t("Snelle acties")).color(p.tekst));
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tab in [Tab::Kaart, Tab::Commandopost, Tab::Team] {
                        if ui.button(format!("{}  {}", tab.icoon(), tab.label())).clicked() {
                            *spring = Some(tab);
                        }
                    }
                });
            });
            ui.add_space(10.0);
        };
        let live_actueel = self.live_actueel();
        let mut nood = |ui: &mut egui::Ui| {
            ui.heading(RichText::new(t("Actieve noodmeldingen")).color(p.tekst));
            ui.add_space(4.0);
            if actief_sos.is_empty() {
                crate::stijl::kaartje(ui, None, |ui| {
                    ui.label(RichText::new(t("Geen actieve noodmeldingen.")).color(p.zacht));
                });
            } else {
                for c in &actief_sos {
                    crate::stijl::kaartje(ui, Some(p.rood), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            crate::stijl::badge(ui, &c.emergency.as_ref().unwrap().0, p.rood, p.rood_bg);
                            ui.label(RichText::new(c.callsign.as_deref().unwrap_or("?")).strong().color(p.tekst));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(klok(&c.time)).small().monospace().color(p.zacht));
                            });
                        });
                        if !c.remarks.is_empty() {
                            ui.label(RichText::new(&c.remarks).color(p.zacht));
                        }
                        if !geldig(c) {
                            ui.colored_label(p.geel, t("Locatie verlopen · controleer via een andere route"));
                        }
                        if c.lat == 0.0 && c.lon == 0.0 { return; }
                        if ui.add_sized([150.0, 48.0], egui::Button::new(t("Bekijk kaart"))).clicked() {
                            locatie = Some((c.lat, c.lon));
                        }
                        if !geldig(c) || !live_actueel { return; }
                        // Live query: 3 dichtstbijzijnde spelers / hulpverleners
                        let mut nabij: Vec<(f64, f64, &CotNotice)> = spelers_live
                            .iter()
                            .copied()
                            .filter(|s| s.uid != c.uid && (s.lat != 0.0 || s.lon != 0.0))
                            .map(|s| {
                                let (m, r) = kaart::afstand_richting(c.lat, c.lon, s.lat, s.lon);
                                (m, r, s)
                            })
                            .collect();
                        nabij.sort_by(|a, b| a.0.total_cmp(&b.0));
                        if !nabij.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(t("Dichtstbij:")).small().strong().color(p.zacht));
                                for (m, r, s) in nabij.into_iter().take(3) {
                                    let cs = s.callsign.as_deref().unwrap_or("?");
                                    let k = s.team.as_deref().map(kaart::team_kleur).unwrap_or(p.accent);
                                    crate::stijl::badge(ui, &format!("{cs} · {m:.0} m ({r:.0}°)"), crate::stijl::leesbaar_op(k), k);
                                }
                            });
                        }
                    });
                    ui.add_space(4.0);
                }
            }
        };

        if smal {
            nood(ui);
            ui.add_space(12.0);
            kpi_online(ui);
            ui.collapsing(t("Radio & meer"), |ui| {
                kpi_mesh(ui);
                kpi_radio(ui);
            });
            snelle_acties(ui, &mut spring);
            recente_chat(self, ui, &mut spring);
        } else {
            let standaard = || {
                vec![
                    fastframe_ui::GridArea::new("chat").col(0).row(0).col_span(6).row_span(4).min_span(3, 2),
                    fastframe_ui::GridArea::new("sos").col(6).row(0).col_span(6).row_span(2).min_span(3, 2),
                    fastframe_ui::GridArea::new("acties").col(6).row(2).col_span(6).row_span(2).min_span(3, 1),
                ]
            };
            if self.v.overzicht_grid.is_empty() {
                self.v.overzicht_grid = standaard();
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Sleep blokken om de indeling aan te passen (wordt opgeslagen).")).small().color(p.zacht));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(fastframe_ui::Button::ghost(t("↺ Indeling resetten")).small()).clicked() {
                        self.v.overzicht_grid = standaard();
                    }
                });
            });
            ui.add_space(4.0);
            let mut areas = std::mem::take(&mut self.v.overzicht_grid);
            fastframe_ui::GridLayout::new("overzicht-grid", &mut areas)
                .columns(12)
                .row_height(88.0)
                .gap(egui::vec2(12.0, 12.0))
                .draggable(true)
                .resizable(true)
                .show(ui, |ui, area| {
                    egui::ScrollArea::vertical().id_salt(("ov-grid-scroll", area.id.as_str())).auto_shrink([false, false]).show(ui, |ui| {
                        match area.id.as_str() {
                            "chat" => recente_chat(self, ui, &mut spring),
                            "sos" => nood(ui),
                            "acties" => snelle_acties(ui, &mut spring),
                            _ => {}
                        }
                    });
                });
            self.v.overzicht_grid = areas;
        }
        ui.add_space(10.0);
        // ExCheck — gedeelde live checklist (safety, chrono, spawns, ENDEX)
        if !self.checklists.is_empty() || self.me().is_some_and(|u| !u.is_viewer()) {
            let totaal = self.checklists.len();
            let klaar_n = self.checklists.iter().filter(|i| i.klaar).count();
            let pct = if totaal == 0 { 0.0 } else { klaar_n as f32 / totaal as f32 * 100.0 };
            let kijker = self.me().is_some_and(|u| u.is_viewer());
            let mut toggle_id: Option<i64> = None;
            let mut del_id: Option<i64> = None;
            let mut voeg_toe = false;
            crate::stijl::kaartje(ui, Some(if klaar_n == totaal && totaal > 0 { p.groen } else { p.accent }), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} ExCheck Checklist", egui_phosphor::regular::CHECK_SQUARE)).strong().color(p.tekst));
                    crate::stijl::badge(ui, &format!("{klaar_n}/{totaal}"), crate::stijl::leesbaar_op(p.accent), p.accent);
                    ui.add(
                        fastframe_ui::Progress::new()
                            .style(&fastframe_ui::progress_styles::Linear)
                            .value(Some(pct))
                            .width(140.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(fastframe_ui::Button::ghost("⟳").small()).clicked() {
                            self.net.get("/api/checklists", Msg::Checklists);
                        }
                    });
                });
                ui.add_space(4.0);
                let kan_del = self.me().is_some_and(|u| u.is_admin() || u.role == "marshal");
                for item in &mut self.checklists {
                    ui.horizontal(|ui| {
                        let mut v = item.klaar;
                        if ui.add_enabled(!kijker, fastframe_ui::Toggle::new(&mut v, &item.tekst).small()).changed() {
                            item.klaar = v;
                            toggle_id = Some(item.id);
                        }
                        if !item.bijgewerkt_door.is_empty() {
                            ui.label(RichText::new(format!("· {}", item.bijgewerkt_door)).small().color(p.zacht));
                        }
                        if kan_del {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button(egui_phosphor::regular::TRASH).clicked() {
                                    del_id = Some(item.id);
                                }
                            });
                        }
                    });
                }
                if !kijker {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.checklist_nieuw).hint_text("Nieuw checklist-item…").desired_width(240.0));
                        if ui.add_enabled(!self.checklist_nieuw.trim().is_empty(), fastframe_ui::Button::primary("+ Toevoegen").small()).clicked() {
                            voeg_toe = true;
                        }
                    });
                }
            });
            if let Some(id) = toggle_id {
                self.actie("POST", &format!("/api/checklists/{id}/toggle"), None, "Checklist bijgewerkt", Some(Tab::Overzicht));
            }
            if let Some(id) = del_id {
                self.actie("DELETE", &format!("/api/checklists/{id}"), None, "Item verwijderd", Some(Tab::Overzicht));
            }
            if voeg_toe {
                let tekst = self.checklist_nieuw.trim().to_string();
                self.checklist_nieuw.clear();
                self.actie("POST", "/api/checklists", Some(serde_json::json!({ "tekst": tekst })), "Item toegevoegd", Some(Tab::Overzicht));
            }
        }
        if let Some((lat, lon)) = locatie {
            self.volg = None;
            self.terug = None;
            self.gecentreerd = true;
            self.kaart.center_at(kaart::positie(lat, lon));
            let _ = self.kaart.set_zoom(17.0);
            spring = Some(Tab::Kaart);
        }
        if let Some(tab) = spring {
            self.v.tab = tab;
            self.ververs(tab);
        }
    }
}

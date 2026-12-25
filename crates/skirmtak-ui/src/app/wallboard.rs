//! Wallboard-modus (F1): schermvullende tv-weergave & custom pagina-carrousel (geïnspireerd op vertoon, MIT).
//!
//! Dia's:
//! - `Live kaart & chat`: grote kaart + recente berichten in teamkleur
//! - `Stand & teams`: grote KPI-tegels (online, per team, SOS, radio, mesh, weer)
//! - `Custom`: vrij sjabloon met `{{online}}`, `{{blauw}}`, `{{rood}}`, `{{sos}}`, `{{tijd}}`,
//!   `{{pmr}}`, `{{mesh}}`, `{{weer}}` en `{{laatste_bericht}}`
//!
//! Bij een actieve SOS schakelt de carrousel direct naar de rode noodmelding-balk / SOS-modus.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum WbSoort {
    KaartChat,
    Stand,
    Tekst,
}

#[derive(Clone, Debug)]
pub(super) struct WbDia {
    pub titel: String,
    pub soort: WbSoort,
    pub tekst: String,
    pub seconden: f64,
}

#[derive(Clone, Debug)]
pub(super) struct WbProject {
    pub naam: String,
    pub schermen: Vec<String>,
    pub dias: Vec<WbDia>,
}

pub(super) struct WallboardUi {
    pub projecten: Vec<WbProject>,
    pub project_actief: usize,
    pub dias: Vec<WbDia>,
    pub actief: usize,
    pub auto_roteer: bool,
    pub laatste_wissel: f64,
    pub edit_open: bool,
}

impl Default for WallboardUi {
    fn default() -> Self {
        let standaard_dias = vec![
            WbDia {
                titel: "Live kaart & chat".into(),
                soort: WbSoort::KaartChat,
                tekst: String::new(),
                seconden: 15.0,
            },
            WbDia {
                titel: "Stand & teams".into(),
                soort: WbSoort::Stand,
                tekst: String::new(),
                seconden: 10.0,
            },
            WbDia {
                titel: "Briefing / regels".into(),
                soort: WbSoort::Tekst,
                tekst: "Welkom bij {{naam}}!\n\nOnline: {{online}} (Blauw {{blauw}} · Rood {{rood}})\nActieve SOS: {{sos}}\nRadio: {{pmr}} · Mesh: {{mesh}} nodes\n\nLaatste bericht:\n{{laatste_bericht}}\n\nWeer: {{weer}}".into(),
                seconden: 12.0,
            },
        ];
        let safety_dias = vec![
            WbDia {
                titel: "Veiligheid & regels".into(),
                soort: WbSoort::Tekst,
                tekst: "VEILIGHEID ({{naam}})\n\n1. Bril altijd ophouden in de safety-zone.\n2. Magazijn eruit + barrel-sock erop.\n3. Bij nood: RING THE BELL / 911 in ATAK.".into(),
                seconden: 15.0,
            },
            WbDia {
                titel: "Radio & kanalen".into(),
                soort: WbSoort::Tekst,
                tekst: "RADIO & COMMUNICATIE\n\nActief PMR-kanaal: {{pmr}}\nMesh-nodes: {{mesh}}\nWeer: {{weer}}".into(),
                seconden: 10.0,
            },
        ];
        Self {
            projecten: vec![
                WbProject {
                    naam: "Speeldag TV".into(),
                    schermen: vec!["Kantine-TV".into(), "Commandopost".into()],
                    dias: standaard_dias.clone(),
                },
                WbProject {
                    naam: "Safety-briefing".into(),
                    schermen: vec!["Briefing-scherm".into()],
                    dias: safety_dias,
                },
            ],
            project_actief: 0,
            dias: standaard_dias,
            actief: 0,
            auto_roteer: false,
            laatste_wissel: 0.0,
            edit_open: false,
        }
    }
}

fn vul_sjabloon(sjabloon: &str, vars: &[(&str, String)]) -> String {
    let mut out = sjabloon.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

impl App {
    pub(super) fn wallboard_scherm(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.wallboard = false;
            return;
        }
        let nu = ctx.input(|i| i.time);
        let p = crate::stijl::Palet::donker();
        let nu_tijd = chrono::Local::now().format("%H:%M:%S").to_string();
        let online = self.clients_live.len().max(self.status.as_ref().map(|s| s.clients).unwrap_or(0));
        let mut per_team: BTreeMap<String, usize> = BTreeMap::new();
        for c in self.units.values().filter(|c| kaart::is_speler(c)) {
            let team = c.team.as_deref().filter(|s| !s.is_empty()).unwrap_or("–").to_string();
            *per_team.entry(team).or_default() += 1;
        }
        let blauw = per_team.iter().filter(|(k, _)| k.eq_ignore_ascii_case("blue") || k.eq_ignore_ascii_case("blauw")).map(|(_, v)| *v).sum::<usize>();
        let rood = per_team.iter().filter(|(k, _)| k.eq_ignore_ascii_case("red") || k.eq_ignore_ascii_case("rood")).map(|(_, v)| *v).sum::<usize>();
        let actief_sos: Vec<_> = self.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).cloned().collect();
        let pmr_open = self.pmr_act.values().find(|a| a.active).map(|a| a.channel);
        let pmr_txt = match pmr_open {
            Some(ch) => format!("CH{ch}"),
            None => t("stil").to_string(),
        };
        let mesh_nodes: usize = self.mesh.as_ref().map(|gs| gs.iter().map(|g| g.nodes.len()).sum()).unwrap_or(0);
        let mumble_n: usize = self.mumble.as_ref().map(|m| m.kanalen.iter().map(|k| k.gebruikers.iter().filter(|g| !g.bot).count()).sum()).unwrap_or(0);
        let laatste_bericht = self
            .chat
            .last()
            .map(|c| format!("{}: {}", c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("?"), c.remarks))
            .unwrap_or_else(|| "–".into());
        let weer_txt = self.weer.as_ref().map(|(_, s)| s.clone()).unwrap_or_else(|| "–".into());
        let naam = self.naam();

        // Auto-rotatie wordt door `fastframe_ui::Carousel::autoplay` afgehandeld
        // (en pauzeert automatisch zodra er een actieve SOS-melding is).
        let _ = nu;

        // Bovenbalk: merknaam, teambadges, dia-knoppen, grote klok, sluitknop
        egui::Panel::top("wb-top")
            .frame(egui::Frame::new().fill(p.chrome).stroke(egui::Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::symmetric(16, 10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if naam == "SkirmTAK" {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new("SKIRM").size(24.0).strong().color(p.tekst));
                        ui.label(RichText::new("TAK").size(24.0).strong().color(p.accent));
                        ui.spacing_mut().item_spacing.x = 12.0;
                    } else {
                        ui.label(RichText::new(&naam).size(24.0).strong().color(p.accent));
                    }
                    ui.separator();
                    crate::stijl::stip(ui, if matches!(self.live, Live::Open(..)) { p.groen } else { p.zacht }, 5.0);
                    ui.label(RichText::new(tf("{} online", &[&online])).size(18.0).strong().color(p.tekst));
                    for (team, n) in &per_team {
                        let k = kaart::team_kleur(team);
                        crate::stijl::badge(ui, &format!("{team} {n}"), crate::stijl::leesbaar_op(k), k);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new(t("✕ Sluiten")).size(14.0)).clicked() {
                            self.wallboard = false;
                        }
                        if ui.selectable_label(self.wb.edit_open, egui_phosphor::regular::PENCIL_SIMPLE).on_hover_text(t("Dia's bewerken")).clicked() {
                            self.wb.edit_open = !self.wb.edit_open;
                        }
                        if ui.selectable_label(self.wb.auto_roteer, egui_phosphor::regular::ARROWS_CLOCKWISE).on_hover_text(t("Automatisch roteren")).clicked() {
                            self.wb.auto_roteer = !self.wb.auto_roteer;
                            self.wb.laatste_wissel = nu;
                        }
                        if ui.small_button("▶").clicked() && !self.wb.dias.is_empty() {
                            self.wb.actief = (self.wb.actief + 1) % self.wb.dias.len();
                            self.wb.laatste_wissel = nu;
                        }
                        if ui.small_button("◀").clicked() && !self.wb.dias.is_empty() {
                            self.wb.actief = (self.wb.actief + self.wb.dias.len() - 1) % self.wb.dias.len();
                            self.wb.laatste_wissel = nu;
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new(&nu_tijd).size(28.0).monospace().strong().color(p.accent));
                    });
                });
            });

        // Opvallende rode SOS-balk zodra er een noodmelding actief is
        if !actief_sos.is_empty() {
            egui::Panel::top("wb-sos")
                .frame(egui::Frame::new().fill(Color32::from_rgb(0x5a, 0x16, 0x16)).stroke(egui::Stroke::new(2.0, p.rood)).inner_margin(egui::Margin::symmetric(16, 8)))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("⚠  {} SOS:", actief_sos.len())).size(22.0).strong().color(Color32::WHITE));
                        for s in &actief_sos {
                            let soort = s.emergency.as_ref().map(|e| e.0.as_str()).unwrap_or("SOS");
                            let wie = s.callsign.as_deref().unwrap_or("?");
                            ui.label(RichText::new(format!("{soort} — {wie} ({})", klok(&s.time))).size(20.0).strong().color(Color32::from_rgb(0xff, 0xd4, 0xd2)));
                        }
                    });
                });
        }

        // Onderbalk: compacte radio/mesh-status + actieve dia
        let dia_idx = self.wb.actief.min(self.wb.dias.len().saturating_sub(1));
        let dia_titel = self.wb.dias.get(dia_idx).map(|d| d.titel.clone()).unwrap_or_default();
        egui::Panel::bottom("wb-bot")
            .frame(egui::Frame::new().fill(p.chrome).stroke(egui::Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::symmetric(16, 7)))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("PMR446: {pmr_txt}")).size(15.0).strong().color(if pmr_open.is_some() { p.accent } else { p.zacht }));
                    ui.separator();
                    ui.label(RichText::new(format!("Mesh (LoRa): {mesh_nodes} nodes")).size(15.0).color(p.zacht));
                    ui.separator();
                    ui.label(RichText::new(tf("Mumble: {} gebruikers", &[&mumble_n])).size(15.0).color(p.zacht));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} ({}/{}) · Esc", dia_titel, dia_idx + 1, self.wb.dias.len().max(1))).small().color(p.zacht));
                    });
                });
            });

        // Optioneel zijpaneel om custom pagina's / dia's te bewerken (vertoon-stijl).
        if self.wb.edit_open {
            egui::Panel::right("wb-edit")
                .exact_size(340.0)
                .frame(egui::Frame::new().fill(p.chrome).stroke(egui::Stroke::new(1.0, p.rand)).inner_margin(egui::Margin::same(12)))
                .show(ui, |ui| {
                    ui.heading(RichText::new("Wallboard-projecten").color(p.tekst));
                    ui.add_space(4.0);
                    // Projectkeuze + nieuw project (vertoon-stijl)
                    let mut wissel_proj: Option<usize> = None;
                    let proj_n = self.wb.projecten.len();
                    let cur_p = self.wb.project_actief.min(proj_n.saturating_sub(1));
                    let cur_naam = self.wb.projecten.get(cur_p).map(|pr| pr.naam.clone()).unwrap_or_else(|| "Project".into());
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("wb-project-select")
                            .selected_text(&cur_naam)
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                for (pi, pr) in self.wb.projecten.iter().enumerate() {
                                    if ui.selectable_label(pi == cur_p, &pr.naam).clicked() {
                                        wissel_proj = Some(pi);
                                    }
                                }
                            });
                        if ui.add(fastframe_ui::Button::primary("+ Project").small()).clicked() {
                            if let Some(p0) = self.wb.projecten.get_mut(cur_p) {
                                p0.dias = self.wb.dias.clone();
                            }
                            let nieuw_dias = vec![WbDia {
                                titel: "Nieuwe dia".into(),
                                soort: WbSoort::Tekst,
                                tekst: "Nieuw project ({{naam}})\n\nOnline: {{online}}".into(),
                                seconden: 10.0,
                            }];
                            self.wb.projecten.push(WbProject {
                                naam: format!("Project {}", self.wb.projecten.len() + 1),
                                schermen: vec!["Kantine-TV".into()],
                                dias: nieuw_dias.clone(),
                            });
                            self.wb.project_actief = self.wb.projecten.len() - 1;
                            self.wb.dias = nieuw_dias;
                            self.wb.actief = 0;
                        }
                    });
                    if let Some(pi) = wissel_proj {
                        if let Some(p0) = self.wb.projecten.get_mut(cur_p) {
                            p0.dias = self.wb.dias.clone();
                        }
                        self.wb.project_actief = pi;
                        if let Some(pn) = self.wb.projecten.get(pi) {
                            self.wb.dias = pn.dias.clone();
                        }
                        self.wb.actief = 0;
                    }
                    // Schermen koppelen met Combobox::multiple
                    if let Some(pr) = self.wb.projecten.get_mut(self.wb.project_actief) {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Projectnaam").small().color(p.zacht));
                        ui.add(egui::TextEdit::singleline(&mut pr.naam).desired_width(f32::INFINITY));
                        ui.add_space(4.0);
                        ui.label(RichText::new("Schermen").small().color(p.zacht));
                        let opties: Vec<String> = ["Kantine-TV", "Commandopost", "Briefing-scherm", "Scorebord"]
                            .into_iter()
                            .map(str::to_string)
                            .collect();
                        ui.add(
                            fastframe_ui::Combobox::multiple(("wb-schermen", self.wb.project_actief), &mut pr.schermen)
                                .items(opties.into_iter().map(|s| {
                                    let l = s.clone();
                                    (s, l)
                                }))
                                .create(|s| s.trim().to_string())
                                .placeholder("Kies scherm…")
                                .width((ui.available_width() - 4.0).max(160.0))
                                .size(fastframe_ui::Size::Small)
                                .cleanable(true),
                        );
                        if let Some(eerste) = pr.schermen.first() {
                            let kiosk_url = format!("{}/wallboard/{eerste}", self.net.basis);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui.add(fastframe_ui::Button::new(format!("{} Kiosk-URL kopiëren", egui_phosphor::regular::COPY)).small()).on_hover_text(&kiosk_url).clicked() {
                                    ui.ctx().copy_text(kiosk_url.clone());
                                    self.melden("Kiosk-URL gekopieerd", false, ui.ctx());
                                }
                                if ui.add(fastframe_ui::Button::ghost("↗").small()).on_hover_text(&kiosk_url).clicked() {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(kiosk_url));
                                }
                            });
                        }
                    }
                    ui.add_space(4.0);
                    if ui.add(fastframe_ui::Button::primary(format!("{} Opslaan naar server", egui_phosphor::regular::FLOPPY_DISK)).small()).clicked() {
                        let cur = self.wb.project_actief.min(self.wb.projecten.len().saturating_sub(1));
                        if let Some(p0) = self.wb.projecten.get_mut(cur) {
                            p0.dias = self.wb.dias.clone();
                        }
                        let payload: Vec<skirmtak_api::WallboardProject> = self
                            .wb
                            .projecten
                            .iter()
                            .map(|pr| skirmtak_api::WallboardProject {
                                naam: pr.naam.clone(),
                                schermen: pr.schermen.clone(),
                                dias: pr
                                    .dias
                                    .iter()
                                    .map(|d| skirmtak_api::WallboardDia {
                                        titel: d.titel.clone(),
                                        soort: match d.soort {
                                            WbSoort::KaartChat => skirmtak_api::WallboardSoort::KaartChat,
                                            WbSoort::Stand => skirmtak_api::WallboardSoort::Stand,
                                            WbSoort::Tekst => skirmtak_api::WallboardSoort::Tekst,
                                        },
                                        tekst: d.tekst.clone(),
                                        seconden: d.seconden,
                                    })
                                    .collect(),
                            })
                            .collect();
                        self.net.put("/api/wallboards", payload, |r: Res<serde_json::Value>| Msg::Done("Wallboard opgeslagen".into(), r, None));
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(RichText::new("Variabelen: {{naam}} {{online}} {{blauw}} {{rood}} {{sos}} {{tijd}} {{pmr}} {{mesh}} {{weer}} {{laatste_bericht}}").small().color(p.zacht));
                    ui.add_space(6.0);
                    let mut move_op: Option<(usize, usize)> = None;
                    let mut dup_idx: Option<usize> = None;
                    let mut del_idx: Option<usize> = None;
                    let dia_len = self.wb.dias.len();
                    egui::ScrollArea::vertical().id_salt("wb-ed-scroll").show(ui, |ui| {
                        for (i, d) in self.wb.dias.iter_mut().enumerate() {
                            let actief = i == self.wb.actief;
                            crate::stijl::kaartje(ui, Some(if actief { p.accent } else { p.rand }), |ui| {
                                ui.horizontal(|ui| {
                                    if ui.selectable_label(actief, format!("{}.", i + 1)).clicked() {
                                        self.wb.actief = i;
                                    }
                                    ui.add(egui::TextEdit::singleline(&mut d.titel).desired_width(120.0));
                                    ui.add(egui::DragValue::new(&mut d.seconden).range(3.0..=120.0).suffix(" s"));
                                });
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt(("wb-soort", i))
                                        .selected_text(match d.soort {
                                            WbSoort::KaartChat => "Kaart & chat",
                                            WbSoort::Stand => "Stand",
                                            WbSoort::Tekst => "Tekst",
                                        })
                                        .width(105.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut d.soort, WbSoort::KaartChat, "Kaart & chat");
                                            ui.selectable_value(&mut d.soort, WbSoort::Stand, "Stand");
                                            ui.selectable_value(&mut d.soort, WbSoort::Tekst, "Tekst");
                                        });
                                    if i > 0 && ui.small_button("▲").clicked() {
                                        move_op = Some((i, i - 1));
                                    }
                                    if i + 1 < dia_len && ui.small_button("▼").clicked() {
                                        move_op = Some((i, i + 1));
                                    }
                                    if ui.small_button(egui_phosphor::regular::COPY).on_hover_text("Dupliceren").clicked() {
                                        dup_idx = Some(i);
                                    }
                                    if dia_len > 1 && ui.small_button(egui_phosphor::regular::TRASH).on_hover_text("Verwijderen").clicked() {
                                        del_idx = Some(i);
                                    }
                                });
                                if d.soort == WbSoort::Tekst {
                                    ui.add_space(4.0);
                                    ui.add(egui::TextEdit::multiline(&mut d.tekst).desired_rows(4).desired_width(f32::INFINITY));
                                }
                            });
                            ui.add_space(4.0);
                        }
                        if let Some((a, b)) = move_op {
                            self.wb.dias.swap(a, b);
                            self.wb.actief = b;
                        }
                        if let Some(i) = dup_idx {
                            let kopie = self.wb.dias[i].clone();
                            self.wb.dias.insert(i + 1, kopie);
                            self.wb.actief = i + 1;
                        }
                        if let Some(i) = del_idx {
                            self.wb.dias.remove(i);
                            self.wb.actief = self.wb.actief.min(self.wb.dias.len().saturating_sub(1));
                        }
                        if ui.add(fastframe_ui::Button::primary(t("➕ Custom pagina")).small()).clicked() {
                            self.wb.dias.push(WbDia {
                                titel: format!("Pagina {}", self.wb.dias.len() + 1),
                                soort: WbSoort::Tekst,
                                tekst: "Custom bord\n\nOnline: {{online}}\nStand: Blauw {{blauw}} · Rood {{rood}}\nSOS: {{sos}}".into(),
                                seconden: 10.0,
                            });
                            self.wb.actief = self.wb.dias.len() - 1;
                        }
                    });
                });
        }

        // Actieve dia tekenen (SOS forceert altijd kaart & chat).
        let soort = if !actief_sos.is_empty() {
            WbSoort::KaartChat
        } else {
            self.wb.dias.get(dia_idx).map(|d| d.soort).unwrap_or(WbSoort::KaartChat)
        };

        let vars = [
            ("naam", naam.clone()),
            ("online", online.to_string()),
            ("blauw", blauw.to_string()),
            ("rood", rood.to_string()),
            ("sos", actief_sos.len().to_string()),
            ("tijd", nu_tijd.clone()),
            ("pmr", pmr_txt.clone()),
            ("mesh", mesh_nodes.to_string()),
            ("weer", weer_txt.clone()),
            ("laatste_bericht", laatste_bericht.clone()),
        ];

        let mut actief_idx = self.wb.actief.min(self.wb.dias.len().saturating_sub(1));
        let dia_count = self.wb.dias.len().max(1);
        let duur_s = self.wb.dias.get(actief_idx).map(|d| d.seconden.max(3.0)).unwrap_or(10.0);
        let auto_actief = self.wb.auto_roteer && actief_sos.is_empty() && dia_count > 1;
        let dias_snap = self.wb.dias.clone();

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.achtergrond).inner_margin(egui::Margin::same(14)))
            .show(ui, |ui| {
                let total_h = (ui.available_height() - 32.0).max(200.0);
                let mut car = fastframe_ui::Carousel::new(&mut actief_idx, dia_count)
                    .id_salt("wb-carousel")
                    .looping(true)
                    .indicators(fastframe_ui::CarouselIndicators::Dots)
                    .height(total_h)
                    .label("Wallboard");
                if auto_actief {
                    car = car.autoplay(std::time::Duration::from_secs_f64(duur_s));
                }
                car.show(ui, |ui, slide_idx| {
                    let slide = dias_snap.get(slide_idx);
                    let slide_soort = slide.map(|d| d.soort).unwrap_or(soort);
                    let slide_titel = slide.map(|d| d.titel.as_str()).unwrap_or(&dia_titel);
                    match slide_soort {
                WbSoort::KaartChat => {
                    let breedte = ui.available_width();
                    let links_w = (breedte * 0.56).max(320.0);
                    let rechts_w = (breedte - links_w - 14.0).max(260.0);
                    let h = ui.available_height();
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(links_w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                            let (mut klik, mut rechts, mut meet_klik) = (None, None, None);
                            let lagen = Lagen {
                                units: &self.units,
                                meshcore: &[],
                                sporen: &self.sporen,
                                velden: &self.velden,
                                objecten: &self.veld_objecten,
                                toon_velden: true,
                                toon_sporen: true,
                                toon_heatmap: false,
                                nu: now_rfc(),
                                tijd: ui.input(|i| i.time),
                                gekozen: None,
                                meten: None,
                                meet_klik: &mut meet_klik,
                                klik: &mut klik,
                                rechts: &mut rechts,
                                extra: Default::default(),
                            };
                            let midden = kaart::positie(52.52905, 5.52870);
                            ui.add(Map::new(Some(&mut self.luchtfoto), &mut self.kaart, midden).with_plugin(lagen));
                        });
                        ui.add_space(10.0);
                        ui.allocate_ui_with_layout(egui::vec2(rechts_w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                            ui.label(RichText::new(t("Recente berichten")).size(18.0).strong().color(p.zacht));
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical().id_salt(("wb-chat", slide_idx)).auto_shrink([false, false]).show(ui, |ui| {
                                if self.chat.is_empty() {
                                    crate::stijl::kaartje(ui, None, |ui| {
                                        ui.label(RichText::new(t("Nog geen berichten.")).size(18.0).color(p.zacht));
                                    });
                                } else {
                                    for c in self.chat.iter().rev().take(12) {
                                        let afz = c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("?");
                                        let rand = self.chat_randkleur(c, p);
                                        crate::stijl::kaartje(ui, Some(rand), |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(afz).size(16.0).strong().color(p.tekst));
                                                if c.private {
                                                    crate::stijl::badge(ui, t("privé"), p.geel, p.accent_bg);
                                                }
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(klok(&c.time)).size(14.0).monospace().color(p.zacht));
                                                });
                                            });
                                            ui.add(egui::Label::new(RichText::new(&c.remarks).size(19.0).color(p.tekst)).wrap());
                                        });
                                        ui.add_space(6.0);
                                    }
                                }
                            });
                        });
                    });
                }
                WbSoort::Stand => {
                    ui.columns(2, |cols| {
                        crate::stijl::kaartje(&mut cols[0], Some(p.blauw), |ui| {
                            ui.label(RichText::new("BLAUW").size(22.0).strong().color(p.blauw));
                            ui.label(RichText::new(blauw.to_string()).size(110.0).strong().color(p.tekst));
                        });
                        crate::stijl::kaartje(&mut cols[1], Some(p.rood), |ui| {
                            ui.label(RichText::new("ROOD").size(22.0).strong().color(p.rood));
                            ui.label(RichText::new(rood.to_string()).size(110.0).strong().color(p.tekst));
                        });
                    });
                    ui.add_space(16.0);
                    ui.columns(3, |cols| {
                        crate::stijl::kaartje(&mut cols[0], Some(p.groen), |ui| {
                            ui.label(RichText::new("ONLINE").size(16.0).strong().color(p.zacht));
                            ui.label(RichText::new(online.to_string()).size(54.0).strong().color(p.tekst));
                        });
                        crate::stijl::kaartje(&mut cols[1], Some(p.accent), |ui| {
                            ui.label(RichText::new("PMR446").size(16.0).strong().color(p.zacht));
                            ui.label(RichText::new(&pmr_txt).size(54.0).strong().color(p.accent));
                        });
                        crate::stijl::kaartje(&mut cols[2], Some(p.blauw), |ui| {
                            ui.label(RichText::new("WEER").size(16.0).strong().color(p.zacht));
                            ui.label(RichText::new(&weer_txt).size(30.0).strong().color(p.tekst));
                        });
                    });
                }
                WbSoort::Tekst => {
                    let ruw = slide.map(|d| d.tekst.as_str()).unwrap_or("");
                    let tekst = vul_sjabloon(ruw, &vars);
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.set_max_width(980.0);
                        crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                            ui.label(RichText::new(slide_titel).size(30.0).strong().color(p.accent));
                            ui.add_space(14.0);
                            ui.add(egui::Label::new(RichText::new(tekst).size(26.0).color(p.tekst)).wrap());
                        });
                    });
                }
                    }
                });
            });
        self.wb.actief = actief_idx;
    }
}

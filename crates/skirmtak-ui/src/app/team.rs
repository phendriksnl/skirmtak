//! Tabblad 📅 Team: bevestigde skirms (aanmelden, carpool), datumprikker, veldenagenda en eigen datum.

use super::{rood, App, Tab};
use crate::i18n::{t, tf};
use egui::{Color32, RichText};
use skirmtak_api::{slimme_datum, slimme_tijd, Skirm, VeldRegels, AANMELDING, BESCHIKBAAR};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Weergave {
    #[default]
    Bevestigd,
    Prikker,
    Agenda,
    Nieuw,
}

#[derive(Default)]
pub struct TeamUi {
    pub weergave: Weergave,
    /// Velden die in de agenda verborgen zijn (locatie).
    pub verborgen: BTreeSet<String>,
    pub alleen_weekend: bool,
    /// Eigen auto: (skirm, plekken, vertrek) die nu bewerkt wordt.
    pub rijden: Option<(i64, u32, String)>,
    pub nieuw: Nieuw,
    pub ververst: f64,
    /// Venster "afwijkende veldregels": (locatie, max BB, max joule, tekst) als tekst.
    pub regels: Option<[String; 4]>,
}

#[derive(Default)]
pub struct Nieuw {
    pub veld: Option<(Option<String>, String)>,
    pub locatie: String,
    pub titel: String,
    pub datum: String,
    pub van: String,
    pub tot: String,
    pub prijs: String,
    pub url: String,
    pub notitie: String,
    /// Afwijkende veldregels: max BB-gewicht (g), max joule, tekst.
    pub max_bb: String,
    pub max_joule: String,
    pub regels: String,
}

const DAGEN: [&str; 7] = ["ma", "di", "wo", "do", "vr", "za", "zo"];
const MAANDEN: [&str; 12] = ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"];

/// Dag van de week (0 = maandag) voor een datum JJJJ-MM-DD (Sakamoto).
fn weekdag(d: &str) -> Option<usize> {
    let (j, m, dg): (i32, usize, i32) = (d.get(0..4)?.parse().ok()?, d.get(5..7)?.parse().ok()?, d.get(8..10)?.parse().ok()?);
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let j = if m < 3 { j - 1 } else { j };
    let w = (j + j / 4 - j / 100 + j / 400 + T[m.checked_sub(1)?] + dg) % 7; // 0 = zondag
    Some(((w + 6) % 7) as usize)
}

fn wanneer(s: &Skirm) -> String {
    let d = &s.start;
    let mut t = match (weekdag(d), d.get(8..10).and_then(|x| x.parse::<u32>().ok()), d.get(5..7).and_then(|x| x.parse::<u32>().ok())) {
        (Some(w), Some(dg), Some(m)) => format!("{} {dg}-{m}", t(DAGEN[w])),
        _ => d.clone(),
    };
    if let Some(tijd) = d.get(11..16) {
        t += &format!(" {tijd}");
        if let Some(e) = s.eind.as_deref().and_then(|e| e.get(11..16)) {
            t += &format!("–{e}");
        }
    }
    t
}

fn kort(s: &Skirm) -> String {
    s.locatie.split(',').next().unwrap_or(&s.locatie).to_string()
}

fn prijs(s: &Skirm) -> String {
    s.prijs.map(|p| format!("€{p:.2}").replace('.', ",")).unwrap_or_default()
}

/// Procent-codering voor een wa.me-link.
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn whatsapp(tekst: &str) -> String {
    format!("https://wa.me/?text={}", enc(tekst))
}

/// Bericht voor de groep: alle datums in de prikker.
fn bericht_prikker(team: &skirmtak_api::TeamOverzicht, link: &str) -> String {
    let mut t = String::from(t("🗳 *Skirm prikken* – wanneer kun jij?\n\n"));
    for s in team.skirms.iter().filter(|s| s.status == "kandidaat") {
        t += &format!("• {} {} – {}{}\n", wanneer(s), s.titel, kort(s), if s.prijs.is_some() { format!(" ({})", prijs(s)) } else { String::new() });
    }
    t += &tf("\nTik op je naam en kies ⭐ ✅ ❔ ❌:\n{}", &[&link]);
    t
}

/// Bericht voor één bevestigde skirm: aanmelden en carpool.
fn bericht_skirm(s: &Skirm, link: &str) -> String {
    let gaan = s.stemmen.iter().filter(|x| x.aanmelding.as_deref() == Some("ja")).count();
    let mut t = tf("✅ *Skirm bevestigd*: {}\n📅 {}\n📍 {}\n", &[&s.titel, &wanneer(s), &s.locatie]);
    if let Some(r) = s.regels.as_ref().filter(|r| r.afwijkend()) {
        t += &tf("⚠ *Afwijkende veldregels*: {}\n", &[&r.samenvatting(skirmtak_api::i18n::engels())]);
    }
    if s.prijs.is_some() {
        t += &format!("💶 {}\n", prijs(s));
    }
    if gaan > 0 {
        t += &tf("👥 {} gaan al\n", &[&gaan]);
    }
    t += &tf("\nMeld je aan en regel de carpool:\n{}/{}", &[&link, &s.id]);
    t
}

/// Plekken zoals de server ze ophaalt ("vol", "3 vrij"), in de gekozen taal.
fn plekken_tekst(p: &str) -> String {
    match p.strip_suffix(" vrij") {
        _ if p == "vol" => t("vol").to_string(),
        Some(n) => tf("{} vrij", &[&n]),
        None => p.to_string(),
    }
}

/// Getal met komma of punt ("0,25"); leeg = `None`.
fn getal(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse().ok()
}

/// Vandaag als (jaar, maand, dag) voor de slimme datuminvoer.
fn vandaag() -> (i32, u32, u32) {
    use chrono::Datelike;
    let d = chrono::Local::now().date_naive();
    (d.year(), d.month(), d.day())
}

/// Datum voluit, bijv. "za 1 januari 2027".
fn datum_voluit(d: &str) -> Option<String> {
    let w = weekdag(d)?;
    let m: usize = d.get(5..7)?.parse().ok()?;
    let dg: u32 = d.get(8..10)?.parse().ok()?;
    Some(format!("{} {dg} {} {}", t(DAGEN[w]), t(MAANDEN.get(m.checked_sub(1)?)?), d.get(0..4)?))
}

fn icoon_beschikbaar(k: Option<&str>) -> &'static str {
    match k {
        Some("voorkeur") => "⭐",
        Some("kan") => "✅",
        Some("misschien") => "❔",
        Some("nee") => "❌",
        _ => "·",
    }
}

impl App {
    pub(super) fn team_tab(&mut self, ui: &mut egui::Ui) {
        let nu = ui.input(|i| i.time);
        if nu - self.team_ui.ververst > 30.0 {
            self.team_ui.ververst = nu;
            self.ververs(Tab::Team);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
        let p = crate::stijl::Palet::van(ui);
        let tel = |st: &str| self.team.as_ref().map(|t| t.skirms.iter().filter(|s| s.status == st).count()).unwrap_or(0);
        let (b, k) = (tel("bevestigd"), tel("kandidaat"));
        crate::stijl::pagina_kop(
            ui,
            egui_phosphor::regular::CALENDAR_DOTS,
            t("Team & Agenda"),
            Some(t("Bevestigde skirms, carpool, datumprikker en de live veldenagenda.")),
        );
        ui.horizontal_wrapped(|ui| {
            for (w, icoon, naam) in [
                (Weergave::Bevestigd, egui_phosphor::regular::CHECK_CIRCLE, tf("Bevestigd ({})", &[&b])),
                (Weergave::Prikker, egui_phosphor::regular::LIST_CHECKS, tf("Datumprikker ({})", &[&k])),
                (Weergave::Agenda, egui_phosphor::regular::CALENDAR, t("Veldenagenda").to_string()),
                (Weergave::Nieuw, egui_phosphor::regular::PLUS_CIRCLE, t("Eigen datum").to_string()),
            ] {
                let actief = self.team_ui.weergave == w;
                let btn = egui::Button::new(RichText::new(format!("{icoon} {naam}")).strong().color(if actief { p.accent } else { p.tekst }))
                    .fill(if actief { p.accent_bg } else { Color32::TRANSPARENT })
                    .corner_radius(egui::CornerRadius::same(7));
                if ui.add(btn).clicked() {
                    self.team_ui.weergave = w;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(format!("{} iCal (.ics)", egui_phosphor::regular::DOWNLOAD_SIMPLE)).on_hover_text(t("Download alle bevestigde skirms voor Google/Apple/Nextcloud Agenda")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/api/team/skirms.ics", self.net.basis)));
                }
                let webcal = format!("{}/api/team/skirms.ics", self.net.basis).replacen("https://", "webcal://", 1).replacen("http://", "webcal://", 1);
                if ui.small_button(format!("{} {}", egui_phosphor::regular::CALENDAR_PLUS, t("abonneren"))).on_hover_text(t("Abonneer je telefoonagenda op de teamagenda: nieuwe en afgelaste skirms komen er vanzelf in (iPhone: direct; Android: plak de link in Google Agenda → Via URL toevoegen).")).clicked() {
                    ui.ctx().copy_text(webcal.clone());
                    ui.ctx().open_url(egui::OpenUrl::new_tab(webcal));
                    self.melden(t("agendalink gekopieerd"), false, ui.ctx());
                }
            });
        });
        ui.separator();
        let Some(team) = self.team.clone() else {
            ui.label(t("laden…"));
            return;
        };
        let kijker = self.me().is_some_and(|u| u.is_viewer());
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| match self.team_ui.weergave {
            Weergave::Bevestigd => self.bevestigd(ui, &team, kijker),
            Weergave::Prikker => self.prikker(ui, &team, kijker),
            Weergave::Agenda => self.agenda(ui, &team, kijker),
            Weergave::Nieuw => self.eigen_datum(ui, &team, kijker),
        });
        let ctx = ui.ctx().clone();
        self.regels_venster(&ctx);
    }

    fn stem(&self, id: i64, body: serde_json::Value, wat: &str) {
        self.actie("POST", &format!("/api/team/skirms/{id}/stem"), Some(body), wat, Some(Tab::Team));
    }

    fn status(&self, id: i64, status: &str, melden: bool, wat: &str) {
        self.actie("POST", &format!("/api/team/skirms/{id}/status"), Some(json!({"status": status, "melden": melden})), wat, Some(Tab::Team));
    }

    /// Waarschuwing bij afwijkende veldregels (BB-gewicht, joule) en een knop om ze in te vullen.
    fn regels_badge(&mut self, ui: &mut egui::Ui, s: &Skirm, kijker: bool) {
        let p = crate::stijl::Palet::van(ui);
        match &s.regels {
            Some(r) if r.afwijkend() => {
                let tekst = format!("⚠ {}", r.samenvatting(skirmtak_api::i18n::engels()));
                let b = crate::stijl::badge(ui, &tekst, Color32::WHITE, p.rood).on_hover_text(t("Dit veld wijkt af van de gewone NAB-regels. Controleer je replica en BB's voor vertrek. Klik om aan te passen."));
                if !kijker && ui.interact(b.rect, ui.scope_id().with(("regels", s.id)), egui::Sense::click()).clicked() {
                    self.team_ui.regels = Some([s.locatie.clone(), r.max_bb.map(|x| x.to_string().replace('.', ",")).unwrap_or_default(), r.max_joule.map(|x| x.to_string().replace('.', ",")).unwrap_or_default(), r.tekst.clone()]);
                }
            }
            _ => {
                if !kijker && ui.small_button(t("⚠ regels")).on_hover_text(t("Wijkt dit veld af van de NAB-regels (bijv. max 0,25 g BB's of minder joule)? Vul het in, dan ziet iedereen een waarschuwing.")).clicked() {
                    self.team_ui.regels = Some([s.locatie.clone(), String::new(), String::new(), String::new()]);
                }
            }
        }
    }

    /// Venster om de afwijkende regels van een veld in te vullen.
    fn regels_venster(&mut self, ctx: &egui::Context) {
        let Some(r) = &mut self.team_ui.regels else { return };
        let (mut opslaan, mut sluit) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("veldregels")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.heading(tf("⚠ Veldregels: {}", &[&skirmtak_api::korte_locatie(&r[0])]));
            ui.label(RichText::new(t("Alleen invullen wat afwijkt van de gewone NAB-regels. Geldt voor elke skirm op dit veld.")).small().weak());
            egui::Grid::new("regels-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(t("Max BB-gewicht"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut r[1]).hint_text("0,25").desired_width(60.0));
                    ui.label("g");
                });
                ui.end_row();
                ui.label(t("Max energie"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut r[2]).hint_text("1,2").desired_width(60.0));
                    ui.label("J");
                });
                ui.end_row();
                ui.label(t("Overig"));
                ui.add(egui::TextEdit::singleline(&mut r[3]).hint_text(t("bijv. alleen bio-BB's, geen full-auto binnen")).desired_width(240.0));
                ui.end_row();
            });
            let fout = (!r[1].trim().is_empty() && getal(&r[1]).is_none()) || (!r[2].trim().is_empty() && getal(&r[2]).is_none());
            if fout {
                ui.label(RichText::new(t("Vul een getal in, bijv. 0,25.")).color(rood()));
            }
            ui.horizontal(|ui| {
                opslaan = ui.add_enabled(!fout, egui::Button::new(t("💾 opslaan"))).clicked();
                sluit = ui.button(t("annuleren")).clicked();
            });
        });
        if opslaan {
            let body = json!({"locatie": r[0], "max_bb": getal(&r[1]), "max_joule": getal(&r[2]), "tekst": r[3].trim()});
            self.team_ui.regels = None;
            self.actie("POST", "/api/team/regels", Some(body), t("veldregels opgeslagen"), Some(Tab::Team));
        } else if sluit || modal.should_close() {
            self.team_ui.regels = None;
        }
    }

    fn kop(&mut self, ui: &mut egui::Ui, s: &Skirm, kijker: bool) {
        let p = crate::stijl::Palet::van(ui);
        ui.horizontal_wrapped(|ui| {
            crate::stijl::badge(ui, &wanneer(s), crate::stijl::leesbaar_op(p.accent), p.accent);
            ui.label(RichText::new(&s.titel).strong().size(15.5).color(p.tekst));
            crate::stijl::badge(ui, &format!("{} {}", egui_phosphor::regular::MAP_PIN, kort(s)), p.zacht, p.vlak2);
            if s.prijs.is_some() {
                crate::stijl::badge(ui, &prijs(s), p.tekst, p.vlak2);
            }
            if let Some(pl) = &s.plekken {
                let vol = pl == "vol";
                crate::stijl::badge(ui, &plekken_tekst(pl), if vol { Color32::WHITE } else { crate::stijl::leesbaar_op(p.groen) }, if vol { p.rood } else { p.groen });
            }
            self.regels_badge(ui, s, kijker);
        });
        if !s.notitie.is_empty() {
            ui.label(RichText::new(&s.notitie).small().italics().color(p.zacht));
        }
    }

    fn bevestigd(&mut self, ui: &mut egui::Ui, team: &skirmtak_api::TeamOverzicht, kijker: bool) {
        let p = crate::stijl::Palet::van(ui);
        let me = self.me().map(|u| u.username.clone()).unwrap_or_default();
        let lijst: Vec<&Skirm> = team.skirms.iter().filter(|s| s.status == "bevestigd" || s.status == "afgelast").collect();
        if lijst.is_empty() {
            crate::stijl::lege_staat(
                ui,
                egui_phosphor::regular::CALENDAR_PLUS,
                t("Nog geen skirm bevestigd"),
                t("Kies in de Datumprikker welke datums je kunt; een beheerder zet de beste datum vast."),
            );
            return;
        }
        for s in lijst {
            let accent = if s.status == "afgelast" { p.rood } else { p.groen };
            crate::stijl::kaartje(ui, Some(accent), |ui| {
                ui.set_width(ui.available_width());
                if s.status == "afgelast" {
                    crate::stijl::badge(ui, t("AFGELAST"), Color32::WHITE, p.rood);
                }
                self.kop(ui, s, kijker);
                if s.status == "bevestigd" {
                    self.deelbalk(ui, team, Some(s));
                }
                let mijn = s.stemmen.iter().find(|x| x.username == me).cloned().unwrap_or_default();
                // aanmelden
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(!kijker && s.status == "bevestigd", |ui| {
                        for (k, naam) in AANMELDING {
                            if ui.selectable_label(mijn.aanmelding.as_deref() == Some(k), t(naam)).clicked() {
                                self.stem(s.id, json!({"aanmelding": k}), t("aanmelding opgeslagen"));
                            }
                        }
                        ui.separator();
                        let mut ing = mijn.ingeschreven;
                        if crate::stijl::schakelaar(ui, &mut ing, t("ingeschreven en betaald bij het veld")).changed() {
                            self.stem(s.id, json!({"ingeschreven": ing}), t("opgeslagen"));
                        }
                    });
                    if let Some(u) = &s.url {
                        ui.hyperlink_to(t("↗ inschrijven bij het veld"), u);
                    }
                    if let (Some(lat), Some(lon)) = (s.lat, s.lon) {
                        ui.hyperlink_to(t("🧭 route"), format!("https://www.google.com/maps/dir/?api=1&destination={lat:.5},{lon:.5}"));
                    }
                    if s.status == "bevestigd" && ui.small_button(t("📅 in mijn agenda")).on_hover_text(t("Opent een .ics-bestand: op je telefoon zet je de skirm zo in je agenda")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/api/team/skirms/{}/ics", self.net.basis, s.id)));
                    }
                });
                // wie gaan
                let namen = |f: &dyn Fn(&skirmtak_api::SkirmStem) -> bool| {
                    s.stemmen.iter().filter(|x| f(x)).map(|x| if x.ingeschreven { format!("{} ✔", x.username) } else { x.username.clone() }).collect::<Vec<_>>()
                };
                let gaan = namen(&|x| x.aanmelding.as_deref() == Some("ja"));
                let misschien = namen(&|x| x.aanmelding.as_deref() == Some("misschien"));
                let niet = namen(&|x| x.aanmelding.as_deref() == Some("nee"));
                let nog: Vec<String> = team.leden.iter().filter(|l| !s.stemmen.iter().any(|x| &x.username == *l && x.aanmelding.is_some())).cloned().collect();
                egui::Grid::new(("gaan", s.id)).num_columns(2).show(ui, |ui| {
                    for (kop, v, kleur) in [
                        (tf("✅ gaan ({})", &[&gaan.len()]), gaan, Color32::LIGHT_GREEN),
                        (tf("❔ misschien ({})", &[&misschien.len()]), misschien, Color32::from_rgb(240, 190, 60)),
                        (tf("❌ niet ({})", &[&niet.len()]), niet, Color32::GRAY),
                        (tf("· nog niet gereageerd ({})", &[&nog.len()]), nog, Color32::GRAY),
                    ] {
                        if v.is_empty() {
                            continue;
                        }
                        ui.label(RichText::new(kop).color(kleur));
                        ui.label(v.join(", "));
                        ui.end_row();
                    }
                });
                ui.label(RichText::new(t("✔ = ingeschreven bij het veld")).small().weak());
                // carpool
                ui.add_space(4.0);
                ui.label(RichText::new(t("🚗 Carpool")).strong());
                for r in &s.rijders {
                    let mee: Vec<&str> = s.stemmen.iter().filter(|x| x.rijdt_mee.as_deref() == Some(&r.username)).map(|x| x.username.as_str()).collect();
                    let vrij = r.plekken.saturating_sub(mee.len() as u32);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&r.username).strong());
                        ui.label(if r.plekken == 1 { tf("{} plek ({} vrij)", &[&r.plekken, &vrij]) } else { tf("{} plekken ({} vrij)", &[&r.plekken, &vrij]) });
                        if !r.vertrek.is_empty() {
                            ui.label(RichText::new(tf("vertrek: {}", &[&r.vertrek])).weak());
                        }
                        if !mee.is_empty() {
                            ui.label(tf("· mee: {}", &[&mee.join(", ")]));
                        }
                        if !kijker && s.status == "bevestigd" && r.username != me {
                            if mijn.rijdt_mee.as_deref() == Some(&r.username) {
                                if ui.small_button(t("uitstappen")).clicked() {
                                    self.stem(s.id, json!({"rijdt_mee": ""}), t("je rijdt niet meer mee"));
                                }
                            } else if vrij > 0 && !s.rijders.iter().any(|x| x.username == me) && ui.small_button(t("🙋 meerijden")).clicked() {
                                self.stem(s.id, json!({"rijdt_mee": r.username, "aanmelding": "ja"}), &tf("je rijdt mee met {}", &[&r.username]));
                            }
                        }
                    });
                }
                if s.rijders.is_empty() {
                    ui.label(RichText::new(t("Nog niemand rijdt.")).weak());
                }
                if !kijker && s.status == "bevestigd" {
                    let eigen = s.rijders.iter().find(|r| r.username == me);
                    let mut bewerk = self.team_ui.rijden.take();
                    match &mut bewerk {
                        Some((id, plekken, vertrek)) if *id == s.id => {
                            let (mut opslaan, mut weg, mut stop) = (false, false, false);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(t("Ik rijd, vrije plekken:"));
                                ui.add(egui::DragValue::new(plekken).range(1..=8));
                                ui.add(egui::TextEdit::singleline(vertrek).hint_text(t("vertrek, bijv. Hoorn station 8:30")).desired_width(240.0));
                                opslaan = ui.button(t("💾 opslaan")).clicked();
                                if eigen.is_some() {
                                    weg = ui.button(t("ik rijd niet")).clicked();
                                }
                                stop = ui.button(t("annuleren")).clicked();
                            });
                            if opslaan || weg {
                                let (id, p, v) = (*id, *plekken, vertrek.clone());
                                self.actie("POST", &format!("/api/team/skirms/{id}/rijder"), Some(json!({"plekken": if weg { 0 } else { p }, "vertrek": v})), if weg { t("je rijdt niet meer") } else { t("auto opgeslagen") }, Some(Tab::Team));
                            } else if !stop {
                                self.team_ui.rijden = bewerk;
                            }
                        }
                        _ => {
                            self.team_ui.rijden = bewerk;
                            let tekst = if eigen.is_some() { t("✏ mijn auto aanpassen") } else { t("🚗 ik rijd") };
                            if ui.button(tekst).clicked() {
                                self.team_ui.rijden = Some((s.id, eigen.map(|r| r.plekken).unwrap_or(3), eigen.map(|r| r.vertrek.clone()).unwrap_or_default()));
                            }
                        }
                    }
                }
                if self.admin() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        if s.status == "bevestigd" {
                            if ui.button(t("🚫 afgelasten")).on_hover_text(t("met bericht naar alle telefoons")).clicked() {
                                let (id, titel) = (s.id, s.titel.clone());
                                self.vraag = Some((t("Afgelasten?").into(), tf("{} afgelasten en iedereen een bericht sturen?", &[&titel]), Box::new(move |a: &App| a.status(id, "afgelast", true, t("afgelast")))));
                            }
                            if ui.button(t("↩ terug naar de prikker")).clicked() {
                                self.status(s.id, "kandidaat", false, t("weer in de datumprikker"));
                            }
                        } else if ui.button(t("✅ toch weer bevestigen")).clicked() {
                            self.status(s.id, "bevestigd", true, t("bevestigd"));
                        }
                    });
                }
            });
            ui.add_space(6.0);
        }
    }

    /// Delen in WhatsApp: hele prikker of één bevestigde skirm.
    fn deelbalk(&mut self, ui: &mut egui::Ui, team: &skirmtak_api::TeamOverzicht, skirm: Option<&Skirm>) {
        let Some(link) = team.deellink.clone() else { return };
        ui.horizontal_wrapped(|ui| {
            let tekst = match skirm {
                Some(s) => bericht_skirm(s, &link),
                None => bericht_prikker(team, &link),
            };
            if ui.button(RichText::new(t("📲 Deel via WhatsApp")).strong()).on_hover_text(&tekst).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(whatsapp(&tekst)));
            }
            if ui.button(t("📋 bericht kopiëren")).clicked() {
                ui.ctx().copy_text(tekst.clone());
                self.melden(t("bericht gekopieerd: plak het in de groepsapp"), false, ui.ctx());
            }
            let l = match skirm {
                Some(s) => format!("{link}/{}", s.id),
                None => link.clone(),
            };
            if ui.small_button(t("🔗 link")).on_hover_text(&l).clicked() {
                ui.ctx().copy_text(l);
                self.melden(t("link gekopieerd"), false, ui.ctx());
            }
            if skirm.is_none() && self.admin() && ui.small_button(t("🔄 nieuwe link")).on_hover_text(t("de oude link werkt dan niet meer (bijv. als hij buiten het team terechtkwam)")).clicked() {
                self.vraag = Some((t("Nieuwe deellink?").into(), t("De oude link werkt dan niet meer; deel daarna de nieuwe in de groep.").into(), Box::new(|a: &App| a.actie("POST", "/api/team/deellink", None, t("nieuwe deellink gemaakt"), Some(Tab::Team)))));
            }
        });
        if skirm.is_none() {
            ui.label(RichText::new(t("Wie de link opent tikt op zijn naam en kiest; inloggen is niet nodig. Deel hem alleen in de teamgroep.")).small().weak());
        }
    }

    fn prikker(&mut self, ui: &mut egui::Ui, team: &skirmtak_api::TeamOverzicht, kijker: bool) {
        let me = self.me().map(|u| u.username.clone()).unwrap_or_default();
        let lijst: Vec<&Skirm> = team.skirms.iter().filter(|s| s.status == "kandidaat").collect();
        ui.label(t("Geef per datum aan of je kunt. ⭐ voorkeur telt 1,5, ✅ kan 1, ❔ misschien 0,4, ❌ kan niet −1. De beheerder bevestigt de beste datum."));
        if lijst.is_empty() {
            ui.add_space(8.0);
            ui.label(t("Er staat nog niets in de prikker. Kies datums in de 📆 Veldenagenda (📌) of voeg een ➕ Eigen datum toe."));
            return;
        }
        self.deelbalk(ui, team, None);
        let beste = lijst.iter().map(|s| s.score).fold(f32::MIN, f32::max);
        ui.add_space(6.0);
        egui::Grid::new("prikker").striped(true).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new(t("datum")).strong());
            ui.label(RichText::new(t("skirm")).strong());
            for l in &team.leden {
                ui.label(RichText::new(l).strong().small()).on_hover_text(l);
            }
            ui.label(RichText::new(t("score")).strong());
            ui.label(RichText::new(t("jouw keuze")).strong());
            ui.end_row();
            for s in &lijst {
                ui.label(RichText::new(wanneer(s)).strong());
                ui.vertical(|ui| {
                    ui.label(&s.titel);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(kort(s)).small().weak());
                        ui.label(RichText::new(prijs(s)).small().weak());
                        if let Some(p) = &s.plekken {
                            ui.label(RichText::new(plekken_tekst(p)).small().color(if p == "vol" { rood() } else { Color32::GRAY }));
                        }
                        self.regels_badge(ui, s, kijker);
                    });
                });
                for l in &team.leden {
                    let st = s.stemmen.iter().find(|x| &x.username == l);
                    let r = ui.label(icoon_beschikbaar(st.and_then(|x| x.beschikbaar.as_deref())));
                    if let Some(o) = st.map(|x| x.opmerking.as_str()).filter(|o| !o.is_empty()) {
                        r.on_hover_text(o);
                    }
                }
                let sc = RichText::new(format!("{:.1}", s.score + 0.0).replace('.', ",").replace("-0,0", "0,0"));
                ui.label(if s.score == beste && s.score > 0.0 { sc.strong().color(Color32::LIGHT_GREEN) } else { sc });
                ui.horizontal(|ui| {
                    let mijn = s.stemmen.iter().find(|x| x.username == me).and_then(|x| x.beschikbaar.clone());
                    ui.add_enabled_ui(!kijker, |ui| {
                        for (k, naam, _) in BESCHIKBAAR {
                            let icoon = naam.split(' ').next().unwrap_or(naam);
                            if ui.selectable_label(mijn.as_deref() == Some(k), icoon).on_hover_text(t(naam)).clicked() {
                                self.stem(s.id, json!({"beschikbaar": k}), t("keuze opgeslagen"));
                            }
                        }
                    });
                    if let Some(u) = &s.url {
                        ui.hyperlink_to("↗", u).on_hover_text(t("website / inschrijven"));
                    }
                    if self.admin() {
                        if ui.button(t("✅ bevestigen")).on_hover_text(t("vastzetten: bericht naar alle telefoons en kaartpakket klaarzetten")).clicked() {
                            self.status(s.id, "bevestigd", true, t("bevestigd, bericht verstuurd"));
                            self.team_ui.weergave = Weergave::Bevestigd;
                        }
                    }
                    if self.admin() || s.voorgesteld_door.as_deref() == Some(&me) {
                        if s.bron == "handmatig" {
                            if self.admin() && ui.small_button("🗑").on_hover_text(t("verwijderen")).clicked() {
                                let (id, titel) = (s.id, s.titel.clone());
                                self.vraag = Some((t("Verwijderen?").into(), tf("{} verwijderen (met alle keuzes)?", &[&titel]), Box::new(move |a: &App| a.actie("DELETE", &format!("/api/team/skirms/{id}"), None, t("verwijderd"), Some(Tab::Team)))));
                            }
                        } else if ui.small_button("↩").on_hover_text(t("uit de prikker, terug naar de agenda")).clicked() {
                            self.status(s.id, "agenda", false, t("terug in de agenda"));
                        }
                    }
                });
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new(t("Wie een datum voorstelde (of een beheerder) kan hem met ↩ weer uit de prikker halen.")).small().weak());
    }

    fn agenda(&mut self, ui: &mut egui::Ui, team: &skirmtak_api::TeamOverzicht, kijker: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Open skirms van de velden, automatisch opgehaald"));
            if let Some(t) = &team.opgehaald {
                ui.label(RichText::new(tf("(bijgewerkt {})", &[t])).weak());
            }
            if self.admin() && ui.button(t("🔄 nu ophalen")).clicked() {
                self.actie("POST", "/api/team/ophalen", None, t("veldenagenda opgehaald"), Some(Tab::Team));
            }
        });
        for b in &team.bronnen {
            if let Some(f) = &b.fout {
                ui.label(RichText::new(format!("⚠ {}: {f}", b.naam)).small().color(rood()));
            }
        }
        let locaties: BTreeSet<String> = team.skirms.iter().filter(|s| s.status == "agenda").map(kort).collect();
        ui.horizontal_wrapped(|ui| {
            for l in &locaties {
                let mut aan = !self.team_ui.verborgen.contains(l);
                if crate::stijl::schakelaar(ui, &mut aan, l).changed() {
                    if aan {
                        self.team_ui.verborgen.remove(l);
                    } else {
                        self.team_ui.verborgen.insert(l.clone());
                    }
                }
            }
            ui.separator();
            crate::stijl::schakelaar(ui, &mut self.team_ui.alleen_weekend, t("alleen weekend"));
        });
        ui.separator();
        let lijst: Vec<&Skirm> = team
            .skirms
            .iter()
            .filter(|s| s.status == "agenda" && !self.team_ui.verborgen.contains(&kort(s)))
            .filter(|s| !self.team_ui.alleen_weekend || weekdag(&s.start).is_some_and(|w| w >= 5))
            .collect();
        if lijst.is_empty() {
            ui.label(t("Geen skirms gevonden (pas de filters aan, of de agenda is nog niet opgehaald)."));
            return;
        }
        let mut maand = String::new();
        egui::Grid::new("agenda").striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
            for s in lijst {
                let m = s.start.get(0..7).unwrap_or_default().to_string();
                if m != maand {
                    maand = m;
                    let naam = s.start.get(5..7).and_then(|x| x.parse::<usize>().ok()).and_then(|i| MAANDEN.get(i.wrapping_sub(1))).copied().map(t).unwrap_or("");
                    ui.label(RichText::new(format!("{naam} {}", s.start.get(0..4).unwrap_or_default())).heading());
                    ui.end_row();
                }
                ui.label(RichText::new(wanneer(s)).strong());
                ui.label(kort(s));
                ui.horizontal(|ui| {
                    ui.label(&s.titel);
                    if s.regels.as_ref().is_some_and(VeldRegels::afwijkend) {
                        self.regels_badge(ui, s, kijker);
                    }
                });
                ui.label(prijs(s));
                ui.label(RichText::new(plekken_tekst(s.plekken.as_deref().unwrap_or_default())).small().color(if s.plekken.as_deref() == Some("vol") { rood() } else { Color32::GRAY }));
                ui.horizontal(|ui| {
                    if !kijker && ui.button(t("📌 in de prikker")).on_hover_text(t("het team laten kiezen of deze datum kan")).clicked() {
                        self.status(s.id, "kandidaat", false, t("in de datumprikker gezet"));
                    }
                    if let Some(u) = &s.url {
                        ui.hyperlink_to("↗", u).on_hover_text(t("website / inschrijven"));
                    }
                    if self.admin() && ui.small_button("✖").on_hover_text(t("verbergen uit de agenda")).clicked() {
                        self.actie("DELETE", &format!("/api/team/skirms/{}", s.id), None, t("verborgen"), Some(Tab::Team));
                    }
                });
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new(t("Gladiator heeft geen online kalender: daar staat de vaste open skirm op de laatste zondag van de maand. Controleer de datum op hun website.")).small().weak());
    }

    fn eigen_datum(&mut self, ui: &mut egui::Ui, team: &skirmtak_api::TeamOverzicht, kijker: bool) {
        ui.label(t("Een datum die niet in de veldenagenda staat: een privéskirm, teamtraining of evenement. Hij komt direct in de datumprikker."));
        ui.add_space(6.0);
        let mut velden: Vec<(Option<String>, String)> = team.skirms.iter().map(|s| (s.veld.clone(), s.locatie.clone())).collect();
        velden.sort_by(|a, b| a.1.cmp(&b.1));
        velden.dedup_by(|a, b| a.1 == b.1);
        let n = &mut self.team_ui.nieuw;
        egui::Grid::new("eigen").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(t("Veld"));
            egui::ComboBox::from_id_salt("eigen-veld").selected_text(n.veld.as_ref().map(|v| v.1.clone()).unwrap_or_else(|| t("anders…").into())).width(280.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut n.veld, None, t("anders…"));
                for v in &velden {
                    ui.selectable_value(&mut n.veld, Some(v.clone()), &v.1);
                }
            });
            ui.end_row();
            if n.veld.is_none() {
                ui.label(t("Plaats"));
                ui.add(egui::TextEdit::singleline(&mut n.locatie).hint_text(t("bijv. Airsoft Arena, Amsterdam")).desired_width(280.0));
                ui.end_row();
            }
            ui.label(t("Titel"));
            ui.add(egui::TextEdit::singleline(&mut n.titel).hint_text(t("bijv. Teamtraining CQB")).desired_width(280.0));
            ui.end_row();
            ui.label(t("Datum"));
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut n.datum).hint_text(t("bijv. 20270101 of 1-1")).desired_width(110.0));
                // slimme invoer: bij verlaten van het veld netjes maken (20270101 → 2027-01-01)
                if r.lost_focus() {
                    if let Some(d) = slimme_datum(&n.datum, vandaag()) {
                        n.datum = d;
                    }
                }
                if let Some(v) = slimme_datum(&n.datum, vandaag()).as_deref().and_then(datum_voluit) {
                    ui.label(RichText::new(format!("→ {v}")).small().color(Color32::LIGHT_GREEN));
                }
            });
            ui.end_row();
            ui.label(t("Tijd"));
            ui.horizontal(|ui| {
                for (veld, hint) in [(&mut n.van, "1000"), (&mut n.tot, "1600")] {
                    let r = ui.add(egui::TextEdit::singleline(veld).hint_text(hint).desired_width(60.0));
                    if r.lost_focus() {
                        if let Some(x) = slimme_tijd(veld) {
                            *veld = x;
                        }
                    }
                    if hint == "1000" {
                        ui.label(t("tot"));
                    }
                }
                ui.label(RichText::new(t("(mag leeg; 1500 wordt 15:00)")).small().weak());
            });
            ui.end_row();
            ui.label(t("Entree €"));
            ui.add(egui::TextEdit::singleline(&mut n.prijs).hint_text(t("bijv. 35")).desired_width(60.0));
            ui.end_row();
            ui.label(t("Link"));
            ui.add(egui::TextEdit::singleline(&mut n.url).hint_text(t("inschrijfpagina (mag leeg)")).desired_width(280.0));
            ui.end_row();
            ui.label(t("Notitie"));
            ui.add(egui::TextEdit::multiline(&mut n.notitie).desired_rows(2).desired_width(280.0));
            ui.end_row();
            ui.label(t("⚠ Afwijkende regels"));
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut n.max_bb).hint_text("0,25").desired_width(50.0));
                ui.label(t("g BB max"));
                ui.add(egui::TextEdit::singleline(&mut n.max_joule).hint_text("1,2").desired_width(50.0));
                ui.label(t("joule max"));
                ui.add(egui::TextEdit::singleline(&mut n.regels).hint_text(t("overig, bijv. alleen bio-BB's")).desired_width(160.0));
            });
            ui.end_row();
        });
        ui.label(RichText::new(t("Afwijkende regels alleen invullen als het veld afwijkt van NAB (bijv. Combat City: max 0,25 g BB's). Iedereen ziet dan een waarschuwing, ook in de agenda en het WhatsApp-bericht.")).small().weak());
        let datum = slimme_datum(&n.datum, vandaag());
        let (van, tot) = (slimme_tijd(&n.van), slimme_tijd(&n.tot));
        let regels_ok = (n.max_bb.trim().is_empty() || getal(&n.max_bb).is_some()) && (n.max_joule.trim().is_empty() || getal(&n.max_joule).is_some());
        let ok = datum.is_some() && !n.titel.trim().is_empty() && van.is_some() && tot.is_some() && regels_ok && (n.veld.is_some() || !n.locatie.trim().is_empty());
        if !n.datum.is_empty() && datum.is_none() {
            ui.label(RichText::new(t("Datum niet herkend: bijv. 20270214, 14-2-2027 of 2027-02-14.")).color(rood()));
        }
        if van.is_none() || tot.is_none() {
            ui.label(RichText::new(t("Tijd niet herkend: bijv. 1500, 9:30 of 15.30.")).color(rood()));
        }
        if ui.add_enabled(ok && !kijker, egui::Button::new(t("➕ in de datumprikker"))).clicked() {
            let d = datum.unwrap_or_default();
            let (van, tot) = (van.unwrap_or_default(), tot.unwrap_or_default());
            let start = if van.is_empty() { d.clone() } else { format!("{d}T{van}") };
            let eind = (!tot.is_empty()).then(|| format!("{d}T{tot}"));
            let regels = VeldRegels { max_bb: getal(&n.max_bb), max_joule: getal(&n.max_joule), tekst: n.regels.trim().to_string(), ..Default::default() };
            let body = json!({
                "veld": n.veld.as_ref().and_then(|v| v.0.clone()),
                "locatie": n.veld.as_ref().map(|v| v.1.clone()).unwrap_or(n.locatie.clone()),
                "titel": n.titel, "start": start, "eind": eind,
                "prijs": n.prijs.replace(',', ".").parse::<f64>().ok(),
                "url": n.url, "notitie": n.notitie,
                "regels": regels.afwijkend().then_some(regels),
            });
            self.team_ui.nieuw = Nieuw::default();
            self.team_ui.weergave = Weergave::Prikker;
            self.actie("POST", "/api/team/skirms", Some(body), t("in de datumprikker gezet"), Some(Tab::Team));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn weekdag() {
        assert_eq!(super::weekdag("2026-12-20"), Some(6)); // zondag
        assert_eq!(super::weekdag("2027-01-09"), Some(5)); // zaterdag
        assert_eq!(super::weekdag("2027-03-01"), Some(0)); // maandag
    }
}

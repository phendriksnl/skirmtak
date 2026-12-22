//! Installatiewizard (eerste start) en het invoerblok "meerdere spelers toevoegen".

use crate::app::{App, Msg};
use crate::i18n::{t, tf};
use egui::{Color32, RichText};
use skirmtak_api::{BulkResult, Field, NewUser, SetupInfo, SetupRequest};

/// Spelers invoeren: één per regel `naam` of `naam, groep`; standaardgroep voor de rest.
#[derive(Default)]
pub struct Players {
    pub tekst: String,
    pub groep: String,
    pub admins: String,
}

impl Players {
    pub fn parse(&self) -> Vec<NewUser> {
        let admins: Vec<String> = self.admins.split(',').map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()).collect();
        self.tekst
            .lines()
            .filter_map(|l| {
                let mut d = l.split([',', ';', '\t']).map(str::trim);
                let naam = d.next()?.to_lowercase().replace(' ', "-");
                if naam.is_empty() {
                    return None;
                }
                let groep = d.next().filter(|g| !g.is_empty()).map(str::to_string).or_else(|| (!self.groep.trim().is_empty()).then(|| self.groep.trim().to_string()));
                Some(NewUser {
                    role: if admins.contains(&naam) { "admin".into() } else { "user".into() },
                    groups: groep.into_iter().collect(),
                    password: String::new(),
                    username: naam,
                })
            })
            .collect()
    }

    /// Toont het invoerblok; geeft de lijst terug als op "toevoegen" geklikt is.
    pub fn ui(&mut self, ui: &mut egui::Ui, knop: bool) -> Option<Vec<NewUser>> {
        ui.label(t("Eén speler per regel: callsign, eventueel met groep erachter (bijv. `viper, Blauw`)."));
        ui.label(RichText::new(t("Callsign = gebruikersnaam: kleine letters, cijfers, - of _. Wachtwoorden kiest de server.")).small().weak());
        ui.add(egui::TextEdit::multiline(&mut self.tekst).hint_text(t("viper, Blauw\nhawk, Blauw\nraven, Rood\nwolf, Rood")).desired_rows(8).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
        ui.horizontal(|ui| {
            ui.label(t("groep voor regels zonder groep:"));
            ui.add(egui::TextEdit::singleline(&mut self.groep).hint_text(t("bijv. Blauw (leeg = iedereen ziet elkaar)")).desired_width(220.0));
        });
        ui.horizontal(|ui| {
            ui.label(t("ook beheerder:"));
            ui.add(egui::TextEdit::singleline(&mut self.admins).hint_text(t("callsigns, komma-gescheiden")).desired_width(220.0));
        });
        let lijst = self.parse();
        if !lijst.is_empty() {
            egui::Grid::new("voorbeeld").striped(true).show(ui, |ui| {
                for n in &lijst {
                    ui.label(&n.username);
                    ui.label(if n.groups.is_empty() { "__ANON__".to_string() } else { n.groups.join(", ") });
                    ui.label(&n.role);
                    ui.end_row();
                }
            });
        }
        if !knop {
            return None;
        }
        ui.add_enabled(!lijst.is_empty(), egui::Button::new(tf("➕ {} spelers toevoegen", &[&lijst.len()]))).clicked().then_some(lijst)
    }
}

pub struct Wizard {
    stap: usize,
    req: SetupRequest,
    wachtwoord2: String,
    spelers: Players,
    pub fout: Option<String>,
    bezig: bool,
    klaar: Option<(BulkResult, bool)>,
}

const STAPPEN: [&str; 6] = ["Welkom", "Server", "Beheerder", "Opties", "Spelers", "Klaar"];

impl Wizard {
    pub fn new(info: &SetupInfo) -> Wizard {
        Wizard {
            stap: 0,
            req: SetupRequest {
                hostname: info.hostname.clone(),
                organization: info.organization.clone(),
                public_delay_s: 300,
                pmr_source: "rtl_tcp://127.0.0.1:1234".into(),
                fields: info.fields.clone(),
                ..Default::default()
            },
            wachtwoord2: String::new(),
            spelers: Players { groep: String::new(), ..Default::default() },
            fout: None,
            bezig: false,
            klaar: None,
        }
    }

    pub fn klaar(&mut self, r: BulkResult, restart: bool) {
        self.bezig = false;
        self.klaar = Some((r, restart));
        self.stap = 5;
    }

    fn geldig(&self) -> Result<(), String> {
        match self.stap {
            0 if self.req.code.trim().len() < 6 => Err(t("vul de installatiecode in").into()),
            1 if self.req.hostname.trim().is_empty() => Err(t("vul de servernaam in").into()),
            2 if self.req.admin_username.trim().is_empty() => Err(t("kies een gebruikersnaam").into()),
            2 if self.req.admin_password.len() < 8 => Err(t("wachtwoord: minstens 8 tekens").into()),
            2 if self.req.admin_password != self.wachtwoord2 => Err(t("wachtwoorden zijn niet gelijk").into()),
            _ => Ok(()),
        }
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let velden: Vec<Field> = app.velden.iter().filter(|v| v.actief()).map(|v| v.field()).collect();
    let Some(w) = &mut app.wizard else { return };
    let mut verstuur = false;
    let mut sluit = false;
    let mut restart = false;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.set_max_width(640.0);
            ui.add_space(20.0);
            ui.heading(RichText::new(t("🧭 SkirmTAK installeren")).size(28.0));
            ui.horizontal(|ui| {
                for (i, s) in STAPPEN.iter().enumerate() {
                    let k = if i == w.stap { Color32::LIGHT_GREEN } else if i < w.stap { Color32::GRAY } else { Color32::DARK_GRAY };
                    ui.label(RichText::new(format!("{}. {}", i + 1, t(s))).color(k));
                    if i < STAPPEN.len() - 1 {
                        ui.label("›");
                    }
                }
            });
            ui.separator();
        });
        ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - 640.0) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_max_width(640.0);
            match w.stap {
                0 => {
                    ui.label(t("Welkom! In een paar stappen staat je TAK-server klaar: servernaam, beheerder, opties en je spelers. Alles is later te wijzigen."));
                    ui.add_space(8.0);
                    ui.label(t("Installatiecode (staat in het serverlog en in data/installatiecode):"));
                    ui.add(egui::TextEdit::singleline(&mut w.req.code).hint_text(t("6 cijfers")).desired_width(120.0));
                }
                1 => {
                    ui.label(t("Servernaam: hoe telefoons de server bereiken (domeinnaam of IP). Komt in het servercertificaat."));
                    ui.add(egui::TextEdit::singleline(&mut w.req.hostname).hint_text(t("bijv. tak.example.org of 192.168.4.1")).desired_width(300.0));
                    ui.label(RichText::new(t("Veldmodus (Flipper One/laptop als hotspot): het IP van de hotspot, bijv. 192.168.4.1.")).small().weak());
                    ui.add_space(6.0);
                    ui.label(t("Naam van je groep/organisatie (in de certificaten):"));
                    ui.add(egui::TextEdit::singleline(&mut w.req.organization).desired_width(300.0));
                }
                2 => {
                    ui.label(t("Beheerder: dit account beheert de server via deze webapp (en kan ook als speler meedoen)."));
                    ui.add(egui::TextEdit::singleline(&mut w.req.admin_username).hint_text(t("gebruikersnaam (kleine letters)")).desired_width(240.0));
                    ui.add(egui::TextEdit::singleline(&mut w.req.admin_password).password(true).hint_text(t("wachtwoord (min. 8 tekens)")).desired_width(240.0));
                    ui.add(egui::TextEdit::singleline(&mut w.wachtwoord2).password(true).hint_text(t("nog een keer")).desired_width(240.0));
                }
                3 => {
                    crate::stijl::schakelaar(ui, &mut w.req.public_view, t("Openbaar meekijken (kaart zonder login, met vertraging)"));
                    if w.req.public_view {
                        ui.horizontal(|ui| {
                            ui.label(t("vertraging"));
                            ui.add(egui::DragValue::new(&mut w.req.public_delay_s).range(0..=3600).suffix(" s"));
                        });
                    }
                    crate::stijl::schakelaar(ui, &mut w.req.pmr_enabled, t("PMR446-ontvanger (SDR: Flipper One SDR-module of RTL-SDR)"));
                    if w.req.pmr_enabled {
                        ui.add(egui::TextEdit::singleline(&mut w.req.pmr_source).desired_width(320.0));
                        ui.label(RichText::new(t("rtl_tcp://host:1234 of exec:rx_sdr -f {center} -s {rate} -F CF32 -")).small().weak());
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Velden (snelknoppen op de kaart)")).strong());
                    let mut weg = None;
                    for (i, f) in w.req.fields.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(&f.name);
                            if ui.small_button("🗑").clicked() {
                                weg = Some(i);
                            }
                        });
                    }
                    if let Some(i) = weg {
                        w.req.fields.remove(i);
                    }
                    egui::ComboBox::from_id_salt("wiz-veld").selected_text(t("➕ veld toevoegen uit de NL-lijst…")).width(320.0).show_ui(ui, |ui| {
                        for f in &velden {
                            if ui.button(&f.name).clicked() && !w.req.fields.iter().any(|x| x.name == f.name) {
                                w.req.fields.push(f.clone());
                            }
                        }
                    });
                }
                4 => {
                    ui.label(RichText::new(t("Spelers (mag ook later, onder 👥 Spelers)")).strong());
                    ui.label(RichText::new(t("Groepen: spelers in dezelfde groep zien elkaar. Twee teams die elkaar niet mogen zien? Geef ze verschillende groepen. De beheerder ziet alles.")).small().weak());
                    let _ = w.spelers.ui(ui, false); // "Installeren" hieronder neemt de lijst mee
                }
                _ => {
                    if let Some((r, rs)) = &w.klaar {
                        ui.label(RichText::new(t("✔ Installatie klaar!")).size(20.0).color(Color32::LIGHT_GREEN));
                        ui.label(tf("{} spelers aangemaakt.", &[&r.created.len()]));
                        for e in &r.errors {
                            ui.label(RichText::new(e).color(Color32::from_rgb(240, 90, 90)));
                        }
                        ui.label(t("De inloggegevens (met QR-code voor ATAK) staan in het venster dat zo opent."));
                        if *rs {
                            ui.label(RichText::new(t("Servernaam/opties gewijzigd: herstart de server zodat het certificaat en de poorten kloppen.")).color(Color32::from_rgb(240, 180, 60)));
                            restart = ui.button(t("🔄 Server herstarten")).clicked();
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(t("Telefoon koppelen: ATAK → Network Preferences → Quick Connect (QR), of open het verbindingspakket (.zip) in ATAK.")).small());
                    }
                    sluit = ui.button(t("Naar de webapp")).clicked();
                }
            }
            if let Some(f) = &w.fout {
                ui.label(RichText::new(f).color(Color32::from_rgb(240, 90, 90)));
            }
            ui.add_space(10.0);
            if w.stap < 5 {
                ui.horizontal(|ui| {
                    if w.stap > 0 && ui.button(t("‹ Terug")).clicked() {
                        w.stap -= 1;
                        w.fout = None;
                    }
                    let laatste = w.stap == 4;
                    let knop = if laatste { t("✔ Installeren") } else { t("Volgende ›") };
                    if ui.add_enabled(!w.bezig, egui::Button::new(RichText::new(knop).strong())).clicked() {
                        match w.geldig() {
                            Err(e) => w.fout = Some(e),
                            Ok(()) if laatste => {
                                w.fout = None;
                                w.req.players = w.spelers.parse();
                                w.req.admin_username = w.req.admin_username.trim().to_lowercase();
                                w.bezig = true;
                                verstuur = true;
                            }
                            Ok(()) => {
                                w.fout = None;
                                w.stap += 1;
                            }
                        }
                    }
                });
            }
        });
        });
    });
    if verstuur {
        let req = app.wizard.as_ref().map(|w| w.req.clone()).unwrap_or_default();
        app.net.post("/api/setup", req, Msg::SetupDone);
    }
    if restart {
        app.actie("POST", "/api/restart", None, t("server herstart…"), None);
    }
    if sluit {
        if let Some(w) = app.wizard.take() {
            if let Some((r, _)) = w.klaar {
                app.credentials.extend(r.created);
            }
        }
        app.net.get("/api/status", Msg::Status);
    }
}

//! Hoofdscherm: login, tabbladen, live stroom en alle beheerschermen.

use crate::i18n::{t, tf};
use crate::audio::Player;
use crate::kaart::{self, Bron, Lagen, Pdok};
use crate::net::{Net, Res};
use crate::velden::{self, Veld};
use crate::wizard::{Players, Wizard};
use egui::{Color32, RichText};
use skirmtak_api::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{channel, Receiver};
use walkers::{HttpTiles, Map, MapMemory, Position};

mod api_docs;
mod docs;
mod flows;
mod overzicht;
mod profiel;
mod query_builder;
mod rollen;
mod team;
mod terug;
mod meshcore;
mod topologie;
mod video;
mod wallboard;
mod wallboard_builder;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Tab {
    Overzicht,
    #[default]
    Kaart,
    Team,
    Verbindingen,
    Spelers,
    Certificaten,
    Bestanden,
    Commandopost,
    Pmr,
    Mesh,
    Spraak,
    Video,
    Instellingen,
    Api,
    Docs,
    Flows,
    Account,
}

impl Tab {
    const ADMIN: [Tab; 17] = [
        Tab::Overzicht,
        Tab::Kaart,
        Tab::Team,
        Tab::Commandopost,
        Tab::Verbindingen,
        Tab::Spelers,
        Tab::Certificaten,
        Tab::Bestanden,
        Tab::Pmr,
        Tab::Mesh,
        Tab::Spraak,
        Tab::Video,
        Tab::Instellingen,
        Tab::Api,
        Tab::Docs,
        Tab::Flows,
        Tab::Account,
    ];
    const USER: [Tab; 5] = [Tab::Kaart, Tab::Team, Tab::Spraak, Tab::Video, Tab::Account];
    fn icoon(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            Tab::Overzicht => i::GAUGE,
            Tab::Kaart => i::MAP_TRIFOLD,
            Tab::Team => i::CALENDAR_DOTS,
            Tab::Verbindingen => i::BROADCAST,
            Tab::Spelers => i::USERS_THREE,
            Tab::Certificaten => i::SHIELD_CHECK,
            Tab::Bestanden => i::FOLDER_OPEN,
            Tab::Commandopost => i::MEGAPHONE,
            Tab::Pmr => i::RADIO,
            Tab::Mesh => i::GRAPH,
            Tab::Spraak => i::HEADPHONES,
            Tab::Video => i::VIDEO_CAMERA,
            Tab::Instellingen => i::GEAR,
            Tab::Api => i::CODE,
            Tab::Docs => i::BOOK_OPEN,
            Tab::Flows => i::GIT_BRANCH,
            Tab::Account => i::USER_CIRCLE,
        }
    }
    fn label(self) -> &'static str {
        t(match self {
            Tab::Overzicht => "Overzicht",
            Tab::Kaart => "Kaart",
            Tab::Team => "Team",
            Tab::Verbindingen => "Verbindingen",
            Tab::Spelers => "Spelers",
            Tab::Certificaten => "Certificaten",
            Tab::Bestanden => "Bestanden",
            Tab::Commandopost => "Commandopost",
            Tab::Pmr => "PMR446",
            Tab::Mesh => "Mesh & LoRa",
            Tab::Spraak => "Spraak",
            Tab::Video => "Video",
            Tab::Instellingen => "Instellingen",
            Tab::Api => "API",
            Tab::Docs => "Docs",
            Tab::Flows => "Flows",
            Tab::Account => "Mijn account",
        })
    }
}

const NAV_GROEPEN_ADMIN: [(&str, &[Tab]); 4] = [
    ("Veld", &[Tab::Overzicht, Tab::Kaart, Tab::Commandopost, Tab::Team]),
    ("Spelers", &[Tab::Spelers, Tab::Verbindingen, Tab::Certificaten, Tab::Bestanden]),
    ("Radio & meer", &[Tab::Pmr, Tab::Mesh, Tab::Spraak, Tab::Video, Tab::Flows]),
    ("Beheer", &[Tab::Instellingen, Tab::Api, Tab::Docs]),
];
const NAV_GROEPEN_BASIS: [(&str, &[Tab]); 3] = [
    ("Veld", &[Tab::Overzicht, Tab::Kaart, Tab::Commandopost, Tab::Team]),
    ("Spelers", &[Tab::Spelers]),
    ("Radio & meer", &[Tab::Spraak, Tab::Video]),
];
const NAV_GROEPEN_USER: [(&str, &[Tab]); 2] = [
    ("Veld", &[Tab::Kaart, Tab::Team]),
    ("Radio & meer", &[Tab::Spraak, Tab::Video]),
];

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Voorkeur {
    tab: Tab,
    bron: Bron,
    sporen: bool,
    velden: bool,
    token: Option<String>,
    /// "nl" of "en"; leeg = volgens de browser
    taal: String,
    /// Linkernavigatie ingeklapt tot alleen iconen.
    nav_compact: bool,
    /// "" / "donker", "licht", "zachtgrijs" of "systeem".
    thema: String,
    /// FastFrame look: "" / "fastframe", "signal", "shadcn", "studio".
    look: String,
    /// FastFrame kleurthema: "" / "SkirmTAK", of een built-in / preset zoals "Catppuccin", "Gruvbox", "Tokyo Night".
    kleurthema: String,
    /// Opgeslagen dashboard-indeling voor Overzicht (`localStorage` via eframe persistence).
    overzicht_grid: Vec<fastframe_ui::GridArea>,
    /// Gekleurde iconen als standaard (`true`); `false` = rustigere grijze iconen.
    #[serde(default = "default_true")]
    kleur_iconen: bool,
    /// Spelerspagina: `true` = moderne kaarten-grid, `false` = compacte lijst.
    #[serde(default = "default_true")]
    speler_kaarten: bool,
    /// Eenvoudige weergave (alleen dagelijkse tabs) i.p.v. volledig sysadmin/dev-menu.
    basis_modus: bool,
}

impl Default for Voorkeur {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            bron: Bron::default(),
            sporen: false,
            velden: false,
            token: None,
            taal: String::new(),
            nav_compact: false,
            thema: String::new(),
            look: String::new(),
            kleurthema: String::new(),
            overzicht_grid: Vec::new(),
            kleur_iconen: true,
            speler_kaarten: true,
            basis_modus: false,
        }
    }
}

pub enum Msg {
    Sos(u64, Res<Vec<SosTaak>>),
    SosActie(u64, Res<serde_json::Value>),
    Lifestates(Res<Vec<SpelerStatusRij>>),
    Checklists(Res<Vec<ChecklistItem>>),
    Status(Res<Status>),
    Setup(Res<SetupInfo>),
    Login(Res<serde_json::Value>),
    Users(Res<Vec<User>>),
    Clients(Res<Vec<ClientInfo>>),
    Euds(Res<Vec<Eud>>),
    Certs(Res<Vec<CertRow>>),
    Files(Res<Vec<FileRow>>),
    Plugins(Res<PluginOverzicht>),
    ApkGelezen(String, Res<Vec<u8>>),
    Tokens(Res<Vec<ApiToken>>),
    NewToken(Res<serde_json::Value>),
    Config(Res<Config>),
    ConfigSaved(Res<ConfigSaved>),
    Credentials(Res<Credentials>),
    Koppel(Res<Koppeling>),
    Bulk(Res<BulkResult>),
    SetupDone(Res<SetupDone>),
    PmrStatus(Res<PmrStatus>),
    Video(Res<VideoOverzicht>),
    Federatie(Res<Vec<FederatieLink>>),
    Mesh(Res<Vec<MeshStatus>>),
    MeshCore(u64, Res<Vec<MeshCoreStatus>>),
    Mumble(Res<MumbleStatus>),
    Team(Res<TeamOverzicht>),
    Kaarten(Res<Vec<KaartKit>>),
    Objecten(Res<serde_json::Value>),
    Recordings(Res<Vec<PmrRecording>>),
    Profielen(Res<Vec<Profiel>>),
    Blokkades(Res<Vec<Blokkade>>),
    TerugDagen(Res<Vec<TerugDag>>),
    TerugRijen(Res<Vec<TerugRij>>),
    /// Actie klaar: melding + daarna lijst `ververs` opnieuw ophalen.
    Done(String, Res<serde_json::Value>, Option<Tab>),
    /// Antwoord van een live GET-probe in de API-tab.
    ApiProbe(String, Res<serde_json::Value>),
    /// Open-Meteo actueel weerbericht voor het eerste veld (F10).
    Weer(String, Res<serde_json::Value>),
    /// GitHub Releases update-check (`GET /api/update`).
    UpdateInfo(Res<serde_json::Value>),
    /// Antwoord van `POST /api/gast` (tijdelijke gast-QR).
    GastCode(Res<serde_json::Value>),
    /// Antwoord van `POST /api/scripts/run` (Rhai).
    ScriptOut(Res<serde_json::Value>),
    /// Objecten voor de geopende Kaartpakket-viewer modal.
    KitViewerObjs(Res<serde_json::Value>),
    /// Inhoudslijst van een `.zip`-bestand in de Data Package-viewer modal.
    ZipEntries(Res<Vec<serde_json::Value>>),
    /// Eigen spelerprofiel (avatar, bio, replica, voorkeursrol).
    MijnProfiel(Res<SpelerProfiel>),
    MijnProfielOpgeslagen(Res<SpelerProfiel>),
    AvatarGelezen(String, Res<Vec<u8>>),
    /// Spelerprofiel van iemand anders (voor de profielkaart-modal).
    BekijkProfiel(Res<SpelerProfiel>),
    AlleSpelerProfielen(Res<Vec<SpelerProfiel>>),
    /// Account-aanvragen (admin-wachtrij).
    Aanvragen(Res<Vec<serde_json::Value>>),
    AanvraagKlaar(Res<serde_json::Value>),
    /// Rechtenmatrix per rol (`Instellingen → Rollen & rechten`).
    Rollen(Res<Vec<serde_json::Value>>),
    RollenOpgeslagen(Res<Vec<serde_json::Value>>),
}

enum Live {
    Uit,
    #[allow(dead_code)] // de zender moet blijven bestaan, anders sluit de verbinding
    Open(ewebsock::WsSender, ewebsock::WsReceiver),
    Weg(f64),
}

#[derive(Default)]
struct NieuweMarker {
    pos: Option<Position>,
    naam: String,
    soort: usize,
    opmerking: String,
}

const MARKERSOORTEN: [(&str, &str); 6] = [
    ("vijand", "a-h-G"),
    ("eigen", "a-f-G"),
    ("onbekend", "a-u-G"),
    ("doel (spot)", "b-m-p-s-m"),
    ("verzamelpunt", "b-m-p-w-GOTO"),
    ("gevaar", "a-h-G-I"),
];

pub struct App {
    pub net: Net<Msg>,
    rx: Receiver<Msg>,
    v: Voorkeur,
    pub status: Option<Status>,
    setup: Option<SetupInfo>,
    pub wizard: Option<Wizard>,
    login: (String, String),
    toasts: Vec<crate::stijl::Toast>,
    toast_id: u64,
    // live
    live: Live,
    beginstand: Option<Vec<Notice>>,
    laatste_live: f64,
    sos: Vec<SosTaak>,
    sos_nr: u64,
    sos_volgende: f64,
    sos_fout: bool,
    sos_bezig: bool,
    sos_wacht: bool,
    cmd_open: bool,
    lifestates: HashMap<String, SpelerStatus>,
    checklists: Vec<ChecklistItem>,
    checklist_nieuw: String,
    units: HashMap<String, CotNotice>,
    sporen: HashMap<String, Vec<[f64; 2]>>,
    chat: Vec<CotNotice>,
    clients_live: BTreeMap<u64, ClientInfo>,
    pmr_act: BTreeMap<u8, PmrActivity>,
    pmr_log: Vec<PmrActivity>,
    // kaart
    kaart: MapMemory,
    luchtfoto: HttpTiles,
    brt: HttpTiles,
    pub velden: Vec<Veld>,
    gekozen: Option<String>,
    nieuw: Option<NieuweMarker>,
    gecentreerd: bool,
    // lijsten
    users: Vec<User>,
    euds: Vec<Eud>,
    certs: Vec<CertRow>,
    files: Vec<FileRow>,
    plugins: PluginOverzicht,
    tokens: Vec<ApiToken>,
    config: Option<Config>,
    config_tekst: HashMap<&'static str, String>,
    nieuw_token: (String, Option<String>),
    pub credentials: Vec<Credentials>,
    /// Open venster "Telefoon koppelen" (QR's, link) en het gekozen tabblad (0 ATAK, 1 iTAK, 2 doorsturen).
    koppeling: Option<(Koppeling, u8)>,
    nieuwe_speler: NewUser,
    groepen_tekst: HashMap<String, String>,
    bulk: Option<Players>,
    vraag: Option<(String, String, Box<dyn Fn(&App)>)>,
    /// Open venster "naam wijzigen": (oude naam, nieuwe naam).
    hernoem: Option<(String, String)>,
    // commandopost
    chat_naar: Target,
    chat_tekst: String,
    omroep: (String, String, bool),
    // pmr
    pmr_status: Option<PmrStatus>,
    video: Option<VideoOverzicht>,
    video_ververst: f64,
    federatie: Vec<FederatieLink>,
    // kaartpakketten
    kaarten: Vec<KaartKit>,
    kaarten_ververs: f64,
    /// objecten van veldkits (kaart): opgehaald na inloggen
    veld_objecten: Vec<kaart::VeldObject>,
    objecten_gevraagd: bool,
    // meshtastic
    mesh: Option<Vec<MeshStatus>>,
    meshcore: Vec<MeshCoreStatus>,
    meshcore_request: u64,
    meshcore_next: f64,
    meshcore_error: bool,
    mesh_tekst: String,
    mesh_ververs: f64,
    mumble: Option<MumbleStatus>,
    mumble_ververs: f64,
    team: Option<TeamOverzicht>,
    team_ui: team::TeamUi,
    /// per gateway in de instellingen: [groepen, namen]
    mesh_cfg_tekst: Vec<[String; 2]>,
    /// apparaatprofielen (team/rol/callsign in ATAK)
    profielen: Vec<Profiel>,
    blokkades: Vec<Blokkade>,
    /// ⏪ terugkijken (kaart toont dan het verleden)
    terug: Option<terug::Terug>,
    /// 📏 meetstand: punten A en B
    meten: Option<(Option<walkers::Position>, Option<walkers::Position>)>,
    /// kaart volgt deze speler
    volg: Option<String>,
    /// chatberichten sinds het laatst kijken in Commandopost
    ongelezen: usize,
    /// per webhook: events, groepen (komma's)
    webhook_tekst: Vec<[String; 2]>,
    recordings: Vec<PmrRecording>,
    luister: Option<(ewebsock::WsSender, ewebsock::WsReceiver)>,
    luister_kanalen: Vec<u8>,
    volume: f32,
    player: Player,
    wachtwoord: (String, String),
    /// Where the Flows iframe goes this frame (set by the tab).
    flows_vak: Option<egui::Rect>,
    /// Mobiel: zwevend lagenpaneel op de kaart open of dicht.
    kaart_lagen_open: bool,
    /// Zoek- en sorteerstaat voor Spelers, Verbindingen en Commandopost.
    speler_zoek: String,
    speler_sort: (u8, bool),
    verb_zoek: String,
    cp_zoek: String,
    cp_filter: u8,
    /// Actieve chattab in Commandopost (`""` = Alle, `"__PRIVE__"` = Privé, anders groeps-/kamernaam).
    cp_tab: String,
    /// Laatst geziene berichtteller per chattab voor ongelezen-badges.
    cp_gezien: HashMap<String, usize>,
    api_docs: api_docs::ApiDocsUi,
    /// Schermvullende Wallboard-modus voor de commandopost-tv (F1).
    wallboard: bool,
    /// Laatst geladen/opgeslagen config voor de "niet opgeslagen"-balk (U7).
    config_opgeslagen: Option<Config>,
    /// Geschiedenis voor de notificatiebel rechtsboven (tijd, tekst, fout).
    melding_log: Vec<(String, String, bool)>,
    bel_open: bool,
    cert_zoek: String,
    cert_sort: (u8, bool),
    eud_sort: (u8, bool),
    bestand_zoek: String,
    /// Offline luchtfoto-tegels voor het eerste beschikbare veld-MBTiles (F2).
    offline_tegels: Option<(String, HttpTiles)>,
    /// Open-Meteo weerbericht: (veldnaam, "11°C · 0 mm · 12 km/u") (F10).
    weer: Option<(String, String)>,
    weer_gevraagd: bool,
    /// Laatste antwoord van `/api/update`.
    update_info: Option<serde_json::Value>,
    /// Wallboard-carrousel en custom pagina's (vertoon-stijl).
    wb: wallboard::WallboardUi,
    /// Visuele 16:9 Wallboard-UI-builder (vertoon-stijl).
    wb_builder: wallboard_builder::BuilderState,
    /// Actieve tab in Instellingen (0..=5).
    inst_tab: u8,
    /// Actieve pagina in de Documentatie-tab.
    doc_pagina: docs::DocPagina,
    /// Open gast-QR modal: (groep, code/path).
    gast_modal: Option<(String, Option<String>)>,
    /// Rhai script-editor in Instellingen → Scripts.
    script_code: String,
    script_out: String,
    /// Drag-and-drop team-/kantenbord in Spelers.
    team_bord_open: bool,
    /// Open viewers voor Kaartpakketten en Data Packages / bestanden.
    kit_viewer: Option<KaartKit>,
    kit_viewer_objs: Vec<kaart::VeldObject>,
    bestand_viewer: Option<FileRow>,
    zip_entries: Vec<(String, u64)>,
    /// Live Query-Builder modal (filtert live spelers + SurrealQL-export).
    qb: query_builder::QueryBuilder,
    /// Spelerprofiel (eigen bewerkkaart + profielkaart-modal).
    mijn_profiel: SpelerProfiel,
    profiel_open: Option<String>,
    profiel_bekijk: Option<SpelerProfiel>,
    speler_profielen: HashMap<String, SpelerProfiel>,
    aanvragen: Vec<serde_json::Value>,
    speler_open: Option<String>,
    /// Veldserver koppelen (code of adres, kant, deel posities met leiding).
    veld_koppel: (String, String, bool),
    rollen_data: Vec<serde_json::Value>,
    rollen_geladen: bool,
}

fn web_basis() -> String {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        if let Ok(o) = w.location().origin() {
            return o;
        }
    }
    "http://127.0.0.1:8080".into()
}

fn klok(rfc: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(rfc).map(|t| t.with_timezone(&chrono::Local).format("%H:%M:%S").to_string()).unwrap_or_default()
}

fn datum(rfc: &str) -> String {
    use chrono::Datelike;
    chrono::DateTime::parse_from_rfc3339(rfc)
        .map(|t| {
            let t = t.with_timezone(&chrono::Local);
            // jaartal alleen als het niet dit jaar is (bijv. "geldig tot")
            let f = if t.year() == chrono::Local::now().year() { "%d-%m %H:%M" } else { "%d-%m-%Y %H:%M" };
            t.format(f).to_string()
        })
        .unwrap_or_else(|_| rfc.to_string())
}

fn now_rfc() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn mesh_cfg_tekst(m: &Meshtastic) -> [String; 2] {
    [m.groups.join(", "), m.names.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n")]
}

const ATAK_TEAMS: [(&str, &str); 15] = [
    ("", "–"),
    ("Blue", "Blauw"),
    ("Red", "Rood"),
    ("Green", "Groen"),
    ("Yellow", "Geel"),
    ("Orange", "Oranje"),
    ("Purple", "Paars"),
    ("White", "Wit"),
    ("Cyan", "Cyaan"),
    ("Teal", "Teal"),
    ("Magenta", "Magenta"),
    ("Maroon", "Kastanje"),
    ("Dark Blue", "Donkerblauw"),
    ("Dark Green", "Donkergroen"),
    ("Brown", "Bruin"),
];
const ATAK_ROLLEN: [&str; 9] = ["", "Team Member", "Team Lead", "HQ", "Sniper", "Medic", "Forward Observer", "RTO", "K9"];

/// Teamkleur en rol van een profiel (uid `*`) kiezen; bij wijziging een PUT in `acties`.
fn profiel_keuzes(ui: &mut egui::Ui, profielen: &[Profiel], user: &str, acties: &mut Vec<(String, String, Option<serde_json::Value>, String)>) {
    let p = profielen.iter().find(|p| p.username == user && p.uid == "*").cloned().unwrap_or_else(|| Profiel { username: user.into(), uid: "*".into(), ..Default::default() });
    let mut n = p.clone();
    let label = ATAK_TEAMS.iter().find(|(e, nl)| e.eq_ignore_ascii_case(&n.team) || nl.eq_ignore_ascii_case(&n.team)).map(|x| t(x.1)).unwrap_or(n.team.as_str()).to_string();
    egui::ComboBox::from_id_salt(("pteam", user)).width(100.0).selected_text(label).show_ui(ui, |ui| {
        for (e, nl) in ATAK_TEAMS {
            ui.selectable_value(&mut n.team, e.to_string(), t(nl));
        }
    });
    egui::ComboBox::from_id_salt(("prol", user)).width(120.0).selected_text(if n.rol.is_empty() { "–" } else { n.rol.as_str() }).show_ui(ui, |ui| {
        for r in ATAK_ROLLEN {
            ui.selectable_value(&mut n.rol, r.to_string(), if r.is_empty() { "–" } else { r });
        }
    });
    if n != p {
        let wie = if user == "*" { t("iedereen").to_string() } else { user.to_string() };
        acties.push(("PUT".into(), "/api/profielen".into(), serde_json::to_value(&n).ok(), tf("ATAK-profiel {} opgeslagen", &[&wie])));
    }
}

fn volg_naam(units: &std::collections::HashMap<String, CotNotice>, uid: &str) -> String {
    units.get(uid).and_then(|c| c.callsign.clone()).unwrap_or_else(|| uid.to_string())
}

fn groepen(s: &str) -> Vec<String> {
    s.split(',').map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).collect()
}

fn rood() -> Color32 {
    Color32::from_rgb(240, 90, 90)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, basis: Option<String>) -> Self {
        let basis = basis.unwrap_or_else(web_basis).trim_end_matches('/').to_string();
        let mut v: Voorkeur = cc.storage.and_then(|s| eframe::get_value(s, "voorkeur")).unwrap_or(Voorkeur { sporen: true, velden: true, ..Default::default() });
        if v.taal.is_empty() {
            v.taal = if crate::i18n::browser_nederlands() { "nl".into() } else { "en".into() };
        }
        crate::i18n::zet_engels(v.taal == "en");
        crate::stijl::pas_toe(&cc.egui_ctx);
        crate::stijl::pas_look_en_thema(&cc.egui_ctx, &v.look, &v.kleurthema, &v.thema);
        crate::stijl::zet_kleur_iconen(&cc.egui_ctx, v.kleur_iconen);
        let (tx, rx) = channel();
        let mut net = Net::new(basis, tx, cc.egui_ctx.clone());
        net.token = v.token.clone();
        let mut kaart = MapMemory::default();
        let _ = kaart.set_zoom(8.0);
        let app = App {
            net,
            rx,
            v,
            status: None,
            setup: None,
            wizard: None,
            login: Default::default(),
            toasts: vec![],
            toast_id: 0,
            live: Live::Uit,
            beginstand: None,
            laatste_live: 0.0,
            sos: vec![],
            sos_nr: 0,
            sos_volgende: 0.0,
            sos_fout: false,
            sos_bezig: false,
            sos_wacht: false,
            cmd_open: false,
            lifestates: HashMap::new(),
            checklists: vec![],
            checklist_nieuw: String::new(),
            units: HashMap::new(),
            sporen: HashMap::new(),
            chat: vec![],
            clients_live: BTreeMap::new(),
            pmr_act: BTreeMap::new(),
            pmr_log: vec![],
            kaart,
            luchtfoto: HttpTiles::new(Pdok(Bron::Luchtfoto), cc.egui_ctx.clone()),
            brt: HttpTiles::new(Pdok(Bron::Kaart), cc.egui_ctx.clone()),
            velden: velden::laden(),
            gekozen: None,
            nieuw: None,
            gecentreerd: false,
            users: vec![],
            euds: vec![],
            certs: vec![],
            files: vec![],
            plugins: Default::default(),
            tokens: vec![],
            config: None,
            config_tekst: HashMap::new(),
            nieuw_token: Default::default(),
            credentials: vec![],
            koppeling: None,
            nieuwe_speler: NewUser { role: "user".into(), ..Default::default() },
            groepen_tekst: HashMap::new(),
            bulk: None,
            vraag: None,
            hernoem: None,
            chat_naar: Target::All,
            chat_tekst: String::new(),
            omroep: ("Ring The Bell".into(), String::new(), false),
            pmr_status: None,
            video: None,
            video_ververst: 0.0,
            federatie: vec![],
            mesh: None,
            meshcore: vec![],
            meshcore_request: 0,
            meshcore_next: 0.0,
            meshcore_error: false,
            kaarten: vec![],
            kaarten_ververs: 0.0,
            veld_objecten: vec![],
            objecten_gevraagd: false,
            mesh_tekst: String::new(),
            mesh_ververs: 0.0,
            mumble: None,
            mumble_ververs: 0.0,
            team: None,
            team_ui: Default::default(),
            mesh_cfg_tekst: vec![],
            profielen: vec![],
            blokkades: vec![],
            terug: None,
            meten: None,
            volg: None,
            ongelezen: 0,
            webhook_tekst: vec![],
            recordings: vec![],
            luister: None,
            luister_kanalen: vec![],
            volume: 1.0,
            player: Player::new(),
            wachtwoord: Default::default(),
            flows_vak: None,
            kaart_lagen_open: false,
            speler_zoek: String::new(),
            speler_sort: (0, true),
            verb_zoek: String::new(),
            cp_zoek: String::new(),
            cp_filter: 0,
            cp_tab: String::new(),
            cp_gezien: HashMap::new(),
            api_docs: Default::default(),
            wallboard: false,
            config_opgeslagen: None,
            melding_log: vec![],
            bel_open: false,
            cert_zoek: String::new(),
            cert_sort: (0, true),
            eud_sort: (0, true),
            bestand_zoek: String::new(),
            offline_tegels: None,
            weer: None,
            weer_gevraagd: false,
            update_info: None,
            wb: Default::default(),
            wb_builder: Default::default(),
            inst_tab: 0,
            doc_pagina: Default::default(),
            gast_modal: None,
            script_code: "set_var(\"status\", \"Spel actief\");\nlog(\"status = \" + get_var(\"status\"));".into(),
            script_out: String::new(),
            team_bord_open: false,
            kit_viewer: None,
            kit_viewer_objs: vec![],
            bestand_viewer: None,
            zip_entries: vec![],
            qb: Default::default(),
            mijn_profiel: Default::default(),
            profiel_open: None,
            profiel_bekijk: None,
            speler_profielen: HashMap::new(),
            aanvragen: vec![],
            speler_open: None,
            veld_koppel: (String::new(), "Blauw".into(), true),
            rollen_data: vec![],
            rollen_geladen: false,
        };
        app.net.get("/api/setup", Msg::Setup);
        app.net.get("/api/status", Msg::Status);
        app
    }

    /// Naam van deze server (instelling `web.naam`), standaard SkirmTAK.
    fn naam(&self) -> String {
        self.status.as_ref().map(|s| s.naam.clone()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "SkirmTAK".into())
    }

    /// Rechts in de bovenbalk: spelerinfo, SOS-badge, live-status en taalknop.
    fn statusbalk(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let en = self.v.taal == "en";
        if ui.small_button(if en { "🌐 EN" } else { "🌐 NL" }).on_hover_text(t("Taal: Nederlands / English")).clicked() {
            self.v.taal = if en { "nl".into() } else { "en".into() };
            crate::i18n::zet_engels(!en);
        }
        if let Some(s) = self.status.clone() {
            if let Some(me) = &s.me {
                let bel_icoon = egui_phosphor::regular::BELL;
                let bel_lbl = if self.melding_log.is_empty() { bel_icoon.to_string() } else { format!("{bel_icoon} {}", self.melding_log.len()) };
                if ui.small_button(bel_lbl).on_hover_text(t("Meldingen")).clicked() {
                    self.bel_open = !self.bel_open;
                }
                if !crate::stijl::smal(ui.ctx())
                    && ui.small_button(format!("{} Ctrl+K", egui_phosphor::regular::MAGNIFYING_GLASS)).on_hover_text(t("Snel zoeken (Ctrl+K)")).clicked()
                {
                    self.cmd_open = !self.cmd_open;
                }
                if !crate::stijl::smal(ui.ctx()) {
                    ui.label(RichText::new(&me.username).strong().color(p.tekst));
                }
                if me.is_viewer() {
                    crate::stijl::badge(ui, t("👁 kijken"), p.geel, p.accent_bg)
                        .on_hover_text(t("Je kunt alles bekijken, maar niets wijzigen."));
                }
                let live = self.live_actueel();
                let online = self.clients_live.len();
                let label = if live { tf("{} online", &[&online]) } else { t("Herstellen…").to_string() };
                ui.label(RichText::new(label).small().color(if live { p.zacht } else { p.geel }))
                    .on_hover_text(format!("{} · SkirmTAK v{}", s.hostname, s.version));
                crate::stijl::stip(ui, if live { p.groen } else { p.zacht }, 4.0);
                let sos = self.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).count();
                if sos > 0 {
                    let r = crate::stijl::badge(ui, &format!("⚠ {sos} SOS"), p.rood, p.rood_bg);
                    if self.admin() && ui.interact(r.rect, ui.scope_id().with("sos-klik"), egui::Sense::click()).clicked() {
                        self.v.tab = Tab::Commandopost;
                        self.ververs(Tab::Commandopost);
                    }
                }
            }
        }
    }

    fn me(&self) -> Option<&User> {
        self.status.as_ref().and_then(|s| s.me.as_ref())
    }

    fn admin(&self) -> bool {
        self.me().is_some_and(|u| u.can_view())
    }

    pub fn melden(&mut self, tekst: impl Into<String>, fout: bool, ctx: &egui::Context) {
        // foutmeldingen van de server komen in het Nederlands: vertalen als ze in de tabel staan
        let tekst = crate::i18n::t_dyn(&tekst.into());
        let start = ctx.input(|i| i.time);
        let duur = if fout { 10.0 } else { 4.5 };
        self.toast_id += 1;
        self.toasts.push(crate::stijl::Toast { id: self.toast_id, tekst: tekst.clone(), fout, start, eind: start + duur });
        if self.toasts.len() > 8 {
            self.toasts.remove(0);
        }
        let tijd = chrono::Local::now().format("%H:%M:%S").to_string();
        self.melding_log.insert(0, (tijd, tekst, fout));
        self.melding_log.truncate(40);
    }

    /// Actie met melding en daarna een tab verversen.
    pub fn actie(&self, method: &str, path: &str, body: Option<serde_json::Value>, wat: &str, ververs: Option<Tab>) {
        let wat = wat.to_string();
        let f = move |r: Res<serde_json::Value>| Msg::Done(wat, r, ververs);
        match method {
            "POST" => self.net.post(path, body.unwrap_or_default(), f),
            "PATCH" => self.net.patch(path, body.unwrap_or_default(), f),
            "PUT" => self.net.put(path, body.unwrap_or_default(), f),
            "DELETE" => self.net.delete(path, f),
            _ => self.net.get(path, f),
        }
    }

    fn ververs(&self, tab: Tab) {
        let n = &self.net;
        match tab {
            Tab::Overzicht => {
                n.get("/api/clients", Msg::Clients);
                n.get("/api/mesh", Msg::Mesh);
                n.get("/api/mumble", Msg::Mumble);
                n.get("/api/pmr/status", Msg::PmrStatus);
                n.get("/api/checklists", Msg::Checklists);
            }
            Tab::Verbindingen => {
                n.get("/api/federatie/status", Msg::Federatie);
                n.get("/api/clients", Msg::Clients);
                n.get("/api/euds", Msg::Euds);
                n.get("/api/blokkades", Msg::Blokkades);
            }
            Tab::Spelers => {
                n.get("/api/users", Msg::Users);
                n.get("/api/profielen", Msg::Profielen);
                n.get("/api/spelerprofielen", Msg::AlleSpelerProfielen);
                n.get("/api/lifestate", Msg::Lifestates);
                if self.me().is_some_and(|u| u.is_admin()) {
                    n.get("/api/aanvragen", Msg::Aanvragen);
                }
            }
            Tab::Certificaten => n.get("/api/certs", Msg::Certs),
            Tab::Bestanden => {
                n.get("/api/files", Msg::Files);
                n.get("/api/plugins", Msg::Plugins);
                n.get("/api/kaartpakketten", Msg::Kaarten);
            }
            Tab::Instellingen => {
                n.get("/api/config", Msg::Config);
                n.get("/api/update", Msg::UpdateInfo);
            }
            Tab::Api => n.get("/api/tokens", Msg::Tokens),
            Tab::Mesh => n.get("/api/mesh", Msg::Mesh),
            Tab::Spraak => n.get("/api/mumble", Msg::Mumble),
            Tab::Team => n.get("/api/team", Msg::Team),
            Tab::Video => n.get("/api/video", Msg::Video),
            Tab::Pmr => {
                n.get("/api/pmr/status", Msg::PmrStatus);
                n.get("/api/pmr/recordings", Msg::Recordings);
            }
            Tab::Commandopost => {
                n.get("/api/euds", Msg::Euds);
                n.get("/api/users", Msg::Users);
            }
            _ => {}
        }
    }

    fn live_actueel(&self) -> bool {
        matches!(self.live, Live::Open(..)) && self.beginstand.is_none()
    }

    fn verbind_live(&mut self, ctx: &egui::Context) {
        let ctx2 = ctx.clone();
        self.beginstand = Some(Vec::new());
        self.laatste_live = ctx.input(|i| i.time);
        self.live = match ewebsock::connect_with_wakeup(self.net.ws_url("/api/live?snapshot=1"), ewebsock::Options::default(), move || ctx2.request_repaint()) {
            Ok((s, r)) => Live::Open(s, r),
            Err(_) => Live::Weg(ctx.input(|i| i.time) + 3.0),
        };
    }

    fn verwerk_notice(&mut self, n: Notice) {
        match n {
            Notice::Cot(c) => {
                if c.cot_type == "t-x-d-d" {
                    for l in &c.links {
                        self.units.remove(l);
                    }
                    return;
                }
                if c.chat.is_some() || c.cot_type.starts_with("b-t-f") {
                    if self.chat.iter().rev().any(|old| old == &c) { return; }
                    if self.v.tab != Tab::Commandopost {
                        self.ongelezen += 1;
                    }
                    self.chat.push(c);
                    if self.chat.len() > 500 {
                        self.chat.remove(0);
                    }
                    return;
                }
                if c.cot_type.starts_with("t-x") {
                    return;
                }
                if kaart::is_speler(&c) {
                    let sp = self.sporen.entry(c.uid.clone()).or_default();
                    if sp.last().is_none_or(|l| (l[0] - c.lon).abs() > 1e-6 || (l[1] - c.lat).abs() > 1e-6) {
                        sp.push([c.lon, c.lat]);
                        if sp.len() > 300 {
                            sp.remove(0);
                        }
                    }
                }
                if !self.gecentreerd && kaart::is_speler(&c) {
                    self.gecentreerd = true;
                    self.kaart.center_at(kaart::positie(c.lat, c.lon));
                    let _ = self.kaart.set_zoom(16.0);
                }
                self.units.insert(c.uid.clone(), c);
            }
            Notice::Connected { client } => {
                self.clients_live.insert(client.id, client);
            }
            Notice::Disconnected { id, .. } => {
                self.clients_live.remove(&id);
            }
            Notice::Pmr(p) => {
                if !p.active {
                    self.pmr_log.insert(0, p.clone());
                    self.pmr_log.truncate(200);
                }
                self.pmr_act.insert(p.channel, p);
            }
        }
    }

    fn verwerk(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Sos(nr, r) => {
                    if nr == self.sos_nr {
                        self.sos_wacht = false;
                        self.sos_fout = r.is_err();
                        if let Ok(v) = r { self.sos = v; }
                    }
                }
                Msg::Lifestates(Ok(rows)) => {
                    self.lifestates = rows.into_iter().map(|r| (r.username, r.status)).collect();
                }
                Msg::Lifestates(Err(_)) => {}
                Msg::Checklists(Ok(items)) => {
                    self.checklists = items;
                }
                Msg::Checklists(Err(_)) => {}
                Msg::SosActie(nr, r) => {
                    if nr == self.sos_nr {
                        self.sos_bezig = false;
                        self.sos_volgende = 0.0;
                        self.sos_fout = true;
                        match r {
                            Ok(_) => self.melden(t("SOS-taak bijgewerkt"), false, ctx),
                            Err(e) => self.melden(e, true, ctx),
                        }
                    }
                }
                Msg::Status(Ok(s)) => {
                    let ingelogd = s.me.is_some();
                    if !self.gecentreerd {
                        if let Some(f) = s.fields.first() {
                            self.kaart.center_at(kaart::positie(f.lat, f.lon));
                            let _ = self.kaart.set_zoom(f.zoom);
                        }
                    }
                    if !self.weer_gevraagd {
                        if let Some(f) = s.fields.first() {
                            self.weer_gevraagd = true;
                            let url = format!(
                                "https://api.open-meteo.com/v1/forecast?latitude={:.5}&longitude={:.5}&current=temperature_2m,precipitation,wind_speed_10m",
                                f.lat, f.lon
                            );
                            let naam = f.name.clone();
                            let (tx, ctx2) = self.net.inbox();
                            ehttp::fetch(ehttp::Request::get(url), move |r| {
                                let res = r.and_then(|resp| resp.json::<serde_json::Value>().map_err(|e| e.to_string()));
                                let _ = tx.send(Msg::Weer(naam, res));
                                ctx2.request_repaint();
                            });
                        }
                    }
                    self.status = Some(s);
                    if ingelogd && !self.objecten_gevraagd && self.admin() {
                        self.objecten_gevraagd = true;
                        self.net.get("/api/kaartpakketten", Msg::Kaarten);
                    }
                    if ingelogd && matches!(self.live, Live::Uit) {
                        self.verbind_live(ctx);
                        let tab = self.v.tab;
                        self.ververs(tab);
                    }
                }
                Msg::Status(Err(e)) => self.melden(tf("server onbereikbaar: {}", &[&e]), true, ctx),
                Msg::Setup(Ok(s)) => {
                    if s.needed && self.wizard.is_none() {
                        self.wizard = Some(Wizard::new(&s));
                    }
                    self.setup = Some(s);
                }
                Msg::Setup(Err(_)) => {}
                Msg::Login(Ok(v)) => {
                    self.net.token = v.get("token").and_then(|t| t.as_str()).map(str::to_string);
                    self.v.token = self.net.token.clone();
                    self.login.1.clear();
                    self.net.get("/api/status", Msg::Status);
                }
                Msg::Login(Err(e)) => self.melden(e, true, ctx),
                Msg::SetupDone(Ok(d)) => {
                    self.net.token = Some(d.token.clone());
                    self.v.token = Some(d.token);
                    if let Some(w) = &mut self.wizard {
                        w.klaar(d.players, d.restart_needed);
                    }
                    self.net.get("/api/status", Msg::Status);
                }
                Msg::SetupDone(Err(e)) => {
                    if let Some(w) = &mut self.wizard {
                        w.fout = Some(e);
                    }
                }
                Msg::TerugDagen(r) => match r {
                    Ok(d) => {
                        if let Some(t) = &mut self.terug {
                            t.laden = false;
                            t.dagen = d;
                        }
                        // meteen de laatste dag
                        if self.terug.as_ref().is_some_and(|t| t.dag.is_none() && !t.dagen.is_empty()) {
                            self.terug_dag(0);
                        }
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::TerugRijen(r) => match r {
                    Ok(v) => self.terug_rijen(v),
                    Err(e) => {
                        if let Some(t) = &mut self.terug {
                            t.laden = false;
                        }
                        self.melden(e, true, ctx)
                    }
                },
                Msg::Blokkades(r) => match r {
                    Ok(b) => self.blokkades = b,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Profielen(r) => match r {
                    Ok(p) => self.profielen = p,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Users(r) => match r {
                    Ok(u) => {
                        self.groepen_tekst = u.iter().map(|u| (u.username.clone(), u.groups.join(", "))).collect();
                        self.users = u;
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Clients(r) => match r {
                    Ok(c) => self.clients_live = c.into_iter().map(|c| (c.id, c)).collect(),
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Euds(r) => match r {
                    Ok(e) => self.euds = e,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Certs(r) => match r {
                    Ok(c) => self.certs = c,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Files(r) => match r {
                    Ok(f) => self.files = f,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Plugins(r) => match r {
                    Ok(p) => self.plugins = p,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::ApkGelezen(naam, r) => match r {
                    Ok(b) => {
                        self.melden(tf("{} wordt geüpload …", &[&naam]), false, ctx);
                        let wat = tf("plugin {} staat op de server", &[&naam]);
                        self.net.post_bytes("/api/plugins/apk", b, "application/vnd.android.package-archive", move |r: Res<serde_json::Value>| Msg::Done(wat, r, Some(Tab::Bestanden)));
                    }
                    Err(e) => self.melden(format!("{naam}: {e}"), true, ctx),
                },
                Msg::Tokens(r) => match r {
                    Ok(t) => self.tokens = t,
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::NewToken(r) => match r {
                    Ok(v) => {
                        self.nieuw_token.1 = v.get("token").and_then(|t| t.as_str()).map(str::to_string);
                        self.ververs(Tab::Api);
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Config(r) => match r {
                    Ok(c) => {
                        self.config_tekst.insert("extra_names", c.extra_names.join(", "));
                        self.config_tekst.insert("mumble_kanalen", c.mumble.kanalen.join(", "));
                        self.config_tekst.insert("welkom", c.welkom.iter().map(|(g, t)| format!("{g} = {t}")).collect::<Vec<_>>().join("\n"));
                        self.config_tekst.insert("channels", c.pmr.channels.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", "));
                        self.mesh_cfg_tekst = c.meshtastic.iter().map(mesh_cfg_tekst).collect();
                        self.webhook_tekst = c.webhooks.iter().map(|w| [w.events.join(", "), w.groups.join(", ")]).collect();
                        self.config_opgeslagen = Some(c.clone());
                        self.config = Some(c);
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::ConfigSaved(r) => match r {
                    Ok(s) => {
                        self.melden(s.message, false, ctx);
                        self.config_opgeslagen = self.config.clone();
                        self.net.get("/api/status", Msg::Status);
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Koppel(r) => match r {
                    Ok(k) => self.koppeling = Some((k, 0)),
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Credentials(r) => match r {
                    Ok(c) => {
                        self.credentials.push(c);
                        self.ververs(Tab::Spelers);
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Bulk(r) => match r {
                    Ok(b) => {
                        if !b.errors.is_empty() {
                            self.melden(b.errors.join("; "), true, ctx);
                        }
                        self.credentials.extend(b.created);
                        self.bulk = None;
                        self.ververs(Tab::Spelers);
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Kaarten(r) => match r {
                    Ok(k) => {
                        if self.veld_objecten.is_empty() {
                            for kit in k.iter().filter(|k| k.volledig) {
                                self.net.get(&format!("/api/kaartpakketten/{}/objecten", kit.slug), Msg::Objecten);
                            }
                        }
                        self.kaarten = k;
                    }
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Objecten(r) => {
                    if let Ok(g) = r {
                        self.veld_objecten.extend(kaart::veld_objecten(&g));
                    }
                }
                Msg::ApiProbe(pad, r) => {
                    self.api_docs.bezig = None;
                    let res = r.map(|v| serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string()));
                    self.api_docs.uitkomst = Some((pad, res));
                }
                Msg::Weer(naam, Ok(v)) => {
                    if let (Some(temp), Some(rain), Some(wind)) = (
                        v["current"]["temperature_2m"].as_f64(),
                        v["current"]["precipitation"].as_f64(),
                        v["current"]["wind_speed_10m"].as_f64(),
                    ) {
                        self.weer = Some((naam, format!("{temp:.0}°C · {rain:.1} mm · {wind:.0} km/u")));
                    }
                }
                Msg::Weer(_, Err(_)) => {}
                Msg::UpdateInfo(Ok(v)) => self.update_info = Some(v),
                Msg::UpdateInfo(Err(_)) => {}
                Msg::GastCode(Ok(v)) => {
                    let path = v["path"].as_str().unwrap_or("").to_string();
                    let groep = v["groep"].as_str().unwrap_or("Blauw").to_string();
                    self.gast_modal = Some((groep, Some(path)));
                }
                Msg::GastCode(Err(e)) => self.melden(e, true, ctx),
                Msg::ScriptOut(Ok(v)) => {
                    self.script_out = v["output"].as_str().unwrap_or("ok").to_string();
                }
                Msg::ScriptOut(Err(e)) => {
                    self.script_out = format!("Fout: {e}");
                }
                Msg::KitViewerObjs(Ok(g)) => {
                    self.kit_viewer_objs = kaart::veld_objecten(&g);
                }
                Msg::KitViewerObjs(Err(_)) => {}
                Msg::ZipEntries(Ok(v)) => {
                    self.zip_entries = v
                        .into_iter()
                        .filter(|e| e["is_dir"].as_bool() != Some(true))
                        .map(|e| (e["name"].as_str().unwrap_or("?").to_string(), e["size"].as_u64().unwrap_or(0)))
                        .collect();
                }
                Msg::ZipEntries(Err(_)) => self.zip_entries.clear(),
                Msg::MijnProfiel(Ok(p)) => {
                    self.mijn_profiel = p;
                }
                Msg::MijnProfiel(Err(_)) => {}
                Msg::MijnProfielOpgeslagen(Ok(p)) => {
                    self.mijn_profiel = p;
                    self.melden(t("profiel opgeslagen"), false, ctx);
                }
                Msg::MijnProfielOpgeslagen(Err(e)) => self.melden(&e, true, ctx),
                Msg::AvatarGelezen(naam, Ok(bytes)) => {
                    if bytes.len() > 1_048_576 {
                        self.melden(t("foto is groter dan 1 MB"), true, ctx);
                    } else {
                        let low = naam.to_lowercase();
                        let mime = if low.ends_with(".png") {
                            "image/png"
                        } else if low.ends_with(".webp") {
                            "image/webp"
                        } else {
                            "image/jpeg"
                        };
                        self.net.post_bytes("/api/me/avatar", bytes, mime, Msg::MijnProfielOpgeslagen);
                    }
                }
                Msg::AvatarGelezen(_, Err(e)) => self.melden(&e, true, ctx),
                Msg::BekijkProfiel(Ok(p)) => {
                    self.profiel_bekijk = Some(p);
                }
                Msg::BekijkProfiel(Err(_)) => {}
                Msg::AlleSpelerProfielen(Ok(list)) => {
                    self.speler_profielen = list.into_iter().map(|p| (p.username.clone(), p)).collect();
                }
                Msg::AlleSpelerProfielen(Err(_)) => {}
                Msg::Aanvragen(Ok(v)) => {
                    self.aanvragen = v;
                }
                Msg::Aanvragen(Err(_)) => {}
                Msg::AanvraagKlaar(Ok(v)) => {
                    if let (Some(u), Some(pw)) = (v["username"].as_str(), v["password"].as_str()) {
                        self.melden(&format!("Account '{u}' aangemaakt · wachtwoord: {pw}"), false, ctx);
                        ctx.copy_text(format!("{u} / {pw}"));
                    } else {
                        self.melden(t("aanvraag bijgewerkt"), false, ctx);
                    }
                    self.ververs(Tab::Spelers);
                }
                Msg::AanvraagKlaar(Err(e)) => self.melden(&e, true, ctx),
                Msg::Rollen(Ok(v)) => self.rollen_data = v,
                Msg::Rollen(Err(_)) => {}
                Msg::RollenOpgeslagen(Ok(v)) => {
                    self.rollen_data = v;
                    self.melden(t("rolrechten opgeslagen"), false, ctx);
                }
                Msg::RollenOpgeslagen(Err(e)) => self.melden(&e, true, ctx),
                Msg::Team(r) => match r {
                    Ok(t) => self.team = Some(t),
                    Err(e) => self.melden(format!("team: {e}"), true, ctx),
                },
                Msg::Mumble(r) => {
                    if let Ok(m) = r {
                        self.mumble = Some(m);
                    }
                }
                Msg::MeshCore(seq, result) => {
                    if seq == self.meshcore_request && self.me().is_some_and(User::is_admin) {
                        self.meshcore_error = result.is_err();
                        self.meshcore = result.unwrap_or_default();
                    }
                }
                Msg::Mesh(r) => match r {
                    Ok(m) => self.mesh = Some(m),
                    Err(e) => self.melden(e, true, ctx),
                },
                Msg::Federatie(r) => {
                    if let Ok(f) = r {
                        self.federatie = f;
                    }
                }
                Msg::Video(r) => match r {
                    Ok(v) => self.video = Some(v),
                    Err(e) => self.melden(format!("video: {e}"), true, ctx),
                },
                Msg::PmrStatus(r) => {
                    if let Ok(s) = r {
                        self.pmr_status = Some(s);
                    }
                }
                Msg::Recordings(r) => {
                    if let Ok(s) = r {
                        self.recordings = s;
                    }
                }
                Msg::Done(wat, r, tab) => {
                    match r {
                        Ok(_) => self.melden(wat, false, ctx),
                        Err(e) => self.melden(format!("{wat}: {e}"), true, ctx),
                    }
                    if let Some(t) = tab {
                        self.ververs(t);
                    }
                }
            }
        }

        // live stroom
        let nu = ctx.input(|i| i.time);
        let mut events = vec![];
        let mut weg = false;
        if let Live::Open(_, r) = &self.live {
            while let Some(e) = r.try_recv() {
                match e {
                    ewebsock::WsEvent::Message(ewebsock::WsMessage::Text(t)) => events.push(t),
                    ewebsock::WsEvent::Error(_) | ewebsock::WsEvent::Closed => weg = true,
                    _ => {}
                }
            }
        }
        for text in events {
            self.laatste_live = nu;
            if text == LIVE_HEARTBEAT { continue; }
            if text == LIVE_READY {
                if let Some(snapshot) = self.beginstand.take() {
                    // Laat de oude kaart staan tot alle onderdelen binnen zijn.
                    self.units.clear();
                    self.clients_live.clear();
                    self.chat.clear();
                    self.sporen.clear();
                    self.pmr_act.clear();
                    self.ongelezen = 0;
                    for n in snapshot { self.verwerk_notice(n); }
                    self.ongelezen = 0;
                }
            } else if let Ok(n) = serde_json::from_str::<Notice>(&text) {
                if let Some(snapshot) = &mut self.beginstand {
                    snapshot.push(n);
                } else {
                    self.verwerk_notice(n);
                }
            } else {
                weg = true;
                break;
            }
        }
        if matches!(self.live, Live::Open(..)) && nu - self.laatste_live > 35.0 { weg = true; }
        if weg {
            self.beginstand = None;
            self.live = Live::Weg(nu + 3.0);
        }
        if let Live::Weg(t) = self.live {
            if nu > t && self.me().is_some() {
                self.verbind_live(ctx);
            }
        }
        // PMR-audio
        let mut stop = false;
        if let Some((_, r)) = &self.luister {
            while let Some(e) = r.try_recv() {
                match e {
                    ewebsock::WsEvent::Message(ewebsock::WsMessage::Binary(b)) if b.len() > 1 => {
                        let pcm: Vec<i16> = b[1..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                        self.player.play(&pcm, self.volume);
                    }
                    ewebsock::WsEvent::Error(_) | ewebsock::WsEvent::Closed => stop = true,
                    _ => {}
                }
            }
        }
        if stop {
            self.luister = None;
        }
    }

    fn uitloggen(&mut self) {
        self.meshcore_request += 1;
        self.meshcore.clear();
        self.meshcore_error = false;
        self.meshcore_next = 0.0;
        self.sos_nr += 1;
        self.sos.clear();
        self.sos_wacht = false;
        self.sos_bezig = false;
        self.sos_fout = false;
        self.sos_volgende = 0.0;
        self.actie("POST", "/api/logout", None, t("uitgelogd"), None);
        self.net.token = None;
        self.v.token = None;
        self.live = Live::Uit;
        self.beginstand = None;
        self.chat.clear();
        self.sporen.clear();
        self.clients_live.clear();
        self.ongelezen = 0;
        self.gecentreerd = false;
        self.units.clear();
        if let Some(s) = &mut self.status {
            s.me = None;
        }
    }

    // ================= schermen =================

    fn login_scherm(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let max_w = (ui.available_width() - 32.0).clamp(240.0, 360.0);
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.14).clamp(28.0, 110.0));
            egui::Frame::new()
                .fill(p.vlak)
                .stroke(egui::Stroke::new(1.0, p.rand))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(24))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(max_w);
                    ui.vertical_centered(|ui| {
                        let naam = self.naam();
                        if naam == "SkirmTAK" {
                            let mut job = egui::text::LayoutJob::default();
                            let font = egui::FontId::proportional(30.0);
                            job.append("SKIRM", 0.0, egui::TextFormat { font_id: font.clone(), color: p.tekst, ..Default::default() });
                            job.append("TAK", 0.0, egui::TextFormat { font_id: font, color: p.accent, ..Default::default() });
                            ui.label(job);
                        } else {
                            ui.heading(RichText::new(naam).size(28.0).strong().color(p.tekst));
                        }
                        ui.label(RichText::new(t("TAK-server")).small().color(p.zacht));
                        ui.add_space(8.0);
                        let modus = &mut self.v.thema;
                        let naam = match modus.as_str() {
                            "licht" => "Licht",
                            "zachtgrijs" => "Zachtgrijs",
                            "systeem" => "Systeem",
                            _ => "Donker",
                        };
                        egui::ComboBox::from_id_salt("login-modus")
                            .selected_text(format!("{}: {}", t("Modus"), t(naam)))
                            .show_ui(ui, |ui| {
                                for (id, label) in [("donker", "Donker"), ("licht", "Licht"), ("zachtgrijs", "Zachtgrijs"), ("systeem", "Systeem")] {
                                    if ui.selectable_label(naam == label, t(label)).clicked() {
                                        *modus = id.into();
                                        crate::stijl::pas_look_en_thema(ui.ctx(), &self.v.look, &self.v.kleurthema, modus);
                                    }
                                }
                            });
                        ui.add_space(18.0);
                        ui.add(egui::TextEdit::singleline(&mut self.login.0).hint_text(t("gebruikersnaam")).desired_width(f32::INFINITY));
                        ui.add_space(6.0);
                        let r = ui.add(egui::TextEdit::singleline(&mut self.login.1).hint_text(t("wachtwoord")).password(true).desired_width(f32::INFINITY));
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(10.0);
                        let knop = fastframe_ui::Button::primary(t("Inloggen"));
                        if ui.add_sized(egui::vec2(max_w, 36.0), knop).clicked() || enter {
                            self.net.post("/api/login", LoginRequest { username: self.login.0.trim().to_lowercase(), password: self.login.1.clone() }, Msg::Login);
                        }
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            if ui.add(egui::Button::new(RichText::new(t("Nog geen account? Vraag er een aan")).color(p.zacht)).frame(false)).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/aanvraag", self.net.basis)));
                            }
                        });
                        if let Some(h) = self.status.as_ref().map(|s| s.login_hint.clone()).filter(|h| !h.is_empty()) {
                            ui.add_space(10.0);
                            ui.label(RichText::new(h).color(if p.donker { p.groen } else { p.tekst }));
                        }
                        if self.setup.as_ref().is_some_and(|s| s.needed) {
                            ui.add_space(8.0);
                            if ui.button(t("🧭 Installatie starten")).clicked() {
                                self.wizard = self.setup.as_ref().map(Wizard::new);
                            }
                        }
                    });
                });
        });
    }

    fn kaart_tab(&mut self, ui: &mut egui::Ui) {
        let nu = match &self.terug {
            Some(t) if !t.rijen.is_empty() => terug::rfc(t.t),
            _ => now_rfc(),
        };
        let (mut klik, mut rechts, mut meet_klik) = (None, None, None);
        // speler volgen
        let volg_units = self.terug.as_ref().map(|t| &t.units).unwrap_or(&self.units);
        if let Some(c) = self.volg.as_ref().and_then(|u| volg_units.get(u)) {
            self.kaart.center_at(kaart::positie(c.lat, c.lon));
        }
        let (units, sporen) = match &self.terug {
            Some(t) => (&t.units, &t.sporen),
            None => (&self.units, &self.sporen),
        };
        let lagen = Lagen {
            units,
            meshcore: if self.terug.is_none() && self.me().is_some_and(User::is_admin) { &self.meshcore } else { &[] },
            sporen,
            velden: &self.velden,
            objecten: &self.veld_objecten,
            toon_velden: self.v.velden,
            toon_sporen: self.v.sporen,
            toon_heatmap: self.terug.as_ref().is_some_and(|t| t.heatmap),
            nu,
            tijd: ui.input(|i| i.time),
            gekozen: self.gekozen.clone(),
            meten: self.meten,
            meet_klik: &mut meet_klik,
            klik: &mut klik,
            rechts: &mut rechts,
        };
        let midden = kaart::positie(52.13, 5.29);
        let offline_slug = self.kaarten.iter().find(|k| k.luchtfoto.aanwezig).map(|k| k.slug.clone());
        if let Some(slug) = &offline_slug {
            if self.offline_tegels.as_ref().is_none_or(|(s, _)| s != slug) {
                self.offline_tegels = Some((
                    slug.clone(),
                    HttpTiles::new(kaart::VeldTegels { basis: self.net.basis.clone(), slug: slug.clone() }, ui.ctx().clone()),
                ));
            }
        }
        let tegels = match self.v.bron {
            Bron::Luchtfoto => &mut self.luchtfoto,
            Bron::Kaart => &mut self.brt,
            Bron::Offline => match &mut self.offline_tegels {
                Some((_, t)) => t,
                None => &mut self.luchtfoto,
            },
        };
        ui.add(Map::new(Some(tegels), &mut self.kaart, midden).with_plugin(lagen));
        let rect = ui.min_rect();
        let admin = self.admin();
        let velden_cfg = self.status.as_ref().map(|s| s.fields.clone()).unwrap_or_default();
        let mut naar: Option<(f64, f64, f64)> = None;
        let smal = crate::stijl::smal(ui.ctx());
        let p = crate::stijl::Palet::van(ui);
        egui::Area::new(egui::Id::unique("kaartknoppen")).fixed_pos(rect.left_top() + egui::vec2(8.0, 8.0)).show(ui.ctx(), |ui| {
            let max_w = (rect.width() - 16.0).max(200.0);
            egui::Frame::popup(ui.style())
                .fill(p.vlak)
                .stroke(egui::Stroke::new(1.0, p.rand))
                .inner_margin(6)
                .corner_radius(egui::CornerRadius::same(p.radius))
                .show(ui, |ui| {
                ui.set_max_width(max_w);
                if smal {
                    ui.horizontal(|ui| {
                        let label = if self.kaart_lagen_open { format!("✕ {}", t("Lagen")) } else { format!("⚙ {}", t("Lagen")) };
                        if ui.selectable_label(self.kaart_lagen_open, RichText::new(label).strong()).clicked() {
                            self.kaart_lagen_open = !self.kaart_lagen_open;
                        }
                        ui.selectable_value(&mut self.v.bron, Bron::Luchtfoto, t("luchtfoto"));
                        ui.selectable_value(&mut self.v.bron, Bron::Kaart, t("kaart"));
                    });
                    if self.kaart_lagen_open {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            crate::stijl::schakelaar(ui, &mut self.v.sporen, t("sporen"));
                            crate::stijl::schakelaar(ui, &mut self.v.velden, t("airsoftvelden"));
                        });
                        egui::ComboBox::from_id_salt("naar-veld-m").selected_text(t("ga naar veld…")).width((max_w - 20.0).min(260.0)).show_ui(ui, |ui| {
                            for f in &velden_cfg {
                                if ui.button(&f.name).clicked() {
                                    naar = Some((f.lat, f.lon, f.zoom));
                                    self.kaart_lagen_open = false;
                                }
                            }
                            ui.separator();
                            for v in self.velden.iter().filter(|v| v.actief()) {
                                if ui.button(format!("{} ({})", v.naam, v.plaats)).on_hover_text(&v.website).clicked() {
                                    naar = Some((v.lat, v.lon, 16.0));
                                    self.kaart_lagen_open = false;
                                }
                            }
                        });
                        if admin {
                            ui.horizontal_wrapped(|ui| {
                                if self.terug.is_none() && ui.button(t("⏪ terugkijken")).clicked() {
                                    self.terug_aan();
                                    self.kaart_lagen_open = false;
                                }
                                if ui.selectable_label(self.meten.is_some(), t("📏 meten")).clicked() {
                                    self.meten = if self.meten.is_some() { None } else { Some((None, None)) };
                                    self.kaart_lagen_open = false;
                                }
                            });
                        }
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut self.v.bron, Bron::Luchtfoto, t("luchtfoto"));
                        ui.selectable_value(&mut self.v.bron, Bron::Kaart, t("kaart"));
                        if offline_slug.is_some() {
                            ui.selectable_value(&mut self.v.bron, Bron::Offline, t("offline"));
                        }
                        ui.separator();
                        crate::stijl::schakelaar(ui, &mut self.v.sporen, t("sporen"));
                        crate::stijl::schakelaar(ui, &mut self.v.velden, t("airsoftvelden"));
                        ui.separator();
                        egui::ComboBox::from_id_salt("naar-veld").selected_text(t("ga naar veld…")).show_ui(ui, |ui| {
                            for f in &velden_cfg {
                                if ui.button(&f.name).clicked() {
                                    naar = Some((f.lat, f.lon, f.zoom));
                                }
                            }
                            ui.separator();
                            for v in self.velden.iter().filter(|v| v.actief()) {
                                if ui.button(format!("{} ({})", v.naam, v.plaats)).on_hover_text(&v.website).clicked() {
                                    naar = Some((v.lat, v.lon, 16.0));
                                }
                            }
                        });
                        if admin {
                            ui.separator();
                            if self.terug.is_none() && ui.button(t("⏪ terugkijken")).on_hover_text(t("Een speldag opnieuw afspelen; sporen als GPX")).clicked() {
                                self.terug_aan();
                            }
                            if ui.selectable_label(self.meten.is_some(), t("📏 meten")).on_hover_text(t("Klik punt A en punt B: afstand en richting (ware noord). Nog een klik begint opnieuw.")).clicked() {
                                self.meten = if self.meten.is_some() { None } else { Some((None, None)) };
                            }
                            ui.label(RichText::new(t("rechtsklik: marker of aanwijzen")).small().color(p.zacht));
                        }
                    });
                }
            });
        });
        if let Some((la, lo, z)) = naar {
            self.kaart.center_at(kaart::positie(la, lo));
            let _ = self.kaart.set_zoom(z);
        }
        if let Some(uid) = klik {
            self.gekozen = Some(uid);
        }
        if let (Some(p), Some(m)) = (meet_klik, self.meten.as_mut()) {
            *m = match *m {
                (Some(a), None) => (Some(a), Some(p)),
                _ => (Some(p), None),
            };
        }
        if let Some(uid) = self.volg.clone() {
            let naam = volg_naam(&self.units, &uid);
            egui::Area::new(egui::Id::unique("volgt")).fixed_pos(rect.center_top() + egui::vec2(-80.0, 52.0)).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).inner_margin(4).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tf("🎯 volgt {}", &[&naam]));
                        if ui.small_button("✕").clicked() {
                            self.volg = None;
                        }
                    });
                });
            });
        }
        // Grote zoomknoppen rechtsonder (fijn op telefoon/touchscreen).
        egui::Area::new(egui::Id::unique("kaart-zoom")).fixed_pos(rect.right_bottom() + egui::vec2(-52.0, -96.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(4).corner_radius(egui::CornerRadius::same(8)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if ui.add(egui::Button::new(RichText::new("+").size(20.0).strong()).min_size(egui::vec2(34.0, 34.0))).clicked() {
                    let _ = self.kaart.zoom_in();
                }
                if ui.add(egui::Button::new(RichText::new("−").size(20.0).strong()).min_size(egui::vec2(34.0, 34.0))).clicked() {
                    let _ = self.kaart.zoom_out();
                }
            });
        });
        if self.terug.is_some() {
            self.terug_paneel(ui, rect);
        }
        if let (Some(pos), true) = (rechts, admin && self.terug.is_none()) {
            self.nieuw = Some(NieuweMarker { pos: Some(pos), ..Default::default() });
        }
        // details van de gekozen eenheid
        let units = self.terug.as_ref().map(|t| &t.units).unwrap_or(&self.units);
        if let Some(c) = self.gekozen.as_ref().and_then(|u| units.get(u)).cloned() {
            let w = (rect.width() - 16.0).clamp(200.0, 270.0);
            egui::Area::new(egui::Id::unique("detail")).fixed_pos(rect.right_top() + egui::vec2(-w - 20.0, if smal { 56.0 } else { 8.0 })).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).inner_margin(8).corner_radius(egui::CornerRadius::same(8)).show(ui, |ui| {
                    ui.set_width(w);
                    ui.horizontal(|ui| {
                        ui.strong(c.callsign.as_deref().unwrap_or(&c.uid));
                        if ui.small_button("✕").clicked() {
                            self.gekozen = None;
                        }
                    });
                    ui.label(RichText::new(&c.cot_type).monospace().weak());
                    if let Some(t) = &c.team {
                        ui.label(format!("team {t} · {}", c.role.as_deref().unwrap_or("")));
                    }
                    ui.label(format!("{:.5}, {:.5}", c.lat, c.lon));
                    ui.label(tf("laatst {} · verloopt {}", &[&klok(&c.time), &klok(&c.stale)]));
                    if let Some(s) = &c.sender {
                        ui.label(RichText::new(format!("via {s}")).weak());
                    }
                    if !c.remarks.is_empty() {
                        ui.label(&c.remarks);
                    }
                    if kaart::is_speler(&c) {
                        let mut v = self.volg.as_deref() == Some(c.uid.as_str());
                        if crate::stijl::schakelaar(ui, &mut v, t("🎯 volgen op de kaart")).changed() {
                            self.volg = v.then(|| c.uid.clone());
                        }
                    }
                    if admin && !kaart::is_speler(&c) && ui.button(t("🗑 Bij iedereen verwijderen")).clicked() {
                        self.actie("POST", "/api/delete", Some(serde_json::json!({"uid": c.uid})), t("verwijderd"), None);
                        self.units.remove(&c.uid);
                        self.gekozen = None;
                    }
                });
            });
        }
    }

    fn nieuwe_marker(&mut self, ctx: &egui::Context) {
        let Some(n) = &mut self.nieuw else { return };
        let mut sluit = false;
        let mut plaats = false;
        let mut wijs = false;
        let modal = egui::Modal::new(egui::Id::unique("marker-modal")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.heading(t("📍 Nieuwe marker"));
            if let Some(p) = n.pos {
                ui.label(RichText::new(format!("{:.5}, {:.5}", p.y(), p.x())).monospace().weak());
            }
            ui.horizontal_wrapped(|ui| {
                for (i, (naam, _)) in MARKERSOORTEN.iter().enumerate() {
                    ui.selectable_value(&mut n.soort, i, t(naam));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut n.naam).hint_text(t("naam (bijv. Doel Alpha)")).desired_width(f32::INFINITY));
            ui.add(egui::TextEdit::singleline(&mut n.opmerking).hint_text(t("opmerking")).desired_width(f32::INFINITY));
            ui.label(RichText::new(t("Verschijnt op de kaart van alle telefoons.")).small().weak());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                plaats = ui.add_enabled(!n.naam.trim().is_empty(), egui::Button::new(t("Plaatsen"))).clicked();
                ui.separator();
                wijs = ui.button(t("👉 Aanwijzen")).on_hover_text(t("Digitale aanwijzer (SPI): verschijnt 5 minuten bij iedereen, vorige verdwijnt. Geen naam nodig.")).clicked();
                if ui.button(t("Annuleren")).clicked() {
                    sluit = true;
                }
            });
        });
        if modal.should_close() {
            sluit = true;
        }
        if wijs {
            if let Some(p) = n.pos {
                let body = serde_json::json!({"uid": "SKIRMTAK-HQ.SPI1", "name": "HQ aanwijzer", "cot_type": "b-m-p-s-p-i", "lat": p.y(), "lon": p.x(), "remarks": n.opmerking, "stale_s": 300, "to": "all"});
                self.actie("POST", "/api/marker", Some(body), t("aangewezen op alle telefoons"), None);
            }
            self.nieuw = None;
            return;
        }
        if plaats {
            if let Some(p) = n.pos {
                let body = serde_json::json!({"name": n.naam.trim(), "cot_type": MARKERSOORTEN[n.soort].1, "lat": p.y(), "lon": p.x(), "remarks": n.opmerking, "to": "all"});
                self.actie("POST", "/api/marker", Some(body), t("marker geplaatst"), None);
            }
            self.nieuw = None;
        } else if sluit {
            self.nieuw = None;
        }
    }

    fn verbindingen_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        ui.heading(t("Open verbindingen"));
        ui.add_space(4.0);
        fastframe_ui::Toolbar::new()
            .id_salt("verbindingen-toolbar")
            .size(fastframe_ui::Size::Small)
            .bordered(true)
            .show(ui, |bar| {
                if bar.button(fastframe_ui::Button::new("⟳").small()).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Verbindingen);
                }
                bar.separator();
                bar.add(egui::Label::new(RichText::new(tf("{} online", &[&self.clients_live.len()])).small().color(p.zacht)));
                bar.right(|bar| {
                    bar.add(
                        fastframe_ui::Input::search(&mut self.verb_zoek)
                            .placeholder(t("Zoek verbinding of apparaat…"))
                            .width(240.0)
                            .small(),
                    );
                });
            });
        ui.add_space(4.0);
        let q = self.verb_zoek.trim().to_lowercase();
        self.topologie_widget(ui, 230.0);
        ui.add_space(8.0);
        if self.me().is_some_and(|u| u.is_admin()) {
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::LINK, t("Veldserver koppelen"))).strong().color(p.tekst));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.veld_koppel.0)
                            .desired_width(290.0)
                            .hint_text("skirmtak://koppel?… · CODE@adres · https://veld.nl"),
                    );
                    egui::ComboBox::from_id_salt("veld-kant")
                        .selected_text(&self.veld_koppel.1)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.veld_koppel.1, "Blauw".into(), "Blauw");
                            ui.selectable_value(&mut self.veld_koppel.1, "Rood".into(), "Rood");
                            ui.selectable_value(&mut self.veld_koppel.1, "Leiding".into(), "Leiding");
                        });
                    crate::stijl::schakelaar(ui, &mut self.veld_koppel.2, t("Deel met leiding"));
                    if ui.add_enabled(!self.veld_koppel.0.trim().is_empty(), egui::Button::new(t("Koppelen"))).clicked() {
                        let code = self.veld_koppel.0.trim().to_string();
                        let kant = self.veld_koppel.1.clone();
                        let deel = self.veld_koppel.2;
                        self.actie(
                            "POST",
                            "/api/evenement/verbinden",
                            Some(serde_json::json!({"code": code, "kant": kant, "deel_posities_met_leiding": deel})),
                            t("veldserver-koppeling opgeslagen"),
                            Some(Tab::Verbindingen),
                        );
                        self.veld_koppel.0.clear();
                    }
                });
            });
            ui.add_space(8.0);
        }
        if !self.federatie.is_empty() {
            ui.add_space(4.0);
            ui.strong(t("🔗 Federatie"));
            for f in &self.federatie {
                let wat = if f.rol == "centraal" { tf("centrale server {}", &[&f.naam]) } else { tf("veldserver {}", &[&f.naam]) };
                let (kleur, st) = if f.verbonden { (p.groen, t("verbonden").to_string()) } else { (p.rood, t("niet verbonden").to_string()) };
                ui.horizontal_wrapped(|ui| {
                    crate::stijl::stip(ui, kleur, 4.0);
                    ui.label(format!("{wat}: {st}"));
                    ui.label(RichText::new(tf("{} in / {} uit", &[&f.cot_in, &f.cot_uit])).weak());
                    if f.wachtrij > 0 {
                        ui.label(RichText::new(tf("{} opgespaard", &[&f.wachtrij])).color(p.geel));
                    }
                    if let (false, Some(e)) = (f.verbonden, &f.fout) {
                        ui.label(RichText::new(e).small().color(p.rood));
                    }
                });
            }
            ui.add_space(8.0);
        }
        let mut kick = None;
        let mut blok: Option<serde_json::Value> = None;
        let clients: Vec<_> = self
            .clients_live
            .values()
            .filter(|c| {
                q.is_empty()
                    || c.callsign.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || c.username.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || c.addr.to_lowercase().contains(&q)
                    || c.transport.to_lowercase().contains(&q)
                    || c.groups.iter().any(|g| g.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        if clients.is_empty() {
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, None, |ui| {
                ui.label(RichText::new(t("Geen open verbindingen.")).color(p.zacht));
            });
        } else {
            egui::Grid::new("clients").striped(true).num_columns(7).show(ui, |ui| {
                for h in ["#", "callsign", "gebruiker", "groepen", "via", "sinds", ""] {
                    ui.strong(t(h));
                }
                ui.end_row();
                for c in &clients {
                    ui.label(c.id.to_string());
                    ui.horizontal(|ui| {
                        crate::stijl::stip(ui, p.groen, 3.5);
                        ui.label(c.callsign.as_deref().unwrap_or("–"));
                    });
                    ui.label(c.username.as_deref().unwrap_or(t("anoniem")));
                    ui.label(c.groups.join(", "));
                    ui.label(format!("{} {}", c.transport, c.addr));
                    ui.label(datum(&c.connected));
                    ui.horizontal(|ui| {
                        if ui.small_button(t("verbreken")).clicked() {
                            kick = Some(c.id);
                        }
                        if let Some(uid) = c.uid.as_ref().filter(|_| c.transport != "federatie") {
                            if ui.small_button(t("🚫 blokkeren")).on_hover_text(t("Deze telefoon weren (kwijt, gestolen, speelt niet meer mee): verbinding dicht, inschrijven geweigerd. Op uid, dus per toestel.")).clicked() {
                                blok = Some(serde_json::json!({"uid": uid, "callsign": c.callsign.clone().unwrap_or_default()}));
                            }
                        }
                    });
                    ui.end_row();
                }
            });
        }
        if let Some(id) = kick {
            self.actie("POST", &format!("/api/clients/{id}/kick"), None, t("verbinding verbroken"), Some(Tab::Verbindingen));
        }
        if let Some(b) = blok {
            self.actie("POST", "/api/blokkades", Some(b), t("telefoon geblokkeerd"), Some(Tab::Verbindingen));
        }
        if !self.blokkades.is_empty() {
            ui.add_space(8.0);
            ui.strong(t("🚫 Geblokkeerde telefoons"));
            let mut weg = None;
            for b in &self.blokkades {
                ui.horizontal(|ui| {
                    ui.label(if b.callsign.is_empty() { b.uid.as_str() } else { b.callsign.as_str() });
                    ui.label(RichText::new(tf("{} · door {} · {}", &[&b.uid, &b.door, &datum(&b.wanneer)])).small().weak());
                    if !b.reden.is_empty() {
                        ui.label(RichText::new(&b.reden).italics());
                    }
                    if ui.small_button(t("deblokkeren")).clicked() {
                        weg = Some(b.uid.clone());
                    }
                });
            }
            if let Some(u) = weg {
                self.actie("DELETE", &format!("/api/blokkades/{u}"), None, t("telefoon gedeblokkeerd"), Some(Tab::Verbindingen));
            }
        }
        ui.add_space(12.0);
        ui.heading(t("Apparaten"));
        let mut euds: Vec<_> = self
            .euds
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.callsign.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || e.username.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || e.team.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || e.device.as_deref().unwrap_or("").to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        let (ekol, easc) = self.eud_sort;
        euds.sort_by(|a, b| {
            let ord = match ekol {
                1 => a.username.as_deref().unwrap_or("").cmp(b.username.as_deref().unwrap_or("")),
                2 => a.team.as_deref().unwrap_or("").cmp(b.team.as_deref().unwrap_or("")),
                5 => a.last_seen.as_deref().unwrap_or("").cmp(b.last_seen.as_deref().unwrap_or("")),
                _ => a.callsign.as_deref().unwrap_or("").cmp(b.callsign.as_deref().unwrap_or("")),
            };
            if easc { ord } else { ord.reverse() }
        });
        if euds.is_empty() {
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, None, |ui| {
                ui.label(RichText::new(t("Geen apparaten gevonden.")).color(p.zacht));
            });
        } else {
            let sort_hdr = |ui: &mut egui::Ui, sort: &mut (u8, bool), kol: u8, label: &'static str| {
                let pijl = if sort.0 == kol { if sort.1 { " ▲" } else { " ▼" } } else { "" };
                if ui.add(egui::Button::new(RichText::new(format!("{}{pijl}", t(label))).strong().color(p.tekst)).frame(false)).clicked() {
                    if sort.0 == kol {
                        sort.1 = !sort.1;
                    } else {
                        *sort = (kol, true);
                    }
                }
            };
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                egui::Grid::new("euds").striped(true).num_columns(6).show(ui, |ui| {
                    sort_hdr(ui, &mut self.eud_sort, 0, "callsign");
                    sort_hdr(ui, &mut self.eud_sort, 1, "gebruiker");
                    sort_hdr(ui, &mut self.eud_sort, 2, "team");
                    ui.strong(t("app"));
                    ui.strong(t("toestel"));
                    sort_hdr(ui, &mut self.eud_sort, 5, "laatst gezien");
                    ui.end_row();
                    for e in &euds {
                        ui.horizontal(|ui| {
                            crate::stijl::stip(ui, if e.connected { p.groen } else { p.zacht }, 3.5);
                            ui.label(RichText::new(e.callsign.as_deref().unwrap_or("?")).color(if e.connected { p.tekst } else { p.zacht }));
                        });
                        ui.label(e.username.as_deref().unwrap_or("–"));
                        ui.horizontal(|ui| {
                            if let Some(team) = e.team.as_deref().filter(|t| !t.is_empty()) {
                                let k = kaart::team_kleur(team);
                                crate::stijl::badge(ui, team, crate::stijl::leesbaar_op(k), k);
                            }
                            if let Some(rol) = e.role.as_deref().filter(|r| !r.is_empty()) {
                                ui.label(RichText::new(rol).small().color(p.zacht));
                            }
                        });
                        ui.label(format!("{} {}", e.platform.as_deref().unwrap_or(""), e.version.as_deref().unwrap_or("")));
                        ui.label(e.device.as_deref().unwrap_or(""));
                        ui.label(e.last_seen.as_deref().map(datum).unwrap_or_default());
                        ui.end_row();
                    }
                });
            });
        }
    }

    fn spelers_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        ui.heading(t("Spelers"));
        ui.label(RichText::new(t("Groepen bepalen wie elkaar ziet: zelfde groep = elkaars posities. * = commandopost (ziet alles). Leeg = __ANON__.")).small().weak());
        ui.add_space(4.0);
        let ctx = ui.ctx().clone();
        fastframe_ui::Toolbar::new()
            .id_salt("spelers-toolbar")
            .size(fastframe_ui::Size::Small)
            .bordered(true)
            .show(ui, |bar| {
                if bar.button(fastframe_ui::Button::new("⟳").small()).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Spelers);
                }
                if bar.button(fastframe_ui::Button::primary(t("➕ Meerdere spelers toevoegen")).small()).clicked() {
                    self.bulk = Some(Players::default());
                }
                if bar.button(fastframe_ui::Button::new(format!("{} Gast-QR", egui_phosphor::regular::QR_CODE)).small()).on_hover_text(t("QR-uitnodiging voor losse spelers op een speeldag")).clicked() {
                    self.gast_modal = Some(("Blauw".into(), None));
                }
                if bar.button(fastframe_ui::Button::new(format!("{} Team-bord", egui_phosphor::regular::COLUMNS)).small().selected(self.team_bord_open)).on_hover_text(t("Sleep spelers tussen Blauw, Rood, Marshal en EHBO")).clicked() {
                    self.team_bord_open = !self.team_bord_open;
                }
                bar.separator();
                let trigger = bar.button(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::SHARE_NETWORK, t("Delen & pakket"))).small().chevron());
                fastframe_ui::Menu::new()
                    .id(egui::Id::unique("spelers-deel-menu"))
                    .width(240.0)
                    .show(&trigger, |menu| {
                        if menu.add(fastframe_ui::MenuItem::new(format!("{} Aanvraaglink", egui_phosphor::regular::USER_PLUS))).clicked() {
                            let url = format!("{}/aanvraag", self.net.basis);
                            ctx.copy_text(url);
                            self.melden(t("aanvraaglink gekopieerd"), false, &ctx);
                        }
                        if menu.add(fastframe_ui::MenuItem::new(format!("{} WhatsApp", egui_phosphor::regular::WHATSAPP_LOGO))).clicked() {
                            let url = format!("{}/aanvraag", self.net.basis);
                            let wa = format!("https://wa.me/?text={}", format!("Vraag je SkirmTAK-account aan: {url}").replace(' ', "%20"));
                            ctx.open_url(egui::OpenUrl::new_tab(wa));
                        }
                        menu.separator();
                        if menu.add(fastframe_ui::MenuItem::new(t("📦 Inschrijfpakket (zonder certificaat)"))).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(self.net.url_token("/api/enrollment-package")));
                        }
                    });
                bar.right(|bar| {
                    bar.add(
                        fastframe_ui::Input::search(&mut self.speler_zoek)
                            .placeholder(t("Zoek speler…"))
                            .width(200.0)
                            .small(),
                    );
                });
            });
        ui.add_space(4.0);
        let open_aanvragen: Vec<_> = self.aanvragen.iter().filter(|a| a["status"].as_str() == Some("open")).cloned().collect();
        if !open_aanvragen.is_empty() && self.me().is_some_and(|u| u.is_admin()) {
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} Openstaande account-aanvragen", egui_phosphor::regular::USER_PLUS)).strong().color(p.tekst));
                    crate::stijl::badge(ui, &open_aanvragen.len().to_string(), crate::stijl::leesbaar_op(p.accent), p.accent);
                });
                ui.add_space(4.0);
                for a in &open_aanvragen {
                    let id = a["id"].as_i64().unwrap_or(0);
                    let u = a["username"].as_str().unwrap_or("?");
                    let naam = a["naam"].as_str().unwrap_or("");
                    let team = a["team"].as_str().unwrap_or("");
                    let opm = a["opmerking"].as_str().unwrap_or("");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("@{u}")).strong().color(p.tekst));
                        if !naam.is_empty() {
                            ui.label(RichText::new(naam).color(p.zacht));
                        }
                        if !team.is_empty() {
                            crate::stijl::badge(ui, team, crate::stijl::leesbaar_op(kaart::team_kleur(team)), kaart::team_kleur(team));
                        }
                        if !opm.is_empty() {
                            ui.label(RichText::new(format!("“{opm}”")).small().color(p.zacht));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(RichText::new(t("Afwijzen")).color(p.rood)).clicked() {
                                self.net.post(&format!("/api/aanvragen/{id}/afwijzen"), serde_json::json!({}), Msg::AanvraagKlaar);
                            }
                            if ui.small_button(RichText::new(format!("{} {}", egui_phosphor::regular::CHECK, t("Goedkeuren"))).color(p.groen)).clicked() {
                                self.net.post(&format!("/api/aanvragen/{id}/goedkeuren"), serde_json::json!({}), Msg::AanvraagKlaar);
                            }
                        });
                    });
                }
            });
            ui.add_space(4.0);
        }
        if self.team_bord_open {
            let mut verplaats: Option<(String, String)> = None;
            let kolommen = [("Blauw", p.blauw), ("Rood", p.rood), ("Marshal", p.accent), ("EHBO", p.groen)];
            ui.add_space(4.0);
            ui.columns(4, |cols| {
                for (i, (kol, kleur)) in kolommen.iter().enumerate() {
                    let ui = &mut cols[i];
                    let leden: Vec<String> = self
                        .users
                        .iter()
                        .filter(|u| u.groups.iter().any(|g| g.eq_ignore_ascii_case(kol)))
                        .map(|u| u.username.clone())
                        .collect();
                    let (_, dropped) = ui.dnd_drop_zone::<String, ()>(
                        egui::Frame::new()
                            .fill(p.vlak)
                            .stroke(egui::Stroke::new(1.2, kleur.gamma_multiply(0.7)))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(8)),
                        |ui| {
                            ui.set_min_height(90.0);
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(format!("{kol} ({})", leden.len())).strong().color(*kleur));
                            ui.add_space(4.0);
                            for naam in &leden {
                                let id = ui.scope_id().with(("dnd-u", *kol, naam));
                                ui.dnd_drag_source(id, naam.clone(), |ui| {
                                    crate::stijl::kaartje(ui, Some(*kleur), |ui| {
                                        ui.label(RichText::new(naam).strong().color(p.tekst));
                                    });
                                });
                                ui.add_space(3.0);
                            }
                        },
                    );
                    if let Some(speler) = dropped {
                        verplaats = Some(((*speler).clone(), (*kol).to_string()));
                    }
                }
            });
            if let Some((u, kol)) = verplaats {
                self.actie("PATCH", &format!("/api/users/{u}"), Some(serde_json::json!({"groups": [kol]})), &format!("{u} → {kol}"), Some(Tab::Spelers));
            }
            ui.add_space(8.0);
        }
        let me = self.me().map(|u| u.username.clone()).unwrap_or_default();
        let online_users: std::collections::HashSet<String> = self.clients_live.values().filter_map(|c| c.username.clone()).collect();
        let q = self.speler_zoek.trim().to_lowercase();
        let mut users: Vec<User> = self
            .users
            .iter()
            .filter(|u| {
                q.is_empty()
                    || u.username.to_lowercase().contains(&q)
                    || u.role.to_lowercase().contains(&q)
                    || u.groups.iter().any(|g| g.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        let (skol, sasc) = self.speler_sort;
        users.sort_by(|a, b| {
            let ord = match skol {
                1 => a.role.cmp(&b.role),
                2 => a.groups.join(",").cmp(&b.groups.join(",")),
                5 => a.active.cmp(&b.active),
                _ => a.username.cmp(&b.username),
            };
            if sasc { ord } else { ord.reverse() }
        });
        let mut acties: Vec<(String, String, Option<serde_json::Value>, String)> = vec![];
        let mut vraag: Option<(String, String)> = None;
        let sort_knop = |ui: &mut egui::Ui, sort: &mut (u8, bool), kol: u8, label: &'static str| {
            let actief = sort.0 == kol;
            let pijl = if actief { if sort.1 { " ▲" } else { " ▼" } } else { "" };
            if ui.selectable_label(actief, format!("{}{pijl}", t(label))).clicked() {
                if actief {
                    sort.1 = !sort.1;
                } else {
                    *sort = (kol, true);
                }
            }
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("Sorteren:")).small().color(p.zacht));
            sort_knop(ui, &mut self.speler_sort, 0, "naam");
            sort_knop(ui, &mut self.speler_sort, 1, "rol");
            sort_knop(ui, &mut self.speler_sort, 2, "groepen");
            sort_knop(ui, &mut self.speler_sort, 5, "actief");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::stijl::badge(ui, &format!("{} {}", users.len(), t("spelers")), p.zacht, p.vlak2);
                if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::LIST, t("Lijst"))).small().selected(!self.v.speler_kaarten)).clicked() {
                    self.v.speler_kaarten = false;
                }
                if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::SQUARES_FOUR, t("Kaarten"))).small().selected(self.v.speler_kaarten)).clicked() {
                    self.v.speler_kaarten = true;
                }
            });
        });
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ui.available_height() - 95.0).max(180.0)).show(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new(format!("{} {}", egui_phosphor::regular::GLOBE, t("Standaard ATAK-profiel voor iedereen"))).color(p.zacht))
                .id_salt("speler-iedereen-profiel")
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        profiel_keuzes(ui, &self.profielen, "*", &mut acties);
                        if ui.small_button(format!("{} {}", egui_phosphor::regular::DEVICE_MOBILE, t("nu toepassen"))).on_hover_text(t("Profiel nu naar alle verbonden telefoons sturen.")).clicked() {
                            acties.push(("POST".into(), "/api/profielen/*/toepassen".into(), None, t("profiel verstuurd").into()));
                        }
                    });
                });
            ui.add_space(4.0);
            if users.is_empty() {
                crate::stijl::lege_staat(ui, egui_phosphor::regular::USERS_THREE, t("Geen spelers gevonden"), t("Pas je zoekterm aan of voeg spelers toe."));
            }
            if self.v.speler_kaarten && !users.is_empty() {
                let avail_w = ui.available_width();
                let kols = if avail_w >= 1100.0 {
                    4
                } else if avail_w >= 800.0 {
                    3
                } else if avail_w >= 520.0 {
                    2
                } else {
                    1
                };
                for rij in users.chunks(kols) {
                    ui.columns(kols, |cols| {
                        for (i, u) in rij.iter().enumerate() {
                            let ui = &mut cols[i];
                            let online = online_users.contains(&u.username);
                            let open = self.speler_open.as_deref() == Some(u.username.as_str());
                            let sp = self.speler_profielen.get(&u.username);
                            let banner_basis = if !u.active {
                                p.rood
                            } else if u.role == "server_admin" {
                                p.accent
                            } else if let Some(g) = u.groups.first() {
                                kaart::team_kleur(g)
                            } else if online {
                                p.groen
                            } else {
                                p.blauw
                            };
                            let fallback_kleur = if u.role == "server_admin" {
                                "#f2a541"
                            } else if u.groups.iter().any(|g| g.eq_ignore_ascii_case("blauw")) {
                                "#4aa3df"
                            } else if u.groups.iter().any(|g| g.eq_ignore_ascii_case("rood")) {
                                "#e5534b"
                            } else if online {
                                "#7fb069"
                            } else {
                                "#5b6770"
                            };
                            let av_kleur = sp.map(|x| x.avatar_kleur.as_str()).filter(|k| !k.is_empty()).unwrap_or(fallback_kleur);
                            let banner_kleur = profiel::hex_kleur(av_kleur, banner_basis);
                            let av_naam = sp.map(|x| x.display.as_str()).filter(|d| !d.is_empty()).unwrap_or(u.username.as_str());
                            let r = p.radius;
                            let rand = if open { p.accent } else { p.rand };
                            egui::Frame::new()
                                .fill(p.vlak)
                                .stroke(egui::Stroke::new(if open { 1.5 } else { 1.0 }, rand))
                                .corner_radius(egui::CornerRadius::same(r))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    // Compacte LinkedIn-achtige coverbanner in de gekozen avatar-kleur
                                    let (banner_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
                                    let cover_bg = p.vlak2.lerp_to_gamma(banner_kleur, if p.donker { 0.42 } else { 0.28 });
                                    ui.painter().rect_filled(
                                        banner_rect,
                                        egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 },
                                        cover_bg,
                                    );
                                    // Subtiele highlight-band rechtsboven voor LinkedIn-effect
                                    let hi_rect = egui::Rect::from_min_max(
                                        banner_rect.center_top() + egui::vec2(0.0, 0.0),
                                        banner_rect.right_bottom(),
                                    );
                                    ui.painter().rect_filled(
                                        hi_rect,
                                        egui::CornerRadius { nw: 0, ne: r, sw: 0, se: 0 },
                                        banner_kleur.gamma_multiply(if p.donker { 0.24 } else { 0.16 }),
                                    );
                                    if sp.is_some_and(|x| x.publiek) {
                                        ui.painter().text(
                                            banner_rect.right_center() + egui::vec2(-8.0, 0.0),
                                            egui::Align2::RIGHT_CENTER,
                                            egui_phosphor::regular::GLOBE,
                                            egui::FontId::proportional(13.0),
                                            Color32::WHITE.gamma_multiply(0.9),
                                        );
                                    }
                                    // Compacte inhoud onder banner: avatar links + naam/rol rechts + knoppen
                                    egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let av_url = sp.map(|x| x.avatar_url.as_str()).unwrap_or("");
                                            profiel::avatar_foto(ui, &self.net.basis, av_url, av_naam, av_kleur, 42.0);
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    let st_kleur = if !u.active { p.rood } else if online { p.groen } else { p.zacht.gamma_multiply(0.6) };
                                                    crate::stijl::stip(ui, st_kleur, 3.5);
                                                    ui.label(RichText::new(av_naam).size(14.5).strong().color(if u.active { p.tekst } else { p.zacht }));
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui.small_button(egui_phosphor::regular::IDENTIFICATION_CARD).on_hover_text(t("Spelerkaart / profiel bekijken")).clicked() {
                                                            self.profiel_open = Some(u.username.clone());
                                                            self.profiel_bekijk = None;
                                                            self.net.get(&format!("/api/spelerprofielen/{}", u.username), Msg::BekijkProfiel);
                                                        }
                                                        let trigger = ui.small_button(egui_phosphor::regular::DOTS_THREE).on_hover_text(t("Bewerken"));
                                                        fastframe_ui::Menu::new()
                                                            .id(egui::Id::unique(("card-edit-menu", &u.username)))
                                                            .width(210.0)
                                                            .show(&trigger, |menu| {
                                                                menu.header(&u.username, Some(if u.role == "kijker" { t("kijker") } else { u.role.as_str() }));
                                                                if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::QR_CODE, t("QR / koppelen")))).clicked() {
                                                                    acties.push(("KOPPEL".into(), u.username.clone(), None, String::new()));
                                                                }
                                                                if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::PENCIL_SIMPLE, t("Hernoemen")))).clicked() {
                                                                    acties.push(("HERNOEM".into(), u.username.clone(), None, String::new()));
                                                                }
                                                                if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::KEY, t("Nieuw wachtwoord")))).clicked() {
                                                                    acties.push(("PASSWORD".into(), u.username.clone(), None, String::new()));
                                                                }
                                                                if u.username != me {
                                                                    menu.separator();
                                                                    if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::TRASH, t("Verwijderen"))).destructive()).clicked() {
                                                                        vraag = Some((u.username.clone(), tf("{} verwijderen? Certificaten worden ingetrokken en de telefoon wordt verbroken.", &[&u.username])));
                                                                    }
                                                                }
                                                            });
                                                    });
                                                });
                                                ui.horizontal_wrapped(|ui| {
                                                    crate::stijl::rol_badge(ui, &u.role);
                                                    let ls = self.lifestates.get(&u.username).copied().unwrap_or(SpelerStatus::Actief);
                                                    if ls != SpelerStatus::Actief {
                                                        crate::stijl::lifestate_badge(ui, ls);
                                                    }
                                                    let team_lbl = if u.groups.is_empty() {
                                                        if online { t("Online") } else { t("Offline") }
                                                    } else {
                                                        u.groups[0].as_str()
                                                    };
                                                    ui.label(RichText::new(format!("{} {team_lbl}", egui_phosphor::regular::MAP_PIN)).small().color(p.zacht));
                                                    if !u.active {
                                                        crate::stijl::badge(ui, "UIT", Color32::WHITE, p.rood);
                                                    }
                                                });
                                            });
                                        });
                                        if let Some(sp) = sp {
                                            if !sp.replica.is_empty() {
                                                ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::CROSSHAIR, sp.replica)).small().color(p.accent));
                                            }
                                        }
                                        ui.horizontal(|ui| {
                                            if let Some(rl) = sp.map(|x| x.rol_voorkeur.as_str()).filter(|r| !r.is_empty()) {
                                                crate::stijl::rol_badge(ui, rl);
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.add(fastframe_ui::Button::new(if open { t("Sluit") } else { t("Opties") }).small().selected(open)).clicked() {
                                                    self.speler_open = if open { None } else { Some(u.username.clone()) };
                                                }
                                            });
                                        });
                                    });
                                });
                        }
                    });
                    ui.add_space(10.0);
                }
            }
            for u in &users {
                let open = self.speler_open.as_deref() == Some(u.username.as_str());
                if self.v.speler_kaarten {
                    if open {
                        let mut dlg_open = true;
                        let sp = self.speler_profielen.get(&u.username);
                        let av_naam = sp.map(|x| x.display.as_str()).filter(|d| !d.is_empty()).unwrap_or(u.username.as_str());
                        let mut sluit_dlg = false;
                        let res = fastframe_ui::Dialog::new(("speler-opties-dlg", u.username.as_str()))
                            .title(format!("{av_naam} (@{})", u.username))
                            .description(t("Bewerk rol, groepen, status en ATAK-profiel van deze speler."))
                            .width(560.0)
                            .centered()
                            .overlay_closable(true)
                            .show(ui.ctx(), &mut dlg_open, |ui| {
                                let groepen_txt = if u.groups.is_empty() { "–".to_string() } else { u.groups.join(", ") };
                                let rol_txt = format!("{} {}", crate::stijl::rol_icoon(&u.role), if u.role == "kijker" { t("kijker") } else { u.role.as_str() });
                                let status_txt = if u.active { t("Actief") } else { t("Uit") };
                                let mut dl = fastframe_ui::DescriptionList::new()
                                    .bordered(true)
                                    .columns(2)
                                    .size(fastframe_ui::Size::Small)
                                    .item(t("Account"), &u.username, 1)
                                    .item(t("Rol"), rol_txt, 1)
                                    .item(t("Groepen"), groepen_txt, 1)
                                    .item(t("Status"), status_txt, 1);
                                if let Some(sp) = sp {
                                    if !sp.replica.is_empty() {
                                        dl = dl.item(t("Replica"), &sp.replica, 1);
                                    }
                                    if !sp.rol_voorkeur.is_empty() {
                                        dl = dl.item(t("Voorkeur"), &sp.rol_voorkeur, 1);
                                    }
                                    if !sp.bio.is_empty() {
                                        dl = dl.separator().item(t("Bio"), &sp.bio, 2);
                                    }
                                }
                                ui.add(dl);
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(t("Rol:")).small().color(p.zacht));
                                    let mut rol = u.role.clone();
                                    egui::ComboBox::from_id_salt(("dlg-rol", &u.username))
                                        .selected_text(if rol == "kijker" { t("kijker") } else { rol.as_str() })
                                        .show_ui(ui, |ui| {
                                            for r_id in ["server_admin", "admin", "marshal", "team_lead", "user", "kijker"] {
                                                let lbl = if r_id == "kijker" { t("kijker") } else { r_id };
                                                ui.selectable_value(&mut rol, r_id.into(), format!("{} {lbl}", crate::stijl::rol_icoon(r_id)));
                                            }
                                        });
                                    if rol != u.role {
                                        acties.push(("PATCH".into(), format!("/api/users/{}", u.username), Some(serde_json::json!({"role": rol})), tf("rol {} gewijzigd", &[&u.username])));
                                    }
                                    let mut actief = u.active;
                                    if crate::stijl::schakelaar(ui, &mut actief, t("Actief")).changed() {
                                        acties.push(("PATCH".into(), format!("/api/users/{}", u.username), Some(serde_json::json!({"active": actief})), if actief { tf("{} aan", &[&u.username]) } else { tf("{} uit", &[&u.username]) }));
                                    }
                                });
                                ui.add_space(6.0);
                                let mut gekozen_groepen = u.groups.clone();
                                let mut opties: Vec<String> = vec!["Blauw", "Rood", "Groen", "Geel", "Oranje", "Cyan", "HQ", "Marshal", "*"]
                                    .into_iter()
                                    .map(str::to_string)
                                    .collect();
                                for g in &u.groups {
                                    if !opties.iter().any(|x| x == g) {
                                        opties.push(g.clone());
                                    }
                                }
                                let gresp = ui.add(
                                    fastframe_ui::Combobox::multiple(("dlg-groepen", u.username.as_str()), &mut gekozen_groepen)
                                        .items(opties.into_iter().map(|g| {
                                            let lbl = g.clone();
                                            (g, lbl)
                                        }))
                                        .create(|s| s.trim().to_string())
                                        .placeholder(t("Kies of typ tag…"))
                                        .width(260.0)
                                        .size(fastframe_ui::Size::Small)
                                        .cleanable(true),
                                );
                                if gresp.changed() && gekozen_groepen != u.groups {
                                    gekozen_groepen.retain(|g| !g.trim().is_empty());
                                    gekozen_groepen.dedup();
                                    acties.push(("PATCH".into(), format!("/api/users/{}", u.username), Some(serde_json::json!({"groups": gekozen_groepen})), tf("groepen {} gewijzigd (telefoon verbindt opnieuw)", &[&u.username])));
                                }
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("ATAK:").small().color(p.zacht));
                                    profiel_keuzes(ui, &self.profielen, &u.username, &mut acties);
                                    if ui.small_button(format!("{} {}", egui_phosphor::regular::PAPER_PLANE_TILT, t("Stuur profiel"))).clicked() {
                                        acties.push(("POST".into(), format!("/api/profielen/{}/toepassen", u.username), None, tf("profiel naar {} verstuurd", &[&u.username])));
                                    }
                                });
                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add(fastframe_ui::Button::primary(format!("{} {}", egui_phosphor::regular::QR_CODE, t("QR / koppelen"))).small()).clicked() {
                                        acties.push(("KOPPEL".into(), u.username.clone(), None, String::new()));
                                        sluit_dlg = true;
                                    }
                                    if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::PENCIL_SIMPLE, t("Hernoemen"))).small()).clicked() {
                                        acties.push(("HERNOEM".into(), u.username.clone(), None, String::new()));
                                        sluit_dlg = true;
                                    }
                                    if ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::KEY, t("Nieuw wachtwoord"))).small()).clicked() {
                                        acties.push(("PASSWORD".into(), u.username.clone(), None, String::new()));
                                        sluit_dlg = true;
                                    }
                                    if u.username != me && ui.add(fastframe_ui::Button::destructive(format!("{} {}", egui_phosphor::regular::TRASH, t("Verwijderen"))).small()).clicked() {
                                        vraag = Some((u.username.clone(), tf("{} verwijderen? Certificaten worden ingetrokken en de telefoon wordt verbroken.", &[&u.username])));
                                        sluit_dlg = true;
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(fastframe_ui::Button::ghost(t("Sluiten")).small()).clicked() {
                                            sluit_dlg = true;
                                        }
                                    });
                                });
                            });
                        if sluit_dlg || res.closed || !dlg_open {
                            self.speler_open = None;
                        }
                    }
                    continue;
                }
                let online = online_users.contains(&u.username);
                // Rows parting (respects reduced motion): subtiele scheiding rond de opengeklapte rij.
                let part_t = ui.ctx().animate_bool_with_time(
                    egui::Id::unique(("speler-part", &u.username)),
                    open,
                    if fastframe_ui::motion::reduced_motion(ui) { 0.0 } else { 0.16 },
                );
                if part_t > 0.01 {
                    ui.add_space(part_t * 8.0);
                }
                let accent = if !u.active {
                    Some(p.rood)
                } else if online {
                    Some(p.groen)
                } else {
                    None
                };
                crate::stijl::kaartje(ui, accent, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let sp = self.speler_profielen.get(&u.username);
                        let fallback_kleur = if u.role == "server_admin" {
                            "#f2a541"
                        } else if u.groups.iter().any(|g| g.eq_ignore_ascii_case("blauw")) {
                            "#4aa3df"
                        } else if u.groups.iter().any(|g| g.eq_ignore_ascii_case("rood")) {
                            "#e5534b"
                        } else if online {
                            "#7fb069"
                        } else {
                            "#5b6770"
                        };
                        let av_kleur = sp.map(|x| x.avatar_kleur.as_str()).filter(|k| !k.is_empty()).unwrap_or(fallback_kleur);
                        let av_naam = sp.map(|x| x.display.as_str()).filter(|d| !d.is_empty()).unwrap_or(u.username.as_str());
                        let av_url = sp.map(|x| x.avatar_url.as_str()).unwrap_or("");
                        profiel::avatar_foto(ui, &self.net.basis, av_url, av_naam, av_kleur, 34.0);
                        crate::stijl::stip(ui, if online { p.groen } else { p.zacht.gamma_multiply(0.45) }, 4.0);
                        ui.label(RichText::new(av_naam).strong().color(if u.active { p.tekst } else { p.zacht }));
                        if av_naam != u.username {
                            ui.label(RichText::new(format!("@{}", u.username)).small().color(p.zacht));
                        }
                        if let Some(rl) = sp.map(|x| x.rol_voorkeur.as_str()).filter(|r| !r.is_empty()) {
                            crate::stijl::rol_badge(ui, rl);
                        }
                        if sp.is_some_and(|x| x.publiek) {
                            crate::stijl::badge(ui, egui_phosphor::regular::GLOBE, p.groen, p.vlak2);
                        }
                        crate::stijl::rol_badge(ui, &u.role);
                        for g in &u.groups {
                            let k = kaart::team_kleur(g);
                            crate::stijl::badge(ui, g, crate::stijl::leesbaar_op(k), k);
                        }
                        if !u.active {
                            crate::stijl::badge(ui, "UIT", Color32::WHITE, p.rood);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let opt_lbl = if open {
                                format!("{} {}", egui_phosphor::regular::CARET_UP, t("Sluit"))
                            } else {
                                format!("{} {}", egui_phosphor::regular::CARET_DOWN, t("Opties"))
                            };
                            if ui.selectable_label(open, opt_lbl).clicked() {
                                self.speler_open = if open { None } else { Some(u.username.clone()) };
                            }
                            if ui.small_button(egui_phosphor::regular::IDENTIFICATION_CARD).on_hover_text(t("Spelerkaart / profiel bekijken")).clicked() {
                                self.profiel_open = Some(u.username.clone());
                                self.profiel_bekijk = None;
                                self.net.get(&format!("/api/spelerprofielen/{}", u.username), Msg::BekijkProfiel);
                            }
                        });
                    });
                    if open {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);
                        let groepen_txt = if u.groups.is_empty() { "–".to_string() } else { u.groups.join(", ") };
                        let rol_txt = format!("{} {}", crate::stijl::rol_icoon(&u.role), if u.role == "kijker" { t("kijker") } else { u.role.as_str() });
                        let status_txt = if u.active { t("Actief") } else { t("Uit") };
                        let mut dl = fastframe_ui::DescriptionList::new()
                            .bordered(true)
                            .columns(2)
                            .size(fastframe_ui::Size::Small)
                            .item(t("Account"), &u.username, 1)
                            .item(t("Rol"), rol_txt, 1)
                            .item(t("Groepen"), groepen_txt, 1)
                            .item(t("Status"), status_txt, 1);
                        if let Some(sp) = self.speler_profielen.get(&u.username) {
                            if !sp.replica.is_empty() {
                                dl = dl.item(t("Replica"), &sp.replica, 1);
                            }
                            if !sp.rol_voorkeur.is_empty() {
                                dl = dl.item(t("Voorkeur"), &sp.rol_voorkeur, 1);
                            }
                            if !sp.bio.is_empty() {
                                dl = dl.separator().item(t("Bio"), &sp.bio, 2);
                            }
                        }
                        ui.add(dl);
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(t("Rol:")).small().color(p.zacht));
                            let mut rol = u.role.clone();
                            egui::ComboBox::from_id_salt(("rol", &u.username))
                                .selected_text(if rol == "kijker" { t("kijker") } else { rol.as_str() })
                                .show_ui(ui, |ui| {
                                    for r_id in ["server_admin", "admin", "marshal", "team_lead", "user", "kijker"] {
                                        let lbl = if r_id == "kijker" { t("kijker") } else { r_id };
                                        ui.selectable_value(&mut rol, r_id.into(), format!("{} {lbl}", crate::stijl::rol_icoon(r_id)));
                                    }
                                });
                            if rol != u.role {
                                acties.push(("PATCH".into(), format!("/api/users/{}", u.username), Some(serde_json::json!({"role": rol})), tf("rol {} gewijzigd", &[&u.username])));
                            }
                            ui.label(RichText::new(t("Groepen / tags:")).small().color(p.zacht));
                            let mut gekozen_groepen = u.groups.clone();
                            let mut opties: Vec<String> = vec!["Blauw", "Rood", "Groen", "Geel", "Oranje", "Cyan", "HQ", "Marshal", "*"]
                                .into_iter()
                                .map(str::to_string)
                                .collect();
                            for g in &u.groups {
                                if !opties.iter().any(|x| x == g) {
                                    opties.push(g.clone());
                                }
                            }
                            let gresp = ui.add(
                                fastframe_ui::Combobox::multiple(("user-groepen", u.username.as_str()), &mut gekozen_groepen)
                                    .items(opties.into_iter().map(|g| {
                                        let lbl = g.clone();
                                        (g, lbl)
                                    }))
                                    .create(|s| s.trim().to_string())
                                    .placeholder(t("Kies of typ tag…"))
                                    .width(220.0)
                                    .size(fastframe_ui::Size::Small)
                                    .cleanable(true),
                            );
                            if gresp.changed() && gekozen_groepen != u.groups {
                                gekozen_groepen.retain(|g| !g.trim().is_empty());
                                gekozen_groepen.dedup();
                                self.groepen_tekst.insert(u.username.clone(), gekozen_groepen.join(", "));
                                acties.push(("PATCH".into(), format!("/api/users/{}", u.username), Some(serde_json::json!({"groups": gekozen_groepen})), tf("groepen {} gewijzigd (telefoon verbindt opnieuw)", &[&u.username])));
                            }
                            let mut actief = u.active;
                            if crate::stijl::schakelaar(ui, &mut actief, t("Actief")).changed() {
                                acties.push(("PATCH".into(), format!("/api/users/{}", u.username), Some(serde_json::json!({"active": actief})), if actief { tf("{} aan", &[&u.username]) } else { tf("{} uit", &[&u.username]) }));
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("ATAK:").small().color(p.zacht));
                            profiel_keuzes(ui, &self.profielen, &u.username, &mut acties);
                            if ui.small_button(format!("{} {}", egui_phosphor::regular::PAPER_PLANE_TILT, t("Stuur profiel"))).on_hover_text(t("ATAK-team, -rol en callsign nu naar de telefoon sturen")).clicked() {
                                acties.push(("POST".into(), format!("/api/profielen/{}/toepassen", u.username), None, tf("profiel naar {} verstuurd", &[&u.username])));
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(fastframe_ui::Button::primary(format!("{} {}", egui_phosphor::regular::QR_CODE, t("QR / koppelen"))).small()).on_hover_text(t("QR-codes voor ATAK en iTAK en een eenmalige koppel-link")).clicked() {
                                acties.push(("KOPPEL".into(), u.username.clone(), None, String::new()));
                            }
                            let trigger = ui.add(fastframe_ui::Button::new(format!("{} {}", egui_phosphor::regular::DOTS_THREE, t("Bewerken"))).small().chevron());
                            fastframe_ui::Menu::new()
                                .id(egui::Id::unique(("speler-edit-menu", &u.username)))
                                .width(220.0)
                                .show(&trigger, |menu| {
                                    menu.header(&u.username, Some(if u.role == "kijker" { t("kijker") } else { u.role.as_str() }));
                                    if menu.add(fastframe_ui::MenuItem::new(format!("{} ATAK .zip", egui_phosphor::regular::PACKAGE))).clicked() {
                                        ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/users/{}/package", u.username))));
                                    }
                                    if menu.add(fastframe_ui::MenuItem::new(format!("{} iTAK .zip", egui_phosphor::regular::PACKAGE))).clicked() {
                                        ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/users/{}/itak", u.username))));
                                    }
                                    menu.separator();
                                    if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::PENCIL_SIMPLE, t("Hernoemen")))).clicked() {
                                        acties.push(("HERNOEM".into(), u.username.clone(), None, String::new()));
                                    }
                                    if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::KEY, t("Nieuw wachtwoord")))).clicked() {
                                        acties.push(("PASSWORD".into(), u.username.clone(), None, String::new()));
                                    }
                                    if u.username != me {
                                        menu.separator();
                                        if menu.add(fastframe_ui::MenuItem::new(format!("{} {}", egui_phosphor::regular::TRASH, t("Verwijderen"))).destructive()).clicked() {
                                            vraag = Some((u.username.clone(), tf("{} verwijderen? Certificaten worden ingetrokken en de telefoon wordt verbroken.", &[&u.username])));
                                        }
                                    }
                                });
                        });
                    }
                });
                ui.add_space(4.0);
            }
        });
        for (m, p, b, w) in acties {
            if m == "PASSWORD" {
                self.net.post(&format!("/api/users/{p}/password"), serde_json::json!({}), Msg::Credentials);
            } else if m == "HERNOEM" {
                self.hernoem = Some((p.clone(), p));
            } else if m == "KOPPEL" {
                self.net.post("/api/koppel", serde_json::json!({"username": p}), Msg::Koppel);
            } else {
                self.actie(&m, &p, b, &w, Some(Tab::Spelers));
            }
        }
        if let Some((u, tekst)) = vraag {
            let path = format!("/api/users/{u}");
            self.vraag = Some((tf("{} verwijderen?", &[&u]), tekst, Box::new(move |app: &App| app.actie("DELETE", &path, None, t("speler verwijderd"), Some(Tab::Spelers)))));
        }
        ui.separator();
        let mut nieuw_groepen = groepen(self.groepen_tekst.get("").map(String::as_str).unwrap_or(""));
        let mut add_user = false;
        let naam_trim = self.nieuwe_speler.username.trim().to_lowercase();
        let naam_ongeldig = !naam_trim.is_empty()
            && !naam_trim.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
        let kan_toevoegen = !naam_trim.is_empty() && !naam_ongeldig;
        crate::stijl::kaartje(ui, Some(p.accent), |ui| {
            ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::USER_PLUS, t("Nieuwe speler aanmelden"))).strong().color(p.tekst));
            ui.add_space(6.0);
            fastframe_ui::Form::vertical()
                .columns(if crate::stijl::smal(ui.ctx()) { 1 } else { 3 })
                .size(fastframe_ui::Size::Small)
                .show(ui, |form| {
                    let mut naam_veld = fastframe_ui::Field::new()
                        .label(t("Callsign"))
                        .required(true)
                        .description(t("Kleine letters, cijfers, - of _."));
                    if naam_ongeldig {
                        naam_veld = naam_veld.error(t("Ongeldige tekens in callsign."));
                    }
                    form.field(naam_veld, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.nieuwe_speler.username)
                                .hint_text(t("callsign (kleine letters)"))
                                .desired_width(f32::INFINITY),
                        );
                    });
                    form.field(
                        fastframe_ui::Field::new()
                            .label(t("Groepen"))
                            .description(t("Kies bestaande teams of typ een nieuwe tag.")),
                        |ui| {
                            let opties: Vec<String> = ["Blauw", "Rood", "Groen", "Geel", "Oranje", "Cyan", "HQ", "Marshal", "*"]
                                .into_iter()
                                .map(str::to_string)
                                .collect();
                            let gresp = ui.add(
                                fastframe_ui::Combobox::multiple("nieuw-speler-groepen", &mut nieuw_groepen)
                                    .items(opties.into_iter().map(|g| {
                                        let lbl = g.clone();
                                        (g, lbl)
                                    }))
                                    .create(|s| s.trim().to_string())
                                    .placeholder(t("Kies of typ tag…"))
                                    .width((ui.available_width() - 4.0).max(160.0))
                                    .size(fastframe_ui::Size::Small)
                                    .cleanable(true),
                            );
                            if gresp.changed() {
                                nieuw_groepen.retain(|g| !g.trim().is_empty());
                                nieuw_groepen.dedup();
                                self.groepen_tekst.insert(String::new(), nieuw_groepen.join(", "));
                            }
                        },
                    );
                    form.field(
                        fastframe_ui::Field::new()
                            .label(t("Rol"))
                            .description(t("Bepaalt toegang en badge-icoon.")),
                        |ui| {
                            let sel_lbl = format!(
                                "{} {}",
                                crate::stijl::rol_icoon(&self.nieuwe_speler.role),
                                if self.nieuwe_speler.role == "kijker" { t("kijker") } else { self.nieuwe_speler.role.as_str() }
                            );
                            egui::ComboBox::from_id_salt("nieuw-rol").selected_text(sel_lbl).show_ui(ui, |ui| {
                                for r_id in ["user", "team_lead", "marshal", "admin", "server_admin", "kijker"] {
                                    let lbl = if r_id == "kijker" { t("kijker") } else { r_id };
                                    ui.selectable_value(&mut self.nieuwe_speler.role, r_id.into(), format!("{} {lbl}", crate::stijl::rol_icoon(r_id)));
                                }
                            });
                        },
                    );
                    form.footer(|ui| {
                        add_user = ui.add_enabled(kan_toevoegen, fastframe_ui::Button::primary(t("➕ Toevoegen")).small()).clicked();
                    });
                });
        });
        if add_user {
            let mut n = self.nieuwe_speler.clone();
            n.username = naam_trim;
            n.groups = nieuw_groepen;
            self.net.post("/api/users", n, Msg::Credentials);
            self.nieuwe_speler.username.clear();
            self.groepen_tekst.remove("");
        }
    }

    fn certificaten_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let actief_n = self.certs.iter().filter(|c| c.revoked.is_none()).count();
        let ingetrokken_n = self.certs.len().saturating_sub(actief_n);
        crate::stijl::pagina_kop(ui, egui_phosphor::regular::CERTIFICATE, t("Certificaten"), Some(t("Intrekken werkt direct: de telefoon wordt verbroken en komt er met dit certificaat niet meer in.")));
        fastframe_ui::Toolbar::new()
            .id_salt("certificaten-toolbar")
            .size(fastframe_ui::Size::Small)
            .bordered(true)
            .show(ui, |bar| {
                if bar.button(fastframe_ui::Button::new(egui_phosphor::regular::ARROW_CLOCKWISE).small()).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Certificaten);
                }
                bar.separator();
                bar.add(egui::Label::new(RichText::new(format!("Actief: {actief_n}")).small().strong().color(p.groen)));
                if ingetrokken_n > 0 {
                    bar.add(egui::Label::new(RichText::new(format!("Ingetrokken: {ingetrokken_n}")).small().strong().color(p.rood)));
                }
                bar.add(egui::Label::new(RichText::new(format!("Totaal: {}", self.certs.len())).small().color(p.zacht)));
                bar.right(|bar| {
                    bar.add(
                        fastframe_ui::Input::search(&mut self.cert_zoek)
                            .placeholder(t("Zoek certificaat…"))
                            .width(220.0)
                            .small(),
                    );
                });
            });
        ui.add_space(6.0);
        let q = self.cert_zoek.trim().to_lowercase();
        let mut certs: Vec<_> = self
            .certs
            .iter()
            .filter(|c| {
                q.is_empty()
                    || c.username.to_lowercase().contains(&q)
                    || c.uid.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || c.serial.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        let (ckol, casc) = self.cert_sort;
        certs.sort_by(|a, b| {
            let ord = match ckol {
                2 => a.issued.cmp(&b.issued),
                3 => a.expires.cmp(&b.expires),
                _ => a.username.cmp(&b.username),
            };
            if casc { ord } else { ord.reverse() }
        });
        let mut intrekken = None;
        if certs.is_empty() {
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, None, |ui| {
                ui.label(RichText::new(t("Geen certificaten gevonden.")).color(p.zacht));
            });
        } else {
            let sort_hdr = |ui: &mut egui::Ui, sort: &mut (u8, bool), kol: u8, label: &'static str| {
                let pijl = if sort.0 == kol { if sort.1 { " ▲" } else { " ▼" } } else { "" };
                if ui.add(egui::Button::new(RichText::new(format!("{}{pijl}", t(label))).strong().color(p.tekst)).frame(false)).clicked() {
                    if sort.0 == kol {
                        sort.1 = !sort.1;
                    } else {
                        *sort = (kol, true);
                    }
                }
            };
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                egui::Grid::new("certs").striped(true).num_columns(6).show(ui, |ui| {
                    sort_hdr(ui, &mut self.cert_sort, 0, "gebruiker");
                    ui.strong(t("apparaat"));
                    sort_hdr(ui, &mut self.cert_sort, 2, "uitgegeven");
                    sort_hdr(ui, &mut self.cert_sort, 3, "geldig tot");
                    ui.strong(t("serienummer"));
                    ui.label("");
                    ui.end_row();
                    for c in &certs {
                        ui.horizontal(|ui| {
                            crate::stijl::stip(ui, if c.revoked.is_none() { p.groen } else { p.rood }, 3.5);
                            ui.label(&c.username);
                        });
                        ui.label(c.uid.as_deref().unwrap_or(t("pakket/handmatig")));
                        ui.label(datum(&c.issued));
                        ui.label(datum(&c.expires));
                        ui.label(RichText::new(&c.serial[..12.min(c.serial.len())]).monospace().weak());
                        match &c.revoked {
                            Some(r) => {
                                ui.label(RichText::new(tf("ingetrokken {}", &[&datum(r)])).color(rood()));
                            }
                            None => {
                                if ui.small_button(t("intrekken")).clicked() {
                                    intrekken = Some((c.serial.clone(), c.username.clone()));
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        }
        if let Some((s, u)) = intrekken {
            let path = format!("/api/certs/{s}/revoke");
            self.vraag = Some((
                t("Certificaat intrekken?").into(),
                tf("Certificaat van {} intrekken? Die telefoon moet daarna opnieuw inschrijven.", &[&u]),
                Box::new(move |app: &App| app.actie("POST", &path, None, t("ingetrokken"), Some(Tab::Certificaten))),
            ));
        }
    }

    fn kaart_rij(&mut self, ui: &mut egui::Ui, k: &KaartKit) {
        ui.label(RichText::new(&k.naam).strong()).on_hover_text(&k.plaats);
        ui.label(if k.volledig { tf("veldkaart + {} objecten", &[&k.objecten]) } else { t("grens").into() });
        let l = &k.luchtfoto;
        if l.bezig {
            let pct = (l.klaar as f32 / l.totaal.max(1) as f32 * 100.0).clamp(0.0, 100.0);
            let p = crate::stijl::Palet::van(ui);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.add(fastframe_ui::Progress::new().small().tint(fastframe_ui::Tint::Primary));
                    ui.label(RichText::new(format!("{pct:.0}%")).small().strong().color(p.accent));
                    ui.label(RichText::new(tf("{}/{} tegels", &[&l.klaar, &l.totaal])).small().color(p.zacht));
                });
                ui.add(
                    fastframe_ui::Progress::new()
                        .style(&fastframe_ui::progress_styles::Linear)
                        .value(Some(pct))
                        .tint(fastframe_ui::Tint::Primary)
                        .width(190.0),
                );
            });
        } else if l.aanwezig {
            let p = crate::stijl::Palet::van(ui);
            crate::stijl::badge(
                ui,
                &format!("{} z{}-{} · {:.1} MB", egui_phosphor::regular::CHECK_CIRCLE, k.min_zoom, k.max_zoom, l.bytes as f64 / 1_048_576.0),
                crate::stijl::leesbaar_op(p.groen),
                p.groen,
            );
        } else if ui.add(fastframe_ui::Button::primary(tf("⬇ luchtfoto ophalen (z{}-{})", &[&k.min_zoom, &k.max_zoom])).small()).on_hover_text(t("PDOK 8 cm, wordt op de server bewaard en in het pakket gestopt")).clicked() {
            self.actie("POST", &format!("/api/kaartpakketten/{}/luchtfoto", k.slug), None, t("luchtfoto wordt opgehaald"), Some(Tab::Bestanden));
        }
        ui.horizontal(|ui| {
            if ui.small_button(format!("{} Bekijk", egui_phosphor::regular::EYE)).on_hover_text(t("Bekijk objecten, lagen en details van dit kaartpakket")).clicked() {
                self.kit_viewer = Some(k.clone());
                self.kit_viewer_objs.clear();
                self.net.get(&format!("/api/kaartpakketten/{}/objecten", k.slug), Msg::KitViewerObjs);
            }
            if ui.small_button("📦 .zip").on_hover_text(t("Downloaden en in ATAK openen (Import Manager)")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/kaartpakketten/{}/pakket", k.slug))));
            }
            if ui.small_button(t("☁ op server")).on_hover_text(t("Zichtbaar in ATAK onder Data Packages (download van de server)")).clicked() {
                self.actie("POST", &format!("/api/kaartpakketten/{}/publiceer", k.slug), Some(serde_json::json!({"push": false})), t("kaartpakket staat op de server"), Some(Tab::Bestanden));
            }
            if ui.small_button(t("📲 naar alle telefoons")).on_hover_text(t("ATAK vraagt elke speler om het pakket te downloaden")).clicked() {
                let naam = k.naam.clone();
                let slug = k.slug.clone();
                self.vraag = Some((
                    tf("Kaartpakket {} naar alle verbonden telefoons sturen?", &[&naam]),
                    t("Versturen").into(),
                    Box::new(move |app: &App| {
                        app.actie("POST", &format!("/api/kaartpakketten/{slug}/publiceer"), Some(serde_json::json!({"push": true})), t("kaartpakket verstuurd"), Some(Tab::Bestanden));
                    }),
                ));
            }
            if k.gepubliceerd.is_some() {
                ui.label(RichText::new("☁").color(Color32::LIGHT_GREEN)).on_hover_text(t("staat op de server"));
            }
        });
        ui.end_row();
    }

    fn bestanden_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        ui.heading(t("Bestanden en data packages"));
        ui.add_space(4.0);
        fastframe_ui::Toolbar::new()
            .id_salt("bestanden-toolbar")
            .size(fastframe_ui::Size::Small)
            .bordered(true)
            .show(ui, |bar| {
                if bar.button(fastframe_ui::Button::new("⟳").small()).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Bestanden);
                }
                bar.separator();
                bar.add(egui::Label::new(RichText::new(format!("{} velden · {} bestanden", self.kaarten.len(), self.files.len())).small().color(p.zacht)));
                if self.kaarten.iter().any(|k| k.luchtfoto.bezig) {
                    bar.separator();
                    bar.add(fastframe_ui::Progress::new().small().tint(fastframe_ui::Tint::Primary));
                }
            });
        ui.add_space(4.0);
        // voortgang luchtfoto bijhouden
        let nu = ui.input(|i| i.time);
        if self.kaarten.iter().any(|k| k.luchtfoto.bezig) && nu - self.kaarten_ververs > 2.0 {
            self.kaarten_ververs = nu;
            self.net.get("/api/kaartpakketten", Msg::Kaarten);
        }
        let mut weg = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(RichText::new(t("🗺 Kaartpakketten")).heading());
            ui.label(RichText::new(t("Per veld een offline luchtfoto en kaartlagen. Objecten, spawns en de geprinte veldkaart zijn alleen inbegrepen als ze beschikbaar zijn.")).weak());
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, Some(p.groen), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(t("3D-velden & terreinen"));
                    crate::stijl::badge(ui, "PlayCanvas · PDOK / AHN", crate::stijl::leesbaar_op(p.groen), p.groen);
                });
                ui.label(RichText::new(t("De 3D-velden vragen een apart wachtwoord. Blood Bounds: de Safe Zone volgt de gescande schuur. Andere punten op de schets kunnen 10–15 m afwijken.")).color(p.tekst));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(fastframe_ui::Button::primary(t("Alle 3D-velden ↗")).small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("/3d/"));
                    }
                    if ui.add(fastframe_ui::Button::new("Blood Bounds 3D ↗").small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("/bloodbounds/3d/"));
                    }
                    if ui.add(fastframe_ui::Button::new("Balls & Arrows 3D ↗").small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("/ballsandarrows/3d/"));
                    }
                });
            });
            ui.add_space(4.0);
            crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("ATAK-Maps collectie (MIT)");
                    crate::stijl::badge(ui, "PDOK + OpenTopo + Esri", crate::stijl::leesbaar_op(p.blauw), p.blauw);
                });
                ui.label(RichText::new("Elke connectie-.zip bevat standaard Nederlandse PDOK (8 cm + BRT), OpenTopoMap en Esri World kaarten. Extra kaarten/overlays uit joshuafuller/ATAK-Maps: basiskaarten in atak/imagery/mobile/mapsources/ en “+” overlays in atak/grg/.").small().color(p.zacht));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(fastframe_ui::Button::primary("ATAK-Maps Explorer ↗").small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://joshuafuller.github.io/ATAK-Maps/maps/"));
                    }
                    if ui.add(fastframe_ui::Button::new("Volledige Release ZIP ↗").small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/joshuafuller/ATAK-Maps/releases/latest"));
                    }
                    if ui.add(fastframe_ui::Button::ghost("Installatiegids ↗").small()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://joshuafuller.github.io/ATAK-Maps/install-guide/"));
                    }
                });
            });
            ui.add_space(6.0);
            let kaarten = self.kaarten.clone();
            egui::Grid::new("kaarten-vol").striped(true).num_columns(4).show(ui, |ui| {
                for k in kaarten.iter().filter(|k| k.volledig) {
                    self.kaart_rij(ui, k);
                }
            });
            egui::CollapsingHeader::new(tf("Andere velden ({}, alleen grens en luchtfoto)", &[&kaarten.iter().filter(|k| !k.volledig).count()])).show(ui, |ui| {
                egui::Grid::new("kaarten-basis").striped(true).num_columns(4).show(ui, |ui| {
                    for k in kaarten.iter().filter(|k| !k.volledig) {
                        self.kaart_rij(ui, k);
                    }
                });
            });
            ui.add_space(12.0);
            self.plugins_blok(ui);
            ui.add_space(12.0);
            let p = crate::stijl::Palet::van(ui);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("📦 Bestanden op de server")).heading());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.bestand_zoek).hint_text(t("Zoek bestand…")).desired_width(200.0));
                });
            });
            let q = self.bestand_zoek.trim().to_lowercase();
            let files: Vec<_> = self
                .files
                .iter()
                .filter(|f| q.is_empty() || f.name.to_lowercase().contains(&q) || f.uploader.as_deref().unwrap_or("").to_lowercase().contains(&q))
                .cloned()
                .collect();
            if files.is_empty() {
                crate::stijl::kaartje(ui, None, |ui| {
                    ui.label(RichText::new(t("Geen bestanden gevonden.")).color(p.zacht));
                });
            } else {
                egui::Grid::new("files").striped(true).num_columns(6).show(ui, |ui| {
                    for h in ["naam", "grootte", "van", "wanneer", "zichtbaar", ""] {
                        ui.strong(t(h));
                    }
                    ui.end_row();
                    for f in &files {
                        ui.label(&f.name);
                        ui.label(format!("{:.1} kB", f.size as f64 / 1024.0));
                        ui.label(f.uploader.as_deref().unwrap_or("–"));
                        ui.label(datum(&f.created));
                        ui.label(&f.tool);
                        ui.horizontal(|ui| {
                            if ui.small_button(egui_phosphor::regular::EYE).on_hover_text(t("Details bekijken")).clicked() {
                                self.zip_entries.clear();
                                if f.name.to_lowercase().ends_with(".zip") {
                                    self.net.get(&format!("/api/files/{}/zip", f.hash), Msg::ZipEntries);
                                }
                                self.bestand_viewer = Some(f.clone());
                            }
                            if ui.small_button("⬇").clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/files/{}", f.hash))));
                            }
                            if ui.small_button(RichText::new("🗑").color(rood())).clicked() {
                                weg = Some(f.hash.clone());
                            }
                        });
                        ui.end_row();
                    }
                });
            }
        });
        if let Some(h) = weg {
            self.actie("DELETE", &format!("/api/files/{h}"), None, t("bestand verwijderd"), Some(Tab::Bestanden));
        }
    }

    fn plugins_blok(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(t("🧩 ATAK-plugins (updateserver)")).heading());
        ui.label(
            RichText::new(t("Sleep een plugin-APK op deze pagina om hem op de server te zetten (zelfde pakket = nieuwe versie). ATAK installeert en werkt plugins dan zelf bij. Release-ATAK (Play Store) laadt alleen plugins die door TAK.gov ondertekend zijn."))
                .weak(),
        );
        ui.horizontal(|ui| {
            ui.label("ATAK → Plugins → ⚙ → Update Server:");
            ui.monospace(&self.plugins.url);
            if ui.small_button("📋").on_hover_text(t("kopiëren")).clicked() {
                ui.ctx().copy_text(self.plugins.url.clone());
            }
        });
        ui.label(RichText::new(t("Verbindingspakketten van skirmtak zetten dit vanzelf goed.")).weak().small());
        let admin = self.me().is_some_and(|u| u.is_admin());
        // APK's slepen en neerzetten
        let gevallen: Vec<_> = ui.ctx().input(|i| i.raw.dropped_files.clone());
        for f in gevallen {
            let naam = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if !naam.to_lowercase().ends_with(".apk") {
                continue;
            }
            if !admin {
                self.melden(t("alleen beheerders kunnen plugins uploaden"), true, ui.ctx());
                continue;
            }
            let (tx, ctx) = self.net.inbox();
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(async move {
                let r = f.bytes_async().await;
                let _ = tx.send(Msg::ApkGelezen(naam, r));
                ctx.request_repaint();
            });
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = tx.send(Msg::ApkGelezen(naam, f.bytes()));
                ctx.request_repaint();
            }
        }
        if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
            ui.label(RichText::new(t("⬇ loslaten om te uploaden")).strong().color(Color32::from_rgb(90, 200, 120)));
        }
        if self.plugins.plugins.is_empty() {
            ui.label(RichText::new(t("Nog geen plugins.")).italics());
            return;
        }
        let mut weg = None;
        egui::Grid::new("plugins").striped(true).num_columns(6).show(ui, |ui| {
            for h in ["", "plugin", "versie", "voor ATAK", "grootte", ""] {
                ui.strong(t(h));
            }
            ui.end_row();
            for p in &self.plugins.plugins {
                ui.label("🧩");
                ui.vertical(|ui| {
                    ui.set_min_width(300.0);
                    ui.strong(&p.naam);
                    ui.label(RichText::new(&p.pakket).weak().small());
                    if !p.beschrijving.is_empty() {
                        ui.label(RichText::new(&p.beschrijving).small());
                    }
                });
                ui.label(format!("{} ({})", p.versie, p.versiecode));
                ui.label(p.plugin_api.rsplit('@').next().unwrap_or("?")).on_hover_text(tf("plugin-api: {}\nminimaal Android API {}", &[&p.plugin_api, &p.min_sdk.map(|v| v.to_string()).unwrap_or("?".into())]));
                ui.label(format!("{:.1} MB", p.grootte as f64 / 1_048_576.0));
                ui.horizontal(|ui| {
                    if ui.small_button("⬇").on_hover_text(t("APK downloaden")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/plugins/{}/apk", p.pakket))));
                    }
                    if admin && ui.small_button(RichText::new("🗑").color(rood())).on_hover_text(t("van de updateserver halen")).clicked() {
                        weg = Some(p.pakket.clone());
                    }
                });
                ui.end_row();
            }
        });
        if let Some(p) = weg {
            self.actie("DELETE", &format!("/api/plugins/{p}"), None, t("plugin verwijderd"), Some(Tab::Bestanden));
        }
    }

    pub(super) fn chat_randkleur(&self, c: &CotNotice, p: crate::stijl::Palet) -> Color32 {
        if c.emergency.as_ref().is_some_and(|e| !e.1) {
            return p.rood;
        }
        if let Some(team) = c.team.as_deref().filter(|t| !t.is_empty()) {
            return kaart::team_kleur(team);
        }
        let afz = c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("");
        if afz.eq_ignore_ascii_case("hq") || c.sender.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("hq")) {
            return p.accent;
        }
        if !afz.is_empty() {
            if let Some(u) = self.units.values().find(|u| u.callsign.as_deref().is_some_and(|cs| cs.eq_ignore_ascii_case(afz))) {
                if let Some(team) = u.team.as_deref().filter(|t| !t.is_empty()) {
                    return kaart::team_kleur(team);
                }
            }
        }
        p.blauw
    }

    fn commandopost_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        let smal = crate::stijl::smal(ui.ctx());
        let chat_paneel = |app: &mut App, ui: &mut egui::Ui| {
            // Verzamel bekende groeps-/teamkamers uit gebruikers, groepen in chat en EUDs.
            let mut kamers: Vec<String> = app
                .users
                .iter()
                .flat_map(|u| u.groups.clone())
                .filter(|g| !g.is_empty() && g != "*" && g != "__ANON__")
                .collect();
            for c in &app.chat {
                if let Some(k) = c.chat.as_deref() {
                    if !k.is_empty() && k != "All Chat Rooms" && !c.private {
                        kamers.push(k.to_string());
                    }
                }
            }
            kamers.sort();
            kamers.dedup();

            // Tel berichten per tabblad voor ongelezen-tellers.
            let tel_tab = |tab: &str| -> usize {
                app.chat
                    .iter()
                    .filter(|c| match tab {
                        "" => true,
                        "__PRIVE__" => c.private,
                        k => !c.private && (c.chat.as_deref() == Some(k) || c.groups.iter().any(|g| g == k)),
                    })
                    .count()
            };
            // Huidige tabblad is gelezen.
            let nu_actief = tel_tab(&app.cp_tab);
            app.cp_gezien.insert(app.cp_tab.clone(), nu_actief);

            // Chattabbladen-balk (Alle, per team/groep, Privé)
            egui::ScrollArea::horizontal().id_salt("cp-tabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut tabs: Vec<(String, String, Option<Color32>)> = vec![("".into(), t("Alle").to_string(), None)];
                    for k in &kamers {
                        tabs.push((k.clone(), k.clone(), Some(kaart::team_kleur(k))));
                    }
                    tabs.push(("__PRIVE__".into(), t("Privé").to_string(), Some(p.geel)));

                    for (key, lbl, dot) in tabs {
                        let actief = app.cp_tab == key;
                        let totaal = tel_tab(&key);
                        let gezien = app.cp_gezien.get(&key).copied().unwrap_or(0);
                        let ongelezen = if actief { 0 } else { totaal.saturating_sub(gezien) };
                        let tekst = if ongelezen > 0 { format!("{lbl} ({ongelezen})") } else { lbl };
                        let resp = ui.add(
                            egui::Button::new(RichText::new(tekst).size(12.5).strong().color(if actief { p.accent } else { p.tekst }))
                                .fill(if actief { p.accent_bg } else { p.vlak })
                                .stroke(egui::Stroke::new(1.0, if actief { p.accent } else { p.rand }))
                                .corner_radius(egui::CornerRadius::same(7)),
                        );
                        if let Some(dk) = dot {
                            let r = resp.rect;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(r.left_top(), egui::pos2(r.left() + 3.0, r.bottom())),
                                egui::CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 },
                                dk,
                            );
                        }
                        if resp.clicked() {
                            app.cp_tab = key.clone();
                            app.cp_gezien.insert(key.clone(), totaal);
                            // Automatisch doel in de invoerbalk afstemmen op het gekozen tabblad.
                            match key.as_str() {
                                "" => app.chat_naar = Target::All,
                                "__PRIVE__" => {}
                                g => app.chat_naar = Target::Group { group: g.to_string() },
                            }
                        }
                    }
                });
            });
            ui.add_space(4.0);

            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("Chat").color(p.tekst));
                ui.add(egui::TextEdit::singleline(&mut app.cp_zoek).hint_text(t("Zoek bericht…")).desired_width(150.0));
                for (val, lbl) in [(0u8, t("Alle")), (2, "HQ"), (3, "SOS")] {
                    let actief = app.cp_filter == val;
                    let b = egui::Button::new(RichText::new(lbl).size(12.0).color(if actief { p.accent } else { p.zacht }))
                        .fill(if actief { p.accent_bg } else { Color32::TRANSPARENT })
                        .corner_radius(egui::CornerRadius::same(10));
                    if ui.add(b).clicked() {
                        app.cp_filter = val;
                    }
                }
            });
            let q = app.cp_zoek.trim().to_lowercase();
            let gefilterd: Vec<_> = app
                .chat
                .iter()
                .filter(|c| {
                    let ok_tab = match app.cp_tab.as_str() {
                        "" => true,
                        "__PRIVE__" => c.private,
                        k => !c.private && (c.chat.as_deref() == Some(k) || c.groups.iter().any(|g| g == k)),
                    };
                    let ok_f = match app.cp_filter {
                        2 => c.chat_sender.as_deref().or(c.callsign.as_deref()).is_some_and(|s| s.eq_ignore_ascii_case("hq")) || c.sender.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("hq")),
                        3 => c.emergency.as_ref().is_some_and(|e| !e.1),
                        _ => true,
                    };
                    let ok_q = q.is_empty()
                        || c.remarks.to_lowercase().contains(&q)
                        || c.chat_sender.as_deref().unwrap_or("").to_lowercase().contains(&q)
                        || c.callsign.as_deref().unwrap_or("").to_lowercase().contains(&q);
                    ok_tab && ok_f && ok_q
                })
                .cloned()
                .collect();
            let max_h = if smal { 320.0 } else { (ui.available_height() - 62.0).max(160.0) };
            egui::ScrollArea::vertical().id_salt("cp-chat").auto_shrink([false, false]).stick_to_bottom(true).max_height(max_h).show(ui, |ui| {
                if gefilterd.is_empty() {
                    ui.add_space(12.0);
                    ui.label(RichText::new(t("Nog geen berichten.")).color(p.zacht));
                }
                let eigen_naam = app.me().map(|m| m.username.clone()).unwrap_or_default();
                let mut vorige: Option<String> = None;
                for (msg_i, c) in gefilterd.iter().enumerate() {
                    let afzender = c.chat_sender.as_deref().or(c.callsign.as_deref()).unwrap_or("?").to_string();
                    let kamer = c.chat.as_deref().unwrap_or("");
                    let zelfde = vorige.as_deref() == Some(afzender.as_str());
                    vorige = Some(afzender.clone());
                    let is_eigen = (!eigen_naam.is_empty() && afzender.eq_ignore_ascii_case(&eigen_naam))
                        || c.sender.as_deref().is_some_and(|s| !eigen_naam.is_empty() && s.eq_ignore_ascii_case(&eigen_naam));
                    let align = if is_eigen {
                        fastframe_ui::MessageAlignment::End
                    } else {
                        fastframe_ui::MessageAlignment::Start
                    };
                    let variant = if is_eigen {
                        fastframe_ui::BubbleVariant::Filled
                    } else {
                        fastframe_ui::BubbleVariant::Secondary
                    };
                    let rand = app.chat_randkleur(c, p);
                    let vers = chrono::DateTime::parse_from_rfc3339(&c.time)
                        .ok()
                        .map(|t| (1.0 - (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_milliseconds() as f32 / 15_000.0).clamp(0.0, 1.0))
                        .unwrap_or(0.0);
                    if vers > 0.0 {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
                    }
                    let mut msg = fastframe_ui::Message::new()
                        .id_salt(("cp-msg", msg_i, c.time.as_str()))
                        .alignment(align)
                        .content_inset(false);
                    if !zelfde || c.private {
                        let kop = if !kamer.is_empty() {
                            format!("{afzender} → {kamer}")
                        } else {
                            afzender.clone()
                        };
                        msg = msg.author(kop).time(klok(&c.time));
                        if !is_eigen {
                            msg = msg.avatar(fastframe_ui::Avatar::new().name(afzender.clone()).small());
                        }
                    } else if !is_eigen {
                        msg = msg.empty_avatar();
                    }
                    let bubble_w = (ui.available_width() * 0.80).clamp(160.0, 560.0);
                    msg.show(ui, |ui| {
                        fastframe_ui::Bubble::new()
                            .id_salt(("cp-bub", msg_i, c.time.as_str()))
                            .alignment(align)
                            .variant(variant)
                            .max_width(bubble_w)
                            .show(ui, |ui| {
                                if c.private {
                                    crate::stijl::badge(ui, t("privé"), p.geel, p.accent_bg);
                                }
                                let _ = rand;
                                ui.add(egui::Label::new(RichText::new(&c.remarks)).wrap());
                            });
                    });
                    ui.add_space(if zelfde { 2.0 } else { 6.0 });
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let tekst = match &app.chat_naar {
                    Target::All => t("iedereen").to_string(),
                    Target::Group { group } => tf("groep {}", &[group]),
                    Target::Callsign { callsign } => callsign.clone(),
                };
                egui::ComboBox::from_id_salt("chat-naar").selected_text(tekst).show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.chat_naar, Target::All, t("iedereen"));
                    let mut gs: Vec<String> = app.users.iter().flat_map(|u| u.groups.clone()).filter(|g| g != "*").collect();
                    gs.sort();
                    gs.dedup();
                    for g in gs {
                        ui.selectable_value(&mut app.chat_naar, Target::Group { group: g.clone() }, tf("groep {}", &[&g]));
                    }
                    for e in app.euds.iter().filter(|e| e.connected) {
                        if let Some(cs) = &e.callsign {
                            ui.selectable_value(&mut app.chat_naar, Target::Callsign { callsign: cs.clone() }, cs);
                        }
                    }
                });
                let r = ui.add(egui::TextEdit::singleline(&mut app.chat_tekst).hint_text(t("bericht…")).desired_width((ui.available_width() - 74.0).max(80.0)));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button(t("Stuur")).clicked() || enter) && !app.chat_tekst.trim().is_empty() {
                    let mut body = serde_json::to_value(&app.chat_naar).unwrap_or_default();
                    body["text"] = app.chat_tekst.trim().into();
                    app.actie("POST", "/api/chat", Some(body), t("chat verstuurd"), None);
                    app.chat_tekst.clear();
                }
            });
        };
        let omroep_paneel = |app: &mut App, ui: &mut egui::Ui| {
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.heading(RichText::new(t("Omroep / alarm")).color(p.tekst));
                ui.label(RichText::new(t("Gaat als noodmelding naar alle telefoons (ATAK laat hem knipperen en piepen).")).small().color(p.zacht));
                ui.add_space(4.0);
                // Omroep-sjablonen (F12): 1 klik vult soort en tekst in; "zeker weten" blijft de rem.
                ui.horizontal_wrapped(|ui| {
                    for (label, soort, tekst) in [
                        ("START", "Ring The Bell", "START — spel begint!"),
                        ("NOG 5 MIN", "Ring The Bell", "Nog 5 minuten speeltijd."),
                        ("CEASE FIRE", "911 Alert", "CEASE FIRE — iedereen direct stoppen!"),
                        ("ENDEX", "Ring The Bell", "ENDEX — einde spel, wapens veilig en terug naar de safe zone."),
                        ("MEDIC", "911 Alert", "MEDIC nodig! Real-world of in-game check."),
                    ] {
                        if ui.small_button(label).clicked() {
                            app.omroep.0 = soort.to_string();
                            app.omroep.1 = tekst.to_string();
                        }
                    }
                });
                ui.add_space(4.0);
                egui::ComboBox::from_id_salt("omroep-soort").selected_text(&app.omroep.0).show_ui(ui, |ui| {
                    for s in ["Ring The Bell", "911 Alert", "In Contact", "Geo-fence Breached"] {
                        ui.selectable_value(&mut app.omroep.0, s.to_string(), s);
                    }
                });
                ui.add(egui::TextEdit::multiline(&mut app.omroep.1).hint_text(t("tekst, bijv. CEASE FIRE")).desired_rows(2).desired_width(f32::INFINITY));
                crate::stijl::schakelaar(ui, &mut app.omroep.2, t("zeker weten"));
                let (lat, lon) = app.kaart.detached().map(|pt| (pt.y(), pt.x())).unwrap_or((0.0, 0.0));
                ui.horizontal_wrapped(|ui| {
                    let knop = egui::Button::new(RichText::new(t("📣 Omroepen")).strong().color(Color32::WHITE)).fill(p.rood);
                    if ui.add_enabled(app.omroep.2, knop).clicked() {
                        let body = serde_json::json!({"kind": app.omroep.0, "text": app.omroep.1, "lat": lat, "lon": lon, "cancel": false});
                        app.actie("POST", "/api/emergency", Some(body), t("omroep verstuurd"), None);
                        app.omroep.2 = false;
                    }
                    if ui.button(t("Omroep stoppen")).clicked() {
                        let body = serde_json::json!({"kind": app.omroep.0, "text": "", "lat": lat, "lon": lon, "cancel": true});
                        app.actie("POST", "/api/emergency", Some(body), t("omroep gestopt"), None);
                    }
                });
            });
            ui.add_space(10.0);
            ui.heading(RichText::new(t("Actieve noodmeldingen")).color(p.tekst));
            let actief: Vec<_> = app.units.values().filter(|c| c.emergency.as_ref().is_some_and(|e| !e.1)).cloned().collect();
            if actief.is_empty() {
                ui.label(RichText::new(t("Geen actieve noodmeldingen.")).color(p.zacht));
            } else {
                for c in actief {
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
                    });
                    ui.add_space(4.0);
                }
            }
        };
        if smal {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                omroep_paneel(self, ui);
                ui.add_space(12.0);
                chat_paneel(self, ui);
            });
        } else {
            ui.columns(2, |cols| {
                chat_paneel(self, &mut cols[0]);
                omroep_paneel(self, &mut cols[1]);
            });
        }
    }

    /// Spraak (ingebouwde Mumble-server): kanalen, wie er in zit en wie praat; hoe je verbindt.
    fn spraak_tab(&mut self, ui: &mut egui::Ui) {
        let nu = ui.input(|i| i.time);
        if nu - self.mumble_ververs > 2.0 {
            self.mumble_ververs = nu;
            self.ververs(Tab::Spraak);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        let p = crate::stijl::Palet::van(ui);
        crate::stijl::pagina_kop(ui, egui_phosphor::regular::HEADPHONES, t("Spraak (Mumble)"), Some(t("Teamkanalen zijn alleen voor groepsleden. Onder PMR446 zie je per kanaal of spraak aanstaat.")));
        let Some(m) = self.mumble.clone() else {
            ui.label(RichText::new(t("laden…")).color(p.zacht));
            return;
        };
        if !m.enabled {
            crate::stijl::lege_staat(ui, egui_phosphor::regular::MICROPHONE_SLASH, t("Spraakserver staat uit"), t("Zet hem aan onder Instellingen → Spraak (Mumble) en herstart de server."));
            return;
        }
        let me = self.me().map(|u| u.username.clone()).unwrap_or_default();
        let aantal: usize = m.kanalen.iter().map(|k| k.gebruikers.iter().filter(|g| !g.bot).count()).sum();
        crate::stijl::kaartje(ui, Some(p.accent), |ui| {
            ui.horizontal_wrapped(|ui| {
                crate::stijl::badge(ui, &format!("{aantal} {}", t("verbonden")), if aantal > 0 { crate::stijl::leesbaar_op(p.groen) } else { p.zacht }, if aantal > 0 { p.groen } else { p.vlak2 });
                ui.label(RichText::new(tf("Server {}:{} · Mumla (Android) / Mumble (iPhone, pc)", &[&m.host, &m.port])).color(p.tekst));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !me.is_empty() && ui.button(format!("{} {}", egui_phosphor::regular::HEADPHONES, t("Openen in Mumla/Mumble"))).on_hover_text(t("Op de telefoon: opent de app met deze server")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mumble://{me}@{}:{}/?title=SkirmTAK&version=1.2.0", m.host, m.port)));
                    }
                });
            });
            if m.mag_beheren {
                ui.label(RichText::new(t("Admin-tip: sleep spelers direct tussen kanalen om ze te verplaatsen.")).small().color(p.zacht));
                if m.kanalen.iter().any(|k| k.pmr_spreken.is_some()) {
                    ui.small(t("PMR-schakelaars gelden voor iedereen tot de server herstart."));
                }
            }
        });
        ui.add_space(8.0);
        let is_admin = m.mag_beheren;
        let mut acties: Vec<(&'static str, serde_json::Value, String)> = vec![];
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut boom = |ui: &mut egui::Ui, alle: &[MumbleKanaal]| {
                fn rec(
                    ui: &mut egui::Ui,
                    alle: &[MumbleKanaal],
                    ouder: Option<u32>,
                    diepte: usize,
                    is_admin: bool,
                    p: crate::stijl::Palet,
                    acties: &mut Vec<(&'static str, serde_json::Value, String)>,
                ) {
                    for k in alle.iter().filter(|k| k.parent == ouder) {
                        let (_, dropped) = ui.dnd_drop_zone::<String, ()>(
                            egui::Frame::new()
                                .fill(if diepte == 0 { p.vlak2 } else { p.vlak })
                                .stroke(egui::Stroke::new(1.0, p.rand))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6)),
                            |ui| {
                                ui.set_width((ui.available_width() - diepte as f32 * 18.0).max(200.0));
                                ui.horizontal(|ui| {
                                    let icoon = if k.pmr.is_some() {
                                        egui_phosphor::regular::RADIO
                                    } else if ouder.is_none() {
                                        egui_phosphor::regular::HOUSE
                                    } else {
                                        egui_phosphor::regular::HASH
                                    };
                                    ui.label(RichText::new(format!("{icoon} {}", k.naam)).strong().color(p.tekst));
                                    if let Some(c) = k.pmr {
                                        ui.label(RichText::new(format!("{:.5} MHz", 446.00625 + (c as f64 - 1.0) * 0.0125)).small().color(p.zacht));
                                    }
                                    let cnt = k.gebruikers.iter().filter(|g| !g.bot).count();
                                    if cnt > 0 {
                                        crate::stijl::badge(ui, &cnt.to_string(), p.accent, p.accent_bg);
                                    }
                                });
                                if let Some(mut aan) = k.pmr_spreken {
                                    ui.horizontal_wrapped(|ui| {
                                        let label = |aan| if aan { t("Spraak aan") } else { t("Alleen luisteren") };
                                        if is_admin {
                                            let tekst = label(aan);
                                            if crate::stijl::schakelaar(ui, &mut aan, tekst).changed() {
                                                acties.push((
                                                    "/api/mumble/pmr_spreken",
                                                    serde_json::json!({"channel_id": k.id, "enabled": aan}),
                                                    format!("{} · {}", k.naam, label(aan)),
                                                ));
                                            }
                                        } else {
                                            ui.label(label(aan));
                                        }
                                        if k.pmr_zender {
                                            ui.label(RichText::new(t("Spraak aan = ook uitzenden via de portofoon")).small().color(p.rood));
                                        }
                                    });
                                }
                                for g in &k.gebruikers {
                                    ui.horizontal(|ui| {
                                        ui.add_space(10.0);
                                        let (icoon, kleur) = if g.praat {
                                            (egui_phosphor::regular::SPEAKER_HIGH, p.groen)
                                        } else if g.deaf {
                                            (egui_phosphor::regular::SPEAKER_SLASH, p.zacht)
                                        } else if g.mute {
                                            (egui_phosphor::regular::MICROPHONE_SLASH, p.zacht)
                                        } else {
                                            ("•", p.tekst)
                                        };
                                        let row = |ui: &mut egui::Ui| {
                                            ui.label(RichText::new(icoon).color(kleur));
                                            let lbl = RichText::new(&g.naam).color(kleur);
                                            ui.label(if g.bot { lbl.italics() } else { lbl });
                                        };
                                        if is_admin && !g.bot {
                                            let id = ui.scope_id().with(("mbl-u", k.id, &g.naam));
                                            ui.dnd_drag_source(id, g.naam.clone(), |ui| {
                                                ui.horizontal(row);
                                            });
                                        } else {
                                            row(ui);
                                        }
                                        if is_admin && !g.bot {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button(egui_phosphor::regular::USER_MINUS).on_hover_text(t("Uit spraak kicken")).clicked() {
                                                    acties.push(("/api/mumble/kick", serde_json::json!({"name": g.naam}), format!("{} gekickt", g.naam)));
                                                }
                                                let d_ico = egui_phosphor::regular::SPEAKER_SLASH;
                                                if ui.small_button(RichText::new(d_ico).color(if g.deaf { p.rood } else { p.zacht })).on_hover_text("Deafen / Undeafen").clicked() {
                                                    acties.push(("/api/mumble/mute", serde_json::json!({"name": g.naam, "mute": !g.deaf, "deaf": !g.deaf}), format!("{} bijgewerkt", g.naam)));
                                                }
                                                let m_ico = egui_phosphor::regular::MICROPHONE_SLASH;
                                                if ui.small_button(RichText::new(m_ico).color(if g.mute { p.accent } else { p.zacht })).on_hover_text("Mute / Unmute").clicked() {
                                                    acties.push(("/api/mumble/mute", serde_json::json!({"name": g.naam, "mute": !g.mute, "deaf": g.deaf}), format!("{} bijgewerkt", g.naam)));
                                                }
                                            });
                                        }
                                    });
                                }
                            },
                        );
                        if is_admin {
                            if let Some(wie) = dropped {
                                acties.push(("/api/mumble/move", serde_json::json!({"name": (*wie).clone(), "channel_id": k.id}), format!("{} → {}", *wie, k.naam)));
                            }
                        }
                        ui.add_space(4.0);
                        rec(ui, alle, Some(k.id), diepte + 1, is_admin, p, acties);
                    }
                }
                rec(ui, alle, None, 0, is_admin, p, &mut acties);
            };
            boom(ui, &m.kanalen);
        });
        for (path, body, msg) in acties {
            self.actie("POST", path, Some(body), &msg, Some(Tab::Spraak));
        }
    }

    fn mesh_tab(&mut self, ui: &mut egui::Ui) {
        // elke 5 s verversen zolang de tab open is
        let nu = ui.input(|i| i.time);
        if nu - self.mesh_ververs > 5.0 {
            self.mesh_ververs = nu;
            self.ververs(Tab::Mesh);
        }
        let p = crate::stijl::Palet::van(ui);
        ui.horizontal(|ui| {
            crate::stijl::pagina_kop(ui, egui_phosphor::regular::BROADCAST, "Mesh & LoRa", Some(t("Off-grid LoRa-gateways en live node-status als backup voor 5G.")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(egui_phosphor::regular::ARROW_CLOCKWISE).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Mesh);
                    self.meshcore_next = 0.0;
                }
            });
        });
        self.meshcore_panel(ui);
        ui.strong("Meshtastic");
        let Some(gws) = self.mesh.clone() else {
            ui.label(RichText::new(t("laden…")).color(p.zacht));
            return;
        };
        if gws.is_empty() {
            crate::stijl::lege_staat(ui, egui_phosphor::regular::BROADCAST, t("Geen gateway ingesteld"), t("Voeg er een toe onder Instellingen → Meshtastic (serial:/dev/ttyACM0 of tcp://<ip>:4403)."));
            return;
        }
        let online_gw = gws.iter().filter(|g| g.connected).count();
        let total_nodes: usize = gws.iter().map(|g| g.nodes.len()).sum();
        let total_rx: u64 = gws.iter().map(|g| g.received).sum();
        let total_tx: u64 = gws.iter().map(|g| g.sent).sum();
        ui.horizontal_wrapped(|ui| {
            crate::stijl::kpi_kaart(ui, "GATEWAYS", &format!("{online_gw}/{}", gws.len()), if online_gw > 0 { p.groen } else { p.rood }, None);
            crate::stijl::kpi_kaart(ui, "NODES", &total_nodes.to_string(), p.blauw, None);
            crate::stijl::kpi_kaart(ui, "ONTVANGEN", &total_rx.to_string(), p.tekst, None);
            crate::stijl::kpi_kaart(ui, "VERSTUURD", &total_tx.to_string(), p.accent, None);
        });
        ui.add_space(6.0);
        crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("Bericht naar het mesh:")).strong().color(p.tekst));
                let r = ui.add(egui::TextEdit::singleline(&mut self.mesh_tekst).desired_width(380.0).hint_text(t("bijv. Einde spel, terug naar de safezone")));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button(format!("{} {}", egui_phosphor::regular::PAPER_PLANE_TILT, t("Versturen"))).clicked() || enter) && !self.mesh_tekst.trim().is_empty() {
                    let tekst = std::mem::take(&mut self.mesh_tekst);
                    self.actie("POST", "/api/mesh/send", Some(serde_json::json!({"text": tekst})), t("naar het mesh gestuurd"), Some(Tab::Mesh));
                }
            });
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for g in &gws {
                crate::stijl::kaartje(ui, Some(if g.connected { p.groen } else { p.rood }), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        crate::stijl::stip(ui, if g.connected { p.groen } else { p.rood }, 4.5);
                        ui.label(RichText::new(&g.name).strong().color(p.tekst));
                        crate::stijl::badge(ui, if g.connected { t("VERBONDEN") } else { t("OFFLINE") }, if g.connected { crate::stijl::leesbaar_op(p.groen) } else { Color32::WHITE }, if g.connected { p.groen } else { p.rood });
                        crate::stijl::badge(ui, &g.source, p.zacht, p.vlak2);
                        if let Some(fw) = &g.firmware {
                            crate::stijl::badge(ui, &format!("fw {fw}"), p.zacht, p.vlak2);
                        }
                        if g.dubbel + g.bespaard > 0 {
                            crate::stijl::badge(ui, &format!("5G+LoRa: {} bespaard", g.bespaard), p.blauw, p.vlak2);
                        }
                    });
                    ui.label(RichText::new(format!("node {} {} · TAK {} · wachtrij {}", g.my_node.clone().unwrap_or_else(|| "?".into()), g.my_name.clone().unwrap_or_default(), g.tak_formaat, g.queued)).small().color(p.zacht));
                    if let Some(e) = &g.error {
                        ui.label(RichText::new(e).color(p.rood).small());
                    }
                    ui.add_space(6.0);
                    for n in &g.nodes {
                        let bat_kleur = match n.battery {
                            Some(b) if b > 100 => p.blauw,
                            Some(b) if b >= 50 => p.groen,
                            Some(b) if b >= 20 => p.accent,
                            Some(_) => p.rood,
                            None => p.zacht,
                        };
                        let snr_kleur = match n.snr {
                            Some(s) if s >= 3.0 => p.groen,
                            Some(s) if s >= -3.0 => p.accent,
                            Some(_) => p.rood,
                            None => p.zacht,
                        };
                        let titel = if n.long_name.is_empty() && n.short_name.is_empty() {
                            n.id.clone()
                        } else if !n.short_name.is_empty() {
                            format!("{} ({})", n.long_name, n.short_name)
                        } else {
                            n.long_name.clone()
                        };
                        egui::Frame::new()
                            .fill(p.achtergrond)
                            .stroke(egui::Stroke::new(1.0, p.rand))
                            .corner_radius(egui::CornerRadius::same(7))
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    crate::stijl::stip(ui, bat_kleur, 3.8);
                                    ui.label(RichText::new(&titel).strong().color(p.tekst));
                                    if !n.callsign.is_empty() {
                                        crate::stijl::badge(ui, &n.callsign, p.tekst, p.vlak2);
                                    }
                                    if n.atak {
                                        crate::stijl::badge(ui, &format!("ATAK {}", n.tak.as_deref().unwrap_or("")).trim(), crate::stijl::leesbaar_op(p.accent), p.accent);
                                    }
                                    if n.ook_server {
                                        crate::stijl::badge(ui, "5G", crate::stijl::leesbaar_op(p.blauw), p.blauw);
                                    }
                                    if let Some(b) = n.battery {
                                        let lbl = if b > 100 { "AC".to_string() } else { format!("{b}%") };
                                        crate::stijl::badge(ui, &lbl, crate::stijl::leesbaar_op(bat_kleur), bat_kleur);
                                    }
                                    if let Some(s) = n.snr {
                                        crate::stijl::badge(ui, &format!("{s:.1} dB"), snr_kleur, p.vlak2);
                                    }
                                    if let Some(h) = n.hops {
                                        crate::stijl::badge(ui, &format!("{h} hop"), p.zacht, p.vlak2);
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let (Some(la), Some(lo)) = (n.lat, n.lon) {
                                            if ui.small_button(format!("{} {}", egui_phosphor::regular::MAP_PIN, t("Kaart"))).on_hover_text(format!("{la:.5}, {lo:.5}")).clicked() {
                                                self.v.tab = Tab::Kaart;
                                                self.kaart.center_at(kaart::positie(la, lo));
                                            }
                                        }
                                    });
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&n.id).monospace().small().color(p.zacht));
                                    if let Some(lh) = &n.last_heard {
                                        ui.label(RichText::new(format!("· {} {}", t("gehoord"), datum(lh))).small().color(p.zacht));
                                    }
                                    if let (Some(la), Some(lo)) = (n.lat, n.lon) {
                                        ui.label(RichText::new(format!("· {la:.5}, {lo:.5}")).small().color(p.zacht));
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
                ui.add_space(10.0);
            }
        });
    }

    fn pmr_tab(&mut self, ui: &mut egui::Ui) {
        let p = crate::stijl::Palet::van(ui);
        ui.horizontal(|ui| {
            crate::stijl::pagina_kop(ui, egui_phosphor::regular::RADIO, t("PMR446-ontvanger"), Some(t("16 PMR446-kanalen live meeluisteren via RTL-SDR (alleen ontvangst).")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(egui_phosphor::regular::ARROW_CLOCKWISE).on_hover_text(t("Verversen")).clicked() {
                    self.ververs(Tab::Pmr);
                }
            });
        });
        match &self.pmr_status {
            None => {
                ui.label(RichText::new(t("status onbekend")).color(p.zacht));
            }
            Some(s) if !s.enabled => {
                crate::stijl::lege_staat(ui, egui_phosphor::regular::RADIO, t("PMR446 staat uit"), t("Zet hem aan onder Instellingen → PMR446 (SDR nodig, bijv. RTL-SDR met rtl_tcp)."));
            }
            Some(s) => {
                crate::stijl::kaartje(ui, Some(if s.running { p.groen } else { p.rood }), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        crate::stijl::stip(ui, if s.running { p.groen } else { p.rood }, 4.5);
                        crate::stijl::badge(ui, if s.running { t("ONTVANGT") } else { t("NIET ACTIEF") }, if s.running { crate::stijl::leesbaar_op(p.groen) } else { Color32::WHITE }, if s.running { p.groen } else { p.rood });
                        crate::stijl::badge(ui, &format!("bron {}", s.source), p.zacht, p.vlak2);
                        if let Some(e) = &s.error {
                            ui.label(RichText::new(e).color(p.rood).small());
                        }
                    });
                });
            }
        }
        ui.add_space(8.0);
        let mut wissel = None;
        egui::Grid::new("pmr-kanalen").num_columns(8).spacing([8.0, 8.0]).show(ui, |ui| {
            for ch in 1u8..=16 {
                let act = self.pmr_act.get(&ch);
                let aan = act.is_some_and(|a| a.active);
                let luistert = self.luister_kanalen.contains(&ch);
                let kleur = if aan {
                    p.groen
                } else if luistert {
                    p.accent_bg
                } else {
                    p.vlak
                };
                let fg = if aan {
                    crate::stijl::leesbaar_op(p.groen)
                } else if luistert {
                    p.accent
                } else {
                    p.tekst
                };
                let sub = act
                    .and_then(|a| a.ctcss)
                    .map(|c| format!("CTCSS {c}"))
                    .unwrap_or_else(|| act.map(|a| klok(&a.time)).unwrap_or_else(|| format!("{:.4}", 446.00625 + (ch as f64 - 1.0) * 0.0125)));
                let ico = if luistert { format!("{} ", egui_phosphor::regular::SPEAKER_HIGH) } else { String::new() };
                let btn = egui::Button::new(RichText::new(format!("{ico}CH {ch}\n{sub}")).size(12.5).strong().color(fg))
                    .fill(kleur)
                    .stroke(egui::Stroke::new(if luistert || aan { 1.5 } else { 1.0 }, if aan { p.groen } else if luistert { p.accent } else { p.rand }))
                    .corner_radius(egui::CornerRadius::same(8))
                    .min_size(egui::vec2(110.0, 48.0));
                if ui.add(btn).on_hover_text(t("klik: meeluisteren aan/uit")).clicked() {
                    wissel = Some(ch);
                }
                if ch % 8 == 0 {
                    ui.end_row();
                }
            }
        });
        if let Some(ch) = wissel {
            if let Some(i) = self.luister_kanalen.iter().position(|c| *c == ch) {
                self.luister_kanalen.remove(i);
            } else {
                self.luister_kanalen.push(ch);
            }
            self.luister = None;
            if !self.luister_kanalen.is_empty() {
                let lijst = self.luister_kanalen.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",");
                let ctx = ui.ctx().clone();
                if let Ok(c) = ewebsock::connect_with_wakeup(self.net.ws_url(&format!("/api/pmr/listen?ch={lijst}")), ewebsock::Options::default(), move || ctx.request_repaint()) {
                    self.luister = Some(c);
                }
            }
        }
        ui.horizontal(|ui| {
            ui.label("volume");
            ui.add(egui::Slider::new(&mut self.volume, 0.0..=3.0));
            if !self.player.ready() {
                ui.label(RichText::new(t("klik eenmaal ergens om geluid toe te staan")).weak());
            }
        });
        ui.separator();
        ui.columns(2, |cols| {
            cols[0].heading(t("Activiteit"));
            egui::ScrollArea::vertical().id_salt("pmr-log").auto_shrink(false).show(&mut cols[0], |ui| {
                for a in &self.pmr_log {
                    ui.label(tf(
                        "{} kanaal {} {} s{}",
                        &[
                            &klok(&a.time),
                            &a.channel,
                            &format!("{:.1}", a.duration_s.unwrap_or(0.0)),
                            &a.ctcss.map(|c| format!(" · CTCSS {c} ({} Hz)", CTCSS[(c - 1) as usize])).unwrap_or_default(),
                        ],
                    ));
                }
            });
            cols[1].heading(t("Opnames"));
            let mut weg = None;
            egui::ScrollArea::vertical().id_salt("pmr-rec").auto_shrink(false).show(&mut cols[1], |ui| {
                for r in &self.recordings {
                    ui.horizontal(|ui| {
                        if ui.small_button("▶").clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/pmr/recordings/{}", r.name))));
                        }
                        ui.label(tf(
                            "{} · kanaal {} · {} s{}",
                            &[&datum(&r.time), &r.channel, &format!("{:.1}", r.duration_s), &r.ctcss.map(|c| format!(" · CTCSS {c}")).unwrap_or_default()],
                        ));
                        if ui.small_button("🗑").clicked() {
                            weg = Some(r.name.clone());
                        }
                    });
                }
            });
            if let Some(n) = weg {
                self.actie("DELETE", &format!("/api/pmr/recordings/{n}"), None, t("opname verwijderd"), Some(Tab::Pmr));
            }
        });
    }

    fn instellingen_tab(&mut self, ui: &mut egui::Ui) {
        let inst_labels = [
            (0, "Algemeen"),
            (1, "Netwerk & poorten"),
            (2, "Audio & spraak"),
            (3, "Kaart & weer"),
            (4, "Mesh (LoRa)"),
            (5, "Koppelingen"),
            (6, "Scripts (Rhai)"),
            (7, "Rollen & rechten"),
        ];
        let sub_lbl = inst_labels.iter().find(|(i, _)| *i == self.inst_tab).map(|(_, l)| t(l)).unwrap_or(t("Algemeen"));
        if let Some(level) = crate::stijl::breadcrumb(ui, "bc-instellingen", &[t("Veld"), t("Instellingen"), sub_lbl]) {
            if level == 0 {
                self.v.tab = Tab::Overzicht;
                self.ververs(Tab::Overzicht);
            } else if level == 1 {
                self.inst_tab = 0;
            }
        }
        let restart = self.status.as_ref().is_some_and(|s| s.restart_needed);
        ui.horizontal(|ui| {
            ui.heading(t("Instellingen"));
            if ui.button(t("⟳ opnieuw laden")).clicked() {
                self.ververs(Tab::Instellingen);
            }
        });
        if restart {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Er zijn opgeslagen wijzigingen die pas na een herstart werken.")).color(Color32::from_rgb(240, 180, 60)));
                if ui.button(t("🔄 Nu herstarten")).clicked() {
                    self.actie("POST", "/api/restart", None, t("server herstart…"), None);
                    self.live = Live::Weg(ui.input(|i| i.time) + 4.0);
                }
            });
        }
        if let Some(u) = self.update_info.clone() {
            if u["available"].as_bool() == Some(true) {
                let p = crate::stijl::Palet::van(ui);
                let nieuw = u["latest"].as_str().unwrap_or("?");
                let huidig = u["current"].as_str().unwrap_or("?");
                let link = u["url"].as_str().unwrap_or("https://github.com/phendriksnl/skirmtak/releases").to_string();
                let is_admin = self.me().is_some_and(|m| m.is_admin());
                crate::stijl::kaartje(ui, Some(p.groen), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("SkirmTAK {nieuw} beschikbaar (jij draait v{huidig})")).strong().color(p.groen));
                        ui.hyperlink_to(t("release notes"), link);
                        if is_admin && ui.button(t("⬇ Update installeren & herstarten")).clicked() {
                            self.actie("POST", "/api/update/install", None, t("update wordt gedownload en geïnstalleerd…"), None);
                            self.live = Live::Weg(ui.input(|i| i.time) + 6.0);
                        }
                    });
                });
                ui.add_space(6.0);
            }
        }
        let Some(mut c) = self.config.clone() else {
            ui.label(t("laden…"));
            return;
        };
        let p = crate::stijl::Palet::van(ui);
        let gewijzigd = self.config_opgeslagen.as_ref().is_some_and(|orig| orig != &c);
        let mut opslaan = false;
        let mut herstel = false;
        if gewijzigd {
            let ctrl_s = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
            if ctrl_s {
                opslaan = true;
            }
            crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Er zijn niet-opgeslagen wijzigingen.")).strong().color(p.accent));
                    if ui.button(RichText::new(t("💾 Opslaan")).strong()).on_hover_text("Ctrl+S").clicked() {
                        opslaan = true;
                    }
                    if ui.button(t("↺ Herstellen")).clicked() {
                        herstel = true;
                    }
                });
            });
            ui.add_space(6.0);
        }
        if herstel {
            if let Some(orig) = self.config_opgeslagen.clone() {
                self.config_tekst.insert("extra_names", orig.extra_names.join(", "));
                self.config_tekst.insert("mumble_kanalen", orig.mumble.kanalen.join(", "));
                self.config_tekst.insert("welkom", orig.welkom.iter().map(|(g, t)| format!("{g} = {t}")).collect::<Vec<_>>().join("\n"));
                self.config_tekst.insert("channels", orig.pmr.channels.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", "));
                self.mesh_cfg_tekst = orig.meshtastic.iter().map(mesh_cfg_tekst).collect();
                self.webhook_tekst = orig.webhooks.iter().map(|w| [w.events.join(", "), w.groups.join(", ")]).collect();
                self.config = Some(orig);
            }
            return;
        }
        let p = crate::stijl::Palet::van(ui);
        ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (idx, lbl) in [
                    (0u8, "Server"),
                    (1, "Poorten & TLS"),
                    (2, "Kaart & Web"),
                    (3, "Radio & Spraak"),
                    (4, "Mesh (LoRa)"),
                    (5, "Koppelingen"),
                    (6, "Scripts (Rhai)"),
                    (7, "Rollen & rechten"),
                ] {
                    let actief = self.inst_tab == idx;
                    if ui.add(fastframe_ui::Button::new(t(lbl)).small().selected(actief)).clicked() {
                        self.inst_tab = idx;
                    }
                }
        });
        ui.separator();
        let tab = self.inst_tab;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let veld = |ui: &mut egui::Ui, label: &str, uitleg: &str, s: &mut String| {
                ui.label(label).on_hover_text(uitleg);
                ui.add(egui::TextEdit::singleline(s).desired_width(320.0)).on_hover_text(uitleg);
                ui.end_row();
            };
            if tab == 0 {
            egui::CollapsingHeader::new("🌐 Server").default_open(true).show(ui, |ui| {
                egui::Grid::new("cfg-server").num_columns(2).show(ui, |ui| {
                    veld(ui, t("servernaam"), t("Naam waarmee telefoons verbinden (komt in het certificaat)"), &mut c.hostname);
                    let tx = self.config_tekst.entry("extra_names").or_default();
                    veld(ui, t("extra namen/IP's"), t("Komma-gescheiden, bijv. 192.168.1.10, tak.lan"), tx);
                    let mut d = c.data_dir.display().to_string();
                    veld(ui, t("data-map"), t("Database, CA en bestanden"), &mut d);
                    c.data_dir = d.into();
                    ui.label(t("taal voor telefoons en Mumble"))
                        .on_hover_text(t("Teksten die de server zelf naar telefoons en Mumble stuurt: chat, kanaalnamen, namen van data packages"));
                    let naam = |l: &str| if l == "nl" { "Nederlands" } else { "English" };
                    egui::ComboBox::from_id_salt("cfg-language").selected_text(naam(&c.language)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.language, "en".to_string(), "English");
                        ui.selectable_value(&mut c.language, "nl".to_string(), "Nederlands");
                    });
                    ui.end_row();
                });
            });
            egui::CollapsingHeader::new(t("👋 Welkomstbericht en 🛰 GPS van de server")).show(ui, |ui| {
                ui.label(RichText::new(t("Welkomstbericht: privéchat van HQ als een telefoon zich meldt (hoogstens één keer per 12 uur). Eén regel per groep: groep = tekst; * = iedereen.")).small().weak());
                let tx = self.config_tekst.entry("welkom").or_default();
                ui.add(egui::TextEdit::multiline(tx).desired_rows(3).desired_width(f32::INFINITY).hint_text(t("* = Welkom bij SkirmTAK! Spraak: kanaal HQ.\nBlauw = Verzamelen bij spawn NW.")));
                ui.add_space(6.0);
                egui::Grid::new("cfg-gpsd").num_columns(2).show(ui, |ui| {
                    ui.label("GPS via gpsd").on_hover_text(t("GPS-muis of modem-GNSS (Flipper One, Raspberry Pi): de server staat dan op ieders kaart"));
                    crate::stijl::schakelaar(ui, &mut c.gpsd.enabled, t("aan"));
                    ui.end_row();
                    veld(ui, t("gpsd-adres"), t("host:poort, standaard 127.0.0.1:2947"), &mut c.gpsd.adres);
                    veld(ui, t("naam op de kaart"), t("Leeg = servernaam"), &mut c.gpsd.callsign);
                    veld(ui, t("CoT-type"), t("a-f-G-I = eigen installatie/basis"), &mut c.gpsd.cot_type);
                    ui.label(t("elke (s)"));
                    ui.add(egui::DragValue::new(&mut c.gpsd.interval_s).range(5..=3600));
                    ui.end_row();
                });
            });
            }
            if tab == 1 {
            egui::CollapsingHeader::new(t("🔌 Poorten")).default_open(true).show(ui, |ui| {
                ui.label(RichText::new(t("ip:poort, leeg = uit. 0.0.0.0 = op alle netwerken.")).small().weak());
                egui::Grid::new("cfg-poorten").num_columns(2).show(ui, |ui| {
                    veld(ui, t("CoT TCP (zonder TLS)"), t("Alleen voor LAN/tests"), &mut c.listen.cot_tcp);
                    veld(ui, "CoT TLS (ATAK SSL)", t("Standaard 8089, clientcertificaat verplicht"), &mut c.listen.cot_tls);
                    veld(ui, t("Marti-API"), t("Standaard 8443 (data packages)"), &mut c.listen.marti);
                    veld(ui, t("inschrijving"), t("Standaard 8446 (certificaat aanvragen met wachtwoord)"), &mut c.listen.enroll);
                    veld(ui, t("webapp"), t("Deze webapp en de API"), &mut c.listen.web);
                });
            });
            egui::CollapsingHeader::new(t("🔐 Certificaten")).show(ui, |ui| {
                egui::Grid::new("cfg-ca").num_columns(2).show(ui, |ui| {
                    veld(ui, t("organisatie"), t("In de CA en de certificaten"), &mut c.ca.organization);
                    veld(ui, t("afdeling"), "OU", &mut c.ca.org_unit);
                    ui.label(t("geldigheid (dagen)"));
                    ui.add(egui::DragValue::new(&mut c.ca.client_days).range(1..=3650));
                    ui.end_row();
                    veld(ui, t("p12-wachtwoord"), t("Wachtwoord van de .p12 in verbindingspakketten"), &mut c.ca.p12_password);
                    let mut pc = c.ca.public_cert.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                    let mut pk = c.ca.public_key.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                    veld(ui, t("publiek certificaat (8446)"), t("Optioneel, bijv. Let's Encrypt fullchain.pem: dan werkt QR-inschrijven zonder CA vooraf"), &mut pc);
                    veld(ui, t("publieke sleutel (8446)"), t("privkey.pem bij het publieke certificaat"), &mut pk);
                    c.ca.public_cert = (!pc.trim().is_empty()).then(|| pc.trim().into());
                    c.ca.public_key = (!pk.trim().is_empty()).then(|| pk.trim().into());
                });
            });
            egui::CollapsingHeader::new("📨 CoT").show(ui, |ui| {
                egui::Grid::new("cfg-cot").num_columns(2).show(ui, |ui| {
                    ui.label(t("geschiedenis bewaren (dagen)"));
                    ui.add(egui::DragValue::new(&mut c.cot.history_days).range(0..=3650));
                    ui.end_row();
                    ui.label(t("laatste stand sturen bij verbinden"));
                    crate::stijl::schakelaar(ui, &mut c.cot.replay_on_connect, "");
                    ui.end_row();
                    ui.label(t("TCP alleen na login"));
                    crate::stijl::schakelaar(ui, &mut c.cot.tcp_requires_auth, "");
                    ui.end_row();
                    ui.label("TAK Protocol v1 (protobuf)").on_hover_text(t("ATAK schakelt na verbinden over op protobuf: kleinere berichten, minder accu en data. Uit = altijd XML."));
                    crate::stijl::schakelaar(ui, &mut c.cot.protobuf, "");
                    ui.end_row();
                });
            });
            }
            if tab == 2 {
            egui::CollapsingHeader::new(t("🗺 Web en velden")).default_open(true).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("naam in de webapp"));
                    ui.add(egui::TextEdit::singleline(&mut c.web.naam).hint_text("SkirmTAK").desired_width(200.0));
                });
                ui.horizontal(|ui| {
                    ui.label(t("tekst op het inlogscherm"));
                    ui.add(egui::TextEdit::singleline(&mut c.web.login_hint).desired_width(300.0));
                });
                crate::stijl::schakelaar(ui, &mut c.web.public_view, t("openbaar meekijken (kaart, zonder login)"));
                ui.horizontal(|ui| {
                    ui.label(t("vertraging openbaar beeld"));
                    ui.add(egui::DragValue::new(&mut c.web.public_delay_s).range(0..=3600).suffix(" s"));
                });
                crate::stijl::schakelaar(ui, &mut c.web.marti_anonymous, t("data packages zonder login op de webpoort (voor TCP-telefoons)"));
                ui.horizontal(|ui| {
                    ui.label(t("login-proxyheader"));
                    ui.add(egui::TextEdit::singleline(&mut c.web.proxy_user_header).hint_text(t("bijv. X-Forwarded-User")).desired_width(200.0));
                });
                ui.label(RichText::new(t("Velden (snelknoppen op de kaart):")).strong());
                let mut weg = None;
                for (i, f) in c.web.fields.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(220.0));
                        ui.add(egui::DragValue::new(&mut f.lat).speed(0.0001).max_decimals(6));
                        ui.add(egui::DragValue::new(&mut f.lon).speed(0.0001).max_decimals(6));
                        ui.add(egui::DragValue::new(&mut f.zoom).range(5.0..=21.0).speed(0.1));
                        if ui.small_button("🗑").clicked() {
                            weg = Some(i);
                        }
                    });
                }
                if let Some(i) = weg {
                    c.web.fields.remove(i);
                }
                egui::ComboBox::from_id_salt("veld-toevoegen").selected_text(t("➕ veld uit de NL-lijst…")).show_ui(ui, |ui| {
                    for v in self.velden.iter().filter(|v| v.actief()) {
                        if ui.button(format!("{} ({})", v.naam, v.plaats)).clicked() {
                            c.web.fields.push(v.field());
                        }
                    }
                });
            });
            }
            if tab == 3 {
            egui::CollapsingHeader::new("📻 PMR446 (SDR)").default_open(true).show(ui, |ui| {
                crate::stijl::schakelaar(ui, &mut c.pmr.enabled, t("ontvanger aan"));
                egui::Grid::new("cfg-pmr").num_columns(2).show(ui, |ui| {
                    veld(ui, t("bron"), t("rtl_tcp://127.0.0.1:1234 · exec:rx_sdr -f {center} -s {rate} -F CF32 - · file:/pad.cu8"), &mut c.pmr.source);
                    veld(ui, t("formaat (exec/file)"), t("cu8, cs16 of cf32"), &mut c.pmr.format);
                    ui.label(t("samplefrequentie"));
                    egui::ComboBox::from_id_salt("pmr-rate").selected_text(c.pmr.sample_rate.to_string()).show_ui(ui, |ui| {
                        for r in [256_000, 1_024_000, 2_048_000] {
                            ui.selectable_value(&mut c.pmr.sample_rate, r, r.to_string());
                        }
                    });
                    ui.end_row();
                    ui.label(t("afstemfrequentie (Hz)"));
                    ui.add(egui::DragValue::new(&mut c.pmr.center_hz).speed(1000.0));
                    ui.end_row();
                    ui.label(t("ppm-correctie"));
                    ui.add(egui::DragValue::new(&mut c.pmr.ppm).speed(0.1));
                    ui.end_row();
                    ui.label(t("squelch (lager = gevoeliger)"));
                    ui.add(egui::Slider::new(&mut c.pmr.squelch, 0.05..=0.9));
                    ui.end_row();
                    let tx = self.config_tekst.entry("channels").or_default();
                    veld(ui, t("kanalen"), t("Komma-gescheiden 1-16, leeg = alle"), tx);
                    ui.label(t("opnemen"));
                    crate::stijl::schakelaar(ui, &mut c.pmr.record, "");
                    ui.end_row();
                    ui.label(t("opnames bewaren (dagen)"));
                    ui.add(egui::DragValue::new(&mut c.pmr.keep_days).range(0..=365));
                    ui.end_row();
                });
            });
            egui::CollapsingHeader::new(t("🎧 Spraak (Mumble)")).show(ui, |ui| {
                ui.label(RichText::new(t("Ingebouwde Mumble-server: Mumla (Android) en Mumble (iPhone/pc) loggen in met het SkirmTAK-account.")).weak());
                crate::stijl::schakelaar(ui, &mut c.mumble.enabled, t("spraakserver aan"));
                egui::Grid::new("cfg-mumble").num_columns(2).show(ui, |ui| {
                    veld(ui, t("poort"), t("ip:poort, standaard 0.0.0.0:64738 (TCP; spraak gaat over dezelfde verbinding)"), &mut c.mumble.listen);
                    veld(ui, t("welkomsttekst"), t("Zien spelers na het verbinden"), &mut c.mumble.welcome);
                    let tx = self.config_tekst.entry("mumble_kanalen").or_default();
                    veld(ui, t("vaste kanalen"), t("Komma-gescheiden, voor iedereen (bijv. Algemeen, Briefing)"), tx);
                    ui.label(t("Commandopost"));
                    crate::stijl::schakelaar(ui, &mut c.mumble.commandopost, t("kanaal voor beheerders en groep *"));
                    ui.end_row();
                    ui.label(t("teamkanalen"));
                    crate::stijl::schakelaar(ui, &mut c.mumble.groep_kanalen, t("één kanaal per groep (alleen voor leden)"));
                    ui.end_row();
                    ui.label(t("PMR-kanalen"));
                    crate::stijl::schakelaar(ui, &mut c.mumble.pmr_kanalen, t("portofoons live meeluisteren (als de PMR-ontvanger aan staat)"));
                    crate::stijl::schakelaar(ui, &mut c.mumble.pmr_spreken, t("spraak toestaan in PMR-kanalen (anders alleen luisteren)"));
                    ui.end_row();
                    ui.label("PMR-bitrate");
                    ui.add(egui::DragValue::new(&mut c.mumble.pmr_bitrate).range(6000..=64000).speed(500.0).suffix(" bit/s"));
                    ui.end_row();
                });
            });
            }
            if tab == 4 {
            if self.me().is_some_and(User::is_server_admin) {
                meshcore::settings(ui, &mut c.meshcore);
            }
            egui::CollapsingHeader::new("📶 Meshtastic (LoRa)").default_open(true).show(ui, |ui| {
                ui.label(RichText::new(t("Eén node per gateway, via USB (RAK4631, T1000-E, Heltec, T-Beam) of TCP (node met wifi, meshtasticd op Linux/Flipper One), of bron mqtt: nodes en Meshtastic-apps die via de ingebouwde MQTT-broker uplinken (telefoon met 5G als gateway). Zie docs/MESHTASTIC.md.")).weak());
                let mut weg = None;
                while self.mesh_cfg_tekst.len() < c.meshtastic.len() {
                    let i = self.mesh_cfg_tekst.len();
                    self.mesh_cfg_tekst.push(mesh_cfg_tekst(&c.meshtastic[i]));
                }
                for (i, m) in c.meshtastic.iter_mut().enumerate() {
                    let tx = &mut self.mesh_cfg_tekst[i];
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            crate::stijl::schakelaar(ui, &mut m.enabled, "");
                            ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(140.0).hint_text(t("naam")));
                            if ui.small_button(t("🗑 weg")).clicked() {
                                weg = Some(i);
                            }
                        });
                        egui::Grid::new(("cfg-mesh", i)).num_columns(2).show(ui, |ui| {
                            veld(ui, t("bron"), t("serial:/dev/ttyACM0 (USB), tcp://192.168.4.1:4403 (wifi/meshtasticd) of mqtt (nodes en Meshtastic-apps via de ingebouwde MQTT-broker)"), &mut m.source);
                            if m.source.trim() == "mqtt" {
                                veld(ui, "MQTT root-topic", t("Zoals in de node ingesteld, bijv. msh/EU_868"), &mut m.mqtt_root);
                                veld(ui, t("MQTT-kanaal"), t("Kanaalnaam, bijv. LongFast"), &mut m.mqtt_kanaal);
                                veld(ui, t("kanaalsleutel (PSK)"), t("Base64 zoals in de Meshtastic-app; AQ== = standaardsleutel"), &mut m.psk);
                            }
                            ui.label(t("kanaal"));
                            ui.add(egui::DragValue::new(&mut m.channel).range(0..=7));
                            ui.end_row();
                            veld(ui, t("groepen"), t("Wie de mesh-spelers ziet en wat naar het mesh gaat. * = iedereen. Bij Blauw/Rood: per team een eigen node + kanaal."), &mut tx[0]);
                            veld(ui, t("teamkleur (zonder ATAK)"), t("ATAK-kleur voor trackers zonder telefoon, bijv. Cyan, Blue, Red"), &mut m.team);
                            veld(ui, t("rol (zonder ATAK)"), "Team Member, Team Lead, HQ, Sniper, Medic, Forward Observer, RTO, K9", &mut m.role);
                            ui.label(t("van de kaart na"));
                            ui.add(egui::DragValue::new(&mut m.stale_min).range(1..=1440).suffix(" min"));
                            ui.end_row();
                            ui.label(t("chat/omroep naar mesh"));
                            ui.horizontal(|ui| {
                                crate::stijl::schakelaar(ui, &mut m.chat_to_mesh, t("aan"));
                                crate::stijl::schakelaar(ui, &mut m.chat_as_text, t("ook als tekst (Meshtastic-app)"));
                            });
                            ui.end_row();
                            ui.label(t("posities naar mesh")).on_hover_text(t("TAK-spelers (4G/wifi) zichtbaar voor wie alleen LoRa heeft. Kost zendtijd: 0 = uit."));
                            ui.add(egui::DragValue::new(&mut m.positions_to_mesh_s).range(0..=3600).suffix(t(" s per speler")));
                            ui.end_row();
                            ui.label(t("min. pauze tussen uitzendingen")).on_hover_text(t("Zendtijd op 868 MHz is beperkt (duty cycle)."));
                            ui.add(egui::DragValue::new(&mut m.min_gap_ms).range(500..=60000).suffix(" ms"));
                            ui.end_row();
                            ui.label("hop limit");
                            ui.add(egui::DragValue::new(&mut m.hop_limit).range(1..=7));
                            ui.end_row();
                            ui.label(t("TAK-formaat naar mesh")).on_hover_text(t("v2 = Meshtastic-app 2.8 (lokale TAK-server), v1 = oude ATAK-plugin. Auto kiest op firmware en wat er gehoord wordt."));
                            egui::ComboBox::from_id_salt(("takf", i)).selected_text(crate::i18n::t_dyn(&m.tak_formaat)).show_ui(ui, |ui| {
                                for f in ["auto", "v2", "v1", "beide"] {
                                    ui.selectable_value(&mut m.tak_formaat, f.to_string(), t(f));
                                }
                            });
                            ui.end_row();
                            ui.label(t("5G én LoRa")).on_hover_text(t("Een positie via de server (5G) maakt de LoRa-kopie zo lang overbodig. Valt 5G weg, dan neemt LoRa het over."));
                            ui.add(egui::DragValue::new(&mut m.dubbel_s).range(10..=900).suffix(" s"));
                            ui.end_row();
                            ui.label(t("privéchat naar mesh"));
                            crate::stijl::schakelaar(ui, &mut m.prive_to_mesh, t("naar spelers die alleen via LoRa bereikbaar zijn"));
                            ui.end_row();
                        });
                        ui.label(t("Namen voor nodes, één per regel:  !a1b2c3d4 = viper, Blauw"));
                        ui.add(egui::TextEdit::multiline(&mut tx[1]).desired_rows(3).desired_width(480.0).font(egui::TextStyle::Monospace));
                    });
                }
                if let Some(i) = weg {
                    c.meshtastic.remove(i);
                    self.mesh_cfg_tekst.remove(i);
                }
                if ui.button(t("➕ gateway toevoegen")).clicked() {
                    let m = Meshtastic { name: format!("mesh{}", c.meshtastic.len() + 1), ..Default::default() };
                    self.mesh_cfg_tekst.push(mesh_cfg_tekst(&m));
                    c.meshtastic.push(m);
                }
            });
            }
            if tab == 5 {
            egui::CollapsingHeader::new(t("🔗 Koppelingen (MQTT, webhooks)")).default_open(true).show(ui, |ui| {
                ui.label(RichText::new(t("Voor Node-RED, Home Assistant, props en bots. Uitleg en voorbeelden: docs/API.md. Live meelezen kan ook zonder iets in te stellen: GET /api/events (SSE) met een API-token.")).weak());
                ui.label(RichText::new("MQTT-broker").strong());
                egui::Grid::new("cfg-mqtt").num_columns(2).show(ui, |ui| {
                    veld(ui, t("zonder TLS"), t("bijv. 0.0.0.0:1883 (alleen LAN/VPN); leeg = uit"), &mut c.mqtt.listen);
                    veld(ui, t("met TLS"), t("bijv. 0.0.0.0:8883; leeg = uit"), &mut c.mqtt.listen_tls);
                    veld(ui, t("topic-prefix"), t("standaard skirmtak"), &mut c.mqtt.prefix);
                    ui.label("retained");
                    crate::stijl::schakelaar(ui, &mut c.mqtt.retain, t("posities en markers bewaren (nieuwe abonnee ziet meteen de stand)"));
                    ui.end_row();
                    veld(ui, t("Meshtastic-gebruiker"), t("Voor nodes en de Meshtastic-app (alleen msh/…)"), &mut c.mqtt.meshtastic_user);
                    ui.label(t("Meshtastic-wachtwoord"));
                    ui.add(egui::TextEdit::singleline(&mut c.mqtt.meshtastic_password).password(true).desired_width(320.0).hint_text(t("leeg = uit")));
                    ui.end_row();
                    ui.label(t("anoniem"));
                    crate::stijl::schakelaar(ui, &mut c.mqtt.anonymous, t("zonder inloggen alleen openbare posities lezen"));
                    ui.end_row();
                });
                ui.label(RichText::new(t("Inloggen: skirmtak-account, of een API-token als wachtwoord. Opdrachten: skirmtak/cmd/chat, …/marker, …/emergency, …/delete, …/mesh, …/cot.")).weak());
                ui.add_space(6.0);
                ui.label(RichText::new("Webhooks").strong());
                while self.webhook_tekst.len() < c.webhooks.len() {
                    let w = &c.webhooks[self.webhook_tekst.len()];
                    self.webhook_tekst.push([w.events.join(", "), w.groups.join(", ")]);
                }
                let mut weg = None;
                for (i, w) in c.webhooks.iter_mut().enumerate() {
                    let tx = &mut self.webhook_tekst[i];
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            crate::stijl::schakelaar(ui, &mut w.enabled, "");
                            ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(140.0).hint_text(t("naam")));
                            if ui.small_button(t("🗑 weg")).clicked() {
                                weg = Some(i);
                            }
                        });
                        egui::Grid::new(("cfg-wh", i)).num_columns(2).show(ui, |ui| {
                            veld(ui, "URL", t("https://… of http://node-red:1880/skirmtak"), &mut w.url);
                            ui.label(t("geheim (HMAC)")).on_hover_text(t("Handtekening in X-Skirmtak-Signature: sha256=<hex>"));
                            ui.add(egui::TextEdit::singleline(&mut w.secret).password(true).desired_width(320.0));
                            ui.end_row();
                            veld(ui, "events", t("chat, emergency, position, marker, drawing, delete, connected, disconnected, pmr, cot; leeg = alles"), &mut tx[0]);
                            veld(ui, t("groepen"), t("Alleen events uit deze groepen; * = alles (ook privé)"), &mut tx[1]);
                            ui.label(t("posities"));
                            ui.add(egui::DragValue::new(&mut w.position_interval_s).range(0..=3600).prefix(t("max. 1 per speler per ")).suffix(" s"));
                            ui.end_row();
                        });
                    });
                }
                if let Some(i) = weg {
                    c.webhooks.remove(i);
                    self.webhook_tekst.remove(i);
                }
                if ui.button(t("➕ webhook toevoegen")).clicked() {
                    let w = Webhook { name: format!("webhook{}", c.webhooks.len() + 1), ..Default::default() };
                    self.webhook_tekst.push([String::new(), w.groups.join(", ")]);
                    c.webhooks.push(w);
                }
            });
            }
            if tab == 7 {
                self.rollen_instellingen(ui);
            }
            if tab == 6 {
                crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Rhai-scripts (optionele --features rhai)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            crate::stijl::badge(ui, "FastFrame Editor", p.accent, p.accent_bg);
                        });
                    });
                    ui.label(RichText::new("Sandboxed scripts in puur Rust. Helpers: get_var(k), set_var(k, v), log(msg). Ctrl+F om te zoeken.").small().color(p.zacht));
                    ui.add_space(6.0);
                    fastframe_ui_editor::CodeEditor::new(&mut self.script_code)
                        .id_salt("rhai-script-editor")
                        .language(fastframe_ui_editor::Language::Rust)
                        .find_labels(crate::stijl::editor_find_labels())
                        .rows(10)
                        .max_height(320.0)
                        .show(ui);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.add(fastframe_ui::Button::primary(t("▶ Uitvoeren"))).clicked() {
                            self.net.post("/api/scripts/run", serde_json::json!({"code": self.script_code}), Msg::ScriptOut);
                        }
                        if ui.add(fastframe_ui::Button::ghost(t("Kopiëren")).small()).clicked() {
                            ui.ctx().copy_text(self.script_code.clone());
                            self.melden(t("Script gekopieerd"), false, ui.ctx());
                        }
                    });
                    if !self.script_out.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new(t("Uitvoer")).small().strong().color(p.zacht));
                        let mut out_copy = self.script_out.clone();
                        let out_lang = if out_copy.trim_start().starts_with('{') || out_copy.trim_start().starts_with('[') {
                            fastframe_ui_editor::Language::Json
                        } else {
                            fastframe_ui_editor::Language::Plain
                        };
                        fastframe_ui_editor::CodeEditor::new(&mut out_copy)
                            .id_salt("rhai-script-output")
                            .language(out_lang)
                            .readonly(true)
                            .line_numbers(false)
                            .rows(3)
                            .max_height(180.0)
                            .show(ui);
                    }
                });
            }
            ui.add_space(8.0);
            opslaan = ui.button(RichText::new(t("💾 Opslaan")).strong()).clicked();
        });
        c.extra_names = groepen(self.config_tekst.get("extra_names").map(String::as_str).unwrap_or(""));
        if let Some(t) = self.config_tekst.get("welkom") {
            c.welkom = t.lines().filter_map(|r| r.split_once('=')).map(|(g, t)| (g.trim().to_string(), t.trim().to_string())).filter(|(g, t)| !g.is_empty() && !t.is_empty()).collect();
        }
        c.mumble.kanalen = self
            .config_tekst
            .get("mumble_kanalen")
            .map(|t| t.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default();
        for (m, t) in c.meshtastic.iter_mut().zip(&self.mesh_cfg_tekst) {
            m.groups = groepen(&t[0]);
            m.names = t[1]
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
                .filter(|(k, _)| k.starts_with('!'))
                .collect();
        }
        for (w, t) in c.webhooks.iter_mut().zip(&self.webhook_tekst) {
            w.events = groepen(&t[0]);
            w.groups = groepen(&t[1]);
        }
        c.pmr.channels = self.config_tekst.get("channels").map(|t| t.split(',').filter_map(|x| x.trim().parse().ok()).filter(|c| (1..=16).contains(c)).collect()).unwrap_or_default();
        if opslaan {
            self.net.put("/api/config", c.clone(), Msg::ConfigSaved);
        }
        self.config = Some(c);
    }

    fn account_tab(&mut self, ui: &mut egui::Ui) {
        let Some(me) = self.me().cloned() else { return };
        let p = crate::stijl::Palet::van(ui);
        if let Some(0) = crate::stijl::breadcrumb(ui, "bc-account", &[t("Veld"), t("Account"), &me.username]) {
            self.v.tab = Tab::Overzicht;
            self.ververs(Tab::Overzicht);
        }
        fastframe_ui::Scrollable::vertical()
            .id_salt("account-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(640.0);
                // Header wash banner: subtiele kleurwash achter avatar, naam, rol en groepen.
                let titel = if self.mijn_profiel.display.is_empty() {
                    me.username.clone()
                } else {
                    self.mijn_profiel.display.clone()
                };
                let wash_kleur = profiel::hex_kleur(&self.mijn_profiel.avatar_kleur, p.accent);
                let cover_bg = p.vlak2.lerp_to_gamma(wash_kleur, if p.donker { 0.42 } else { 0.28 });
                let r = p.radius.saturating_add(2);
                egui::Frame::new()
                    .fill(p.vlak)
                    .stroke(egui::Stroke::new(1.0, wash_kleur.gamma_multiply(0.45)))
                    .corner_radius(egui::CornerRadius::same(r))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // LinkedIn-achtige coverbanner in de gekozen avatar-kleur
                        let (cover, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::hover());
                        ui.painter().rect_filled(cover, egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, cover_bg);
                        let hi = egui::Rect::from_min_max(cover.center_top(), cover.right_bottom());
                        ui.painter().rect_filled(hi, egui::CornerRadius { nw: 0, ne: r, sw: 0, se: 0 }, wash_kleur.gamma_multiply(if p.donker { 0.25 } else { 0.16 }));
                        egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                profiel::avatar_foto(ui, &self.net.basis, &self.mijn_profiel.avatar_url, &titel, &self.mijn_profiel.avatar_kleur, 64.0);
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.heading(RichText::new(&titel).size(22.0).strong().color(p.tekst));
                                    ui.label(RichText::new(format!("@{}", me.username)).small().monospace().color(p.zacht));
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        crate::stijl::rol_badge(ui, &me.role);
                                        if me.groups.is_empty() {
                                            crate::stijl::badge(ui, "__ANON__", p.zacht, p.vlak2);
                                        } else {
                                            for grp in &me.groups {
                                                let k = kaart::team_kleur(grp);
                                                crate::stijl::badge(ui, grp, crate::stijl::leesbaar_op(k), k);
                                            }
                                        }
                                    });
                                });
                            });
                        });
                    });
                ui.add_space(10.0);
                // 1-tap LifeState selector (airsoft-status)
                if !me.is_viewer() {
                    let huidig_ls = self.lifestates.get(&me.username).copied().unwrap_or(SpelerStatus::Actief);
                    crate::stijl::kaartje(ui, Some(p.groen), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("LifeState:").small().strong().color(p.zacht));
                            for st in SpelerStatus::ALL {
                                let actief = huidig_ls == st;
                                if ui.add(fastframe_ui::Button::new(st.label()).small().selected(actief)).clicked() {
                                    self.lifestates.insert(me.username.clone(), st);
                                    self.actie(
                                        "POST",
                                        "/api/me/status",
                                        Some(serde_json::json!({ "status": st.as_key() })),
                                        st.label(),
                                        None,
                                    );
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);
                    // WebTAK-stijl Browser-GPS (Track Location)
                    crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{} Browser-GPS (Track Location)", egui_phosphor::regular::GPS_FIX)).strong().color(p.tekst));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(fastframe_ui::Button::primary("Deel locatie").small()).clicked() {
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        // Vraag de browserlocatie op en stuur naar POST /api/me/location
                                        let token_json = serde_json::to_string(&self.net.token.clone().unwrap_or_default()).unwrap_or_else(|_| "\"\"".into());
                                        let js = format!(
                                            "if (navigator.geolocation) {{ navigator.geolocation.getCurrentPosition(p => fetch('/api/me/location', {{ method:'POST', credentials:'same-origin', headers:{{'Content-Type':'application/json','Authorization':'Bearer ' + {token_json}}}, body: JSON.stringify({{lat:p.coords.latitude, lon:p.coords.longitude}}) }})); }}"
                                        );
                                        let _ = js_sys::eval(&js);
                                        self.melden("Browserlocatie wordt gedeeld…", false, ui.ctx());
                                    }
                                    #[cfg(not(target_arch = "wasm32"))]
                                    {
                                        self.melden("Browser-GPS werkt alleen in de webbrowser.", false, ui.ctx());
                                    }
                                }
                            });
                        });
                        ui.label(RichText::new("Deel je huidige locatie uit de browser zodat je zonder ATAK toch live op de kaart staat (90 s geldig per update).").small().color(p.zacht));
                    });
                    ui.add_space(8.0);
                }
            self.eigen_profiel_kaart(ui, &me.username);
            ui.add_space(8.0);
            crate::stijl::kaartje(ui, Some(p.blauw), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::PAINT_BRUSH, t("Uiterlijk & Thema"))).strong().color(p.tekst));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        crate::stijl::badge(ui, "FastFrame", p.blauw, p.vlak2);
                    });
                });
                ui.label(RichText::new(t("Kies een look en kleurthema (inclusief Catppuccin, Gruvbox, Tokyo Night en Solarized).")).small().color(p.zacht));
                ui.add_space(6.0);
                crate::stijl::thema_kiezer(ui, &mut self.v.thema, &mut self.v.look, &mut self.v.kleurthema, &mut self.v.kleur_iconen);
            });
            ui.add_space(8.0);
            if !me.is_viewer() {
                crate::stijl::kaartje(ui, Some(p.accent), |ui| {
                    ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::DEVICE_MOBILE, t("Telefoon koppelen"))).strong().color(p.tekst));
                    ui.label(RichText::new(t("QR-codes voor ATAK en iTAK, of download direct je verbindingspakket.")).small().color(p.zacht));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(RichText::new(format!("{} {}", egui_phosphor::regular::QR_CODE, t("QR / koppel-link"))).strong()).clicked() {
                            self.net.post("/api/koppel", serde_json::json!({}), Msg::Koppel);
                        }
                        if ui.button(format!("{} {}", egui_phosphor::regular::PACKAGE, t("ATAK-pakket"))).on_hover_text(t("Openen op je Android-telefoon in ATAK: Import → het zipbestand.")).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token("/api/me/package")));
                        }
                        if ui.button(format!("{} {}", egui_phosphor::regular::PACKAGE, t("iTAK-pakket"))).on_hover_text(t("Voor iPhone/iPad: delen naar iTAK.")).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token("/api/me/itak")));
                        }
                    });
                });
                ui.add_space(8.0);
            }
            crate::stijl::kaartje(ui, None, |ui| {
                ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::KEY, t("Wachtwoord wijzigen"))).strong().color(p.tekst));
                ui.add_space(4.0);
                ui.add(egui::TextEdit::singleline(&mut self.wachtwoord.0).password(true).desired_width(280.0).hint_text(t("huidig wachtwoord")));
                ui.add(egui::TextEdit::singleline(&mut self.wachtwoord.1).password(true).desired_width(280.0).hint_text(t("nieuw (min. 8 tekens)")));
                ui.add_space(4.0);
                if ui.add_enabled(self.wachtwoord.1.len() >= 8, egui::Button::new(t("Wijzigen"))).clicked() {
                    self.actie("POST", "/api/me/password", Some(serde_json::json!({"old": self.wachtwoord.0, "new": self.wachtwoord.1})), t("wachtwoord gewijzigd"), None);
                    self.wachtwoord = Default::default();
                }
            });
            ui.add_space(8.0);
            crate::stijl::kaartje(ui, None, |ui| {
                ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::MONITOR, t("Schermgrootte (tablet / tv)"))).strong().color(p.tekst));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let cur = ui.ctx().zoom_factor();
                    for (z, lbl) in [(0.9f32, "90%"), (1.0, "100%"), (1.15, "115%"), (1.3, "130%")] {
                        if ui.selectable_label((cur - z).abs() < 0.03, lbl).clicked() {
                            ui.ctx().set_zoom_factor(z);
                        }
                    }
                });
            });
            ui.add_space(10.0);
            if ui.button(RichText::new(format!("{} {}", egui_phosphor::regular::SIGN_OUT, t("Uitloggen"))).color(p.rood)).clicked() {
                self.uitloggen();
            }
        });
    }

    /// Welkomstberichten met QR-code na aanmaken/wachtwoord resetten.
    pub fn credentials_venster(&mut self, ctx: &egui::Context) {
        if self.credentials.is_empty() {
            return;
        }
        let mut sluit = false;
        let basis = self.net.basis.clone();
        let token = self.net.token.clone();
        let modal = egui::Modal::new(egui::Id::unique("credentials-modal")).show(ctx, |ui| {
            ui.set_max_width(540.0);
            ui.heading(tf("🪪 Inloggegevens ({})", &[&self.credentials.len()]));
            ui.label(RichText::new(t("Stuur dit via Signal/WhatsApp. Wachtwoorden zie je maar één keer.")).color(Color32::from_rgb(240, 180, 60)));
            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                for c in &self.credentials {
                    ui.separator();
                    ui.horizontal(|ui| {
                        crate::qr::show(ui, &c.quick_connect, 150.0);
                        ui.vertical(|ui| {
                            ui.strong(&c.username);
                            ui.label(RichText::new(tf("wachtwoord: {}", &[&c.password])).monospace());
                            ui.label(RichText::new("QR: ATAK → Network Preferences → Quick Connect").small().weak());
                            if ui.button(t("📋 Welkomstbericht kopiëren")).clicked() {
                                ui.ctx().copy_text(c.welcome.clone());
                            }
                            if ui.button(t("📦 iTAK-pakket")).clicked() {
                                let url = match &token {
                                    Some(t) => format!("{basis}/api/users/{}/itak?token={t}", c.username),
                                    None => format!("{basis}/api/users/{}/itak", c.username),
                                };
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                            if ui.button(t("📦 ATAK-pakket")).clicked() {
                                let url = match &token {
                                    Some(t) => format!("{basis}/api/users/{}/package?token={t}", c.username),
                                    None => format!("{basis}/api/users/{}/package", c.username),
                                };
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                        });
                    });
                }
            });
            sluit = ui.button(t("Sluiten")).clicked();
        });
        if modal.should_close() || sluit {
            self.credentials.clear();
        }
    }

    /// Telefoon koppelen: QR voor ATAK (tak://…enroll met koppelcode), QR voor iTAK, en een link om door te sturen.
    fn koppel_venster(&mut self, ctx: &egui::Context) {
        let Some((k, tab)) = &mut self.koppeling else { return };
        let mut sluit = false;
        let enc = |s: &str| -> String {
            s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
        };
        let modal = egui::Modal::new(egui::Id::unique("koppel-modal")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading(tf("📱 Telefoon koppelen: {}", &[&k.username]));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.selectable_value(tab, 0, "🤖 ATAK (Android)");
                ui.selectable_value(tab, 1, "🍏 iTAK (iPhone)");
                ui.selectable_value(tab, 2, t("🔗 Doorsturen"));
            });
            ui.separator();
            let waarschuwing = |ui: &mut egui::Ui| {
                if !k.publiek_cert {
                    ui.label(
                        RichText::new(t("Geeft de telefoon een certificaatfout bij inschrijven via QR? Gebruik dan het pakket: dat werkt altijd."))
                            .small()
                            .color(Color32::from_rgb(240, 190, 60)),
                    );
                }
            };
            match *tab {
                0 => {
                    ui.horizontal(|ui| {
                        crate::qr::show(ui, &k.atak_qr, 220.0);
                        ui.vertical(|ui| {
                            ui.label("ATAK → Settings → Network Preferences → Quick Connect (Scan QR).");
                            ui.label(RichText::new(t("ATAK schrijft zich dan zelf in met deze koppelcode.")).small().weak());
                            ui.add_space(6.0);
                            if ui.button(t("📦 ATAK-pakket")).on_hover_text(t("Op de telefoon openen met ATAK: verbindt direct")).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/atak.zip", k.link)));
                            }
                        });
                    });
                    waarschuwing(ui);
                }
                1 => {
                    ui.horizontal(|ui| {
                        crate::qr::show(ui, &k.itak_qr, 220.0);
                        ui.vertical(|ui| {
                            ui.label("iTAK → Settings → Network → Servers → + → Scan QR.");
                            ui.label(t("Daarna vraagt iTAK om inloggegevens:"));
                            egui::Grid::new("itak_login").show(ui, |ui| {
                                ui.label(t("gebruiker"));
                                ui.label(RichText::new(&k.username).monospace().strong());
                                ui.end_row();
                                ui.label(t("wachtwoord"));
                                ui.label(RichText::new(&k.code).monospace().strong()).on_hover_text(t("koppelcode; je gewone wachtwoord werkt ook"));
                                if ui.small_button("📋").clicked() {
                                    ui.ctx().copy_text(k.code.clone());
                                }
                                ui.end_row();
                            });
                            ui.add_space(6.0);
                            if ui.button(t("📦 iTAK-pakket")).on_hover_text(t("Bestanden → delen → iTAK, of Servers → + → Upload Server Package")).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/itak.zip", k.link)));
                            }
                        });
                    });
                    waarschuwing(ui);
                }
                _ => {
                    ui.horizontal(|ui| {
                        crate::qr::show(ui, &k.link, 220.0);
                        ui.vertical(|ui| {
                            ui.label(t("Scan met de camera van de telefoon, of stuur de link door."));
                            ui.label(RichText::new(t("Op die pagina staan de pakketten en QR-codes voor ATAK en iTAK.")).small().weak());
                            ui.add_space(6.0);
                            if ui.button(t("📋 Link kopiëren")).clicked() {
                                ui.ctx().copy_text(k.link.clone());
                            }
                            let tekst = tf("SkirmTAK: koppel je telefoon via {} (geldig tot {}, niet doorsturen).", &[&k.link, &k.verloopt.get(..16).unwrap_or(&k.verloopt).replace('T', " ")]);
                            if ui.button("💬 WhatsApp").clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://wa.me/?text={}", enc(&tekst))));
                            }
                            if ui.button("✉ Mail").clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mailto:?subject={}&body={}", enc(t("SkirmTAK koppelen")), enc(&tekst))));
                            }
                            if ui.button(t("🔗 Openen")).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(k.link.clone()));
                            }
                            if let Some(m) = &k.mumble {
                                ui.add_space(6.0);
                                ui.label(RichText::new(t("Spraak: op de koppelpagina staat ook een knop voor Mumla/Mumble.")).small().weak());
                                if ui.small_button(t("🎧 mumble-link kopiëren")).clicked() {
                                    ui.ctx().copy_text(m.clone());
                                }
                            }
                        });
                    });
                }
            }
            ui.separator();
            ui.label(
                RichText::new(tf(
                    "Server {}:{} (SSL). Koppelcode {} · geldig tot {} · nog {}× te gebruiken. Alleen voor {}.",
                    &[&k.server, &k.poort, &k.code, &k.verloopt.get(..16).unwrap_or(&k.verloopt).replace('T', " "), &k.keer, &k.username],
                ))
                .small()
                .weak(),
            );
            ui.add_space(6.0);
            if ui.button(t("Sluiten")).clicked() {
                sluit = true;
            }
        });
        if modal.should_close() || sluit {
            self.koppeling = None;
        }
    }

    fn bulk_venster(&mut self, ctx: &egui::Context) {
        let Some(b) = &mut self.bulk else { return };
        let mut sluit = false;
        let mut verstuur = None;
        let modal = egui::Modal::new(egui::Id::unique("bulk-modal")).show(ctx, |ui| {
            ui.set_max_width(500.0);
            ui.heading(t("➕ Meerdere spelers toevoegen"));
            if let Some(list) = b.ui(ui, true) {
                verstuur = Some(list);
            }
            ui.add_space(6.0);
            if ui.button(t("Annuleren")).clicked() {
                sluit = true;
            }
        });
        if modal.should_close() {
            sluit = true;
        }
        if let Some(list) = verstuur {
            self.net.post("/api/users/bulk", list, Msg::Bulk);
        }
        if sluit {
            self.bulk = None;
        }
    }

    fn hernoem_venster(&mut self, ctx: &egui::Context) {
        let Some((oud, nieuw)) = self.hernoem.as_mut() else { return };
        let mut open = true;
        let mut sluit = false;
        let mut doen = false;
        let oud_kop = oud.clone();
        let oud_cmp = oud.clone();
        let res = fastframe_ui::Dialog::new("hernoem-modal")
            .title(tf("{}: naam wijzigen", &[&oud_kop]))
            .description(t("Nieuwe gebruikersnaam (kleine letters, cijfers, - of _). Wachtwoord, telefoons en teamgegevens gaan mee; de speler logt daarna in met de nieuwe naam."))
            .width(420.0)
            .centered()
            .overlay_closable(true)
            .show(ctx, &mut open, |ui| {
                let r = ui.add(egui::TextEdit::singleline(nieuw).desired_width(f32::INFINITY));
                let n = nieuw.trim().to_lowercase();
                let geldig = !n.is_empty() && n != oud_cmp && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
                ui.add_space(4.0);
                ui.label(RichText::new(t("De callsign in ATAK/iTAK stelt de speler zelf in op de telefoon.")).small().weak());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    doen = ui.add_enabled(geldig, fastframe_ui::Button::primary(t("✏ Wijzigen"))).clicked()
                        || (geldig && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if ui.add(fastframe_ui::Button::ghost(t("Annuleren"))).clicked() {
                        sluit = true;
                    }
                });
            });
        if res.closed || !open {
            sluit = true;
        }
        if doen {
            if let Some((oud, nieuw)) = self.hernoem.take() {
                let n = nieuw.trim().to_lowercase();
                self.actie("POST", &format!("/api/users/{oud}/rename"), Some(serde_json::json!({"nieuw": n})), &tf("{} heet nu {}", &[&oud, &n]), Some(Tab::Spelers));
            }
        } else if sluit {
            self.hernoem = None;
        }
    }

    fn vraag_venster(&mut self, ctx: &egui::Context) {
        let Some((titel, tekst, _)) = &self.vraag else { return };
        let (titel, tekst) = (titel.clone(), tekst.clone());
        let mut open = true;
        let res = fastframe_ui::AlertDialog::new("vraag-modal")
            .title(titel)
            .description(tekst)
            .destructive()
            .ok_text(t("Ja, doen"))
            .cancel_text(t("Annuleren"))
            .centered()
            .show(ctx, &mut open);
        if matches!(res.action, Some(fastframe_ui::AlertDialogAction::Ok)) {
            if let Some((_, _, f)) = self.vraag.take() {
                f(self);
            }
        } else if matches!(res.action, Some(fastframe_ui::AlertDialogAction::Cancel)) || !open {
            self.vraag = None;
        }
    }

    #[allow(dead_code)]
    fn nav_knop(&mut self, ui: &mut egui::Ui, tab: Tab, compact: bool) {
        let p = crate::stijl::Palet::van(ui);
        let actief = self.v.tab == tab;
        if tab == Tab::Commandopost && actief {
            self.ongelezen = 0;
        }
        let iconen_kleur = crate::stijl::kleur_iconen(ui.ctx());
        let icoon_kleur = if iconen_kleur {
            match tab {
                Tab::Overzicht => p.accent,
                Tab::Kaart | Tab::Verbindingen => p.groen,
                Tab::Commandopost => p.rood,
                Tab::Team | Tab::Spelers | Tab::Api => p.blauw,
                Tab::Certificaten | Tab::Mesh => p.geel,
                Tab::Pmr | Tab::Spraak | Tab::Video => p.accent,
                Tab::Flows | Tab::Docs | Tab::Bestanden | Tab::Instellingen | Tab::Account => p.blauw,
            }
        } else if actief {
            p.accent
        } else {
            p.zacht
        };
        let fg = if actief { p.accent } else { p.tekst };
        let mut job = egui::text::LayoutJob::default();
        let font = egui::TextStyle::Button.resolve(ui.style());
        job.append(
            tab.icoon(),
            0.0,
            egui::TextFormat { font_id: font.clone(), color: icoon_kleur, ..Default::default() },
        );
        if !compact {
            let lbl = if tab == Tab::Commandopost && self.ongelezen > 0 {
                format!("  {}  ({})", tab.label(), self.ongelezen)
            } else {
                format!("  {}", tab.label())
            };
            job.append(&lbl, 0.0, egui::TextFormat { font_id: font, color: fg, ..Default::default() });
        }
        let fill = if actief { p.accent_bg } else { Color32::TRANSPARENT };
        let min_w = if compact { 32.0 } else { ui.available_width() };
        let knop = egui::Button::new(job)
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, if actief { p.accent.gamma_multiply(0.35) } else { Color32::TRANSPARENT }))
            .corner_radius(egui::CornerRadius::same(7))
            .min_size(egui::vec2(min_w, 28.0));
        let mut r = ui.add(if compact { knop } else { knop.frame_when_inactive(true) });
        if compact {
            r = r.on_hover_text(tab.label());
        }
        if r.clicked() {
            self.v.tab = tab;
            self.ververs(tab);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.verwerk(&ctx);
        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        if self.wizard.is_some() {
            egui::CentralPanel::default().show(ui, |ui| crate::wizard::show(self, ui));
            crate::stijl::toon_toasts(&ctx, &mut self.toasts);
            return;
        }
        let p = crate::stijl::Palet::van_ctx(&ctx);
        let ingelogd = self.me().is_some();
        if ingelogd && self.wb_builder.open {
            self.wallboard_builder(ui);
            crate::stijl::toon_toasts(&ctx, &mut self.toasts);
            return;
        }
        if ingelogd && self.wallboard {
            self.wallboard_scherm(ui);
            crate::stijl::toon_toasts(&ctx, &mut self.toasts);
            return;
        }
        let smal = crate::stijl::smal(&ctx);

        // Smalle bovenbalk met merknaam en status rechts.
        egui::Panel::top("balk")
            .frame(
                egui::Frame::new()
                    .fill(p.chrome)
                    .stroke(egui::Stroke::new(1.0, p.rand))
                    .inner_margin(egui::Margin::symmetric(12, 7)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let naam = self.naam();
                    if ingelogd && ui.available_width() < 390.0 {
                        // Op kleine schermen gaan SOS, verbindingsstatus en rol voor.
                    } else if naam == "SkirmTAK" {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new("SKIRM").size(16.0).strong().color(p.tekst));
                        ui.label(RichText::new("TAK").size(16.0).strong().color(p.accent));
                        ui.spacing_mut().item_spacing.x = 8.0;
                    } else {
                        ui.label(RichText::new(naam).size(16.0).strong().color(p.accent));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.statusbalk(ui));
                });
            });

        if self.me().is_some_and(User::sos_leiding) {
            let nu = ctx.input(|i| i.time);
            if nu >= self.sos_volgende {
                if self.sos_wacht || self.sos_bezig { self.sos_fout = true; }
                self.sos_bezig = false;
                self.sos_wacht = true;
                self.sos_nr += 1;
                let nr = self.sos_nr;
                self.sos_volgende = nu + 5.0;
                self.net.get("/api/sos", move |r| Msg::Sos(nr, r));
            }
            if !self.sos.is_empty() || self.sos_fout || self.sos_bezig {
                egui::Area::new(egui::Id::unique("sos_taken_overlay"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-14.0, 50.0))
                    .show(&ctx, |ui| {
                        let max_w = (ctx.content_rect().width() - 28.0).clamp(220.0, 340.0);
                        ui.set_max_width(max_w);
                        egui::Frame::new()
                            .fill(p.vlak)
                            .stroke(egui::Stroke::new(1.5, p.rood.gamma_multiply(0.85)))
                            .corner_radius(egui::CornerRadius::same(p.radius.saturating_add(2)))
                            .inner_margin(egui::Margin::symmetric(12, 10))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 6],
                                blur: 18,
                                spread: 0,
                                color: Color32::from_black_alpha(if p.donker { 140 } else { 55 }),
                            })
                            .show(ui, |ui| {
                                let mag = self.live_actueel() && !self.sos_fout && !self.sos_bezig;
                                if self.sos_bezig {
                                    ui.spinner();
                                } else if !mag {
                                    ui.colored_label(p.rood, t("SOS-taken mogelijk verouderd"));
                                }
                                egui::CollapsingHeader::new(RichText::new(format!("{} ({})", t("SOS-taken"), self.sos.len())).strong().color(p.rood))
                                    .id_salt("sos_lijst")
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(t("Afronden stopt het signaal van het toestel niet.")).small().color(p.zacht));
                                        ui.add_space(4.0);
                                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                            let leiding = self.me().cloned();
                                            for taak in &self.sos {
                                                ui.strong(format!("#{} · {} · {}", taak.id, taak.naam, taak.soort));
                                                ui.small(&taak.sinds);
                                                ui.horizontal_wrapped(|ui| {
                                                    let (actie, tekst) = if let Some(wie) = &taak.bevestigd {
                                                        ui.label(format!("{}: {wie}", t("Bevestigd door")));
                                                        if !leiding.as_ref().is_some_and(|u| u.is_admin() || u.username == *wie) {
                                                            return;
                                                        }
                                                        ("afronden", t("Taak afronden"))
                                                    } else {
                                                        ("bevestig", t("SOS bevestigen"))
                                                    };
                                                    if ui.add_enabled(mag, fastframe_ui::Button::primary(tekst).small()).clicked() {
                                                        self.sos_bezig = true;
                                                        self.sos_volgende = nu + 10.0;
                                                        self.sos_nr += 1;
                                                        let nr = self.sos_nr;
                                                        self.net.post(&format!("/api/sos/{}/{actie}", taak.id), serde_json::json!({}), move |r| Msg::SosActie(nr, r));
                                                    }
                                                });
                                                ui.separator();
                                            }
                                        });
                                    });
                            });
                    });
            }
        }
        // Navigatie: op smalle schermen de drie hoofdtaken en Meer onderaan.
        if ingelogd {
            if self.v.tab == Tab::Commandopost {
                self.ongelezen = 0;
            }
            if smal {
                egui::Panel::bottom("nav-smal")
                    .frame(
                        egui::Frame::new()
                            .fill(p.chrome)
                            .stroke(egui::Stroke::new(1.0, p.rand))
                            .inner_margin(egui::Margin::symmetric(8, 4)),
                    )
                    .show(ui, |ui| {
                        let tabs: &[Tab] = if self.admin() { &Tab::ADMIN } else { &Tab::USER };
                        let hoofd = if self.admin() {
                            [Tab::Overzicht, Tab::Kaart, Tab::Commandopost]
                        } else {
                            [Tab::Kaart, Tab::Team, Tab::Spraak]
                        };
                        ui.spacing_mut().interact_size.y = 48.0;
                        ui.columns(4, |kol| {
                            for (i, tab) in hoofd.into_iter().enumerate() {
                                let actief = self.v.tab == tab;
                                let titel = match tab {
                                    Tab::Commandopost if self.ongelezen > 0 => format!("Chat {}", self.ongelezen.min(99)),
                                    Tab::Commandopost => "Chat".into(),
                                    Tab::Overzicht => t("Veld").to_string(),
                                    Tab::Spraak => t("Spraak").to_string(),
                                    _ => tab.label().to_string(),
                                };
                                let tekst = format!("{}\n{titel}", tab.icoon());
                                let knop = egui::Button::new(RichText::new(tekst).size(13.0).color(if actief { p.accent } else { p.tekst }))
                                    .fill(if actief { p.accent_bg } else { Color32::TRANSPARENT });
                                let w = kol[i].available_width();
                                if kol[i].add_sized([w, 56.0], knop).clicked() {
                                    self.v.tab = tab;
                                    self.ververs(tab);
                                }
                            }
                            kol[3].menu_button(t("Meer"), |ui| {
                                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                                    for &tab in tabs.iter().filter(|tab| !hoofd.contains(tab)) {
                                        if ui.selectable_label(self.v.tab == tab, format!("{}  {}", tab.icoon(), tab.label())).clicked() {
                                            self.v.tab = tab;
                                            self.ververs(tab);
                                            ui.close();
                                        }
                                    }
                                });
                            });
                        });
                    });
            } else {
                let compact = self.v.nav_compact;
                let groepen: &[(&str, &[Tab])] = if self.admin() {
                    if self.v.basis_modus { &NAV_GROEPEN_BASIS } else { &NAV_GROEPEN_ADMIN }
                } else {
                    &NAV_GROEPEN_USER
                };
                egui::Panel::left("nav")
                    .exact_size(if compact { 52.0 } else { 204.0 })
                    .resizable(false)
                    .frame(
                        egui::Frame::new()
                            .fill(p.chrome)
                            .stroke(egui::Stroke::new(1.0, p.rand))
                            .inner_margin(egui::Margin::symmetric(if compact { 8 } else { 10 }, 8)),
                    )
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("nav-scroll").show(ui, |ui| {
                            for (titel, tabs) in groepen {
                                if !compact {
                                    crate::stijl::sectie_kop(ui, t(titel));
                                } else {
                                    ui.add_space(4.0);
                                }
                                for &tab in *tabs {
                                    self.nav_knop(ui, tab, compact);
                                }
                            }
                        });
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                            ui.add_space(2.0);
                            if compact {
                                if ui.button(egui_phosphor::regular::CARET_DOUBLE_RIGHT).on_hover_text(t("Navigatie uitklappen")).clicked() {
                                    self.v.nav_compact = false;
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    let th = &mut self.v.thema;
                                    for (val, icoon, tip) in [
                                        ("donker", egui_phosphor::regular::MOON, "Donker thema"),
                                        ("licht", egui_phosphor::regular::SUN, "Licht thema"),
                                        ("zachtgrijs", egui_phosphor::regular::CIRCLE, "Zachtgrijs"),
                                        ("systeem", egui_phosphor::regular::CIRCLE_HALF, "Volg systeemthema"),
                                    ] {
                                        let actief = *th == val || (val == "donker" && th.is_empty());
                                        let b = egui::Button::new(icoon).fill(if actief { p.accent_bg } else { Color32::TRANSPARENT }).min_size(egui::vec2(28.0, 24.0));
                                        if ui.add(b).on_hover_text(t(tip)).clicked() {
                                            *th = val.into();
                                            crate::stijl::pas_look_en_thema(&ctx, &self.v.look, &self.v.kleurthema, th);
                                        }
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button(egui_phosphor::regular::CARET_DOUBLE_LEFT).on_hover_text(t("Navigatie inklappen")).clicked() {
                                            self.v.nav_compact = true;
                                        }
                                    });
                                });
                                if self.admin() {
                                    ui.horizontal(|ui| {
                                        let lbl = if self.v.basis_modus { "Basis" } else { "Pro" };
                                        let btn = fastframe_ui::Button::new(lbl).small().selected(!self.v.basis_modus);
                                        if ui.add(btn).on_hover_text(t("Wissel tussen Basis (eenvoudig) en Pro (alles voor beheer/IT/dev)")).clicked() {
                                            self.v.basis_modus = !self.v.basis_modus;
                                        }
                                    });
                                }
                            }
                            ui.separator();
                            self.nav_knop(ui, Tab::Account, compact);
                        });
                    });
            }
        }

        if ingelogd && !smal {
            egui::Panel::bottom("ff-statusbar")
                .exact_size(26.0)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let host = self.status.as_ref().map(|s| s.hostname.as_str()).unwrap_or("–");
                    let online = self.clients_live.len();
                    let live = self.live_actueel();
                    let pmr_txt = match self.pmr_act.values().find(|a| a.active).map(|a| a.channel) {
                        Some(ch) => format!("PMR CH{ch}"),
                        None => "PMR stil".into(),
                    };
                    let th_lbl = if self.v.thema == "zachtgrijs" { t("Zachtgrijs") } else if self.v.kleurthema.is_empty() { "SkirmTAK" } else { self.v.kleurthema.as_str() };
                    fastframe_ui::StatusBar::new().id_salt("app-status").show(ui, |bar| {
                        bar.left(|ui| {
                            crate::stijl::stip(ui, if live { p.groen } else { p.geel }, 3.5);
                            ui.label(RichText::new(if live { tf("{} online", &[&online]) } else { t("Herstellen…").to_string() }).small().color(p.zacht));
                            ui.separator();
                            ui.label(RichText::new(pmr_txt).small().color(p.zacht));
                        });
                        bar.center(|ui| {
                            ui.label(RichText::new(host).small().monospace().color(p.zacht));
                        });
                        bar.right(|ui| {
                            ui.label(RichText::new(th_lbl).small().color(p.zacht));
                            ui.separator();
                            if ui.small_button("Ctrl+K").on_hover_text(t("Snel zoeken (Ctrl+K)")).clicked() {
                                self.cmd_open = true;
                            }
                        });
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.achtergrond).inner_margin(if ingelogd && self.v.tab == Tab::Kaart { egui::Margin::same(0) } else { egui::Margin::same(12) }))
            .show(ui, |ui| {
                if !ingelogd {
                    self.login_scherm(ui);
                    return;
                }
                if matches!(self.v.tab, Tab::Mesh | Tab::Kaart) {
                    self.meshcore_refresh(ui);
                }
                match self.v.tab {
                    Tab::Overzicht => self.overzicht_tab(ui),
                    Tab::Kaart => self.kaart_tab(ui),
                    Tab::Team => self.team_tab(ui),
                    Tab::Video => self.video_tab(ui),
                    Tab::Verbindingen => self.verbindingen_tab(ui),
                    Tab::Spelers => self.spelers_tab(ui),
                    Tab::Certificaten => self.certificaten_tab(ui),
                    Tab::Bestanden => self.bestanden_tab(ui),
                    Tab::Commandopost => self.commandopost_tab(ui),
                    Tab::Pmr => self.pmr_tab(ui),
                    Tab::Mesh => self.mesh_tab(ui),
                    Tab::Spraak => self.spraak_tab(ui),
                    Tab::Instellingen => self.instellingen_tab(ui),
                    Tab::Api => self.api_tab(ui),
                    Tab::Docs => self.docs_tab(ui),
                    Tab::Flows => self.flows_tab(ui),
                    Tab::Account => self.account_tab(ui),
                }
            });
        self.nieuwe_marker(&ctx);
        self.credentials_venster(&ctx);
        self.koppel_venster(&ctx);
        self.bulk_venster(&ctx);
        self.vraag_venster(&ctx);
        self.hernoem_venster(&ctx);
        self.query_builder_modal(&ctx);
        self.profiel_modal(&ctx);
        // Command Palette (Ctrl+K / Cmd+K)
        if ingelogd {
            let tabs: &[Tab] = if self.admin() { &Tab::ADMIN } else { &Tab::USER };
            let mut cmd_tab: Option<Tab> = None;
            let mut cmd_qb = false;
            let mut cmd_wb = false;
            let mut cmd_toggle_iconen = false;
            let mut cmd_toggle_dark = false;
            let mut cmd = fastframe_ui::Command::new("skirmtak-cmd")
                .placeholder(t("Zoek pagina of actie…"))
                .empty_text(t("Geen resultaten"));
            let mut nav_group = fastframe_ui::CommandGroup::new(t("Pagina's"));
            for &tab in tabs {
                nav_group = nav_group.item(
                    fastframe_ui::CommandItem::new(format!("{}  {}", tab.icoon(), tab.label()))
                        .keywords([tab.label().to_lowercase()]),
                );
            }
            cmd = cmd.group(nav_group);
            let act_group = fastframe_ui::CommandGroup::new(t("Snelle acties"))
                .item(fastframe_ui::CommandItem::new("Live Query-Builder (SurrealQL)").keywords(["query", "sql", "filter", "surreal"]))
                .item(fastframe_ui::CommandItem::new("Wallboard openen").keywords(["tv", "kiosk", "scherm", "wallboard"]))
                .item(fastframe_ui::CommandItem::new(t("Iconen Kleur / Grijs wisselen")).keywords(["icon", "kleur", "grijs"]))
                .item(fastframe_ui::CommandItem::new(t("Donker / Licht wisselen")).keywords(["thema", "dark", "light", "mode"]));
            cmd = cmd.group(act_group);
            let kbd = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::K);
            if let Some(resp) = fastframe_ui::CommandDialog::new(&mut self.cmd_open).shortcut(kbd).show(&ctx, cmd) {
                if let Some(idx) = resp.confirmed {
                    match (idx.group, idx.item) {
                        (0, i) if i < tabs.len() => cmd_tab = Some(tabs[i]),
                        (1, 0) => cmd_qb = true,
                        (1, 1) => cmd_wb = true,
                        (1, 2) => cmd_toggle_iconen = true,
                        (1, 3) => cmd_toggle_dark = true,
                        _ => {}
                    }
                    self.cmd_open = false;
                }
            }
            if let Some(tab) = cmd_tab {
                self.v.tab = tab;
                self.ververs(tab);
            }
            if cmd_qb {
                self.qb.open = true;
            }
            if cmd_wb {
                self.wallboard = true;
            }
            if cmd_toggle_iconen {
                self.v.kleur_iconen = !self.v.kleur_iconen;
                crate::stijl::zet_kleur_iconen(&ctx, self.v.kleur_iconen);
            }
            if cmd_toggle_dark {
                let next = if ctx.global_style().visuals.dark_mode { "licht" } else { "donker" };
                self.v.thema = next.into();
                crate::stijl::pas_look_en_thema(&ctx, &self.v.look, &self.v.kleurthema, next);
            }
        }
        // Kaartpakket-viewer modal
        if let Some(k) = self.kit_viewer.clone() {
            let mut sluit = false;
            let mut naar_kaart = false;
            let modal = egui::Modal::new(egui::Id::unique("kit-viewer-modal")).show(&ctx, |ui| {
                ui.set_max_width(480.0);
                ui.heading(format!("{} {}", egui_phosphor::regular::MAP_TRIFOLD, k.naam));
                ui.label(RichText::new(format!("{} · {:.5}, {:.5} · z{}-{}", k.plaats, k.lat, k.lon, k.min_zoom, k.max_zoom)).small().color(p.zacht));
                ui.add_space(6.0);
                crate::stijl::kaartje(ui, Some(if k.luchtfoto.aanwezig { p.groen } else { p.accent }), |ui| {
                    let st = if k.luchtfoto.aanwezig {
                        format!("Offline luchtfoto aanwezig ({:.1} MB, /tegels/veld/{}/{{z}}/{{x}}/{{y}})", k.luchtfoto.bytes as f64 / 1_048_576.0, k.slug)
                    } else {
                        "Nog geen offline luchtfoto op de server gedownload.".into()
                    };
                    ui.label(RichText::new(st).small());
                });
                ui.add_space(6.0);
                ui.strong(format!("Objecten in veldkit ({})", self.kit_viewer_objs.len()));
                egui::ScrollArea::vertical().id_salt("kit-objs").max_height(240.0).show(ui, |ui| {
                    if self.kit_viewer_objs.is_empty() {
                        ui.label(RichText::new("Geen objecten geladen (of grens-kit).").color(p.zacht));
                    } else {
                        for o in &self.kit_viewer_objs {
                            let kleur = match o.soort.as_str() {
                                "spawn-blauw" => p.blauw,
                                "spawn-rood" => p.rood,
                                "safezone" | "safezone-vlak" => p.groen,
                                _ => p.accent,
                            };
                            ui.horizontal(|ui| {
                                crate::stijl::stip(ui, kleur, 3.5);
                                ui.label(RichText::new(&o.naam).strong());
                                ui.label(RichText::new(&o.soort).small().color(p.zacht));
                            });
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("{} Op kaart openen", egui_phosphor::regular::MAP_PIN)).clicked() {
                        naar_kaart = true;
                    }
                    if ui.button("📦 .zip").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/kaartpakketten/{}/pakket", k.slug))));
                    }
                    if ui.button(t("Sluiten")).clicked() {
                        sluit = true;
                    }
                });
            });
            if naar_kaart {
                self.kaart.center_at(kaart::positie(k.lat, k.lon));
                let _ = self.kaart.set_zoom(17.0);
                self.v.tab = Tab::Kaart;
                self.kit_viewer = None;
            } else if sluit || modal.should_close() {
                self.kit_viewer = None;
            }
        }
        // Data Package / bestand-viewer modal
        if let Some(f) = self.bestand_viewer.clone() {
            let mut sluit = false;
            let modal = egui::Modal::new(egui::Id::unique("bestand-viewer-modal")).show(&ctx, |ui| {
                ui.set_max_width(440.0);
                ui.heading(format!("{} {}", egui_phosphor::regular::PACKAGE, f.name));
                ui.add_space(4.0);
                egui::Grid::new("bv-grid").num_columns(2).show(ui, |ui| {
                    ui.label("Grootte");
                    ui.label(format!("{:.1} kB", f.size as f64 / 1024.0));
                    ui.end_row();
                    ui.label("Uploader");
                    ui.label(f.uploader.as_deref().unwrap_or("–"));
                    ui.end_row();
                    ui.label("Wanneer");
                    ui.label(datum(&f.created));
                    ui.end_row();
                    ui.label("Zichtbaarheid");
                    ui.label(&f.tool);
                    ui.end_row();
                    ui.label("SHA-256");
                    ui.label(RichText::new(&f.hash[..16.min(f.hash.len())]).monospace().small());
                    ui.end_row();
                });
                if !self.zip_entries.is_empty() {
                    ui.add_space(6.0);
                    ui.strong(format!("Inhoud ({} bestanden)", self.zip_entries.len()));
                    egui::ScrollArea::vertical().id_salt("zip-inhoud").max_height(200.0).show(ui, |ui| {
                        egui::Grid::new("zip-grid").striped(true).num_columns(2).show(ui, |ui| {
                            for (naam, grootte) in &self.zip_entries {
                                ui.label(RichText::new(naam).monospace().small());
                                ui.label(RichText::new(format!("{:.1} kB", *grootte as f64 / 1024.0)).small().color(p.zacht));
                                ui.end_row();
                            }
                        });
                    });
                }
                ui.add_space(8.0);
                let url = format!("{}/api/files/{}", self.net.basis, f.hash);
                ui.horizontal(|ui| {
                    if ui.button("⬇ Download").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(self.net.url_token(&format!("/api/files/{}", f.hash))));
                    }
                    if ui.button(t("📋 Link kopiëren")).clicked() {
                        ui.ctx().copy_text(url);
                        self.melden(t("link gekopieerd"), false, ui.ctx());
                    }
                    if ui.button(t("Sluiten")).clicked() {
                        sluit = true;
                    }
                });
            });
            if sluit || modal.should_close() {
                self.bestand_viewer = None;
            }
        }
        // Gast-QR modal (F8)
        if let Some((groep, pad)) = self.gast_modal.clone() {
            let mut sluit = false;
            let mut nieuw_groep = groep.clone();
            let mut maak = false;
            let modal = egui::Modal::new(egui::Id::unique("gast-modal")).show(&ctx, |ui| {
                ui.set_max_width(360.0);
                ui.heading(t("Gastaccount via QR"));
                ui.label(RichText::new(t("Losse spelers scannen de QR, kiezen hun callsign en gaan direct door naar ATAK/iTAK.")).small().color(p.zacht));
                ui.add_space(6.0);
                if let Some(rel) = &pad {
                    let url = format!("{}{rel}", self.net.basis);
                    ui.vertical_centered(|ui| {
                        crate::qr::show(ui, &url, 200.0);
                        ui.add_space(4.0);
                        ui.label(RichText::new(&url).monospace().small());
                        if ui.small_button(t("📋 Link kopiëren")).clicked() {
                            ui.ctx().copy_text(url);
                            self.melden(t("link gekopieerd"), false, ui.ctx());
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Team / groep:");
                        ui.add(egui::TextEdit::singleline(&mut nieuw_groep).desired_width(140.0));
                    });
                    if ui.add_enabled(!nieuw_groep.trim().is_empty(), egui::Button::new(t("QR maken"))).clicked() {
                        maak = true;
                    }
                }
                ui.add_space(6.0);
                if ui.button(t("Sluiten")).clicked() {
                    sluit = true;
                }
            });
            if sluit || modal.should_close() {
                self.gast_modal = None;
            } else if maak {
                self.net.post("/api/gast", serde_json::json!({"groep": nieuw_groep.trim()}), Msg::GastCode);
            } else {
                self.gast_modal = Some((nieuw_groep, pad));
            }
        }
        // Notificatiebel-paneel (U8): geschiedenis van recente meldingen.
        if self.bel_open && ingelogd {
            let mut wis = false;
            let mut dicht = false;
            egui::Area::new(egui::Id::unique("skirmtak-bel"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 44.0))
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(p.vlak)
                        .stroke(egui::Stroke::new(1.0, p.rand))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(320.0);
                            ui.horizontal(|ui| {
                                ui.strong(t("Meldingen"));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("×").clicked() {
                                        dicht = true;
                                    }
                                    if !self.melding_log.is_empty() && ui.small_button(t("Wissen")).clicked() {
                                        wis = true;
                                    }
                                });
                            });
                            ui.separator();
                            if self.melding_log.is_empty() {
                                ui.label(RichText::new(t("Geen recente meldingen.")).color(p.zacht));
                            } else {
                                egui::ScrollArea::vertical().id_salt("bel-scroll").max_height(300.0).show(ui, |ui| {
                                    for (tijd, txt, fout) in &self.melding_log {
                                        ui.horizontal_top(|ui| {
                                            crate::stijl::stip(ui, if *fout { p.rood } else { p.groen }, 3.5);
                                            ui.label(RichText::new(tijd).small().monospace().color(p.zacht));
                                            ui.add(egui::Label::new(RichText::new(txt).color(p.tekst)).wrap());
                                        });
                                    }
                                });
                            }
                        });
                });
            if wis {
                self.melding_log.clear();
            }
            if dicht {
                self.bel_open = false;
            }
        }
        // Fullscreen drag-and-drop overlay (U10) bij het slepen van bestanden (bijv. plugin-APK).
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let r = ctx.content_rect();
            egui::Area::new(egui::Id::unique("skirmtak-drop"))
                .order(egui::Order::Foreground)
                .fixed_pos(r.min)
                .show(&ctx, |ui| {
                    let painter = ui.painter();
                    painter.rect_filled(r, 0.0, Color32::from_black_alpha(180));
                    painter.rect_stroke(r.shrink(20.0), 16.0, egui::Stroke::new(3.0, p.accent), egui::StrokeKind::Inside);
                    painter.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        t("⬇ Loslaten om plugin-APK te uploaden"),
                        egui::FontId::proportional(24.0),
                        p.accent,
                    );
                });
        }
        crate::stijl::toon_toasts(&ctx, &mut self.toasts);
        // an egui window or popup open? Then the iframe (which lies on top of the canvas) must go away.
        // Toasts float in a corner, so don't hide the whole Flows editor for a toast.
        let toast_id = egui::Id::unique("skirmtak-toasts");
        let venster_open = ctx.memory(|m| {
            m.areas().visible_layer_ids().iter().any(|l| l.id != toast_id && matches!(l.order, egui::Order::Middle | egui::Order::Foreground))
        });
        self.flows_iframe(&ctx, venster_open);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "voorkeur", &self.v);
    }
}

//! Gedeelde types van server (`skirmtak`) en webapp (`skirmtak-ui`): instellingen (`skirmtak.toml`)
//! en alles wat over de JSON-API en de WebSocket gaat. Zo blijven beide kanten gelijk.

pub mod i18n;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SosTaak {
    pub id: i64,
    pub naam: String,
    pub soort: String,
    pub sinds: String,
    pub bevestigd: Option<String>,
}

impl User {
    pub fn sos_leiding(&self) -> bool {
        self.active && (self.is_admin() || self.role == "marshal")
    }
}

/// Type van een Wallboard-dia (vertoon-stijl).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WallboardSoort {
    KaartChat,
    Stand,
    #[default]
    Tekst,
}

/// Eén dia binnen een Wallboard-project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallboardDia {
    pub titel: String,
    pub soort: WallboardSoort,
    #[serde(default)]
    pub tekst: String,
    #[serde(default = "default_dia_s")]
    pub seconden: f64,
}

fn default_dia_s() -> f64 {
    12.0
}

/// Een Wallboard-project met toegewezen schermen (kiosk-URL `/wallboard/{scherm}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallboardProject {
    pub naam: String,
    #[serde(default)]
    pub schermen: Vec<String>,
    #[serde(default)]
    pub dias: Vec<WallboardDia>,
}

/// Airsoft LifeState per speler (geïnspireerd op TAK LifeState).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpelerStatus {
    #[default]
    Actief,
    Hit,
    Spawn,
    Medic,
    Pauze,
}

impl SpelerStatus {
    pub const ALL: [Self; 5] = [Self::Actief, Self::Hit, Self::Spawn, Self::Medic, Self::Pauze];

    pub fn label(self) -> &'static str {
        match self {
            Self::Actief => "ACTIEF",
            Self::Hit => "HIT",
            Self::Spawn => "SPAWN",
            Self::Medic => "MEDIC",
            Self::Pauze => "PAUZE",
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Actief => "actief",
            Self::Hit => "hit",
            Self::Spawn => "spawn",
            Self::Medic => "medic",
            Self::Pauze => "pauze",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "hit" => Self::Hit,
            "spawn" => Self::Spawn,
            "medic" => Self::Medic,
            "pauze" => Self::Pauze,
            _ => Self::Actief,
        }
    }
}

/// Opgeslagen LifeState van één speler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpelerStatusRij {
    pub username: String,
    pub status: SpelerStatus,
    pub sinds: String,
}

/// Eén taak in een gedeelde ExCheck-checklist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub id: i64,
    pub tekst: String,
    pub klaar: bool,
    pub bijgewerkt_door: String,
    pub bijgewerkt_op: String,
}

// ======================= instellingen =======================

/// `skirmtak.toml`. Alles heeft een standaardwaarde; een leeg bestand werkt ook.
/// Een poort uitzetten: lege string (`cot_tcp = ""`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Naam waaronder telefoons de server bereiken (servercertificaat, verbindingspakketten).
    pub hostname: String,
    /// Extra namen/IP's voor het servercertificaat.
    pub extra_names: Vec<String>,
    /// Map met database, CA en bestanden.
    pub data_dir: PathBuf,
    pub listen: Listen,
    pub ca: Ca,
    pub cot: Cot,
    pub web: Web,
    pub pmr: Pmr,
    /// Meshtastic-gateways (LoRa): `[[meshtastic]]`, één per node.
    pub meshtastic: Vec<Meshtastic>,
    /// Opt-in, één MeshCore Open TAK-gateway per team via de bestaande TLS-poort.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub meshcore: Vec<MeshCoreGateway>,
    /// Ingebouwde Mumble-server (spraak, ook de PMR-kanalen).
    pub mumble: Mumble,
    /// Video (drones, bodycams) via MediaMTX.
    pub video: Video,
    /// Federatie: deze server (veldserver, bijv. Flipper One) koppelen aan een centrale server.
    pub federatie: Federatie,
    /// iroh: P2P tussen servers over QUIC met NAT-traversal (alleen in binaries met `--features iroh`).
    pub iroh: Iroh,
    /// Webhooks: events (chat, noodmelding, posities …) als HTTP-POST naar Node-RED, Home Assistant, Discord-bot ….
    /// `[[webhooks]]`, zie docs/API.md.
    pub webhooks: Vec<Webhook>,
    /// Ingebouwde MQTT-broker: events als topics, opdrachten terug, en Meshtastic-nodes die via MQTT meedoen.
    pub mqtt: Mqtt,
    /// Welkomstbericht (privéchat van HQ) als een telefoon zich meldt: groep → tekst, `*` = iedereen.
    /// Hoogstens één keer per 12 uur per telefoon.
    pub welkom: std::collections::BTreeMap<String, String>,
    /// Eigen positie van de server uit gpsd (GPS-muis/modem), als eenheid op ieders kaart.
    pub gpsd: Gpsd,
    /// Language of texts the server sends to phones and Mumble (chat, channel names, package names): "en" or "nl".
    pub language: String,
    /// Built-in flow editor and engine (EdgeLink, Node-RED compatible) at `/flows/`, for admins only.
    pub flows: Flows,
}

impl Config {
    /// Outward texts (phones, Mumble) in English? Everything except `"nl"` counts as English.
    pub fn en(&self) -> bool {
        self.language != "nl"
    }
}

/// Built-in flows (EdgeLink: Node-RED reimplemented in Rust). Admins build flows in the browser at
/// `/flows/`; the flows run inside the server and talk to it through the built-in MQTT broker
/// (or HTTP). See docs/FLOWS.md.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flows {
    pub enabled: bool,
    /// Flows file; empty = `<data_dir>/flows/flows.json`.
    pub file: String,
}

impl Default for Flows {
    fn default() -> Self {
        Self { enabled: true, file: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gpsd {
    pub enabled: bool,
    /// gpsd-adres (`host:poort`).
    pub adres: String,
    /// Naam op de kaart; leeg = hostname.
    pub callsign: String,
    /// CoT-type; standaard eigen installatie (`a-f-G-I`).
    pub cot_type: String,
    /// Hoe vaak de positie versturen (s); bij meer dan 25 m verplaatsing meteen.
    pub interval_s: u32,
}

impl Default for Gpsd {
    fn default() -> Self {
        Self { enabled: false, adres: "127.0.0.1:2947".into(), callsign: String::new(), cot_type: "a-f-G-I".into(), interval_s: 30 }
    }
}

/// Geblokkeerde telefoon (`/api/blokkades`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Blokkade {
    pub uid: String,
    pub callsign: String,
    pub reden: String,
    pub door: String,
    pub wanneer: String,
}

/// Eén webhook. Elk event gaat als JSON in een POST; met `secret` staat er een HMAC-SHA256-handtekening in
/// `X-Skirmtak-Signature: sha256=<hex>` (over de ruwe body).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Webhook {
    pub name: String,
    pub enabled: bool,
    pub url: String,
    pub secret: String,
    /// Welke events (`chat`, `emergency`, `position`, `marker`, `drawing`, `delete`, `connected`, `disconnected`,
    /// `pmr`, `mesh_node`, `cot`); leeg = alles. Met `*` aan het eind als voorvoegsel: `client*`.
    pub events: Vec<String>,
    /// Alleen events uit deze TAK-groepen (`*` = alles, ook privéberichten).
    pub groups: Vec<String>,
    /// Posities: hoogstens één per speler per zoveel seconden (0 = alles).
    pub position_interval_s: u32,
    /// Extra headers, bijv. `{ Authorization = "Bearer …" }`.
    pub headers: std::collections::BTreeMap<String, String>,
}

impl Default for Webhook {
    fn default() -> Self {
        Self {
            name: "webhook".into(),
            enabled: true,
            url: String::new(),
            secret: String::new(),
            events: vec![],
            groups: vec!["*".into()],
            position_interval_s: 10,
            headers: Default::default(),
        }
    }
}

/// Ingebouwde MQTT-broker (3.1.1). Inloggen met een skirmtak-gebruiker (wachtwoord) of met een API-token
/// als wachtwoord (gebruikersnaam vrij). Beheerders en tokens zien alles en mogen opdrachten geven
/// (`<prefix>/cmd/…`); spelers zien alleen hun eigen groepen. Een externe broker (Mosquitto, Home Assistant)
/// koppel je met een bridge, zie docs/API.md.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mqtt {
    /// Zonder TLS, bijv. `0.0.0.0:1883` (leeg = uit).
    pub listen: String,
    /// Met TLS (servercertificaat van skirmtak), bijv. `0.0.0.0:8883` (leeg = uit).
    pub listen_tls: String,
    /// Begin van alle skirmtak-topics.
    pub prefix: String,
    /// Posities en markers als retained bericht (een nieuwe abonnee ziet meteen de laatste stand).
    pub retain: bool,
    /// Meshtastic-nodes en de Meshtastic-app (MQTT-proxy) laten inloggen met deze gebruikersnaam/dit wachtwoord;
    /// zij mogen alleen `msh/…` gebruiken. Leeg wachtwoord = uit.
    pub meshtastic_user: String,
    pub meshtastic_password: String,
    /// Zonder inloggen alleen lezen wat ook openbaar is (posities, geen chat). Standaard uit.
    pub anonymous: bool,
}

impl Default for Mqtt {
    fn default() -> Self {
        Self {
            listen: String::new(),
            listen_tls: String::new(),
            prefix: "skirmtak".into(),
            retain: true,
            meshtastic_user: "meshtastic".into(),
            meshtastic_password: String::new(),
            anonymous: false,
        }
    }
}

/// Federatie: een veldserver verbindt met één WebSocket (`wss://…/api/federatie`, API-token van de centrale server)
/// en wisselt daarover CoT, accounts, spraak en video uit. Valt de verbinding weg, dan spaart hij op.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Federatie {
    /// Centrale server, bijv. `wss://tak.example.org/api/federatie`; leeg = geen veldserver.
    pub upstream: String,
    /// API-token van de centrale server (🔑 API).
    pub token: String,
    /// Naam van deze veldserver (bijv. `flipper`); leeg = hostname.
    pub naam: String,
    /// Centrale kant: veldservers accepteren (met een API-token).
    pub accepteren: bool,
    /// Berichten die bewaard worden zolang de verbinding weg is (chat, privé, verwijderen).
    pub wachtrij: usize,
    /// Accounts en certificaten van de centrale server overnemen (telefoons werken dan ook op het veld).
    pub accounts: bool,
}

/// iroh (P2P over QUIC, alleen in binaries met `--features iroh`): vaste Node-ID uit `data/iroh.key`, verbinden via
/// NAT-traversal, met de publieke relays van n0 als terugval. Staat standaard uit: dan is er geen netwerkverkeer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Iroh {
    pub enabled: bool,
    /// UDP-adres voor QUIC, bijv. `0.0.0.0:11204` (ook IPv6 op dezelfde poort); leeg of poort 0 = willekeurige poort.
    pub listen: String,
    /// Publiek `ip:poort` dat andere nodes direct mogen proberen (achter een poortdoorsturing); leeg = zelf ontdekken.
    pub extern_adres: String,
}

impl Default for Iroh {
    fn default() -> Self {
        Self { enabled: false, listen: "0.0.0.0:11204".into(), extern_adres: String::new() }
    }
}

impl Default for Federatie {
    fn default() -> Self {
        Self { upstream: String::new(), token: String::new(), naam: String::new(), accepteren: true, wachtrij: 5000, accounts: true }
    }
}

/// `GET /api/federatie/status`: koppelingen met andere servers.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FederatieLink {
    /// Naam van de andere server.
    pub naam: String,
    /// "veld" (wij zijn de centrale server, dit is een veldserver) of "centraal" (wij zijn de veldserver).
    pub rol: String,
    pub verbonden: bool,
    pub sinds: Option<String>,
    pub cot_in: u64,
    pub cot_uit: u64,
    /// Opgespaard (verbinding weg).
    pub wachtrij: usize,
    pub fout: Option<String>,
}

/// Video: skirmtak start MediaMTX als hulpprogramma (RTMP/RTSP in, WebRTC/RTSP uit) en regelt de logins.
/// Streamen mag elke speler (geen kijker) met zijn eigen naam en wachtwoord; kijken met een account of het
/// kijktoken (voor ATAK en de webapp).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Video {
    pub enabled: bool,
    /// Pad naar het programma `mediamtx`.
    pub mediamtx: String,
    /// RTMP in (DJI-drones, OBS, Larix); leeg = uit.
    pub rtmp: String,
    /// RTSP in en uit (ATAK, VLC), alleen TCP; leeg = uit.
    pub rtsp: String,
    /// WebRTC-media over TCP (de webapp); via de publieke ingang doorgestuurd.
    pub webrtc_tcp: String,
    /// WebRTC-media over UDP, bijv. `0.0.0.0:8189`; leeg = uit (alleen TCP). Met UDP heeft de webspeler minder
    /// vertraging en haperingen op mobiele netwerken; de browser valt vanzelf terug op TCP als UDP niet aankomt.
    pub webrtc_udp: String,
    /// Naam of IP waarop spelers de server van buiten bereiken (URL's); leeg = `hostname`.
    pub publiek: String,
    /// IP-adressen die de browser voor WebRTC gebruikt (ICE); leeg = `publiek`.
    pub ice_hosts: Vec<String>,
    /// Interne poorten van MediaMTX (alleen 127.0.0.1).
    pub api_poort: u16,
    pub webrtc_poort: u16,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            enabled: false,
            mediamtx: "mediamtx".into(),
            rtmp: "0.0.0.0:1935".into(),
            rtsp: "0.0.0.0:8554".into(),
            webrtc_tcp: "0.0.0.0:8189".into(),
            webrtc_udp: String::new(),
            publiek: String::new(),
            ice_hosts: vec![],
            api_poort: 9997,
            webrtc_poort: 8889,
        }
    }
}

/// ATAK-plugin op de updateserver (`GET /api/plugins`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AtakPlugin {
    /// Android-pakketnaam, bijv. `com.atakmap.android.helloworld.plugin`.
    pub pakket: String,
    pub naam: String,
    pub versie: String,
    pub versiecode: i64,
    pub bestand: String,
    #[serde(default)]
    pub beschrijving: String,
    /// sha256 van de APK.
    pub hash: String,
    pub grootte: u64,
    /// Minimale Android-versie (API-niveau).
    #[serde(default)]
    pub min_sdk: Option<i64>,
    /// ATAK-versie waarvoor de plugin gebouwd is (`plugin-api`), bijv. `com.atakmap.app@5.4.0.CIV`.
    #[serde(default)]
    pub plugin_api: String,
    #[serde(default)]
    pub icoon: bool,
    pub geupload: String,
    #[serde(default)]
    pub door: String,
}

/// `GET /api/plugins`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginOverzicht {
    /// Adres voor ATAK (Plugins → ⚙ → Update Server).
    pub url: String,
    pub plugins: Vec<AtakPlugin>,
}

/// `GET /api/video`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VideoOverzicht {
    pub enabled: bool,
    pub draait: bool,
    pub fout: Option<String>,
    pub streams: Vec<VideoStream>,
    /// Kijktoken (voor de links hieronder).
    pub token: String,
    /// Voorbeeld-URL's (`{naam}` = streamnaam; `{gebruiker}`/`{wachtwoord}` = eigen account).
    pub rtmp_url: Option<String>,
    pub rtsp_publiceer: Option<String>,
    pub rtsp_kijk: Option<String>,
    /// Gekoppelde drones (drone-link), met vliegpagina `/drone/{naam}/?t={token}`.
    #[serde(default)]
    pub drones: Vec<DroneInfo>,
}

/// Een drone die via `/api/drone/{naam}/link` gekoppeld is.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DroneInfo {
    pub naam: String,
    /// Account waarmee de drone gekoppeld is.
    pub eigenaar: String,
    pub verbonden: bool,
    /// Videostream in MediaMTX (bijv. `wonky-air`).
    pub video: Option<String>,
    /// Huidige piloot (gebruikersnaam).
    pub piloot: Option<String>,
    /// De drone-kant staat besturing via skirmtak toe.
    pub toegestaan: bool,
    /// De drone-kant heeft contact met de drone zelf.
    pub link: bool,
    pub gewapend: bool,
    pub model: Option<String>,
    /// `ok`, `neutral` of `landing`.
    pub failsafe: String,
    pub laatste: String,
    pub bijgewerkt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VideoStream {
    pub naam: String,
    pub live: bool,
    pub sporen: Vec<String>,
    pub kijkers: usize,
    /// Bijv. rtmpConn, rtspSession, webRTCSession.
    pub bron: String,
    /// Wordt pas opgehaald als iemand kijkt (stream van een veldserver).
    #[serde(default)]
    pub op_afroep: bool,
    pub sinds: Option<String>,
    /// Webspeler (pad met kijktoken).
    pub speler: String,
    /// RTSP voor ATAK/VLC (met kijktoken).
    pub rtsp: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listen {
    /// CoT zonder TLS (alleen LAN/tests; standaard alleen localhost).
    pub cot_tcp: String,
    /// CoT over TLS met clientcertificaat (ATAK "SSL").
    pub cot_tls: String,
    /// Marti-API (data packages, contacten, groepen) met clientcertificaat.
    pub marti: String,
    /// Certificaat-inschrijving (gebruikersnaam/wachtwoord).
    pub enroll: String,
    /// Webapp en JSON-API (zet er een reverse proxy met TLS voor).
    pub web: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ca {
    pub organization: String,
    pub org_unit: String,
    /// Geldigheid van clientcertificaten in dagen.
    pub client_days: u32,
    /// Wachtwoord van de .p12-bestanden in verbindingspakketten.
    pub p12_password: String,
    /// Optioneel publiek vertrouwd certificaat (bijv. Let's Encrypt) voor de inschrijfpoort, zodat
    /// telefoons zonder vooraf geïnstalleerde CA kunnen inschrijven (QR/"quick connect").
    pub public_cert: Option<PathBuf>,
    pub public_key: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cot {
    /// CoT-berichten bewaren (dagen; 0 = niet bewaren).
    pub history_days: u32,
    /// Bij verbinden de laatste stand van iedereen sturen (zoals de officiële TAK Server).
    pub replay_on_connect: bool,
    /// Maximale grootte van één CoT-bericht in bytes.
    pub max_message: usize,
    /// Op de TCP-poort alleen berichten na een geldige `<auth>`-login doorgeven.
    pub tcp_requires_auth: bool,
    /// TAK Protocol v1 (protobuf) aanbieden; ATAK schakelt dan over (kleiner, sneller). Uit = altijd XML.
    pub protobuf: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    /// Openbaar meekijken (alleen kaart, met vertraging) zonder login.
    pub public_view: bool,
    /// Vertraging van het openbare beeld in seconden (tegenstanders kijken niet live mee).
    pub public_delay_s: u64,
    /// Marti-API (data packages) ook zonder login op de webpoort, voor telefoons op de TCP-poort.
    pub marti_anonymous: bool,
    /// Header met de gebruikersnaam van een vertrouwde login-proxy (bijv. oauth2-proxy:
    /// `X-Forwarded-User`). Leeg = uit. Alleen gebruiken als de webpoort niet direct bereikbaar is.
    pub proxy_user_header: String,
    /// Tekst op het inlogscherm, bijv. "Demo: log in met demo / demo".
    pub login_hint: String,
    /// Naam in de webapp (bijv. de naam van je team); standaard "SkirmTAK".
    pub naam: String,
    /// Kaartvelden om snel naartoe te springen.
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub zoom: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hostname: "localhost".into(),
            extra_names: vec![],
            data_dir: PathBuf::from("./data"),
            listen: Listen::default(),
            ca: Ca::default(),
            cot: Cot::default(),
            web: Web::default(),
            pmr: Pmr::default(),
            meshtastic: vec![],
            meshcore: vec![],
            mumble: Mumble::default(),
            video: Video::default(),
            federatie: Federatie::default(),
            iroh: Iroh::default(),
            webhooks: vec![],
            mqtt: Mqtt::default(),
            welkom: Default::default(),
            gpsd: Gpsd::default(),
            language: "en".into(),
            flows: Flows::default(),
        }
    }
}

impl Default for Listen {
    fn default() -> Self {
        Self {
            cot_tcp: "127.0.0.1:8088".into(),
            cot_tls: "0.0.0.0:8089".into(),
            marti: "0.0.0.0:8443".into(),
            enroll: "0.0.0.0:8446".into(),
            web: "0.0.0.0:8080".into(),
        }
    }
}

impl Default for Ca {
    fn default() -> Self {
        Self {
            organization: "SkirmTAK".into(),
            org_unit: "TAK".into(),
            client_days: 365,
            p12_password: "atakatak".into(),
            public_cert: None,
            public_key: None,
        }
    }
}

impl Default for Cot {
    fn default() -> Self {
        Self { history_days: 30, replay_on_connect: true, max_message: 1 << 20, tcp_requires_auth: false, protobuf: true }
    }
}

impl Default for Web {
    fn default() -> Self {
        Self {
            public_view: false,
            public_delay_s: 300,
            marti_anonymous: false,
            proxy_user_header: String::new(),
            login_hint: String::new(),
            naam: "SkirmTAK".into(),
            fields: vec![],
        }
    }
}

/// Meshtastic-gateway: één LoRa-node (via USB of TCP) koppelt het mesh aan de TAK-server.
/// - mesh → server: posities van nodes (ook trackers zonder telefoon, bijv. T1000-E), berichten van de
///   ATAK-plugin (positie, team, rol, GeoChat) en tekstberichten.
/// - server → mesh: chat, omroep en noodmeldingen; posities alleen als `positions_to_mesh_s` > 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meshtastic {
    /// Naam in de webapp en het log.
    pub name: String,
    pub enabled: bool,
    /// `serial:/dev/ttyACM0` (USB: RAK4631, T1000-E, Heltec, T-Beam), `tcp://host:4403`
    /// (node met wifi/ethernet, of `meshtasticd` op Linux/Flipper One) of `mqtt` (nodes en Meshtastic-apps die
    /// via de ingebouwde MQTT-broker uplinken; zie `mqtt_root`, `mqtt_kanaal`, `psk`).
    pub source: String,
    /// Kanaalindex van de node (0 = primair kanaal).
    pub channel: u32,
    /// Wie de mesh-gegevens ziet en welke berichten naar het mesh gaan (`*` = iedereen/alles).
    pub groups: Vec<String>,
    /// Teamkleur en rol voor nodes zonder ATAK-plugin.
    pub team: String,
    pub role: String,
    /// Na hoeveel minuten zonder nieuwe positie een node van de kaart verdwijnt.
    pub stale_min: u32,
    /// Chat, omroep en noodmeldingen van de server naar het mesh sturen.
    pub chat_to_mesh: bool,
    /// Daarnaast als gewoon tekstbericht, voor wie alleen de Meshtastic-app gebruikt.
    pub chat_as_text: bool,
    /// Posities van TAK-spelers naar het mesh: minimaal zoveel seconden per speler (0 = uit).
    pub positions_to_mesh_s: u32,
    /// Minimale tijd tussen twee eigen uitzendingen (zendtijd op 868 MHz is beperkt).
    pub min_gap_ms: u32,
    pub hop_limit: u32,
    /// Namen voor nodes: `"!a1b2c3d4" = "viper, Blauw"` (callsign, optioneel teamkleur).
    pub names: std::collections::BTreeMap<String, String>,
    /// TAK-formaat naar het mesh: `auto` (V2 bij firmware ≥ 2.8 of als er V2 gehoord is), `v1` (poort 72,
    /// oude ATAK-plugin), `v2` (poort 78, Meshtastic-app 2.8 met lokale TAK-server) of `beide`.
    pub tak_formaat: String,
    /// Speler met 5G én LoRa: een positie via de server (5G) maakt de LoRa-kopie zoveel seconden overbodig.
    /// Valt 5G weg, dan neemt LoRa het daarna vanzelf over.
    pub dubbel_s: u32,
    /// Privéchat van de server naar spelers die alleen via LoRa bereikbaar zijn.
    pub prive_to_mesh: bool,
    /// Alleen bij `source = "mqtt"` (via de ingebouwde MQTT-broker): root-topic zoals in de node ingesteld,
    /// kanaalnaam en sleutel (base64 zoals in de app, `AQ==` = standaardsleutel).
    pub mqtt_root: String,
    pub mqtt_kanaal: String,
    pub psk: String,
    /// Waar de TAK-V2-woordenboeken vandaan komen (leeg = niet downloaden, zelf in `<data>/meshtastic/` zetten).
    pub woordenboek_url: String,
}

impl Default for Meshtastic {
    fn default() -> Self {
        Self {
            name: "mesh".into(),
            enabled: true,
            source: "serial:/dev/ttyACM0".into(),
            channel: 0,
            groups: vec!["*".into()],
            team: "Cyan".into(),
            role: "Team Member".into(),
            stale_min: 30,
            chat_to_mesh: true,
            chat_as_text: true,
            positions_to_mesh_s: 0,
            min_gap_ms: 5000,
            hop_limit: 3,
            names: Default::default(),
            tak_formaat: "auto".into(),
            dubbel_s: 90,
            prive_to_mesh: true,
            mqtt_root: "msh/EU_868".into(),
            mqtt_kanaal: "LongFast".into(),
            psk: "AQ==".into(),
            woordenboek_url: "https://raw.githubusercontent.com/meshtastic/TAKPacket-SDK/main/dictionaries".into(),
        }
    }
}

/// Status van een Meshtastic-gateway (`GET /api/mesh`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshStatus {
    pub name: String,
    pub source: String,
    pub connected: bool,
    pub error: Option<String>,
    /// Eigen node, bijv. `!a1b2c3d4`.
    pub my_node: Option<String>,
    pub my_name: Option<String>,
    pub received: u64,
    pub sent: u64,
    /// Berichten die nog wachten op zendtijd.
    pub queued: usize,
    pub nodes: Vec<MeshNode>,
    /// Firmware van de eigen node.
    #[serde(default)]
    pub firmware: Option<String>,
    /// Formaat dat nu naar het mesh gaat (`v1`, `v2`, `beide`).
    #[serde(default)]
    pub tak_formaat: String,
    /// Berichten die via twee wegen binnenkwamen (5G en LoRa) en één keer zijn doorgegeven.
    #[serde(default)]
    pub dubbel: u64,
    /// Uitzendingen bespaard omdat de afzender zelf al op LoRa zit.
    #[serde(default)]
    pub bespaard: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshNode {
    pub id: String,
    pub long_name: String,
    pub short_name: String,
    /// Callsign zoals op de kaart.
    pub callsign: String,
    pub last_heard: Option<String>,
    pub snr: Option<f32>,
    pub hops: Option<u32>,
    pub battery: Option<u32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// Stuurt ATAK-plugin-berichten (telefoon met ATAK aan deze node).
    pub atak: bool,
    /// Deze speler is ook via de server (4G/5G) verbonden: LoRa is dan de reserveweg.
    #[serde(default)]
    pub ook_server: bool,
    /// TAK-formaat dat deze node stuurt (`v1`/`v2`), als hij TAK stuurt.
    #[serde(default)]
    pub tak: Option<String>,
}

/// `POST /api/mesh/send`: tekst naar het mesh (via alle gateways of één).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshSend {
    pub gateway: Option<String>,
    pub text: String,
}

/// Ingebouwde Mumble-server: spraak voor ATAK-spelers via Mumla (Android), Mumble (iOS/desktop) of de
/// Mumble-plugin. Inloggen met het skirmtak-account (callsign + wachtwoord).
/// Kanalen: de vaste kanalen, één per groep (alleen voor leden) en onder "PMR446" één per PMR-kanaal,
/// waarin de ontvangen portofoonaudio live te horen is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mumble {
    pub enabled: bool,
    /// Adres voor TCP én UDP (zelfde poort). Spraak gaat over UDP als dat werkt, anders getunneld over TCP.
    pub listen: String,
    /// Spraak ook over UDP (versleuteld, OCB2-AES128). Uit: alleen de TCP-tunnel, zoals vroeger.
    pub udp: bool,
    pub welcome: String,
    /// Vaste kanalen voor iedereen.
    pub kanalen: Vec<String>,
    /// Kanaal "Commandopost" voor beheerders en groep `*`.
    pub commandopost: bool,
    /// Per groep een kanaal (alleen leden en `*` mogen erin).
    pub groep_kanalen: bool,
    /// PMR-kanalen als Mumble-kanalen (als de PMR-ontvanger aan staat).
    pub pmr_kanalen: bool,
    /// Spraak toestaan tussen Mumble-gebruikers in PMR-kanalen (standaard `false`: alleen luisteren).
    #[serde(default)]
    pub pmr_spreken: bool,
    /// Bitrate van de PMR-audio in bit/s (Opus).
    pub pmr_bitrate: u32,
    pub max_bandwidth: u32,
}

impl Default for Mumble {
    fn default() -> Self {
        Self {
            enabled: true,
            listen: "0.0.0.0:64738".into(),
            udp: true,
            welcome: "Welkom bij SkirmTAK. Kies je teamkanaal; onder PMR446 hoor je de portofoons live mee.".into(),
            kanalen: vec!["Algemeen".into()],
            commandopost: true,
            groep_kanalen: true,
            pmr_kanalen: true,
            pmr_spreken: false,
            pmr_bitrate: 16000,
            max_bandwidth: 72000,
        }
    }
}

/// `GET /api/mumble`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MumbleStatus {
    pub enabled: bool,
    pub listen: String,
    /// Servernaam en poort zoals clients verbinden (voor mumble://-links).
    pub host: String,
    pub port: String,
    #[serde(default)]
    pub mag_beheren: bool,
    pub kanalen: Vec<MumbleKanaal>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MumbleKanaal {
    pub id: u32,
    pub parent: Option<u32>,
    pub naam: String,
    pub pmr: Option<u8>,
    #[serde(default)]
    pub pmr_spreken: Option<bool>,
    #[serde(default)]
    pub pmr_zender: bool,
    pub gebruikers: Vec<MumbleGebruiker>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MumbleGebruiker {
    pub naam: String,
    pub praat: bool,
    pub mute: bool,
    pub deaf: bool,
    pub bot: bool,
}

/// Kaartpakket voor één veld (`GET /api/kaartpakketten`): data package met offline luchtfoto,
/// de geprinte veldkaart als overlay, objecten/spawns en kaartbronnen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KaartKit {
    pub slug: String,
    pub naam: String,
    pub plaats: String,
    /// Volledige veldkit (veldkaart en objecten) of alleen grens + luchtfoto.
    pub volledig: bool,
    pub objecten: usize,
    pub overlay: bool,
    pub lat: f64,
    pub lon: f64,
    pub min_zoom: u8,
    pub max_zoom: u8,
    pub luchtfoto: Luchtfoto,
    /// Hash van het laatst op de server gezette pakket (Marti, voor ATAK zichtbaar).
    pub gepubliceerd: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Luchtfoto {
    /// MBTiles staat klaar (wordt meegenomen in het pakket).
    pub aanwezig: bool,
    pub bytes: u64,
    pub bezig: bool,
    pub klaar: u32,
    pub totaal: u32,
    pub fout: Option<String>,
}

/// `POST /api/kaartpakketten/{slug}/publiceer`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Publiceer {
    /// Ook naar alle telefoons sturen (ATAK vraagt dan om te downloaden).
    pub push: bool,
}

/// PMR446-ontvanger via een SDR (bijv. de SDR-module van een Flipper One of een RTL-SDR):
/// de hele band wordt in 16 kanalen gesplitst, FM-gedemoduleerd en per kanaal als live stroom,
/// opname en activiteitsmelding aangeboden.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pmr {
    pub enabled: bool,
    /// Bron van IQ-samples:
    /// - `rtl_tcp://host:1234` (rtl_tcp, ook op de Flipper zelf),
    /// - `exec:rx_sdr -f {center} -s {rate} -F CF32 -` (commando met IQ op stdout; `{center}`/`{rate}` worden ingevuld),
    /// - `file:/pad/opname.cu8` (om te testen),
    /// - `audio:tcp://host:7355`, `audio:exec:arecord …` of `audio:file:…`: audio van een gewone portofoon
    ///   (s16le, mono, 8 kHz) op één kanaal; zet dat kanaal in `channels`, bijv. `[3]`.
    pub source: String,
    /// Formaat bij `exec:`/`file:`: `cu8` (rtl_sdr), `cs16` of `cf32`.
    pub format: String,
    pub sample_rate: u32,
    /// Afstemfrequentie; standaard 250 kHz onder het midden van de band (geen DC-piek op een kanaal).
    pub center_hz: u32,
    /// Correctie van het kristal in ppm.
    pub ppm: f64,
    /// Versterking in dB; leeg = automatisch.
    pub gain_db: Option<f32>,
    /// Kanalen 1-16; leeg = alle.
    pub channels: Vec<u8>,
    /// Squelch: ruisdrempel (0-1, lager = gevoeliger).
    pub squelch: f32,
    /// Uitzendingen als WAV opslaan in `data/pmr/`.
    pub record: bool,
    /// Opnames bewaren (dagen).
    pub keep_days: u32,
    /// Audiobron: geluidsniveau (rms, 16 bit) waarboven een uitzending begint.
    pub audio_drempel: u16,
    /// Audiobron: versterking van het signaal van de portofoon.
    pub audio_versterking: f32,
    /// Zenden: wie in Mumble in het PMR-kanaal praat, gaat de portofoon in (s16le, mono, 8 kHz).
    /// `tcp://host:7356` (aplay op de machine met de portofoon); leeg = alleen ontvangen.
    /// Alleen met één kanaal in `channels`. Let op: zenden op PMR446 mag alleen met een goedgekeurde PMR-portofoon.
    pub tx: String,
    /// Maximale zendtijd per keer (s); daarna stopt het zenden tot de spreker loslaat.
    pub tx_max_s: u32,
    /// Lage toon (100 Hz, valt weg in het spraakfilter van de portofoon) die de VOX/PTT van de kabel vasthoudt
    /// tijdens pauzes; amplitude (0 = uit).
    pub tx_houdtoon: u16,
    /// Versterking van de spraak naar de portofoon.
    pub tx_versterking: f32,
}

impl Default for Pmr {
    fn default() -> Self {
        Self {
            enabled: false,
            source: "rtl_tcp://127.0.0.1:1234".into(),
            format: "cu8".into(),
            sample_rate: 1_024_000,
            center_hz: 445_850_000,
            ppm: 0.0,
            gain_db: None,
            channels: vec![],
            squelch: 0.35,
            record: true,
            keep_days: 14,
            audio_drempel: 150,
            audio_versterking: 3.0,
            tx: String::new(),
            tx_max_s: 45,
            tx_houdtoon: 2500,
            tx_versterking: 1.0,
        }
    }
}

/// Frequentie van PMR446-kanaal 1-16 (analoog, 12,5 kHz raster).
pub fn pmr_channel_hz(ch: u8) -> u32 {
    446_006_250 + (ch.clamp(1, 16) as u32 - 1) * 12_500
}

/// Optioneel spelerprofiel (avatar-URL of kleur + initialen, bio, replica, voorkeursrol).
/// Zichtbaar in de webapp én als lichte profielkaart op `/speler/{username}` (ook vanuit ATAK).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpelerProfiel {
    pub username: String,
    pub display: String,
    pub bio: String,
    pub replica: String,
    pub rol_voorkeur: String,
    pub avatar_url: String,
    pub avatar_kleur: String,
    /// Mag dit profiel getoond worden op de publieke teampagina (`/team`)?
    pub publiek: bool,
    pub updated: String,
}

impl Default for SpelerProfiel {
    fn default() -> Self {
        Self {
            username: String::new(),
            display: String::new(),
            bio: String::new(),
            replica: String::new(),
            rol_voorkeur: String::new(),
            avatar_url: String::new(),
            avatar_kleur: "#f2a541".into(),
            publiek: false,
            updated: String::new(),
        }
    }
}

/// CTCSS-tonen (code 1-38) zoals op PMR-portofoons.
pub const CTCSS: [f32; 38] = [
    67.0, 71.9, 74.4, 77.0, 79.7, 82.5, 85.4, 88.5, 91.5, 94.8, 97.4, 100.0, 103.5, 107.2, 110.9, 114.8, 118.8, 123.0, 127.3,
    131.8, 136.5, 141.3, 146.2, 151.4, 156.7, 162.2, 167.9, 173.8, 179.9, 186.2, 192.8, 203.5, 210.7, 218.1, 225.7, 233.6,
    241.8, 250.3,
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmrActivity {
    pub channel: u8,
    pub active: bool,
    /// CTCSS-code (1-38) als die herkend is.
    pub ctcss: Option<u8>,
    /// Signaalsterkte (dBFS, ruw).
    pub level_db: f32,
    pub time: String,
    /// Duur in seconden (bij einde).
    pub duration_s: Option<f32>,
    /// Bestandsnaam van de opname (bij einde).
    pub recording: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmrRecording {
    pub name: String,
    pub channel: u8,
    pub time: String,
    pub duration_s: f32,
    pub ctcss: Option<u8>,
    pub size: u64,
}

/// Lege string = uitgeschakeld.
pub fn enabled(addr: &str) -> Option<&str> {
    let a = addr.trim();
    (!a.is_empty()).then_some(a)
}

/// De server bepaalt de groep; de kleur in een ontvangen CoT-positie is geen autorisatie.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshCoreGateway {
    pub username: String,
    pub group: String,
    pub event: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshCoreStatus {
    pub gateway: MeshCoreGateway,
    pub connected: bool,
    pub accepted: u64,
    pub rejected: u64,
    pub duplicates: u64,
    pub positions: Vec<MeshCorePosition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshCorePosition {
    pub uid: String,
    pub callsign: String,
    pub lat: f64,
    pub lon: f64,
    pub battery: Option<u8>,
    /// Unix-seconden: tijd in het CoT-bericht, ontvangst en uiterste geldigheid.
    pub time: i64,
    pub received: i64,
    pub stale: i64,
}

// ======================= JSON-API =======================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub username: String,
    /// `user` of `admin`.
    pub role: String,
    /// TAK-groepen; leeg = `__ANON__`, `*` = ziet alles (commandopost).
    pub groups: Vec<String>,
    pub active: bool,
    pub created: String,
}

impl User {
    pub fn is_admin(&self) -> bool {
        self.role == "admin" || self.role == "server_admin"
    }

    pub fn is_server_admin(&self) -> bool {
        self.role == "server_admin"
    }
    /// Kijker: ziet alles wat een beheerder ziet, maar kan niets wijzigen of downloaden (demo, toeschouwers).
    pub fn is_viewer(&self) -> bool {
        self.role == "kijker"
    }
    /// Mag de beheerschermen zien.
    pub fn can_view(&self) -> bool {
        self.is_admin() || self.is_viewer()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CertRow {
    pub serial: String,
    pub username: String,
    pub uid: Option<String>,
    pub issued: String,
    pub expires: String,
    pub revoked: Option<String>,
}

/// Een telefoon/apparaat (End User Device) zoals laatst gezien.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Eud {
    pub uid: String,
    pub callsign: Option<String>,
    pub username: Option<String>,
    pub device: Option<String>,
    pub os: Option<String>,
    pub platform: Option<String>,
    pub version: Option<String>,
    pub team: Option<String>,
    pub role: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub last_seen: Option<String>,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRow {
    pub hash: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    pub uploader: Option<String>,
    pub creator_uid: Option<String>,
    pub keywords: String,
    /// `public` of `private`.
    pub tool: String,
    pub created: String,
}

/// Een open CoT-verbinding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientInfo {
    pub id: u64,
    pub addr: String,
    pub transport: String,
    pub username: Option<String>,
    pub groups: Vec<String>,
    pub uid: Option<String>,
    pub callsign: Option<String>,
    pub team: Option<String>,
    pub connected: String,
    pub messages_in: u64,
}

/// Alleen op /api/live?snapshot=1. De beginstand is pas compleet bij LIVE_READY.
pub const LIVE_READY: &str = r#"{"kind":"snapshot_ready"}"#;
pub const LIVE_HEARTBEAT: &str = r#"{"kind":"heartbeat"}"#;

/// Over de WebSocket `/api/live` (en vertraagd over `/api/public/live`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Notice {
    Cot(CotNotice),
    Connected { client: ClientInfo },
    Disconnected { id: u64, uid: Option<String>, callsign: Option<String> },
    Pmr(PmrActivity),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CotNotice {
    pub uid: String,
    pub cot_type: String,
    pub callsign: Option<String>,
    pub team: Option<String>,
    pub role: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub time: String,
    pub stale: String,
    pub sender: Option<String>,
    pub groups: Vec<String>,
    /// Chatroom bij GeoChat.
    pub chat: Option<String>,
    pub chat_sender: Option<String>,
    pub remarks: String,
    /// (soort, geannuleerd)
    pub emergency: Option<(String, bool)>,
    /// Gericht bericht (`<dest>`); niet openbaar tonen.
    pub private: bool,
    /// uid's uit `<link>` (bij `t-x-d-d`: wat verwijderd wordt).
    pub links: Vec<String>,
    /// Koers en snelheid uit `<track>`.
    pub course: Option<f64>,
    pub speed: Option<f64>,
    /// Punten (lat, lon) uit `<link point>`: lijnen en routes (`u-d-f`, `b-m-r`).
    #[serde(default)]
    pub punten: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub hostname: String,
    pub started: String,
    pub clients: usize,
    pub users: usize,
    pub files: usize,
    /// Wie er ingelogd is in de webapp.
    pub me: Option<User>,
    pub ports: Listen,
    pub fields: Vec<Field>,
    /// Er zijn instellingen opgeslagen die pas na een herstart werken.
    pub restart_needed: bool,
    /// Tekst op het inlogscherm.
    #[serde(default)]
    pub login_hint: String,
    /// Naam in de webapp (`web.naam`).
    #[serde(default)]
    pub naam: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewUser {
    pub username: String,
    /// Leeg = server kiest een wachtwoord (komt één keer terug in het antwoord).
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default)]
    pub groups: Vec<String>,
}

fn default_role() -> String {
    "user".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateUser {
    pub role: Option<String>,
    pub groups: Option<Vec<String>>,
    pub active: Option<bool>,
}

/// Terugkijken: één opgeslagen CoT-bericht, compact (`GET /api/terugkijken?van=&tot=`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerugRij {
    /// ontvangen (ms sinds 1970)
    pub t: i64,
    /// geldig tot (ms)
    pub stale: i64,
    pub uid: String,
    pub cot_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callsign: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub lat: f64,
    pub lon: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_sender: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remarks: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emergency: Option<(String, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub punten: Vec<[f64; 2]>,
}

/// Een dag met opgeslagen geschiedenis.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerugDag {
    pub dag: String,
    pub berichten: i64,
    pub van: String,
    pub tot: String,
    /// aantal spelers/eenheden
    pub uids: i64,
}

/// Apparaatprofiel: instellingen die ATAK bij elke verbinding van de server ophaalt
/// (`/Marti/api/device/profile/connection`) en bij inschrijven. `username`/`uid` = `*` voor iedereen;
/// voorrang: iedereen < gebruiker < telefoon (uid) < gebruiker + telefoon.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiel {
    pub username: String,
    pub uid: String,
    /// Leeg = niet aanpassen.
    pub callsign: String,
    /// ATAK-teamkleur (`Blue`, `Red`, …; Nederlands mag: `Blauw`).
    pub team: String,
    /// `Team Member`, `Team Lead`, `HQ`, `Sniper`, `Medic`, `Forward Observer`, `RTO`, `K9`.
    pub rol: String,
    /// Eigen ATAK-instellingen: sleutel → waarde (`true`/`false` wordt Boolean).
    pub opties: std::collections::BTreeMap<String, String>,
    pub gewijzigd: String,
}

/// Antwoord van `POST /api/koppel`: een koppelcode met alles om een telefoon te verbinden.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Koppeling {
    pub username: String,
    /// Eenmalige code: werkt als wachtwoord bij inschrijven en in de link.
    pub code: String,
    /// Verloopt (RFC 3339).
    pub verloopt: String,
    pub keer: i64,
    pub server: String,
    pub poort: String,
    /// `tak://com.atakmap.app/enroll?...` met de code (QR in ATAK of tikken op Android).
    pub atak_qr: String,
    /// "SkirmTAK,host,8089,SSL" (QR in iTAK).
    pub itak_qr: String,
    /// Openbare pagina om door te sturen: https://server/koppel/<code>.
    pub link: String,
    /// Inschrijven via QR werkt zonder vooraf geïnstalleerde CA alleen met een publiek certificaat op 8446.
    pub publiek_cert: bool,
    /// `mumble://naam@server:poort/?title=SkirmTAK&version=1.2.0` (Mumla/Mumble), als de spraakserver aan staat.
    #[serde(default)]
    pub mumble: Option<String>,
}

/// `POST /api/koppel`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KoppelVraag {
    /// Leeg = jezelf; een ander alleen als beheerder.
    pub username: String,
    /// Geldig (uren), standaard 24.
    pub uren: Option<i64>,
    /// Aantal keer te gebruiken, standaard 3.
    pub keer: Option<i64>,
}

/// Antwoord bij aanmaken/wachtwoord resetten: wachtwoord en inschrijflinks, één keer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    /// `tak://com.atakmap.app/enroll?...` (als QR-code te scannen in ATAK).
    pub quick_connect: String,
    /// QR-tekst voor iTAK ("naam,host,poort,SSL").
    pub itak_qr: String,
    pub welcome: String,
}

/// Ontvanger van een bericht vanuit de webapp of REST-API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "to", rename_all = "snake_case")]
pub enum Target {
    #[default]
    All,
    /// Iedereen in een TAK-groep (bijv. `Blauw`).
    Group { group: String },
    /// Eén telefoon (privé).
    Callsign { callsign: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    #[serde(flatten)]
    pub target: Target,
    pub text: String,
    /// Afzendernaam in ATAK; standaard `HQ`.
    #[serde(default)]
    pub sender: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkerRequest {
    /// Leeg = nieuwe uid.
    #[serde(default)]
    pub uid: Option<String>,
    pub name: String,
    /// CoT-type, bijv. `a-h-G` (vijand), `a-f-G` (eigen), `b-m-p-s-m` (spot), `b-m-p-w-GOTO` (waypoint).
    pub cot_type: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub remarks: String,
    /// Geldigheid in seconden (standaard een dag).
    #[serde(default)]
    pub stale_s: Option<i64>,
    #[serde(flatten)]
    pub target: Target,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmergencyRequest {
    /// `Ring The Bell`, `911 Alert`, `In Contact`, `Geo-fence Breached`.
    pub kind: String,
    pub text: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub cancel: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteRequest {
    pub uid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiToken {
    pub name: String,
    pub created: String,
}

/// Antwoord van `PUT /api/config`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigSaved {
    pub restart_needed: bool,
    pub message: String,
}

// ======================= installatiewizard =======================

/// `GET /api/setup`: moet de installatie nog gebeuren?
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupInfo {
    pub needed: bool,
    /// Voorstel (huidige instellingen) om in de wizard te tonen.
    pub hostname: String,
    pub organization: String,
    pub fields: Vec<Field>,
}

/// `POST /api/setup`: alles in één keer, alleen zolang er geen beheerder is en met de installatiecode.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SetupRequest {
    /// Eenmalige code uit het serverlog / `data/installatiecode`.
    pub code: String,
    pub hostname: String,
    pub organization: String,
    pub admin_username: String,
    pub admin_password: String,
    pub public_view: bool,
    pub public_delay_s: u64,
    pub pmr_enabled: bool,
    pub pmr_source: String,
    pub fields: Vec<Field>,
    /// Spelers die meteen aangemaakt worden (wachtwoord leeg = server kiest).
    pub players: Vec<NewUser>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupDone {
    /// Sessie van de nieuwe beheerder (ook als cookie gezet).
    pub token: String,
    pub players: BulkResult,
    pub restart_needed: bool,
}

/// `POST /api/users/bulk`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BulkResult {
    pub created: Vec<Credentials>,
    pub errors: Vec<String>,
}

/// `GET /api/pmr/status`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PmrStatus {
    pub enabled: bool,
    pub source: String,
    pub running: bool,
    pub error: Option<String>,
    /// (kanaal, open, niveau dB)
    pub channels: Vec<(u8, bool, f32)>,
    /// Wie er nu vanuit Mumble uitzendt op de portofoon.
    #[serde(default)]
    pub zender: Option<String>,
}

// ======================= team: skirmkalender, datumprikker, carpool =======================

/// Keuzes in de datumprikker (beschikbaarheid), met gewicht voor de score.
pub const BESCHIKBAAR: [(&str, &str, f32); 4] = [("voorkeur", "⭐ voorkeur", 1.5), ("kan", "✅ kan", 1.0), ("misschien", "❔ misschien", 0.4), ("nee", "❌ kan niet", -1.0)];
/// Antwoorden bij een bevestigde skirm.
pub const AANMELDING: [(&str, &str); 3] = [("ja", "✅ ik ga"), ("misschien", "❔ misschien"), ("nee", "❌ ik ga niet")];

/// Een skirm(datum): opgehaald van de website van een veld of met de hand toegevoegd.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Skirm {
    pub id: i64,
    /// Slug van het kaartpakket van het veld (als dat er is).
    pub veld: Option<String>,
    /// Naam van het veld/de plek.
    pub locatie: String,
    pub titel: String,
    /// Lokale tijd (Europe/Amsterdam), `YYYY-MM-DDTHH:MM`.
    pub start: String,
    pub eind: Option<String>,
    /// Entree in euro.
    pub prijs: Option<f64>,
    /// Beschikbaarheid volgens het veld, bijv. "12 vrij" of "vol".
    pub plekken: Option<String>,
    /// Inschrijfpagina bij het veld.
    pub url: Option<String>,
    /// `handmatig`, `skirmincontrol`, `onecheckin`, `woocommerce` of `regel`.
    pub bron: String,
    /// `agenda` (alleen in de veldenagenda), `kandidaat` (in de datumprikker), `bevestigd` of `afgelast`.
    pub status: String,
    pub notitie: String,
    pub voorgesteld_door: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub stemmen: Vec<SkirmStem>,
    pub rijders: Vec<Rijder>,
    /// Score uit de datumprikker (som van de gewichten).
    pub score: f32,
    /// Afwijkende veiligheidsregels van dit veld (joule, BB-gewicht), als die bekend zijn.
    pub regels: Option<VeldRegels>,
}

/// Veiligheidsregels van een veld die afwijken van de gewone NAB-regels (bijv. Combat City: max 0,25 g BB's).
/// Per veld opgeslagen (op de korte locatienaam), dus ze gelden voor elke skirm op dat veld.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VeldRegels {
    /// Korte locatienaam (deel voor de eerste komma), de sleutel.
    pub locatie: String,
    /// Maximaal BB-gewicht in gram.
    pub max_bb: Option<f64>,
    /// Maximale energie in joule.
    pub max_joule: Option<f64>,
    /// Vrije tekst, bijv. "geen full-auto binnen" of "alleen bio-BB's".
    pub tekst: String,
    pub door: String,
}

impl VeldRegels {
    /// Iets ingevuld? Dan wijkt het veld af van NAB en tonen we een waarschuwing.
    pub fn afwijkend(&self) -> bool {
        self.max_bb.is_some() || self.max_joule.is_some() || !self.tekst.trim().is_empty()
    }

    /// Korte samenvatting, bijv. "max 0,25 g BB · max 1,2 J · geen full-auto".
    pub fn samenvatting(&self, en: bool) -> String {
        let komma = |x: f64| {
            let s = format!("{x}");
            if en { s } else { s.replace('.', ",") }
        };
        let mut d = vec![];
        if let Some(b) = self.max_bb {
            d.push(format!("max {} g BB", komma(b)));
        }
        if let Some(j) = self.max_joule {
            d.push(format!("max {} J", komma(j)));
        }
        if !self.tekst.trim().is_empty() {
            d.push(self.tekst.trim().to_string());
        }
        d.join(" · ")
    }
}

/// Korte locatienaam: het deel voor de eerste komma ("Combat City, Spijkenisse" → "Combat City").
pub fn korte_locatie(locatie: &str) -> String {
    locatie.split(',').next().unwrap_or(locatie).trim().to_string()
}

/// Slimme datuminvoer: `20270101`, `2027-1-1`, `1-1-2027`, `01012027` of `1-1` (dit of volgend jaar) → `2027-01-01`.
/// `vandaag` is `(jaar, maand, dag)` en is nodig voor invoer zonder jaar.
pub fn slimme_datum(invoer: &str, vandaag: (i32, u32, u32)) -> Option<String> {
    let s = invoer.trim();
    let geldig = |j: i32, m: u32, d: u32| -> Option<String> {
        let dagen = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if (j % 4 == 0 && j % 100 != 0) || j % 400 == 0 => 29,
            2 => 28,
            _ => return None,
        };
        ((1900..=2200).contains(&j) && (1..=dagen).contains(&d)).then(|| format!("{j:04}-{m:02}-{d:02}"))
    };
    if s.chars().all(|c| c.is_ascii_digit()) {
        return match s.len() {
            8 if s.starts_with("19") || s.starts_with("20") => geldig(s[0..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?),
            8 => geldig(s[4..8].parse().ok()?, s[2..4].parse().ok()?, s[0..2].parse().ok()?),
            6 => geldig(2000 + s[4..6].parse::<i32>().ok()?, s[2..4].parse().ok()?, s[0..2].parse().ok()?),
            4 => zonder_jaar(s[0..2].parse().ok()?, s[2..4].parse().ok()?, vandaag, &geldig),
            _ => None,
        };
    }
    let delen: Vec<&str> = s.split(['-', '/', '.', ' ']).filter(|x| !x.is_empty()).collect();
    let n: Vec<u32> = delen.iter().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match (n.as_slice(), delen.first().map(|x| x.len())) {
        ([j, m, d], Some(4)) => geldig(*j as i32, *m, *d),
        ([d, m, j], _) if *j >= 1900 => geldig(*j as i32, *m, *d),
        ([d, m, j], _) if *j < 100 => geldig(2000 + *j as i32, *m, *d),
        ([d, m], _) => zonder_jaar(*d, *m, vandaag, &geldig),
        _ => None,
    }
}

fn zonder_jaar(d: u32, m: u32, vandaag: (i32, u32, u32), geldig: &dyn Fn(i32, u32, u32) -> Option<String>) -> Option<String> {
    // al geweest dit jaar? dan volgend jaar
    let jaar = if (m, d) < (vandaag.1, vandaag.2) { vandaag.0 + 1 } else { vandaag.0 };
    geldig(jaar, m, d)
}

/// Slimme tijdinvoer: `1500` → `15:00`, `930` → `09:30`, `15` → `15:00`, `15.30`/`15:30`/`15u30` → `15:30`.
/// Leeg blijft leeg.
pub fn slimme_tijd(invoer: &str) -> Option<String> {
    let s = invoer.trim();
    if s.is_empty() {
        return Some(String::new());
    }
    let (u, m): (u32, u32) = if s.chars().all(|c| c.is_ascii_digit()) {
        match s.len() {
            1 | 2 => (s.parse().ok()?, 0),
            3 => (s[0..1].parse().ok()?, s[1..3].parse().ok()?),
            4 => (s[0..2].parse().ok()?, s[2..4].parse().ok()?),
            _ => return None,
        }
    } else {
        let (a, b) = s.split_once([':', '.', 'u', 'h'])?;
        (a.trim().parse().ok()?, if b.trim().is_empty() { 0 } else { b.trim().parse().ok()? })
    };
    (u < 24 && m < 60).then(|| format!("{u:02}:{m:02}"))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirmStem {
    pub username: String,
    /// `voorkeur`, `kan`, `misschien` of `nee`.
    pub beschikbaar: Option<String>,
    /// `ja`, `misschien` of `nee` (bij een bevestigde skirm).
    pub aanmelding: Option<String>,
    /// Heeft zich bij het veld ingeschreven (en betaald).
    pub ingeschreven: bool,
    /// Rijdt mee met deze bestuurder.
    pub rijdt_mee: Option<String>,
    pub opmerking: String,
}

/// Iemand die rijdt, met vrije plekken.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rijder {
    pub username: String,
    pub plekken: u32,
    /// Vertrekplaats en -tijd, vrije tekst.
    pub vertrek: String,
}

/// `GET /api/team`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeamOverzicht {
    pub skirms: Vec<Skirm>,
    /// Teamleden (gebruikers zonder kijkrol).
    pub leden: Vec<String>,
    /// Wanneer de veldenagenda's voor het laatst zijn opgehaald, en per bron het resultaat.
    pub opgehaald: Option<String>,
    pub bronnen: Vec<SkirmBron>,
    /// Deellink voor WhatsApp (zonder inloggen; niet voor kijkers).
    pub deellink: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirmBron {
    pub naam: String,
    pub aantal: usize,
    pub fout: Option<String>,
}

/// `POST /api/team/skirms`: zelf een datum toevoegen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirmNieuw {
    pub veld: Option<String>,
    pub locatie: String,
    pub titel: String,
    pub start: String,
    pub eind: Option<String>,
    pub prijs: Option<f64>,
    pub url: Option<String>,
    pub notitie: String,
    /// Afwijkende veiligheidsregels van het veld (worden per veld bewaard).
    pub regels: Option<VeldRegels>,
}

/// `POST /api/team/skirms/{id}/stem`: eigen keuze (alleen de velden die meekomen veranderen).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StemVraag {
    /// Lege string = keuze wissen.
    pub beschikbaar: Option<String>,
    pub aanmelding: Option<String>,
    pub ingeschreven: Option<bool>,
    /// Lege string = niet meer meerijden.
    pub rijdt_mee: Option<String>,
    pub opmerking: Option<String>,
}

/// `POST /api/team/skirms/{id}/rijder`: zelf rijden (0 plekken = niet meer rijden).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RijderVraag {
    pub plekken: u32,
    pub vertrek: String,
}

/// `POST /api/team/skirms/{id}/status`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirmStatusVraag {
    pub status: String,
    /// Bij bevestigen: bericht naar alle telefoons (ATAK-chat) en kaartpakket van het veld klaarzetten.
    pub melden: bool,
}

// ======================= Mission Maker en kaartacties =======================

/// Soorten stappen in een missie. Elke stap verschijnt pas op de kaart als hij aan de beurt is.
pub const MISSIE_SOORTEN: [&str; 6] = ["doel", "poi", "marker", "route", "opfor", "fob"];
/// Soorten routes met hun kleur (ARGB voor ATAK).
pub const ROUTE_SOORTEN: [(&str, u32); 3] = [("aanval", 0xFFE53935), ("verdediging", 0xFF1E88E5), ("escorte", 0xFF43A047)];

/// Een voorbereid tactisch plan: doelen, POI's, markers, routes, verwachte opfor en een voorgestelde FOB,
/// elk op een tijd na de start of met de hand aan te zetten.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Missie {
    pub id: String,
    pub naam: String,
    pub notitie: String,
    /// TAK-groep die de missie ziet; leeg = iedereen.
    pub groep: String,
    /// Starttijd (RFC 3339) als de missie loopt; `None` = niet gestart.
    pub gestart: Option<String>,
    pub stappen: Vec<MissieStap>,
    /// Ingebouwde missie voor losse markers met een timer van de kaart (niet bewerken in de Mission Maker).
    pub kaart: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MissieStap {
    pub id: String,
    /// Een van [`MISSIE_SOORTEN`].
    pub soort: String,
    pub naam: String,
    pub opmerking: String,
    /// Punten (lat, lon): één voor een marker of doel, meer voor een route.
    pub punten: Vec<[f64; 2]>,
    /// Bij een route: een van [`ROUTE_SOORTEN`]. Bij een marker: het CoT-type.
    pub route: String,
    /// Minuten na de start; `None` = alleen met de hand.
    pub na_min: Option<u32>,
    /// Hoe lang hij blijft staan (minuten); `None` = tot het einde van de missie.
    pub duur_min: Option<u32>,
    /// Met de hand aangezet.
    pub hand: bool,
    /// Afgerond (bij een doel: het volgende doel wordt het huidige).
    pub klaar: bool,
    /// Bij een marker van de kaart: `enkel`, `vasthouden` of `start-eind` (alleen voor de tekst).
    pub timer: String,
    /// Wie hem plaatste (kaartmarkers).
    pub door: String,
}

impl MissieStap {
    /// Staat deze stap nu op de kaart? `min` = minuten sinds de start van de missie (`None` = niet gestart).
    pub fn actief(&self, min: Option<f64>) -> bool {
        let Some(min) = min else { return false };
        if self.klaar {
            return false;
        }
        if self.hand {
            return true;
        }
        let Some(na) = self.na_min else { return false };
        let na = na as f64;
        min >= na && self.duur_min.is_none_or(|d| min < na + d as f64)
    }
}

impl Missie {
    /// Het huidige doel: het laatste actieve doel in de volgorde van de missie.
    /// `min` = minuten sinds de start (`None` als de missie niet loopt).
    pub fn huidig_doel(&self, min: Option<f64>) -> Option<&MissieStap> {
        self.stappen.iter().filter(|s| s.soort == "doel" && s.actief(min)).last()
    }
}

/// `GET /api/missies/status`: wat er nu voor deze speler op de kaart staat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MissieLopend {
    pub id: String,
    pub naam: String,
    pub gestart: Option<String>,
    /// Alleen de stappen die nu actief zijn (het plan zelf blijft geheim tot het nodig is).
    pub actief: Vec<MissieStap>,
    pub doel: Option<MissieStap>,
    /// Aantal stappen dat nog komt (zonder te zeggen wat).
    pub nog: usize,
}

/// `POST /api/me/marker`: een speler zet een marker of pingt een plek.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpelerMarker {
    pub naam: String,
    pub cot_type: String,
    pub lat: f64,
    pub lon: f64,
    pub opmerking: String,
    /// `team` (eigen groepen), `iedereen` of `dichtbij`.
    pub naar: String,
    /// Straal in meters bij `dichtbij` (standaard 250).
    pub straal_m: Option<f64>,
    /// Ook een chatbericht met de positie sturen (ping).
    pub ping: bool,
    /// Timer: `""` (geen), `enkel`, `vasthouden` of `start-eind`.
    pub timer: String,
    /// Minuten tot hij verschijnt (bij `start-eind`).
    pub over_min: u32,
    /// Hoe lang hij blijft staan (minuten).
    pub duur_min: u32,
}

/// `POST /api/me/route`: route- of flanklijn tekenen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpelerRoute {
    pub naam: String,
    /// Een van [`ROUTE_SOORTEN`].
    pub soort: String,
    pub punten: Vec<[f64; 2]>,
    /// `team` of `iedereen`.
    pub naar: String,
    /// Hoe lang hij blijft staan (minuten, standaard 60).
    pub duur_min: u32,
}

/// `POST /api/me/sos`: snel het team waarschuwen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpelerSos {
    /// `vuur` (onder vuur/onderdrukt) of `geraakt`.
    pub soort: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub intrekken: bool,
}

#[cfg(test)]
mod ian_tests {
    use super::*;

    #[test]
    fn slimme_datum_en_tijd() {
        let v = (2026, 12, 25);
        assert_eq!(slimme_datum("20270101", v).as_deref(), Some("2027-01-01"));
        assert_eq!(slimme_datum("2027-1-1", v).as_deref(), Some("2027-01-01"));
        assert_eq!(slimme_datum("1-1-2027", v).as_deref(), Some("2027-01-01"));
        assert_eq!(slimme_datum("01012027", v).as_deref(), Some("2027-01-01"));
        assert_eq!(slimme_datum("140227", v).as_deref(), Some("2027-02-14"));
        assert_eq!(slimme_datum("1/1", v).as_deref(), Some("2027-01-01"));
        assert_eq!(slimme_datum("31-12", v).as_deref(), Some("2026-12-31"));
        assert_eq!(slimme_datum("2027-02-30", v), None);
        assert_eq!(slimme_datum("hallo", v), None);
        assert_eq!(slimme_tijd("1500").as_deref(), Some("15:00"));
        assert_eq!(slimme_tijd("930").as_deref(), Some("09:30"));
        assert_eq!(slimme_tijd("9").as_deref(), Some("09:00"));
        assert_eq!(slimme_tijd("15.30").as_deref(), Some("15:30"));
        assert_eq!(slimme_tijd("15u").as_deref(), Some("15:00"));
        assert_eq!(slimme_tijd("").as_deref(), Some(""));
        assert_eq!(slimme_tijd("2500"), None);
    }

    #[test]
    fn missiestappen_op_tijd() {
        let s = MissieStap { soort: "doel".into(), na_min: Some(10), duur_min: Some(5), ..Default::default() };
        assert!(!s.actief(None));
        assert!(!s.actief(Some(9.9)));
        assert!(s.actief(Some(10.0)));
        assert!(!s.actief(Some(15.0)));
        let hand = MissieStap { soort: "doel".into(), hand: true, ..Default::default() };
        assert!(hand.actief(Some(0.0)));
        let m = Missie { stappen: vec![MissieStap { id: "a".into(), na_min: Some(0), ..s.clone() }, MissieStap { id: "b".into(), na_min: Some(12), duur_min: None, ..s }], ..Default::default() };
        assert_eq!(m.huidig_doel(Some(1.0)).map(|s| s.id.as_str()), Some("a"));
        assert_eq!(m.huidig_doel(Some(13.0)).map(|s| s.id.as_str()), Some("b"));
    }

    #[test]
    fn regels_samenvatting() {
        let r = VeldRegels { max_bb: Some(0.25), max_joule: Some(1.2), ..Default::default() };
        assert!(r.afwijkend());
        assert_eq!(r.samenvatting(false), "max 0,25 g BB · max 1,2 J");
        assert!(!VeldRegels::default().afwijkend());
        assert_eq!(korte_locatie("Combat City, Spijkenisse"), "Combat City");
    }
}

//! Verbindingspakketten (data package .zip) voor ATAK/WinTAK: server, truststore en clientcertificaat
//! in één bestand. Openen in ATAK (Import Manager) en de telefoon is verbonden — zonder inschrijving.
//! Daarnaast de "quick connect"-link voor inschrijven met gebruikersnaam/wachtwoord (QR-code).

use crate::cot::esc;
use crate::App;
use skirmtak_api::i18n::vertaal;
use std::io::Write;
use zip::write::SimpleFileOptions;

/// Nederlandse PDOK luchtfoto (Kadaster, gratis zonder API-key).
const PDOK_LUCHTFOTO_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<customMapSource>
    <name>NL - PDOK Luchtfoto (8 cm)</name>
    <minZoom>6</minZoom>
    <maxZoom>19</maxZoom>
    <tileType>JPG</tileType>
    <tileUpdate>None</tileUpdate>
    <url>https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0/Actueel_orthoHR/EPSG:3857/{$z}/{$x}/{$y}.jpeg</url>
    <backgroundColor>#000000</backgroundColor>
</customMapSource>
"#;

/// Nederlandse PDOK BRT topografische kaart (Kadaster, gratis zonder API-key).
const PDOK_BRT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<customMapSource>
    <name>NL - PDOK BRT Kaart</name>
    <minZoom>6</minZoom>
    <maxZoom>19</maxZoom>
    <tileType>PNG</tileType>
    <tileUpdate>None</tileUpdate>
    <url>https://service.pdok.nl/brt/achtergrondkaart/wmts/v2_0/standaard/EPSG:3857/{$z}/{$x}/{$y}.png</url>
    <backgroundColor>#000000</backgroundColor>
</customMapSource>
"#;

/// Europese/wereldwijde topografische kaart met hoogtelijnen (OpenTopoMap, geen API-key).
const OPENTOPOMAP_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<customMapSource>
    <name>EU - OpenTopoMap</name>
    <minZoom>0</minZoom>
    <maxZoom>17</maxZoom>
    <tileType>PNG</tileType>
    <tileUpdate>None</tileUpdate>
    <url>https://tile.opentopomap.org/{$z}/{$x}/{$y}.png</url>
    <backgroundColor>#000000</backgroundColor>
</customMapSource>
"#;

/// Wereldwijde satellietkaart (Esri World Imagery, geen API-key; handig voor events buiten NL).
const ESRI_IMAGERY_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<customMapSource>
    <name>World - Esri Satellite</name>
    <minZoom>0</minZoom>
    <maxZoom>19</maxZoom>
    <tileType>JPG</tileType>
    <tileUpdate>None</tileUpdate>
    <url>https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{$z}/{$y}/{$x}</url>
    <backgroundColor>#000000</backgroundColor>
</customMapSource>
"#;

/// Wereldwijde topografische kaart (Esri World Topo, geen API-key).
const ESRI_TOPO_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<customMapSource>
    <name>World - Esri Topo</name>
    <minZoom>0</minZoom>
    <maxZoom>19</maxZoom>
    <tileType>JPG</tileType>
    <tileUpdate>None</tileUpdate>
    <url>https://server.arcgisonline.com/ArcGIS/rest/services/World_Topo_Map/MapServer/tile/{$z}/{$y}/{$x}</url>
    <backgroundColor>#000000</backgroundColor>
</customMapSource>
"#;

/// Slimme Nederlandse/airsoft standaardvoorkeuren (metrisch + dynamisch GPS voor betere accu).
fn default_atak_prefs() -> &'static str {
    r#"<entry key="rab_units" class="class java.lang.String">0</entry><entry key="alt_unit_pref" class="class java.lang.String">1</entry><entry key="speed_unit_pref" class="class java.lang.String">0</entry><entry key="locationReportingStrategy" class="class java.lang.String">Dynamic</entry>"#
}

fn manifest(uid: &str, name: &str, entries: &[&str]) -> String {
    let contents: String =
        entries.iter().map(|e| format!(r#"<Content ignore="false" zipEntry="{}"/>"#, esc(e))).collect();
    format!(
        r#"<MissionPackageManifest version="2"><Configuration><Parameter name="uid" value="{uid}"/><Parameter name="name" value="{name}"/><Parameter name="onReceiveDelete" value="true"/></Configuration><Contents>{contents}</Contents></MissionPackageManifest>"#,
        name = esc(name)
    )
}

// ATAK gebruikt globale API-poorten, los van de CoT-verbinding.
fn api_ports(marti: &str, enrollment: &str) -> String {
    let mut xml = String::new();
    for (key, addr) in [("apiSecureServerPort", marti), ("apiCertEnrollmentPort", enrollment)] {
        if let Some(port) = addr.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).filter(|p| *p != 0) {
            xml.push_str(&format!(r#"<entry key="{key}" class="class java.lang.String">{port}</entry>"#));
        }
    }
    xml
}

fn prefs(desc: &str, connect: &str, p12_pw: &str, client_p12: Option<&str>, enroll: bool, update_url: &str, ports: &str) -> String {
    let mut stream = format!(
        r#"<entry key="count" class="class java.lang.Integer">1</entry><entry key="description0" class="class java.lang.String">{d}</entry><entry key="enabled0" class="class java.lang.Boolean">true</entry><entry key="connectString0" class="class java.lang.String">{c}</entry>"#,
        d = esc(desc),
        c = esc(connect)
    );
    if enroll {
        stream.push_str(&format!(
            r#"<entry key="caLocation0" class="class java.lang.String">cert/truststore.p12</entry><entry key="caPassword0" class="class java.lang.String">{pw}</entry><entry key="enrollForCertificateWithTrust0" class="class java.lang.Boolean">true</entry><entry key="useAuth0" class="class java.lang.Boolean">true</entry><entry key="cacheCreds0" class="class java.lang.String">Cache credentials</entry>"#,
            pw = esc(p12_pw)
        ));
    }
    let client = client_p12
        .map(|c| {
            format!(
                r#"<entry key="certificateLocation" class="class java.lang.String">cert/{c}</entry><entry key="clientPassword" class="class java.lang.String">{pw}</entry>"#,
                c = esc(c),
                pw = esc(p12_pw)
            )
        })
        .unwrap_or_default();
    format!(
        r#"<?xml version='1.0' standalone='yes'?><preferences><preference version="1" name="cot_streams">{stream}</preference><preference version="1" name="com.atakmap.app_preferences"><entry key="displayServerConnectionWidget" class="class java.lang.Boolean">true</entry><entry key="deviceProfileEnableOnConnect" class="class java.lang.Boolean">true</entry><entry key="caLocation" class="class java.lang.String">cert/truststore.p12</entry><entry key="caPassword" class="class java.lang.String">{pw}</entry>{defaults}{client}{update}</preference></preferences>"#,
        pw = esc(p12_pw),
        defaults = format_args!("{}{ports}", default_atak_prefs()),
        update = update_prefs(update_url, p12_pw)
    )
}

/// Plugin-updateserver van skirmtak aanzetten (ATAK: Plugins → ⚙ → Update Server); truststore uit het pakket.
fn update_prefs(url: &str, p12_pw: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    format!(
        r#"<entry key="appMgmtEnableUpdateServer" class="class java.lang.Boolean">true</entry><entry key="repoStartupSync" class="class java.lang.Boolean">true</entry><entry key="atakUpdateServerUrl" class="class java.lang.String">{u}</entry><entry key="updateServerCaLocation" class="class java.lang.String">/storage/emulated/0/atak/cert/truststore.p12</entry><entry key="updateServerCaPassword" class="class java.lang.String">{pw}</entry>"#,
        u = esc(url),
        pw = esc(p12_pw)
    )
}

fn zip(files: &[(&str, &[u8])]) -> anyhow::Result<Vec<u8>> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = SimpleFileOptions::default();
    for (name, data) in files {
        z.start_file(*name, o)?;
        z.write_all(data)?;
    }
    Ok(z.finish()?.into_inner())
}

fn tls_port(app: &App) -> String {
    app.cfg.listen.cot_tls.rsplit(':').next().unwrap_or("8089").to_string()
}

/// Pakket met een nieuw clientcertificaat voor `username` (wordt in de database vastgelegd en is in te trekken).
pub fn connection_package(app: &App, username: &str) -> anyhow::Result<Vec<u8>> {
    let pw = &app.cfg.ca.p12_password;
    let issued = app.ca.issue_client(&app.db, username)?;
    let client = app.ca.client_p12(&issued, pw, username)?;
    let trust = app.ca.truststore_p12(pw)?;
    let p12_name = format!("{username}.p12");
    let connect = format!("{}:{}:ssl", app.cfg.hostname, tls_port(app));
    let ports = api_ports(&app.cfg.listen.marti, &app.cfg.listen.enroll);
    let pref = prefs(&format!("SkirmTAK ({})", app.cfg.hostname), &connect, pw, Some(&p12_name), false, &crate::plugins::update_url(app), &ports);
    let entries = [
        "certs/config.pref".to_string(),
        "certs/truststore.p12".into(),
        format!("certs/{p12_name}"),
        "mapsources/PDOK_Luchtfoto_8cm.xml".into(),
        "mapsources/PDOK_BRT_Kaart.xml".into(),
        "mapsources/OpenTopoMap.xml".into(),
        "mapsources/Esri_World_Imagery.xml".into(),
        "mapsources/Esri_World_Topo.xml".into(),
    ];
    let man = manifest(&uuid::Uuid::new_v4().to_string(), &format!("skirmtak-{username}"), &entries.iter().map(String::as_str).collect::<Vec<_>>());
    zip(&[
        ("MANIFEST/manifest.xml", man.as_bytes()),
        ("certs/config.pref", pref.as_bytes()),
        ("certs/truststore.p12", &trust),
        (&format!("certs/{p12_name}"), &client),
        ("mapsources/PDOK_Luchtfoto_8cm.xml", PDOK_LUCHTFOTO_XML.as_bytes()),
        ("mapsources/PDOK_BRT_Kaart.xml", PDOK_BRT_XML.as_bytes()),
        ("mapsources/OpenTopoMap.xml", OPENTOPOMAP_XML.as_bytes()),
        ("mapsources/Esri_World_Imagery.xml", ESRI_IMAGERY_XML.as_bytes()),
        ("mapsources/Esri_World_Topo.xml", ESRI_TOPO_XML.as_bytes()),
    ])
}

/// iTAK-pakket (iPhone/iPad): config.pref en de twee .p12-bestanden in de root van de zip, zonder MANIFEST.
/// Openen: deel de zip naar iTAK (Bestanden → delen → iTAK), of iTAK → Settings → Network → Servers → + →
/// Upload Server Package. De paden `cert/...` in de prefs zoekt iTAK op bestandsnaam op.
pub fn itak_package(app: &App, username: &str) -> anyhow::Result<Vec<u8>> {
    let pw = &app.cfg.ca.p12_password;
    let issued = app.ca.issue_client(&app.db, username)?;
    let client = app.ca.client_p12(&issued, pw, username)?;
    let trust = app.ca.truststore_p12(pw)?;
    let p12_name = format!("{username}.p12");
    let connect = format!("{}:{}:ssl", app.cfg.hostname, tls_port(app));
    let pref = prefs(&format!("SkirmTAK ({})", app.cfg.hostname), &connect, pw, Some(&p12_name), false, "", "");
    zip(&[("config.pref", pref.as_bytes()), ("truststore.p12", &trust), (&p12_name, &client)])
}

/// Pakket zonder clientcertificaat: ATAK schrijft zichzelf in met gebruikersnaam en wachtwoord.
pub fn enrollment_package(app: &App) -> anyhow::Result<Vec<u8>> {
    let pw = &app.cfg.ca.p12_password;
    let trust = app.ca.truststore_p12(pw)?;
    let connect = format!("{}:{}:ssl", app.cfg.hostname, tls_port(app));
    let ports = api_ports(&app.cfg.listen.marti, &app.cfg.listen.enroll);
    let pref = prefs(&format!("SkirmTAK ({})", app.cfg.hostname), &connect, pw, None, true, &crate::plugins::update_url(app), &ports);
    let man = manifest(
        &uuid::Uuid::new_v4().to_string(),
        vertaal(app.cfg.en(), "skirmtak-inschrijven"),
        &[
            "certs/config.pref",
            "certs/truststore.p12",
            "mapsources/PDOK_Luchtfoto_8cm.xml",
            "mapsources/PDOK_BRT_Kaart.xml",
            "mapsources/OpenTopoMap.xml",
            "mapsources/Esri_World_Imagery.xml",
            "mapsources/Esri_World_Topo.xml",
        ],
    );
    zip(&[
        ("MANIFEST/manifest.xml", man.as_bytes()),
        ("certs/config.pref", pref.as_bytes()),
        ("certs/truststore.p12", &trust),
        ("mapsources/PDOK_Luchtfoto_8cm.xml", PDOK_LUCHTFOTO_XML.as_bytes()),
        ("mapsources/PDOK_BRT_Kaart.xml", PDOK_BRT_XML.as_bytes()),
        ("mapsources/OpenTopoMap.xml", OPENTOPOMAP_XML.as_bytes()),
        ("mapsources/Esri_World_Imagery.xml", ESRI_IMAGERY_XML.as_bytes()),
        ("mapsources/Esri_World_Topo.xml", ESRI_TOPO_XML.as_bytes()),
    ])
}

/// Quick-connect-link voor ATAK/iTAK (als QR-code te scannen). Werkt alleen als de inschrijfpoort een
/// certificaat heeft dat de telefoon vertrouwt (`ca.public_cert`), of de CA al geïnstalleerd is.
pub fn quick_connect(app: &App, username: &str, password: &str) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect()
    };
    format!("tak://com.atakmap.app/enroll?host={}&username={}&token={}", enc(&app.cfg.hostname), enc(username), enc(password))
}

/// iTAK-variant: "naam,host,poort,SSL" als QR-tekst (iTAK: Settings → Network → Servers → + → Scan QR).
/// Daarna vraagt iTAK gebruikersnaam en wachtwoord (of koppelcode) en schrijft zich in op 8446.
pub fn itak_qr(app: &App) -> String {
    // geen komma's in de naam: iTAK splitst op komma
    format!("SkirmTAK,{},{},SSL", app.cfg.hostname, tls_port(app))
}

pub fn tls_poort(app: &App) -> String {
    tls_port(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdok_kaarten_en_metrische_defaults() {
        let ports = api_ports("0.0.0.0:18443", "[::]:18446");
        let pref = prefs("SkirmTAK", "tak.example.org:8089:ssl", "pw", None, true, "", &ports);
        assert!(pref.contains(r#"key="apiSecureServerPort" class="class java.lang.String">18443</entry>"#));
        assert!(pref.contains(r#"key="apiCertEnrollmentPort" class="class java.lang.String">18446</entry>"#));
        assert!(pref.contains(r#"key="rab_units""#));
        assert!(pref.contains(r#"key="alt_unit_pref""#));
        assert!(pref.contains(r#"key="speed_unit_pref""#));
        assert!(pref.contains(r#"Dynamic"#));
        assert!(PDOK_LUCHTFOTO_XML.contains("service.pdok.nl"));
        assert!(PDOK_BRT_XML.contains("service.pdok.nl"));
        assert!(OPENTOPOMAP_XML.contains("tile.opentopomap.org"));
        assert!(ESRI_IMAGERY_XML.contains("arcgisonline.com"));
        assert!(ESRI_TOPO_XML.contains("arcgisonline.com"));
    }
}

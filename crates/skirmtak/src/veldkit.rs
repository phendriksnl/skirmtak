//! Kaartpakketten per veld: één ATAK-data package (.zip) met
//! - offline luchtfoto (PDOK 8 cm, MBTiles, door de server opgehaald en bewaard),
//! - de geprinte veldkaart als overlay (KMZ met `gx:LatLonQuad`),
//! - objecten, spawns en veldgrens (KML),
//! - PDOK-kaartbronnen voor online gebruik.
//!
//! Volledige veldkits staan in `kaarten/velden/<slug>/veld.toml` (zie docs/KAARTEN.md); voor de andere velden
//! uit `kaarten/velden.geojson` is er een basiskit met grens (als die bekend is) en luchtfoto.

use crate::cot::esc;
use skirmtak_api::i18n::{vertaal, vertaalf};
use skirmtak_api::{KaartKit, Luchtfoto};
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use zip::write::SimpleFileOptions;

#[derive(rust_embed::RustEmbed)]
#[folder = "../../kaarten/"]
#[include = "velden/**"]
#[include = "kaartbronnen/*.xml"]
#[include = "velden.geojson"]
struct Bestanden;

/// Kaartbronnen die in elk pakket meegaan (online lagen in ATAK).
const BRONNEN: [&str; 4] = ["pdok-luchtfoto-actueel-8cm.xml", "pdok-luchtfoto-actueel-25cm.xml", "pdok-brt-standaard.xml", "pdok-bgt-standaard.xml"];
const TEGEL_URL: &str = "https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0/Actueel_orthoHR/EPSG:3857/{z}/{x}/{y}.jpeg";

#[derive(Debug, Clone, Deserialize)]
struct VeldToml {
    naam: String,
    #[serde(default)]
    plaats: String,
    uid: String,
    /// id in velden.geojson (die basiskit vervalt dan)
    #[serde(default)]
    id: Option<String>,
    bbox: [f64; 4],
    #[serde(default = "min_z")]
    min_zoom: u8,
    #[serde(default = "max_z")]
    max_zoom: u8,
    #[serde(default)]
    info: String,
    overlay: Option<OverlayToml>,
    objecten: Option<ObjectenToml>,
}
fn min_z() -> u8 {
    14
}
fn max_z() -> u8 {
    20
}

#[derive(Debug, Clone, Deserialize)]
struct OverlayToml {
    bestand: String,
    naam: String,
    quad: [[f64; 2]; 4],
    #[serde(default)]
    bron: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ObjectenToml {
    bestand: String,
    #[serde(default)]
    bron: String,
}

#[derive(Debug, Clone)]
pub struct Kit {
    pub slug: String,
    pub naam: String,
    pub plaats: String,
    pub uid: String,
    pub bbox: [f64; 4],
    pub min_zoom: u8,
    pub max_zoom: u8,
    pub info: String,
    overlay: Option<(OverlayToml, Vec<u8>)>,
    /// GeoJSON-features (Point/Polygon) met `naam` en `soort`.
    objecten: Vec<serde_json::Value>,
    bronnen: Vec<String>,
    volledig: bool,
}

pub struct Kaarten {
    pub kits: Vec<Kit>,
    dir: PathBuf,
    voortgang: Mutex<HashMap<String, Luchtfoto>>,
    /// Teksten in de pakketten (naam, mappen, LEESMIJ) in het Engels (`language` van de server).
    en: bool,
}

impl Kaarten {
    pub fn new(data_dir: &Path, en: bool) -> Arc<Kaarten> {
        Arc::new(Kaarten { kits: laad_kits(&data_dir.join("velden"), en), dir: data_dir.join("kaarten"), voortgang: Mutex::default(), en })
    }

    pub fn kit(&self, slug: &str) -> Option<&Kit> {
        self.kits.iter().find(|k| k.slug == slug)
    }

    pub fn mbtiles_pad(&self, slug: &str) -> PathBuf {
        self.dir.join(format!("{slug}-luchtfoto.mbtiles"))
    }

    /// Lees één rastertegel (XYZ) uit het bestaande veld-MBTiles-bestand voor offline gebruik in de webapp.
    pub fn tegel(&self, slug: &str, z: u32, x: u32, y: u32) -> Option<Vec<u8>> {
        if z > 22 || slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return None;
        }
        let pad = self.mbtiles_pad(slug);
        if !pad.exists() {
            return None;
        }
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = rusqlite::Connection::open_with_flags(&pad, flags).ok()?;
        let tms = (1u32 << z).checked_sub(1)?.checked_sub(y)?;
        db.query_row(
            "SELECT tile_data FROM tiles WHERE zoom_level = ?1 AND tile_column = ?2 AND tile_row = ?3",
            (z, x, tms),
            |r| r.get::<_, Vec<u8>>(0),
        )
        .ok()
    }

    pub fn overzicht(&self, gepubliceerd: impl Fn(&str) -> Option<String>) -> Vec<KaartKit> {
        let v = self.voortgang.lock().unwrap();
        self.kits
            .iter()
            .map(|k| {
                let pad = self.mbtiles_pad(&k.slug);
                let mut l = v.get(&k.slug).cloned().unwrap_or_default();
                if let Ok(m) = std::fs::metadata(&pad) {
                    l.aanwezig = true;
                    l.bytes = m.len();
                }
                KaartKit {
                    slug: k.slug.clone(),
                    naam: k.naam.clone(),
                    plaats: k.plaats.clone(),
                    volledig: k.volledig,
                    objecten: k.objecten.iter().filter(|o| o["geometry"]["type"] == "Point").count(),
                    overlay: k.overlay.is_some(),
                    lat: (k.bbox[1] + k.bbox[3]) / 2.0,
                    lon: (k.bbox[0] + k.bbox[2]) / 2.0,
                    min_zoom: k.min_zoom,
                    max_zoom: k.max_zoom,
                    luchtfoto: l,
                    gepubliceerd: gepubliceerd(&pakket_naam(k, self.en)),
                }
            })
            .collect()
    }

    /// Luchtfoto voor een veld ophalen (achtergrond); `false` als er al een bezig is.
    pub fn start_luchtfoto(self: &Arc<Self>, slug: &str) -> anyhow::Result<bool> {
        let kit = self.kit(slug).ok_or_else(|| anyhow::anyhow!("onbekend veld {slug}"))?.clone();
        {
            let mut v = self.voortgang.lock().unwrap();
            let e = v.entry(slug.to_string()).or_default();
            if e.bezig {
                return Ok(false);
            }
            *e = Luchtfoto { bezig: true, totaal: tegels(&kit).len() as u32, ..Default::default() };
        }
        let me = self.clone();
        std::thread::Builder::new().name(format!("luchtfoto-{slug}")).spawn(move || {
            let pad = me.mbtiles_pad(&kit.slug);
            let r = maak_mbtiles(&kit, &pad, |klaar| {
                if let Some(e) = me.voortgang.lock().unwrap().get_mut(&kit.slug) {
                    e.klaar = klaar;
                }
            });
            let mut v = me.voortgang.lock().unwrap();
            let e = v.entry(kit.slug.clone()).or_default();
            e.bezig = false;
            match r {
                Ok(n) => tracing::info!("aerial imagery {}: {n} tiles in {}", kit.slug, pad.display()),
                Err(err) => {
                    tracing::warn!("aerial imagery {}: {err:#}", kit.slug);
                    e.fout = Some(format!("{err:#}"));
                }
            }
        })?;
        Ok(true)
    }

    /// Luchtfoto ophalen en wachten (CLI).
    pub fn luchtfoto_nu(&self, slug: &str) -> anyhow::Result<usize> {
        let kit = self.kit(slug).ok_or_else(|| anyhow::anyhow!("onbekend veld {slug}"))?;
        let totaal = tegels(kit).len();
        maak_mbtiles(kit, &self.mbtiles_pad(slug), |i| {
            if i % 100 == 0 {
                eprintln!("  {i}/{totaal} tiles");
            }
        })
    }

    /// Het data package: (bestandsnaam, zip).
    pub fn pakket(&self, slug: &str) -> anyhow::Result<(String, Vec<u8>)> {
        let k = self.kit(slug).ok_or_else(|| anyhow::anyhow!("onbekend veld {slug}"))?;
        let mbtiles = std::fs::read(self.mbtiles_pad(slug)).ok();
        Ok((pakket_naam(k, self.en), bouw_pakket(k, mbtiles.as_deref(), self.en)?))
    }

    /// GeoJSON met de objecten (voor de kaart in de webapp).
    pub fn objecten(&self, slug: &str) -> Option<serde_json::Value> {
        let k = self.kit(slug)?;
        Some(serde_json::json!({"type": "FeatureCollection", "features": k.objecten}))
    }
}

pub fn pakket_naam(k: &Kit, en: bool) -> String {
    vertaalf(en, "kaart-{}.zip", &[&k.slug])
}

/// Bestand van een veldkit: eerst `<data_dir>/velden/<slug>/` (eigen velden van dit team, zonder opnieuw te
/// bouwen), dan de ingebouwde `kaarten/velden/<slug>/`. Zo kan een team ook alleen een veldkaart.png toevoegen
/// aan een ingebouwd veld.
fn kit_bestand(eigen: &Path, slug: &str, bestand: &str) -> Option<Vec<u8>> {
    if bestand.contains("..") || bestand.starts_with('/') {
        return None;
    }
    std::fs::read(eigen.join(slug).join(bestand)).ok().or_else(|| Bestanden::get(&format!("velden/{slug}/{bestand}")).map(|b| b.data.into_owned()))
}

fn laad_kits(eigen: &Path, en: bool) -> Vec<Kit> {
    let mut kits = vec![];
    let mut vervangt = vec![];
    // volledige veldkits: ingebouwd en eigen (map met een veld.toml)
    let mut slugs: Vec<String> = Bestanden::iter()
        .filter_map(|p| p.strip_prefix("velden/").and_then(|r| r.strip_suffix("/veld.toml")).map(str::to_string))
        .collect();
    if let Ok(rd) = std::fs::read_dir(eigen) {
        for e in rd.flatten() {
            let slug = e.file_name().to_string_lossy().to_string();
            if e.path().join("veld.toml").is_file() && !slug.starts_with('.') && !slugs.contains(&slug) {
                slugs.push(slug);
            }
        }
    }
    slugs.sort();
    for slug in slugs {
        let Some(f) = kit_bestand(eigen, &slug, "veld.toml") else { continue };
        let v: VeldToml = match toml::from_str(&String::from_utf8_lossy(&f)) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("field kit {slug}: {e}");
                continue;
            }
        };
        let overlay = v.overlay.clone().and_then(|o| kit_bestand(eigen, &slug, &o.bestand).map(|b| (o, b)));
        let objecten = v
            .objecten
            .as_ref()
            .and_then(|o| kit_bestand(eigen, &slug, &o.bestand))
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|g| g["features"].as_array().cloned())
            .unwrap_or_default();
        let mut bronnen = vec![vertaal(en, "Luchtfoto: Kadaster / Beeldmateriaal.nl (PDOK, CC BY 4.0).").to_string()];
        bronnen.extend(v.overlay.iter().map(|o| o.bron.clone()).filter(|b| !b.is_empty()));
        bronnen.extend(v.objecten.iter().map(|o| o.bron.clone()).filter(|b| !b.is_empty()));
        if let Some(id) = &v.id {
            vervangt.push(id.clone());
        }
        kits.push(Kit {
            slug,
            naam: v.naam,
            plaats: v.plaats,
            uid: v.uid,
            bbox: v.bbox,
            min_zoom: v.min_zoom,
            max_zoom: v.max_zoom.min(21),
            info: v.info,
            overlay,
            objecten,
            bronnen,
            volledig: true,
        });
    }
    // basiskits uit velden.geojson
    let Some(g) = Bestanden::get("velden.geojson").and_then(|b| serde_json::from_slice::<serde_json::Value>(&b.data).ok()) else { return kits };
    let feats = g["features"].as_array().cloned().unwrap_or_default();
    for f in feats.iter().filter(|f| f["geometry"]["type"] == "Point") {
        let p = &f["properties"];
        let (Some(id), Some(naam)) = (p["id"].as_str(), p["naam"].as_str()) else { continue };
        if vervangt.iter().any(|v| v == id) || p["status"].as_str().is_some_and(|s| !s.starts_with("actief")) {
            continue;
        }
        let c = &f["geometry"]["coordinates"];
        let (lon, lat) = (c[0].as_f64().unwrap_or(0.0), c[1].as_f64().unwrap_or(0.0));
        // veldgrens uit OSM als die er is
        let grens = feats.iter().find(|g| g["geometry"]["type"] == "Polygon" && g["properties"]["veld"].as_str() == Some(naam));
        let mut bbox = [lon - 0.005, lat - 0.003, lon + 0.005, lat + 0.003];
        let mut objecten = vec![];
        if let Some(g) = grens {
            let ring: Vec<(f64, f64)> = g["geometry"]["coordinates"][0]
                .as_array()
                .map(|r| r.iter().filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?))).collect())
                .unwrap_or_default();
            if !ring.is_empty() {
                let m = 0.0012;
                bbox = [
                    ring.iter().map(|p| p.0).fold(f64::MAX, f64::min) - m,
                    ring.iter().map(|p| p.1).fold(f64::MAX, f64::min) - m * 0.6,
                    ring.iter().map(|p| p.0).fold(f64::MIN, f64::max) + m,
                    ring.iter().map(|p| p.1).fold(f64::MIN, f64::max) + m * 0.6,
                ];
                objecten.push(serde_json::json!({"type": "Feature", "geometry": g["geometry"], "properties": {"naam": vertaalf(en, "Veldgrens {}", &[&naam]), "soort": "grens"}}));
            }
        }
        objecten.push(serde_json::json!({"type": "Feature", "geometry": f["geometry"], "properties": {"naam": vertaalf(en, "{} (adres)", &[&naam]), "soort": "object"}}));
        kits.push(Kit {
            slug: id.replace('_', "-"),
            naam: naam.to_string(),
            plaats: p["plaats"].as_str().unwrap_or_default().to_string(),
            uid: format!("pewpatrol-veld-{id}"),
            bbox,
            min_zoom: 14,
            max_zoom: 19,
            info: p["type"].as_str().unwrap_or_default().to_string(),
            overlay: None,
            objecten,
            bronnen: vec![
                vertaal(en, "Luchtfoto: Kadaster / Beeldmateriaal.nl (PDOK, CC BY 4.0).").into(),
                vertaal(en, "Veldgrens © OpenStreetMap-bijdragers (ODbL); adrespunt PDOK Locatieserver (BAG).").into(),
            ],
            volledig: false,
        });
    }
    kits
}

// ---------------- pakket ----------------

fn bouw_pakket(k: &Kit, mbtiles: Option<&[u8]>, en: bool) -> anyhow::Result<Vec<u8>> {
    let mut files: Vec<(String, Vec<u8>, &str)> = vec![]; // (pad, inhoud, soort)
    files.push((format!("{}/{}-objecten.kml", k.slug, k.slug), kml(k, en).into_bytes(), "kml"));
    if let Some((o, png)) = &k.overlay {
        files.push((format!("{}/{}-veldkaart.kmz", k.slug, k.slug), kmz(k, o, png)?, "kmz"));
    }
    if let Some(m) = mbtiles {
        files.push((format!("imagery/{}-luchtfoto.mbtiles", k.slug), m.to_vec(), "mbtiles"));
    }
    for b in BRONNEN {
        if let Some(f) = Bestanden::get(&format!("kaartbronnen/{b}")) {
            files.push((format!("mapsources/{b}"), f.data.into_owned(), "xml"));
        }
    }
    files.push((format!("{}/LEESMIJ.txt", k.slug), leesmij(k, mbtiles.is_some(), en).into_bytes(), "ignore"));

    let contents: String = files
        .iter()
        .map(|(p, _, soort)| match *soort {
            "ignore" => format!(r#"<Content ignore="true" zipEntry="{}"/>"#, esc(p)),
            "kml" => format!(r#"<Content ignore="false" zipEntry="{}"><Parameter name="contentType" value="KML"/><Parameter name="visible" value="true"/></Content>"#, esc(p)),
            _ => format!(r#"<Content ignore="false" zipEntry="{}"/>"#, esc(p)),
        })
        .collect();
    let manifest = format!(
        r#"<MissionPackageManifest version="2"><Configuration><Parameter name="uid" value="{uid}"/><Parameter name="name" value="{name}"/><Parameter name="onReceiveImport" value="true"/><Parameter name="onReceiveDelete" value="false"/></Configuration><Contents>{contents}</Contents></MissionPackageManifest>"#,
        uid = esc(&k.uid),
        name = esc(&vertaalf(en, "Kaart {}", &[&k.naam]))
    );
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // MBTiles en PNG zijn al gecomprimeerd: opslaan zonder deflate
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflate = SimpleFileOptions::default();
    z.start_file("MANIFEST/manifest.xml", deflate)?;
    z.write_all(manifest.as_bytes())?;
    for (p, data, soort) in &files {
        z.start_file(p.as_str(), if matches!(*soort, "mbtiles" | "kmz") { stored } else { deflate })?;
        z.write_all(data)?;
    }
    Ok(z.finish()?.into_inner())
}

fn leesmij(k: &Kit, luchtfoto: bool, en: bool) -> String {
    let mut s = vertaalf(en, "Kaartpakket {} ({})\nGemaakt door SkirmTAK.\n\n", &[&k.naam, &k.plaats]);
    if !k.info.is_empty() {
        s.push_str(&k.info);
        s.push_str("\n\n");
    }
    s.push_str(vertaal(en, "Inhoud:\n"));
    s.push_str(vertaal(en, "- objecten.kml: veldgrens, objecten en spawns (Overlay Manager)\n"));
    if k.overlay.is_some() {
        s.push_str(vertaal(en, "- veldkaart.kmz: de geprinte veldkaart over de kaart (Overlay Manager → transparantie instelbaar)\n"));
    }
    if luchtfoto {
        s.push_str(&vertaalf(
            en,
            "- imagery/*.mbtiles: offline luchtfoto (zoom {}-{}). Staat hij niet onder de kaartlagen, kopieer hem dan naar atak/imagery/mobile/ en herstart ATAK.\n",
            &[&k.min_zoom, &k.max_zoom],
        ));
    }
    s.push_str(vertaal(en, "- mapsources/*.xml: PDOK-lagen (luchtfoto 8 cm, BRT, BGT) voor online gebruik\n\nBronnen:\n"));
    for b in &k.bronnen {
        s.push_str(&format!("- {b}\n"));
    }
    s
}

/// KML-kleur `aabbggrr`.
fn stijl(soort: &str) -> (&'static str, &'static str) {
    match soort {
        "spawn-blauw" => ("ffff6020", "Spawns"),
        "spawn-rood" => ("ff2020ff", "Spawns"),
        "safezone" => ("ff40ff40", "Safe zone"),
        "grens" | "safezone-vlak" => ("ff00ffff", "Gebied"),
        _ => ("ff00d7ff", "Objecten"),
    }
}

fn kml(k: &Kit, en: bool) -> String {
    let mut mappen: Vec<(&str, String)> = vec![("Spawns", String::new()), ("Objecten", String::new()), ("Safe zone", String::new()), ("Gebied", String::new())];
    for o in &k.objecten {
        let p = &o["properties"];
        let naam = p["naam"].as_str().unwrap_or("?");
        let soort = p["soort"].as_str().unwrap_or("object");
        let (kleur, map) = stijl(soort);
        let g = &o["geometry"];
        let geom = match g["type"].as_str() {
            Some("Point") => format!("<Point><coordinates>{},{}</coordinates></Point>", g["coordinates"][0], g["coordinates"][1]),
            Some("Polygon") => {
                let c: String = g["coordinates"][0]
                    .as_array()
                    .map(|r| r.iter().map(|p| format!("{},{} ", p[0], p[1])).collect())
                    .unwrap_or_default();
                format!("<Polygon><outerBoundaryIs><LinearRing><coordinates>{}</coordinates></LinearRing></outerBoundaryIs></Polygon>", c.trim())
            }
            _ => continue,
        };
        let style = if g["type"] == "Polygon" {
            let fill = if soort == "safezone-vlak" { "4040ff40" } else { "00000000" };
            let lijn = if soort == "safezone-vlak" { "ff40ff40" } else { kleur };
            format!("<Style><LineStyle><color>{lijn}</color><width>3</width></LineStyle><PolyStyle><color>{fill}</color></PolyStyle></Style>")
        } else {
            format!("<Style><IconStyle><color>{kleur}</color></IconStyle><LabelStyle><scale>0.8</scale></LabelStyle></Style>")
        };
        let doel = mappen.iter_mut().find(|m| m.0 == map).map(|m| &mut m.1);
        if let Some(d) = doel {
            d.push_str(&format!("<Placemark><name>{}</name>{style}{geom}</Placemark>", esc(naam)));
        }
    }
    let folders: String = mappen
        .into_iter()
        .filter(|m| !m.1.is_empty())
        .map(|(n, inhoud)| format!("<Folder><name>{}</name>{inhoud}</Folder>", vertaal(en, n)))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>{}</name><description>{}</description>{folders}</Document></kml>"#,
        esc(&vertaalf(en, "{} – objecten", &[&k.naam])),
        esc(&k.bronnen.join(" "))
    )
}

fn kmz(k: &Kit, o: &OverlayToml, png: &[u8]) -> anyhow::Result<Vec<u8>> {
    let quad: String = o.quad.iter().map(|p| format!("{:.6},{:.6} ", p[0], p[1])).collect();
    let ext = Path::new(&o.bestand).extension().and_then(|e| e.to_str()).unwrap_or("png");
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2"><Document><name>{naam}</name><GroundOverlay><name>{naam}</name><description>{bron}</description><color>ccffffff</color><Icon><href>files/veldkaart.{ext}</href></Icon><gx:LatLonQuad><coordinates>{quad}</coordinates></gx:LatLonQuad></GroundOverlay></Document></kml>"#,
        naam = esc(&format!("{} – {}", k.naam, o.naam)),
        bron = esc(&o.bron),
        quad = quad.trim()
    );
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file("doc.kml", SimpleFileOptions::default())?;
    z.write_all(doc.as_bytes())?;
    z.start_file(format!("files/veldkaart.{ext}"), SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored))?;
    z.write_all(png)?;
    Ok(z.finish()?.into_inner())
}

// ---------------- luchtfoto (MBTiles) ----------------

fn tegel(lon: f64, lat: f64, z: u8) -> (u32, u32) {
    let n = (1u64 << z) as f64;
    let x = (lon + 180.0) / 360.0 * n;
    let r = lat.to_radians();
    let y = (1.0 - (r.tan() + 1.0 / r.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    (x.floor().clamp(0.0, n - 1.0) as u32, y.floor().clamp(0.0, n - 1.0) as u32)
}

fn tegels(k: &Kit) -> Vec<(u8, u32, u32)> {
    let mut v = vec![];
    for z in k.min_zoom..=k.max_zoom {
        let (x0, y0) = tegel(k.bbox[0], k.bbox[3], z);
        let (x1, y1) = tegel(k.bbox[2], k.bbox[1], z);
        for x in x0..=x1 {
            for y in y0..=y1 {
                v.push((z, x, y));
            }
        }
    }
    v
}

fn maak_mbtiles(k: &Kit, pad: &Path, voortgang: impl Fn(u32)) -> anyhow::Result<usize> {
    std::fs::create_dir_all(pad.parent().unwrap_or(Path::new(".")))?;
    let tmp = pad.with_extension("mbtiles.deel");
    let _ = std::fs::remove_file(&tmp);
    let db = rusqlite::Connection::open(&tmp)?;
    db.execute_batch(
        "CREATE TABLE metadata (name TEXT, value TEXT);
         CREATE TABLE tiles (zoom_level INTEGER, tile_column INTEGER, tile_row INTEGER, tile_data BLOB);
         CREATE UNIQUE INDEX tile_index ON tiles (zoom_level, tile_column, tile_row);",
    )?;
    let meta = [
        ("name", format!("{} luchtfoto", k.naam)),
        ("type", "baselayer".into()),
        ("version", "1.1".into()),
        ("description", "PDOK Actueel_orthoHR (8 cm)".into()),
        ("format", "jpg".into()),
        ("bounds", format!("{},{},{},{}", k.bbox[0], k.bbox[1], k.bbox[2], k.bbox[3])),
        ("center", format!("{},{},{}", (k.bbox[0] + k.bbox[2]) / 2.0, (k.bbox[1] + k.bbox[3]) / 2.0, k.max_zoom.min(18))),
        ("minzoom", k.min_zoom.to_string()),
        ("maxzoom", k.max_zoom.to_string()),
        ("attribution", "Kadaster / Beeldmateriaal.nl (CC BY 4.0)".into()),
    ];
    for (n, v) in meta {
        db.execute("INSERT INTO metadata VALUES (?1, ?2)", (n, v))?;
    }
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(30)).user_agent("skirmtak-kaartpakket").build();
    let lijst = tegels(k);
    let mut n = 0;
    db.execute_batch("BEGIN")?;
    for (i, (z, x, y)) in lijst.iter().enumerate() {
        let url = TEGEL_URL.replace("{z}", &z.to_string()).replace("{x}", &x.to_string()).replace("{y}", &y.to_string());
        let mut data = None;
        for poging in 0..3 {
            match agent.get(&url).call() {
                Ok(r) => {
                    let mut b = vec![];
                    r.into_reader().take(4 << 20).read_to_end(&mut b)?;
                    data = Some(b);
                    break;
                }
                Err(ureq::Error::Status(404, _)) => break, // buiten de dekking
                Err(e) if poging == 2 => anyhow::bail!("tile {z}/{x}/{y}: {e}"),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(500 * (poging + 1))),
            }
        }
        if let Some(b) = data {
            let tms = (1u32 << z) - 1 - y;
            db.execute("INSERT OR REPLACE INTO tiles VALUES (?1, ?2, ?3, ?4)", (z, x, tms, b))?;
            n += 1;
        }
        voortgang(i as u32 + 1);
    }
    db.execute_batch("COMMIT")?;
    drop(db);
    std::fs::rename(&tmp, pad)?;
    Ok(n)
}

use std::io::Read;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kits_en_pakket() {
        let kits = laad_kits(Path::new("/bestaat-niet"), false);
        let ba = kits.iter().find(|k| k.slug == "balls-and-arrows-lelystad").expect("B&A field kit");
        assert!(ba.volledig);
        // de geprinte veldkaart staat niet in git (auteursrecht van het veld); zonder bestand geen overlay
        let met_overlay = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaarten/velden/balls-and-arrows-lelystad/veldkaart.png").exists();
        assert_eq!(ba.overlay.is_some(), met_overlay);
        assert!(ba.objecten.len() > 40);
        assert!(!kits.iter().any(|k| k.slug == "ba-lelystad"), "basiskit vervangen door volledige kit");
        assert!(kits.len() > 20);
        let zip = bouw_pakket(ba, None, false).unwrap();
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        let namen: Vec<String> = (0..a.len()).map(|i| a.by_index(i).unwrap().name().to_string()).collect();
        assert!(namen.contains(&"MANIFEST/manifest.xml".to_string()));
        let mut m = String::new();
        a.by_name("MANIFEST/manifest.xml").unwrap().read_to_string(&mut m).unwrap();
        // elk bestand in het manifest bestaat in de zip
        for n in &namen[1..] {
            assert!(m.contains(&format!("zipEntry=\"{n}\"")), "{n} ontbreekt in manifest");
        }
        let mut kml = String::new();
        a.by_name("balls-and-arrows-lelystad/balls-and-arrows-lelystad-objecten.kml").unwrap().read_to_string(&mut kml).unwrap();
        assert!(kml.contains("SAM Site") && kml.contains("<Folder><name>Spawns</name>"));
        assert!(roxmltree::Document::parse(&kml).is_ok());
        if met_overlay {
            let kmz = a.by_name("balls-and-arrows-lelystad/balls-and-arrows-lelystad-veldkaart.kmz").unwrap().size();
            assert!(kmz > 100_000);
        }
    }

    #[test]
    fn eigen_velden_uit_data_dir() {
        let t = tempfile::tempdir().unwrap();
        let eigen = t.path().join("velden");
        // een eigen veld, alleen in de datamap
        std::fs::create_dir_all(eigen.join("mijn-veld")).unwrap();
        std::fs::write(
            eigen.join("mijn-veld/veld.toml"),
            "naam = \"Mijn veld\"\nplaats = \"Ergens\"\nuid = \"test-veld\"\nbbox = [5.0, 52.0, 5.01, 52.01]\nmin_zoom = 14\nmax_zoom = 18\n[objecten]\nbestand = \"objecten.geojson\"\n",
        )
        .unwrap();
        std::fs::write(
            eigen.join("mijn-veld/objecten.geojson"),
            r#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[5.005,52.005]},"properties":{"naam":"Vlag A","soort":"doel"}}]}"#,
        )
        .unwrap();
        // alleen een veldkaart bij een ingebouwd veld
        std::fs::create_dir_all(eigen.join("balls-and-arrows-lelystad")).unwrap();
        std::fs::write(eigen.join("balls-and-arrows-lelystad/veldkaart.png"), b"\x89PNG test").unwrap();
        let kits = laad_kits(&eigen, false);
        let m = kits.iter().find(|k| k.slug == "mijn-veld").expect("eigen veld");
        assert!(m.volledig && m.objecten.len() == 1 && m.naam == "Mijn veld");
        let ba = kits.iter().find(|k| k.slug == "balls-and-arrows-lelystad").unwrap();
        assert_eq!(ba.overlay.as_ref().map(|o| o.1.as_slice()), Some(&b"\x89PNG test"[..]));
        assert!(ba.objecten.len() > 40, "objecten blijven uit de ingebouwde kit komen");
        assert!(kit_bestand(&eigen, "mijn-veld", "../mijn-veld/veld.toml").is_none());
    }

    #[test]
    fn tegelrekenwerk() {
        // Lelystad op zoom 17 (zelfde formule als slippy-map-tegels van OSM/PDOK)
        assert_eq!(tegel(5.5287, 52.5290, 17), (67548, 42980));
        let k = laad_kits(Path::new("/bestaat-niet"), false).into_iter().find(|k| k.slug == "balls-and-arrows-lelystad").unwrap();
        let n = tegels(&k).len();
        assert!((500..2500).contains(&n), "{n} tegels");
    }

    #[test]
    fn mbtiles_tegel_lezen() {
        let dir = tempfile::tempdir().unwrap();
        let kaarten = Kaarten::new(dir.path(), false);
        std::fs::create_dir_all(&kaarten.dir).unwrap();
        let db = rusqlite::Connection::open(kaarten.mbtiles_pad("testveld")).unwrap();
        db.execute_batch("CREATE TABLE tiles (zoom_level INTEGER, tile_column INTEGER, tile_row INTEGER, tile_data BLOB);").unwrap();
        let z = 14u32;
        let x = 8443u32;
        let y = 5372u32;
        let tms = (1u32 << z) - 1 - y;
        db.execute("INSERT INTO tiles VALUES (?1, ?2, ?3, ?4)", (z, x, tms, &b"\xff\xd8\xffdemo"[..])).unwrap();
        drop(db);
        assert_eq!(kaarten.tegel("testveld", z, x, y).as_deref(), Some(&b"\xff\xd8\xffdemo"[..]));
        assert!(kaarten.tegel("testveld", z, x, y + 1).is_none());
        assert!(kaarten.tegel("../evil", z, x, y).is_none());
        assert!(kaarten.tegel("bestaat-niet", z, x, y).is_none());
    }
}

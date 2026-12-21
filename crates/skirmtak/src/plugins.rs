//! ATAK-plugin-updateserver: beheerders uploaden plugin-APK's in de webapp en ATAK haalt de lijst en de APK's zelf op
//! (`https://host:8443/api/packages`, met het clientcertificaat), net als bij de officiële TAK Server en OpenTAKServer.
//!
//! ATAK leest `product.infz`: een zip met `product.inf` (CSV, één regel per plugin) en de iconen. Kolommen:
//! platform, type, pakket, naam, versie, versiecode, APK-bestand, icoon, beschrijving, sha256, min. Android-API,
//! `plugin-api` (ATAK-versie), grootte. Naam, versie, API-niveaus en icoon leest skirmtak zelf uit de APK
//! (binaire AndroidManifest.xml + resources.arsc).
//!
//! In ATAK: Plugins → ⚙ → *Update Server* aan met de URL hierboven; nieuwe verbindingspakketten van skirmtak zetten
//! dat vanzelf goed.

use crate::web::{bad, err, ok, Admin, Auth};
use crate::App;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Multipart, Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use skirmtak_api::AtakPlugin;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

static SLOT: Mutex<()> = Mutex::new(());

fn map(app: &App) -> PathBuf {
    app.cfg.data_dir.join("plugins")
}

pub fn lijst(app: &App) -> Vec<AtakPlugin> {
    std::fs::read(map(app).join("plugins.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn opslaan(app: &App, l: &[AtakPlugin]) -> anyhow::Result<()> {
    let d = map(app);
    std::fs::create_dir_all(&d)?;
    let tmp = d.join("plugins.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(l)?)?;
    std::fs::rename(tmp, d.join("plugins.json"))?;
    std::fs::write(d.join("product.infz"), product_infz(app, l)?)?;
    Ok(())
}

fn csv(v: &str) -> String {
    let v = v.replace(['\r', '\n'], " ");
    if v.contains([',', '"']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v
    }
}

/// `product.inf`: CSV zoals ATAK hem verwacht.
pub fn product_inf(l: &[AtakPlugin]) -> String {
    let mut s = String::new();
    for p in l {
        let velden = [
            "Android".to_string(),
            "plugin".into(),
            p.pakket.clone(),
            p.naam.clone(),
            p.versie.clone(),
            p.versiecode.to_string(),
            p.bestand.clone(),
            if p.icoon { format!("{}.png", p.pakket) } else { String::new() },
            p.beschrijving.clone(),
            p.hash.clone(),
            p.min_sdk.map(|v| v.to_string()).unwrap_or_default(),
            p.plugin_api.clone(),
            p.grootte.to_string(),
        ];
        s.push_str(&velden.iter().map(|v| csv(v)).collect::<Vec<_>>().join(","));
        s.push('\n');
    }
    s
}

fn product_infz(app: &App, l: &[AtakPlugin]) -> anyhow::Result<Vec<u8>> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for p in l.iter().filter(|p| p.icoon) {
        if let Ok(b) = std::fs::read(map(app).join(format!("{}.png", p.pakket))) {
            z.start_file(format!("{}.png", p.pakket), o)?;
            z.write_all(&b)?;
        }
    }
    z.start_file("product.inf", o)?;
    z.write_all(product_inf(l).as_bytes())?;
    Ok(z.finish()?.into_inner())
}

/// Plugin toevoegen of vervangen (zelfde pakketnaam). `icoon`: eigen PNG, anders het icoon uit de APK.
pub fn toevoegen(app: &App, apk: &[u8], icoon: Option<&[u8]>, beschrijving: &str, door: &str) -> anyhow::Result<AtakPlugin> {
    let info = apk_info(apk)?;
    anyhow::ensure!(!info.pakket.is_empty(), "geen pakketnaam in de APK");
    anyhow::ensure!(info.pakket.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_'), "vreemde pakketnaam {}", info.pakket);
    let _g = SLOT.lock().unwrap();
    let d = map(app);
    std::fs::create_dir_all(&d)?;
    let mut l = lijst(app);
    let mut beschrijving = beschrijving.trim().to_string();
    if let Some(oud) = l.iter().find(|p| p.pakket == info.pakket) {
        let _ = std::fs::remove_file(d.join(&oud.bestand));
        if beschrijving.is_empty() {
            beschrijving = oud.beschrijving.clone();
        }
    }
    l.retain(|p| p.pakket != info.pakket);
    let bestand = format!("{}-{}.apk", info.pakket, info.versiecode);
    std::fs::write(d.join(&bestand), apk)?;
    let png = icoon.map(<[u8]>::to_vec).or(info.icoon);
    let png = png.filter(|b| b.starts_with(b"\x89PNG"));
    match &png {
        Some(b) => std::fs::write(d.join(format!("{}.png", info.pakket)), b)?,
        None => {
            let _ = std::fs::remove_file(d.join(format!("{}.png", info.pakket)));
        }
    }
    let p = AtakPlugin {
        naam: if info.naam.is_empty() { info.pakket.clone() } else { info.naam },
        pakket: info.pakket,
        versie: info.versie,
        versiecode: info.versiecode,
        bestand,
        beschrijving,
        hash: crate::db::sha256_hex(apk),
        grootte: apk.len() as u64,
        min_sdk: info.min_sdk,
        plugin_api: info.plugin_api,
        icoon: png.is_some(),
        geupload: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        door: door.to_string(),
    };
    l.push(p.clone());
    l.sort_by(|a, b| a.naam.to_lowercase().cmp(&b.naam.to_lowercase()));
    opslaan(app, &l)?;
    Ok(p)
}

pub fn verwijderen(app: &App, pakket: &str) -> anyhow::Result<bool> {
    let _g = SLOT.lock().unwrap();
    let mut l = lijst(app);
    let Some(p) = l.iter().find(|p| p.pakket == pakket).cloned() else { return Ok(false) };
    l.retain(|x| x.pakket != pakket);
    let _ = std::fs::remove_file(map(app).join(&p.bestand));
    let _ = std::fs::remove_file(map(app).join(format!("{pakket}.png")));
    opslaan(app, &l)?;
    Ok(true)
}

/// Adres voor ATAK (`atakUpdateServerUrl`).
pub fn update_url(app: &App) -> String {
    let poort = app.cfg.listen.marti.rsplit(':').next().unwrap_or("8443");
    format!("https://{}:{poort}/api/packages", app.cfg.hostname)
}

// ---------------- routes ----------------

/// Voor ATAK (8443, clientcertificaat verplicht).
pub fn atak_routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/packages/product.infz", get(infz))
        .route("/api/packages/product.inf", get(inf))
        .route("/api/packages/repositories.inf", get(|| async { StatusCode::NOT_FOUND }))
        .route("/api/packages/{bestand}", get(apk_download))
        // ATAK 5.5+ vraagt eerst een lijst voor zijn eigen versie; we hebben er één voor alle versies
        .route("/api/packages/{versie}/product.infz", get(|s: State<Arc<App>>, _: Path<String>| infz(s)))
        .route("/api/packages/{versie}/{bestand}", get(|s: State<Arc<App>>, Path((_, b)): Path<(String, String)>| apk_download(s, Path(b))))
}

async fn infz(State(app): State<Arc<App>>) -> Response {
    let b = std::fs::read(map(&app).join("product.infz")).ok().or_else(|| product_infz(&app, &[]).ok()).unwrap_or_default();
    ([(header::CONTENT_TYPE, "application/zip")], b).into_response()
}

async fn inf(State(app): State<Arc<App>>) -> Response {
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], product_inf(&lijst(&app))).into_response()
}

async fn apk_download(State(app): State<Arc<App>>, Path(bestand): Path<String>) -> Response {
    let Some(p) = lijst(&app).into_iter().find(|p| p.bestand == bestand || format!("{}.png", p.pakket) == bestand) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (pad, mime) = if bestand.ends_with(".png") {
        (map(&app).join(format!("{}.png", p.pakket)), "image/png")
    } else {
        (map(&app).join(&p.bestand), "application/vnd.android.package-archive")
    };
    match tokio::fs::read(pad).await {
        Ok(b) => {
            tracing::info!("downloaded plugin {} ({})", p.naam, p.versie);
            ([(header::CONTENT_TYPE, mime.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{bestand}\""))], b).into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Beheer in de webapp.
pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/plugins", get(web_lijst).post(web_upload).layer(DefaultBodyLimit::max(300 << 20)))
        .route("/api/plugins/apk", axum::routing::post(web_upload_ruw).layer(DefaultBodyLimit::max(300 << 20)))
        .route("/api/plugins/{pakket}", axum::routing::delete(web_weg))
        .route("/api/plugins/{pakket}/icoon", get(web_icoon))
        .route("/api/plugins/{pakket}/apk", get(web_apk))
}

async fn web_lijst(State(app): State<Arc<App>>, Auth(_): Auth) -> Response {
    Json(skirmtak_api::PluginOverzicht { url: update_url(&app), plugins: lijst(&app) }).into_response()
}

async fn web_upload(State(app): State<Arc<App>>, Admin(a): Admin, mut mp: Multipart) -> Response {
    if !a.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen voor beheerders");
    }
    let (mut apk, mut icoon, mut beschrijving) = (None::<Bytes>, None::<Bytes>, String::new());
    loop {
        match mp.next_field().await {
            Ok(Some(f)) => {
                let naam = f.name().unwrap_or_default().to_string();
                let Ok(data) = f.bytes().await else { return bad("upload afgebroken (te groot?)") };
                match naam.as_str() {
                    "icoon" if !data.is_empty() => icoon = Some(data),
                    "beschrijving" => beschrijving = String::from_utf8_lossy(&data).to_string(),
                    _ if data.starts_with(b"PK") => apk = Some(data),
                    _ => {}
                }
            }
            Ok(None) => break,
            Err(e) => return bad(format!("upload: {e}")),
        }
    }
    let Some(apk) = apk else { return bad("geen APK ontvangen") };
    let a2 = app.clone();
    let door = a.username.clone();
    match tokio::task::spawn_blocking(move || toevoegen(&a2, &apk, icoon.as_deref(), &beschrijving, &door)).await {
        Ok(Ok(p)) => {
            tracing::info!("{} publishes ATAK plugin {} {} ({}) on the update server", a.username, p.naam, p.versie, p.pakket);
            Json(p).into_response()
        }
        Ok(Err(e)) => bad(format!("geen geldige plugin-APK: {e}")),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Upload als ruwe body (webapp: APK slepen en neerzetten).
async fn web_upload_ruw(State(app): State<Arc<App>>, Admin(a): Admin, body: Bytes) -> Response {
    if !a.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen voor beheerders");
    }
    let a2 = app.clone();
    let door = a.username.clone();
    match tokio::task::spawn_blocking(move || toevoegen(&a2, &body, None, "", &door)).await {
        Ok(Ok(p)) => {
            tracing::info!("{} publishes ATAK plugin {} {} ({}) on the update server", a.username, p.naam, p.versie, p.pakket);
            Json(p).into_response()
        }
        Ok(Err(e)) => bad(format!("geen geldige plugin-APK: {e}")),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn web_weg(State(app): State<Arc<App>>, Admin(a): Admin, Path(pakket): Path<String>) -> Response {
    if !a.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen voor beheerders");
    }
    match verwijderen(&app, &pakket) {
        Ok(true) => {
            tracing::info!("{} removes ATAK plugin {pakket} from the update server", a.username);
            ok()
        }
        Ok(false) => err(StatusCode::NOT_FOUND, "onbekende plugin"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn web_icoon(State(app): State<Arc<App>>, Path(pakket): Path<String>) -> Response {
    if !lijst(&app).iter().any(|p| p.pakket == pakket && p.icoon) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match std::fs::read(map(&app).join(format!("{pakket}.png"))) {
        Ok(b) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=300")], b).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn web_apk(State(app): State<Arc<App>>, Auth(u): Auth, Path(pakket): Path<String>) -> Response {
    if u.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkers kunnen niets downloaden");
    }
    match lijst(&app).into_iter().find(|p| p.pakket == pakket) {
        Some(p) => apk_download(State(app), Path(p.bestand)).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---------------- APK lezen ----------------

#[derive(Debug, Default)]
pub struct ApkInfo {
    pub pakket: String,
    pub naam: String,
    pub versie: String,
    pub versiecode: i64,
    pub min_sdk: Option<i64>,
    pub plugin_api: String,
    pub icoon: Option<Vec<u8>>,
}

fn u16le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// String pool (RES_STRING_POOL_TYPE) vanaf `o`.
fn string_pool(b: &[u8], o: usize) -> Option<Vec<String>> {
    let n = u32le(b, o + 8)? as usize;
    let flags = u32le(b, o + 16)?;
    let start = o + u32le(b, o + 20)? as usize;
    let utf8 = flags & (1 << 8) != 0;
    let hdr = u16le(b, o + 2)? as usize;
    let mut uit = Vec::with_capacity(n.min(100_000));
    for i in 0..n.min(100_000) {
        let mut p = start + u32le(b, o + hdr + i * 4)? as usize;
        let s = if utf8 {
            // tekens (1-2 bytes), dan bytes (1-2 bytes)
            if b.get(p)? & 0x80 != 0 {
                p += 1;
            }
            p += 1;
            let mut len = *b.get(p)? as usize;
            if len & 0x80 != 0 {
                len = ((len & 0x7f) << 8) | *b.get(p + 1)? as usize;
                p += 1;
            }
            p += 1;
            String::from_utf8_lossy(b.get(p..p + len)?).to_string()
        } else {
            let mut len = u16le(b, p)? as usize;
            if len & 0x8000 != 0 {
                len = ((len & 0x7fff) << 16) | u16le(b, p + 2)? as usize;
                p += 2;
            }
            p += 2;
            let w: Vec<u16> = (0..len).filter_map(|j| u16le(b, p + j * 2)).collect();
            String::from_utf16_lossy(&w)
        };
        uit.push(s);
    }
    Some(uit)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Waarde {
    Tekst(u32),
    Getal(u32),
    Ref(u32),
    Anders,
}

fn waarde(dtype: u8, data: u32) -> Waarde {
    match dtype {
        0x03 => Waarde::Tekst(data),
        0x01 => Waarde::Ref(data),
        0x10 | 0x11 | 0x12 => Waarde::Getal(data),
        _ => Waarde::Anders,
    }
}

struct Element {
    naam: String,
    /// (naam, resource-id van het attribuut, ruwe tekst, waarde)
    attrs: Vec<(String, u32, Option<String>, Waarde)>,
}

/// Binaire XML (AndroidManifest.xml) → elementen met attributen.
fn axml(b: &[u8]) -> Option<(Vec<String>, Vec<Element>)> {
    if u16le(b, 0)? != 0x0003 {
        return None;
    }
    let mut o = u16le(b, 2)? as usize;
    let (mut strs, mut resmap, mut els) = (vec![], vec![], vec![]);
    while o + 8 <= b.len() {
        let typ = u16le(b, o)?;
        let size = u32le(b, o + 4)? as usize;
        if size < 8 {
            break;
        }
        match typ {
            0x0001 => strs = string_pool(b, o)?,
            0x0180 => resmap = (0..(size - 8) / 4).filter_map(|i| u32le(b, o + 8 + i * 4)).collect(),
            0x0102 => {
                let hs = u16le(b, o + 2)? as usize;
                let e = o + hs;
                let naam = strs.get(u32le(b, e + 4)? as usize).cloned().unwrap_or_default();
                let (astart, asize, n) = (u16le(b, e + 8)? as usize, u16le(b, e + 10)? as usize, u16le(b, e + 12)? as usize);
                let mut attrs = vec![];
                for i in 0..n {
                    let a = e + astart + i * asize.max(20);
                    let ni = u32le(b, a + 4)? as usize;
                    let raw = u32le(b, a + 8)?;
                    let (dtype, data) = (*b.get(a + 15)?, u32le(b, a + 16)?);
                    attrs.push((
                        strs.get(ni).cloned().unwrap_or_default(),
                        resmap.get(ni).copied().unwrap_or(0),
                        (raw != u32::MAX).then(|| strs.get(raw as usize).cloned()).flatten(),
                        waarde(dtype, data),
                    ));
                }
                els.push(Element { naam, attrs });
            }
            _ => {}
        }
        o += size;
    }
    Some((strs, els))
}

/// resources.arsc: per resource-id alle waarden (dichtheid, taal leeg?, type, data) plus de globale strings.
struct Resources {
    strs: Vec<String>,
    /// id → [(dichtheid, standaardtaal, waarde)]
    waarden: std::collections::HashMap<u32, Vec<(u16, bool, Waarde)>>,
}

fn arsc(b: &[u8]) -> Option<Resources> {
    if u16le(b, 0)? != 0x0002 {
        return None;
    }
    let mut res = Resources { strs: vec![], waarden: Default::default() };
    let mut o = u16le(b, 2)? as usize;
    while o + 8 <= b.len() {
        let (typ, size) = (u16le(b, o)?, u32le(b, o + 4)? as usize);
        if size < 8 {
            break;
        }
        match typ {
            0x0001 => res.strs = string_pool(b, o)?,
            0x0200 => {
                let pid = u32le(b, o + 8)?;
                let eind = o + size;
                let mut p = o + u16le(b, o + 2)? as usize;
                while p + 8 <= eind {
                    let (t2, s2) = (u16le(b, p)?, u32le(b, p + 4)? as usize);
                    if s2 < 8 {
                        break;
                    }
                    if t2 == 0x0201 {
                        let hs = u16le(b, p + 2)? as usize;
                        let tid = *b.get(p + 8)? as u32;
                        let flags = *b.get(p + 9)?;
                        let n = u32le(b, p + 12)? as usize;
                        let estart = p + u32le(b, p + 16)? as usize;
                        let cfg = p + 20;
                        let taal_leeg = u16le(b, cfg + 8)? == 0;
                        let dichtheid = u16le(b, cfg + 14).unwrap_or(0);
                        let mut ingangen: Vec<(u32, usize)> = vec![];
                        if flags & 0x01 != 0 {
                            for i in 0..n {
                                let (idx, off) = (u16le(b, p + hs + i * 4)?, u16le(b, p + hs + i * 4 + 2)?);
                                ingangen.push((idx as u32, off as usize * 4));
                            }
                        } else if flags & 0x02 != 0 {
                            for i in 0..n {
                                let off = u16le(b, p + hs + i * 2)?;
                                if off != 0xffff {
                                    ingangen.push((i as u32, off as usize * 4));
                                }
                            }
                        } else {
                            for i in 0..n {
                                let off = u32le(b, p + hs + i * 4)?;
                                if off != u32::MAX {
                                    ingangen.push((i as u32, off as usize));
                                }
                            }
                        }
                        for (idx, off) in ingangen {
                            let e = estart + off;
                            let eflags = u16le(b, e + 2)?;
                            let w = if eflags & 0x08 != 0 {
                                waarde((eflags >> 8) as u8, u32le(b, e + 4)?)
                            } else if eflags & 0x01 != 0 {
                                continue; // complex (style, array)
                            } else {
                                let esize = u16le(b, e)? as usize;
                                waarde(*b.get(e + esize + 3)?, u32le(b, e + esize + 4)?)
                            };
                            let id = (pid << 24) | (tid << 16) | idx;
                            res.waarden.entry(id).or_default().push((dichtheid, taal_leeg, w));
                        }
                    }
                    p += s2;
                }
            }
            _ => {}
        }
        o += size;
    }
    Some(res)
}

impl Resources {
    fn tekst(&self, id: u32, diepte: u8) -> Option<String> {
        let l = self.waarden.get(&id)?;
        let (_, _, w) = l.iter().find(|x| x.1).or(l.first())?;
        match *w {
            Waarde::Tekst(i) => self.strs.get(i as usize).cloned(),
            Waarde::Ref(r) if diepte < 4 => self.tekst(r, diepte + 1),
            _ => None,
        }
    }
    /// Pad van het grootste PNG-icoon (geen vector-XML).
    fn png_pad(&self, id: u32, diepte: u8) -> Option<String> {
        let l = self.waarden.get(&id)?;
        let mut beste: Option<(u16, String)> = None;
        for (d, _, w) in l {
            let kandidaat = match *w {
                Waarde::Tekst(i) => self.strs.get(i as usize).cloned().filter(|s| s.ends_with(".png")),
                Waarde::Ref(r) if diepte < 4 => self.png_pad(r, diepte + 1),
                _ => None,
            };
            let d = if *d >= 0xfffe { 0 } else { *d };
            if let Some(k) = kandidaat {
                if beste.as_ref().is_none_or(|(bd, _)| d >= *bd) {
                    beste = Some((d, k));
                }
            }
        }
        beste.map(|b| b.1)
    }
}

pub fn apk_info(apk: &[u8]) -> anyhow::Result<ApkInfo> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(apk))?;
    let mut lees = |naam: &str| -> Option<Vec<u8>> {
        let mut f = z.by_name(naam).ok()?;
        let mut v = Vec::with_capacity(f.size().min(64 << 20) as usize);
        f.by_ref().take(64 << 20).read_to_end(&mut v).ok()?;
        Some(v)
    };
    let man = lees("AndroidManifest.xml").ok_or_else(|| anyhow::anyhow!("geen AndroidManifest.xml"))?;
    let res = lees("resources.arsc").and_then(|b| arsc(&b));
    let (_, els) = axml(&man).ok_or_else(|| anyhow::anyhow!("AndroidManifest.xml niet te lezen"))?;
    let mut info = ApkInfo::default();
    let tekst = |raw: &Option<String>, w: &Waarde| -> Option<String> {
        if let Some(r) = raw {
            return Some(r.clone());
        }
        match *w {
            Waarde::Ref(r) => res.as_ref()?.tekst(r, 0),
            Waarde::Getal(g) => Some(g.to_string()),
            _ => None,
        }
    };
    let attr = |e: &Element, naam: &str, id: u32| e.attrs.iter().find(|a| a.1 == id || (a.1 == 0 && a.0 == naam)).cloned();
    let mut icoon_ref = None;
    for e in &els {
        match e.naam.as_str() {
            "manifest" => {
                if let Some(a) = attr(e, "package", 0) {
                    info.pakket = tekst(&a.2, &a.3).unwrap_or_default();
                }
                if let Some(a) = attr(e, "versionCode", 0x0101021b) {
                    if let Waarde::Getal(g) = a.3 {
                        info.versiecode = g as i64;
                    } else if let Some(t) = &a.2 {
                        info.versiecode = t.parse().unwrap_or(0);
                    }
                }
                if let Some(a) = attr(e, "versionName", 0x0101021c) {
                    info.versie = tekst(&a.2, &a.3).unwrap_or_default();
                }
            }
            "uses-sdk" => {
                if let Some(a) = attr(e, "minSdkVersion", 0x0101020c) {
                    info.min_sdk = match a.3 {
                        Waarde::Getal(g) => Some(g as i64),
                        _ => a.2.and_then(|t| t.parse().ok()),
                    };
                }
            }
            "application" => {
                if let Some(a) = attr(e, "label", 0x01010001) {
                    info.naam = tekst(&a.2, &a.3).unwrap_or_default();
                }
                if let Some(a) = attr(e, "icon", 0x01010002) {
                    if let Waarde::Ref(r) = a.3 {
                        icoon_ref = Some(r);
                    }
                }
            }
            "meta-data" => {
                let naam = attr(e, "name", 0x01010003).and_then(|a| tekst(&a.2, &a.3));
                if naam.as_deref() == Some("plugin-api") {
                    if let Some(a) = attr(e, "value", 0x01010024) {
                        info.plugin_api = tekst(&a.2, &a.3).unwrap_or_default();
                    }
                }
            }
            _ => {}
        }
    }
    if let (Some(r), Some(res)) = (icoon_ref, &res) {
        if let Some(pad) = res.png_pad(r, 0) {
            info.icoon = lees(&pad);
        }
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_inf_csv() {
        let p = AtakPlugin {
            pakket: "com.skirmtak.test.plugin".into(),
            naam: "Test, met komma".into(),
            versie: "1.0".into(),
            versiecode: 3,
            bestand: "com.skirmtak.test.plugin-3.apk".into(),
            hash: "ab".into(),
            grootte: 10,
            min_sdk: Some(21),
            plugin_api: "com.atakmap.app@5.4.0.CIV".into(),
            icoon: true,
            ..Default::default()
        };
        assert_eq!(
            product_inf(&[p]),
            "Android,plugin,com.skirmtak.test.plugin,\"Test, met komma\",1.0,3,com.skirmtak.test.plugin-3.apk,com.skirmtak.test.plugin.png,,ab,21,com.atakmap.app@5.4.0.CIV,10\n"
        );
    }
}

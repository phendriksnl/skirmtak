//! Team: skirmkalender met de open-skirmdata van de velden, een datumprikker, aanmelden en carpool.
//!
//! - **Veldenagenda:** elke 6 uur haalt de server de skirms op van de websites van de velden (skirmincontrol,
//!   onecheckin, WooCommerce) en vult vaste regels aan (Gladiator: laatste zondag van de maand).
//! - **Datumprikker:** een teamlid zet een datum uit de agenda (of een eigen datum) in de prikker; iedereen
//!   geeft aan of hij kan. De beheerder bevestigt; dan meldt iedereen zich aan en regelt de carpool.
//! - **Bevestigen** stuurt een bericht naar alle telefoons (ATAK-chat) en zet het kaartpakket van het veld
//!   klaar; de avond ervoor (19:00) volgt een herinnering.

use crate::web::{bad, err, ok, Admin, Auth, HQ_UID};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike, Utc, Weekday};
use skirmtak_api::i18n::{vertaal, vertaalf};
use skirmtak_api::{korte_locatie, ChatRequest, Rijder, Skirm, SkirmBron, SkirmNieuw, SkirmStatusVraag, SkirmStem, StemVraag, RijderVraag, Target, TeamOverzicht, VeldRegels, AANMELDING, BESCHIKBAAR};
use rusqlite::{params, OptionalExtension};
use std::sync::{Arc, Mutex};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS skirms (
    id          INTEGER PRIMARY KEY,
    bron        TEXT NOT NULL,                  -- handmatig | skirmincontrol | onecheckin | woocommerce | regel
    bron_id     TEXT UNIQUE,                    -- sleutel bij de bron (bijwerken zonder dubbelingen)
    veld        TEXT,                           -- slug van het kaartpakket
    locatie     TEXT NOT NULL DEFAULT '',
    titel       TEXT NOT NULL,
    start       TEXT NOT NULL,                  -- lokale tijd: YYYY-MM-DD of YYYY-MM-DDTHH:MM
    eind        TEXT,
    prijs       REAL,
    plekken     TEXT,
    url         TEXT,
    status      TEXT NOT NULL DEFAULT 'agenda', -- agenda | kandidaat | bevestigd | afgelast | verborgen
    notitie     TEXT NOT NULL DEFAULT '',
    voorgesteld_door TEXT,
    herinnerd   INTEGER NOT NULL DEFAULT 0,
    bijgewerkt  TEXT
);
CREATE INDEX IF NOT EXISTS skirms_start ON skirms(start);
CREATE TABLE IF NOT EXISTS skirm_stemmen (
    skirm        INTEGER NOT NULL REFERENCES skirms(id) ON DELETE CASCADE,
    username     TEXT NOT NULL,
    beschikbaar  TEXT,
    aanmelding   TEXT,
    ingeschreven INTEGER NOT NULL DEFAULT 0,
    rijdt_mee    TEXT,
    opmerking    TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (skirm, username)
);
CREATE TABLE IF NOT EXISTS veld_regels (
    locatie    TEXT PRIMARY KEY,               -- korte locatienaam (voor de eerste komma)
    max_bb     REAL,                           -- gram
    max_joule  REAL,
    tekst      TEXT NOT NULL DEFAULT '',
    door       TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS skirm_rijders (
    skirm     INTEGER NOT NULL REFERENCES skirms(id) ON DELETE CASCADE,
    username  TEXT NOT NULL,
    plekken   INTEGER NOT NULL,
    vertrek   TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (skirm, username)
);
"#;

// ---------------- tijd (Europe/Amsterdam, zonder tz-database) ----------------

fn laatste_zondag(jaar: i32, maand: u32) -> NaiveDate {
    let volgende = if maand == 12 { NaiveDate::from_ymd_opt(jaar + 1, 1, 1) } else { NaiveDate::from_ymd_opt(jaar, maand + 1, 1) }.unwrap();
    let mut d = volgende - Duration::days(1);
    while d.weekday() != Weekday::Sun {
        d -= Duration::days(1);
    }
    d
}

/// Lokale tijd in Nederland: CET, zomertijd van de laatste zondag van maart tot de laatste van oktober (01:00 UTC).
pub fn nu_lokaal() -> NaiveDateTime {
    lokaal(Utc::now().naive_utc())
}

fn lokaal(utc: NaiveDateTime) -> NaiveDateTime {
    let j = utc.year();
    let zomer_van = laatste_zondag(j, 3).and_hms_opt(1, 0, 0).unwrap();
    let zomer_tot = laatste_zondag(j, 10).and_hms_opt(1, 0, 0).unwrap();
    utc + Duration::hours(if utc >= zomer_van && utc < zomer_tot { 2 } else { 1 })
}

fn datum_van(start: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(start.get(..10)?, "%Y-%m-%d").ok()
}

/// `dd-mm-jjjj` ergens in een tekst.
fn zoek_datum(t: &str) -> Option<NaiveDate> {
    let b = t.as_bytes();
    (0..b.len().saturating_sub(9)).find_map(|i| {
        let s = t.get(i..i + 10)?;
        let ok = s.chars().enumerate().all(|(j, c)| if j == 2 || j == 5 { c == '-' } else { c.is_ascii_digit() });
        if ok { NaiveDate::parse_from_str(s, "%d-%m-%Y").ok() } else { None }
    })
}

// ---------------- bronnen ----------------

/// Een skirm zoals een bron hem levert.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gevonden {
    pub bron_id: String,
    pub titel: String,
    pub start: String,
    pub eind: Option<String>,
    pub prijs: Option<f64>,
    pub plekken: Option<String>,
    pub url: Option<String>,
}

#[derive(Clone, Copy)]
enum Soort {
    SkirmInControl,
    OneCheckin,
    WooCommerce,
    LaatsteZondag,
}

struct Bron {
    naam: &'static str,
    veld: &'static str,
    locatie: &'static str,
    soort: Soort,
    url: &'static str,
    /// Inschrijfpagina voor spelers (als de bron er geen per skirm heeft).
    inschrijven: &'static str,
    /// Tijden als de bron ze niet geeft.
    tijd: Option<(&'static str, &'static str)>,
}

const BRONNEN: [Bron; 4] = [
    Bron {
        naam: "Balls & Arrows Lelystad",
        veld: "balls-and-arrows-lelystad",
        locatie: "Balls & Arrows, Lelystad",
        soort: Soort::SkirmInControl,
        url: "https://forms.skirmincontrol.nl/ballsandarrows",
        inschrijven: "https://ballsandarrows.nl/airsoft/open-skirm-aanmelden",
        tijd: Some(("10:00", "16:00")),
    },
    Bron {
        naam: "Combat City Leiderdorp",
        veld: "combatcity",
        locatie: "Combat City, Leiderdorp",
        soort: Soort::OneCheckin,
        url: "https://onecheckin.nl/components/openevents/open_event_select.php?guid={af19c86af6494134a66bedf8140a3b08}",
        inschrijven: "https://onecheckin.nl/components/openevents/open_event_select.php?guid={af19c86af6494134a66bedf8140a3b08}",
        tijd: None,
    },
    Bron {
        naam: "Blood Bounds Lutjebroek",
        veld: "blood-bounds-lutjebroek",
        locatie: "Blood Bounds, Lutjebroek",
        soort: Soort::WooCommerce,
        url: "https://www.bloodboundsadventures.nl/wp-json/wc/store/v1/products?per_page=50",
        inschrijven: "https://www.bloodboundsadventures.nl/skirms/",
        tijd: None,
    },
    Bron {
        naam: "Gladiator Almere",
        veld: "gladiator-almere",
        locatie: "Gladiator Sports, Almere",
        soort: Soort::LaatsteZondag,
        url: "",
        inschrijven: "https://www.gladiator.nl/open-skirm",
        tijd: None,
    },
];

/// Tekst tussen `>` en `<` na `vanaf`, zonder html-entiteiten.
fn tekst_na(s: &str, vanaf: usize) -> Option<(String, usize)> {
    let b = s[vanaf..].find('>')? + vanaf + 1;
    let e = s[b..].find('<')? + b;
    let t = s[b..e].replace("&amp;", "&").replace("&nbsp;", " ").replace("&#039;", "'");
    Some((t.split_whitespace().collect::<Vec<_>>().join(" "), e))
}

fn attr(tag: &str, naam: &str) -> Option<String> {
    let i = tag.find(&format!("{naam}='")).map(|i| (i, '\'')).or_else(|| tag.find(&format!("{naam}=\"")).map(|i| (i, '"')))?;
    let b = i.0 + naam.len() + 2;
    let e = tag[b..].find(i.1)? + b;
    Some(tag[b..e].to_string())
}

/// Titel zonder veldnaam en zonder de datum in woorden ("Balls and Arrows Lelystad Skirm zaterdag 9 januari" → "Skirm").
pub fn schoon_titel(t: &str, weg: &[&str]) -> String {
    const DAGEN: [&str; 7] = ["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"];
    let mut t = t.to_string();
    for w in weg {
        if let Some(i) = t.to_lowercase().find(&w.to_lowercase()) {
            t.replace_range(i..i + w.len(), "");
        }
    }
    let woorden: Vec<&str> = t.split_whitespace().collect();
    // vanaf een weekdag gevolgd door een getal: datum in woorden
    let eind = (0..woorden.len())
        .find(|&i| DAGEN.contains(&woorden[i].to_lowercase().as_str()) && woorden.get(i + 1).is_some_and(|w| w.chars().all(|c| c.is_ascii_digit())))
        .unwrap_or(woorden.len());
    let t = woorden[..eind].join(" ");
    if t.is_empty() { "Open skirm".into() } else { t }
}

/// forms.skirmincontrol.nl: per skirm een keuzerondje `skirm-<id>` met `entree`, een label "dd-mm-jjjj - titel"
/// en daaronder de beschikbaarheid.
pub fn parse_skirmincontrol(html: &str) -> Vec<Gevonden> {
    let mut uit = vec![];
    let mut pos = 0;
    while let Some(i) = html[pos..].find("<input id='skirm-").map(|i| i + pos) {
        pos = i + 10;
        let Some(eind) = html[i..].find('>').map(|e| e + i) else { break };
        let tag = &html[i..eind];
        let (Some(id), entree) = (attr(tag, "value"), attr(tag, "entree")) else { continue };
        let Some(l) = html[eind..].find("<label").map(|l| l + eind) else { continue };
        let Some((label, na)) = tekst_na(html, l) else { continue };
        let Some(datum) = zoek_datum(&label) else { continue };
        let titel = schoon_titel(label.split_once(" - ").map(|x| x.1).unwrap_or(&label), &["Balls and Arrows Lelystad", "Balls & Arrows"]);
        let plekken = html[na..].find("<span").map(|s| s + na).and_then(|s| tekst_na(html, s)).map(|x| x.0).filter(|t| !t.is_empty());
        uit.push(Gevonden {
            bron_id: format!("skirmincontrol:{id}"),
            titel,
            start: datum.format("%Y-%m-%d").to_string(),
            prijs: entree.and_then(|e| e.replace(',', ".").parse().ok()),
            plekken,
            ..Default::default()
        });
    }
    uit
}

/// onecheckin: alle evenementen staan als JSON in `const calendarData = [...]`.
pub fn parse_onecheckin(html: &str) -> Vec<Gevonden> {
    let Some(i) = html.find("calendarData =").map(|i| i + "calendarData =".len()) else { return vec![] };
    let Some(Ok(serde_json::Value::Array(lijst))) = serde_json::Deserializer::from_str(html[i..].trim_start()).into_iter::<serde_json::Value>().next() else {
        return vec![];
    };
    lijst
        .iter()
        .filter_map(|e| {
            let x = &e["extendedProps"];
            let prijs = x["price_num"].as_f64();
            // privéfeestjes (gratis) horen niet in de agenda
            if prijs == Some(0.0) {
                return None;
            }
            let start = e["start"].as_str()?.get(..16)?.to_string();
            let plekken = if x["is_full"].as_bool() == Some(true) {
                "vol".to_string()
            } else {
                format!("{} vrij", x["seats_left"].as_i64().or_else(|| x["seats_left"].as_str()?.parse().ok())?)
            };
            Some(Gevonden {
                bron_id: format!("onecheckin:{}", x["guid"].as_str().or(e["id"].as_str())?),
                titel: schoon_titel(e["title"].as_str()?, &["Combat City"]),
                start,
                eind: e["end"].as_str().and_then(|s| s.get(..16)).map(str::to_string),
                prijs,
                plekken: Some(plekken),
                url: None,
            })
        })
        .collect()
}

/// WooCommerce Store API: skirms zijn producten met de datum in de naam ("Clubavond | 23-12-2026").
pub fn parse_woocommerce(json: &str) -> Vec<Gevonden> {
    let Ok(serde_json::Value::Array(lijst)) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    lijst
        .iter()
        .filter_map(|p| {
            let naam = p["name"].as_str()?.replace("&#8211;", "-").replace("&amp;", "&");
            let datum = zoek_datum(&naam)?;
            let titel = naam.split('|').next().unwrap_or(&naam).trim().to_string();
            let minor = p["prices"]["currency_minor_unit"].as_u64().unwrap_or(2) as i32;
            let prijs = p["prices"]["price"].as_str().and_then(|s| s.parse::<f64>().ok()).map(|c| c / 10f64.powi(minor));
            let plekken = if p["is_in_stock"].as_bool() == Some(false) {
                Some("vol".to_string())
            } else {
                p["low_stock_remaining"].as_i64().map(|n| format!("{n} vrij"))
            };
            Some(Gevonden {
                bron_id: format!("woocommerce:{}", p["id"].as_i64()?),
                titel,
                start: datum.format("%Y-%m-%d").to_string(),
                prijs,
                plekken,
                url: p["permalink"].as_str().map(str::to_string),
                ..Default::default()
            })
        })
        .collect()
}

/// Gladiator: open skirm elke laatste zondag van de maand (geen online kalender).
fn laatste_zondagen(vanaf: NaiveDate, maanden: u32) -> Vec<Gevonden> {
    (0..maanden)
        .map(|m| {
            let mm = vanaf.month0() + m;
            laatste_zondag(vanaf.year() + (mm / 12) as i32, mm % 12 + 1)
        })
        .filter(|d| *d >= vanaf)
        .map(|d| Gevonden {
            bron_id: format!("regel:gladiator:{d}"),
            titel: "Open skirm (laatste zondag van de maand)".into(),
            start: d.format("%Y-%m-%d").to_string(),
            ..Default::default()
        })
        .collect()
}

static OPGEHAALD: Mutex<Option<(String, Vec<SkirmBron>)>> = Mutex::new(None);

fn haal(url: &str) -> anyhow::Result<String> {
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(30)).user_agent("Mozilla/5.0 (compatible; skirmtak-teamagenda)").build();
    Ok(agent.get(url).call()?.into_string()?)
}

/// Alle bronnen ophalen en de agenda bijwerken (blokkerend: in `spawn_blocking`).
pub fn ophalen(app: &App) {
    let vandaag = nu_lokaal().date();
    let mut status = vec![];
    for b in &BRONNEN {
        let r: anyhow::Result<Vec<Gevonden>> = match b.soort {
            Soort::SkirmInControl => haal(b.url).map(|h| parse_skirmincontrol(&h)),
            Soort::OneCheckin => haal(b.url).map(|h| parse_onecheckin(&h)),
            Soort::WooCommerce => haal(b.url).map(|h| parse_woocommerce(&h)),
            Soort::LaatsteZondag => Ok(laatste_zondagen(vandaag, 4)),
        };
        match r {
            Ok(lijst) => {
                let lijst: Vec<_> = lijst.into_iter().filter(|g| datum_van(&g.start).is_some_and(|d| d >= vandaag)).collect();
                if let Err(e) = bewaar(app, b, &lijst) {
                    tracing::warn!("team calendar {}: {e}", b.naam);
                }
                status.push(SkirmBron { naam: b.naam.into(), aantal: lijst.len(), fout: None });
            }
            Err(e) => {
                tracing::warn!("team calendar {}: {e}", b.naam);
                status.push(SkirmBron { naam: b.naam.into(), aantal: 0, fout: Some(e.to_string()) });
            }
        }
    }
    tracing::info!("team calendar fetched: {}", status.iter().map(|s| format!("{} {}", s.naam, s.aantal)).collect::<Vec<_>>().join(", "));
    *OPGEHAALD.lock().unwrap() = Some((nu_lokaal().format("%Y-%m-%d %H:%M").to_string(), status));
}

fn bewaar(app: &App, b: &Bron, lijst: &[Gevonden]) -> anyhow::Result<()> {
    let nu = Utc::now().to_rfc3339();
    app.db.met(|c| {
        for g in lijst {
            let (start, eind) = match (b.tijd, g.start.len()) {
                (Some((s, e)), 10) => (format!("{}T{s}", g.start), Some(format!("{}T{e}", g.start))),
                _ => (g.start.clone(), g.eind.clone()),
            };
            let url = g.url.clone().unwrap_or_else(|| b.inschrijven.to_string());
            c.execute(
                "INSERT INTO skirms (bron, bron_id, veld, locatie, titel, start, eind, prijs, plekken, url, bijgewerkt)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(bron_id) DO UPDATE SET titel = ?5, start = ?6, eind = ?7, prijs = ?8, plekken = ?9, url = ?10, bijgewerkt = ?11",
                params![g.bron_id.split(':').next().unwrap_or("bron"), g.bron_id, b.veld, b.locatie, g.titel, start, eind, g.prijs, g.plekken, url, nu],
            )?;
        }
        Ok(())
    })
}

// ---------------- opslag ----------------

fn rij(r: &rusqlite::Row) -> rusqlite::Result<Skirm> {
    Ok(Skirm {
        id: r.get(0)?,
        bron: r.get(1)?,
        veld: r.get(2)?,
        locatie: r.get(3)?,
        titel: r.get(4)?,
        start: r.get(5)?,
        eind: r.get(6)?,
        prijs: r.get(7)?,
        plekken: r.get(8)?,
        url: r.get(9)?,
        status: r.get(10)?,
        notitie: r.get(11)?,
        voorgesteld_door: r.get(12)?,
        ..Default::default()
    })
}
const VELDEN: &str = "id, bron, veld, locatie, titel, start, eind, prijs, plekken, url, status, notitie, voorgesteld_door";

fn vul_aan(app: &App, c: &rusqlite::Connection, s: &mut Skirm) -> rusqlite::Result<()> {
    let mut q = c.prepare_cached("SELECT username, beschikbaar, aanmelding, ingeschreven, rijdt_mee, opmerking FROM skirm_stemmen WHERE skirm = ?1 ORDER BY username")?;
    s.stemmen = q
        .query_map([s.id], |r| {
            Ok(SkirmStem { username: r.get(0)?, beschikbaar: r.get(1)?, aanmelding: r.get(2)?, ingeschreven: r.get::<_, i64>(3)? != 0, rijdt_mee: r.get(4)?, opmerking: r.get(5)? })
        })?
        .collect::<Result<_, _>>()?;
    let mut q = c.prepare_cached("SELECT username, plekken, vertrek FROM skirm_rijders WHERE skirm = ?1 ORDER BY username")?;
    s.rijders = q.query_map([s.id], |r| Ok(Rijder { username: r.get(0)?, plekken: r.get(1)?, vertrek: r.get(2)? }))?.collect::<Result<_, _>>()?;
    s.score = s.stemmen.iter().filter_map(|st| BESCHIKBAAR.iter().find(|b| Some(b.0) == st.beschikbaar.as_deref()).map(|b| b.2)).sum();
    s.regels = regels_van(c, &s.locatie)?;
    if let Some(k) = s.veld.as_deref().and_then(|v| app.kaarten.kit(v)) {
        s.lat = Some((k.bbox[1] + k.bbox[3]) / 2.0);
        s.lon = Some((k.bbox[0] + k.bbox[2]) / 2.0);
    }
    Ok(())
}

/// Afwijkende veiligheidsregels van het veld van deze locatie (als die er zijn).
fn regels_van(c: &rusqlite::Connection, locatie: &str) -> rusqlite::Result<Option<VeldRegels>> {
    let k = korte_locatie(locatie);
    if k.is_empty() {
        return Ok(None);
    }
    let mut q = c.prepare_cached("SELECT locatie, max_bb, max_joule, tekst, door FROM veld_regels WHERE locatie = ?1 COLLATE NOCASE")?;
    q.query_row([&k], |r| Ok(VeldRegels { locatie: r.get(0)?, max_bb: r.get(1)?, max_joule: r.get(2)?, tekst: r.get(3)?, door: r.get(4)? }))
        .optional()
        .map(|r| r.filter(VeldRegels::afwijkend))
}

/// Regels van een veld opslaan (of wissen als er niets afwijkt).
pub fn regels_opslaan(app: &App, r: &VeldRegels, door: &str) -> anyhow::Result<()> {
    let k = korte_locatie(&r.locatie);
    anyhow::ensure!(!k.is_empty(), "geen veld");
    anyhow::ensure!(r.max_bb.is_none_or(|b| (0.1..=1.0).contains(&b)), "BB-gewicht tussen 0,1 en 1 gram");
    anyhow::ensure!(r.max_joule.is_none_or(|j| (0.1..=10.0).contains(&j)), "joule tussen 0,1 en 10");
    app.db.met(|c| {
        if r.afwijkend() {
            c.execute(
                "INSERT INTO veld_regels (locatie, max_bb, max_joule, tekst, door) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(locatie) DO UPDATE SET max_bb = ?2, max_joule = ?3, tekst = ?4, door = ?5",
                params![k, r.max_bb, r.max_joule, r.tekst.trim(), door],
            )
        } else {
            c.execute("DELETE FROM veld_regels WHERE locatie = ?1 COLLATE NOCASE", [&k])
        }
    })?;
    Ok(())
}

/// " ⚠ Afwijkende regels: max 0,25 g BB." of leeg.
fn regels_tekst(en: bool, s: &Skirm) -> String {
    match &s.regels {
        Some(r) if r.afwijkend() => format!(" {}", vertaalf(en, "⚠ Let op, afwijkende veldregels: {}.", &[&r.samenvatting(en)])),
        _ => String::new(),
    }
}

pub fn skirm(app: &App, id: i64) -> Option<Skirm> {
    app.db
        .met(|c| {
            let Some(mut s) = c.query_row(&format!("SELECT {VELDEN} FROM skirms WHERE id = ?1"), [id], rij).optional()? else { return Ok(None) };
            vul_aan(app, c, &mut s)?;
            Ok(Some(s))
        })
        .ok()
        .flatten()
}

pub fn overzicht(app: &App) -> TeamOverzicht {
    let gisteren = (nu_lokaal().date() - Duration::days(1)).format("%Y-%m-%d").to_string();
    let skirms = app
        .db
        .met(|c| {
            let mut q = c.prepare(&format!("SELECT {VELDEN} FROM skirms WHERE start >= ?1 AND status != 'verborgen' ORDER BY start, id"))?;
            let mut v: Vec<Skirm> = q.query_map([&gisteren], rij)?.collect::<Result<_, _>>()?;
            for s in v.iter_mut() {
                vul_aan(app, c, s)?;
            }
            Ok(v)
        })
        .unwrap_or_default();
    let leden = app.db.users().into_iter().filter(|u| u.active && !u.is_viewer()).map(|u| u.username).collect();
    let (opgehaald, bronnen) = OPGEHAALD.lock().unwrap().clone().map(|(t, b)| (Some(t), b)).unwrap_or_default();
    TeamOverzicht { skirms, leden, opgehaald, bronnen, deellink: None }
}

// ---------------- meldingen ----------------

fn wanneer(en: bool, s: &Skirm) -> String {
    const DAGEN: [&str; 7] = ["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"];
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let Some(d) = datum_van(&s.start) else { return s.start.clone() };
    let dag = d.weekday().num_days_from_monday() as usize;
    let mut t = if en { format!("{} {}", DAYS[dag], d.format("%-d %b")) } else { format!("{} {}", DAGEN[dag], d.format("%-d-%-m")) };
    if let Some(tijd) = s.start.get(11..16) {
        t += &format!(" {tijd}");
        if let Some(e) = s.eind.as_deref().and_then(|e| e.get(11..16)) {
            t += &format!("-{e}");
        }
    }
    t
}

fn chat_iedereen(app: &App, tekst: String) {
    crate::web::do_chat(app, &ChatRequest { target: Target::All, text: tekst, sender: Some("SkirmTAK".into()) }, "team");
}

fn wie_gaan(s: &Skirm) -> Vec<String> {
    s.stemmen.iter().filter(|st| st.aanmelding.as_deref() == Some("ja")).map(|st| st.username.clone()).collect()
}

/// Kaartpakket van het veld op de server zetten, zodat het in ATAK onder Data Package Manager staat.
fn kaartpakket_klaarzetten(app: &App, veld: &str) -> Option<String> {
    let (naam, zip) = app.kaarten.pakket(veld).ok()?;
    crate::marti::store_file(app, &zip, &naam, "application/x-zip-compressed", Some("team"), Some(HQ_UID), "kaartpakket").ok()?;
    Some(naam)
}

/// Elke paar minuten: herinnering de avond (19:00) voor een bevestigde skirm, en elke 6 uur de veldenagenda ophalen.
pub async fn achtergrond(app: Arc<App>) {
    let mut laatst_opgehaald: Option<std::time::Instant> = None;
    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
    loop {
        if laatst_opgehaald.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(6 * 3600)) {
            laatst_opgehaald = Some(std::time::Instant::now());
            let a = app.clone();
            let _ = tokio::task::spawn_blocking(move || ophalen(&a)).await;
        }
        herinneringen(&app, nu_lokaal());
        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
    }
}

fn herinneringen(app: &App, nu: NaiveDateTime) {
    if nu.hour() < 19 {
        return;
    }
    let morgen = (nu.date() + Duration::days(1)).format("%Y-%m-%d").to_string();
    let ids: Vec<i64> = app
        .db
        .met(|c| {
            let mut q = c.prepare("SELECT id FROM skirms WHERE status = 'bevestigd' AND herinnerd = 0 AND substr(start, 1, 10) = ?1")?;
            let v = q.query_map([&morgen], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(v)
        })
        .unwrap_or_default();
    for id in ids {
        let Some(s) = skirm(app, id) else { continue };
        let _ = app.db.met(|c| c.execute("UPDATE skirms SET herinnerd = 1 WHERE id = ?1", [id]));
        let en = app.cfg.en();
        let mut t = vertaalf(en, "⏰ Morgen: {} bij {} ({}). Gaan: {}.", &[&s.titel, &s.locatie, &wanneer(en, &s), &wie_gaan(&s).join(", ")]);
        t += &regels_tekst(en, &s);
        for r in &s.rijders {
            let mee: Vec<_> = s.stemmen.iter().filter(|st| st.rijdt_mee.as_deref() == Some(&r.username)).map(|st| st.username.as_str()).collect();
            let vertrek = if r.vertrek.is_empty() { vertaal(en, "vertrek n.t.b.") } else { &r.vertrek };
            let mee = if mee.is_empty() { vertaal(en, "nog plek").to_string() } else { mee.join(", ") };
            t += &format!(" 🚗 {} ({vertrek}): {mee}.", r.username);
        }
        t += &format!(" {}/{id}", crate::prik::url_onthouden(app));
        tracing::info!("team calendar: reminder for skirm {id}");
        chat_iedereen(app, t);
    }
}

// ---------------- API ----------------

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/team", get(api_overzicht))
        .route("/api/team/skirms.ics", get(api_ics))
        .route("/api/team/skirms/{id}/ics", get(api_ics_een))
        .route("/api/team/regels", get(api_regels).post(api_regels_opslaan))
        .route("/api/team/ophalen", post(api_ophalen))
        .route("/api/team/deellink", post(api_deellink))
        .route("/api/team/skirms", post(api_nieuw))
        .route("/api/team/skirms/{id}", get(api_skirm).delete(api_weg))
        .route("/api/team/skirms/{id}/status", post(api_status))
        .route("/api/team/skirms/{id}/stem", post(api_stem))
        .route("/api/team/skirms/{id}/rijder", post(api_rijder))
}

/// Tekst voor een iCal-eigenschap: `\`, `;`, `,` en nieuwe regels escapen (RFC 5545 3.3.11).
fn ics_tekst(x: &str) -> String {
    x.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\\n").replace(['\r', '\n'], "\\n")
}

/// Regel afbreken op 75 octets (RFC 5545 3.1), zonder een UTF-8-teken te splitsen; eindigt op CRLF.
fn ics_regel(uit: &mut String, regel: &str) {
    let mut rest = regel;
    let mut max = 75;
    while rest.len() > max {
        let mut i = max;
        while !rest.is_char_boundary(i) {
            i -= 1;
        }
        uit.push_str(&rest[..i]);
        uit.push_str("\r\n ");
        rest = &rest[i..];
        max = 74; // de spatie aan het begin telt mee
    }
    uit.push_str(rest);
    uit.push_str("\r\n");
}

/// `JJJJ-MM-DDTUU:MM` → `JJJJMMDDTUUMM00`; alleen een datum → `None`.
fn ics_tijd(s: &str) -> Option<String> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok().map(|t| t.format("%Y%m%dT%H%M%S").to_string())
}

/// iCal-agenda (RFC 5545) met bevestigde (en afgelaste) skirms, in Nederlandse tijd met VTIMEZONE.
/// Geen deellink van de prikker erin: de export is openbaar (abonneren zonder inloggen).
pub fn ics(skirms: &[Skirm], host: &str, en: bool, nu: chrono::DateTime<Utc>) -> String {
    let mut o = String::new();
    for r in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//SkirmTAK//Team Agenda//NL",
        "CALSCALE:GREGORIAN",
        "METHOD:PUBLISH",
        "X-WR-CALNAME:SkirmTAK skirms",
        "X-WR-TIMEZONE:Europe/Amsterdam",
        "REFRESH-INTERVAL;VALUE=DURATION:PT6H",
        "X-PUBLISHED-TTL:PT6H",
        "BEGIN:VTIMEZONE",
        "TZID:Europe/Amsterdam",
        "BEGIN:DAYLIGHT",
        "TZOFFSETFROM:+0100",
        "TZOFFSETTO:+0200",
        "TZNAME:CEST",
        "DTSTART:19700329T020000",
        "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU",
        "END:DAYLIGHT",
        "BEGIN:STANDARD",
        "TZOFFSETFROM:+0200",
        "TZOFFSETTO:+0100",
        "TZNAME:CET",
        "DTSTART:19701025T030000",
        "RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU",
        "END:STANDARD",
        "END:VTIMEZONE",
    ] {
        ics_regel(&mut o, r);
    }
    let stamp = nu.format("%Y%m%dT%H%M%SZ").to_string();
    for s in skirms.iter().filter(|s| s.status == "bevestigd" || s.status == "afgelast") {
        let Some(dag) = datum_van(&s.start) else { continue };
        ics_regel(&mut o, "BEGIN:VEVENT");
        ics_regel(&mut o, &format!("UID:skirm-{}@{}", s.id, ics_tekst(host)));
        ics_regel(&mut o, &format!("DTSTAMP:{stamp}"));
        match ics_tijd(&s.start) {
            Some(start) => {
                ics_regel(&mut o, &format!("DTSTART;TZID=Europe/Amsterdam:{start}"));
                // geen eindtijd: een skirmdag duurt al snel zes uur
                let eind = s.eind.as_deref().and_then(ics_tijd).unwrap_or_else(|| {
                    let t = NaiveDateTime::parse_from_str(&s.start, "%Y-%m-%dT%H:%M").unwrap() + Duration::hours(6);
                    t.format("%Y%m%dT%H%M%S").to_string()
                });
                ics_regel(&mut o, &format!("DTEND;TZID=Europe/Amsterdam:{eind}"));
            }
            None => {
                ics_regel(&mut o, &format!("DTSTART;VALUE=DATE:{}", dag.format("%Y%m%d")));
                ics_regel(&mut o, &format!("DTEND;VALUE=DATE:{}", (dag + Duration::days(1)).format("%Y%m%d")));
            }
        }
        let titel = if s.regels.as_ref().is_some_and(VeldRegels::afwijkend) { format!("⚠ {}", s.titel) } else { s.titel.clone() };
        ics_regel(&mut o, &format!("SUMMARY:{}", ics_tekst(&titel)));
        if !s.locatie.is_empty() {
            ics_regel(&mut o, &format!("LOCATION:{}", ics_tekst(&s.locatie)));
        }
        if let (Some(la), Some(lo)) = (s.lat, s.lon) {
            ics_regel(&mut o, &format!("GEO:{la:.6};{lo:.6}"));
        }
        let mut omschr = vec![];
        if let Some(r) = s.regels.as_ref().filter(|r| r.afwijkend()) {
            omschr.push(vertaalf(en, "⚠ Afwijkende veldregels: {}", &[&r.samenvatting(en)]));
        }
        if let Some(p) = s.prijs {
            omschr.push(vertaalf(en, "Entree €{}.", &[&format!("{p:.2}")]));
        }
        if !s.notitie.trim().is_empty() {
            omschr.push(s.notitie.trim().to_string());
        }
        ics_regel(&mut o, &format!("DESCRIPTION:{}", ics_tekst(&omschr.join("\n"))));
        if let Some(u) = s.url.as_deref().filter(|u| u.starts_with("http")) {
            ics_regel(&mut o, &format!("URL:{}", u.replace(['\r', '\n'], "")));
        }
        ics_regel(&mut o, if s.status == "afgelast" { "STATUS:CANCELLED" } else { "STATUS:CONFIRMED" });
        if s.status == "bevestigd" {
            // herinnering de avond ervoor (12 uur vooraf)
            for r in ["BEGIN:VALARM", "ACTION:DISPLAY", "TRIGGER:-PT12H"] {
                ics_regel(&mut o, r);
            }
            ics_regel(&mut o, &format!("DESCRIPTION:{}", ics_tekst(&s.titel)));
            ics_regel(&mut o, "END:VALARM");
        }
        ics_regel(&mut o, "END:VEVENT");
    }
    ics_regel(&mut o, "END:VCALENDAR");
    o
}

fn ics_antwoord(ics: String, bestand: &str) -> Response {
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/calendar; charset=utf-8".to_string()),
            (axum::http::header::CONTENT_DISPOSITION, format!("inline; filename=\"{bestand}\"")),
        ],
        ics,
    )
        .into_response()
}

/// Open iCal-export (`.ics`, RFC 5545) van alle bevestigde skirms: abonneren in Google/Apple/Nextcloud Agenda.
async fn api_ics(State(app): State<Arc<App>>) -> Response {
    let o = overzicht(&app);
    ics_antwoord(ics(&o.skirms, &app.cfg.hostname, app.cfg.en(), Utc::now()), "skirmtak-skirms.ics")
}

/// Eén skirm als `.ics` (op de telefoon openen = in de agenda zetten).
async fn api_ics_een(State(app): State<Arc<App>>, Path(id): Path<i64>) -> Response {
    let Some(mut s) = skirm(&app, id) else { return err(StatusCode::NOT_FOUND, "onbekende skirm") };
    if s.status != "afgelast" {
        s.status = "bevestigd".into();
    }
    ics_antwoord(ics(&[s], &app.cfg.hostname, app.cfg.en(), Utc::now()), &format!("skirm-{id}.ics"))
}

async fn api_regels(State(app): State<Arc<App>>, Auth(_u): Auth) -> Response {
    let v: Vec<VeldRegels> = app
        .db
        .met(|c| {
            let mut q = c.prepare("SELECT locatie, max_bb, max_joule, tekst, door FROM veld_regels ORDER BY locatie")?;
            let v = q.query_map([], |r| Ok(VeldRegels { locatie: r.get(0)?, max_bb: r.get(1)?, max_joule: r.get(2)?, tekst: r.get(3)?, door: r.get(4)? }))?.collect::<Result<_, _>>()?;
            Ok(v)
        })
        .unwrap_or_default();
    Json(v).into_response()
}

async fn api_regels_opslaan(State(app): State<Arc<App>>, Auth(u): Auth, Json(r): Json<VeldRegels>) -> Response {
    if u.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    match regels_opslaan(&app, &r, &u.username) {
        Ok(()) => {
            tracing::info!("{} sets field rules for {}: {}", u.username, korte_locatie(&r.locatie), r.samenvatting(false));
            ok()
        }
        Err(e) => bad(e),
    }
}

async fn api_overzicht(State(app): State<Arc<App>>, headers: axum::http::HeaderMap, Auth(u): Auth) -> Response {
    let mut o = overzicht(&app);
    if !u.is_viewer() {
        o.deellink = Some(crate::prik::url(&app, &headers));
    }
    Json(o).into_response()
}

/// Beheerder: nieuwe deellink (de oude werkt dan niet meer).
async fn api_deellink(State(app): State<Arc<App>>, headers: axum::http::HeaderMap, Admin(a): Admin) -> Response {
    crate::prik::vernieuw(&app);
    tracing::info!("{} creates a new share link", a.username);
    Json(serde_json::json!({"ok": true, "deellink": crate::prik::url(&app, &headers)})).into_response()
}

async fn api_skirm(State(app): State<Arc<App>>, Auth(_): Auth, Path(id): Path<i64>) -> Response {
    match skirm(&app, id) {
        Some(s) => Json(s).into_response(),
        None => err(StatusCode::NOT_FOUND, "onbekende skirm"),
    }
}

async fn api_ophalen(State(app): State<Arc<App>>, Admin(a): Admin) -> Response {
    tracing::info!("{} fetches the field calendar", a.username);
    let a2 = app.clone();
    let _ = tokio::task::spawn_blocking(move || ophalen(&a2)).await;
    Json(overzicht(&app)).into_response()
}

fn geldige_start(s: &str) -> bool {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok() || NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").is_ok()
}

async fn api_nieuw(State(app): State<Arc<App>>, Auth(u): Auth, Json(n): Json<SkirmNieuw>) -> Response {
    let mut locatie = n.locatie.trim().to_string();
    let veld = n.veld.filter(|v| !v.is_empty());
    if let Some(k) = veld.as_deref().and_then(|v| app.kaarten.kit(v)) {
        if locatie.is_empty() {
            locatie = format!("{}, {}", k.naam, k.plaats.split(',').next().unwrap_or_default());
        }
    }
    if n.titel.trim().is_empty() || !geldige_start(&n.start) || n.eind.as_deref().is_some_and(|e| !e.is_empty() && !geldige_start(e)) {
        return bad("titel en datum (JJJJ-MM-DD of JJJJ-MM-DDTUU:MM) zijn nodig");
    }
    let r = app.db.met(|c| {
        c.execute(
            "INSERT INTO skirms (bron, veld, locatie, titel, start, eind, prijs, url, status, notitie, voorgesteld_door, bijgewerkt)
             VALUES ('handmatig', ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'kandidaat', ?8, ?9, ?10)",
            params![veld, locatie, n.titel.trim(), n.start, n.eind.filter(|e| !e.is_empty()), n.prijs, n.url.filter(|e| !e.is_empty()), n.notitie.trim(), u.username, Utc::now().to_rfc3339()],
        )?;
        Ok(c.last_insert_rowid())
    });
    match r {
        Ok(id) => {
            if let Some(r) = n.regels.as_ref().filter(|r| r.afwijkend()) {
                let r = VeldRegels { locatie: locatie.clone(), ..r.clone() };
                if let Err(e) = regels_opslaan(&app, &r, &u.username) {
                    return bad(e);
                }
            }
            tracing::info!("{} adds a custom date to the poll: {} {}", u.username, n.start, n.titel);
            Json(serde_json::json!({"ok": true, "id": id})).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_weg(State(app): State<Arc<App>>, Admin(a): Admin, Path(id): Path<i64>) -> Response {
    let Some(s) = skirm(&app, id) else { return err(StatusCode::NOT_FOUND, "onbekende skirm") };
    // opgehaalde skirms verbergen (anders komen ze bij het volgende ophalen terug)
    let r = if s.bron == "handmatig" {
        app.db.met(|c| c.execute("DELETE FROM skirms WHERE id = ?1", [id]))
    } else {
        app.db.met(|c| c.execute("UPDATE skirms SET status = 'verborgen' WHERE id = ?1", [id]))
    };
    tracing::info!("{} deletes skirm {id} ({})", a.username, s.titel);
    r.map(|_| ok()).unwrap_or_else(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn api_status(State(app): State<Arc<App>>, Auth(u): Auth, Path(id): Path<i64>, Json(v): Json<SkirmStatusVraag>) -> Response {
    let Some(s) = skirm(&app, id) else { return err(StatusCode::NOT_FOUND, "onbekende skirm") };
    let mag = match v.status.as_str() {
        // iedereen mag een datum in de prikker zetten; terug naar de agenda: beheerder of wie hem voorstelde
        "kandidaat" => s.status == "agenda" || u.is_admin(),
        "agenda" => u.is_admin() || (s.status == "kandidaat" && s.voorgesteld_door.as_deref() == Some(&u.username)),
        "bevestigd" | "afgelast" => u.is_admin(),
        _ => return bad("onbekende status"),
    };
    if !mag {
        return err(StatusCode::FORBIDDEN, "dat mag alleen een beheerder");
    }
    let r = app.db.met(|c| {
        c.execute(
            "UPDATE skirms SET status = ?1, voorgesteld_door = COALESCE(voorgesteld_door, ?2), herinnerd = CASE WHEN ?1 = 'bevestigd' THEN herinnerd ELSE 0 END WHERE id = ?3",
            params![v.status, u.username, id],
        )
    });
    if let Err(e) = r {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    tracing::info!("{} sets skirm {id} ({}) to {}", u.username, s.titel, v.status);
    let mut gemeld = serde_json::Value::Null;
    if v.melden && v.status == "bevestigd" {
        let app2 = app.clone();
        let veld = s.veld.clone();
        let pakket = match veld {
            Some(v) => tokio::task::spawn_blocking(move || kaartpakket_klaarzetten(&app2, &v)).await.ok().flatten(),
            None => None,
        };
        let en = app.cfg.en();
        let mut t = vertaalf(en, "📅 Skirm bevestigd: {} bij {} ({}).", &[&s.titel, &s.locatie, &wanneer(en, &s)]);
        if let Some(p) = s.prijs {
            t += " ";
            t += &vertaalf(en, "Entree €{}.", &[&format!("{p:.2}")]);
        }
        t += &regels_tekst(en, &s);
        t += " ";
        t += &vertaalf(en, "Meld je aan, regel de carpool en schrijf je in bij het veld: {}/{}", &[&crate::prik::url_onthouden(&app), &s.id]);
        if let Some(p) = &pakket {
            t += " ";
            t += &vertaalf(en, "Kaartpakket {} staat klaar in Data Package Manager.", &[p]);
        }
        chat_iedereen(&app, t);
        gemeld = serde_json::json!({"chat": true, "kaartpakket": pakket});
    } else if v.melden && v.status == "afgelast" && s.status == "bevestigd" {
        let en = app.cfg.en();
        chat_iedereen(&app, vertaalf(en, "🚫 Afgelast: {} bij {} ({}).", &[&s.titel, &s.locatie, &wanneer(en, &s)]));
        gemeld = serde_json::json!({"chat": true});
    }
    Json(serde_json::json!({"ok": true, "gemeld": gemeld})).into_response()
}

async fn api_stem(State(app): State<Arc<App>>, Auth(u): Auth, Path(id): Path<i64>, Json(v): Json<StemVraag>) -> Response {
    match stem_opslaan(&app, id, &u.username, &v) {
        Ok(()) => Json(skirm(&app, id)).into_response(),
        Err(r) => r,
    }
}

/// Keuze van `wie` opslaan (webapp en deellink).
pub fn stem_opslaan(app: &App, id: i64, wie: &str, v: &StemVraag) -> Result<(), Response> {
    let Some(s) = skirm(app, id) else { return Err(err(StatusCode::NOT_FOUND, "onbekende skirm")) };
    if let Some(b) = v.beschikbaar.as_deref().filter(|b| !b.is_empty()) {
        if !BESCHIKBAAR.iter().any(|x| x.0 == b) {
            return Err(bad("onbekende keuze"));
        }
    }
    if let Some(b) = v.aanmelding.as_deref().filter(|b| !b.is_empty()) {
        if !AANMELDING.iter().any(|x| x.0 == b) {
            return Err(bad("onbekend antwoord"));
        }
    }
    if let Some(r) = v.rijdt_mee.as_deref().filter(|r| !r.is_empty()) {
        let Some(rijder) = s.rijders.iter().find(|x| x.username == r) else { return Err(bad(format!("{r} rijdt niet"))) };
        if r == wie {
            return Err(bad("je kunt niet met jezelf meerijden"));
        }
        let bezet = s.stemmen.iter().filter(|st| st.rijdt_mee.as_deref() == Some(r) && st.username != wie).count() as u32;
        if bezet >= rijder.plekken {
            return Err(bad(format!("de auto van {r} is vol")));
        }
    }
    let leeg = |o: Option<String>| o.map(|x| if x.is_empty() { None } else { Some(x) });
    let r = app.db.met(|c| {
        c.execute("INSERT OR IGNORE INTO skirm_stemmen (skirm, username) VALUES (?1, ?2)", params![id, wie])?;
        if let Some(b) = leeg(v.beschikbaar.clone()) {
            c.execute("UPDATE skirm_stemmen SET beschikbaar = ?1 WHERE skirm = ?2 AND username = ?3", params![b, id, wie])?;
        }
        if let Some(a) = leeg(v.aanmelding.clone()) {
            c.execute("UPDATE skirm_stemmen SET aanmelding = ?1 WHERE skirm = ?2 AND username = ?3", params![a, id, wie])?;
            // wie niet gaat, rijdt ook niet mee
            if a.as_deref() == Some("nee") {
                c.execute("UPDATE skirm_stemmen SET rijdt_mee = NULL WHERE skirm = ?1 AND username = ?2", params![id, wie])?;
            }
        }
        if let Some(i) = v.ingeschreven {
            c.execute("UPDATE skirm_stemmen SET ingeschreven = ?1 WHERE skirm = ?2 AND username = ?3", params![i as i64, id, wie])?;
        }
        if let Some(m) = leeg(v.rijdt_mee.clone()) {
            c.execute("UPDATE skirm_stemmen SET rijdt_mee = ?1 WHERE skirm = ?2 AND username = ?3", params![m, id, wie])?;
        }
        if let Some(o) = &v.opmerking {
            c.execute("UPDATE skirm_stemmen SET opmerking = ?1 WHERE skirm = ?2 AND username = ?3", params![o.trim(), id, wie])?;
        }
        Ok(())
    });
    r.map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn api_rijder(State(app): State<Arc<App>>, Auth(u): Auth, Path(id): Path<i64>, Json(v): Json<RijderVraag>) -> Response {
    match rijder_opslaan(&app, id, &u.username, &v) {
        Ok(()) => Json(skirm(&app, id)).into_response(),
        Err(r) => r,
    }
}

/// Zelf rijden (of niet meer) voor `wie`.
pub fn rijder_opslaan(app: &App, id: i64, wie: &str, v: &RijderVraag) -> Result<(), Response> {
    if skirm(app, id).is_none() {
        return Err(err(StatusCode::NOT_FOUND, "onbekende skirm"));
    }
    if v.plekken > 8 {
        return Err(bad("maximaal 8 plekken"));
    }
    let r = app.db.met(|c| {
        if v.plekken == 0 {
            c.execute("DELETE FROM skirm_rijders WHERE skirm = ?1 AND username = ?2", params![id, wie])?;
            // meerijders moeten een andere auto zoeken
            c.execute("UPDATE skirm_stemmen SET rijdt_mee = NULL WHERE skirm = ?1 AND rijdt_mee = ?2", params![id, wie])?;
        } else {
            c.execute(
                "INSERT INTO skirm_rijders (skirm, username, plekken, vertrek) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(skirm, username) DO UPDATE SET plekken = ?3, vertrek = ?4",
                params![id, wie, v.plekken, v.vertrek.trim()],
            )?;
            c.execute("INSERT OR IGNORE INTO skirm_stemmen (skirm, username) VALUES (?1, ?2)", params![id, wie])?;
            c.execute("UPDATE skirm_stemmen SET rijdt_mee = NULL WHERE skirm = ?1 AND username = ?2", params![id, wie])?;
        }
        Ok(())
    });
    tracing::info!("{} drives to skirm {id} with {} seats", wie, v.plekken);
    r.map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn ics_geldig() {
        let s = |id, start: &str, eind: Option<&str>, status: &str| Skirm {
            id,
            titel: "Skirm, met; tekens \\ en een héél lange titel die zeker over de vijfenzeventig octets heen gaat 🎯🎯".into(),
            locatie: "Combat City, Spijkenisse".into(),
            start: start.into(),
            eind: eind.map(str::to_string),
            status: status.into(),
            regels: Some(VeldRegels { max_bb: Some(0.25), ..Default::default() }),
            ..Default::default()
        };
        let nu = chrono::DateTime::parse_from_rfc3339("2026-12-25T12:00:00Z").unwrap().with_timezone(&Utc);
        let x = ics(&[s(1, "2027-01-01T10:00", Some("2027-01-01T16:00"), "bevestigd"), s(2, "2027-01-02", None, "afgelast"), s(3, "2027-01-03", None, "kandidaat")], "veld.example", false, nu);
        assert!(x.ends_with("END:VCALENDAR\r\n"));
        assert!(!x.replace("\r\n", "").contains('\n'), "alleen CRLF");
        for r in x.split("\r\n") {
            assert!(r.len() <= 75, "te lang: {r:?}");
        }
        let plat = x.replace("\r\n ", "");
        assert!(plat.contains("DTSTART;TZID=Europe/Amsterdam:20270101T100000\r\n"));
        assert!(plat.contains("DTEND;TZID=Europe/Amsterdam:20270101T160000\r\n"));
        assert!(plat.contains("DTSTART;VALUE=DATE:20270102\r\nDTEND;VALUE=DATE:20270103\r\n"));
        assert!(plat.contains("STATUS:CANCELLED"));
        assert!(plat.contains("DTSTAMP:20261225T120000Z"));
        assert!(plat.contains("SUMMARY:⚠ Skirm\\, met\\; tekens \\\\ en"));
        assert!(plat.contains("max 0\\,25 g BB"), "komma geëscapet");
        assert!(!plat.contains("skirm-3@"), "kandidaten horen er niet in");
        assert!(!plat.contains("/prik/"), "geen geheime deellink in een openbare agenda");
        assert_eq!(plat.matches("BEGIN:VEVENT").count(), 2);
        assert_eq!(plat.matches("BEGIN:VEVENT").count(), plat.matches("END:VEVENT").count());
        // tijd zonder eind: zes uur
        let y = ics(&[s(4, "2027-01-01T22:00", None, "bevestigd")], "h", false, nu).replace("\r\n ", "");
        assert!(y.contains("DTEND;TZID=Europe/Amsterdam:20270102T040000"));
    }

    use super::*;

    /// Opgeslagen pagina's van veldwebsites (niet in git: auteursrecht van die sites). Zonder bestand: test overslaan.
    fn voorbeeld(naam: &str) -> Option<String> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/skirm").join(naam);
        let s = std::fs::read_to_string(&p).ok();
        if s.is_none() {
            eprintln!("{} missing, test skipped", p.display());
        }
        s
    }

    #[test]
    fn skirmincontrol() {
        let Some(html) = voorbeeld("skirmincontrol.html") else { return };
        let v = parse_skirmincontrol(&html);
        assert!(v.len() >= 5, "{v:?}");
        let a = &v[0];
        assert_eq!(a.start, "2027-01-03");
        assert_eq!(a.bron_id, "skirmincontrol:1360");
        assert_eq!(a.titel, "NieuwJaar Skirm");
        assert_eq!(v[1].titel, "Skirm");
        assert_eq!(a.prijs, Some(30.0));
        assert_eq!(a.plekken.as_deref(), Some("Nog genoeg plaatsen beschikbaar."));
        assert_eq!(v[1].prijs, Some(35.0));
    }

    #[test]
    fn onecheckin() {
        let Some(html) = voorbeeld("onecheckin.html") else { return };
        let v = parse_onecheckin(&html);
        assert!(v.len() >= 10, "{}", v.len());
        let a = v.iter().find(|g| g.start == "2026-12-20T10:00").unwrap();
        assert_eq!(a.eind.as_deref(), Some("2026-12-20T14:00"));
        assert_eq!(a.titel, "Zondag Open Skirm");
        assert_eq!(a.prijs, Some(34.95));
        assert_eq!(a.plekken.as_deref(), Some("vol"));
        // gratis privéfeest niet
        assert!(!v.iter().any(|g| g.titel.contains("Birthday")));
    }

    #[test]
    fn woocommerce() {
        let Some(html) = voorbeeld("woocommerce.json") else { return };
        let v = parse_woocommerce(&html);
        let a = v.iter().find(|g| g.start == "2026-12-30").unwrap();
        assert_eq!(a.titel, "Clubavond");
        assert_eq!(a.prijs, Some(15.0));
        assert_eq!(a.plekken.as_deref(), Some("20 vrij"));
        assert!(a.url.as_deref().unwrap().contains("clubavond-30-12-2026"));
        // producten zonder datum (lidmaatschap) niet
        assert!(v.iter().all(|g| !g.titel.contains("lidmaatschap")));
    }

    /// De hele flow via de router: voorstellen, stemmen, bevestigen, aanmelden, carpool (vol), kijker, rechten.
    #[tokio::test]
    async fn flow_via_api() {
        use tower::ServiceExt;
        let dir = std::env::temp_dir().join(format!("pp-team-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cfg = skirmtak_api::Config::default();
        cfg.data_dir = dir.clone();
        cfg.mumble.enabled = false;
        // de prikpagina hieronder heeft geen Accept-Language en volgt dan de taal van de server
        cfg.language = "nl".into();
        let db = crate::db::Db::memory();
        db.met(|c| c.execute_batch(SCHEMA)).unwrap();
        db.add_user("baas", "geheim123", "admin", &["*".into()]).unwrap();
        for u in ["romeo", "hotel", "india"] {
            db.add_user(u, "geheim123", "user", &["Blauw".into()]).unwrap();
        }
        db.add_user("demo", "geheim123", "kijker", &[]).unwrap();
        let app = crate::make_app(cfg, dir.join("skirmtak.toml"), db, false).unwrap();
        let r = crate::web::router(app.clone());
        let doe = |m: &str, pad: &str, wie: &str, body: serde_json::Value| {
            let r = r.clone();
            let (m, pad, wie) = (m.to_string(), pad.to_string(), wie.to_string());
            async move {
                let login = axum::http::Request::post("/api/login").header("content-type", "application/json").body(axum::body::Body::from(serde_json::json!({"username": wie, "password": "geheim123"}).to_string())).unwrap();
                let res = r.clone().oneshot(login).await.unwrap();
                let b = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
                let token = serde_json::from_slice::<serde_json::Value>(&b).unwrap()["token"].as_str().unwrap().to_string();
                let req = axum::http::Request::builder().method(m.as_str()).uri(pad).header("authorization", format!("Bearer {token}")).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
                let res = r.oneshot(req).await.unwrap();
                let code = res.status().as_u16();
                let b = axum::body::to_bytes(res.into_body(), 1 << 22).await.unwrap();
                (code, serde_json::from_slice::<serde_json::Value>(&b).unwrap_or_default())
            }
        };
        // een opgehaalde skirm in de agenda
        let morgen = (nu_lokaal().date() + Duration::days(1)).format("%Y-%m-%d").to_string();
        bewaar(&app, &BRONNEN[0], &[Gevonden { bron_id: "skirmincontrol:1".into(), titel: "B&A skirm".into(), start: morgen.clone(), prijs: Some(35.0), ..Default::default() }]).unwrap();
        let (c, o) = doe("GET", "/api/team", "romeo", serde_json::json!(null)).await;
        assert_eq!(c, 200);
        let o: TeamOverzicht = serde_json::from_value(o).unwrap();
        assert_eq!(o.leden, ["baas", "hotel", "india", "romeo"]);
        let s = &o.skirms[0];
        assert_eq!((s.status.as_str(), s.start.as_str(), s.locatie.as_str()), ("agenda", format!("{morgen}T10:00").as_str(), "Balls & Arrows, Lelystad"));
        assert!(s.lat.is_some(), "positie uit het kaartpakket");
        let id = s.id;
        // romeo zet hem in de prikker, demo (kijker) mag niets
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/status"), "demo", serde_json::json!({"status": "kandidaat"})).await.0, 403);
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/status"), "romeo", serde_json::json!({"status": "kandidaat"})).await.0, 200);
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/status"), "romeo", serde_json::json!({"status": "bevestigd"})).await.0, 403);
        for (wie, k) in [("romeo", "voorkeur"), ("hotel", "kan"), ("india", "nee")] {
            assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/stem"), wie, serde_json::json!({"beschikbaar": k})).await.0, 200);
        }
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/stem"), "romeo", serde_json::json!({"beschikbaar": "weetniet"})).await.0, 400);
        let s: Skirm = serde_json::from_value(doe("GET", &format!("/api/team/skirms/{id}"), "romeo", serde_json::json!(null)).await.1).unwrap();
        assert!((s.score - 1.5).abs() < 1e-6, "{}", s.score);
        // beheerder bevestigt (met melding; zonder telefoons gaat de chat nergens heen)
        let (c, b) = doe("POST", &format!("/api/team/skirms/{id}/status"), "baas", serde_json::json!({"status": "bevestigd", "melden": true})).await;
        assert_eq!(c, 200, "{b}");
        assert_eq!(b["gemeld"]["chat"], true);
        // carpool: hotel rijdt met 1 plek; romeo rijdt mee; india past er niet meer bij
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/rijder"), "hotel", serde_json::json!({"plekken": 1, "vertrek": "Hoorn 8:30"})).await.0, 200);
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/stem"), "romeo", serde_json::json!({"aanmelding": "ja", "rijdt_mee": "hotel", "ingeschreven": true})).await.0, 200);
        let (c, b) = doe("POST", &format!("/api/team/skirms/{id}/stem"), "india", serde_json::json!({"rijdt_mee": "hotel"})).await;
        assert_eq!((c, b["error"].as_str()), (400, Some("de auto van hotel is vol")));
        assert_eq!(doe("POST", &format!("/api/team/skirms/{id}/stem"), "india", serde_json::json!({"rijdt_mee": "romeo"})).await.0, 400);
        let s: Skirm = serde_json::from_value(doe("GET", &format!("/api/team/skirms/{id}"), "baas", serde_json::json!(null)).await.1).unwrap();
        let romeo = s.stemmen.iter().find(|x| x.username == "romeo").unwrap();
        assert_eq!((romeo.aanmelding.as_deref(), romeo.rijdt_mee.as_deref(), romeo.ingeschreven), (Some("ja"), Some("hotel"), true));
        assert_eq!(s.rijders, [Rijder { username: "hotel".into(), plekken: 1, vertrek: "Hoorn 8:30".into() }]);
        // hotel rijdt toch niet: romeo moet een andere auto zoeken
        doe("POST", &format!("/api/team/skirms/{id}/rijder"), "hotel", serde_json::json!({"plekken": 0})).await;
        let s = skirm(&app, id).unwrap();
        assert!(s.rijders.is_empty() && s.stemmen.iter().all(|x| x.rijdt_mee.is_none()));
        // herinnering: één keer, pas vanaf 19:00 de dag ervoor
        herinneringen(&app, nu_lokaal().date().and_hms_opt(18, 0, 0).unwrap());
        assert_eq!(app.db.met(|c| c.query_row("SELECT herinnerd FROM skirms WHERE id = ?1", [id], |r| r.get::<_, i64>(0))).unwrap(), 0);
        herinneringen(&app, nu_lokaal().date().and_hms_opt(19, 5, 0).unwrap());
        assert_eq!(app.db.met(|c| c.query_row("SELECT herinnerd FROM skirms WHERE id = ?1", [id], |r| r.get::<_, i64>(0))).unwrap(), 1);
        // opnieuw ophalen verandert status en stemmen niet
        bewaar(&app, &BRONNEN[0], &[Gevonden { bron_id: "skirmincontrol:1".into(), titel: "B&A skirm (bijna vol)".into(), start: morgen.clone(), plekken: Some("5 vrij".into()), ..Default::default() }]).unwrap();
        let s = skirm(&app, id).unwrap();
        assert_eq!((s.status.as_str(), s.titel.as_str(), s.stemmen.len()), ("bevestigd", "B&A skirm (bijna vol)", 3));
        // eigen datum, en verwijderen: alleen de beheerder
        let (c, b) = doe("POST", "/api/team/skirms", "india", serde_json::json!({"veld": "gladiator-almere", "titel": "Teamtraining", "start": morgen})).await;
        assert_eq!(c, 200, "{b}");
        let eigen = b["id"].as_i64().unwrap();
        let s = skirm(&app, eigen).unwrap();
        assert_eq!((s.status.as_str(), s.locatie.as_str(), s.voorgesteld_door.as_deref()), ("kandidaat", "Gladiator Sports Almere, Almere", Some("india")));
        assert_eq!(doe("POST", "/api/team/skirms", "india", serde_json::json!({"titel": "x", "start": "morgen"})).await.0, 400);
        assert_eq!(doe("DELETE", &format!("/api/team/skirms/{eigen}"), "india", serde_json::json!(null)).await.0, 403);
        assert_eq!(doe("DELETE", &format!("/api/team/skirms/{eigen}"), "baas", serde_json::json!(null)).await.0, 200);
        assert!(skirm(&app, eigen).is_none());
        // deellink (WhatsApp): zonder inloggen, op naam
        let (_, o) = doe("GET", "/api/team", "romeo", serde_json::json!(null)).await;
        let link = o["deellink"].as_str().unwrap().to_string();
        let code = link.rsplit('/').next().unwrap().to_string();
        assert_eq!(code.len(), 16);
        assert!(doe("GET", "/api/team", "demo", serde_json::json!(null)).await.1["deellink"].is_null(), "kijker krijgt geen deellink");
        let open = |m: &str, pad: String, body: serde_json::Value| {
            let r = r.clone();
            let m = m.to_string();
            async move {
                let req = axum::http::Request::builder().method(m.as_str()).uri(pad).header("content-type", "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
                let res = r.oneshot(req).await.unwrap();
                let code = res.status().as_u16();
                let b = axum::body::to_bytes(res.into_body(), 1 << 22).await.unwrap();
                (code, String::from_utf8_lossy(&b).to_string())
            }
        };
        let (c, html) = open("GET", format!("/prik/{code}/{id}"), serde_json::json!(null)).await;
        assert_eq!(c, 200);
        assert!(html.contains("og:title") && html.contains("B&amp;A skirm (bijna vol)") && html.contains("1 gaan"), "{}", &html[..800]);
        let (c, html) = open("GET", format!("/prik/{code}"), serde_json::json!(null)).await;
        assert!(c == 200 && html.contains("skirms prikken"));
        let (c, b) = open("POST", format!("/prik/{code}/stem"), serde_json::json!({"naam": "india", "skirm": id, "aanmelding": "ja"})).await;
        assert_eq!(c, 200, "{b}");
        assert_eq!(skirm(&app, id).unwrap().stemmen.iter().find(|x| x.username == "india").unwrap().aanmelding.as_deref(), Some("ja"));
        assert_eq!(open("POST", format!("/prik/{code}/rijder"), serde_json::json!({"naam": "india", "skirm": id, "plekken": 2, "vertrek": "Hoorn"})).await.0, 200);
        assert_eq!(open("POST", format!("/prik/{code}/stem"), serde_json::json!({"naam": "demo", "skirm": id, "aanmelding": "ja"})).await.0, 400);
        assert_eq!(open("POST", format!("/prik/{code}/stem"), serde_json::json!({"naam": "onbekend", "skirm": id, "aanmelding": "ja"})).await.0, 400);
        assert_eq!(open("GET", "/prik/verkeerdecode12345/data".into(), serde_json::json!(null)).await.0, 404);
        assert_eq!(open("GET", format!("/prik/{code}/data"), serde_json::json!(null)).await.0, 200);
        // nieuwe link: de oude werkt niet meer
        assert_eq!(doe("POST", "/api/team/deellink", "romeo", serde_json::json!(null)).await.0, 403);
        assert_eq!(doe("POST", "/api/team/deellink", "baas", serde_json::json!(null)).await.0, 200);
        assert_eq!(open("GET", format!("/prik/{code}/data"), serde_json::json!(null)).await.0, 404);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tijd_en_regels() {
        assert_eq!(laatste_zondag(2027, 1), NaiveDate::from_ymd_opt(2027, 1, 31).unwrap());
        assert_eq!(laatste_zondag(2026, 12), NaiveDate::from_ymd_opt(2026, 12, 27).unwrap());
        let z = laatste_zondagen(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(), 3);
        assert_eq!(z.iter().map(|g| g.start.as_str()).collect::<Vec<_>>(), ["2027-01-31", "2027-02-28"]);
        let utc = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap();
        assert_eq!(lokaal(utc("2027-01-10T12:00")), utc("2027-01-10T13:00"));
        assert_eq!(lokaal(utc("2027-07-10T12:00")), utc("2027-07-10T14:00"));
        assert_eq!(zoek_datum("Kerst skirm| Zondag 20-12-2026"), NaiveDate::from_ymd_opt(2026, 12, 20));
    }

    /// Chatmelding in beide talen (`language`).
    #[test]
    fn melding_in_beide_talen() {
        let s = Skirm { titel: "Open skirm".into(), locatie: "Gladiator Sports".into(), start: "2027-01-31T10:00".into(), eind: Some("2027-01-31T16:00".into()), ..Default::default() };
        let tekst = |en: bool| vertaalf(en, "🚫 Afgelast: {} bij {} ({}).", &[&s.titel, &s.locatie, &wanneer(en, &s)]);
        assert_eq!(tekst(true), "🚫 Cancelled: Open skirm at Gladiator Sports (Sunday 31 Jan 10:00-16:00).");
        assert_eq!(tekst(false), "🚫 Afgelast: Open skirm bij Gladiator Sports (zondag 31-1 10:00-16:00).");
    }
}

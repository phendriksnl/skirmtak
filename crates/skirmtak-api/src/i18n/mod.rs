//! Talen van de webapp en de server: Nederlands (bron, staat in de code) en Engels (tabellen in deze map).
//! Gedeeld door `skirmtak-ui` en de server; de tests hier controleren ook de broncode van de webapp.
//!
//! - `t("Spelers")` → vaste tekst, vertaald als Engels aan staat;
//! - `tf("{} spelers aangemaakt", &[&n])` → met invullingen. `{}` gaat op volgorde; de Engelse tekst mag
//!   `{0}`, `{1}` gebruiken om de volgorde te wisselen;
//! - `t_dyn(&tekst)` → tekst van de server (foutmeldingen): vertaald als hij precies in de tabel staat.
//!
//! Nieuwe tekst? Zet hem in de code tussen `t(…)`/`tf(…)` en voeg `("Nederlands", "English")` toe aan de tabel
//! van die module. `cargo test -p skirmtak-api` faalt als er een vertaling ontbreekt.

mod app;
mod app2;
mod app3;
mod missie;
mod kaart;
mod overig;
mod server;
mod team;
mod wizard;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

static EN: AtomicBool = AtomicBool::new(false);

pub fn engels() -> bool {
    EN.load(Ordering::Relaxed)
}

pub fn zet_engels(en: bool) {
    EN.store(en, Ordering::Relaxed);
}

fn tabellen() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    app::T.iter().chain(app2::T).chain(app3::T).chain(team::T).chain(kaart::T).chain(wizard::T).chain(overig::T).chain(server::T).chain(missie::T)
}

static TABEL: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| tabellen().map(|(nl, en)| (*nl, *en)).collect());

/// Vaste tekst in de gekozen taal.
pub fn t(nl: &'static str) -> &'static str {
    if !engels() {
        return nl;
    }
    TABEL.get(nl).copied().unwrap_or(nl)
}

/// Vertalen voor één verzoek (server: taal uit `Accept-Language`), los van de globale keuze van de webapp.
pub fn vertaal(en: bool, nl: &'static str) -> &'static str {
    if en {
        TABEL.get(nl).copied().unwrap_or(nl)
    } else {
        nl
    }
}

/// Tekst die niet vast in de code staat (bijv. een foutmelding): de Engelse versie als `en` aan staat en hij
/// precies in de tabel staat, anders `None`.
pub fn vertaal_tekst(en: bool, nl: &str) -> Option<&'static str> {
    if en {
        TABEL.get(nl).copied()
    } else {
        None
    }
}

/// Als `vertaal`, met invullingen.
pub fn vertaalf(en: bool, nl: &'static str, args: &[&dyn Display]) -> String {
    vul(vertaal(en, nl), args)
}

/// Wil de browser Engels? `Accept-Language` zonder Nederlands vóór Engels → Engels.
pub fn accept_engels(accept_language: &str) -> bool {
    for deel in accept_language.split(',') {
        let l = deel.split(';').next().unwrap_or("").trim().to_lowercase();
        if l.starts_with("nl") {
            return false;
        }
        if !l.is_empty() && l != "*" {
            return true;
        }
    }
    false
}

/// Tekst met invullingen (`{}` op volgorde, of `{0}`, `{1}`).
/// Geen opmaak in het sjabloon (`{:.1}`): maak het getal vooraf op (`&format!("{x:.1}")`).
pub fn tf(nl: &'static str, args: &[&dyn Display]) -> String {
    vul(t(nl), args)
}

/// Tekst die van buiten komt (bijv. een foutmelding van de server).
pub fn t_dyn(s: &str) -> String {
    if !engels() {
        return s.to_string();
    }
    TABEL.get(s).map(|e| e.to_string()).unwrap_or_else(|| s.to_string())
}

fn vul(sjabloon: &str, args: &[&dyn Display]) -> String {
    let mut uit = String::with_capacity(sjabloon.len() + 16);
    let mut volgende = 0;
    let mut rest = sjabloon;
    while let Some(i) = rest.find(['{', '}']) {
        uit.push_str(&rest[..i]);
        let r = &rest[i..];
        if r.starts_with("{{") {
            uit.push('{');
            rest = &r[2..];
        } else if r.starts_with("}}") {
            uit.push('}');
            rest = &r[2..];
        } else if r.starts_with('{') {
            let Some(e) = r.find('}') else {
                uit.push_str(r);
                return uit;
            };
            let binnen = &r[1..e];
            let n = if binnen.is_empty() {
                volgende += 1;
                volgende - 1
            } else {
                binnen.parse().unwrap_or(usize::MAX)
            };
            match args.get(n) {
                Some(a) => uit.push_str(&a.to_string()),
                None => uit.push_str(&r[..=e]),
            }
            rest = &r[e + 1..];
        } else {
            uit.push('}');
            rest = &r[1..];
        }
    }
    uit.push_str(rest);
    uit
}

/// Aantal invullingen in een sjabloon (voor de test).
#[cfg(test)]
fn plekken(s: &str) -> std::collections::BTreeSet<usize> {
    let mut v = std::collections::BTreeSet::new();
    let (mut volgende, mut rest) = (0usize, s.replace("{{", "").replace("}}", ""));
    while let Some(i) = rest.find('{') {
        let Some(e) = rest[i..].find('}') else { break };
        let binnen = &rest[i + 1..i + e];
        v.insert(if binnen.is_empty() {
            volgende += 1;
            volgende - 1
        } else {
            binnen.parse().unwrap_or(999)
        });
        rest = rest[i + e + 1..].to_string();
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invullen() {
        assert_eq!(vul("{} van {}", &[&1, &"x"]), "1 van x");
        assert_eq!(vul("{1} by {0}", &[&"a", &"b"]), "b by a");
        assert_eq!(vul("{{letterlijk}} {}", &[&5]), "{letterlijk} 5");
        assert_eq!(vul("te weinig {} {}", &[&1]), "te weinig 1 {}");
        assert!(accept_engels("en-US,en;q=0.9"));
        assert!(!accept_engels("nl-NL,nl;q=0.9,en;q=0.8"));
        assert!(accept_engels("de-DE,de;q=0.9"));
        assert!(!accept_engels(""));
    }

    #[test]
    fn tabellen_kloppen() {
        let mut fout = vec![];
        let mut gezien = HashMap::new();
        for (nl, en) in tabellen() {
            if en.trim().is_empty() {
                fout.push(format!("lege vertaling: {nl:?}"));
            }
            if plekken(nl) != plekken(en) {
                fout.push(format!("invullingen verschillen: {nl:?} → {en:?}"));
            }
            if let Some(oud) = gezien.insert(*nl, *en) {
                if oud != *en {
                    fout.push(format!("dubbel met andere vertaling: {nl:?}: {oud:?} / {en:?}"));
                }
            }
        }
        assert!(fout.is_empty(), "{}", fout.join("\n"));
    }

    /// Elke `t("…")`/`tf("…"` in de broncode moet in een tabel staan.
    #[test]
    fn alles_vertaald() {
        let basis = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut missend = vec![];
        let mut stapel = vec![basis.join("skirmtak-ui/src"), basis.join("skirmtak/src")];
        while let Some(d) = stapel.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !p.ends_with("i18n") {
                        stapel.push(p);
                    }
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") {
                    continue;
                }
                let src = std::fs::read_to_string(&p).unwrap();
                let aanroepen = ["t(", "tf(", "vertaal(en,", "vertaalf(en,"];
                for (i, a) in aanroepen.iter().flat_map(|a| src.match_indices(a)).collect::<Vec<_>>() {
                    // alleen echte aanroepen: niet midden in een woord (bijv. `sort(`, `print(`)
                    let voor = src[..i].chars().next_back().unwrap_or(' ');
                    if voor.is_alphanumeric() || voor == '_' {
                        continue;
                    }
                    // witruimte en nieuwe regels tot de tekst; geen letterlijke tekst = geen vertaalsleutel
                    let na = &src[i + a.len()..];
                    let rest = na.trim_start();
                    if !rest.starts_with('"') {
                        continue;
                    }
                    let begin = i + a.len() + (na.len() - rest.len()) + 1;
                    let Some(lit) = letterlijk(&src[begin..]) else { continue };
                    if !TABEL.contains_key(lit.as_str()) {
                        missend.push(format!("{}: {lit:?}", p.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
        missend.sort();
        missend.dedup();
        assert!(missend.is_empty(), "{} teksten zonder vertaling:\n{}", missend.len(), missend.join("\n"));
    }

    /// Rust-stringliteral (zonder het openingsteken) tot het sluitende `"`, met escapes uitgepakt.
    fn letterlijk(s: &str) -> Option<String> {
        let mut uit = String::new();
        let mut it = s.chars();
        while let Some(c) = it.next() {
            match c {
                '"' => return Some(uit),
                '\\' => match it.next()? {
                    'n' => uit.push('\n'),
                    't' => uit.push('\t'),
                    '\\' => uit.push('\\'),
                    '"' => uit.push('"'),
                    '\'' => uit.push('\''),
                    '0' => uit.push('\0'),
                    '\n' => {
                        // regel-voortzetting: witruimte aan het begin van de volgende regel overslaan
                        let rest: String = it.clone().collect();
                        let n = rest.len() - rest.trim_start().len();
                        for _ in 0..rest[..n].chars().count() {
                            it.next();
                        }
                    }
                    'u' => {
                        let r: String = it.by_ref().take_while(|c| *c != '}').collect();
                        uit.push(char::from_u32(u32::from_str_radix(r.trim_start_matches('{'), 16).ok()?)?);
                    }
                    x => uit.push(x),
                },
                c => uit.push(c),
            }
        }
        None
    }
}

//! Eenmalige overstap: een SQLite-database van een eerdere SkirmTAK-versie (`skirmtak.db`) inlezen in SurrealDB.
//!
//! `skirmtak import-sqlite /pad/naar/skirmtak.db` leest het bestand alleen (read-only) en schrijft per tabel
//! naar dezelfde tabelnaam in SurrealDB, met de sleutel als record-id (`users:⟨romeo⟩`, `skirms:12`,
//! `profielen:['romeo', '*']`). Daarbij: 0/1 wordt true/false, JSON-tekst wordt een object, groepen worden een
//! lijst, lat/lon krijgen een GeoJSON-punt, stemmen en rijders een recordlink naar hun skirm, en de graafranden
//! (`lid_van`, `bezit`) en tellers worden opnieuw opgebouwd. Draai het met de server gestopt (SurrealKV is
//! exclusief); opnieuw draaien overschrijft dezelfde records.

use crate::db::{punt, Db};
use anyhow::{bail, Context};
use rusqlite::types::ValueRef;
use serde_json::{json, Map, Value};
use std::path::Path;

/// Hoe een tabel overgaat.
struct Tabel {
    naam: &'static str,
    /// kolommen die samen de sleutel vormen (één kolom: gewone sleutel, meer: array-sleutel)
    sleutel: &'static [&'static str],
    /// 0/1-kolommen die true/false worden
    bools: &'static [&'static str],
    /// kolommen met JSON-tekst
    json: &'static [&'static str],
    /// heeft lat/lon: GeoJSON-punt `pos` erbij
    pos: bool,
    /// kolom `skirm` wordt een recordlink naar `skirms`
    skirm_link: bool,
    /// oplopend nummer: teller bijwerken
    teller: bool,
}

const fn tb(naam: &'static str, sleutel: &'static [&'static str]) -> Tabel {
    Tabel { naam, sleutel, bools: &[], json: &[], pos: false, skirm_link: false, teller: false }
}

fn tabellen() -> Vec<Tabel> {
    vec![
        Tabel { bools: &["active"], ..tb("users", &["username"]) },
        tb("certs", &["serial"]),
        Tabel { bools: &["connected"], pos: true, ..tb("euds", &["uid"]) },
        Tabel { pos: true, ..tb("cot", &["id"]) },
        tb("files", &["hash"]),
        tb("sessions", &["token"]),
        tb("koppelcodes", &["hash"]),
        tb("api_tokens", &["hash"]),
        Tabel { bools: &["publiek"], ..tb("speler_profielen", &["username"]) },
        Tabel { teller: true, ..tb("account_aanvragen", &["id"]) },
        Tabel { json: &["rechten"], ..tb("rol_rechten", &["rol"]) },
        Tabel { teller: true, ..tb("todo_items", &["id"]) },
        Tabel { bools: &["klaar"], teller: true, ..tb("checklists", &["id"]) },
        Tabel { bools: &["annulering"], teller: true, ..tb("sos_taken", &["id"]) },
        Tabel { json: &["data"], ..tb("wallboard_projecten", &["id"]) },
        tb("speler_status", &["username"]),
        Tabel { json: &["regel"], ..tb("evenement_koppelingen", &["host"]) },
        tb("team_meta", &["k"]),
        Tabel { bools: &["herinnerd"], teller: true, ..tb("skirms", &["id"]) },
        Tabel { bools: &["ingeschreven"], skirm_link: true, ..tb("skirm_stemmen", &["skirm", "username"]) },
        Tabel { skirm_link: true, ..tb("skirm_rijders", &["skirm", "username"]) },
        tb("blokkades", &["uid"]),
        Tabel { json: &["opties"], ..tb("profielen", &["username", "uid"]) },
    ]
}

fn waarde(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::String(hex::encode(b)),
    }
}

fn lees(c: &rusqlite::Connection, tabel: &Tabel, cot_vanaf: Option<&str>) -> anyhow::Result<Vec<(Value, Map<String, Value>)>> {
    let filter = match (tabel.naam, cot_vanaf) {
        ("cot", Some(_)) => " WHERE received >= ?1",
        _ => "",
    };
    let mut st = c.prepare(&format!("SELECT * FROM \"{}\"{filter}", tabel.naam))?;
    let kolommen: Vec<String> = st.column_names().into_iter().map(str::to_string).collect();
    let mut rijen = if filter.is_empty() { st.query([])? } else { st.query([cot_vanaf])? };
    let mut uit = vec![];
    while let Some(r) = rijen.next()? {
        let mut m = Map::new();
        for (i, k) in kolommen.iter().enumerate() {
            m.insert(k.clone(), waarde(r.get_ref(i)?));
        }
        for b in tabel.bools {
            if let Some(v) = m.get_mut(*b) {
                *v = Value::Bool(v.as_i64().unwrap_or(0) != 0);
            }
        }
        for j in tabel.json {
            if let Some(v) = m.get_mut(*j) {
                if let Some(s) = v.as_str() {
                    *v = serde_json::from_str(s).unwrap_or(Value::Null);
                }
            }
        }
        if tabel.naam == "users" {
            let g = crate::db::groepen_lijst(m.get("groups").unwrap_or(&Value::Null));
            m.insert("groups".into(), json!(g));
        }
        if tabel.naam == "euds" {
            // na de overstap is nog niemand verbonden
            m.insert("connected".into(), Value::Bool(false));
        }
        if tabel.pos {
            let p = punt(m.get("lat").and_then(Value::as_f64), m.get("lon").and_then(Value::as_f64));
            m.insert("pos".into(), p);
        }
        let sleutel = match tabel.sleutel {
            [een] => m.get(*een).cloned().unwrap_or(Value::Null),
            meer => Value::Array(meer.iter().map(|k| m.get(*k).cloned().unwrap_or(Value::Null)).collect()),
        };
        if tabel.sleutel.len() == 1 && tabel.sleutel[0] == "id" {
            // het nummer zit al in het record-id
            m.remove("id");
        }
        if sleutel.is_null() {
            continue;
        }
        uit.push((sleutel, m));
    }
    Ok(uit)
}

/// Importeren; geeft per tabel het aantal records. `cot_dagen`: alleen de CoT-geschiedenis van de laatste
/// zoveel dagen (de rest van de data altijd helemaal).
pub fn sqlite(db: &Db, pad: &Path, overschrijf: bool, cot_dagen: Option<u32>) -> anyhow::Result<Vec<(String, usize)>> {
    let cot_vanaf = cot_dagen.map(|d| {
        (chrono::Utc::now() - chrono::Duration::days(d as i64)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    });
    if !pad.exists() {
        bail!("{} bestaat niet", pad.display());
    }
    let c = rusqlite::Connection::open_with_flags(pad, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .with_context(|| format!("SQLite-database {}", pad.display()))?;
    if !overschrijf && db.aantal("users") > 0 {
        bail!("de SurrealDB-database heeft al gebruikers; gebruik --overschrijf om er toch overheen te importeren");
    }
    let bestaand: Vec<String> = {
        let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
        let v = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
        v
    };
    let mut verslag = vec![];
    for tabel in tabellen() {
        if !bestaand.iter().any(|b| b == tabel.naam) {
            continue;
        }
        let rijen = lees(&c, &tabel, cot_vanaf.as_deref())?;
        let n = rijen.len();
        for blok in rijen.chunks(500) {
            let lijst: Vec<Value> = blok.iter().map(|(k, v)| json!({ "k": k, "v": v })).collect();
            let link = if tabel.skirm_link { "UPDATE type::record($t, $r.k) SET skirm = type::record('skirms', $r.v.skirm);" } else { "" };
            db.doe(
                &format!("BEGIN; FOR $r IN $rijen {{ UPSERT type::record($t, $r.k) CONTENT $r.v; {link} }}; COMMIT;"),
                json!({ "t": tabel.naam, "rijen": lijst }),
            )
            .with_context(|| format!("tabel {}", tabel.naam))?;
        }
        if tabel.teller {
            db.doe(
                "UPSERT type::record('teller', $t) SET n = math::max((SELECT VALUE record::id(id) FROM type::table($t))) ?? 0",
                json!({ "t": tabel.naam }),
            )?;
        }
        verslag.push((tabel.naam.to_string(), n));
    }
    let overgeslagen: Vec<&String> =
        bestaand.iter().filter(|b| !b.starts_with("sqlite_") && !tabellen().iter().any(|t| t.naam == b.as_str())).collect();
    if !overgeslagen.is_empty() {
        tracing::warn!("import: onbekende SQLite-tabellen overgeslagen: {overgeslagen:?}");
    }
    // graafranden opnieuw opbouwen
    db.doe(
        &format!(
            "BEGIN;
             DELETE lid_van; DELETE bezit;
             FOR $username IN (SELECT VALUE username FROM users) {{ {} }};
             FOR $e IN (SELECT id, username FROM euds WHERE username != NONE AND username != NULL) {{
                 RELATE (type::record('users', $e.username))->bezit->($e.id);
             }};
             COMMIT;",
            Db::GROEPEN_BIJWERKEN
        ),
        json!({}),
    )
    .context("graafranden opbouwen")?;
    Ok(verslag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_naar_surrealdb() {
        let dir = tempfile::tempdir().unwrap();
        let pad = dir.path().join("oud.db");
        let c = rusqlite::Connection::open(&pad).unwrap();
        c.execute_batch(
            "CREATE TABLE users (username TEXT PRIMARY KEY, password TEXT, role TEXT, groups TEXT, active INTEGER, created TEXT);
             INSERT INTO users VALUES ('romeo', 'x', 'user', 'Blauw, Rood', 1, '2026-01-01T00:00:00Z');
             CREATE TABLE euds (uid TEXT PRIMARY KEY, callsign TEXT, username TEXT, device TEXT, os TEXT, platform TEXT, version TEXT,
                 team TEXT, role TEXT, lat REAL, lon REAL, last_seen TEXT, connected INTEGER);
             INSERT INTO euds VALUES ('A1', 'Romeo', 'romeo', NULL, NULL, NULL, NULL, 'Cyan', 'Team Member', 52.529, 5.5287, 'x', 1);
             CREATE TABLE skirms (id INTEGER PRIMARY KEY, bron TEXT, bron_id TEXT, veld TEXT, locatie TEXT, titel TEXT, start TEXT,
                 eind TEXT, prijs REAL, plekken TEXT, url TEXT, status TEXT, notitie TEXT, voorgesteld_door TEXT, herinnerd INTEGER, bijgewerkt TEXT);
             INSERT INTO skirms VALUES (7, 'handmatig', NULL, NULL, '', 'Training', '2027-01-10', NULL, NULL, NULL, NULL, 'kandidaat', '', 'romeo', 0, NULL);
             CREATE TABLE skirm_stemmen (skirm INTEGER, username TEXT, beschikbaar TEXT, aanmelding TEXT, ingeschreven INTEGER, rijdt_mee TEXT, opmerking TEXT);
             INSERT INTO skirm_stemmen VALUES (7, 'romeo', 'kan', 'ja', 1, NULL, '');
             CREATE TABLE profielen (username TEXT, uid TEXT, callsign TEXT, team TEXT, rol TEXT, opties TEXT, gewijzigd TEXT);
             INSERT INTO profielen VALUES ('*', '*', '', 'Cyan', '', '{\"locale\":\"nl\"}', 'x');
             CREATE TABLE rol_rechten (rol TEXT PRIMARY KEY, rechten TEXT);
             INSERT INTO rol_rechten VALUES ('marshal', '{\"aanvragen\":true}');",
        )
        .unwrap();
        drop(c);
        let db = Db::memory();
        let v = sqlite(&db, &pad, false, Some(30)).unwrap();
        assert!(v.contains(&("skirms".to_string(), 1)), "{v:?}");
        assert_eq!(db.user("romeo").unwrap().groups, ["Blauw", "Rood"]);
        assert!(!db.euds()[0].connected);
        assert_eq!(db.euds_in_straal(52.529, 5.5287, 50.0).unwrap().len(), 1);
        assert_eq!(db.graaf_groep("Rood").unwrap()["leden"][0]["apparaten"][0]["uid"], "A1");
        let s: skirmtak_api::Skirm = db
            .rij(
                "SELECT record::id(id) AS id, titel, start, bron, status, notitie, locatie,
                    (SELECT username, beschikbaar, aanmelding, ingeschreven, rijdt_mee, opmerking FROM skirm_stemmen WHERE skirm = $parent.id) AS stemmen
                 FROM skirms:7",
                json!({}),
            )
            .unwrap()
            .unwrap();
        assert_eq!((s.id, s.stemmen.len(), s.stemmen[0].ingeschreven), (7, 1, true));
        // de teller gaat na de import verder
        assert_eq!(db.nieuw_record("skirms", json!({ "titel": "x" })).unwrap(), 8);
        let m = db.alle_rol_rechten().into_iter().find(|r| r["rol"] == "marshal").unwrap();
        assert_eq!(m["aanvragen"], true);
        assert!(sqlite(&db, &pad, false, None).is_err(), "niet zomaar over bestaande data");
        sqlite(&db, &pad, true, None).unwrap();
    }
}

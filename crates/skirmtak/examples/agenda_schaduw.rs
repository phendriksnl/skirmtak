//! Zelfstandige proef met tijdelijke bestanden, een fictieve agenda en de externe
//! SurrealDB CLI. Deze code draait niet in de server en accepteert geen databestand.
use anyhow::{ensure, Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const LOGBOEK: &str = "
CREATE TABLE wijzigingen (
  revisie INTEGER PRIMARY KEY AUTOINCREMENT, nr INTEGER NOT NULL,
  veld TEXT, titel TEXT, start TEXT, status TEXT
);
CREATE TRIGGER nieuw AFTER INSERT ON skirms BEGIN
  INSERT INTO wijzigingen(nr,veld,titel,start,status)
  VALUES(new.id,new.veld,new.titel,new.start,new.status);
END;
CREATE TRIGGER wijzig AFTER UPDATE OF veld,titel,start,status ON skirms BEGIN
  INSERT INTO wijzigingen(nr,veld,titel,start,status)
  VALUES(new.id,new.veld,new.titel,new.start,new.status);
END;
CREATE TRIGGER verwijder AFTER DELETE ON skirms BEGIN
  INSERT INTO wijzigingen(nr) VALUES(old.id);
END;";

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct AgendaItem {
    nr: i64,
    veld: Option<String>,
    titel: String,
    start: String,
    status: String,
}

fn item(r: &rusqlite::Row) -> rusqlite::Result<AgendaItem> {
    Ok(AgendaItem {
        nr: r.get("nr")?,
        veld: r.get("veld")?,
        titel: r.get("titel")?,
        start: r.get("start")?,
        status: r.get("status")?,
    })
}

trait AgendaLezer {
    fn lees(&self) -> Result<Vec<AgendaItem>>;
}

impl AgendaLezer for Connection {
    fn lees(&self) -> Result<Vec<AgendaItem>> {
        let mut stmt =
            self.prepare("SELECT id AS nr,veld,titel,start,status FROM skirms ORDER BY id")?;
        let rows = stmt.query_map([], item)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

struct Schaduw<'a>(&'a Path);

impl Schaduw<'_> {
    fn overdracht(&self, actie: &str, bestand: &Path) -> Result<()> {
        let out = Command::new(std::env::var_os("SURREAL_BIN").unwrap_or_else(|| "surreal".into()))
            .args([actie, "--ns", "proef", "--db", "agenda", "-e"])
            .arg(format!("surrealkv:{}", self.0.display()))
            .arg(bestand)
            .output()?;
        ensure!(out.status.success(), "CLI {actie}: {}", String::from_utf8_lossy(&out.stderr));
        Ok(())
    }

    fn query(&self, sql: &str) -> Result<Vec<Value>> {
        let mut child =
            Command::new(std::env::var_os("SURREAL_BIN").unwrap_or_else(|| "surreal".into()))
                .args([
                    "sql",
                    "--hide-welcome",
                    "--json",
                    "--ns",
                    "proef",
                    "--db",
                    "agenda",
                    "-e",
                ])
                .arg(format!("surrealkv:{}", self.0.display()))
            .current_dir(self.0.parent().context("tijdelijke map")?)
            .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
        writeln!(child.stdin.take().context("stdin")?, "{sql}")?;
        let out = child.wait_with_output()?;
        ensure!(
            out.status.success(),
            "CLI: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout)?;
        let response = text
            .lines()
            .map(|l| l.trim_start_matches("proef/agenda> ").trim())
            .find(|l| l.starts_with('['))
            .context("geen CLI-resultaat")?;
        let mut results: Vec<Value> = serde_json::from_str(response)?;
        ensure!(results.len() == 1, "onverwachte uitvoer");
        if sql.starts_with("DEFINE TABLE ") && results[0].is_null() {
            return Ok(vec![]);
        }
        Ok(serde_json::from_value(results.remove(0))?)
    }

    fn verwerk(&self, nr: i64, rev: i64, inhoud: &Value) -> Result<()> {
        // De verwijderrevisie blijft bewaard. Een later ontvangen oude invoer
        // mag een verwijderde speeldag niet opnieuw aanmaken.
        let record = format!("skirm:veld01_{nr}");
        let row = json!({"rev": rev, "inhoud": inhoud});
        let result = self.query(&format!(
            "IF ((SELECT VALUE rev FROM ONLY {record}) ?? 0) < {rev} \
             {{ UPSERT {record} CONTENT {row}; }} ELSE {{ SELECT * FROM {record}; }};"
        ))?;
        ensure!(result.len() == 1, "geen bevestiging");
        let saved = result[0]["rev"].as_i64().context("revisie ontbreekt")?;
        ensure!(
            saved > rev || (saved == rev && result[0]["inhoud"] == *inhoud),
            "revisieconflict"
        );
        Ok(())
    }
}

impl AgendaLezer for Schaduw<'_> {
    fn lees(&self) -> Result<Vec<AgendaItem>> {
        let rows = self.query("SELECT VALUE inhoud FROM skirm WHERE inhoud != NULL;")?;
        let mut items: Vec<AgendaItem> = serde_json::from_value(Value::Array(rows))?;
        items.sort_by_key(|s| s.nr);
        Ok(items)
    }
}

fn verwerk_rij(db: &Connection, doel: &Schaduw) -> Result<usize> {
    let mut stmt = db.prepare("SELECT * FROM wijzigingen ORDER BY revisie LIMIT 100")?;
    let batch = stmt
        .query_map([], |r| {
            let data = if matches!(r.get_ref("titel")?, rusqlite::types::ValueRef::Null) {
                Value::Null
            } else {
                json!(item(r)?)
            };
            Ok((r.get::<_, i64>("revisie")?, r.get::<_, i64>("nr")?, data))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (rev, nr, data) in &batch {
        doel.verwerk(*nr, *rev, data)?;
        db.execute("DELETE FROM wijzigingen WHERE revisie=?1", [rev])?;
    }
    Ok(batch.len())
}

fn main() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let pad = dir.path().join("agenda.db");
    let kv = dir.path().join("spiegel");
    let doel = Schaduw(&kv);
    doel.query("DEFINE TABLE skirm SCHEMALESS;")?;
    let db = Connection::open(&pad)?;
    let schema = include_str!("../src/team.rs")
        .split_once("pub const SCHEMA: &str = r#\"")
        .and_then(|(_, s)| s.split_once("\"#;"))
        .context("agendaschema")?
        .0;
    db.execute_batch(schema)?;
    db.execute_batch(LOGBOEK)?;
    db.execute_batch(
        "INSERT INTO skirms(id,bron,veld,titel,start,status,notitie) VALUES
        (1,'test','bos','Café','2027-01-03','bevestigd','alleen lokaal'),
        (2,'test',NULL,'Oefening B','2027-01-03T10:30','kandidaat','');
        BEGIN; DELETE FROM skirms; ROLLBACK;",
    )?;
    let oud = db.lees()?;
    // Simuleer een onderbreking na schrijven en vóór de lokale bevestiging.
    doel.verwerk(1, 1, &json!(oud[0]))?;
    drop(db);
    let db = Connection::open(&pad)?;
    ensure!(verwerk_rij(&db, &doel)? == 2 && doel.lees()? == oud);
    println!("OK: rollback, heropenen en dubbele levering");
    db.execute_batch(
        "UPDATE skirms SET status='afgelast' WHERE id=1; DELETE FROM skirms WHERE id=2;",
    )?;
    ensure!(verwerk_rij(&db, &doel)? == 2);
    doel.verwerk(1, 1, &json!(oud[0]))?;
    doel.verwerk(2, 2, &json!(oud[1]))?;
    ensure!(doel.lees()? == db.lees()? && verwerk_rij(&db, &doel)? == 0);
    println!("OK: afgelasting, verwijdering, oude revisies en lege wachtrij");
    let export = dir.path().join("agenda.surql");
    doel.overdracht("export", &export)?;
    ensure!(!std::fs::read_to_string(&export)?.contains("alleen lokaal"));
    let herstelpad = dir.path().join("hersteld");
    let herstel = Schaduw(&herstelpad);
    herstel.overdracht("import", &export)?;
    ensure!(herstel.lees()? == db.lees()?);
    herstel.verwerk(2, 2, &json!(oud[1]))?;
    ensure!(herstel.lees()? == db.lees()?);
    println!("OK: export zonder notities, herstel en behoud van verwijderrevisie");
    Ok(())
}

"""Lokale vergelijking met synthetische skirms; vereist de SurrealDB 3.3.0 CLI."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile


def query(path, sql):
    # Elke oproep opent de database in een nieuw proces. Geen netwerkdienst.
    result = subprocess.run(
        [os.environ.get("SURREAL_BIN", "surreal"), "sql", "--hide-welcome",
         "--json", "--ns", "proef", "--db", "agenda", "-e", f"surrealkv:{path}"],
        input=sql + "\n", text=True, capture_output=True, check=True, timeout=30, cwd=path.parent,
    )
    for line in result.stdout.splitlines():
        payload = line.removeprefix("proef/agenda> ").strip()
        if payload.startswith("["):
            answers = json.loads(payload)
            if all(isinstance(answer, list) for answer in answers):
                return answers
    raise RuntimeError(result.stdout[-1000:] + result.stderr[-500:])


def compare(db, path):
    expected = [dict(row) for row in db.execute(
        "SELECT id AS nr, veld, titel, start, status FROM skirms ORDER BY id")]
    actual, = query(path, "SELECT record::id(id) AS nr, veld, titel, start, status "
                          "FROM skirm ORDER BY nr;")
    if expected != actual:
        raise AssertionError((expected, actual))
    print(f"Gelijk na heropenen: {len(actual)} speeldagen")


def main():
    root = Path(__file__).resolve().parents[2]
    source = (root / "crates/skirmtak/src/team.rs").read_text()
    schema = source.split('pub const SCHEMA: &str = r#"', 1)[1].split('"#;', 1)[0]
    db = sqlite3.connect(":memory:")
    db.row_factory = sqlite3.Row
    db.executescript(schema)
    db.executemany("INSERT INTO skirms(id,bron,veld,titel,start,status) "
                   "VALUES (?, 'handmatig', ?, ?, ?, ?)", [
        (1, "noord", "Oefening 'A'", "2027-01-03", "bevestigd"),
        (2, None, "Oefening B", "2027-01-03T10:30", "kandidaat"),
        (3, "zuid", "Café", "2027-01-04", "verborgen"),
    ])
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "agenda"
        for change in (None, None, "UPDATE skirms SET status='afgelast' WHERE id=1",
                       "DELETE FROM skirms WHERE id=2"):
            sql = []
            if change:
                db.execute(change)
            if change and change.startswith("DELETE"):
                sql.append("DELETE skirm:2;")
            for row in db.execute("SELECT id,veld,titel,start,status FROM skirms"):
                data = dict(row)
                nr = data.pop("id")
                sql.append(f"UPSERT skirm:{nr} CONTENT {json.dumps(data, ensure_ascii=False)};")
            query(path, " ".join(sql))
            compare(db, path)
    db.close()


if __name__ == "__main__":
    main()

# SurrealDB-proef voor SkirmTAK (grafen & Live Queries)

> **Licentie-noot:** SurrealDB gebruikt de **Business Source License (BSL 1.1)** (*geen* open source).
> De SkirmTAK-hoofdrepo blijft **100% `MIT OR Apache-2.0`** op SQLite. Deze proef staat daarom in een
> **eigen losse workspace** (`experiments/surrealdb-poc/`).

## Wat deze proef demonstreert

1. **Grafen (`RELATE`):** `speler -> member_of -> team`, `speler -> attended -> event`, `event -> played_at -> veld` —
   en deelnemers per event/veld ophalen met één graafquery zonder SQL-joins.
2. **Live Queries (`LIVE SELECT`):** realtime updates op `position` zonder aparte broadcast-bus.

## Draaien

```sh
cd experiments/surrealdb-poc
cargo run
```

## Agenda vergelijken met lokale, blijvende opslag

Voer `python3 agenda_proef.py` uit vanuit deze map met Python 3.9+ en de officiële
`surreal` CLI 3.3.0 op het zoekpad (of stel `SURREAL_BIN` in). Dit is een afzonderlijke
proef naast `cargo run`. Het script gebruikt het SQLite-schema uit `team.rs`, drie
fictieve skirms en een tijdelijke SurrealKV-map die na afloop wordt verwijderd.
Een nieuw proces leest na elke stap de vijf gekozen velden terug. Verwachte aantallen:
3, 3, 3, 2. Het verwijderbesluit is expliciet in de test opgenomen; veranderingendetectie,
doorlopende synchronisatie en herstel na een crash vallen buiten de proef.
Zie het [actieplan](../../docs/nl/ACTIEPLAN-0.2.md).

## Vergelijking met SQLite

| | SQLite (standaard in SkirmTAK) | SurrealDB (PoC) |
|---|---|---|
| Licentie | Publiek domein | BSL 1.1 (*non-standard*) |
| Binary / RAM | 11,7 MB RSS voor de eerdere volledige CoreMP135-demo | Nog onder gelijke belasting meten |
| Backups | SQLite Backup API of consistente offline kopie inclusief relevante WAL-data | Versiegebonden export en herstel testen |
| Grafen & Live Queries | Handmatig via SQL + Tokio `Hub` | Ingebouwd (`RELATE`, `LIVE SELECT`) |

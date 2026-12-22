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

## Eerlijke vergelijking met SQLite

| | SQLite (standaard in SkirmTAK) | SurrealDB (PoC) |
|---|---|---|
| Licentie | Publiek domein | BSL 1.1 (*non-standard*) |
| Binary / RAM | Piepklein (11,7 MB RSS op CoreMP135) | Veel zwaarder |
| Backups | Eén `.db`-bestand (`cp`) | RocksDB / SurrealKV map |
| Grafen & Live Queries | Handmatig via SQL + Tokio `Hub` | Ingebouwd (`RELATE`, `LIVE SELECT`) |

# Architectuur-doorlichting: Tokio, `mpsc` en locks (22-12-2026)

## Gemeten stand (`crates/skirmtak/src`)

| Onderdeel | Aantal | Oordeel |
|---|---|---|
| `tokio::spawn` | **50** | Volledig async op Tokio |
| `tokio::task::spawn_blocking` | **30** | Blokkerend werk (SQLite, HTTP) netjes van de async threads gehaald |
| `std::thread::spawn` | **0** | Nul losse OS-threads |
| `mpsc::channel` / `broadcast::channel` | **27** | Bounded wachtrijen (o.a. `CLIENT_QUEUE = 2000` per client) |
| `std::sync::Mutex` / `RwLock` | **25 / 12** | **0** `clippy::await_holding_lock`-waarschuwingen |

## Direct opgelost op branch `arch-tokio-audit`

1. **`/tegels/veld/{slug}/{z}/{x}/{y}` → `spawn_blocking`:** SQLite MBTiles lezen blokkeert de async axum-executor niet meer.
2. **`clippy::await_holding_lock` geverifieerd:** 0 plekken waar een lock over een `.await` wordt vastgehouden.
3. **Gedeeld shutdown-signaal (`tokio::sync::watch::Sender<bool>` op `App`):** `iroh_net` en `zenoh_bus` (de nooit aangesloten `ingest::spawn_listener` is op 24-12-2026 verwijderd) sluiten netjes af bij Ctrl-C/restart (nul `std::future::pending()` meer!).

## Mooi voor een later moment

- Eén getypeerd `mpsc`-commandkanaal als gedeelde brug tussen `Hub`, `ingest`, `iroh` en `zenoh` (met queue-length metrics).
- `ureq` → één gedeelde async client zodra het aantal webhooks/integraties flink groeit.

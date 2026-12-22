# Rhai-scripts & spelregels (`--features rhai`)

> Stand: **optionele Cargo-feature** (`--features rhai`, puur Rust, MIT OR Apache-2.0).

**[Rhai](https://rhai.rs)** is een lichte, veilige (sandboxed) scripttaal in puur Rust — geen C-code, bouwt
statisch mee op `x86_64`, `aarch64` én `armv7` (CoreMP135), en stopt oneindige loops automatisch
(`max_operations = 50_000`).

## 1. Gebruiken in de app & via de API

- **In de webapp (Pro-modus):** ***Instellingen → Scripts (Rhai)*** → code plakken → **`▶ Uitvoeren`**.
- **Via REST (admin):**
  - `GET /api/scripts` → `{ "enabled": true|false, "max_operations": 50000, "hooks": [...] }`
  - `POST /api/scripts/run` met JSON `{ "code": "…" }` → `{ "ok": true, "output": "…" }`

```sh
curl -X POST -H 'Authorization: Bearer <TOKEN>' -H 'Content-Type: application/json' \
  -d '{"code":"set_var(\"test\", \"ok\"); log(get_var(\"test\"));"}' \
  https://tak.example.org/api/scripts/run
```

## 2. Beschikbare functies (nu al ingebouwd)

| Functie | Beschrijving |
|---|---|
| `get_var(key: &str) -> String` | Leest een live `ingest`/Wallboard-variabele (lege string als hij nog niet bestaat). |
| `set_var(key: &str, value: &str)` | Zet of overschrijft een live `ingest`/Wallboard-variabele (na succesvolle afloop opgeslagen). |
| `log(msg: &str)` | Voegt een regel toe aan het antwoord (`output`) in de UI/API. |

> **Atomisch gedrag:** mislukt het script (syntaxfout of te veel bewerkingen), dan worden gedeeltelijke
> `set_var`-aanpassingen **niet** weggeschreven.

## 3. Beschikbare `ingest` / Wallboard-variabelen

Alle sleutels die je met `set_var` (of via `POST /api/ingest/{key}` / UDP/TCP ingest) zet zijn direct zichtbaar
in `GET /api/ingest/vars` en als `{{sleutel}}` op het **Wallboard**:

- Vaste Wallboard-variabelen: `{{naam}}`, `{{online}}`, `{{blauw}}`, `{{rood}}`, `{{sos}}`, `{{tijd}}`,
  `{{pmr}}`, `{{mesh}}`, `{{weer}}`, `{{laatste_bericht}}`.
- Eigen variabelen: bijv. `vlag_a`, `vlag_b`, `score_blauw`, `score_rood`, `ronde_status`, `chrono_laatst`.

## 4. Kant-en-klare voorbeelden (werken nu al!)

### A. Capture point veroverd
```rhai
let eigenaar = get_var("vlag_b");
if eigenaar == "Blauw" {
    set_var("status_b", "Veroverd door Blauw");
    log("Doel B is in handen van Blauw!");
} else if eigenaar == "Rood" {
    set_var("status_b", "Veroverd door Rood");
    log("Doel B is in handen van Rood!");
} else {
    set_var("status_b", "Neutraal");
    log("Doel B is nog vrij.");
}
```

### B. Eenvoudige score-teller (string ↔ getal)
```rhai
let ruw = get_var("score_blauw");
let huidig = if ruw == "" { 0 } else { parse_int(ruw) };
let nieuw = huidig + 10;
set_var("score_blauw", nieuw.to_string());
log("Score Blauw is nu " + nieuw);
```

### C. Eenvoudige teller op een eigen lijst / lus
```rhai
let doelen = ["vlag_a", "vlag_b", "vlag_c"];
let blauw = 0;
let rood = 0;
for d in doelen {
    let v = get_var(d);
    if v == "Blauw" { blauw += 1; }
    if v == "Rood"  { rood  += 1; }
}
set_var("doelen_blauw", blauw.to_string());
set_var("doelen_rood",  rood.to_string());
log("Stand doelen: Blauw " + blauw + " - Rood " + rood);
```

## 5. Geplande hooks (voor later)

Deze functienamen zijn gereserveerd in `GET /api/scripts`, nog niet automatisch aangeroepen door de eventbus:

| Hook | Bedoeling |
|---|---|
| `on_ingest(key, value)` | Wordt aangeroepen zodra een ESP32/UDP/TCP/HTTP `ingest`-bericht binnenkomt. |
| `on_emergency(ev)` | Wordt aangeroepen bij `911 Alert`, `Ring The Bell`, `medic` of `CEASE FIRE`. |
| `on_tick(minuten_over)` | Periodieke klok voor ronde-herinneringen (`Nog 5 minuten!`, `ENDEX`). |

## 6. Veiligheid & grenzen

- **Sandboxed:** geen toegang tot bestanden, shell-commando's, netwerk of omgevingsvariabelen.
- **CPU-limiet:** `max_operations = 50_000` (oneindige `loop {}` breekt netjes af met een foutmelding).
- **Alleen voor beheerders (`Admin`).**

## 7. Rhai vs Flows (EdgeLink)

| | **Rhai (`--features rhai`)** | **Flows (`--features flows`)** |
|---|---|---|
| Stijl | Compact `.rhai`-tekstbestand (fijn in git) | Visueel blokjes slepen (Node-RED) |
| Externe koppelingen | Via `ingest` / API | Direct HTTP, MQTT, TCP/UDP, timers, JS |
| Grootte | Zeer licht (< 1 MB, puur Rust) | Groter (QuickJS + editor) |
| ARMv7 / CoreMP135 | Bouwt moeiteloos statisch | Mist voorgegenereerde `rquickjs-sys` armv7-bindings |

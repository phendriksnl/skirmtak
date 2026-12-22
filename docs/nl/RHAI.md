# Rhai-scripts & spelregels (`--features rhai`)

> Stand: **optionele Cargo-feature** (`--features rhai`, puur Rust, MIT OR Apache-2.0).

**[Rhai](https://rhai.rs)** is een lichte, veilige (sandboxed) scripttaal in puur Rust — geen C-code, bouwt
statisch mee op `x86_64`, `aarch64` én `armv7`, en stopt oneindige loops automatisch (`max_operations = 50_000`).

## API

- `GET /api/scripts` (admin): meldt `{ enabled, max_operations, hooks }`.
- `POST /api/scripts/run` (admin): voert `{ "code": "…" }` sandboxed uit met veilige helpers:
  - `get_var(key)` — leest een live `ingest`/Wallboard-variabele.
  - `set_var(key, value)` — zet een live `ingest`/Wallboard-variabele.
  - `log(msg)` — schrijft een regel naar de uitvoer.

## Voorbeelden

### 1. Capture point → Wallboard-variabele
```rhai
if get_var("vlag_b") == "Blauw" {
    set_var("status_b", "Veroverd door Blauw");
    log("Doel B is van Blauw!");
}
```

### 2. SOS / medic-reactie (gepland hook: `on_emergency`)
```rhai
fn on_emergency(ev) {
    if ev.kind == "911 Alert" || ev.text.contains("medic") {
        send_chat("all", "MEDIC nodig bij " + ev.callsign + "!");
        set_var("laatste_sos", ev.callsign);
    }
}
```

### 3. Ronde-timer (gepland hook: `on_tick`)
```rhai
fn on_tick(minuten_over) {
    if minuten_over == 5 {
        broadcast("Ring The Bell", "Nog 5 minuten speeltijd!");
    } else if minuten_over == 0 {
        broadcast("Ring The Bell", "ENDEX — terug naar de safe zone.");
    }
}
```

## Rhai vs Flows (EdgeLink)

- **Flows:** visueel slepen, ideaal voor HTTP, MQTT, TCP/UDP en timers.
- **Rhai:** compacte tekstbestandjes (`.rhai`) die een team makkelijk in git zet en uitwisselt.

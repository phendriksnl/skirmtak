# Sprint 29 — MAVLink → CoT brug (puur Rust)

22 december 2026 · Branch `sprint29-mavlink`

## Wat is gebouwd

Nieuwe pure-Rust module **`crates/skirmtak/src/mavlink.rs`** zonder extra crate-dependencies (`MIT OR Apache-2.0`):

- **`parse_global_position_int(&[u8])`**: decodeert **MAVLink v1 (`0xFE`)** en **MAVLink v2 (`0xFD`)** `GLOBAL_POSITION_INT` (msgid `33`) pakketten (inclusief MAVLink v2 zero-truncation).
- Valideert lengte, coördinaatgrenzen en negeert `(0, 0)` zonder GPS-fix.
- **`MavPositie::to_cot("DRONE-")`**: genereert een geldig ATAK/SkirmTAK drone-event (`a-f-A-M-F-Q`) met hoogte (`hae`), koers (`<track course="…"/>`) en automatische `stale = +15 s` vervaltijd.
- Unit tests verifiëren zowel v1 als v2, ongeldige/lege frames en round-trip door SkirmTAK’s eigen `cot::Event::parse(...)`.

## Volgende stap (optioneel)
- UDP-listener op poort `14550` koppelen aan `app.hub.publish(...)` (met eigen configsectie `[mavlink]` en CRC-16/X.25 controle voor onbetrouwbare netwerken).

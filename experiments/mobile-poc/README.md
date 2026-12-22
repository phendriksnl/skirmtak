# SkirmTAK Mobiele App — Protocol-PoC (puur Rust)

Kleine **Rust protocolkern-PoC** (`MIT OR Apache-2.0`) die als basis kan dienen voor
`skirmtak-client` + **UniFFI** onder een dunne **Android (Jetpack Compose)** of **iOS (SwiftUI)** UI.

Zie [`../../docs/nl/MOBIELE-APP.md`](../../docs/nl/MOBIELE-APP.md) voor het volledige architectuur- en UI-ontwerp.

## Draaien

```sh
cd experiments/mobile-poc
cargo test --locked
cargo run --locked
```

`chrono` berekent de vervaltijd (+90 seconden), `percent-encoding` decodeert
de koppelgegevens. De tests gebruiken ook de echte serverparser uit `cot.rs`.
De app bewaart één eigen positie in het geheugen. `pending` geeft die bij
bereik terug tot `acknowledge(id)` of de vervaltijd. Een oude bevestiging
verwijdert een nieuwere positie niet. Dit is een transportmodel; er is nog
geen verbinding met een telefoon, LoRa-radio of server.

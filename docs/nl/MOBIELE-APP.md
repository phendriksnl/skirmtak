# Moderne mobiele SkirmTAK-app: architectuur, UI-ontwerp & PoC

> Doel: een **lichte, accu-vriendelijke, handschoen-proof** Android/iOS-app als modern alternatief voor
> zware militaire TAK-clients — rechtstreeks op onze eigen Rust-protocolkern.
> *Status: ontwerp + werkende pure-Rust protocol-PoC in `experiments/mobile-poc/`.*

![UI-concept voor de mobiele SkirmTAK-app](../img/roadmap/mobile-app-ui.svg)

## 1. Waarom een eigen moderne app (naast ATAK/iTAK)?

Volledige ATAK/iTAK-ondersteuning blijft gewoon bestaan voor wie dat al gebruikt. Een eigen lichte
SkirmTAK-app lost echter precies de airsoft-pijnpunten op:
- **Snel starten:** QR scannen → direct op de kaart, zonder 15 instellingenmenu's.
- **Accuduur:** slimme GPS-intervalaanpassing (bij stilstaan langzamer, bij bewegen sneller).
- **Alles-in-één:** kaart, chat, status (`Actief` / `Hit` / `Medic`), **Mumble-spraak** en **Meshtastic (LoRa)** in één app.
- **Handschoenen & zonlicht:** grote knoppen (min. 56 dp), hoog contrast en echte OLED-nachtmodus.

## 2. Stack-vergelijking

| Stack | Voordelen | Nadelen / eerlijke noot |
|---|---|---|
| **Rust-kern (`UniFFI`) + Native UI** *(Kotlin/Compose + SwiftUI)* — **aanbevolen** | Beste accuduur, betrouwbare achtergrond-GPS (`ForegroundService`), echte BLE/USB voor Meshtastic, native mTLS/CoT v1 protobuf, Opus/Mumble & push. 100% protocolhergebruik met SkirmTAK. | Twee dunne UI-lagen (Android + iOS); iOS builds vragen Xcode/macOS. |
| **Kotlin Multiplatform / Flutter** | Eén UI-codebase voor Android & iOS. | Dubbele protocolcode naast Rust (of FFI-laag nodig). |
| **Tauri 2 / Dioxus / `egui` mobiel** | Veel hergebruik van `skirmtak-ui`. | Achtergrond-GPS, screen-off tracking en BLE/USB-serial zijn lastiger en vragen native plugins. |
| **PWA (huidige wasm-webapp)** | Werkt *nu al* zonder App Store, ideaal voor gasten/kijkers. | Geen betrouwbare achtergrond-GPS bij scherm uit, geen raw TCP/mTLS of USB-serial. |

> **Eerlijke noot over plugins:** bestaande TAK.gov / ATAK-plugins werken *niet* op een eigen client.

## 3. UI/UX-principes voor het veld

1. **4 onderste duim-tabbladen:** `Kaart` · `Chat` · `Team` · `Meer` (alles bereikbaar met één hand).
2. **Hold-to-SOS (1,5 s):** voorkomt per ongeluk SOS vanuit je broekzak of plate carrier; met duidelijke voortgangsring.
3. **Snelle status-pill:** één tik voor `Actief` · `Hit / Spawn` · `Medic` · `Pauze`.
4. **Duidelijke verbindingsbadge:** altijd zichtbaar of je op **`5G`**, **`LoRa` (Meshtastic)** of **`Offline` (wachtrij)** zit.
5. **Zonlicht- & OLED-nachtmodus:** hoog contrast buiten; echt `#000000` + amber/rood tijdens nachtspellen (spaart nachtzicht en accu).
6. **Offline eerst:** **MapLibre** vector-/MBTiles-kaarten per veld + lokale wachtrij die automatisch leegloopt zodra er weer bereik is.

## 4. Gefaseerde MVP-aanpak

1. **Fase A — `skirmtak-client` (Rust-kern, nu als PoC in `experiments/mobile-poc/`):**
   - QR-koppel-URI parser (`tak://com.atakmap.app/enroll?...` & `skirmtak://koppel?...`)
   - CoT XML positie-builder (compatibel met SkirmTAK & ATAK)
   - Offline wachtrij & transportstatus (`FiveG` / `LoRa` / `Offline`)
   - `SosHoldGuard` (1,5 s ingedrukt houden)
2. **Fase B — Android-MVP (Jetpack Compose + `UniFFI` + MapLibre):**
   - QR-scanner → eigen GPS (`ForegroundService`) → teamposities → Hold-to-SOS → chat met snelle chips.
3. **Fase C — Radio, spraak & iOS:**
   - **Meshtastic** via BLE/USB, ingebouwde **Mumble (Opus)**-spraak, **spelerkaart (`/speler`)**, en **iOS (SwiftUI)** op dezelfde Rust-kern.

## 5. De PoC draaien

```sh
cd experiments/mobile-poc
cargo test
cargo run
```

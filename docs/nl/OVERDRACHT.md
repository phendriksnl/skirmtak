# Overdracht & actuele stand (22-12-2026)

> Kort, actueel overzicht zodat we direct door kunnen met de volgende sprints. Alle code staat op GitHub (behalve
> de homelab-repo, die blijft lokaal).

## Wat draait er live?

| Omgeving | Versie / inhoud | Status |
|---|---|---|
| **Prod (`app.pewpatrol.nl`)** | **`skirmtak 0.1.13`** (47,3 MB static, **4,60 MB gzipped wasm**, topologiegraaf, zip/kaartpakket-viewers, Live Queries + SurrealQL Query-Builder, spelerprofielen + `/speler`, `/aanvraag` wachtrij, 6-rollen matrix `server_admin` vs `admin`, veldserver koppelen, Mumble admin-console, 13-pagina *Docs*-tab, gepimpte *API-explorer*, **74/74 tests groen**) | `active`, **MQTT/TLS 8883** bevestigd (`TLSv1.3`), `.vorig` bewaard |
| **Demo (`pewpatrol-demo.barfu.nl`)** | **`skirmtak 0.1.13`** (`demo / demo`, simulatie + mesh + PMR + `/publiek`) | `active` |
| **Beta (`beta.pewpatrol.nl`, CT 147)** | **`main` (`483566c`, Sprint 19, 75/75 tests groen)**: `/welkom`, opt-in `/team`, `/todo` (testerbord, 8 start-taken), `/avatar` mobiele upload + drag-and-drop, `/api/team/skirms.ics` (iCal), Open Graph op `/publiek`, *Team & Agenda* UI-polish, `Db::mag()` afgedwongen op `aanvragen` / `mumble_admin` / `flows_scripts` / `veld_koppelen`, `--slim` build-optie, Rhai `run_hook()`, **Meshtastic ATAK Plugin `1.1.42`** geüpload | `active`, HTTP `200` |
| **GitHub `main` bij aanvang Sprint 21** | **`7123cc4`** (inclusief Sprint 20 en overdracht) | zie hieronder voor de ontwikkelbranch |
| **CoreMP135 (`10.10.10.132:8085`)** | `skirmtak-demo` (23 MB static `armv7`, `--no-default-features`, **11,7 MB RAM**) + `skirmtak-lcd` (`crates/skirmtak-lcd/`, 426 KB static `armv7`, **0,74 MB RAM**) | `active`, **321 / 441 MB RAM vrij**, tabs **STATUS / QR / POORT / INFO** op `/dev/fb1` |
| **GitHub Releases** | **`v0.1.13`** (`x86_64` 47,3 MB, `aarch64` 44,5 MB, `SHA256SUMS`, **74/74 tests groen**) | `Latest` |
| **Websites & roadmaps** | `skirmtak.com`, `skirmtak.com/download/`, `roadmap.skirmtak.com`, `pewpatrol.nl`, `roadmap.pewpatrol.nl`, `pewpatrol.nl/evenement.html`, **`hendriks.pm/projecten/skirmtak/`** | HTTP `200`, voorzien van verse live `.webp`-screenshots |

## Releases & wat er in zit

- **UI-refresh (Sprint 1 & 2, live in `v0.1.3`):**
  - `crates/skirmtak-ui/src/stijl.rs`: donker leisteen + amber `#f2a541`, plus licht en systeemthema.
  - Inklapbare linkernavigatie (`Panel::left`) met groepen (*Veld*, *Spelers*, *Radio & meer*, *Beheer*, *Mijn account*) en schuifbare mobiele balk (`< 640 px`).
  - Smalle bovenbalk met klikbare `⚠ N SOS`-badge, live-stip, online-teller, kijkersbadge en taalknop.
  - `app/overzicht.rs`: live KPI-dashboard (`ONLINE` met teambadges, `NOODMELDINGEN`, `MESH (LORA)`, `PMR446 · SPRAAK`), recente berichten in teamkleur (met callsign→team-lookup) en snelle acties.
  - `app/api_docs.rs`: interactieve **API-explorer** (geïnspireerd op `p2000.barfu.nl`, MIT) — *Tokens*, *Aan de slag*, *REST* met live `▶`-knop, *Live (WS/SSE)*, *MQTT (TLS 8883)*, *Webhooks (HMAC-SHA256)* en *FTS-compat*.
  - `kaart.rs`: clustering van velden (`zoom < 10.5`) en spelers (`zoom < 13.0`, met rode `!` SOS-badge), label-achtergrond, grote `+`/`−`-zoomknoppen, mobiele `⚙ Lagen`-knop en uitgebreide **MIL-STD-2525-symbolen** (infanterie-X, verkenning-streep, pantser-ovaal, mortier-stip, medic-kruis, HQ-staf, drone/UAV).
  - Spelers & Verbindingen: zoeken, sorteren, statusstippen, teambadges, lege toestanden.
  - Commandopost: berichtkaartjes in teamkleur, zoeken & filterchips (`Alle`, `Privé`, `HQ`, `SOS`).
  - Stacked floating toasts + echte `egui::Modal`s (`vraag_venster`, `hernoem_venster`).
- **Flows (EdgeLink, Node-RED in Rust):** ingebouwd op `/flows/` (alleen beheerders) en in het tabblad Flows. Fork: `phendriksnl/edgelinkd` (branch `skirmtak`, 3 patches).
- **CoreMP135 touchscreen-app (`crates/skirmtak-lcd/`):** losse `embedded-graphics` + `qrcode`-crate voor 320×240 RGB565 (`/dev/fb1`) + `EP0110M09`.

## Vastgelegde ideeën & conceptdocumenten

| Document | Onderwerp |
|---|---|
| [BEHEER-UPDATE.md](BEHEER-UPDATE.md) | `superadmin`/onderhoudsrol (opt-in, auditlog), ZeroTier-beheer & in-app update-mechanisme (basis nu live in `v0.1.6`!) |
| [RADIO-RT950.md](RADIO-RT950.md) | Radtel RT-950 PRO & custom firmware ideeën (met wettelijke PMR446/CB/amateur-noot) |
| [HARDWARE.md](HARDWARE.md) | Externe hardware-ideeën: ESP32 capture points, bom-prop, tripwire, Shelly-sirene, trackers, smartwatch, Pelicase field-in-a-box |
| [RHAI.md](RHAI.md) | Optionele `--features rhai`: puur-Rust sandboxed spelregels, alle functies/variabelen, voorbeelden & Flows-vergelijking (`GET/POST /api/scripts*`) |
| [VELDPAKKET-AI.md](VELDPAKKET-AI.md) | Gebruikersgids: met AI objecten/zones voor een kaartpakket maken, inladen & toekomstmuziek (3D/Gaussian splatting) |
| [NOMODEM-ESP32.md](NOMODEM-ESP32.md) | Onderzoeksnotitie `jonathanmuller/NoModem`: receive-only 4G-dekkingsscanner via ingest, beperkingen, regelgeving & AGPL-3.0 |
| [MOBIELE-APP.md](MOBIELE-APP.md) | Architectuur, UI-concept (`docs/img/roadmap/mobile-app-ui.svg`) & pure-Rust PoC (`experiments/mobile-poc/`) |
| [ARCHITECTUUR-AUDIT.md](ARCHITECTUUR-AUDIT.md) | Tokio / `mpsc` / `spawn_blocking` / `await_holding_lock` audit (0 waarschuwingen) |
| [EGUI-WIDGETS-IDEEEN.md](EGUI-WIDGETS-IDEEEN.md) | `DragAndDrop` team-bord, `ProgressBar`, `zoom_factor` schaalknop, `CompletionPopup`, sparklines, `DatePickerButton` |
| `experiments/surrealdb-poc/` | Losse SurrealDB 3.3 workspace (BSL 1.1): **grafen (`RELATE`)** & **Live Queries (`LIVE SELECT`)** |
| `deploy/wireshark/` | Wireshark Lua-dissectors (`skirmtak_cot.lua` & `skirmtak_ingest.lua`) |
| **Fotoalbums per speeldag** | Idee op roadmaps: spelers uploaden foto's bij een event (EXIF-GPS strippen), camera-icoon op replay-tijdlijn |
| **Branch `sprint4-webview`** | WIP `egui_webview 0.3` (popup tekent al over Flows heen, maar Node-RED binnenin bleef hangen op `bodyLen: 236` — bewust niet in `main`) |
| [EVENEMENT.md](EVENEMENT.md) / `../EVENTS.md` | Evenementmodus: organisatie draait evenementserver, teams koppelen teamserver, **kanten (rood/blauw)**, marshals, scorebord |
| [NABV.md](NABV.md) / `../NABV.md` | Landelijke bond (NABV) als rootserver: velden, teams, OIDC-lidmaatschap & inschrijf-API (AVG-minimalisatie, geen live GPS-tracks naar de bond) |
| [TELEFONIE.md](TELEFONIE.md) / `../TELEPHONY.md` | SIP naast Mumble (`rustpbx` draait al op `bee` CT 100!): SOS-belronde, DECT voor marshals, luidsprekers, veldtelefoon als doel, Whisper |
| [ZEROTIER-ZENOH.md](ZEROTIER-ZENOH.md) | ZeroTier (naast SkirmTAK i.v.m. `nonfree/`-licentie) & Zenoh (Apache-2.0 OF EPL-2.0) als sensor-/telemetriebus |
| [COREMP135.md](COREMP135.md) | Live resultaten & `armv7-unknown-linux-musleabihf`-buildhandleiding (Nix `zig-rw` workaround, `--no-default-features`) |
| [UI-PLAN.md](UI-PLAN.md) & [UI-WIDGETS.md](UI-WIDGETS.md) | UI-patronen uit P2000 (MIT), vertoon (MIT) en kaartpraat (`UNLICENSED`, eerst licentie kiezen of herschrijven) |
| Roadmaps | 3D-veld met Gaussian splatting ([Brush](https://github.com/ArthurBrussee/brush), Apache-2.0), evenementmodus, telefonie, NABV + `airsoftmap.nl`, commandostructuur, **directe USB RTL-SDR**, ZeroTier/Zenoh, CoreMP135, modernere ATAK-CIV-client (lange termijn) |

## Sprint 22

Ontwikkelbranch `sprint22-sos` volgt op `sprint21-veldpost-agenda` (`10da9cc`).
Zie [SOS-taken](SPRINT22.md) voor de bediening, opslag en resterende veldproeven.

## Werkvolgorde vanaf Sprint 21

De [webuitgave](https://actiepunten.pewpatrol.nl/) bevat beide documenten als webtekst en pdf
en het interactieve klikmodel. De generator staat in `pewpatrol/scripts/actiepunten.cjs`.
De cijfers in het rapport zijn de nulmeting op `7123cc4`. Op `sprint21-veldpost-agenda`
zijn de vertalingen aangevuld, test- en buildfeatures gelijkgetrokken en de tellingen
van verbindingen en spelerposities apart benoemd. **Beta is inmiddels bijgewerkt vanaf de ontwikkelbranch**
(standaardbuild zonder Rhai); de Sprint 19-regel bovenaan beschrijft de vorige situatie.
Zie [testresultaten en grenzen](SPRINT21.md) voor de actuele stand.

Lees het [architectuurrapport](ARCHITECTUURRAPPORT-2026-12.md) en het
[actieplan richting 0.2](ACTIEPLAN-0.2.md) voor de voorgestelde volgorde en releasecriteria.
Er is een [klikbaar UI-concept](VELDPOST-CONCEPT.html) met fictieve gegevens.
SQLite blijft leidend tijdens de [aparte agendaproef](../../experiments/surrealdb-poc/README.md).
Reticulum/LXMF is een onderzoeksoptie. De onderstaande wensenlijst geeft geen toestemming voor uitrol.

## Eerdere wensenlijst (na `main` `25059d2`)

1. **Release `v0.1.14` (alles van Sprints 17–20):** taggen, `scripts/build.sh` (`x86_64` + `aarch64` + `SHA256SUMS`), GitHub Release, en uitrollen naar prod (`app.pewpatrol.nl`, CT 142) + `pewpatrol/SKIRMTAK_VERSIE` ophogen.
2. **Feedback uit `/todo` op `beta.pewpatrol.nl`:** openstaande testpunten/bugs oppakken.
3. **Koppelingen & opruimwerk:**
   - **Veldserver live koppelen:** de `skirmtak://koppel?…`-code uit `POST /api/evenement/verbinden` direct een live federatie-WebSocket laten openen zonder herstart.
   - **Flows:** 5 rode EdgeLinkd-laadmeldingen (`serialport`/`cbor`) en header-titel `"EdgeLinkd"` → `"SkirmTAK Flows"` opruimen in de fork; evt. `sprint4-webview` (`bodyLen: 236`) onderzoeken.
   - **CoreMP135:** demo-spelers- en `ENDEX`-knop toevoegen aan `crates/skirmtak-lcd/`; DHCP-reservering voor `be:78:b8:f6:8d:59` weer vastzetten (staat nu op `.164` i.p.v. `.144`).
   - **Telefonie:** proefkoppeling met `rustpbx` op `bee` CT 100.
   - **Mobiele app (Fase B):** `skirmtak-client` + UniFFI + Android Jetpack Compose MVP (MapLibre + offline MBTiles + `ForegroundService` GPS + Hold-to-SOS).
   - **Fotoalbums per speeldag:** foto's uploaden (EXIF-GPS strippen) met camera-icoon op replay-tijdlijn.

## Wacht op jouw teken

- **MX-records** voor `skirmtak.com` en `pewpatrol.nl`.
- **Plugins** uploaden naar prod.
- **Homelab-repo** commits blijven lokaal (niet pushen).

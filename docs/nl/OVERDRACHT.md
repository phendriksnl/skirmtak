# Overdracht & actuele stand (23-12-2026 — v0.2.1 / Sprint 37)

> Actueel overzicht zodat elke volgende sessie direct verder kan. Alle code staat op GitHub (`phendriksnl/skirmtak`).
> De homelab-repo en veldscan-werkmap (`~/projecten/bloodbounds-3d`) blijven uitsluitend lokaal.

## 1. Wat draait er live?

| Omgeving | Versie / inhoud | Status |
|---|---|---|
| **Prod (`app.pewpatrol.nl`, CT 142)** | **`skirmtak v0.2.1`** (`9d8476b`, **Sprints 1–36** + Mumble-codecfix): FastFrame v0.20.0 UI, Wallboards, LifeState, SOS-taken, `PrioriteitOutbox`, MAVLink, checklists, browser-GPS, live PMR-spraak-toggle per kanaal (`/api/mumble/pmr_spreken`), Mumla codec-fix | `active`, HTTPS `200`, backup `/usr/local/bin/pewpatrol.vorig` |
| **Beta (`beta.pewpatrol.nl`, CT 147)** | **`skirmtak v0.2.1`** (`d3d6429`, incl. **Sprint 37 MeshCore Open TAK-gateway β** in aparte groep `MCTest` met `mc-test` + `mc-ontvanger`, en Meshtastic ATAK Plugin `1.1.42`) | `active`, HTTP `200`, backup `/usr/local/bin/pewpatrol.voor-meshcore` |
| **GitHub Release** | **[`v0.2.1`](https://github.com/phendriksnl/skirmtak/releases/tag/v0.2.1)** (tag `4ade871`) | `Latest` |
| **GitHub `main`** | **`a959c8f`** (bevat **Sprint 34–37** + Mumble-fix + MeshCore beta-docs + meshtolk-roadmap) — **90/90 servertests**, **3/3 API-/vertaaltests**, `rooktest.sh` & `meshcore-e2e.sh` groen | gepusht |
| **CoreMP135 (`10.10.10.132:8085`)** | `skirmtak-demo` (23 MB static `armv7`, `--no-default-features`) + `skirmtak-lcd` (`320×240` touchscreen) | `active` |
| **PMR-radio (`bee`)** | `pmr-audio.service` (TCP 7355) + `pmr-tx.service` (TCP 7356 met `flock -F -w 0.4` fix `ed95c51` tegen USB-conflict) | `active` |
| **Actiepunten-site** | `https://actiepunten.pewpatrol.nl/` (rapporten, pdf’s, klikmodel — loopt nog achter op Sprint 36/37) | HTTP `200`, `noindex, noarchive` |
| **3D-veldscan lab (CT 143)** | `bloodbounds.barfu.nl` (achter wachtwoord, `noindex`): Blood Bounds 3D-viewer, AHN-georeferentie, gatenkaart, 2D-baseline opvulling, 7 klikbare zomer-referentiepins (`@FoggyGogglesNL`, met toestemming) & ATAK Data Package (`bloodbounds-atak-concept.zip`). Wachtwoord: `BLOODBOUNDS_WEB` in `geheimen.env`. | `active`, `401` zonder / `200` met wachtwoord |

> **Let op:** De MeshCore-gateway op beta is synthetisch end-to-end getest over TLS (`pewpatrol-demo.barfu.nl:18089`). Voor productie geldt altijd eerst afzonderlijke toestemming.

---

## 2. Sprints 21–37 (overzicht)

- **Sprint 21 (`sprint21-veldpost-agenda`):** mobiele veldpost, live WebSocket-herstel (`LIVE_READY` / `LIVE_HEARTBEAT`), `db.rs::insert_cots` transactierollback, historie-metrics, drie automatische Rhai-hooks (`on_ingest`, `on_emergency`, `on_tick`), `agenda_schaduw` SurrealDB 3.3 proef, 143 Engelse vertalingen, `--slim` build (`21,5 MB` vs `47,5 MB`). Zie [SPRINT21.md](SPRINT21.md).
- **Sprint 22 (`sprint22-sos`):** blijvende **SOS-taken** in SQLite (`GET /api/sos`, `POST /api/sos/{id}/bevestig|afronden`), gescheiden van het toestelsignaal, als zwevende overlay rechtsboven. Zie [SPRINT22.md](SPRINT22.md).
- **Sprint 23–25 (`fastframe-ui` + `fastframe-ui-editor` v0.20.0, MIT):**
  - 4 looks (**FastFrame**, **Signal**, **shadcn**, **Studio**) & **30+ kleurthema’s** (eigen `SkirmTAK` + built-in + 21 presets zoals Catppuccin, Gruvbox, Tokyo Night, Solarized, Everforest, Flexoki, macOS Classic).
  - **Gekleurde zijmenu-iconen als standaard** (`Kleur / Grijs` keuze in *Account → Uiterlijk & Thema*).
  - **CodeEditor** (`fastframe-ui-editor`) in **Rhai-scripts**, **API-explorer** en **Live Query-Builder** (regelnummers, syntaxkleuren, `Ctrl+F`).
  - **Rol-badges met icoon** (`server_admin`, `admin`, `marshal`, `team_lead`, `user`, `kijker` + veldrollen).
  - **Breadcrumbs** (`Instellingen`, `API`, `Docs`, `Account`).
  - **Wallboard `Carousel`** + **Vertoon-stijl projecten & schermkoppeling**.
  - **`Combobox::multiple`** (rechten per rol & groepen/tags per speler met vrij typen).
  - **`Dialog` / `AlertDialog::destructive`** (o.a. `Opties` op Spelers-kaarten, naam wijzigen, spelerkaart, Query-Builder, bevestigingsvraag).
  - **`DescriptionList`**, **`Form`** (nieuwe speler aanmelden), **`GridLayout`** (`localStorage` op Overzicht), **`Message`/`Bubble` alignment** (Commandopost-chat), **`Progress`** (PDOK-tegeldownloads), **alle 38 `Toggle`-schuifjes**, **`Toolbar`s** (*Spelers*, *Verbindingen*, *Certificaten*, *Bestanden*), **`Command Palette` (`Ctrl+K`)**, **`StatusBar`**, **`AvatarGroup`**, **compacte LinkedIn-stijl Spelers-kaarten**, **`ColorPicker`**, **Account header wash + `Scrollable`**, **rows parting (`reduced_motion`)**.
  - **Ronde foto-avatars** (wasm-safe `avatar_inbox` wachtrij zonder `parking_lot` panic!) + **avatar-uploadfix** (`?token=` + `Authorization: Bearer`).
  - Zie [FASTFRAME.md](FASTFRAME.md).
- **Sprint 26 (Fase B):** Wallboard-projecten in SQLite (`GET/PUT /api/wallboards`), **`Opslaan naar server`** + **`Kiosk-URL kopiëren`** (`/wallboard/{scherm}`).
- **Sprint 27:** **TAK LifeState** (`ACTIEF / HIT / SPAWN / MEDIC / PAUZE`) in SQLite (`speler_status`), API (`GET /api/lifestate`, `POST /api/me/status`, `POST /api/users/{u}/status`), 1-tap balk in *Account* en badges op *Spelers*-kaarten.
- **Sprint 28:** OpenMANET / Deck **`PrioriteitOutbox`** (SOS → chat → markers → nieuwste positie per UID), SQLite-opslag voor evenementkoppelingen (`evenement_koppelingen`) en deterministische **drie-server 90s uitvalproef**. Zie [SPRINT28.md](SPRINT28.md).
- **Sprint 29 & 31:** pure-Rust **MAVLink v1/v2 `GLOBAL_POSITION_INT` → CoT drone-brug** met **CRC-16/X.25** validatie en optionele UDP-listener (`SKIRMTAK_MAVLINK_UDP`). Zie [SPRINT29-MAVLINK.md](SPRINT29-MAVLINK.md).
- **Sprint 30:** optimalisatie- & schoonmaakronde (**0 compilerwaarschuwingen** in `skirmtak`, `skirmtak-api` en `skirmtak-ui`).
- **Sprint 32:** **PDOK (8 cm + BRT) + OpenTopoMap + Esri World (Satellite & Topo)** uit `joshuafuller/ATAK-Maps` (MIT) direct in elke connectie-`.zip` + metrische/accu-defaults + **ATAK-Maps kaart** in *Bestanden* + **Docker / Podman / Unraid / Kubernetes** pakket (`Dockerfile`, `docker-compose.yml`, `deploy/docker/*`, [DOCKER.md](DOCKER.md)).
- **Sprint 33:** **ExCheck live checklists** (SQLite + API + *Overzicht*-paneel met `Progress` & `Toggle`) + **WebTAK-stijl Browser-GPS (`Track Location`)** (`POST /api/me/location` + 1-klik kaart in *Account*).
- **Sprint 34 (`fa47331`):** EdgeLinkd-herstart onder write-lock, FastFrame-werkbalk, thema-achtergrond, tokengebruik en Ctrl+K-overlayfix.
- **Sprint 35 (`e662a4a`):** instelling `mumble.pmr_spreken` voor onderlinge spraak op PMR-kanalen zonder fysieke zender (standaard uit).
- **Sprint 36 (`cbe49c1`) + Mumble-codecfix (`9d8476b`):** live schakelaar **Spraak aan / Alleen luisteren** per PMR-kanaal (`/api/mumble/pmr_spreken`), expliciete proto2-codecvelden (`beta=0`) en TCP-controleberichtfix voor Mumla; tweerichtings-Opus getest en op beta + productie uitgerold.
- **Sprint 37 (`d3d6429`, `3a89c71`):** opt-in **MeshCore Open TAK-gateway** (β, alleen posities, `[[meshcore]]`, `MC.<event>.<group>.<key4>`, `/api/meshcore`, **Mesh & LoRa**-paneel, beheerderskaart, `scripts/meshcore-e2e.sh`). Op beta ingericht met aparte testgroep `MCTest` (`mc-test` + `mc-ontvanger`). Zie [MESHCORE-OPEN-TAK.md](MESHCORE-OPEN-TAK.md).
- **Veldscans & ATAK Data Packages (23-12-2026):**
  - **Blood Bounds Area (Lutjebroek):** lokale werkmap `~/projecten/bloodbounds-3d` (niet in publieke repo) + afgeschermde site CT 143 (`bloodbounds.barfu.nl`) met AHN-georeferentie, gatenkaart (9% gat / 15% dun), CPU-opschoonmeting (6,1–6,3% weg), 2D-baseline opvulling met masker (75,7% gemeten / 24,2% buur / 0,1% PDOK), 7 klikbare zomer-referentiepins (`@FoggyGogglesNL`, met toestemming) in de 3D-viewer en `bloodbounds-atak-concept.zip`.
  - **[Balls & Arrows Lelystad POC](BALLS-AND-ARROWS-POC.md):** overzicht van bestaande `objecten.geojson` (50 objecten) + website-info + video-analyse (`x4_JTREMOoQ`, `@airsoft-imre-nl`, kale winter) + Facebook als latere optie.

---

## 3. Roadmap, open voorstellen & ideeën

### Kortetermijn (`v0.2.1` & daarna)
1. **Release `v0.2.1`** bouwen en uitrollen naar beta/prod (brengt Sprint 32 & 33 live).
2. **Mission Planning Editor & Mission Packages** (`/api/missions`, waypoints/objectives, fasen, briefing en 1-klik `.zip` export met `MANIFEST/manifest.xml`).
3. **Geo-getagde foto’s (GeoCam-stijl)** — foto’s uploaden met GPS-coördinaat en live preview-pin op de kaart.
4. **Commandopost `SplitView`** (`fastframe_ui::SplitView` — kanalenlijst links, `MessageScroller` + datum-`Marker`s rechts).
5. **`Table` met `.attached()` toolbar** op *Certificaten*, *Verbindingen* en *Bestanden*.
6. **Volledige `vertoon`-editor integratie** (`vertoon-model` + `vertoon-editor`, MIT) voor rijkere Wallboard-slides en meerschermbeheer.

### MeshCore Open TAK (goedgekeurd 23-12-2026, zie [MESHCORE-OPEN-TAK.md](MESHCORE-OPEN-TAK.md))
1. **Sprint 37 — gateway, verbindingspakket en positieweergave** *(actief, branch `sprint37-meshcore`)*: opt-in TLS-gatewayaccount per team, afzonderlijke spelers `MC.<evenement>.<groep>.<key4>`, strenge invoercontrole, alleen naar de eigen groep, status in **Mesh & LoRa** en op de beheerderskaart. Lokaal getest (unit + `scripts/meshcore-e2e.sh`) en op **beta** uitgerold met testgroep `MCTest` (synthetische positie end-to-end geslaagd). Volgende stap: echte Android-telefoon + companion-radio’s.
2. **Sprint 38 — teamchat, SOS, rollen en kaartmarkeringen:** één pin met wijzigen/verwijderen, oefen-SOS met annulering (geen dubbele SOS-taken), daarna beperkte teamchat. Pas na geslaagde Sprint 37-veldproef.
3. **Sprint 39 — offline veldproef, MediaMesh-onderzoek, eventueel zelfstandige Rust-gateway** (USB/TCP-companion op de veldserver), alleen als de telefoon als gateway onvoldoende blijkt. Die gateway wordt fase 1 van het zijproject **meshtolk** (zie hieronder).

### meshtolk — zijproject gecombineerde LoRa-stack (gestart 23-12-2026)
Repo `~/projecten/meshtolk` (privé), ontwerp en uitleg op **https://meshtolk.barfu.nl**. Eén Rust-stack, later eigen firmware, die Meshtastic, MeshCore en Reticulum verstaat en positie/SOS/LifeState als CoT aan SkirmTAK geeft. Licentie MIT/Apache zoals SkirmTAK; een Meshtastic-adapter wordt een aparte GPL-3.0-crate.
1. **Fase 0 (klaar):** `meshtolk-kern` (`no_std`, bouwt voor nRF52840): berichtmodel, compacte positie van 12 bytes (gelijk aan `veld-proto` van veldsysteem), LoRa-zendtijd, duty-cycle-budget, ontdubbelen, brugregels; `meshtolk-cot`; `meshtolk-poort sim` stuurt nepspelers als CoT naar een TAK-server (handig om de kaart met veel meshspelers te testen op beta).
2. **Fase 1 = kandidaat voor Sprint 39 (zelfstandige Rust-gateway):** MeshCore-companion over USB/TCP → CoT via TLS, met dezelfde gatewayregels als Sprint 37.
3. **Fase 2-3:** Meshtastic (companion) en Reticulum (`Reticulum-rs`, eerst licentiecheck), daarna eigen firmware (Embassy, nRF52840 + SX1262; later twee radio's per node).
4. **Fase 4:** kern + CoT-crate in de SkirmTAK-workspace, `[[meshtolk]]` in `skirmtak.toml`, status in *Mesh & LoRa*, webflasher op skirmtak.com.
Zie `meshtolk/docs/SKIRMTAK.md` voor de afspraken (UID `MT.<MT|MC|RNS>.<node>`, lus-preventie, geen sleutels op de server).

### Ideeënboom en idee-branches (23-12-2026)
Alle richtingen staan nu ook als **boom**: bron [`docs/idea-tree.json`](../idea-tree.json) (124 ideeën, 12 takken), gegenereerd met `scripts/idea-tree.py` naar [`docs/IDEA-TREE.md`](../IDEA-TREE.md) (met Mermaid-mindmap) en de interactieve pagina **https://roadmap.skirmtak.com/tree/** (filter op status, zoeken, *vereist* / *maakt mogelijk*, keuzepunten ⑂ met ook de geparkeerde opties). `site/build.sh` genereert hem opnieuw.
- **Afspraak:** een nieuw idee eerst als knoop in `idea-tree.json`; verken je het in code, dan op een branch **`idee/<id>`** (en `branch` in de knoop). Afgevallen opties niet weggooien maar `geparkeerd` met de reden.
- Eén generator: `scripts/idea-tree.py` (hier). meshtolk (`scripts/ideeenboom.sh`, https://meshtolk.barfu.nl/boom/) en het airsoft-overzicht (airsoft.barfu.nl/boom/, samengevoegde boom via `"bronnen"`) roepen dit script aan.

### Middellang (architectuur & veldproeven)
1. **Live drie-server / OpenMANET veldproef** (2 teamservers + 1 evenementserver over echt netwerk met 90 s pakketverlies).
2. **Ingebouwde Simulatie-modus** (geïsoleerd testkanaal voor 30/150/300 gesimuleerde toestellen).
3. **WebTAK-functies uitbreiden:** tekentools / range rings op de browserkaart, routes-tool en `IN / OUT / BOTH` groepsrichtingen.
4. **Zeven dagen SQLite vs. SurrealDB agendavergelijking** (SQLite blijft leidend; SurrealDB `BSL-1.1` buiten MIT/Apache-hoofdbuild).
5. **Volledige `Db::mag()`-handhaving** op alle endpoints + privacy-audit op iCal-notities en anonieme `/todo`-wijzigingen.
6. **Actiepunten-website** (`https://actiepunten.pewpatrol.nl`) bijwerken naar de `v0.2.0` / Sprint 33 stand.

### Langere termijn / onderzoek
- **Eigen mobiele app (UniFFI):** gedeelde Rust-kern uit `experiments/mobile-poc/`, Android (Jetpack Compose + MapLibre), later iOS (SwiftUI), BLE/USB LoRa, Mumble en **Bluetooth-knop voor LifeState**.
- **Garmin Connect IQ / TAKWatch-koppeling** voor snelle positie/status aan de pols.
- **DJI / Drone-koppelingen** (voorbereiden voor latere test met onbekend model):
  1. Live video via **RTMP** vanuit DJI Fly / Pilot 2 naar het `Video`-tabblad.
  2. **OpenDroneID / Remote ID** (passieve ESP32 WiFi/BLE-ontvanger → drone- en pilootlocatie als CoT-track).
  3. **DJI Cloud API (MQTT → CoT)** voor Enterprise-drones via onze ingebouwde MQTT/TLS `8883` broker.
  4. **ATAK UAS Tool plugin** (Google Play / TAK.gov) voor consumenten-DJI. *(Alleen vliegen met veldtoestemming en volgens EU/NL-droneregels; zelfbouw/ELRS werkt al via `mavlink.rs` + `SKIRMTAK_MAVLINK_UDP`.)*
- **Meshtastic preset-gids in *Docs*** (`EU_868`, `TAK` vs `TAK_TRACKER` vs `ROUTER`, `MEDIUM_FAST`) + 1-klik **Vx/Mumble** in verbindingspakket.
- **Reticulum / LXMF:** eerst licentievoorwaarden en radioregels beoordelen vóór enige integratie.
- **Flows / EdgeLinkd-fork** verder afronden (`github.com/phendriksnl/edgelinkd`, branch `skirmtak`).

---

## 4. Open blokkades / aandachtspunten
- **Android-toolchain** (`adb`, `gradle`, `kotlinc`, `java`) nog niet geïnstalleerd op de werkplek.
- **TAK.gov-plugincatalogus** vereist eigen login; productieplugins en MX-records vereisen expliciete toestemming.
- **Productie/beta SSH:** beta = `root@10.10.20.147` (CT 147), prod = `root@10.10.20.142` (CT 142), servicenaam `pewpatrol`, DB `/var/lib/pewpatrol/data/pewpatrol.db`.

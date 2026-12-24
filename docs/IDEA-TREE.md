# SkirmTAK idea tree

Every direction SkirmTAK can grow in, as one tree. Branches are directions; ⑂ marks a choice point where we pick a path, and the paths we dropped stay visible with the reason. Arrows show what an idea requires and what it enables. Git branches are linked where the work happened (most are merged into main); new explorations get an idee/<id> branch.

*Generated from `docs/idea-tree.json` (ideas: 144); niet met de hand bewerken.*

## Legend

✅ done · 🧪 experimental · 🚧 in progress · ⏭️ next · 💡 idea · 🔍 research · 💤 parked · ⑂ choice: one or more of these paths

## Map (two levels)

```mermaid
mindmap
  root((SkirmTAK))
    TAK server core
      ✅ TLS, enrollment and QR pairing
      ✅ Teams, game day and field kits
      ✅ Replay
      ✅ MQTT, webhooks and API
      ✅ ExCheck live checklists
      ✅ Browser GPS  Track Location
      ✅ LifeState  alive   hit   respawn   out
      ✅ SOS tasks
      ⏭️ Mission planning editor and mission packages
      ⏭️ Geo-tagged photos
      💡 WebTAK tools  drawing, range rings, routes
      ⏭️ Full permission enforcement and privacy audit
      💡 Built-in simulation mode
    Web app and command post
      ✅ FastFrame UI, looks and themes
      ✅ Wallboards
      ✅ Live topology graph
      ✅ egui eframe 0.38  wgpu
      💡 Mesh topology view
      ⏭️ Command post SplitView
      💡 Tables with attached toolbars
      💡 vertoon editor integration
      💡 Chat in tabs
      💡 Offline map in the browser
      💡 Clustering with SOS badges
      💡 Replay heatmap
      💡 Field map editor
      💡 Guest accounts by QR
      💡 Public live map, privately
      💡 Team photo albums on the replay timeline
      💤 Matrix bridge
    Flows and automation
      🧪 Flows  Node-RED style, built in  EdgeLink
      ✅ Rhai scripts and hooks
      💡 SkirmTAK nodes and example flows
      🚧 EdgeLinkd fork
    Events and federation
      ✅ Federation with store-and-forward
      ⏭️ Live three-server   OpenMANET field test
      💡 Event mode  one server per field, teams link theirs
      💡 Sides across teams  red vs blue
      💡 Shared scoreboard
      💡 Command structure and roles  root   field   team
      🔍 Association root server  NABV
      🔍 Link transport between servers
    Voice and radio
      ✅ Built-in Mumble server
      ✅ PMR446 via SDR  all 16 channels
      ✅ Speak into PMR channels from Mumble
      🚧 Own radio in Mumble with hardware PTT
      💡 Direct RTL-SDR over USB
      💡 RT-950 PRO and custom radio firmware
      💡 Telephony on the field  SIP
    LoRa and mesh
      ✅ Meshtastic gateway  MQTT, phones as gateways
      🧪 MeshCore Open TAK gateway
      ⏭️ Team chat, SOS, roles and markers via MeshCore
      💡 Meshtastic preset guide in Docs
      🔍 Who carries the mesh-to-server link?
      🔍 Reticulum   LXMF
      🧪 meshtolk  one LoRa stack for every mesh
    Field node and hardware
      ✅ CoreMP135 demo field node
      💡 Field node image with hotspot and uplink failover
      💡 Display app on a 256×144 screen
      🔍 Hardware platform
      💡 Field props over MQTT
      🔍 3D printer for enclosures and mounts
      🔍 NoModem ESP32
    Phones and clients
      ✅ ATAK, iTAK, WinTAK
      🔍 Own client?
      💡 Garmin   TAKWatch at the wrist
    Drones
      ✅ MAVLink → CoT bridge
      💡 DJI live video via RTMP
      💡 OpenDroneID   Remote ID receiver
      💡 DJI Cloud API  MQTT → CoT
      🔍 ATAK UAS Tool plugin
    Platform, storage and login
      ✅ Everything in one static binary
      ✅ Docker   Podman   Unraid   Kubernetes
      ✅ Smaller web app  wasm-opt, pre-gzipped
      🔍 Storage
      💡 LDAP and single sign-on  OIDC
      ✅ Architecture   tokio audit
    Local AI
      💡 Radio to text
      💡 Keyword alerts  medic, contact, ENDEX
      💡 Debrief next to the replay
      🧪 AI map-package guide
    Fields in 3D and field data
      🔍 3D field with Gaussian splatting
      🔍 Balls & Arrows Lelystad map data POC
      💡 2.5D AHN PDOK overlay with reference pins
    Airsoft side projects
      ✅ PewPatrol  the team that started SkirmTAK
      🧪 Veldlab  field lab, wiki and field book
      🔍 Real fields as a Counter-Strike 2 practice map
      🧪 AirsoftOS  NixOS for the field
      ✅ ATAK research  old rugged phones and Meshtastic
      ✅ meshbrug  Meshtastic node over BLE to MQTT
      🧪 vertoon  narrowcasting for wallboards
      🧪 Tactical Edge Deck
      💡 ptt-zenoh  push-to-talk over Zenoh
      💡 veldsysteem board  Milk-V Duo S
```

## The whole tree

### ✅ TAK server core

The part every team uses on game day.

- ✅ **TLS, enrollment and QR pairing** — ATAK, iTAK and WinTAK; own CA; connection packages.
- ✅ **Teams, game day and field kits** — Own fields from data/velden; ATAK data packages per field. ([doc](MAPS.md))
- ✅ **Replay** — Time slider over everything that happened in a game.
- ✅ **MQTT, webhooks and API** — Built-in MQTT/TLS broker on 8883, webhooks, REST API. ([doc](API.md))
- ✅ **ExCheck live checklists** — Sprint 33. ([`sprint33-excheck-gps`](https://github.com/phendriksnl/skirmtak/tree/sprint33-excheck-gps))
- ✅ **Browser GPS (Track Location)** — WebTAK-style own position from the browser. ([`sprint33-excheck-gps`](https://github.com/phendriksnl/skirmtak/tree/sprint33-excheck-gps))
- ✅ **LifeState (alive / hit / respawn / out)** ([`sprint27-lifestate`](https://github.com/phendriksnl/skirmtak/tree/sprint27-lifestate))
- ✅ **SOS tasks** — Persistent SOS tasks, separate from the device signal. ([`sprint22-sos`](https://github.com/phendriksnl/skirmtak/tree/sprint22-sos))
- ⏭️ **Mission planning editor and mission packages** — Waypoints, objectives, phases, briefing; one-click .zip with MANIFEST. (requires: Teams, game day and field kits)
- ⏭️ **Geo-tagged photos** — Upload photos with a GPS point and a live preview pin.
- 💡 **WebTAK tools: drawing, range rings, routes** — Plus IN / OUT / BOTH group directions.
- ⏭️ **Full permission enforcement and privacy audit** — Db::mag() on every endpoint; iCal notes and anonymous /todo edits.
- 💡 **Built-in simulation mode** — Isolated test channel with 30 / 150 / 300 simulated devices.

### 🧪 Web app and command post

- ✅ **FastFrame UI, looks and themes** — 4 looks, 30+ colour themes, toolbars, dialogs. ([`sprint24-fastframe-next`](https://github.com/phendriksnl/skirmtak/tree/sprint24-fastframe-next); [doc](nl/FASTFRAME.md))
- ✅ **Wallboards** — TV at the command post; projects saved on the server, kiosk URL. ([`sprint26-wallboards-api`](https://github.com/phendriksnl/skirmtak/tree/sprint26-wallboards-api))
- ✅ **Live topology graph** ([`sprint12-topologie`](https://github.com/phendriksnl/skirmtak/tree/sprint12-topologie))
- ✅ **egui/eframe 0.38 (wgpu)** ([`egui-038`](https://github.com/phendriksnl/skirmtak/tree/egui-038))
- 💡 **Mesh topology view** — LoRa nodes and links in the topology graph. (requires: egui/eframe 0.38 (wgpu), Live topology graph)
- ⏭️ **Command post SplitView** — Channel list left, messages with date markers right.
- 💡 **Tables with attached toolbars** — Certificates, connections and files.
- 💡 **vertoon editor integration** — Richer wallboard slides and multi-screen management. (requires: Wallboards)
- 💡 **Chat in tabs** — All, per team, per group and private, with unread counters.
- 💡 **Offline map in the browser** — The aerial tiles already downloaded per field, now in the web app. (requires: Teams, game day and field kits)
- 💡 **Clustering with SOS badges**
- 💡 **Replay heatmap** (requires: Replay)
- 💡 **Field map editor** — Drag spawns, objectives and zones; saved to the field kit. (requires: Teams, game day and field kits)
- 💡 **Guest accounts by QR** — Walk-ins scan, pick a callsign, play; cleaned up afterwards.
- 💡 **Public live map, privately** — Counts per sector or delayed positions, never callsigns. (requires: Clustering with SOS badges)
- 💡 **Team photo albums on the replay timeline** (requires: Replay)
- 💤 **Matrix bridge** — Only if people ask for it.

### 🧪 Flows and automation

- 🧪 **Flows: Node-RED style, built in (EdgeLink)** — Drag blocks in the browser; runs inside the server. ([`flows`](https://github.com/phendriksnl/skirmtak/tree/flows); [doc](FLOWS.md))
- ✅ **Rhai scripts and hooks** ([`sprint19-rhai-en-slim`](https://github.com/phendriksnl/skirmtak/tree/sprint19-rhai-en-slim); [doc](nl/RHAI.md))
- 💡 **SkirmTAK nodes and example flows** — Medic → siren, objective → scoreboard, game timer, geofence. (requires: Flows: Node-RED style, built in (EdgeLink))
- 🚧 **EdgeLinkd fork** — github.com/phendriksnl/edgelinkd, branch skirmtak. (requires: Flows: Node-RED style, built in (EdgeLink))

### 🧪 Events and federation

- ✅ **Federation with store-and-forward** ([`sprint28-federatie-uitval`](https://github.com/phendriksnl/skirmtak/tree/sprint28-federatie-uitval); [doc](FEDERATION.md))
- ⏭️ **Live three-server / OpenMANET field test** — 2 team servers + 1 event server over a real network, 90 s packet loss. (requires: Federation with store-and-forward)
- 💡 **Event mode: one server per field, teams link theirs** ([doc](EVENTS.md); requires: Federation with store-and-forward)
- 💡 **Sides across teams (red vs blue)** (requires: Event mode: one server per field, teams link theirs)
- 💡 **Shared scoreboard** (requires: Event mode: one server per field, teams link theirs)
- 💡 **Command structure and roles (root / field / team)** (requires: Event mode: one server per field, teams link theirs)
- 🔍 **Association root server (NABV)** — Fields, teams and OIDC sign-up API. ([doc](nl/NABV.md); requires: Command structure and roles (root / field / team))
- 🔍 ⑂ **Link transport between servers**
  - ✅ **Plain TLS federation** — What works today.
  - 🔍 **ZeroTier and Zenoh** — Optional overlay network and data bus. ([`sprint9-zenoh`](https://github.com/phendriksnl/skirmtak/tree/sprint9-zenoh); [doc](nl/ZEROTIER-ZENOH.md))
  - 🔍 **iroh (QUIC, hole punching)** ([`sprint8-iroh`](https://github.com/phendriksnl/skirmtak/tree/sprint8-iroh))

### 🧪 Voice and radio

- ✅ **Built-in Mumble server** ([doc](VOICE.md))
- ✅ **PMR446 via SDR: all 16 channels** — FM, squelch and CTCSS in Rust; recordings; live to Mumble.
- ✅ **Speak into PMR channels from Mumble** ([`sprint36-pmr-toggle-live`](https://github.com/phendriksnl/skirmtak/tree/sprint36-pmr-toggle-live); requires: Built-in Mumble server)
- 🚧 **Own radio in Mumble with hardware PTT** — USB audio + Kenwood plug works; PTT button on the field node next. (requires: Built-in Mumble server)
- 💡 **Direct RTL-SDR over USB** — Pure-Rust USB (nusb), no rtl_tcp daemon. (requires: PMR446 via SDR: all 16 channels)
- 💡 **RT-950 PRO and custom radio firmware** — APRS positions, channel lists, SOS beacon, compass to objectives. ([doc](nl/RADIO-RT950.md))
- 💡 **Telephony on the field (SIP)** ([doc](TELEPHONY.md))
  - 💡 **SOS phone round to marshals** (requires: SOS tasks)
  - 💡 **Marshals on DECT handsets**
  - 💡 **Dial into a Mumble channel** (requires: Built-in Mumble server)
  - 💡 **SIP loudspeakers at spawns** (requires: SkirmTAK nodes and example flows)
  - 💡 **Field telephone as objective** (requires: Shared scoreboard)
  - 💡 **Call in a report → GeoChat** (requires: Radio to text)

### 🧪 LoRa and mesh

Positions without mobile coverage.

- ✅ **Meshtastic gateway (MQTT, phones as gateways)** ([doc](MESHTASTIC.md))
- 🧪 **MeshCore Open TAK gateway** — Sprint 37, beta: positions only, opt-in gateway account per team. ([`sprint37-meshcore`](https://github.com/phendriksnl/skirmtak/tree/sprint37-meshcore); [doc](nl/MESHCORE-OPEN-TAK.md))
- ⏭️ **Team chat, SOS, roles and markers via MeshCore** — Sprint 38, only after a successful field test. (requires: MeshCore Open TAK gateway)
- 💡 **Meshtastic preset guide in Docs** — EU_868, TAK vs TAK_TRACKER vs ROUTER, MEDIUM_FAST.
- 🔍 ⑂ **Who carries the mesh-to-server link?**
  - 🧪 **A phone with MeshCore Open TAK / Meshtastic app** — No extra hardware; what Sprint 37 tests. (requires: MeshCore Open TAK gateway)
  - 💡 **Standalone Rust gateway on the field server** — Sprint 39, only if the phone is not enough. Becomes meshtolk phase 1. (requires: Phase 0: no_std core and CoT)
- 🔍 **Reticulum / LXMF** — Licence terms and radio rules first.
- 🧪 **meshtolk: one LoRa stack for every mesh** — Side project: Meshtastic + MeshCore + Reticulum → CoT, own firmware later. ([doc](https://meshtolk.barfu.nl/boom/))
  - ✅ **Phase 0: no_std core and CoT** — Message model, airtime, duty-cycle budget, de-duplication, bridge rules, simulator.
  - ⏭️ **Phase 1: MeshCore companion → CoT over TLS** (requires: Phase 0: no_std core and CoT)
  - 💡 **Phase 2: Meshtastic and Reticulum adapters** (requires: Phase 1: MeshCore companion → CoT over TLS)
  - 🔍 ⑂ **Hardware route**
    - ⏭️ **A: gateway + stock radios** (requires: Phase 1: MeshCore companion → CoT over TLS)
    - 💡 **B: node with two SX1262 radios** (requires: Phase 3: own firmware (Embassy, nRF52840 + SX1262))
    - 🔍 **C: one radio, time-sliced** — Misses packets; a playground. (requires: Phase 3: own firmware (Embassy, nRF52840 + SX1262))
  - 💡 **Phase 3: own firmware (Embassy, nRF52840 + SX1262)** — Hit/respawn and SOS buttons on the node. (requires: Phase 0: no_std core and CoT)
  - 💡 **Phase 4: crates in SkirmTAK + web flasher** (requires: Phase 3: own firmware (Embassy, nRF52840 + SX1262), Phase 1: MeshCore companion → CoT over TLS)

### 💡 Field node and hardware

- ✅ **CoreMP135 demo field node** — armv7 static build + 320×240 touchscreen menu. ([doc](nl/COREMP135.md))
- 💡 **Field node image with hotspot and uplink failover** — Raspberry Pi 5 first.
- 💡 **Display app on a 256×144 screen** (requires: Field node image with hotspot and uplink failover)
- 🔍 ⑂ **Hardware platform**
  - ⏭️ **Raspberry Pi 5**
  - 💡 **Flipper One–class handheld** — No device yet; not affiliated.
  - 🔍 **Milk-V Duo S with Linux + NuttX (veldsysteem)** — Separate project, shares the 12-byte compact position with meshtolk.
  - 🔍 **Steam Deck (Tactical Edge Deck)**
- 💡 **Field props over MQTT** — ESP32 capture points, bomb props, medic stations, Shelly sirens, LED boards. ([doc](nl/HARDWARE.md); requires: MQTT, webhooks and API)
- 🔍 **3D printer for enclosures and mounts** — Vest mounts, bag organizer frames for loose gear, and custom enclosures for embedded and airsoft hardware (PETG, TPU, ABS/ASA). ([doc](nl/HARDWARE.md))
- 🔍 **NoModem ESP32** ([doc](nl/NOMODEM-ESP32.md))

### 💡 Phones and clients

- ✅ **ATAK, iTAK, WinTAK**
- 🔍 ⑂ **Own client?**
  - 🔍 **Own mobile app (UniFFI, shared Rust core)** — Android with Compose + MapLibre first; BLE/USB LoRa, Mumble, LifeState button. ([`sprint20-mobiele-app-poc`](https://github.com/phendriksnl/skirmtak/tree/sprint20-mobiele-app-poc); [doc](nl/MOBIELE-APP.md))
  - 💡 **Modernised ATAK-CIV client** — Long term, Apache-2.0 source.
  - ✅ **Stay with stock ATAK/iTAK + plugins** — Today's choice.
- 💡 **Garmin / TAKWatch at the wrist**

### 🧪 Drones

Only with field permission and under EU/NL drone rules.

- ✅ **MAVLink → CoT bridge** ([`sprint31-mavlink-udp`](https://github.com/phendriksnl/skirmtak/tree/sprint31-mavlink-udp); [doc](nl/SPRINT29-MAVLINK.md))
- 💡 **DJI live video via RTMP** ([doc](VIDEO.md))
- 💡 **OpenDroneID / Remote ID receiver** — Passive ESP32 Wi-Fi/BLE receiver → drone and pilot as CoT.
- 💡 **DJI Cloud API (MQTT → CoT)** (requires: MQTT, webhooks and API)
- 🔍 **ATAK UAS Tool plugin**

### ✅ Platform, storage and login

- ✅ **Everything in one static binary** — musl, x86_64 + aarch64 (+ armv7 demo).
- ✅ **Docker / Podman / Unraid / Kubernetes** ([doc](nl/DOCKER.md))
- ✅ **Smaller web app (wasm-opt, pre-gzipped)** — 15.2 MB → 4.5 MB over the wire. ([`perf-lean`](https://github.com/phendriksnl/skirmtak/tree/perf-lean))
- 🔍 ⑂ **Storage**
  - ✅ **SQLite** — Stays leading.
  - 🔍 **SurrealDB with live queries** — BSL-1.1, so outside the MIT/Apache main build; 7-day calendar comparison planned. ([`sprint13-live-queries`](https://github.com/phendriksnl/skirmtak/tree/sprint13-live-queries))
- 💡 **LDAP and single sign-on (OIDC)** — Club accounts; groups → teams. ldap3 and openidconnect, both MIT/Apache.
- ✅ **Architecture / tokio audit** ([`arch-tokio-audit`](https://github.com/phendriksnl/skirmtak/tree/arch-tokio-audit); [doc](nl/ARCHITECTUUR-AUDIT.md))

### 💡 Local AI

Nothing to the cloud; recording only when all players know.

- 💡 **Radio to text** (requires: PMR446 via SDR: all 16 channels)
- 💡 **Keyword alerts (medic, contact, ENDEX)** (requires: Radio to text)
- 💡 **Debrief next to the replay** (requires: Radio to text, Replay)
- 🧪 **AI map-package guide** ([doc](nl/VELDPAKKET-AI.md))

### 🔍 Fields in 3D and field data

- 🔍 **3D field with Gaussian splatting** — Fly through the field in the browser. ([`idee-3d-veldscan`](https://github.com/phendriksnl/skirmtak/tree/idee-3d-veldscan))
- 🔍 **Balls & Arrows Lelystad map data POC** — 50 existing GeoJSON objects, website and video analysis. ([doc](nl/BALLS-AND-ARROWS-POC.md))
- 💡 **2.5D AHN/PDOK overlay with reference pins** — After permission. (requires: Balls & Arrows Lelystad map data POC)

### 🧪 Airsoft side projects

Projects around SkirmTAK from the same airsoft work: the team that started it, the field lab, a field distro, maps and hardware experiments. Code that proves itself can move into SkirmTAK.

- ✅ **PewPatrol: the team that started SkirmTAK** — Airsoft team from the Netherlands. Team site, fields and deployment; SkirmTAK was split off from this repo in December 2026. ([doc](https://pewpatrol.nl/en/))
- 🧪 **Veldlab: field lab, wiki and field book** — 3D field scans, field maps and GPS measuring, plus one source for a searchable wiki, a PDF field book and the shared idea tree. The field pages are shared with fields, not public. ([doc](https://hendriks.pm/projecten/veldlab/))
- 🔍 **Real fields as a Counter-Strike 2 practice map** — Turn the 3D scan of a field into a playable CS2 map to practise routes and corners before a game day. Blockout, buildings from AHN and textures baked from the scan exist; Hammer import is next. (requires: 3D field with Gaussian splatting)
- 🧪 **AirsoftOS: NixOS for the field** — A laptop from a USB stick (or a Pi) becomes the field server: SkirmTAK, a Wi-Fi hotspot for the phones, radio and mesh tools and offline maps, all without internet. First version; not yet tested on real hardware. (requires: Everything in one static binary)
- ✅ **ATAK research: old rugged phones and Meshtastic** — Where it began: can ATAK and the Meshtastic plugin run on an old rugged phone? (No.) It grew into a team TAK server, a LoRa link for fields without 4G and a live dashboard, the roots of SkirmTAK. ([doc](https://hendriks.pm/projecten/atak/))
- ✅ **meshbrug: Meshtastic node over BLE to MQTT** — Rust service that links a solar Meshtastic node over Bluetooth LE to MQTT and Home Assistant. Practice ground for the LoRa and MQTT parts of SkirmTAK. ([doc](https://hendriks.pm/projecten/meshtastic/))
- 🧪 **vertoon: narrowcasting for wallboards** — Narrowcasting in Rust: browser editor, server and players for screens. Candidate for command post wallboards and scoreboards at the field. ([doc](https://hendriks.pm/projecten/vertoon/))
- 🧪 **Tactical Edge Deck** — Modular NixOS edge gateway on a handheld: ZeroTier, Zenoh, EdgeLinkd and Caddy in one profile. ([doc](https://hendriks.pm/projecten/spil-en-edge/))
  - 🧪 **Base profile: ZeroTier, Zenoh, EdgeLinkd, Caddy**
  - 💡 **Same base on the Flipper One** (requires: Base profile: ZeroTier, Zenoh, EdgeLinkd, Caddy)
- 💡 **ptt-zenoh: push-to-talk over Zenoh** — Push-to-talk and presence over Zenoh, for teams where a central voice server is not wanted. ([doc](https://hendriks.pm/projecten/zenoh-architectuur/))
  - ✅ **Phase 0: text channels and presence (control plane)**
  - 💡 **Voice (Opus) over Zenoh** (requires: Phase 0: text channels and presence (control plane))
  - 💡 **Bridge to Mumble in SkirmTAK** (requires: Voice (Opus) over Zenoh, Built-in Mumble server)
- 💡 **veldsysteem board (Milk-V Duo S)** — Linux and an RTOS side by side on one small board, with a plug-in card for LoRa, HaLow and GNSS. See also the veldsysteem node under LoRa and mesh. ([doc](https://hendriks.pm/projecten/zenoh-architectuur/))
  - ✅ **veld-proto: compact position, RPMsg, Zenoh keys**
  - 💡 **M.2 plug-in card V1 with LoRa, HaLow, GNSS** (requires: veld-proto: compact position, RPMsg, Zenoh keys)
  - 💡 **NuttX firmware next to Linux (AMP)** (requires: veld-proto: compact position, RPMsg, Zenoh keys)

## Adding a branch

1. Add a node to `docs/idea-tree.json` (id, title, status, text; optionally `vereist` = requires, `branch`, `doc`).
2. Exploring a new direction? Create a git branch `idee/<id>` and put it in `branch`.
3. Run `python3 scripts/idea-tree.py docs/idea-tree.json --html … --md …` and commit the source and the output together.
4. A choice point (`"soort": "keuze"`) keeps every option visible, including the ones we dropped (status `geparkeerd` = parked, with the reason in the text).

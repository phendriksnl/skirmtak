**English** · [Nederlands](nl/VERGELIJKING.md)

# SkirmTAK, OpenTAKServer and FreeTAKServer: a comparison

*Researched 22 December 2026 from primary sources: GitHub repositories and the GitHub API, PyPI, official documentation, and the released source code (OTS 1.8.4 and FTS 2.2.1). Star and member counts are snapshots taken that day.*

## 1. Introduction

Without OpenTAKServer (OTS) and FreeTAKServer (FTS), open-source TAK servers would not be where they are today. Both projects showed that you can run a TAK server for ATAK, iTAK and WinTAK without the government-distributed server. Both have years of field use, large communities and documentation built up over a long time. SkirmTAK is a newcomer and takes a different approach: one statically linked Rust binary with the web app built in. It is aimed at small teams in the field, first of all airsoft teams, but also scouting, events and similar groups.
SkirmTAK started as the server of the Dutch airsoft team PewPatrol and was split off as a general product in December 2026. This document tries to show honestly where each project is strong. It uses the projects' own docs, release notes and source code. Where we could not verify something, we mark it "?" instead of guessing.

---

## 2. Project facts

### 2.1 OpenTAKServer (OTS)

| Item | Fact | Source |
|---|---|---|
| Language / stack | Python 3 (PyPI: `>=3.10,<3.15`), Flask 3 with Flask-Security-Too, Flask-SocketIO, SQLAlchemy, gevent, pika/kombu (RabbitMQ), grpcio, `meshtastic`, `flask-ldap3-login` | [PyPI opentakserver](https://pypi.org/project/opentakserver/) (requires_dist) |
| Web UI | Separate repository, React/TypeScript with the Mantine framework | [OpenTAKServer-UI](https://github.com/brian7704/OpenTAKServer-UI) |
| Runtime dependencies | RabbitMQ, nginx, openssl. MediaMTX only for video. | [README – Requirements](https://github.com/brian7704/OpenTAKServer#requirements) |
| Architecture | Since 1.5.0 split into three processes (API, EUD handler, CoT parser) that talk over RabbitMQ. Multiple CoT parsers can run, also on extra servers. | [docs – Architecture](https://docs.opentakserver.io/architecture.html) |
| Database | SQLAlchemy. The Database docs page says SQLite is the default. The project's own feature-comparison page says it "defaults to PostGIS". Release 1.7.14 added PostGIS support to the points table. The docs are inconsistent here (see §6). | [docs – Database](https://docs.opentakserver.io/database.html), [docs – Feature comparison](https://docs.opentakserver.io/feature_comparison.html), [1.7.14 release](https://github.com/brian7704/OpenTAKServer/releases/tag/1.7.14) |
| Installation | One-line installer scripts for Ubuntu and Raspberry Pi. Windows via WSL. Docker images are built automatically since 1.8.1, and since 1.8.3 the image installs from PyPI. | [README – Installation](https://github.com/brian7704/OpenTAKServer#installation), [1.8.1](https://github.com/brian7704/OpenTAKServer/releases/tag/1.8.1), [1.8.3](https://github.com/brian7704/OpenTAKServer/releases/tag/1.8.3) |
| Licence | GPL-3.0-or-later. Publicly distributed server plugins must also be GPLv3-compatible. | [PyPI](https://pypi.org/project/opentakserver/), [docs – Plugins](https://docs.opentakserver.io/plugins.html) |
| Latest release | **1.8.4, 2 December 2026**. 1.8.0 (5 Nov 2026) added initial federation. | [Releases](https://github.com/brian7704/OpenTAKServer/releases) |
| Activity | Very active. Last commit 20 Dec 2026, regular releases through 2026 (1.7.11 May, 1.7.13 Aug, 1.7.14 Oct, 1.8.x Nov–Dec), several outside contributors, Weblate translations into many languages. | [Commits](https://github.com/brian7704/OpenTAKServer/commits/master), [Releases](https://github.com/brian7704/OpenTAKServer/releases) |
| Community | About 410 GitHub stars and 116 forks. Discord about 2,000 members (invite API count). Primarily one maintainer (Brian Wallen) plus contributors. | [GitHub](https://github.com/brian7704/OpenTAKServer), [Discord](https://discord.gg/6uaVHjtfXN) |
| Clients | ATAK, WinTAK, iTAK, TAKAware, TAKX, CloudTAK, PyTAK | [README](https://github.com/brian7704/OpenTAKServer#current-features) |

**Features, from the docs and release notes:**

- **Connections and security:** TCP and SSL CoT streaming; user authentication; two-factor login with a TOTP app or email; optional email registration ([docs index](https://docs.opentakserver.io/)).
- **Certificates:** automatic certificate authority generation. Client certificate enrollment on port 8446. QR-code enrollment for ATAK and iTAK, which needs a publicly trusted certificate such as Let's Encrypt ([Certificate enrollment](https://docs.opentakserver.io/certificate_enrollment.html)).
- **Users and access:** groups/channels and LDAP/Active Directory ([README](https://github.com/brian7704/OpenTAKServer#current-features)).
- **Data:** data packages, device profiles, ATAK plugin update server, KML/KMZ track export through `/Marti/ExportMissionKML` (source `marti_api.py`).
- **Mission API / Data Sync:** available since 1.4.0. The docs say it works over SSL only and is "in the early stages" ([Mission API](https://docs.opentakserver.io/mission_api.html)). 1.7.14 fixed WinTAK Data Sync.
- **Video:** integrates with MediaMTX, including recording and playback, streaming from the browser, a Kodi add-on, and the OpenTAK ICU Android app ([Video streaming](https://docs.opentakserver.io/video_streaming.html)).
- **Meshtastic:** two-way PLI and GeoChat over MQTT, using RabbitMQ's MQTT port 1883 ([Meshtastic](https://docs.opentakserver.io/meshtastic.html)). There is also a separate TAK Meshtastic Gateway tool ([docs](https://docs.opentakserver.io/tak_meshtastic_gateway.html)).
- **ADS-B (Airplanes.live) and AIS (AISHub):** documented ([ADS-B](https://docs.opentakserver.io/adsb.html), [AIS](https://docs.opentakserver.io/ais.html)). However, release 1.7.14 says these jobs "have been temporarily disabled" because two dependencies disappeared from PyPI ([1.7.14](https://github.com/brian7704/OpenTAKServer/releases/tag/1.7.14)). In the 1.8.4 source the ADS-B job is still commented out.
- **Federation:** "Initial federation support" arrived in 1.8.0 ([1.8.0](https://github.com/brian7704/OpenTAKServer/releases/tag/1.8.0)). The 1.8.4 code has a gRPC federation client that uses TAK's `fig.proto` (`FederatedChannelStub`), which matches the official TAK Server federation v2 protocol. We found no gRPC federation *server*, so it appears to be outbound only. Several federation issues were still open in December 2026 (for example [#494](https://github.com/brian7704/OpenTAKServer/issues/494) to [#497](https://github.com/brian7704/OpenTAKServer/issues/497)).
- **Mumble:** OTS acts as an authentication provider through Ice for a separately installed Mumble server ([Mumble](https://docs.opentakserver.io/mumble.html)).
- **APIs and plugins:** its own REST API and the Marti API ([OTS API](https://docs.opentakserver.io/ots_api.html), [Marti API](https://docs.opentakserver.io/marti_api.html)). Server plugin system based on Flask Blueprints, with a public plugin repository at repo.opentakserver.io ([Plugins](https://docs.opentakserver.io/plugins.html)).

**Known limitations, from its own docs and issues:**

- Needs several components to be installed and run: RabbitMQ, nginx and optionally MediaMTX.
- Mission API is described as early-stage.
- Federation is described as "initial".
- ADS-B and AIS are temporarily disabled.
- Database docs are inconsistent (SQLite vs PostGIS default).
- QR enrollment needs a publicly trusted certificate.

### 2.2 FreeTAKServer (FTS)

| Item | Fact | Source |
|---|---|---|
| Language / stack | Python 3.11 (PyPI `>=3.11,<4.0`), Flask 3.0, Flask-SocketIO, SQLAlchemy 2, eventlet, pyzmq, the DigitalPy framework, protobuf 3.18, pykml | [PyPI FreeTAKServer](https://pypi.org/project/FreeTAKServer/) |
| Components | The ZeroTouch installer sets up FTS core, FTS-UI (web admin), a MediaMTX video server, a Node-RED integration server, a Mumble/Murmur voice server and a Node-RED web map | [ZeroTouch Install](https://freetakteam.github.io/FreeTAKServer-User-Docs/Installation/mechanism/Ansible/ZeroTouchInstall/) |
| Database | SQLite by default (`FTS_DATABASE_TYPE: SQLite`) | [Troubleshooting FAQ](https://freetakteam.github.io/FreeTAKServer-User-Docs/Troubleshooting/troubleshooting_faq/) |
| Installation | Ansible-based ZeroTouch Installer (`wget … easy_install.sh \| sudo bash`) for Ubuntu 22.04, cloud (DigitalOcean/AWS) and Raspberry Pi 4. Also pip, Docker/Podman (GHCR image), Windows (unsupported, per the FAQ) and an Android edition. | [Docs home](https://freetakteam.github.io/FreeTAKServer-User-Docs/), [Docker](https://freetakteam.github.io/FreeTAKServer-User-Docs/Installation/mechanism/Docker/overview/) |
| Licence | Eclipse Public License 2.0 | [GitHub](https://github.com/FreeTAKTeam/FreeTakServer) |
| Latest release | **v2.2.1, 10 May 2024**, both on GitHub and PyPI | [Releases](https://github.com/FreeTAKTeam/FreeTakServer/releases), [PyPI](https://pypi.org/project/FreeTAKServer/) |
| Activity | Last commit on `master`: 29 Oct 2024. No releases in 2025 or 2026. Eleven issues opened since January 2025, several unanswered, including [#756](https://github.com/FreeTAKTeam/FreeTakServer/issues/756) (Nov 2026: a fresh GHCR Docker install fails with "No module named 'Catalog'", the same as [#685](https://github.com/FreeTAKTeam/FreeTakServer/issues/685) from Mar 2024, still open). The FreeTAKTeam organisation itself is very active on other projects, such as Reticulum Community Hub and LXMF-rs. | [Commits](https://github.com/FreeTAKTeam/FreeTakServer/commits/master), [Org repos](https://github.com/FreeTAKTeam) |
| Community | About 969 GitHub stars and 215 forks (the most-starred of the three). Discord about 1,460 members (invite API count). Public test server. | [GitHub](https://github.com/FreeTAKTeam/FreeTakServer), [Discord](https://discord.gg/VSukyY5wfD) |
| Clients | ATAK, WinTAK, iTAK | [README](https://github.com/FreeTAKTeam/FreeTakServer) |

**Features, from the README and docs:**

- **Web and integration:** web administration; an "extensive" REST API for integrations ([REST API doc](https://freetakteam.github.io/FreeTAKServer-User-Docs/API/REST_API_Doc/)); CLI; Telegram integration through Node-RED.
- **Federation:** "Federation Service (Connecting two or more FTS instances)", port 9000 ([README](https://github.com/FreeTAKTeam/FreeTakServer)).
- **Data:** data package upload, share and retrieve; image transfer; CoT recording in a database.
- **Mission API / Data Sync:** "Data Sync / Mission Planning" ([docs home](https://freetakteam.github.io/FreeTAKServer-User-Docs/)). The 2.2.1 source contains `/Marti/api/missions/...` routes.
- **ExCheck:** checklists, with the WinTAK plugin. The ATAK ExCheck plugin needs tak.gov access.
- **KML generation:** REST `/ManageKML/postKML` (source).
- **Security:** SSL with automated certificate generation since 1.5 ([SSL](https://freetakteam.github.io/FreeTAKServer-User-Docs/administration/SSL/)). Client connection data packages can be generated.
- **Video:** video stream management (since 1.9) with MediaMTX as a separate service ([Video Management](https://freetakteam.github.io/FreeTAKServer-User-Docs/Usage/VideoManagement/), [Video Server](https://freetakteam.github.io/FreeTAKServer-User-Docs/administration/brokered/Video/Installation/)).
- **Voice:** a Mumble server installed alongside FTS ([Voice](https://freetakteam.github.io/FreeTAKServer-User-Docs/administration/brokered/Voice/VoiceServer/)).
- **Web map:** based on Node-RED.
- **Design:** domain-model-driven CoT handling ([FAQ](https://freetakteam.github.io/FreeTAKServer-User-Docs/About/FAQ/)).
- **Self-reported feature table:** the FTS docs table lists Protobuf CoT and LDAP/AD as fully supported in "FTS 2.X" ([Features compared](https://freetakteam.github.io/FreeTAKServer-User-Docs/About/FeaturesCompared/)). In the 2.2.1 source we found no LDAP authentication code; only generated Swagger API models mention LDAP. We found protobuf serialisation only in the federation services, not in the client streaming path. So these two are marked "?" below.
- **Certificate enrollment:** we found no TAK-style certificate enrollment endpoint (`/Marti/api/tls/...`) in the 2.2.1 source. The OTS comparison page also lists FTS enrollment as "No".

**Known limitations, from its own docs and issues:**

- No release since May 2024.
- The open issues above report fresh Docker and pip installs failing.
- Windows is "not supported" (FAQ).
- Several components are needed for the full feature set: Node-RED, MediaMTX, Mumble and FTS-UI.
- The older web map did not run on the Raspberry Pi (FAQ).

### 2.3 Official TAK Server (TAK Product Center)

- **Code and licence:** Java (Java 17) with PostgreSQL/PostGIS and Apache Ignite. The source is public at [github.com/TAK-Product-Center/Server](https://github.com/TAK-Product-Center/Server) under GPL-3.0 (the LICENSE file). The repository was created in **June 2022**, so the "open-sourced in 2024" claim is not correct. It has releases from 4.5 up to **5.7-RELEASE-14 (3 April 2026)** and about 725 stars. Binaries are distributed via tak.gov.
- **Scope:** the reference implementation. It has the full feature set, including federation v1/v2, Mission API/Data Sync and LDAP. It is heavier to install and run.

### 2.4 goatak (Go)

- **What it is:** [kdudkov/goatak](https://github.com/kdudkov/goatak). Go, AGPL-3.0, latest release v0.24.0 (8 May 2026), about 200 stars. Ships as a single binary or Docker image.
- **Features:** XML and protobuf CoT, certificate enrollment v1 and v2, mission packages, basic Data Sync/missions, video feeds, visibility scopes, and a web client with RedX and Digital Pointer. Its architecture is the closest to SkirmTAK's.

---

## 3. Comparison table

Legend: ✅ supported · ⚠️ partial / limited / needs an extra component · ❌ not supported · ? could not verify. Notes in brackets.

| | **SkirmTAK** | **OpenTAKServer** | **FreeTAKServer** |
|---|---|---|---|
| Language | Rust | Python 3.10–3.14 (+ React UI) | Python 3.11 |
| Licence | MIT OR Apache-2.0 | GPL-3.0-or-later | EPL-2.0 |
| Latest release | 0.1.0 (Dec 2026) | 1.8.4 (2 Dec 2026) | 2.2.1 (10 May 2024) |
| Activity 2025–2026 | new | ✅ very active | ⚠️ no commits to master since Oct 2024 |
| Community / field use | new, small user base, little field time | ✅ ~410★, ~2,000 Discord | ✅ ~969★, ~1,460 Discord, longest history |
| Deployment | single static binary (~26 MB, web app built in) | Python app + RabbitMQ + nginx (+ MediaMTX); installer scripts; Docker | Python app + FTS-UI + Node-RED + MediaMTX + Mumble; ZeroTouch (Ansible); Docker |
| Database | SQLite (built in) | SQLAlchemy (SQLite or PostgreSQL/PostGIS) | SQLite (SQLAlchemy) |
| Raspberry Pi | ✅ (static binary) | ✅ installer | ✅ ZTI |
| CoT over TCP | ✅ | ✅ | ✅ |
| CoT over TLS with client certificates | ✅ | ✅ | ✅ |
| TAK protocol v1 (protobuf) on client streams | ✅ | ? (not found in 1.8.4 EUD handler) | ? (docs claim it; found only in federation code) |
| Own certificate authority | ✅ | ✅ | ⚠️ (automated cert generation) |
| Certificate enrollment (ATAK/iTAK) | ✅ | ✅ | ❌ (no enrollment endpoint in 2.2.1 source) |
| QR quick-connect | ✅ | ✅ (needs trusted certificate) | ? |
| Data packages (Marti) | ✅ | ✅ | ✅ |
| Mission API / Data Sync | ❌ | ⚠️ (works, docs say "early stages") | ✅ (docs; routes in source) |
| ExCheck | ❌ | ❌ ("coming soon" on OTS page) | ✅ |
| Device profiles | ✅ | ✅ | ? |
| ATAK plugin update server | ✅ | ✅ | ? |
| Groups / channels | ✅ | ✅ | ? |
| LDAP / AD | ❌ | ✅ | ? (docs claim it; no implementation found) |
| Two-factor login | ❌ | ✅ (TOTP/email) | ? |
| Official TAK federation | ❌ | ⚠️ (initial, v2 gRPC, outbound only, since 1.8.0) | ❌ (FTS-to-FTS only) |
| Server-to-server link (own protocol) | ✅ (field ↔ central, over WebSocket) | – | ✅ (FTS ↔ FTS) |
| Web UI with live map | ✅ (Rust/egui → WASM, built in; English and Dutch) | ✅ (React/Mantine, many languages) | ✅ (FTS-UI + Node-RED web map) |
| Replay / GPX export | ✅ | ? | ? |
| KML export | ✅ | ✅ (KML/KMZ track export) | ✅ (KML generation via REST) |
| Video streaming | ⚠️ (MediaMTX next to it) | ✅ (MediaMTX integration, recording) | ⚠️ (MediaMTX as separate service) |
| Voice (Mumble) | ✅ (Mumble server built in) | ⚠️ (auth provider for external Mumble) | ⚠️ (Mumble installed alongside) |
| Meshtastic | ✅ (serial/TCP/MQTT; ATAK plugin v1 + TAKPacketV2) | ✅ (MQTT; PLI + GeoChat) | ❌ (roadmap) |
| SDR radio (PMR446) | ✅ (needs rtl_tcp/SoapySDR) | ❌ (networked SDRs "planned") | ❌ |
| ADS-B / AIS feeds | ❌ | ⚠️ (documented; temporarily disabled since 1.7.14) | ? |
| REST API | ✅ (tokens; includes FTS-compatible routes) | ✅ | ✅ (extensive) |
| SSE / webhooks | ✅ | ? (Socket.IO) | ? |
| Built-in MQTT broker | ✅ | ⚠️ (via RabbitMQ MQTT plugin) | ? |
| Prometheus metrics | ✅ | ? | ? |
| Server plugin system | ❌ (but: ATAK plugin update server ✅) | ✅ (Flask blueprints + plugin repo) | ? |
| Multi-node scaling | ❌ | ⚠️ (extra CoT parsers via RabbitMQ) | ? ("multi node installation" claimed in README) |
| Clients listed by the project | ATAK, iTAK (WinTAK expected to work, not tested) | ATAK, WinTAK, iTAK, TAKAware, TAKX, CloudTAK, PyTAK | ATAK, WinTAK, iTAK |

---

## 4. What matters for airsoft

Airsoft games put specific demands on a TAK server. This is where SkirmTAK was designed differently; the other servers can do
some of this too, often with extra components:

| Airsoft need | SkirmTAK |
|---|---|
| Set up on a Saturday morning by a non-sysadmin, possibly on a laptop or Raspberry Pi at the field | one file + setup wizard in the browser; no Python, RabbitMQ, nginx or Docker |
| Twenty new players on their phones in ten minutes | bulk player creation, one-time pairing codes and QR codes for ATAK and iTAK, a pairing page to send by WhatsApp |
| Blue and Red must not see each other; the game master sees everyone | groups per team, `*` for the command post; spectators get a delayed public view (no cheating) |
| Team colour and role set for everyone | device profiles pushed to ATAK on connect |
| No mobile coverage in the woods | offline field kits (aerial photo, field map overlay, spawns, objectives) as data packages; Meshtastic LoRa takes over automatically when 5G drops; field server ↔ central server link with store-and-forward |
| Walkie-talkies are part of the game | PMR446 receiver (all 16 channels with one SDR), live listening and recordings; built-in Mumble server with team and command channels |
| Game props (bomb props, capture points) | built-in MQTT broker and webhooks: an ESP32 prop can place markers and raise alarms |
| The debrief | replay the whole game on the map with chat at that moment; GPX export |
| Running a team | calendar of open games at fields, date poll, carpool |

## 5. When to choose which

- **Official TAK Server:** choose it if you need full compliance with the TAK ecosystem. That means federation with government or partner TAK servers, the full Mission API/Data Sync, LDAP, and long-term support through tak.gov. Expect a heavier setup (Java and PostgreSQL).
- **OpenTAKServer:** the most feature-rich and most actively developed community server today. Choose it if you need:
  - LDAP/AD or two-factor login;
  - Mission API/Data Sync;
  - an early form of official federation;
  - video recording;
  - plugins;
  - Meshtastic;
  - a large and active community;
  - a multilingual UI.

  It suits you if you are comfortable running RabbitMQ and nginx next to it.
- **FreeTAKServer:** choose it if you value its long history and large community, the domain-model approach, ExCheck, the extensive REST API, the Node-RED integrations, or the Android edition. FTS-to-FTS federation is also available. Check first that the current release installs cleanly on your platform, because there has been no new release since May 2024.
- **goatak:** choose it if you want a lightweight single binary in Go with enrollment and basic Data Sync, and the AGPL licence is acceptable.
- **SkirmTAK:** choose it if you want one file to deploy, for example on a laptop or Raspberry Pi in the field without internet, with no Python, RabbitMQ, nginx or Docker. Its other strengths are:
  - a permissive MIT/Apache licence;
  - a web command post with replay and GPX export;
  - a built-in Mumble server and MQTT broker;
  - Meshtastic and PMR446 SDR in one package;
  - a field-to-central server link.

  Do not choose SkirmTAK (yet) if you need official TAK federation, Mission API/Data Sync, LDAP/AD, ADS-B/AIS feeds or multi-node scaling, or if you need a server that has been proven in the field over a long time. SkirmTAK is new, has a small user base and little field time.

---

## 6. Claims we could not verify, or that need care

1. **OTS default database:** the Database page says SQLite and the feature-comparison page says PostGIS. Both are dated 2025; the docs site still shows "1.7.0 documentation".
2. **OTS federation direction:** we found only a gRPC *client* in 1.8.4, so it appears to be outbound only. Whether it is interoperable with official TAK Server 5.x was not tested.
3. **OTS TAK protocol (protobuf) on client streams:** we found no protobuf handling in `eud_handler`/`cot_parser` of 1.8.4. It may exist somewhere we did not look.
4. **FTS protobuf CoT and LDAP/AD:** the FTS docs table claims both. We found no implementation in the client path of the 2.2.1 source.
5. **FTS groups/channels, device profiles, plugin update server, ADS-B, QR:** no primary FTS source either way. The OTS comparison page says "No", but that is a third-party claim.
6. **FTS "multi node installation on AWS":** claimed in the README; not verified.
7. **FTS installability today:** issues #685 and #756 report a broken fresh install (DigitalPy "Catalog"). We did not reproduce it.
8. **Discord member counts:** approximate counts from the Discord invite API on 22 Dec 2026.
9. **"TAK Server open-sourced in 2024":** not correct. The GitHub repository has existed since June 2022 (GPL-3.0), and its tagged releases go back to 4.5.
10. **SkirmTAK rows:** written by the SkirmTAK authors. Many SkirmTAK features have automated tests but little field time; see the status section in the README.
11. **SkirmTAK licence:** dual MIT OR Apache-2.0 (both files in the repository; GitHub's licence badge only shows one of them).

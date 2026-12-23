[English](../COMPARISON.md) · **Nederlands**

# SkirmTAK, OpenTAKServer en FreeTAKServer: een vergelijking

*Onderzocht op 22 december 2026 uit primaire bronnen: GitHub-repositories en de GitHub-API, PyPI, officiële documentatie en de uitgebrachte broncode (OTS 1.8.4 en FTS 2.2.1). Aantallen sterren en leden zijn momentopnames van die dag.*

## 1. Inleiding

Zonder OpenTAKServer (OTS) en FreeTAKServer (FTS) zouden opensource-TAK-servers niet zijn waar ze nu zijn. Beide projecten lieten zien dat je een TAK-server voor ATAK, iTAK en WinTAK kunt draaien zonder de server die de overheid verspreidt. Beide hebben jaren praktijkgebruik, grote community's en documentatie die over een lange tijd is opgebouwd. SkirmTAK is een nieuwkomer en kiest een andere aanpak: één statisch gelinkte Rust-binary met de webapp erin. Het is bedoeld voor kleine teams in het veld, in de eerste plaats airsoftteams, maar ook scouting, evenementen en vergelijkbare groepen.
SkirmTAK begon als de server van het Nederlandse airsoftteam PewPatrol en werd in december 2026 afgesplitst als algemeen product. Dit document probeert eerlijk te laten zien waar elk project sterk in is. Het gebruikt de eigen docs, release notes en broncode van de projecten. Waar we iets niet konden controleren, zetten we "?" in plaats van te gokken.

---

## 2. Feiten over de projecten

### 2.1 OpenTAKServer (OTS)

| Onderwerp | Feit | Bron |
|---|---|---|
| Taal / stack | Python 3 (PyPI: `>=3.10,<3.15`), Flask 3 met Flask-Security-Too, Flask-SocketIO, SQLAlchemy, gevent, pika/kombu (RabbitMQ), grpcio, `meshtastic`, `flask-ldap3-login` | [PyPI opentakserver](https://pypi.org/project/opentakserver/) (requires_dist) |
| Web-UI | Aparte repository, React/TypeScript met het framework Mantine | [OpenTAKServer-UI](https://github.com/brian7704/OpenTAKServer-UI) |
| Afhankelijkheden bij draaien | RabbitMQ, nginx, openssl. MediaMTX alleen voor video. | [README – Requirements](https://github.com/brian7704/OpenTAKServer#requirements) |
| Architectuur | Sinds 1.5.0 verdeeld over drie processen (API, EUD-handler, CoT-parser) die via RabbitMQ praten. Er kunnen meerdere CoT-parsers draaien, ook op extra servers. | [docs – Architecture](https://docs.opentakserver.io/architecture.html) |
| Database | SQLAlchemy. De docs-pagina Database zegt dat SQLite de standaard is. De eigen vergelijkingspagina van het project zegt dat het "defaults to PostGIS". Release 1.7.14 voegde PostGIS-ondersteuning toe aan de tabel met punten. De docs spreken elkaar hier tegen (zie §6). | [docs – Database](https://docs.opentakserver.io/database.html), [docs – Feature comparison](https://docs.opentakserver.io/feature_comparison.html), [release 1.7.14](https://github.com/brian7704/OpenTAKServer/releases/tag/1.7.14) |
| Installatie | Installatiescripts van één regel voor Ubuntu en Raspberry Pi. Windows via WSL. Docker-images worden sinds 1.8.1 automatisch gebouwd, en sinds 1.8.3 installeert het image vanaf PyPI. | [README – Installation](https://github.com/brian7704/OpenTAKServer#installation), [1.8.1](https://github.com/brian7704/OpenTAKServer/releases/tag/1.8.1), [1.8.3](https://github.com/brian7704/OpenTAKServer/releases/tag/1.8.3) |
| Licentie | GPL-3.0-or-later. Serverplugins die openbaar verspreid worden, moeten ook GPLv3-compatibel zijn. | [PyPI](https://pypi.org/project/opentakserver/), [docs – Plugins](https://docs.opentakserver.io/plugins.html) |
| Nieuwste release | **1.8.4, 2 december 2026**. 1.8.0 (5 nov 2026) voegde een eerste vorm van federatie toe. | [Releases](https://github.com/brian7704/OpenTAKServer/releases) |
| Activiteit | Zeer actief. Laatste commit 20 dec 2026, regelmatige releases in 2026 (1.7.11 mei, 1.7.13 aug, 1.7.14 okt, 1.8.x nov–dec), meerdere bijdragers van buiten, Weblate-vertalingen in veel talen. | [Commits](https://github.com/brian7704/OpenTAKServer/commits/master), [Releases](https://github.com/brian7704/OpenTAKServer/releases) |
| Community | Ongeveer 410 GitHub-sterren en 116 forks. Discord ongeveer 2.000 leden (telling via de invite-API). Vooral één maintainer (Brian Wallen) plus bijdragers. | [GitHub](https://github.com/brian7704/OpenTAKServer), [Discord](https://discord.gg/6uaVHjtfXN) |
| Clients | ATAK, WinTAK, iTAK, TAKAware, TAKX, CloudTAK, PyTAK | [README](https://github.com/brian7704/OpenTAKServer#current-features) |

**Functies, volgens de docs en release notes:**

- **Verbindingen en beveiliging:** CoT-streaming over TCP en SSL; inloggen van gebruikers; inloggen in twee stappen met een TOTP-app of e-mail; optioneel registreren via e-mail ([docs-index](https://docs.opentakserver.io/)).
- **Certificaten:** maakt automatisch een certificaatautoriteit aan. Inschrijven voor clientcertificaten op poort 8446. Inschrijven met een QR-code voor ATAK en iTAK; daarvoor is een publiek vertrouwd certificaat nodig, zoals Let's Encrypt ([Certificate enrollment](https://docs.opentakserver.io/certificate_enrollment.html)).
- **Gebruikers en toegang:** groepen/kanalen en LDAP/Active Directory ([README](https://github.com/brian7704/OpenTAKServer#current-features)).
- **Gegevens:** data packages, apparaatprofielen, updateserver voor ATAK-plugins, export van sporen als KML/KMZ via `/Marti/ExportMissionKML` (bron `marti_api.py`).
- **Mission API / Data Sync:** beschikbaar sinds 1.4.0. Volgens de docs werkt het alleen over SSL en is het "in the early stages" ([Mission API](https://docs.opentakserver.io/mission_api.html)). 1.7.14 repareerde Data Sync voor WinTAK.
- **Video:** werkt samen met MediaMTX, met opnemen en terugkijken, streamen vanuit de browser, een Kodi-add-on en de Android-app OpenTAK ICU ([Video streaming](https://docs.opentakserver.io/video_streaming.html)).
- **Meshtastic:** PLI en GeoChat in twee richtingen via MQTT, over de MQTT-poort 1883 van RabbitMQ ([Meshtastic](https://docs.opentakserver.io/meshtastic.html)). Daarnaast is er een losse tool, TAK Meshtastic Gateway ([docs](https://docs.opentakserver.io/tak_meshtastic_gateway.html)).
- **ADS-B (Airplanes.live) en AIS (AISHub):** gedocumenteerd ([ADS-B](https://docs.opentakserver.io/adsb.html), [AIS](https://docs.opentakserver.io/ais.html)). Release 1.7.14 meldt echter dat deze taken "have been temporarily disabled", omdat twee afhankelijkheden van PyPI verdwenen ([1.7.14](https://github.com/brian7704/OpenTAKServer/releases/tag/1.7.14)). In de broncode van 1.8.4 staat de ADS-B-taak nog steeds uitgecommentarieerd.
- **Federatie:** "Initial federation support" kwam in 1.8.0 ([1.8.0](https://github.com/brian7704/OpenTAKServer/releases/tag/1.8.0)). De code van 1.8.4 heeft een gRPC-federatieclient die TAK's `fig.proto` (`FederatedChannelStub`) gebruikt. Dat past bij het federatieprotocol v2 van de officiële TAK Server. We vonden geen gRPC-federatie*server*, dus het lijkt alleen uitgaand te werken. In december 2026 stonden er nog meerdere federatie-issues open (bijvoorbeeld [#494](https://github.com/brian7704/OpenTAKServer/issues/494) tot [#497](https://github.com/brian7704/OpenTAKServer/issues/497)).
- **Mumble:** OTS regelt via Ice het inloggen voor een los geïnstalleerde Mumble-server ([Mumble](https://docs.opentakserver.io/mumble.html)).
- **API's en plugins:** een eigen REST-API en de Marti-API ([OTS API](https://docs.opentakserver.io/ots_api.html), [Marti API](https://docs.opentakserver.io/marti_api.html)). Een pluginsysteem voor de server op basis van Flask Blueprints, met een openbare pluginrepository op repo.opentakserver.io ([Plugins](https://docs.opentakserver.io/plugins.html)).

**Bekende beperkingen, volgens de eigen docs en issues:**

- Er moeten meerdere onderdelen geïnstalleerd zijn en draaien: RabbitMQ, nginx en eventueel MediaMTX.
- De Mission API wordt beschreven als vroeg stadium.
- Federatie wordt beschreven als "initial".
- ADS-B en AIS staan tijdelijk uit.
- De database-docs spreken elkaar tegen (standaard SQLite of PostGIS).
- Inschrijven met QR heeft een publiek vertrouwd certificaat nodig.

### 2.2 FreeTAKServer (FTS)

| Onderwerp | Feit | Bron |
|---|---|---|
| Taal / stack | Python 3.11 (PyPI `>=3.11,<4.0`), Flask 3.0, Flask-SocketIO, SQLAlchemy 2, eventlet, pyzmq, het framework DigitalPy, protobuf 3.18, pykml | [PyPI FreeTAKServer](https://pypi.org/project/FreeTAKServer/) |
| Onderdelen | De ZeroTouch-installer zet op: FTS core, FTS-UI (webbeheer), een MediaMTX-videoserver, een Node-RED-integratieserver, een Mumble/Murmur-spraakserver en een webkaart in Node-RED | [ZeroTouch Install](https://freetakteam.github.io/FreeTAKServer-User-Docs/Installation/mechanism/Ansible/ZeroTouchInstall/) |
| Database | Standaard SQLite (`FTS_DATABASE_TYPE: SQLite`) | [Troubleshooting FAQ](https://freetakteam.github.io/FreeTAKServer-User-Docs/Troubleshooting/troubleshooting_faq/) |
| Installatie | ZeroTouch Installer op basis van Ansible (`wget … easy_install.sh \| sudo bash`) voor Ubuntu 22.04, cloud (DigitalOcean/AWS) en Raspberry Pi 4. Ook via pip, Docker/Podman (GHCR-image), Windows (volgens de FAQ niet ondersteund) en een Android-editie. | [Docs-home](https://freetakteam.github.io/FreeTAKServer-User-Docs/), [Docker](https://freetakteam.github.io/FreeTAKServer-User-Docs/Installation/mechanism/Docker/overview/) |
| Licentie | Eclipse Public License 2.0 | [GitHub](https://github.com/FreeTAKTeam/FreeTakServer) |
| Nieuwste release | **v2.2.1, 10 mei 2024**, zowel op GitHub als op PyPI | [Releases](https://github.com/FreeTAKTeam/FreeTakServer/releases), [PyPI](https://pypi.org/project/FreeTAKServer/) |
| Activiteit | Laatste commit op `master`: 29 okt 2024. Geen releases in 2025 of 2026. Elf issues geopend sinds januari 2025, een aantal zonder antwoord, waaronder [#756](https://github.com/FreeTAKTeam/FreeTakServer/issues/756) (nov 2026: een verse Docker-installatie via GHCR faalt met "No module named 'Catalog'", net als [#685](https://github.com/FreeTAKTeam/FreeTakServer/issues/685) uit maart 2024, dat nog openstaat). De organisatie FreeTAKTeam zelf is wel zeer actief met andere projecten, zoals Reticulum Community Hub en LXMF-rs. | [Commits](https://github.com/FreeTAKTeam/FreeTakServer/commits/master), [repo's van de organisatie](https://github.com/FreeTAKTeam) |
| Community | Ongeveer 969 GitHub-sterren en 215 forks (de meeste sterren van de drie). Discord ongeveer 1.460 leden (telling via de invite-API). Openbare testserver. | [GitHub](https://github.com/FreeTAKTeam/FreeTakServer), [Discord](https://discord.gg/VSukyY5wfD) |
| Clients | ATAK, WinTAK, iTAK | [README](https://github.com/FreeTAKTeam/FreeTakServer) |

**Functies, volgens de README en docs:**

- **Web en koppelingen:** webbeheer; een "extensive" REST-API voor koppelingen ([REST API doc](https://freetakteam.github.io/FreeTAKServer-User-Docs/API/REST_API_Doc/)); CLI; koppeling met Telegram via Node-RED.
- **Federatie:** "Federation Service (Connecting two or more FTS instances)", poort 9000 ([README](https://github.com/FreeTAKTeam/FreeTakServer)).
- **Gegevens:** data packages uploaden, delen en ophalen; afbeeldingen versturen; CoT opslaan in een database.
- **Mission API / Data Sync:** "Data Sync / Mission Planning" ([docs-home](https://freetakteam.github.io/FreeTAKServer-User-Docs/)). De broncode van 2.2.1 bevat routes onder `/Marti/api/missions/...`.
- **ExCheck:** checklists, met de WinTAK-plugin. De ATAK-plugin voor ExCheck vraagt toegang tot tak.gov.
- **KML maken:** REST `/ManageKML/postKML` (broncode).
- **Beveiliging:** SSL met automatisch gemaakte certificaten sinds 1.5 ([SSL](https://freetakteam.github.io/FreeTAKServer-User-Docs/administration/SSL/)). Er kunnen verbindingspakketten voor clients gemaakt worden.
- **Video:** beheer van videostreams (sinds 1.9) met MediaMTX als losse dienst ([Video Management](https://freetakteam.github.io/FreeTAKServer-User-Docs/Usage/VideoManagement/), [Video Server](https://freetakteam.github.io/FreeTAKServer-User-Docs/administration/brokered/Video/Installation/)).
- **Spraak:** een Mumble-server die naast FTS wordt geïnstalleerd ([Voice](https://freetakteam.github.io/FreeTAKServer-User-Docs/administration/brokered/Voice/VoiceServer/)).
- **Webkaart:** gebouwd op Node-RED.
- **Ontwerp:** CoT-verwerking vanuit een domeinmodel ([FAQ](https://freetakteam.github.io/FreeTAKServer-User-Docs/About/FAQ/)).
- **Eigen functietabel:** de tabel in de FTS-docs noemt Protobuf-CoT en LDAP/AD volledig ondersteund in "FTS 2.X" ([Features compared](https://freetakteam.github.io/FreeTAKServer-User-Docs/About/FeaturesCompared/)). In de broncode van 2.2.1 vonden we geen code om met LDAP in te loggen; alleen gegenereerde Swagger-API-modellen noemen LDAP. Protobuf-serialisatie vonden we alleen in de federatiediensten, niet in de route waarlangs clients streamen. Daarom staan deze twee hieronder op "?".
- **Certificaat-inschrijving:** in de broncode van 2.2.1 vonden we geen inschrijf-endpoint zoals TAK dat heeft (`/Marti/api/tls/...`). De vergelijkingspagina van OTS zet inschrijving bij FTS ook op "No".

**Bekende beperkingen, volgens de eigen docs en issues:**

- Geen release sinds mei 2024.
- De open issues hierboven melden dat verse installaties via Docker en pip mislukken.
- Windows wordt "not supported" (FAQ).
- Voor alle functies zijn meerdere onderdelen nodig: Node-RED, MediaMTX, Mumble en FTS-UI.
- De oudere webkaart draaide niet op de Raspberry Pi (FAQ).

### 2.3 Officiële TAK Server (TAK Product Center)

- **Code en licentie:** Java (Java 17) met PostgreSQL/PostGIS en Apache Ignite. De broncode staat openbaar op [github.com/TAK-Product-Center/Server](https://github.com/TAK-Product-Center/Server) onder GPL-3.0 (het bestand LICENSE). De repository is aangemaakt in **juni 2022**, dus de bewering "open-sourced in 2024" klopt niet. Er zijn releases van 4.5 tot en met **5.7-RELEASE-14 (3 april 2026)** en ongeveer 725 sterren. Binaries worden verspreid via tak.gov.
- **Reikwijdte:** de referentie-implementatie. Die heeft alle functies, waaronder federatie v1/v2, Mission API/Data Sync en LDAP. Hij is zwaarder om te installeren en te draaien.

### 2.4 goatak (Go)

- **Wat het is:** [kdudkov/goatak](https://github.com/kdudkov/goatak). Go, AGPL-3.0, nieuwste release v0.24.0 (8 mei 2026), ongeveer 200 sterren. Komt als één binary of Docker-image.
- **Functies:** CoT in XML en protobuf, certificaat-inschrijving v1 en v2, mission packages, eenvoudige Data Sync/missies, videofeeds, zichtbaarheidsbereiken, en een webclient met RedX en Digital Pointer. De architectuur lijkt van alle projecten het meest op die van SkirmTAK.

---

### 2.5 MeshCore Open TAK als veldclient en gateway (23 december 2026)

[MeshCore Open TAK](https://cascadiamesh.org/meshcore-open-tak-user-guide/) kan via één telefoon de posities van een heel meshteam naar een TAK-server sturen. Het is een aanvulling op de vergeleken servers. Voor SkirmTAK is vooral de combinatie van meerdere spelers op één verbinding en een privékanaal per team interessant. De [technische vergelijking en veldproef](MESHCORE-OPEN-TAK.md) beschrijven de benodigde aanpassing aan de toestelregistratie en de grenzen van chat- en mediaoverdracht.

## 3. Vergelijkingstabel

Legenda: ✅ ondersteund · ⚠️ gedeeltelijk / beperkt / heeft een extra onderdeel nodig · ❌ niet ondersteund · ? niet te controleren. Toelichting tussen haakjes.

| | **SkirmTAK** | **OpenTAKServer** | **FreeTAKServer** |
|---|---|---|---|
| Taal | Rust | Python 3.10–3.14 (+ React-UI) | Python 3.11 |
| Licentie | MIT OR Apache-2.0 | GPL-3.0-or-later | EPL-2.0 |
| Nieuwste release | 0.1.0 (dec 2026) | 1.8.4 (2 dec 2026) | 2.2.1 (10 mei 2024) |
| Activiteit 2025–2026 | nieuw | ✅ zeer actief | ⚠️ geen commits op master sinds okt 2024 |
| Community / praktijkgebruik | nieuw, weinig gebruikers, weinig praktijktijd | ✅ ~410★, ~2.000 op Discord | ✅ ~969★, ~1.460 op Discord, langste geschiedenis |
| Uitrol | één statische binary (~28 MB, webapp erin) | Python-app + RabbitMQ + nginx (+ MediaMTX); installatiescripts; Docker | Python-app + FTS-UI + Node-RED + MediaMTX + Mumble; ZeroTouch (Ansible); Docker |
| Database | SQLite (ingebouwd) | SQLAlchemy (SQLite of PostgreSQL/PostGIS) | SQLite (SQLAlchemy) |
| Raspberry Pi | ✅ (statische binary) | ✅ installer | ✅ ZTI |
| CoT over TCP | ✅ | ✅ | ✅ |
| CoT over TLS met clientcertificaten | ✅ | ✅ | ✅ |
| TAK-protocol v1 (protobuf) op clientstreams | ✅ | ? (niet gevonden in de EUD-handler van 1.8.4) | ? (docs zeggen het; alleen gevonden in federatiecode) |
| Eigen certificaatautoriteit | ✅ | ✅ | ⚠️ (automatisch gemaakte certificaten) |
| Certificaat-inschrijving (ATAK/iTAK) | ✅ | ✅ | ❌ (geen inschrijf-endpoint in de broncode van 2.2.1) |
| QR quick connect | ✅ | ✅ (vertrouwd certificaat nodig) | ? |
| Data packages (Marti) | ✅ | ✅ | ✅ |
| Mission API / Data Sync | ❌ | ⚠️ (werkt, docs zeggen "early stages") | ✅ (docs; routes in de broncode) |
| ExCheck | ❌ | ❌ ("coming soon" op de OTS-pagina) | ✅ |
| Apparaatprofielen | ✅ | ✅ | ? |
| Updateserver voor ATAK-plugins | ✅ | ✅ | ? |
| Groepen / kanalen | ✅ | ✅ | ? |
| LDAP / AD | ❌ | ✅ | ? (docs zeggen het; geen implementatie gevonden) |
| Inloggen in twee stappen | ❌ | ✅ (TOTP/e-mail) | ? |
| Officiële TAK-federatie | ❌ | ⚠️ (eerste vorm, v2 gRPC, alleen uitgaand, sinds 1.8.0) | ❌ (alleen FTS naar FTS) |
| Koppeling server–server (eigen protocol) | ✅ (veld ↔ centraal, via WebSocket) | – | ✅ (FTS ↔ FTS) |
| Web-UI met live kaart | ✅ (Rust/egui → WASM, ingebouwd; Engels en Nederlands) | ✅ (React/Mantine, veel talen) | ✅ (FTS-UI + webkaart in Node-RED) |
| Terugkijken / GPX-export | ✅ | ? | ? |
| KML-export | ✅ | ✅ (export van sporen als KML/KMZ) | ✅ (KML maken via REST) |
| Videostreaming | ⚠️ (MediaMTX ernaast) | ✅ (koppeling met MediaMTX, opnemen) | ⚠️ (MediaMTX als losse dienst) |
| Spraak (Mumble) | ✅ (Mumble-server ingebouwd) | ⚠️ (regelt inloggen voor een externe Mumble) | ⚠️ (Mumble ernaast geïnstalleerd) |
| Meshtastic | ✅ (serieel/TCP/MQTT; ATAK-plugin v1 + TAKPacketV2) | ✅ (MQTT; PLI + GeoChat) | ❌ (roadmap) |
| SDR-portofoons (PMR446) | ✅ (rtl_tcp/SoapySDR nodig) | ❌ (SDR's via het netwerk "planned") | ❌ |
| ADS-B- / AIS-feeds | ❌ | ⚠️ (gedocumenteerd; tijdelijk uit sinds 1.7.14) | ? |
| REST-API | ✅ (tokens; met FTS-compatibele routes) | ✅ | ✅ (uitgebreid) |
| SSE / webhooks | ✅ | ? (Socket.IO) | ? |
| Ingebouwde MQTT-broker | ✅ | ⚠️ (via de MQTT-plugin van RabbitMQ) | ? |
| Prometheus-metrics | ✅ | ? | ? |
| Pluginsysteem voor de server | ❌ (wel: updateserver voor ATAK-plugins ✅) | ✅ (Flask-blueprints + pluginrepository) | ? |
| Opschalen over meerdere nodes | ❌ | ⚠️ (extra CoT-parsers via RabbitMQ) | ? ("multi node installation" genoemd in de README) |
| Clients die het project noemt | ATAK, iTAK (WinTAK werkt naar verwachting, niet getest) | ATAK, WinTAK, iTAK, TAKAware, TAKX, CloudTAK, PyTAK | ATAK, WinTAK, iTAK |

---

## 4. Wat telt bij airsoft

Airsoftspellen stellen eigen eisen aan een TAK-server. Hier is SkirmTAK anders ontworpen. De andere servers kunnen een
deel hiervan ook, vaak met extra onderdelen:

| Wat airsoft vraagt | SkirmTAK |
|---|---|
| Op zaterdagochtend opgezet door iemand die geen systeembeheerder is, misschien op een laptop of Raspberry Pi op het veld | één bestand + installatiewizard in de browser; geen Python, RabbitMQ, nginx of Docker |
| Twintig nieuwe spelers in tien minuten op hun telefoon | spelers in bulk aanmaken, eenmalige koppelcodes en QR-codes voor ATAK en iTAK, een koppelpagina om via WhatsApp te sturen |
| Blauw en Rood mogen elkaar niet zien; de spelleiding ziet iedereen | groepen per team, `*` voor de commandopost; toeschouwers krijgen een vertraagd openbaar beeld (geen valsspelen) |
| Teamkleur en rol voor iedereen ingesteld | apparaatprofielen die bij het verbinden naar ATAK gaan |
| Geen mobiel bereik in het bos | offline veldkits (luchtfoto, veldkaart als overlay, spawns, doelen) als data packages; Meshtastic-LoRa neemt het vanzelf over als 5G wegvalt; koppeling veldserver ↔ centrale server met opsparen en doorsturen |
| Portofoons horen bij het spel | PMR446-ontvanger (alle 16 kanalen met één SDR), live meeluisteren en opnames; ingebouwde Mumble-server met team- en commandokanalen |
| Spelrekwisieten (bomb props, capture points) | ingebouwde MQTT-broker en webhooks: een ESP32-prop kan markers plaatsen en alarm slaan |
| De nabespreking | het hele spel terugkijken op de kaart met de chat van dat moment; GPX-export |
| Een team draaiende houden | agenda met open spellen op velden, datumprikker, carpool |

## 5. Wanneer kies je wat

- **Officiële TAK Server:** kies deze als je volledig moet aansluiten op het TAK-ecosysteem. Dat betekent federatie met TAK-servers van overheid of partners, de volledige Mission API/Data Sync, LDAP en langdurige ondersteuning via tak.gov. Reken op een zwaardere opzet (Java en PostgreSQL).
- **OpenTAKServer:** op dit moment de community-server met de meeste functies en de meest actieve ontwikkeling. Kies deze als je nodig hebt:
  - LDAP/AD of inloggen in twee stappen;
  - Mission API/Data Sync;
  - een eerste vorm van officiële federatie;
  - video-opnames;
  - plugins;
  - Meshtastic;
  - een grote en actieve community;
  - een UI in veel talen.

  Hij past bij je als je er zonder moeite RabbitMQ en nginx naast draait.
- **FreeTAKServer:** kies deze als je waarde hecht aan de lange geschiedenis en grote community, de aanpak met een domeinmodel, ExCheck, de uitgebreide REST-API, de koppelingen met Node-RED of de Android-editie. Federatie van FTS naar FTS is er ook. Controleer eerst of de huidige release zonder problemen installeert op jouw platform, want sinds mei 2024 is er geen nieuwe release geweest.
- **goatak:** kies deze als je een lichte, losse binary in Go wilt met inschrijving en eenvoudige Data Sync, en de AGPL-licentie voor jou geen probleem is.
- **SkirmTAK:** kies deze als je één bestand wilt uitrollen, bijvoorbeeld op een laptop of Raspberry Pi in het veld zonder internet, zonder Python, RabbitMQ, nginx of Docker. De andere sterke punten zijn:
  - een ruime MIT/Apache-licentie;
  - een webcommandopost met terugkijken en GPX-export;
  - een ingebouwde Mumble-server en MQTT-broker;
  - Meshtastic en PMR446-SDR in één pakket;
  - een koppeling tussen veldserver en centrale server.

  Kies SkirmTAK (nog) niet als je officiële TAK-federatie, Mission API/Data Sync, LDAP/AD, ADS-B/AIS-feeds of opschalen over meerdere nodes nodig hebt, of als je een server nodig hebt die zich al lang in het veld heeft bewezen. SkirmTAK is nieuw, heeft weinig gebruikers en weinig praktijktijd.

---

## 6. Beweringen die we niet konden controleren, of die voorzichtigheid vragen

1. **Standaarddatabase van OTS:** de pagina Database zegt SQLite en de vergelijkingspagina zegt PostGIS. Beide zijn van 2025; de docs-site toont nog "1.7.0 documentation".
2. **Richting van de OTS-federatie:** we vonden in 1.8.4 alleen een gRPC-*client*, dus het lijkt alleen uitgaand te werken. Of het samenwerkt met de officiële TAK Server 5.x is niet getest.
3. **TAK-protocol (protobuf) op clientstreams bij OTS:** we vonden geen protobuf-verwerking in `eud_handler`/`cot_parser` van 1.8.4. Het kan op een plek zitten waar we niet gekeken hebben.
4. **Protobuf-CoT en LDAP/AD bij FTS:** de tabel in de FTS-docs noemt beide. We vonden geen implementatie in de clientroute van de broncode van 2.2.1.
5. **Groepen/kanalen, apparaatprofielen, plugin-updateserver, ADS-B en QR bij FTS:** geen primaire FTS-bron, voor of tegen. De vergelijkingspagina van OTS zegt "No", maar dat is een bewering van een ander.
6. **FTS "multi node installation on AWS":** genoemd in de README; niet gecontroleerd.
7. **Of FTS vandaag te installeren is:** issues #685 en #756 melden een kapotte verse installatie (DigitalPy "Catalog"). We hebben dat niet nagebootst.
8. **Aantallen Discord-leden:** benaderde aantallen uit de invite-API van Discord op 22 dec 2026.
9. **"TAK Server open-sourced in 2024":** klopt niet. De GitHub-repository bestaat sinds juni 2022 (GPL-3.0), en de getagde releases gaan terug tot 4.5.
10. **Rijen over SkirmTAK:** geschreven door de makers van SkirmTAK. Veel functies van SkirmTAK hebben automatische tests maar weinig praktijktijd; zie het onderdeel Stand van zaken in de [README](../../README.nl.md#stand-van-zaken).
11. **Licentie van SkirmTAK:** dubbel, MIT OR Apache-2.0 (beide bestanden staan in de repository; de licentiebadge van GitHub toont er maar één).

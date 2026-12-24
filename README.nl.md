[English](README.md) · **Nederlands**

> **Branch `surrealdb`:** deze variant gebruikt een ingebakken SurrealDB (BSL 1.1) in plaats van SQLite, met live queries,
> geo-queries en een graaf. Zie [SURREALDB.md](SURREALDB.md). `main` blijft op SQLite (alleen MIT/Apache).

# SkirmTAK

**Een complete TAK-server in één Rust-binary, gebouwd met airsoftteams in gedachten.**

SkirmTAK is een server voor ATAK, iTAK en WinTAK. Je kopieert één bestand naar een goedkope VPS, een laptop of een
Raspberry Pi op het veld en start het. Een installatiewizard in de browser doet de rest. Spelers doen mee door een
QR-code te scannen. Geen Python, geen RabbitMQ, geen nginx, geen Docker, geen databaseserver.

Het is gegroeid uit de server van [PewPatrol](https://pewpatrol.nl), een klein Nederlands airsoftteam. Het is afgesplitst
als algemeen product, zodat andere teams het ook kunnen gebruiken (en iedereen die een gedeelde kaart wil zonder
IT-afdeling).

🌐 **Website:** <https://skirmtak.com> · 📖 **[Handleiding](docs/nl/HANDLEIDING.md)** · ⚖️ **[Vergeleken met OpenTAKServer en FreeTAKServer](docs/nl/VERGELIJKING.md)**

## Waarom nog een TAK-server?

Er zijn goede opensource-TAK-servers: [OpenTAKServer](https://github.com/brian7704/OpenTAKServer) en
[FreeTAKServer](https://github.com/FreeTAKTeam/FreeTakServer) hebben jaren praktijkgebruik en grote community's, en de
[officiële TAK Server](https://github.com/TAK-Product-Center/Server) is de referentie. Het zijn Python- of
Java-applicaties met meerdere bewegende delen (message broker, webserver, database, soms Node-RED).

SkirmTAK maakt andere keuzes, voor kleine teams in het veld:

- **Eén bestand.** Een statisch gelinkte binary (~28 MB) met de webapp erin. Bijwerken is een bestand vervangen; een back-up is één map.
- **Gemaakt voor de speldag.** Twintig spelers aanmelden op een parkeerplaats, teams die elkaar niet mogen zien, geen bereik in
  het bos, portofoons, spelrekwisieten en achteraf een nabespreking. Zie [wat telt bij airsoft](docs/nl/VERGELIJKING.md#4-wat-telt-bij-airsoft).
- **Alles zit erin.** Certificaatautoriteit, Mumble-spraakserver, MQTT-broker, Meshtastic-gateway en een PMR446-ontvanger
  zijn modules van hetzelfde programma. Zet aan wat je nodig hebt.
- **Ruime licentie.** MIT of Apache-2.0: gebruik het, fork het, neem delen over in je eigen project.

Wat het (nog) *niet* doet: federatie met de officiële TAK Server, Mission API / Data Sync, LDAP, ADS-B/AIS-feeds,
opschalen over meerdere nodes. Heb je dat nodig, kijk dan naar de projecten hierboven. De [vergelijking](docs/nl/VERGELIJKING.md)
is onderzocht uit hun eigen bronnen en probeert eerlijk te zijn.

## Snel starten

```sh
# Linux x86_64 (gebruik skirmtak-aarch64 op een Raspberry Pi 4/5 of andere 64-bit ARM)
curl -LO https://github.com/phendriksnl/skirmtak/releases/latest/download/skirmtak-x86_64
chmod +x skirmtak-x86_64 && sudo mv skirmtak-x86_64 /usr/local/bin/skirmtak

skirmtak init --hostname tak.example.org     # schrijft skirmtak.toml
skirmtak serve
# open http://tak.example.org:8080 en volg de installatiewizard
```

Poorten: **8089** (CoT over TLS, wat ATAK gebruikt), **8443** (Marti-API, data packages), **8446** (certificaat-inschrijving),
**8080** (webapp; zet er HTTPS voor), **64738** (Mumble, optioneel). Draaien als dienst, achter een reverse proxy, en
een volledige uitleg van installatie tot het eerste spel: zie de **[Handleiding](docs/nl/HANDLEIDING.md)**.

## Functies

**TAK-kern**
- CoT-streaming over TCP en TLS met clientcertificaten; onderhandelen over **TAK Protocol v1 (protobuf)**
- Groepen: Blauw en Rood zien elkaar niet, de commandopost (`*`) ziet alles; privéberichten
- Ingebouwde **certificaatautoriteit**, inschrijven voor ATAK en iTAK, verbindingspakketten, **QR quick connect**, eenmalige koppelcodes, intrekken
- Marti-API: data packages, KML-export; **apparaatprofielen** (teamkleur, rol en callsign bij het verbinden naar de telefoon); **updateserver voor ATAK-plugins**
- Een verloren of gestolen telefoon blokkeren op apparaat-id

**Webcommandopost** (Rust → WebAssembly, Engels en Nederlands)
- Live kaart (luchtfoto's) met spelers, sporen, markers en noodmeldingen
- Chat naar iedereen, een team of één speler; markers via rechtsklik; omroep/alarm
- Afstand en richting meten, digitale aanwijzer op elke telefoon, een speler volgen, kaders in MIL-STD-2525-stijl
- Een speldag **terugkijken** op een tijdlijn met de chat van dat moment; sporen exporteren als **GPX**
- Spelers in bulk, koppelen via QR of link, certificaten, bestanden, alle instellingen; rol kijker; vertraagd openbaar meekijken

**Spraak en portofoons**
- Ingebouwde **Mumble**-server: Mumla/Mumble loggen in met dezelfde accounts, kanalen per team plus een commandokanaal
- **PMR446-ontvanger**: één RTL-SDR hoort alle 16 kanalen; live meeluisteren in de browser en opnames (`rtl_tcp` of SoapySDR nodig)

**In het veld**
- **Meshtastic**-gateway (USB, TCP of MQTT; formaat van de ATAK-plugin en TAKPacketV2): LoRa neemt het over als 5G wegvalt, spelers met allebei komen één keer op de kaart
- Offline **veldkits** per veld: luchtfoto, veldkaart als overlay, spawns en doelen als ATAK-data packages
- **Federatie** tussen een kleine veldserver en een centrale server via één WebSocket, met opsparen en doorsturen
- Eigen GPS-positie via gpsd

**Koppelingen**
- REST-API met tokens (ook routes die compatibel zijn met FreeTAKServer), Server-Sent Events, ondertekende webhooks
- Ingebouwde **MQTT-broker** met opdrachten (ESP32-spelrekwisieten kunnen markers plaatsen en alarm slaan), voorbeelden voor Node-RED en Home Assistant
- Prometheus-metrics; video van drones en bodycams via MediaMTX dat ernaast draait

**Voor het team**
- Agenda met open spellen op velden, datumprikker, carpool

## Stand van zaken

SkirmTAK is jong. De kern (CoT-routering, webapp, inschrijven, data packages) draait de server van een echt team. Veel
andere onderdelen hebben automatische tests en zijn getest tegen de specificaties en onze eigen testclients, maar hebben
weinig of geen tijd in een echt spel gehad: protobuf-streaming, apparaatprofielen, de Meshtastic-gateway, federatie en
de ontvanger voor portofoons. Foutmeldingen en ervaringen uit het veld zijn heel welkom in
[Issues](https://github.com/phendriksnl/skirmtak/issues) en [Discussions](https://github.com/phendriksnl/skirmtak/discussions).

Codecommentaar en een deel van de docs zijn nog Nederlands; de webapp, de handleiding en de belangrijkste docs zijn in
het Engels. Nederlandse versies van de docs staan in [`docs/nl/`](docs/nl/).

## Documentatie

| | |
|---|---|
| [Handleiding](docs/nl/HANDLEIDING.md) | installeren, eerste spel, telefoons, checklist voor de speldag |
| [Vergelijking](docs/nl/VERGELIJKING.md) | SkirmTAK vs OpenTAKServer vs FreeTAKServer (en de officiële TAK Server, goatak) |
| [Telefoons](docs/nl/TELEFOONS.md) | ATAK en iTAK koppelen, QR, verbindingspakketten, wat iOS anders doet |
| [Kaarten](docs/nl/KAARTEN.md) | veldkits, offline luchtfoto's |
| [Spraak](docs/nl/SPRAAK.md) · [Video](docs/nl/VIDEO.md) | Mumble en PMR446; drones en bodycams |
| [Meshtastic](docs/nl/MESHTASTIC.md) | LoRa-gateway, 5G + LoRa |
| [Federatie](docs/nl/FEDERATIE.md) | veldserver ↔ centrale server |
| [Evenementmodus](docs/nl/EVENEMENT.md) | concept: server bij de organisatie, teams koppelen de hunne, kanten, scorebord |
| [NABV als rootserver](docs/nl/NABV.md) | concept: getrapte federatie, OIDC-lidmaatschap en inschrijf-API |
| [Commandostructuur](docs/nl/COMMANDO.md) | idee: rollen & rechten voor root-, veld- en teamservers |
| [Onderhoud & updates](docs/nl/BEHEER-UPDATE.md) | idee: `superadmin`/onderhoudsrol, ZeroTier-beheer & in-app updates (SHA256) |
| [Radtel RT-950 PRO](docs/nl/RADIO-RT950.md) | idee: APRS, kanaallijsten & custom firmware (met wettelijke PMR446-noot) |
| [Externe hardware](docs/nl/HARDWARE.md) | idee: ESP32 capture points, bom-prop, tripwire, Shelly-sirene, Pelicase field-in-a-box |
| [Rhai-scripts](docs/nl/RHAI.md) | optionele `--features rhai`: puur-Rust sandboxed spelregels & voorbeelden |
| [Kaartpakket met AI](docs/nl/VELDPAKKET-AI.md) | gids: met AI objecten/zones maken, inladen in SkirmTAK & toekomstmuziek (3D-kaarten) |
| [NoModem (ESP32-S3 LTE)](docs/nl/NOMODEM-ESP32.md) | bevindingen: receive-only 4G-dekkingsscanner via ingest, beperkingen & AGPL-3.0 |
| [Beta-testgids](docs/nl/TESTGIDS-BETA.md) | compleet overzicht voor testers: links (`/todo`, `/welkom`, `/team`), checklist & externe bronnen |
| [Mobiele app (PoC & UI)](docs/nl/MOBIELE-APP.md) | architectuur, UI-concept (3 kernschermen SVG) & pure-Rust `experiments/mobile-poc/` |
| [Telefonie](docs/nl/TELEFONIE.md) | idee: SIP naast Mumble, SOS-belronde, DECT, veldtelefoons |
| [ZeroTier & Zenoh](docs/nl/ZEROTIER-ZENOH.md) | idee: optioneel overlay-netwerk en pub/sub-bus voor veldnodes |
| [CoreMP135 demo-node](docs/nl/COREMP135.md) | onderzoek: armv7-build en 320×240 touchscreen-menu |
| [Overdracht](docs/nl/OVERDRACHT.md) | actuele stand voor de volgende sessie (branches `main`, `flows`, `ui`) |
| [API](docs/nl/API.md) | REST, events, webhooks, MQTT, Node-RED, Home Assistant |
| [Team](docs/nl/TEAM.md) | agenda, datumprikker, carpool |
| [Flows](docs/nl/FLOWS.md) | ingebouwde flow-editor in Node-RED-stijl (proef, branch `flows`) |
| [Roadmap](https://roadmap.skirmtak.com) | waar SkirmTAK naartoe gaat (Nederlands: [roadmap.pewpatrol.nl](https://roadmap.pewpatrol.nl)) |
| [Architectuur](docs/nl/ARCHITECTUUR.md) | hoe het in elkaar zit |
| [Interne berichtstromen](docs/nl/ARCHITECTUUR-BERICHTSTROMEN.md) | review van Hub, kanalen en drop-beleid (dec. 2026), met migratiepad in 12 stappen |

## Bouwen uit de broncode

```sh
# nodig: Rust (stable), het target wasm32-unknown-unknown, wasm-bindgen-cli 0.2.129 en cargo-zigbuild (+ zig)
scripts/build.sh          # tests, webapp (WebAssembly), statische binaries in dist/ voor x86_64 en aarch64
cargo test -p skirmtak -p skirmtak-api   # unit-tests (met een controle dat elke UI-tekst vertaald is)
scripts/rooktest.sh        # end-to-end-rooktest met echte TLS, openssl en curl
cargo run -p skirmtak-ui -- http://127.0.0.1:8080   # de webapp native, om te ontwikkelen
```

| | |
|---|---|
| `crates/skirmtak` | de server |
| `crates/skirmtak-api` | types die server en webapp delen (instellingen, JSON-API) en de vertalingen |
| `crates/skirmtak-ui` | de webapp (egui → WebAssembly), ingebakken in de server |
| `kaarten/` | Nederlandse airsoftvelden (OpenStreetMap) en veldkits |
| `deploy/` | systemd-unit |

## Licentie

Je mag SkirmTAK naar keuze gebruiken onder [MIT](LICENSE-MIT) of [Apache-2.0](LICENSE-APACHE). Tenzij je uitdrukkelijk
iets anders aangeeft, valt elke bijdrage die je instuurt onder dezelfde twee licenties, zonder extra voorwaarden.

Gegevens van anderen: veldgrenzen uit OpenStreetMap (ODbL); luchtfoto's en kaarten van Kadaster/PDOK worden pas tijdens
gebruik opgehaald. De geprinte veldkaarten van airsoftvelden en de Meshtastic-woordenboeken voor compressie (GPL-3.0)
zitten er niet bij.

SkirmTAK is een onafhankelijke implementatie van de openbaar beschreven TAK-protocollen. Het is niet verbonden aan en
niet goedgekeurd door het TAK Product Center. ATAK, iTAK, WinTAK en TAK zijn namen van het TAK Product Center; ze staan
hier alleen om te beschrijven waarmee SkirmTAK samenwerkt.

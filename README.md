**English** · [Nederlands](README.nl.md)

> **Branch `surrealdb`:** this variant uses an embedded SurrealDB (BSL 1.1) instead of SQLite, with live queries,
> geo queries and a graph. See [SURREALDB.md](SURREALDB.md) (Dutch). `main` stays on SQLite (MIT/Apache only).

# SkirmTAK

**A complete TAK server in one Rust binary, built with airsoft teams in mind.**

SkirmTAK is a server for ATAK, iTAK and WinTAK. You copy one file to a cheap VPS, a laptop or a Raspberry Pi at the
field, start it, and a setup wizard in the browser does the rest. Players join by scanning a QR code. No Python,
no RabbitMQ, no nginx, no Docker, no database server.

It grew out of the server of [PewPatrol](https://pewpatrol.nl), a small Dutch airsoft team, and was split off as a
general product so other teams (and anyone else who wants a shared map without an IT department) can use it.

🌐 **Website:** <https://skirmtak.com> · 📖 **[Guide](docs/GUIDE.md)** · ⚖️ **[Compared with OpenTAKServer and FreeTAKServer](docs/COMPARISON.md)**

## Why another TAK server?

There are good open-source TAK servers: [OpenTAKServer](https://github.com/brian7704/OpenTAKServer) and
[FreeTAKServer](https://github.com/FreeTAKTeam/FreeTakServer) have years of field use and large communities, and the
[official TAK Server](https://github.com/TAK-Product-Center/Server) is the reference. They are Python or Java
applications with several moving parts (message broker, web server, database, sometimes Node-RED).

SkirmTAK makes different trade-offs, for small teams in the field:

- **One file.** A statically linked binary (~26 MB) with the web app built in. Updating is replacing a file; a backup is one folder.
- **Made for game day.** Onboarding twenty players in a car park, teams that must not see each other, no coverage in the woods,
  walkie-talkies, game props, and a debrief afterwards. See [what matters for airsoft](docs/COMPARISON.md#4-what-matters-for-airsoft).
- **Batteries included.** Certificate authority, Mumble voice server, MQTT broker, Meshtastic gateway and a PMR446 radio receiver are
  modules of the same program. Turn on what you need.
- **Permissive licence.** MIT or Apache-2.0: use it, fork it, lift parts into your own project.

What it does *not* do (yet): official TAK Server federation, Mission API / Data Sync, LDAP, ADS-B/AIS feeds, multi-node
scaling. If you need those, look at the projects above. The [comparison](docs/COMPARISON.md) is researched from their
sources and tries to be fair.

## Quick start

```sh
# Linux x86_64 (use skirmtak-aarch64 on a Raspberry Pi 4/5 or other 64-bit ARM)
curl -LO https://github.com/phendriksnl/skirmtak/releases/latest/download/skirmtak-x86_64
chmod +x skirmtak-x86_64 && sudo mv skirmtak-x86_64 /usr/local/bin/skirmtak

skirmtak init --hostname tak.example.org     # writes skirmtak.toml
skirmtak serve
# open http://tak.example.org:8080 and follow the setup wizard
```

Ports: **8089** (CoT over TLS, what ATAK uses), **8443** (Marti API, data packages), **8446** (certificate enrollment),
**8080** (web app; put it behind HTTPS), **64738** (Mumble, optional). Running it as a service, behind a reverse proxy,
and a full walkthrough from install to the first game: see the **[Guide](docs/GUIDE.md)**.

## Features

**TAK core**
- CoT streaming over TCP and TLS with client certificates; **TAK Protocol v1 (protobuf)** negotiation
- Groups: Blue and Red can't see each other, the command post (`*`) sees everything; private messages
- Built-in **certificate authority**, enrollment for ATAK and iTAK, connection packages, **QR quick connect**, one-time pairing codes, revocation
- Marti API: data packages, KML export; **device profiles** (team colour, role, callsign pushed on connect); **ATAK plugin update server**
- Block a lost or stolen phone by device id

**Web command post** (Rust → WebAssembly, English and Dutch)
- Live map (aerial imagery) with players, tracks, markers and emergencies
- Chat to everyone, a team or one player; markers by right-click; broadcast/alarm
- Measure distance and bearing, digital pointer on every phone, follow a player, MIL-STD-2525 style frames
- **Replay** a game day on a timeline with the chat of that moment; export tracks as **GPX**
- Players in bulk, pairing by QR or link, certificates, files, all settings; viewer role; delayed public spectator view

**Voice and radio**
- Built-in **Mumble** server: Mumla/Mumble log in with the same accounts, channels per team plus a command channel
- **PMR446 receiver**: one RTL-SDR hears all 16 channels; live listening in the browser and recordings (needs `rtl_tcp` or SoapySDR)

**In the field**
- **Meshtastic** gateway (USB, TCP or MQTT; ATAK plugin format and TAKPacketV2): LoRa takes over when 5G drops, players with both show up once
- Offline **field kits** per field: aerial photo, field map overlay, spawns and objectives as ATAK data packages
- **Federation** between a small field server and a central server over one WebSocket, with store-and-forward
- Own GPS position via gpsd

**Integrations**
- REST API with tokens (including FreeTAKServer-compatible routes), Server-Sent Events, signed webhooks
- Built-in **MQTT broker** with commands (ESP32 game props can place markers and raise alarms), Node-RED and Home Assistant examples
- Prometheus metrics; video from drones and body cams via MediaMTX running next to it

**For the team**
- Calendar of open games at fields, date poll, carpool

## Status

SkirmTAK is young. The core (CoT routing, web app, enrollment, data packages) runs a real team's server. Many other parts
have automated tests and were tested against the specifications and our own test clients, but have had little or no
time in a real game: protobuf streaming, device profiles, the Meshtastic gateway, federation, and the radio receiver.
Bug reports and field experience are very welcome in [Issues](https://github.com/phendriksnl/skirmtak/issues) and
[Discussions](https://github.com/phendriksnl/skirmtak/discussions).

Code comments and some docs are still in Dutch; the web app, the guide and the main docs are in English.

## Documentation

| | |
|---|---|
| [Guide](docs/GUIDE.md) | install, first game, phones, game-day checklist |
| [Comparison](docs/COMPARISON.md) | SkirmTAK vs OpenTAKServer vs FreeTAKServer (and the official TAK Server, goatak) |
| [Phones](docs/PHONES.md) | pairing ATAK and iTAK, QR, connection packages, iOS quirks |
| [Maps](docs/MAPS.md) | field kits, offline imagery |
| [Voice](docs/VOICE.md) · [Video](docs/VIDEO.md) | Mumble and PMR446; drones and body cams |
| [Meshtastic](docs/MESHTASTIC.md) | LoRa gateway, 5G + LoRa |
| [Federation](docs/FEDERATION.md) | field server ↔ central server |
| [Event mode](docs/EVENTS.md) | concept: organiser server, every team links its own, sides, scoreboard |
| [Association root server (NABV)](docs/NABV.md) | concept: three-tier federation, OIDC membership & event sign-up API |
| [Telephony](docs/TELEPHONY.md) | idea: SIP next to Mumble, SOS phone round, DECT, field telephones |
| [API](docs/API.md) | REST, events, webhooks, MQTT, Node-RED, Home Assistant |
| [Team](docs/TEAM.md) | calendar, date poll, carpool |
| [Flows](docs/FLOWS.md) | built-in Node-RED-style flow editor (experimental, branch `flows`) |
| [Roadmap](https://roadmap.skirmtak.com) | where SkirmTAK is going |
| [Architecture](docs/ARCHITECTURE.md) | how it fits together |

## Building from source

```sh
# needs Rust (stable), the wasm32-unknown-unknown target, wasm-bindgen-cli 0.2.129 and cargo-zigbuild (+ zig)
scripts/build.sh          # tests, web app (WebAssembly), static binaries in dist/ for x86_64 and aarch64
cargo test -p skirmtak -p skirmtak-api   # unit tests (incl. a check that every UI text is translated)
scripts/rooktest.sh        # end-to-end smoke test with real TLS, openssl and curl
cargo run -p skirmtak-ui -- http://127.0.0.1:8080   # the web app natively, for development
```

| | |
|---|---|
| `crates/skirmtak` | the server |
| `crates/skirmtak-api` | types shared by server and web app (config, JSON API) and the translations |
| `crates/skirmtak-ui` | the web app (egui → WebAssembly), embedded in the server |
| `kaarten/` | Dutch airsoft fields (OpenStreetMap) and field kits |
| `deploy/` | systemd unit |

## Licence

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option. Unless you explicitly state
otherwise, any contribution you submit is dual licensed as above, without additional terms.

Third-party data: field boundaries from OpenStreetMap (ODbL); aerial imagery and maps from Kadaster/PDOK are fetched at
runtime. Printed field maps of airsoft fields and the Meshtastic compression dictionaries (GPL-3.0) are not included.

SkirmTAK is an independent implementation of the publicly documented TAK protocols and is not affiliated with or endorsed
by the TAK Product Center. ATAK, iTAK, WinTAK and TAK are names of the TAK Product Center, used here only to describe
compatibility.

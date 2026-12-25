# ZeroTier en Zenoh met SkirmTAK

> Stand: **idee**. Overzicht: <https://roadmap.pewpatrol.nl/#onderzoek>.

In het homelab draaien ZeroTier en Zenoh al samen (o.a. op de CoreMP135 voor P2000, UPS en sensoren). Beide passen
ook op een interessante manier bij SkirmTAK, vooral bij meerdere teamservers, evenementmodus en veldnodes.

## 1. ZeroTier: netwerklaag voor servers en veldnodes

Wat het oplost:

- **Directe verbinding achter 4G/5G (CGNAT):** een veldnode of teamserver op een mobiel netwerk krijgt geen publiek
  IP-adres. In een ZeroTier-netwerk zien thuisserver, evenementserver, teamservers en laptop elkaar toch direct
  (peer-to-peer waar het lukt), zonder poorten open te zetten.
- **Vaste adressen voor beheer en koppelingen:** SSH, MQTT, RTSP-videostreams, SIP-trunk en RTSP/Mumble-bruggen
  tussen servers blijven op dezelfde IP-adressen bereikbaar, of de server nu thuis, bij de organisatie of in het
  bos staat.
- **Evenementmodus zonder publieke cloud:** tijdens een groot spel vormen de evenementserver en de gekoppelde
  teamservers één besloten virtueel LAN.

Eerlijke opmerkingen:

- **SkirmTAK heeft het niet verplicht nodig:** gewone spelers op ATAK/iTAK verbinden via TLS over internet, en de
  bestaande federatie werkt al via één uitgaande WebSocket (`wss://`).
- **Licentie:** ZeroTierOne is gemengd gelicentieerd: `node/`, `osdep/` en `service/` zijn MPL-2.0, maar `nonfree/`
  is "source available" (niet open source). Inbouwen in één statische MIT/Apache-binary is daarom onhandig en
  onnodig; draai ZeroTier gewoon naast SkirmTAK als optionele netwerklaag.
- **Alternatief zonder externe controller:** WireGuard of NetBird/Headscale als volledig open-source alternatief.

## 2. Zenoh: snelle pub/sub- en query-bus

Wat het kan toevoegen naast de bestaande MQTT-broker en WebSocket-federatie:

- **Veldnodes en sensoren zonder gedoe:** een Zenoh-router (`zenohd`, of `zenoh-pico` op een microcontroller)
  vervoert telemetrie, accu-status, weerstation, P2000, RTL-SDR/PMR-activiteit en sensoren op doelen ("vlag om")
  met minder overhead dan HTTP en betere herverbinding dan losse TCP-streams.
- **Laatste stand opvragen (queryables):** een dashboard, wallboard of tweede server vraagt met één query de
  actuele stand op, en luistert daarna live mee.
- **Natuurlijke koppeling met homelab:** op de CoreMP135 draait `zenohd` al. Een simpele brug (via MQTT of
  Flows) kan bijvoorbeeld live PMR-activiteit, batterijspanning of alarmen tussen het veld en Home Assistant
  uitwisselen.

Eerlijke opmerkingen:

- **Licentie:** Eclipse Zenoh is **Apache-2.0 OF EPL-2.0** — past netjes bij MIT OR Apache-2.0 van SkirmTAK.
- **Grootte van de binary:** de volledige `zenoh`-crate is zwaar en vergroot compileertijd en binary flink.
  Beter eerst als **optionele Cargo-feature** (`--features zenoh`) of via de bestaande MQTT/Flows-koppeling
  (EdgeLink/zenohd praten allebei MQTT).
- **Volgorde:** eerst de bestaande WebSocket-federatie uitbouwen voor evenementmodus en kanten. Zenoh komt daarna in
  beeld als optionele brug voor sensoren, veldnodes en homelab-koppelingen.

## Mogelijke eerste proef

1. `zenohd` draait al op de CoreMP135 (met MQTT op `:1883`).
2. Laat SkirmTAK (of een Flow) topics onder `skirmtak/…` over MQTT spiegelen naar `zenohd`.
3. Test een demo-veldnode achter 4G met ZeroTier: beheer, wallboard en MQTT blijven zonder poortforwarding werken.

## Shortlist: `iroh` onderzocht (22-12-2026)

- **Repo / crate:** [`n0-computer/iroh`](https://github.com/n0-computer/iroh) **`v1.7.0`** (Apache-2.0, puur Rust,
  13.405 stars, 6,25M downloads, actief bijgewerkt).
- **Waarom het perfect past bij SkirmTAK:** *"IP addresses break, dial keys instead."* Elke veldserver en teamserver
  krijgt een vaste **cryptografische Node-ID** en verbindt via **QUIC + NAT-traversal** (hole-punching dwars door
  4G/CGNAT), zonder poortforwarding of VPN-configuratie. Lukt direct P2P niet, dan valt het automatisch terug op een
  relay (die je ook zelf kunt draaien op bijv. de VPS).
- **Extra module:** `iroh-gossip` (`0.103.0`, 1,27M downloads) voor lichte pub/sub tussen team- en veldservers zonder
  centrale broker.
- **Eerste bouwstap (optionele Cargo-feature `--features iroh`):**
  1. `skirmtak` maakt een vaste `SecretKey` aan in `<data_dir>/iroh.key`.
  2. Koppel een teamserver aan een evenementserver door alleen de Node-ID (als QR!) te scannen — geen IP's, geen
     poorten, geen certificaatgedoe.
  3. Verstuur CoT / evenementregels / `ingest`-berichten rechtstreeks over één beveiligde QUIC-stream naast de
     bestaande WebSocket-federatie.
- **Eerlijke noot:** `iroh` voegt QUIC/TLS-code toe (waarschijnlijk een paar MB extra aan de binary); daarom starten
  we hem als **optionele Cargo-feature** (`default` of `iroh`), en voor `armv7` eerst testen of hij schoon blijft bouwen.

## Licentievergelijking (kort, om later nog eens te overwegen)

| Techniek | Licentie | Inbouwen in SkirmTAK (MIT OR Apache-2.0)? |
|---|---|---|
| **ZeroTier (`ZeroTierOne` / `libzt`)** | Gemengd: kern **MPL-2.0** (per-bestand copyleft), `nonfree/` is **source-available** (*geen* open source) | **Opletten:** naast SkirmTAK draaien is prima; inbouwen in één MIT/Apache-binary vraagt extra zorg rond `nonfree/`, MPL-2.0 en C++/lwIP |
| **Zenoh (`eclipse-zenoh/zenoh`)** | **Apache-2.0 OF EPL-2.0** (dubbele licentie) | **Helemaal schoon** (kies Apache-2.0); alleen optioneel vanwege compileertijd en binary-grootte |
| **`iroh` (`n0-computer/iroh`)** | **Apache-2.0** (puur Rust) | **Helemaal schoon**; past 1-op-1 bij SkirmTAK (staat als optionele `--features iroh` op branch `sprint8-iroh`) |

*(Technische samenvatting op basis van de openbare licentiebestanden, geen formeel juridisch advies.)*

## Ingebouwde puur-Rust alternatieven (side project / later)

Voorkeur voor **alles in één Rust-binary** zonder C++/`nonfree/`-code:

- **`iroh`** (MIT / Apache-2.0, puur Rust): P2P QUIC-verbindingen dwars door 4G/CGNAT zonder poortforwarding, op basis
  van node-ID's. Ideaal om veld- en teamservers rechtstreeks te koppelen.
- **`boringtun`** (BSD-3, Cloudflare's **WireGuard** in Rust): lichte ingebouwde VPN-tunnel zonder extern programma.
- **`libzt` (ZeroTier in Rust porten):** wél haalbaar op Linux/Pi/CoreMP135 als groot side project, maar op een kale
  ESP32 te zwaar (en je blijft achter ZeroTierOne C++ / `nonfree/` aanlopen). Voor ESP32-props blijft
  *lokale veldrouter/wifi → SkirmTAK MQTT of HTTP-ingest* de beste route.

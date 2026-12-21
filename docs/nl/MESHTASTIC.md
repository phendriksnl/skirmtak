*[English](en/MESHTASTIC.md) · Nederlands*

# Meshtastic (LoRa) koppelen

Met Meshtastic wordt het LoRa-mesh onderdeel van het spel, ook op een veld zonder 4G. Spelers met 5G én LoRa
krijgen alles twee keer aangeboden; skirmtak zorgt dat het er één keer uitkomt.

```
 T1000-E (tracker, geen telefoon) ──┐
 telefoon + node + Meshtastic-app ──┤  LoRa 868 MHz ── node aan de server (USB/TCP) ──┐
   (ATAK via de lokale TAK-server)  │                                                 ├─ skirmtak ── webapp, API
                                    └─ of: elke node/app met MQTT-uplink (4G/5G) ─────┘   │
 ATAK/iTAK over 4G/5G (direct) ───────────────────────────────────────────────────────────┘
```

- [Aansluiten](#aansluiten)
- [Meshtastic-app 2.8 met ATAK](#meshtastic-app-28-met-atak-lokale-tak-server)
- [5G én LoRa](#5g-én-lora)
- [Via MQTT: telefoons als gateway](#via-mqtt-telefoons-als-gateway)
- [Wat er gebeurt](#wat-er-gebeurt)

## Aansluiten

| Node | Verbinding | `source` |
|---|---|---|
| RAK4631 (WisBlock), Seeed T1000-E, Heltec, T-Beam, … | USB-kabel aan de server/laptop/Flipper | `serial:/dev/ttyACM0` (soms `/dev/ttyUSB0`) |
| Node met wifi (ESP32) of ethernet (RAK13800) | netwerk | `tcp://192.168.x.y:4403` |
| `meshtasticd` op Linux (bijv. Flipper One met SX1262, Raspberry Pi met LoRa-HAT) | lokaal | `tcp://127.0.0.1:4403` |
| Geen eigen node: nodes en Meshtastic-apps die via MQTT uplinken | ingebouwde MQTT-broker | `mqtt` (zie [Via MQTT](#via-mqtt-telefoons-als-gateway)) |

Bluetooth wordt niet ondersteund. De T1000-E en RAK4631 hebben geen wifi, dus gebruik daarvoor USB.
Op Linux moet de skirmtak-gebruiker in de groep `dialout` zitten (`usermod -aG dialout skirmtak`).

Webapp → ⚙ Instellingen → **📶 Meshtastic** → *gateway toevoegen*. Na opslaan herstart je de server. Of in `skirmtak.toml`:

```toml
[[meshtastic]]
name = "veld"
source = "serial:/dev/ttyACM0"
channel = 0                 # kanaalindex op de node (0 = primair)
groups = ["*"]              # wie de mesh-spelers ziet / wat naar het mesh gaat
team = "Cyan"               # teamkleur voor trackers zonder ATAK
role = "Team Member"
stale_min = 30              # na 30 min zonder positie van de kaart
chat_to_mesh = true         # chat, omroep en noodmeldingen naar het mesh
chat_as_text = true         # ook als tekst (voor wie alleen de Meshtastic-app heeft)
positions_to_mesh_s = 0     # posities van TAK-spelers naar het mesh, s per speler (0 = uit)
min_gap_ms = 5000           # pauze tussen eigen uitzendingen
hop_limit = 3
tak_formaat = "auto"        # auto | v1 (oude ATAK-plugin) | v2 (Meshtastic-app 2.8) | beide
dubbel_s = 90               # 5G-positie maakt de LoRa-kopie zo lang overbodig
prive_to_mesh = true        # privéchat naar spelers die alleen nog via LoRa bereikbaar zijn
woordenboek_url = "https://raw.githubusercontent.com/meshtastic/TAKPacket-SDK/main/dictionaries"

[meshtastic.names]          # node → callsign en team (Nederlandse kleuren mogen)
"!a1b2c3d4" = "viper, Blauw"
"!0badf00d" = "sniper, Rood"
```

Het tabblad **📶 Mesh** toont per gateway:
- de verbinding en de eigen node;
- per node de naam, callsign, laatst gehoord, SNR, hops, batterij en positie (klik → kaart);
- een tekstvak om een bericht het mesh in te sturen.

## Meshtastic-app 2.8 met ATAK (lokale TAK-server)

Sinds versie 2.8 is de oude ATAK-plugin vervangen door een **TAK-server in de Meshtastic-app zelf**
(`127.0.0.1:8089` op de telefoon). ATAK verbindt daarmee zoals met elke TAK-server, en de app zet alles om naar
**TAKPacketV2** (poort 78) op LoRa: positie, team, rol, GeoChat (ook privé), noodmeldingen en markers.

Op de telefoon:
1. Meshtastic-app ≥ 2.8, gekoppeld aan de node (Bluetooth), node op firmware ≥ 2.8.
2. In de Meshtastic-app de TAK-server aanzetten en het verbindingspakket dat de app aanbiedt in ATAK openen.
   De namen van de menu's verschillen per versie.
3. In ATAK blijft de verbinding met skirmtak gewoon staan. ATAK kan met **meerdere servers tegelijk** verbonden
   zijn: skirmtak (over 4G/5G) én de Meshtastic-app (over LoRa).

skirmtak leest V1 (poort 72, oude plugin) en V2 (poort 78). V2-pakketten zijn meestal gecomprimeerd met zstd en
een woordenboek. Die woordenboeken (GPL-3.0, zo'n 0,5 MB) zitten niet in de binary: skirmtak haalt ze de eerste
keer op van `woordenboek_url` en bewaart ze in `<data>/meshtastic/`. Zonder internet zet je ze daar zelf neer
(`dict_non_aircraft.zstd`, `dict_aircraft.zstd` uit
[TAKPacket-SDK](https://github.com/meshtastic/TAKPacket-SDK/tree/main/dictionaries)). skirmtak stuurt zelf
ongecomprimeerd (vlag `0xFF`); dat kan elke ontvanger lezen.

`tak_formaat = "auto"` stuurt V2 zodra de node firmware ≥ 2.8 heeft of er V2 gehoord is, anders V1.

## 5G én LoRa

Een speler met ATAK verbonden met skirmtak (5G) én met de Meshtastic-app (LoRa) stuurt alles twee keer, en kan
alles twee keer ontvangen. skirmtak maakt daar dit van:

| Situatie | Wat skirmtak doet |
|---|---|
| Positie komt via 5G binnen, even later dezelfde via LoRa | LoRa-kopie overgeslagen zolang de 5G-positie jonger is dan `dubbel_s` (90 s) |
| 5G valt weg (dood gebied, bos) | na `dubbel_s` neemt LoRa het vanzelf over; de speler blijft op de kaart |
| Chat via 5G, dezelfde via LoRa | één keer in de chat: zelfde bericht-uid (V2) of zelfde afzender + tekst (V1, tekst) |
| Chat of noodmelding van zo'n speler | **niet** nog eens door de gateway uitgezonden: zijn eigen telefoon zette hem al op LoRa (scheelt zendtijd) |
| Chat van HQ of van een 5G-only-speler | wel het mesh in (V2 met dezelfde bericht-uid, dus geen dubbele chat in ATAK bij wie beide heeft) |
| Privébericht aan een speler die alleen via LoRa bereikbaar is | als V2-privéchat het mesh in (`prive_to_mesh`); aan spelers die net via 5G gezien zijn niet |
| Hetzelfde LoRa-pakket via meerdere nodes of gateways (USB + MQTT) | één keer verwerkt (afzender + pakket-id) |

In het Mesh-tabblad en in `GET /api/mesh` zie je per node `ook_server` (ook via 5G verbonden) en `tak` (`v1`/`v2`),
en per gateway `dubbel` (dubbel ontvangen, één keer doorgegeven) en `bespaard` (uitzendingen overgeslagen).

## Via MQTT: telefoons als gateway

De MQTT-module van Meshtastic kan de **internetverbinding van de telefoon** gebruiken ("proxy to client"). Elke
speler met de Meshtastic-app en 4G/5G wordt zo een gateway: wat zijn node op LoRa hoort, komt via MQTT bij
skirmtak, en wat skirmtak terugstuurt, zendt zijn node uit (downlink). Zo dekt het team samen het hele veld af,
ook waar de node bij de server niet bij kan.

In skirmtak:

```toml
[mqtt]
listen_tls = "0.0.0.0:8883"
meshtastic_user = "meshtastic"
meshtastic_password = "kies-iets-lang"

[[meshtastic]]
name = "mqtt"
source = "mqtt"
mqtt_root = "msh/EU_868"       # zoals in de node
mqtt_kanaal = "LongFast"       # kanaalnaam (primair kanaal)
psk = "AQ=="                   # kanaalsleutel zoals in de app (AQ== = standaard)
```

Op elke node (Meshtastic-app → instellingen → module MQTT):
- **MQTT aan**; server `tak.example.org:8883`, **TLS aan**, gebruiker `meshtastic` en het wachtwoord;
- **encryptie aan** (pakketten blijven versleuteld met de kanaalsleutel), **JSON uit**;
- root topic `msh/EU_868`;
- **proxy to client** aan (de telefoon brengt het naar internet);
- bij het kanaal: **uplink** en **downlink** aan;
- onder LoRa: **OK to MQTT** aan. Een node uploadt pakketten van *andere* nodes naar een server op internet alleen
  als de afzender dat toestaat. Eigen pakketten gaan altijd.

skirmtak ontsleutelt met de PSK (AES-CTR) en zendt terug als een eigen node (`!5e……`, naam "skirmtak mqtt").
Privéberichten tussen Meshtastic-gebruikers (PKI) blijven onleesbaar; die zijn niet voor de server bedoeld.
Nodes met *Ignore MQTT* aan zenden geen downlink uit.

Je kunt `source = "mqtt"` naast een USB-gateway gebruiken. Wat beide horen, telt één keer.

## Wat er gebeurt

**Van het mesh naar de server:**
- **Positie van een node** (`POSITION_APP`): wordt een speler op de kaart met uid `MESH-!a1b2c3d4` en de callsign
  uit `names` of de Meshtastic-naam. Een T1000-E-kaartje in de broekzak volstaat dus.
- **TAK V2** (`ATAK_PLUGIN_V2`, poort 78, Meshtastic-app 2.8): positie met de echte ATAK-uid, team, rol, koers,
  snelheid en batterij; GeoChat (ook privé, met de originele bericht-uid); noodmeldingen (911, Ring The Bell,
  In Contact, opheffen); markers en spots. Leesbevestigingen worden niet doorgegeven.
- **TAK V1** (`ATAK_PLUGIN`, poort 72, oude ATAK-plugin): de echte ATAK-uid, callsign, teamkleur, rol, koers,
  snelheid en batterij. GeoChat komt in "All Chat Rooms", of privé als hij aan iemand gericht is.
- Van een node die TAK stuurt, wordt de gewone Meshtastic-positie genegeerd, zodat de speler niet dubbel op de
  kaart staat.
- **Tekstbericht** (`TEXT_MESSAGE_APP`): komt als chat in "All Chat Rooms".
- Node-info en telemetrie: naam, hardware en batterij in het Mesh-tabblad.

**Van de server naar het mesh:**
- **Chat** (niet-privé), **omroep/alarm** en **noodmeldingen**: als TAK-chat (V1 en/of V2, zie `tak_formaat`) en,
  met `chat_as_text`, ook als tekst `callsign: bericht`. Wat de afzender zelf al op LoRa zette, gaat er niet nog
  eens uit.
- **Privéchat** naar spelers die alleen via LoRa bereikbaar zijn (`prive_to_mesh`).
- **Posities** van TAK-spelers alleen als `positions_to_mesh_s` > 0. Kies ruim (120 s of meer).
- Wat uit een mesh komt, gaat nooit terug het mesh in. Er ontstaan dus geen lussen, ook niet met meerdere gateways.

## Zendtijd

EU 868 MHz: Meshtastic gebruikt 869,525 MHz (10% duty cycle). Met de standaard *LongFast* duurt een bericht
ongeveer 0,3–1 s. Alle nodes delen die zendtijd. Daarom:
- heeft chat voorrang in de wachtrij;
- vervangt een nieuwe positie van dezelfde speler de oude die nog wacht;
- is de wachtrij maximaal 30 berichten;
- zit er een minimale pauze (`min_gap_ms`) tussen eigen uitzendingen.

Zet posities op de trackers zelf op bijvoorbeeld 60 s (*smart position* aan).

## Blauw en Rood gescheiden

Het mesh-kanaal is gedeeld: wie het kanaal (PSK) heeft, hoort alles. Voor gescheiden teams:
- geef elk team een eigen kanaal en PSK;
- zet per team een gateway met `channel = 1` of `2` en `groups = ["Blauw"]` of `["Rood"]`.

## Getest

- **Geautomatiseerd** (`cargo test`):
  - een nagebootste node via TCP: config-uitwisseling, een tracker met naam en team uit `names`, een ATAK-pluginspeler met rol en batterij, en tekst;
  - chat van de commandopost als TAKPacket + tekst naar de node;
  - geen terugkoppeling;
  - debugtekst van de firmware tussen de frames wordt overgeslagen;
  - TAKPacketV2: de gecomprimeerde voorbeeldpakketten van de TAKPacket-SDK (positie, chat, privéchat,
    noodmelding, opheffen, marker, vliegtuig) worden byte voor byte gelijk aan de referentie
    (`SKIRMTAK_TAKV2_TEST=<map met woordenboeken en golden/>`);
  - 5G + LoRa: dubbele positie, overnemen als 5G wegvalt, chat niet dubbel, geen onnodige uitzending, privé
    naar een LoRa-speler;
  - via MQTT: versleuteld uplinken (twee nodes, één keer verwerkt) en versleutelde downlink met de kanaalhash
    (LongFast + `AQ==` = 8, gelijk aan de firmware).
- **De publieke demo** draait met een nagebootste node (`scripts/demo.py --mesh`).
- **Nog te doen:** op het veld testen met echte nodes (RAK4631, T1000-E), de Meshtastic-app 2.8 met ATAK, en
  MQTT via de telefoon.

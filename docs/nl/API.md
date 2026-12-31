*[English](en/API.md) · Nederlands*

# API, events en koppelingen

skirmtak is één binary, maar staat open voor de rest van je speelgoed: Node-RED, Home Assistant, een
Discord-bot, een zelfgebouwde bom-prop met een ESP32, een scorebord, of een andere server. Er zijn vier ingangen:

| Wat | Waarvoor | Richting |
|---|---|---|
| **REST** (`/api/…`) | iets doen (chat, marker, alarm, ruwe CoT) en dingen opvragen | → skirmtak |
| **SSE** (`/api/events`) | live meelezen in een script of browser, zonder extra software | skirmtak → |
| **Webhooks** (`[[webhooks]]`) | skirmtak belt jouw URL bij elk event | skirmtak → |
| **MQTT** (ingebouwde broker) | beide kanten op; makkelijkst voor Node-RED, Home Assistant, ESP32 en Meshtastic | ↔ |

Alles gebruikt dezelfde [events](#events) en dezelfde rechten: beheerders en API-tokens zien alles; spelers alleen
hun eigen groepen en geen privéberichten van anderen.

- [Inloggen](#inloggen)
- [REST](#rest)
- [Events](#events)
- [SSE](#sse-server-sent-events)
- [Webhooks](#webhooks)
- [MQTT](#mqtt)
- [Zenoh](#zenoh)
- [Node-RED](#node-red)
- [Home Assistant](#home-assistant)
- [Ideeën voor het spel](#ideeën-voor-het-spel)

## Inloggen

Maak een **API-token**: webapp → ⚙ Instellingen → *API-tokens*, of op de server:

```sh
skirmtak token node-red        # toont het token één keer
```

Gebruik het als `Authorization: Bearer <token>`. Waar geen header kan (sommige SSE-clients, een link), werkt
`?token=<token>` ook, maar dan komt het token in logbestanden van proxy's terecht. Een token is beheerder: het mag
alles. Maak dus één token per koppeling, dan kun je er één intrekken zonder de rest te raken.

```sh
export PP=https://tak.example.org  TOKEN=…
curl -H "Authorization: Bearer $TOKEN" $PP/api/status
```

## REST

De belangrijkste routes voor koppelingen (de webapp gebruikt dezelfde API):

| Route | Wat |
|---|---|
| `GET /api/status` | versie, aantal verbindingen, poorten |
| `GET /api/clients` | verbonden telefoons (uid, callsign, team, groepen) |
| `GET /api/euds` | alle bekende telefoons, ook offline, met laatste positie |
| `GET /api/track/{uid}?since=&until=&format=kml` | gelopen route van een speler (JSON, KML of `gpx`) |
| `GET /api/terugkijken/dagen` | dagen met opgeslagen geschiedenis |
| `GET /api/terugkijken?van=&tot=` | alle berichten van een periode (RFC 3339), compact, voor afspelen |
| `GET /api/terugkijken/gpx?van=&tot=` | sporen van alle spelers als GPX (Google Earth, QGIS, Strava) |
| `GET/PUT /api/profielen`, `DELETE /api/profielen/{user}/{uid}` | apparaatprofielen: ATAK-team, -rol, callsign en instellingen per speler/telefoon (`*` = iedereen) |
| `POST /api/profielen/{user}/toepassen` | profiel nu als datapakket naar de verbonden telefoons |
| `GET/POST /api/blokkades`, `DELETE /api/blokkades/{uid}` | telefoon blokkeren op uid: `{"uid":"ANDROID-…","reden":"kwijt"}` |
| `GET /metrics` | Prometheus-metrics (verbindingen, mesh, spraak, MQTT) |
| `POST /api/chat` | chat: `{"to":"all","text":"…"}`, `{"to":"group","group":"Blauw","text":"…"}`, `{"to":"callsign","callsign":"viper","text":"…"}`; optioneel `"sender":"Spelleider"` |
| `POST /api/marker` | marker: `{"to":"all","name":"Vlag A","cot_type":"b-m-p-s-m","lat":52.1,"lon":5.2,"remarks":"…","stale_s":3600}`; geeft `{"uid"}` terug (zelfde `uid` meesturen = verplaatsen) |
| `POST /api/emergency` | omroep/alarm: `{"kind":"Ring The Bell","text":"…","lat":…,"lon":…,"cancel":false}` |
| `POST /api/delete` | iets van de kaart halen: `{"uid":"…"}` |
| `POST /api/cot?group=Blauw` | ruw CoT-XML (body) de bus op; `?callsign=` voor één speler |
| `POST /api/mesh/send` | tekst het LoRa-mesh in: `{"text":"…","gateway":"veld"}` |
| `GET /api/mesh` | Meshtastic-gateways, nodes, SNR, wie ook via 5G verbonden is |
| `GET /api/events`, `/api/events/recent` | events, zie hieronder |
| `GET /api/webhooks`, `POST /api/webhooks/test` | status van de webhooks, test-event sturen |
| `GET /api/mqtt` | MQTT-broker: wie er verbonden is en met welke abonnementen |
| `GET /api/live` (WebSocket) | wat de webapp gebruikt (`Notice`-berichten) |

Daarnaast zijn de **FreeTAKServer-routes** er, zodat bestaande FTS-koppelingen blijven werken:
`/ManageChat/postChatToAll`, `/ManageGeoObject/postGeoObject`, `/ManageEmergency/{post,get,delete}Emergency`,
`/ManagePresence/postPresence`.

Veelgebruikte CoT-types voor markers: `a-h-G` (vijand), `a-f-G` (eigen), `a-n-G` (neutraal), `b-m-p-s-m` (spot),
`b-m-p-w-GOTO` (waypoint), `b-m-p-c` (controlepunt).

## Events

Alles wat over de bus gaat, wordt een JSON-event:

```json
{
  "id": 1797890435848,
  "type": "chat",
  "ts": "2026-12-21T22:00:55.910Z",
  "server": "tak.example.org",
  "uid": "GeoChat.ANDROID-abc.All Chat Rooms.5f2…",
  "cot_type": "b-t-f",
  "chat": "All Chat Rooms",
  "chat_sender": "viper",
  "text": "contact bij de bunker",
  "remarks": "contact bij de bunker",
  "groups": ["Blauw"],
  "private": false,
  "sender": "viper",
  "lat": 0.0, "lon": 0.0,
  "links": ["ANDROID-abc"]
}
```

`id` loopt altijd op, ook na een herstart. Daarmee lees je bij na een onderbreking.

| `type` | Wanneer | Belangrijkste velden |
|---|---|---|
| `position` | positie van een speler (telefoon, Meshtastic-tracker) | `uid`, `callsign`, `team`, `role`, `lat`, `lon`, `course`, `speed`, `stale` |
| `marker` | marker, spot, vijand, waypoint | `uid`, `callsign` (= naam), `cot_type`, `lat`, `lon`, `remarks` |
| `drawing` | tekening, route, cirkel (`u-d-*`, `b-m-r`) | `uid`, `cot_type`, `lat`, `lon` |
| `chat` | GeoChat (ook vanaf LoRa) | `chat` (kamer), `chat_sender`, `text`, `private`, `links[0]` = uid van de afzender |
| `emergency` | 911, Ring The Bell, In Contact, opheffen | `emergency: {"kind","cancel"}`, `callsign`, `lat`, `lon`, `remarks` |
| `delete` | iets is van de kaart gehaald | `links` = verwijderde uid's |
| `connected` | telefoon verbonden | `id`, `addr`, `transport`, `username`, `callsign`, `groups` |
| `disconnected` | telefoon weg | `client_id`, `uid`, `callsign` |
| `pmr` | PMR446-kanaal actief/stil | `channel`, `active`, `ctcss`, `level_db`, `duration_s`, `recording` |
| `pmr_transcript` | Gedeelde Nederlandse transcriptie, privé | `source_id`, `channel`, `time`, `recording`, `duration_s`, `text`, `language`, `submitted_by` |
| `cot` | al het andere | `cot_type`, `uid`, … |
| `test` | `POST /api/webhooks/test` | `by`, `data` |

Pings en leesbevestigingen worden geen event. Privéberichten (`private: true`) ziet alleen wie alles ziet.

## SSE (Server-Sent Events)

```sh
curl -N -H "Authorization: Bearer $TOKEN" "$PP/api/events?types=chat,emergency"
```

```
id: 1797890435848
event: chat
data: {"id":1797890435848,"type":"chat",…}
```

- `types=`: een komma-lijst; `client*` werkt als voorvoegsel. Leeg = alles.
- Na een onderbreking stuurt een SSE-client zelf `Last-Event-ID` mee. Je krijgt dan wat je miste (de laatste 2000
  events blijven bewaard). Met de hand kan het ook: `?since=<id>`.
- Elke 20 s komt er een keep-alive, zodat proxy's de verbinding niet dichtdoen.

In de browser:

```js
const es = new EventSource("/api/events?types=emergency");   // ingelogd in de webapp: cookie gaat mee
es.addEventListener("emergency", e => alert(JSON.parse(e.data).callsign + " heeft hulp nodig"));
```

Liever pollen? `GET /api/events/recent?since=<laatste id>&types=chat&limit=100` geeft een JSON-lijst.

## Webhooks

In `skirmtak.toml` (daarna herstarten):

```toml
[[webhooks]]
name = "node-red"
url = "http://192.0.2.50:1880/skirmtak"
secret = "lang-willekeurig-geheim"        # HMAC-handtekening, aanbevolen
events = ["chat", "emergency", "position"] # leeg = alles
groups = ["*"]                             # alleen events uit deze groepen
position_interval_s = 10                   # posities: hoogstens 1 per speler per 10 s
headers = { Authorization = "Bearer iets" }  # optioneel, extra headers

[[webhooks]]
name = "discord"
url = "https://discord.com/api/webhooks/…"   # zie hieronder: Discord wil een eigen formaat → via Node-RED
events = ["emergency"]
```

Elke POST heeft het event als body (`Content-Type: application/json`) en deze headers:

| Header | Inhoud |
|---|---|
| `X-Skirmtak-Event` | type, bijv. `chat` |
| `X-Skirmtak-Delivery` | event-id |
| `X-Skirmtak-Signature` | `sha256=<hex HMAC-SHA256 van de ruwe body met secret>` (alleen met `secret`) |

Gaat een POST mis (geen verbinding, HTTP ≥ 400), dan probeert skirmtak het na 1, 5 en 25 s opnieuw. Een webhook
houdt de volgorde aan. Loopt de wachtrij (1000 events) vol, dan vallen events weg en telt `dropped` op
(`GET /api/webhooks`). Test met `curl -X POST -H "Authorization: Bearer $TOKEN" $PP/api/webhooks/test -d '{"hallo":1}'`.

Handtekening controleren (Python):

```python
import hmac, hashlib
def echt(body: bytes, header: str, secret: bytes) -> bool:
    return hmac.compare_digest(header, "sha256=" + hmac.new(secret, body, hashlib.sha256).hexdigest())
```

Node.js: `"sha256=" + crypto.createHmac("sha256", secret).update(rawBody).digest("hex")`. Reken altijd over de
**ruwe** body. Node-RED's `http in` geeft je een al ingelezen object; zet daar dus liever een vaste header
(`headers = { X-Sleutel = "…" }`) en controleer die met een switch-node, of gebruik MQTT.

## MQTT

skirmtak heeft een eigen MQTT-broker (3.1.1); een losse Mosquitto is niet nodig. Aanzetten:

```toml
[mqtt]
listen = "0.0.0.0:1883"          # zonder TLS: alleen op het LAN/VPN
listen_tls = "0.0.0.0:8883"      # met TLS (servercertificaat van skirmtak; CA: data/ca/ca.pem)
prefix = "skirmtak"
retain = true                    # posities en markers als retained: nieuwe abonnee ziet meteen de stand
meshtastic_user = "meshtastic"   # voor Meshtastic-nodes, zie MESHTASTIC.md
meshtastic_password = "…"
anonymous = false                # true: zonder inloggen alleen lezen wat openbaar is (posities, geen chat)
```

**Inloggen**: gebruikersnaam + wachtwoord van een skirmtak-account, of een API-token als wachtwoord (de
gebruikersnaam is dan vrij). Beheerders en tokens zien alles en mogen opdrachten geven. Spelers zien alleen hun
eigen groepen en mogen niets sturen. Kijkers zien alles en mogen niets sturen. Met de Meshtastic-login kom je alleen
bij `msh/…`.

### Topics van skirmtak

| Topic | Retained | Inhoud |
|---|---|---|
| `skirmtak/status` | ja | `{"online":true,"server","version","since"}` |
| `skirmtak/position/<uid>` | ja | event `position` |
| `skirmtak/marker/<uid>` | ja | event `marker` |
| `skirmtak/drawing/<uid>` | ja | event `drawing` |
| `skirmtak/chat` | | event `chat` |
| `skirmtak/emergency` | | event `emergency` |
| `skirmtak/delete` | | event `delete` (en de retained `position/marker/drawing` van die uid worden gewist) |
| `skirmtak/client/connected`, `…/disconnected` | | telefoon verbonden/weg |
| `skirmtak/pmr` | | PMR446-activiteit |
| `skirmtak/pmr_transcript` | | Gedeelde transcripties (beheerder/kijker, zonder retain) |
| `skirmtak/cot`, `skirmtak/test` | | overige CoT, test-events |

Tekens als `/`, `+` en `#` in een uid worden `_`. Alleen skirmtak zelf publiceert onder `skirmtak/` (behalve
`cmd/`).

### Opdrachten

Publiceer als beheerder of met een token. Het antwoord komt op `skirmtak/cmd/result` als
`{"cmd","ok","error"?,"uid"?}`.

| Topic | Payload |
|---|---|
| `skirmtak/cmd/chat` | platte tekst (naar iedereen) of `{"text","group"?,"callsign"?,"sender"?}` |
| `skirmtak/cmd/marker` | `{"name","cot_type","lat","lon","remarks"?,"uid"?,"stale_s"?,"group"?}` |
| `skirmtak/cmd/emergency` | `{"kind":"Ring The Bell","text","lat","lon","cancel"?}` |
| `skirmtak/cmd/delete` | uid, of `{"uid"}` |
| `skirmtak/cmd/mesh` | tekst het LoRa-mesh in, of `{"text","gateway"?}` |
| `skirmtak/cmd/cot` | ruw CoT-XML |

```sh
mosquitto_sub -h skirmtak.lan -u x -P $TOKEN -t 'skirmtak/#' -v
mosquitto_pub -h skirmtak.lan -u x -P $TOKEN -t skirmtak/cmd/chat -m 'Nog 5 minuten!'
mosquitto_pub -h skirmtak.lan -u x -P $TOKEN -t skirmtak/cmd/marker \
  -m '{"name":"Vlag A","cot_type":"b-m-p-s-m","lat":52.12,"lon":5.21,"uid":"vlag-a"}'
# met TLS:
mosquitto_sub -h tak.example.org -p 8883 --cafile ca.pem -u x -P $TOKEN -t 'skirmtak/emergency'
```

### Vrije topics

Beheerders en tokens mogen ook onder andere topics publiceren (`huis/…`, `props/bom1/…`); andere beheerders zien die
ook. Zo is skirmtak de broker voor al je spelattributen, zonder dat spelers erbij kunnen.

Beperkingen: QoS 0 naar abonnees (QoS 1/2 van clients wordt geaccepteerd), geen bewaarde sessies, geen MQTT 5.
Node-RED, Home Assistant, Mosquitto, ESP32 (PubSubClient) en Meshtastic gebruiken standaard 3.1.1.

### Koppelen aan een andere broker

Heb je al Mosquitto (bijv. de add-on in Home Assistant), zet dan een bridge in die broker:

```
# /share/mosquitto/skirmtak.conf (HA-add-on: customize.active = true) of /etc/mosquitto/conf.d/
connection skirmtak
address skirmtak.lan:1883
remote_username ha
remote_password <API-token>
bridge_protocol_version mqttv311
topic skirmtak/# in 0
topic skirmtak/cmd/# out 0
```

## Zenoh

Zenoh werkt via de officiële **zenoh-bridge-mqtt**. Die is zelf een MQTT-server die topics één-op-één als
Zenoh-sleutels doorgeeft (`skirmtak/position/<uid>` → `skirmtak/position/<uid>`). Koppelen gaat dus via een bridge:

```
skirmtak (MQTT) ── Mosquitto-bridge of Node-RED ── zenoh-bridge-mqtt ── Zenoh (ROS 2-drone, robots, storage)
```

```sh
zenoh-bridge-mqtt -p 127.0.0.1:1884 -e tcp/zenoh-router:7447
```

Met in Mosquitto twee `connection`-blokken: één naar skirmtak (`topic skirmtak/# in`) en één naar
`127.0.0.1:1884` (`topic skirmtak/# out`). Met Node-RED is het een `mqtt in` (skirmtak) naar een `mqtt out`
(zenoh-bridge). Andersom werkt net zo voor `skirmtak/cmd/#`. Zenoh zit bewust niet in de binary: de crate is
groot en MQTT dekt de meeste toepassingen af.

## Node-RED

Importeer [`docs/node-red/skirmtak-examples.json`](node-red/skirmtak-examples.json) (menu → Import) en
vul bij de MQTT-broker-node de host en het token in. Daarin staan:

1. **Noodmelding → telefoonmelding**: `skirmtak/emergency` → een functie maakt er een leesbare tekst van → debug
   (vervang door Telegram, ntfy, Pushover of Discord).
2. **Zone-alarm (geofence)**: `skirmtak/position/+` → kijkt of een speler een zone (veelhoek) binnenloopt →
   chat naar iedereen: "viper is de basis van Rood binnengedrongen".
3. **Aftellen**: elke minuut een chat "Nog N minuten" tot het einde van de ronde, met een knop om te starten.
4. **Bom-prop**: een ESP32 publiceert `props/bom1/status` (`armed`/`defused`/`boem`) → marker op de kaart, alarm
   en chat.
5. **Chat-logboek**: elk chatbericht in een bestand (CSV) voor de nabespreking.

Stukje uit (2), de zone-controle in een function-node:

```js
// msg.payload = position-event
const zone = [[52.1201,5.2101],[52.1210,5.2101],[52.1210,5.2120],[52.1201,5.2120]]; // lat,lon
const binnen = (p, poly) => { let c = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [yi, xi] = poly[i], [yj, xj] = poly[j];
    if (((yi > p.lat) != (yj > p.lat)) && (p.lon < (xj - xi) * (p.lat - yi) / (yj - yi) + xi)) c = !c;
  } return c; };
const was = flow.get("in_zone") || {};
const nu = binnen(msg.payload, zone);
const uid = msg.payload.uid;
if (nu === !!was[uid]) return null;          // niets veranderd
was[uid] = nu; flow.set("in_zone", was);
if (!nu || msg.payload.team === "Red") return null;
msg.topic = "skirmtak/cmd/chat";
msg.payload = { text: `${msg.payload.callsign} is de basis van Rood binnengedrongen!` };
return msg;
```

## Home Assistant

Met de MQTT-integratie van HA (direct op skirmtak, of via de bridge hierboven):

```yaml
# Noodmelding → lampen rood en een melding op je telefoon
automation:
  - alias: SkirmTAK noodmelding
    trigger:
      - platform: mqtt
        topic: skirmtak/emergency
    condition: "{{ not trigger.payload_json.emergency.cancel }}"
    action:
      - service: notify.mobile_app_telefoon
        data:
          title: "⚠ {{ trigger.payload_json.emergency.kind }}"
          message: "{{ trigger.payload_json.callsign }} — {{ trigger.payload_json.remarks }}"
      - service: light.turn_on
        target: { entity_id: light.veldlampen }
        data: { color_name: red }

# Eén speler als device_tracker (lat/lon uit het retained topic)
mqtt:
  device_tracker:
    - name: viper
      json_attributes_topic: skirmtak/position/ANDROID-1234567890abcdef
      json_attributes_template: >-
        {{ {"latitude": value_json.lat, "longitude": value_json.lon, "gps_accuracy": 10,
            "team": value_json.team} | tojson }}
      source_type: gps
```

## Ideeën voor het spel

Een paar dingen die met events en opdrachten kunnen, zonder skirmtak zelf te veranderen:

- **Domination/vlaggen**: vlag-props (ESP32 + knop of RFID) publiceren wie de vlag heeft → marker van kleur
  verandert (`cmd/marker` met dezelfde `uid`), elke minuut punten, scorebord op een tv via SSE.
- **Respawn-timer**: speler loopt de respawnzone in (geofence) → na 2 min een privéchat "je mag weer".
- **Bom/koffer-prop**: armed → alarm `Ring The Bell` voor het andere team, aftellen via chat, ontmanteld → opheffen.
- **Nabespreking**: alle events in InfluxDB of een CSV (Node-RED) → heatmap en tijdlijn in Grafana. Routes per
  speler als KML via `/api/track/{uid}?format=kml`.
- **Spelleider op afstand**: Telegram-bot → `cmd/chat`/`cmd/emergency`; antwoorden van spelers terug in Telegram.
- **LoRa-trackers en knoppen**: een Meshtastic-node met knop (detectiesensor) → tekst op het mesh → chat-event →
  Node-RED zet een marker "hulp nodig" op de plek van die node.
- **PMR-verkeer**: `pmr`-events loggen; spraak op een kanaal van de tegenpartij → melding "Rood praat op kanaal 3".
- **Trefwoordmelding**: zet delen aan in TinyASR Live, abonneer op `skirmtak/pmr_transcript`
  en lees de JSON. Geef bijvoorbeeld een melding als `channel` gelijk is aan `3` en `text`
  het woord ‘medic’ bevat. Luister de opname terug ter controle.
  Een beheerder stuurt `{"source_id":123,"text":"..."}` naar `POST /api/pmr/transcript`.
  De bron is een afgerond `pmr`-event met opname in de buffer van 2.000 events. De server
  neemt de metadata over en accepteert per bron de eerste niet-lege tekst (maximaal 8192 UTF-8-bytes).
  De tekst komt van de client en is ongecontroleerd.
- **Discord/Teams**: noodmeldingen en eindstand naar het teamkanaal (Discord wil `{"content": "…"}`: zet er een
  function-node tussen).
- **Veiligheid**: geen positie-update van een speler in 10 min tijdens een nachtspel → melding aan de spelleider.
- **Accu**: `GET /api/mesh` elke 5 min (Node-RED `http request`) → tracker onder 20 % → melding aan de spelleider.

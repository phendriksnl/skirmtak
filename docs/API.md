*English · [Nederlands](../API.md)*

# API, events and integrations

skirmtak is a single binary, but it is open to the rest of your toys: Node-RED, Home Assistant, a
Discord bot, a home-built bomb prop with an ESP32, a scoreboard, or another server. There are four entry points:

| What | For | Direction |
|---|---|---|
| **REST** (`/api/…`) | doing things (chat, marker, alert, raw CoT) and querying data | → skirmtak |
| **SSE** (`/api/events`) | following live in a script or browser, without extra software | skirmtak → |
| **Webhooks** (`[[webhooks]]`) | skirmtak calls your URL on every event | skirmtak → |
| **MQTT** (built-in broker) | both ways; easiest for Node-RED, Home Assistant, ESP32 and Meshtastic | ↔ |

Everything uses the same [events](#events) and the same permissions: administrators and API tokens see everything;
players only see their own groups and no private messages of others.

- [Logging in](#logging-in)
- [REST](#rest)
- [Events](#events)
- [SSE](#sse-server-sent-events)
- [Webhooks](#webhooks)
- [MQTT](#mqtt)
- [Zenoh](#zenoh)
- [Node-RED](#node-red)
- [Home Assistant](#home-assistant)
- [Game ideas](#game-ideas)

## Logging in

Create an **API token**: web app → ⚙ Settings → *API tokens*, or on the server:

```sh
skirmtak token node-red        # shows the token once
```

Use it as `Authorization: Bearer <token>`. Where a header isn't possible (some SSE clients, a link),
`?token=<token>` works too, but then the token ends up in proxy log files. A token is an administrator: it may do
anything. So create one token per integration; then you can revoke one without affecting the rest.

```sh
export PP=https://tak.example.org  TOKEN=…
curl -H "Authorization: Bearer $TOKEN" $PP/api/status
```

## REST

The most important routes for integrations (the web app uses the same API):

| Route | What |
|---|---|
| `GET /api/status` | version, number of connections, ports |
| `GET /api/clients` | connected phones (uid, callsign, team, groups) |
| `GET /api/euds` | all known phones, offline ones too, with last position |
| `GET /api/track/{uid}?since=&until=&format=kml` | route walked by a player (JSON, KML or `gpx`) |
| `GET /api/terugkijken/dagen` | days with stored history |
| `GET /api/terugkijken?van=&tot=` | all messages of a period (RFC 3339), compact, for replay |
| `GET /api/terugkijken/gpx?van=&tot=` | tracks of all players as GPX (Google Earth, QGIS, Strava) |
| `GET/PUT /api/profielen`, `DELETE /api/profielen/{user}/{uid}` | device profiles: ATAK team, role, callsign and settings per player/phone (`*` = everyone) |
| `POST /api/profielen/{user}/toepassen` | push the profile now as a data package to the connected phones |
| `GET/POST /api/blokkades`, `DELETE /api/blokkades/{uid}` | block a phone by uid: `{"uid":"ANDROID-…","reden":"kwijt"}` (`reden` = reason, e.g. "lost") |
| `GET /metrics` | Prometheus metrics (connections, mesh, voice, MQTT) |
| `POST /api/chat` | chat: `{"to":"all","text":"…"}`, `{"to":"group","group":"Blauw","text":"…"}`, `{"to":"callsign","callsign":"viper","text":"…"}`; optionally `"sender":"Spelleider"` (game master) |
| `POST /api/marker` | marker: `{"to":"all","name":"Vlag A","cot_type":"b-m-p-s-m","lat":52.1,"lon":5.2,"remarks":"…","stale_s":3600}`; returns `{"uid"}` (send the same `uid` again = move it) |
| `POST /api/emergency` | broadcast/alert: `{"kind":"Ring The Bell","text":"…","lat":…,"lon":…,"cancel":false}` |
| `POST /api/delete` | remove something from the map: `{"uid":"…"}` |
| `POST /api/cot?group=Blauw` | put raw CoT XML (body) on the bus; `?callsign=` for a single player |
| `POST /api/mesh/send` | send text into the LoRa mesh: `{"text":"…","gateway":"veld"}` |
| `GET /api/mesh` | Meshtastic gateways, nodes, SNR, who is also connected via 5G |
| `GET /api/events`, `/api/events/recent` | events, see below |
| `GET /api/webhooks`, `POST /api/webhooks/test` | webhook status, send a test event |
| `GET /api/mqtt` | MQTT broker: who is connected and with which subscriptions |
| `GET /api/live` (WebSocket) | what the web app uses (`Notice` messages) |

The **FreeTAKServer routes** are there as well, so existing FTS integrations keep working:
`/ManageChat/postChatToAll`, `/ManageGeoObject/postGeoObject`, `/ManageEmergency/{post,get,delete}Emergency`,
`/ManagePresence/postPresence`.

Commonly used CoT types for markers: `a-h-G` (hostile), `a-f-G` (friendly), `a-n-G` (neutral), `b-m-p-s-m` (spot),
`b-m-p-w-GOTO` (waypoint), `b-m-p-c` (checkpoint).

## Events

Everything that passes over the bus becomes a JSON event:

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

`id` always increases, even after a restart. You use it to catch up after an interruption.

| `type` | When | Main fields |
|---|---|---|
| `position` | position of a player (phone, Meshtastic tracker) | `uid`, `callsign`, `team`, `role`, `lat`, `lon`, `course`, `speed`, `stale` |
| `marker` | marker, spot, hostile, waypoint | `uid`, `callsign` (= name), `cot_type`, `lat`, `lon`, `remarks` |
| `drawing` | drawing, route, circle (`u-d-*`, `b-m-r`) | `uid`, `cot_type`, `lat`, `lon` |
| `chat` | GeoChat (also from LoRa) | `chat` (room), `chat_sender`, `text`, `private`, `links[0]` = uid of the sender |
| `emergency` | 911, Ring The Bell, In Contact, cancel | `emergency: {"kind","cancel"}`, `callsign`, `lat`, `lon`, `remarks` |
| `delete` | something was removed from the map | `links` = removed uids |
| `connected` | phone connected | `id`, `addr`, `transport`, `username`, `callsign`, `groups` |
| `disconnected` | phone gone | `client_id`, `uid`, `callsign` |
| `pmr` | PMR446 channel active/quiet | `channel`, `active`, `ctcss`, `level_db`, `duration_s`, `recording` |
| `pmr_transcript` | Optional Dutch transcript, private event | `source_id`, `channel`, `time`, `recording`, `duration_s`, `text`, `language`, `submitted_by` |
| `cot` | everything else | `cot_type`, `uid`, … |
| `test` | `POST /api/webhooks/test` | `by`, `data` |

Pings and read receipts do not become events. Private messages (`private: true`) are only visible to those who see
everything.

## SSE (Server-Sent Events)

```sh
curl -N -H "Authorization: Bearer $TOKEN" "$PP/api/events?types=chat,emergency"
```

```
id: 1797890435848
event: chat
data: {"id":1797890435848,"type":"chat",…}
```

- `types=`: a comma-separated list; `client*` works as a prefix. Empty = everything.
- After an interruption an SSE client sends `Last-Event-ID` by itself. You then get what you missed (the last 2000
  events are kept). You can also do it by hand: `?since=<id>`.
- A keep-alive is sent every 20 s, so proxies don't close the connection.

In the browser:

```js
const es = new EventSource("/api/events?types=emergency");   // logged in to the web app: the cookie is sent along
es.addEventListener("emergency", e => alert(JSON.parse(e.data).callsign + " heeft hulp nodig"));
```

Prefer polling? `GET /api/events/recent?since=<last id>&types=chat&limit=100` returns a JSON list.

## Webhooks

In `skirmtak.toml` (restart afterwards):

```toml
[[webhooks]]
name = "node-red"
url = "http://10.10.20.50:1880/skirmtak"
secret = "lang-willekeurig-geheim"        # HMAC signature, recommended
events = ["chat", "emergency", "position"] # empty = everything
groups = ["*"]                             # only events from these groups
position_interval_s = 10                   # positions: at most 1 per player per 10 s
headers = { Authorization = "Bearer iets" }  # optional, extra headers

[[webhooks]]
name = "discord"
url = "https://discord.com/api/webhooks/…"   # see below: Discord wants its own format → via Node-RED
events = ["emergency"]
```

Every POST has the event as body (`Content-Type: application/json`) and these headers:

| Header | Contents |
|---|---|
| `X-Skirmtak-Event` | type, e.g. `chat` |
| `X-Skirmtak-Delivery` | event id |
| `X-Skirmtak-Signature` | `sha256=<hex HMAC-SHA256 of the raw body with secret>` (only with `secret`) |

If a POST fails (no connection, HTTP ≥ 400), skirmtak retries after 1, 5 and 25 s. A webhook
preserves the order. If the queue (1000 events) fills up, events are dropped and `dropped` is incremented
(`GET /api/webhooks`). Test with `curl -X POST -H "Authorization: Bearer $TOKEN" $PP/api/webhooks/test -d '{"hallo":1}'`.

Verifying the signature (Python):

```python
import hmac, hashlib
def echt(body: bytes, header: str, secret: bytes) -> bool:
    return hmac.compare_digest(header, "sha256=" + hmac.new(secret, body, hashlib.sha256).hexdigest())
```

Node.js: `"sha256=" + crypto.createHmac("sha256", secret).update(rawBody).digest("hex")`. Always compute over the
**raw** body. Node-RED's `http in` gives you an already parsed object; so there you'd better set a fixed header
(`headers = { X-Sleutel = "…" }`) and check it with a switch node, or use MQTT.

## MQTT

skirmtak has its own MQTT broker (3.1.1); a separate Mosquitto isn't needed. To enable it:

```toml
[mqtt]
listen = "0.0.0.0:1883"          # without TLS: only on the LAN/VPN
listen_tls = "0.0.0.0:8883"      # with TLS (skirmtak's server certificate; CA: data/ca/ca.pem)
prefix = "skirmtak"
retain = true                    # positions and markers as retained: a new subscriber sees the current state right away
meshtastic_user = "meshtastic"   # for Meshtastic nodes, see MESHTASTIC.md
meshtastic_password = "…"
anonymous = false                # true: without login, read-only access to what is public (positions, no chat)
```

**Logging in**: username + password of a skirmtak account, or an API token as password (the
username is then free to choose). Administrators and tokens see everything and may send commands. Players only see
their own groups and may not send anything. Viewers see everything and may not send anything. The Meshtastic login
only gives access to `msh/…`.

### skirmtak topics

| Topic | Retained | Contents |
|---|---|---|
| `skirmtak/status` | yes | `{"online":true,"server","version","since"}` |
| `skirmtak/position/<uid>` | yes | `position` event |
| `skirmtak/marker/<uid>` | yes | `marker` event |
| `skirmtak/drawing/<uid>` | yes | `drawing` event |
| `skirmtak/chat` | | `chat` event |
| `skirmtak/emergency` | | `emergency` event |
| `skirmtak/delete` | | `delete` event (and the retained `position/marker/drawing` of that uid are cleared) |
| `skirmtak/client/connected`, `…/disconnected` | | phone connected/gone |
| `skirmtak/pmr` | | PMR446 activity |
| `skirmtak/pmr_transcript` | | Shared transcripts (admin/viewer, not retained) |
| `skirmtak/cot`, `skirmtak/test` | | other CoT, test events |

Characters such as `/`, `+` and `#` in a uid become `_`. Only skirmtak itself publishes under `skirmtak/` (except
`cmd/`).

### Commands

Publish as administrator or with a token. The reply arrives on `skirmtak/cmd/result` as
`{"cmd","ok","error"?,"uid"?}`.

| Topic | Payload |
|---|---|
| `skirmtak/cmd/chat` | plain text (to everyone) or `{"text","group"?,"callsign"?,"sender"?}` |
| `skirmtak/cmd/marker` | `{"name","cot_type","lat","lon","remarks"?,"uid"?,"stale_s"?,"group"?}` |
| `skirmtak/cmd/emergency` | `{"kind":"Ring The Bell","text","lat","lon","cancel"?}` |
| `skirmtak/cmd/delete` | uid, or `{"uid"}` |
| `skirmtak/cmd/mesh` | text into the LoRa mesh, or `{"text","gateway"?}` |
| `skirmtak/cmd/cot` | raw CoT XML |

```sh
mosquitto_sub -h skirmtak.lan -u x -P $TOKEN -t 'skirmtak/#' -v
mosquitto_pub -h skirmtak.lan -u x -P $TOKEN -t skirmtak/cmd/chat -m 'Nog 5 minuten!'
mosquitto_pub -h skirmtak.lan -u x -P $TOKEN -t skirmtak/cmd/marker \
  -m '{"name":"Vlag A","cot_type":"b-m-p-s-m","lat":52.12,"lon":5.21,"uid":"vlag-a"}'
# with TLS:
mosquitto_sub -h tak.example.org -p 8883 --cafile ca.pem -u x -P $TOKEN -t 'skirmtak/emergency'
```

### Free topics

Administrators and tokens may also publish under other topics (`huis/…`, `props/bom1/…`); other administrators see
those too. That way skirmtak is the broker for all your game props, without players having access to them.

Limitations: QoS 0 towards subscribers (QoS 1/2 from clients is accepted), no persistent sessions, no MQTT 5.
Node-RED, Home Assistant, Mosquitto, ESP32 (PubSubClient) and Meshtastic use 3.1.1 by default.

### Bridging to another broker

If you already run Mosquitto (e.g. the Home Assistant add-on), set up a bridge in that broker:

```
# /share/mosquitto/skirmtak.conf (HA add-on: customize.active = true) or /etc/mosquitto/conf.d/
connection skirmtak
address skirmtak.lan:1883
remote_username ha
remote_password <API-token>
bridge_protocol_version mqttv311
topic skirmtak/# in 0
topic skirmtak/cmd/# out 0
```

## Zenoh

Zenoh works via the official **zenoh-bridge-mqtt**. That is itself an MQTT server that passes topics one-to-one as
Zenoh keys (`skirmtak/position/<uid>` → `skirmtak/position/<uid>`). So connecting goes via a bridge:

```
skirmtak (MQTT) ── Mosquitto bridge or Node-RED ── zenoh-bridge-mqtt ── Zenoh (ROS 2 drone, robots, storage)
```

```sh
zenoh-bridge-mqtt -p 127.0.0.1:1884 -e tcp/zenoh-router:7447
```

With two `connection` blocks in Mosquitto: one to skirmtak (`topic skirmtak/# in`) and one to
`127.0.0.1:1884` (`topic skirmtak/# out`). With Node-RED it's an `mqtt in` (skirmtak) into an `mqtt out`
(zenoh-bridge). The other direction works the same way for `skirmtak/cmd/#`. Zenoh is deliberately not in the
binary: the crate is large and MQTT covers most use cases.

## Node-RED

Import [`docs/node-red/skirmtak-examples.json`](../node-red/skirmtak-examples.json) (menu → Import) and
fill in the host and token on the MQTT broker node. It contains:

1. **Emergency → phone notification**: `skirmtak/emergency` → a function turns it into readable text → debug
   (replace with Telegram, ntfy, Pushover or Discord).
2. **Zone alert (geofence)**: `skirmtak/position/+` → checks whether a player walks into a zone (polygon) →
   chat to everyone: "viper has broken into Red's base" (the flow's messages are in Dutch).
3. **Countdown**: every minute a chat "N minutes left" until the end of the round, with a button to start.
4. **Bomb prop**: an ESP32 publishes `props/bom1/status` (`armed`/`defused`/`boem`) → marker on the map, alert
   and chat.
5. **Chat log**: every chat message to a file (CSV) for the debrief.

Excerpt from (2), the zone check in a function node:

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
if (nu === !!was[uid]) return null;          // nothing changed
was[uid] = nu; flow.set("in_zone", was);
if (!nu || msg.payload.team === "Red") return null;
msg.topic = "skirmtak/cmd/chat";
msg.payload = { text: `${msg.payload.callsign} is de basis van Rood binnengedrongen!` };
return msg;
```

## Home Assistant

With HA's MQTT integration (directly on skirmtak, or via the bridge above):

```yaml
# Emergency → lights red and a notification on your phone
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

# One player as device_tracker (lat/lon from the retained topic)
mqtt:
  device_tracker:
    - name: viper
      json_attributes_topic: skirmtak/position/ANDROID-1234567890abcdef
      json_attributes_template: >-
        {{ {"latitude": value_json.lat, "longitude": value_json.lon, "gps_accuracy": 10,
            "team": value_json.team} | tojson }}
      source_type: gps
```

## Game ideas

A few things you can do with events and commands, without changing skirmtak itself:

- **Domination/flags**: flag props (ESP32 + button or RFID) publish who holds the flag → the marker changes colour
  (`cmd/marker` with the same `uid`), points every minute, scoreboard on a TV via SSE.
- **Respawn timer**: a player walks into the respawn zone (geofence) → after 2 min a private chat "you're back in".
- **Bomb/case prop**: armed → `Ring The Bell` alert for the other team, countdown via chat, defused → cancel.
- **Debrief**: all events into InfluxDB or a CSV (Node-RED) → heatmap and timeline in Grafana. Routes per
  player as KML via `/api/track/{uid}?format=kml`.
- **Remote game master**: Telegram bot → `cmd/chat`/`cmd/emergency`; players' replies back in Telegram.
- **LoRa trackers and buttons**: a Meshtastic node with a button (detection sensor) → text on the mesh → chat event →
  Node-RED places a "help needed" marker at that node's location.
- **PMR traffic**: log `pmr` events; voice on a channel of the opposing team → notification "Red is talking on channel 3".
- **PMR keyword alert**: enable sharing in TinyASR Live, subscribe to `skirmtak/pmr_transcript`
  and parse the JSON. For example, notify the operator when `channel` equals `3` and
  `text` contains the word `medic` (case insensitive). Verify by replay before acting.
  The admin-only `POST /api/pmr/transcript` accepts `{"source_id":123,"text":"..."}`.
  Use the ID of a completed `pmr` event with a recording in the 2,000-event buffer.
  The server copies its metadata and accepts the first nonempty text (up to 8192 UTF-8 bytes)
  per source. Text is submitted by a client and is unverified.
- **Discord/Teams**: emergencies and final score to the team channel (Discord wants `{"content": "…"}`: put a
  function node in between).
- **Safety**: no position update from a player for 10 min during a night game → notification to the game master.
- **Battery**: `GET /api/mesh` every 5 min (Node-RED `http request`) → tracker below 20 % → notification to the game master.

*English · [Nederlands](../MESHTASTIC.md)*

# Connecting Meshtastic (LoRa)

With Meshtastic the LoRa mesh becomes part of the game, even on a field without 4G. Players with both 5G and LoRa
get everything offered twice; skirmtak makes sure it comes out only once.

```
 T1000-E (tracker, no phone) ───────┐
 phone + node + Meshtastic app ─────┤  LoRa 868 MHz ── node at the server (USB/TCP) ──┐
   (ATAK via the local TAK server)  │                                                 ├─ skirmtak ── web app, API
                                    └─ or: any node/app with MQTT uplink (4G/5G) ─────┘   │
 ATAK/iTAK over 4G/5G (direct) ───────────────────────────────────────────────────────────┘
```

- [Connecting a node](#connecting-a-node)
- [Meshtastic app 2.8 with ATAK](#meshtastic-app-28-with-atak-local-tak-server)
- [5G and LoRa](#5g-and-lora)
- [Via MQTT: phones as gateways](#via-mqtt-phones-as-gateways)
- [What happens](#what-happens)

## Connecting a node

| Node | Connection | `source` |
|---|---|---|
| RAK4631 (WisBlock), Seeed T1000-E, Heltec, T-Beam, … | USB cable to the server/laptop/Flipper | `serial:/dev/ttyACM0` (sometimes `/dev/ttyUSB0`) |
| Node with wifi (ESP32) or ethernet (RAK13800) | network | `tcp://192.168.x.y:4403` |
| `meshtasticd` on Linux (e.g. Flipper One with SX1262, Raspberry Pi with LoRa HAT) | local | `tcp://127.0.0.1:4403` |
| No node of your own: nodes and Meshtastic apps that uplink via MQTT | built-in MQTT broker | `mqtt` (see [Via MQTT](#via-mqtt-phones-as-gateways)) |

Bluetooth is not supported. The T1000-E and RAK4631 have no wifi, so use USB for those.
On Linux the skirmtak user must be in the `dialout` group (`usermod -aG dialout skirmtak`).

Web app → ⚙ Settings → **📶 Meshtastic** → *add gateway*. After saving, restart the server. Or in `skirmtak.toml`:

```toml
[[meshtastic]]
name = "veld"
source = "serial:/dev/ttyACM0"
channel = 0                 # channel index on the node (0 = primary)
groups = ["*"]              # who sees the mesh players / what goes to the mesh
team = "Cyan"               # team colour for trackers without ATAK
role = "Team Member"
stale_min = 30              # removed from the map after 30 min without a position
chat_to_mesh = true         # chat, broadcasts and emergencies to the mesh
chat_as_text = true         # also as plain text (for those who only have the Meshtastic app)
positions_to_mesh_s = 0     # positions of TAK players to the mesh, seconds per player (0 = off)
min_gap_ms = 5000           # pause between our own transmissions
hop_limit = 3
tak_formaat = "auto"        # auto | v1 (old ATAK plugin) | v2 (Meshtastic app 2.8) | beide (both)
dubbel_s = 90               # a 5G position makes the LoRa copy redundant for this long
prive_to_mesh = true        # private chat to players who can only be reached via LoRa
woordenboek_url = "https://raw.githubusercontent.com/meshtastic/TAKPacket-SDK/main/dictionaries"

[meshtastic.names]          # node → callsign and team (Dutch colour names are allowed)
"!a1b2c3d4" = "viper, Blauw"
"!0badf00d" = "sniper, Rood"
```

The **📶 Mesh** tab shows per gateway:
- the connection and its own node;
- per node the name, callsign, last heard, SNR, hops, battery and position (click → map);
- a text box to send a message into the mesh.

## Meshtastic app 2.8 with ATAK (local TAK server)

Since version 2.8 the old ATAK plugin has been replaced by a **TAK server inside the Meshtastic app itself**
(`127.0.0.1:8089` on the phone). ATAK connects to it like to any TAK server, and the app converts everything to
**TAKPacketV2** (port 78) on LoRa: position, team, role, GeoChat (private too), emergencies and markers.

On the phone:
1. Meshtastic app ≥ 2.8, paired with the node (Bluetooth), node on firmware ≥ 2.8.
2. In the Meshtastic app, enable the TAK server and open the connection package the app offers in ATAK.
   The menu names differ per version.
3. In ATAK the connection to skirmtak simply stays in place. ATAK can be connected to **several servers at once**:
   skirmtak (over 4G/5G) and the Meshtastic app (over LoRa).

skirmtak reads V1 (port 72, old plugin) and V2 (port 78). V2 packets are usually compressed with zstd and
a dictionary. Those dictionaries (GPL-3.0, about 0.5 MB) are not included in the binary: skirmtak fetches them the
first time from `woordenboek_url` and stores them in `<data>/meshtastic/`. Without internet you put them there yourself
(`dict_non_aircraft.zstd`, `dict_aircraft.zstd` from
[TAKPacket-SDK](https://github.com/meshtastic/TAKPacket-SDK/tree/main/dictionaries)). skirmtak itself sends
uncompressed (flag `0xFF`); every receiver can read that.

`tak_formaat = "auto"` sends V2 as soon as the node has firmware ≥ 2.8 or V2 has been heard, otherwise V1.

## 5G and LoRa

A player whose ATAK is connected to skirmtak (5G) and to the Meshtastic app (LoRa) sends everything twice, and can
receive everything twice. skirmtak handles that as follows:

| Situation | What skirmtak does |
|---|---|
| A position arrives via 5G, shortly after the same one via LoRa | LoRa copy skipped as long as the 5G position is younger than `dubbel_s` (90 s) |
| 5G drops out (dead zone, forest) | after `dubbel_s` LoRa takes over automatically; the player stays on the map |
| Chat via 5G, the same via LoRa | appears once in the chat: same message uid (V2) or same sender + text (V1, text) |
| Chat or emergency from such a player | **not** retransmitted by the gateway: their own phone already put it on LoRa (saves airtime) |
| Chat from HQ or from a 5G-only player | does go into the mesh (V2 with the same message uid, so no duplicate chat in ATAK for those who have both) |
| Private message to a player who can only be reached via LoRa | into the mesh as a V2 private chat (`prive_to_mesh`); not to players who were just seen via 5G |
| The same LoRa packet via several nodes or gateways (USB + MQTT) | processed once (sender + packet id) |

In the Mesh tab and in `GET /api/mesh` you see per node `ook_server` (also connected via 5G) and `tak` (`v1`/`v2`),
and per gateway `dubbel` (received twice, passed on once) and `bespaard` (transmissions skipped).

## Via MQTT: phones as gateways

Meshtastic's MQTT module can use the **phone's internet connection** ("proxy to client"). That way every
player with the Meshtastic app and 4G/5G becomes a gateway: what their node hears on LoRa reaches skirmtak via MQTT,
and what skirmtak sends back is transmitted by their node (downlink). Together the team covers the whole field,
including where the node at the server can't reach.

In skirmtak:

```toml
[mqtt]
listen_tls = "0.0.0.0:8883"
meshtastic_user = "meshtastic"
meshtastic_password = "kies-iets-lang"

[[meshtastic]]
name = "mqtt"
source = "mqtt"
mqtt_root = "msh/EU_868"       # as configured in the node
mqtt_kanaal = "LongFast"       # channel name (primary channel)
psk = "AQ=="                   # channel key as in the app (AQ== = default)
```

On each node (Meshtastic app → settings → MQTT module):
- **MQTT on**; server `tak.example.org:8883`, **TLS on**, user `meshtastic` and the password;
- **encryption on** (packets stay encrypted with the channel key), **JSON off**;
- root topic `msh/EU_868`;
- **proxy to client** on (the phone carries it to the internet);
- on the channel: **uplink** and **downlink** on;
- under LoRa: **OK to MQTT** on. A node only uploads packets from *other* nodes to a server on the internet
  if the sender allows it. Its own packets always go.

skirmtak decrypts with the PSK (AES-CTR) and transmits back as a node of its own (`!5e……`, name "skirmtak mqtt").
Private messages between Meshtastic users (PKI) remain unreadable; they are not meant for the server.
Nodes with *Ignore MQTT* on do not transmit downlink.

You can use `source = "mqtt"` alongside a USB gateway. What both hear counts once.

## What happens

**From the mesh to the server:**
- **Position of a node** (`POSITION_APP`): becomes a player on the map with uid `MESH-!a1b2c3d4` and the callsign
  from `names` or the Meshtastic name. So a T1000-E card in your trouser pocket is enough.
- **TAK V2** (`ATAK_PLUGIN_V2`, port 78, Meshtastic app 2.8): position with the real ATAK uid, team, role, course,
  speed and battery; GeoChat (private too, with the original message uid); emergencies (911, Ring The Bell,
  In Contact, cancel); markers and spots. Read receipts are not passed on.
- **TAK V1** (`ATAK_PLUGIN`, port 72, old ATAK plugin): the real ATAK uid, callsign, team colour, role, course,
  speed and battery. GeoChat goes to "All Chat Rooms", or private if it is addressed to someone.
- For a node that sends TAK, the regular Meshtastic position is ignored, so the player doesn't appear twice on the
  map.
- **Text message** (`TEXT_MESSAGE_APP`): arrives as chat in "All Chat Rooms".
- Node info and telemetry: name, hardware and battery in the Mesh tab.

**From the server to the mesh:**
- **Chat** (non-private), **broadcast/alert** and **emergencies**: as TAK chat (V1 and/or V2, see `tak_formaat`) and,
  with `chat_as_text`, also as text `callsign: message`. What the sender already put on LoRa themselves is not sent
  out again.
- **Private chat** to players who can only be reached via LoRa (`prive_to_mesh`).
- **Positions** of TAK players only if `positions_to_mesh_s` > 0. Choose generously (120 s or more).
- What comes out of a mesh never goes back into the mesh. So no loops arise, not even with multiple gateways.

## Airtime

EU 868 MHz: Meshtastic uses 869.525 MHz (10% duty cycle). With the default *LongFast* a message takes
about 0.3–1 s. All nodes share that airtime. Therefore:
- chat has priority in the queue;
- a new position of the same player replaces the old one that is still waiting;
- the queue holds at most 30 messages;
- there is a minimum pause (`min_gap_ms`) between our own transmissions.

Set positions on the trackers themselves to e.g. 60 s (*smart position* on).

## Keeping Blue and Red apart

The mesh channel is shared: whoever has the channel (PSK) hears everything. For separated teams:
- give each team its own channel and PSK;
- set up one gateway per team with `channel = 1` or `2` and `groups = ["Blauw"]` or `["Rood"]`.

## Tested

- **Automated** (`cargo test`):
  - a simulated node via TCP: config exchange, a tracker with name and team from `names`, an ATAK plugin player with role and battery, and text;
  - chat from the command post as TAKPacket + text to the node;
  - no feedback loop;
  - firmware debug text between the frames is skipped;
  - TAKPacketV2: the compressed sample packets of the TAKPacket-SDK (position, chat, private chat,
    emergency, cancel, marker, aircraft) come out byte-for-byte identical to the reference
    (`SKIRMTAK_TAKV2_TEST=<directory with dictionaries and golden/>`);
  - 5G + LoRa: duplicate position, takeover when 5G drops out, no duplicate chat, no unnecessary transmission, private
    message to a LoRa player;
  - via MQTT: encrypted uplink (two nodes, processed once) and encrypted downlink with the channel hash
    (LongFast + `AQ==` = 8, identical to the firmware).
- **The public demo** runs with a simulated node (`scripts/demo.py --mesh`).
- **Still to do:** field testing with real nodes (RAK4631, T1000-E), the Meshtastic app 2.8 with ATAK, and
  MQTT via the phone.

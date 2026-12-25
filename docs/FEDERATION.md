*English · [Nederlands](../FEDERATIE.md)*

# Federation: a field server (Flipper One) linked to tak.example.org

The same `skirmtak` binary runs in the field as a **field server**, for example on a Flipper One or Raspberry Pi with
a wifi hotspot, SDR (PMR446), LoRa (Meshtastic) and a 5G modem. The field server works standalone, even without
internet, and links itself to the **central server** (tak.example.org) with a single connection.

```
 phones ───wifi────┐                                   ┌── phones via 4G (ATAK, Mumla)
 SDR / Meshtastic ─┤  field server ══ 5G, wss:// ══▶  tak.example.org ── web app, command post, HQ at home
 drone ──RTMP──────┘  (Flipper One)  one WebSocket     (central)
```

## What goes over the link

| What | Direction | How |
|---|---|---|
| Map and messages (CoT): positions, markers, chat, emergencies | both | each side is a hub client with group `*` for the other; no loops, not even with multiple field servers |
| Latest state | both | on every (re)connection |
| Buffering | field → central | while the connection is down: chat, private messages, deletions, emergencies (`wachtrij`, default 5000); positions are sent along with the latest state |
| Accounts and certificates | central → field | passwords (argon2 hash), certificates, the CA; accounts deleted centrally also disappear in the field |
| Server certificate | central → field | issued by the central CA for the field's `hostname` + `extra_names`: phones paired centrally trust the field server without changing anything |
| Voice (Mumble), including the PMR channels | both | the field's channels appear centrally under **Veld &lt;naam&gt;** (Field &lt;name&gt;); speakers show up as `viper@flipper` and `patrick@tak.example.org` respectively |
| Video | field → central | streams from the field appear centrally as `veld-<naam>/<stream>` and are only fetched when someone is watching (tunnel inside the link) |

LoRa positions (Meshtastic) are ordinary CoT and therefore go along automatically.

## Setup

**Central (tak.example.org):** create an API token for the field server: web app → 🔑 API → new token, name e.g.
`flipper` (or `skirmtak token flipper`). Accepting field servers is on by default (`[federatie] accepteren = true`);
without a valid token nobody can link. Revoke = delete the token.

**Field server (`skirmtak.toml`):**

```toml
hostname = "flipper.local"
extra_names = ["10.42.0.1"]          # hotspot IP: goes into the server certificate from the central CA

[federatie]
upstream = "wss://tak.example.org/api/federatie"
token = "…"                          # API token of the central server
naam = "flipper"
accounts = true                      # take over accounts, certificates and server certificate from central
wachtrij = 5000
```

On the first link the field server receives the server certificate and the CA from the central server and **restarts
itself once** (to reload TLS). After that, centrally paired phones can connect in the field to
`10.42.0.1:8089` (SSL), with their existing certificate. New phones are paired centrally (the CA key stays there).

Status: web app → 📡 Connections → **🔗 Federation** (connected, messages in/out, buffered, last error).

## Building for the Flipper One

```sh
cargo zigbuild --release -p skirmtak --target aarch64-unknown-linux-musl   # or scripts/build.sh
# → target/aarch64-unknown-linux-musl/release/skirmtak (static, with web app)
```

Tested: the aarch64 binary (under qemu) as a field server against a central server: linking, accounts, CoT and chat in
both directions.

## Technical details

- `GET /api/federatie` (WebSocket, `Authorization: Bearer <API-token>`); the first message is `hallo` from the field,
  followed by `welkom`. Text frames are JSON (`{"t":"cot",…}`, `accounts`, `server_cert`, `kanalen`, `streams`,
  `tunnel_open`, `tunnel_dicht`); binary frames are voice (`[1][channel u32][name length][name][Opus]`) and tunnel data
  (`[2][id u32][data]`). Unknown messages are ignored (older and newer versions can coexist).
- Loop-free: incoming CoT is published with `from` = the link, and the hub never sends back to the source.
  Virtual Mumble speakers are not passed on. Duplicates (the same message via two paths) are dropped.
- Connection lost: the field server retries after 2, 4, 8 … 30 s; the central server removes the mirror of that
  field's Mumble channels and video streams.

## iroh (experimental, P2P over QUIC)

The release binaries include [iroh](https://github.com/n0-computer/iroh) (`--features iroh`). It is **off by
default**; when switched on the server gets a fixed node ID (`data/iroh.key`, see `GET /api/iroh` as admin) and can be
reached over QUIC with NAT traversal, falling back to the public n0 relays. So far only the endpoint and gossip start;
the WebSocket federation above remains the way servers exchange data.

```toml
[iroh]
enabled = true
listen = "0.0.0.0:11204"         # UDP, also IPv6 on the same port; empty or port 0 = random port
extern_adres = "192.0.2.10:11204"  # optional: public ip:port behind a port forward
```

Behind a port forward, forward UDP 11204. Without it iroh still works through hole punching or the relays.

*English · [Nederlands](../SPRAAK.md)*

# Voice (built-in Mumble server)

SkirmTAK has its own Mumble server. Players talk to their team over the internet (4G/wifi), and the command post
listens live to the PMR446 walkie-talkies. No separate Murmur installation is needed and there are no separate accounts:
you log in with your SkirmTAK callsign and password.

## Connecting

| Device | App | How |
|---|---|---|
| Android | **Mumla** (F-Droid, Play Store) | Pairing page or web app → 🎧 *Open in Mumla/Mumble*, or by hand |
| iPhone/iPad | **Mumble** (App Store) | Same |
| PC | Mumble 1.4/1.5 | By hand |

- **By hand:** server `tak.example.org`, port `64738`, username = your callsign, password = your SkirmTAK password.
  A pairing code works too, but it expires; so use your own password.
- **The link** is `mumble://<callsign>@tak.example.org:64738/?title=SkirmTAK&version=1.2.0`. You'll find it in the
  web app (🎧 Voice) and on the pairing page.
- **Certificate:** the server uses the SkirmTAK certificate. Mumla and Mumble ask once whether you trust the
  server; choose *Accept*. If a public certificate is configured in `ca.public_cert`/`public_key`, that one is
  used and the question doesn't appear.
- **Settings:** turn on **push-to-talk** (Mumla: Settings → Audio → Push to talk). In the field you can use a
  Bluetooth PTT button or the volume button.

Voice goes over **UDP** when that works (less delay, no TCP head-of-line blocking on a bad 4G link), encrypted
with OCB2-AES128 like every Mumble server. If UDP doesn't get through (a firewall, a strict NAT, a TCP-only port
forward), the app notices by itself and sends voice through the TCP connection instead (tunnelled). So UDP is
optional but better: **open port 64738 for both TCP and UDP** in your firewall or port forward. Mumla's
*TCP only* option keeps working too.

## Channels

```
SkirmTAK
├── General             everyone
├── Command post        administrators and group * only
├── Team Blue           group Blue only (and *)
├── Team Red            group Red only (and *)
└── PMR446              listen only
    ├── PMR 1  (446.00625 MHz)
    ├── …
    └── PMR 16 (446.19375 MHz)
```

Built-in channel names and descriptions follow `language` (`"en"` by default; `"nl"` gives Algemeen, Commandopost …).
Team channels are named after the groups, and channel names you set yourself in `kanalen` are kept as they are.

- **Team channels** are created from the players' groups. A new group automatically gets a channel as soon as
  someone from that group connects. Those not in the group can't enter the channel.
- **PMR channels** only exist when the PMR receiver is on. Each channel contains a bot ("📻 PMR 3") that
  transmits what the SDR receives on that channel. The bot converts it to Opus, 16 kbit/s by default. Players can
  only listen there.
- **Listening in** (Mumble 1.4+/Mumla): stay in your team channel and additionally follow a PMR channel. You then
  hear both. You do that by long-pressing the channel → *Listen*.
- **Viewers** (like `demo` in the demo) can listen in General and the PMR channels, but cannot talk.
- **Text messages** to a channel or person work. Creating or renaming channels in the app isn't possible; the
  server takes care of that.

## Settings

Web app → ⚙ Settings → **🎧 Voice (Mumble)**, or in `skirmtak.toml`:

```toml
[mumble]
enabled = true
listen = "0.0.0.0:64738"   # TCP and UDP on the same port
udp = true                 # voice over UDP when possible; false = TCP tunnel only (as before)
welcome = "Welcome to SkirmTAK."
kanalen = ["Algemeen"]       # fixed channels for everyone ("Algemeen" = built-in, shown as "General" in English)
commandopost = true
groep_kanalen = true
pmr_kanalen = true
pmr_bitrate = 16000
```

A change takes effect after restarting the server.

In the web app the **🎧 Voice** tab shows the channels, who is in them and who is talking (🔊). The tab
is refreshed every 2 seconds. Everyone who is logged in sees this tab, ordinary players too.

## Technical details

- **Protocol:** Mumble 1.4: control via TLS and protobuf; voice in the legacy packet format, either over UDP
  (encrypted, `CryptSetup` with a random key and nonces per session, OCB2-AES128 including Mumble's XEX*
  countermeasure) or as `UDPTunnel` over TLS. The server announces itself as 1.4, so Mumble 1.5 clients use the
  legacy format as well (the 1.5 protobuf UDP format isn't needed). The unencrypted UDP ping for the client's
  server list (users, bandwidth) is answered too.
- **UDP or tunnel:** a client is recognised by its UDP source address (an unknown address is matched by trying
  the keys of sessions without a UDP address, like murmur). Voice to a player goes over UDP while that player
  recently sent a valid UDP packet; once the player sends voice through the tunnel (or Mumla's *TCP only*
  signal), it goes back to the tunnel. With `udp = false` the server sends no `CryptSetup` and everything stays
  on TCP. If the UDP port can't be opened, the server logs a warning and continues TCP-only.
- **Opus:** the server forwards players' voice unchanged, without decoding. Only the PMR audio is
  encoded: 8 kHz mono, 20 ms per packet. For that the server uses `unsafe-libopus`, libopus translated to
  Rust, so no C toolchain is needed for musl/aarch64.
- **Tested:**
  - `cargo test`: login, channel permissions, forwarding and PMR audio (Opus) up to and including decoding at the client.
  - `cargo test`: OCB2-AES128 against Mumble's own test suite (the draft-krovetz-ocb-00 vectors, all lengths,
    XEX* attack, lost/late/replayed packets, tampering), and encrypted UDP voice between two clients with
    fallback to the tunnel, nonce resync and replay rejection.
  - With the real client library pymumble: connecting, the channel tree, receiving PMR audio, two players who
    hear each other in Team Blauw, and logging in with a capital letter.
- **Not yet:** whispering to targets (VoiceTarget), recording, and a talk button in the web app.

## Ports

| | Real server | Demo |
|---|---|---|
| Mumble | `tak.example.org:64738` | `skirmtak-demo.barfu.nl:18738` |

Open 64738 for **TCP and UDP**. The demo's public host forwards the port as raw TCP only to the container, so
there voice falls back to the tunnel.

## Dutch transcripts with TinyASR (experimental)

In the PMR tab, administrators can open **TinyASR · NL** next to a recording.
Use **TinyASR · WAV** for a local file, even with the receiver off.
On HTTPS or localhost, press **Transcribeer in het Nederlands** to start.
The first run downloads about 40 MB of pinned, integrity-checked
[TinyASR](https://github.com/dkaraush/tinyasr) files from GitHub.
GitHub sees the download request. Audio and transcripts stay in the browser
after retrieval from the existing admin-only recording endpoint.
The single-file view does not publish text or use the microphone.
Copy any edits before closing the tab or choosing another file.

To check a build, try a short Dutch WAV (32 MiB maximum), then an 8 kHz
PMR recording. Compare the text with playback, especially callsigns and
numbers. A missing recording or expired session should leave local file
selection available. Unclear speech may produce incorrect words or no text.

### Live log

Enable PMR recording, open **TinyASR · Live** and press **Start live transcriptie**.
Keep the tab open. The browser checks for completed transmissions every 1.5 seconds
between recognition jobs. Each new recording gets an end time, channel, replay
control and transcript. Search the last 50 entries by channel or text. Stop
ends processing; closing the tab clears this local log. The server retains
the original audio according to the PMR recording settings.

Sharing is off by default. Administrators can enable it for new transmissions
to send machine-generated text to [SkirmTAK events](API.md).
Viewers, wildcard subscribers and connected systems may receive and store
shared text. Stopping cannot recall those copies. Only record and share
traffic you have permission to process.

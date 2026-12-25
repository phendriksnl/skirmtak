*English · [Nederlands](../VIDEO.md)*

# Video: drones and cameras live

skirmtak starts [MediaMTX](https://github.com/bluenviron/mediamtx) as a helper program and handles the logins
around it, the **🎥 Video** tab and the links for ATAK. Everything works over TCP, so also via 4G and the public entry point.

| What | How | Port |
|---|---|---|
| Streaming (drone, OBS, Larix) | `rtmp://tak.example.org:1935/<naam>?user=<jij>&pass=<wachtwoord>` | 1935 |
| Streaming (camera, ffmpeg) | `rtsp://<jij>:<wachtwoord>@tak.example.org:8554/<naam>` | 8554 |
| Watching in the web app | 🎥 Video → ▶ watch (WebRTC, via tak.example.org) | 8189 (media) |
| Watching in ATAK / VLC | `rtsp://video:<kijktoken>@tak.example.org:8554/<naam>` (📋 in the tab) | 8554 |

(In the URLs: `<naam>` = stream name, `<jij>` = your username, `<wachtwoord>` = your password, `<kijktoken>` = viewing token.)

- **Streaming** is allowed for every player with their own username and password (not for viewers). Stream names:
  lowercase letters, digits, `-`, `_`, `/` (e.g. `drone`, `live/drone`, `cam-1`). Password containing `@` or `&`:
  write them in the URL as `%40` / `%26`.
- **Watching** is possible with an account or with the team's **viewing token** (included in the links). Administrators
  can create a new viewing token (🔄); old links and ATAK streams then stop working.
- **DJI Fly / DJI RC:** Camera → ⋯ → Live streaming → RTMP → paste the RTMP URL. Tip: 720p, 2–3 Mbit/s.
- **Phone as bodycam:** Larix Broadcaster (Android/iOS) → Connections → + → RTMP URL.
- **ATAK:** Video Player → **+** → paste the RTSP address (see 📋 next to the stream).

## Setup (`skirmtak.toml`)

```toml
[video]
enabled = true
mediamtx = "/run/current-system/sw/bin/mediamtx"   # or just "mediamtx" in the PATH
rtmp = "0.0.0.0:1935"
rtsp = "0.0.0.0:8554"            # TCP only
webrtc_tcp = "0.0.0.0:8189"      # media for the web player (ICE over TCP)
webrtc_udp = "0.0.0.0:8189"      # optional: the same media over UDP (less delay on 4G); empty = off
publiek = "tak.example.org"         # name used in the URLs
ice_hosts = ["192.0.2.10"]       # public IP on which the browser reaches 8189
```

On every start skirmtak writes `data/mediamtx.yml` and restarts MediaMTX if it stops. For every action MediaMTX
asks skirmtak whether it is allowed (`POST /api/video/auth`). The web player (`/video/<naam>/?t=<kijktoken>`) forwards
the WebRTC request (WHEP) via skirmtak; only the media go directly to port 8189: over UDP when `webrtc_udp` is set and UDP gets through, otherwise over TCP
(the browser picks automatically). Behind a port forward, forward 8189 over TCP and, for `webrtc_udp`, also over UDP.

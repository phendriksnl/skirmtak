*[English](en/VIDEO.md) · Nederlands*

# Video: drones en camera's live

skirmtak start [MediaMTX](https://github.com/bluenviron/mediamtx) als hulpprogramma en regelt eromheen de logins,
het tabblad **🎥 Video** en de links voor ATAK. Alles werkt via TCP, dus ook via 4G en de publieke ingang.

| Wat | Hoe | Poort |
|---|---|---|
| Streamen (drone, OBS, Larix) | `rtmp://tak.example.org:1935/<naam>?user=<jij>&pass=<wachtwoord>` | 1935 |
| Streamen (camera, ffmpeg) | `rtsp://<jij>:<wachtwoord>@tak.example.org:8554/<naam>` | 8554 |
| Kijken in de webapp | 🎥 Video → ▶ bekijken (WebRTC, via tak.example.org) | 8189 (media) |
| Kijken in ATAK / VLC | `rtsp://video:<kijktoken>@tak.example.org:8554/<naam>` (📋 in het tabblad) | 8554 |

- **Streamen** mag elke speler met zijn eigen naam en wachtwoord (kijkers niet). Streamnamen: kleine letters,
  cijfers, `-`, `_`, `/` (bijv. `drone`, `live/drone`, `cam-1`). Wachtwoord met `@` of `&`: in de URL als `%40` / `%26`.
- **Kijken** kan met een account of met het **kijktoken** van het team (zit in de links). Beheerders kunnen een nieuw
  kijktoken maken (🔄); oude links en ATAK-streams werken dan niet meer.
- **DJI Fly / DJI RC:** Camera → ⋯ → Live streamen → RTMP → de RTMP-URL plakken. Tip: 720p, 2–3 Mbit/s.
- **Telefoon als bodycam:** Larix Broadcaster (Android/iOS) → Connections → + → RTMP-URL.
- **ATAK:** Video Player → **+** → het RTSP-adres plakken (zie 📋 bij de stream).

## Instellen (`skirmtak.toml`)

```toml
[video]
enabled = true
mediamtx = "/run/current-system/sw/bin/mediamtx"   # of gewoon "mediamtx" in het PATH
rtmp = "0.0.0.0:1935"
rtsp = "0.0.0.0:8554"            # alleen TCP
webrtc_tcp = "0.0.0.0:8189"      # media van de webspeler (ICE over TCP)
webrtc_udp = "0.0.0.0:8189"      # optioneel: dezelfde media over UDP (minder vertraging op 4G); leeg = uit
publiek = "tak.example.org"         # naam in de URL's
ice_hosts = ["192.0.2.10"]       # publiek IP waarop de browser 8189 bereikt
```

skirmtak schrijft bij elke start `data/mediamtx.yml` en start MediaMTX opnieuw als die stopt. MediaMTX vraagt bij
elke actie aan skirmtak of het mag (`POST /api/video/auth`). De webspeler (`/video/<naam>/?t=<kijktoken>`) stuurt de
WebRTC-aanvraag (WHEP) via skirmtak door; alleen de media gaan rechtstreeks naar poort 8189: over UDP als `webrtc_udp` is ingesteld en UDP aankomt, anders over
TCP (de browser kiest zelf). Achter een poortdoorsturing: 8189 over TCP doorsturen en, voor `webrtc_udp`, ook over UDP.

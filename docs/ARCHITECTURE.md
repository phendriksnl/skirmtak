*English · [Nederlands](../ARCHITECTUUR.md)*

# Architecture

```mermaid
flowchart LR
    subgraph tel["Phones"]
        atak["ATAK / iTAK / WinTAK"]
    end
    subgraph pp["skirmtak (one process)"]
        tcp["CoT TCP 8088"]
        tls["CoT TLS 8089<br/>client cert + revocation check"]
        enroll["enrollment 8446<br/>basic auth → sign CSR"]
        marti["Marti 8443<br/>data packages, contacts, groups"]
        hub(("hub<br/>routing by group/dest<br/>latest state per uid"))
        store[("SQLite<br/>users, certs, euds,<br/>CoT history, files")]
        web["web 8080<br/>web app (wasm) + JSON API<br/>+ FTS REST + WebSockets"]
        pmr["PMR446<br/>SDR → 16 channels → FM → squelch"]
        ca["CA (rcgen)"]
    end
    sdr["SDR<br/>(Flipper One / RTL-SDR)"]
    atak <--> tcp & tls
    atak --> enroll --> ca
    atak <--> marti
    tcp & tls <--> hub
    hub --> store
    hub -- notices --> web
    web -- HQ: chat, markers, broadcast --> hub
    sdr -- IQ --> pmr -- audio/activity --> web
```

## Design choices

- **One binary, no external services.** OpenTAKServer connects its processes via RabbitMQ; here that is an
  in-process bus (`hub.rs`), with a bounded queue per client. A client that falls behind is disconnected rather
  than letting the server get stuck.
- **SQLite (embedded via rusqlite/bundled)** in WAL mode. CoT history is written in batches
  by a separate task. More than enough for an airsoft team (dozens of phones).
- **TLS in-process** (rustls + ring, no OpenSSL). This way the server itself sees the client certificate, and
  can check the serial number against the database on every connection. That makes revocation actually work, which
  is missing in OTS because nginx handles it there without a CRL. Ring instead of aws-lc-rs: no C toolchain needed for
  aarch64-musl.
- **ECDSA P-256** for the CA, server and issued keys. CSRs from ATAK (RSA 2048) are simply signed.
- **Groups = visibility.** No groups = `__ANON__` (everyone sees each other). `*` sees everything and is seen by
  everyone (admin/HQ). Directed traffic (`<marti><dest callsign|uid>`) always goes only to the
  recipient, also across group boundaries. It is private, so it is not visible to the command post on the map either.
- **Replay on connect**: the latest non-stale state per uid (no chat, ping or private messages) is sent to new
  connections within the same group. The official TAK Server does this too; OTS doesn't.
- **Web app in Rust/egui → wasm**, types shared with the server (`skirmtak-api`), embedded with rust-embed.
- **Settings** live in `skirmtak.toml`. The web app edits the file (keeping a `.vorig` backup copy). Changes
  take effect after a restart. The server performs that restart itself via `exec`, so it works without systemd.
- **Setup wizard** only works as long as there is no administrator, and only with the one-time code from the log or
  `data/installatiecode`. That way nobody else on the network can claim the server.

## PMR446 chain (`pmr/`)

```
IQ (1.024 MS/s, tuned to 445.85 MHz)
 → mix to band centre 446.1 MHz → FIR 127 taps /4 → 256 kS/s
 → per channel: mixer → FIR 31 /8 → 32 kS/s → FIR 127 /2 → 16 kS/s
 → FM discriminator (±2.5 kHz) → noise squelch (energy > 5 kHz, hysteresis, 300 ms hang time)
 → de-emphasis → 300 Hz high-pass (removes CTCSS) → FIR /2 → 8 kHz PCM
 → live (WebSocket, selectable per channel), WAV per transmission, notification with CTCSS code (Goertzel, 38 tones)
```

The tuning is deliberately 250 kHz off the band centre: the DC spike of cheap SDRs then falls outside the channels.
Tested with a synthetic signal in `pmr::tests`: channel 3 with 1 kHz and CTCSS 88.5 Hz yields exactly one
transmission on channel 3, the other channels stay quiet, the tone comes back out and the CTCSS code (8) is detected.

## Comparison with OpenTAKServer and FreeTAKServer

| Feature | OTS | FTS | SkirmTAK |
|---|---|---|---|
| CoT TCP/TLS | ✔ | ✔ | ✔ |
| Client certificate enrollment (ATAK/iTAK) | ✔ | – | ✔ |
| Certificate revocation | ✗ | – | ✔ |
| Connection package / QR | ✔ / – | ✔ / – | ✔ / ✔ |
| Groups (visibility) | ✔ (RabbitMQ) | – | ✔ |
| Latest state on connect | – | ✔ | ✔ |
| Data packages | ✔ | ✔ | ✔ |
| Data Sync / missions | ✔ | ✔ | empty list (roadmap) |
| Video (MediaMTX) | ✔ | ✔ | roadmap |
| Mumble | ✔ (ICE auth) | – | roadmap |
| Meshtastic | ✔ (MQTT) | – | roadmap (meshtasticd TCP API) |
| Federation | ✔ | ✔ | roadmap (first an "uplink" for field mode) |
| REST API | own | ✔ | own + FTS-compatible |
| Web UI | React | Flask/Node | egui/wasm, embedded |
| Installation | apt + venv + nginx + RabbitMQ + PostgreSQL | pip | a single file |
| PMR446 receiver (SDR) | – | – | ✔ |
| Public viewing with delay | – | – | ✔ |

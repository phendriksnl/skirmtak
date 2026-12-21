*[English](en/ARCHITECTURE.md) · Nederlands*

# Architectuur

```mermaid
flowchart LR
    subgraph tel["Telefoons"]
        atak["ATAK / iTAK / WinTAK"]
    end
    subgraph pp["skirmtak (één proces)"]
        tcp["CoT TCP 8088"]
        tls["CoT TLS 8089<br/>clientcert + intrekcontrole"]
        enroll["inschrijving 8446<br/>basic auth → CSR ondertekenen"]
        marti["Marti 8443<br/>data packages, contacten, groepen"]
        hub(("hub<br/>routering op groep/dest<br/>laatste stand per uid"))
        store[("SQLite<br/>gebruikers, certs, euds,<br/>CoT-geschiedenis, bestanden")]
        web["web 8080<br/>webapp (wasm) + JSON-API<br/>+ FTS-REST + WebSockets"]
        pmr["PMR446<br/>SDR → 16 kanalen → FM → squelch"]
        ca["CA (rcgen)"]
    end
    sdr["SDR<br/>(Flipper One / RTL-SDR)"]
    atak <--> tcp & tls
    atak --> enroll --> ca
    atak <--> marti
    tcp & tls <--> hub
    hub --> store
    hub -- notices --> web
    web -- HQ: chat, markers, omroep --> hub
    sdr -- IQ --> pmr -- audio/activiteit --> web
```

## Keuzes

- **Eén binary, geen externe diensten.** OpenTAKServer verbindt zijn processen via RabbitMQ; hier is dat een
  in-proces bus (`hub.rs`), met per client een begrensde wachtrij. Wie achterloopt wordt verbroken in plaats van
  dat de server vastloopt.
- **SQLite (ingebakken via rusqlite/bundled)** in WAL-modus. CoT-geschiedenis wordt in batches weggeschreven
  door een aparte taak. Voor een airsoftgroep (tientallen telefoons) ruim voldoende.
- **TLS in het proces** (rustls + ring, geen OpenSSL). Daardoor ziet de server zelf het clientcertificaat, en
  kan hij bij elke verbinding het serienummer tegen de database controleren. Zo werkt intrekken echt, wat bij
  OTS ontbreekt omdat nginx dat doet zonder CRL. Ring in plaats van aws-lc-rs: geen C-toolchain nodig voor
  aarch64-musl.
- **ECDSA P-256** voor CA, server en uitgegeven sleutels. CSR's van ATAK (RSA 2048) worden gewoon ondertekend.
- **Groepen = zichtbaarheid.** Geen groepen = `__ANON__` (iedereen ziet elkaar). `*` ziet alles en wordt door
  iedereen gezien (beheer/HQ). Gericht verkeer (`<marti><dest callsign|uid>`) gaat altijd alleen naar de
  ontvanger, ook over groepsgrenzen. Het is privé, dus ook niet zichtbaar voor de commandopost op de kaart.
- **Replay bij verbinden**: de laatste niet-verlopen stand per uid (geen chat, ping of privé) gaat naar nieuwe
  verbindingen binnen dezelfde groep. Dat doet de officiële TAK Server ook, OTS niet.
- **Webapp in Rust/egui → wasm**, gedeelde types met de server (`skirmtak-api`), ingebakken met rust-embed.
- **Instellingen** staan in `skirmtak.toml`. De webapp bewerkt het bestand (met een `.vorig`-kopie). Wijzigingen
  werken na een herstart. Die herstart doet de server zelf via `exec`, dus zonder systemd mogelijk.
- **Installatiewizard** werkt alleen zolang er geen beheerder is, en alleen met de eenmalige code uit het log of
  `data/installatiecode`. Zo kan niemand anders op het netwerk de server opeisen.

## PMR446-keten (`pmr/`)

```
IQ (1,024 MS/s, afgestemd op 445,85 MHz)
 → menger naar bandmidden 446,1 MHz → FIR 127 taps /4 → 256 kS/s
 → per kanaal: menger → FIR 31 /8 → 32 kS/s → FIR 127 /2 → 16 kS/s
 → FM-discriminator (±2,5 kHz) → ruissquelch (energie > 5 kHz, hysterese, 300 ms natijd)
 → de-emfase → hoogdoorlaat 300 Hz (CTCSS eruit) → FIR /2 → 8 kHz PCM
 → live (WebSocket, per kanaal te kiezen), WAV per uitzending, melding met CTCSS-code (Goertzel, 38 tonen)
```

Er is bewust 250 kHz naast het bandmidden afgestemd: de DC-piek van goedkope SDR's valt dan buiten de kanalen.
Getest met een synthetisch signaal in `pmr::tests`: kanaal 3 met 1 kHz en CTCSS 88,5 Hz geeft precies één
uitzending op kanaal 3, de andere kanalen blijven stil, de toon komt terug en de CTCSS-code (8) wordt herkend.

## Vergelijking met OpenTAKServer en FreeTAKServer

| Functie | OTS | FTS | SkirmTAK |
|---|---|---|---|
| CoT TCP/TLS | ✔ | ✔ | ✔ |
| Clientcertificaat-inschrijving (ATAK/iTAK) | ✔ | – | ✔ |
| Certificaat intrekken | ✗ | – | ✔ |
| Verbindingspakket / QR | ✔ / – | ✔ / – | ✔ / ✔ |
| Groepen (zichtbaarheid) | ✔ (RabbitMQ) | – | ✔ |
| Laatste stand bij verbinden | – | ✔ | ✔ |
| Data packages | ✔ | ✔ | ✔ |
| Data Sync / missies | ✔ | ✔ | lege lijst (roadmap) |
| Video (MediaMTX) | ✔ | ✔ | roadmap |
| Mumble | ✔ (ICE-auth) | – | roadmap |
| Meshtastic | ✔ (MQTT) | – | roadmap (meshtasticd TCP-API) |
| Federatie | ✔ | ✔ | roadmap (eerst "uplink" voor veldmodus) |
| REST-API | eigen | ✔ | eigen + FTS-compatibel |
| Web-UI | React | Flask/Node | egui/wasm, ingebakken |
| Installatie | apt + venv + nginx + RabbitMQ + PostgreSQL | pip | één bestand |
| PMR446-ontvanger (SDR) | – | – | ✔ |
| Openbaar meekijken met vertraging | – | – | ✔ |

# Sessielog (SkirmTAK & veldprojecten)

> Kort, chronologisch log zodat meerdere sessies elkaar niet voor de voeten lopen.
> **Geen geheimen, wachtwoorden of persoonsgegevens.** Nieuwste entry bovenaan.

## 25-12-2026
- **Video: WebRTC over UDP** (`[video] webrtc_udp`, standaard uit): MediaMTX krijgt dan ook `webrtcLocalUDPAddress`,
  zodat de webspeler op 4G minder vertraging heeft; de browser valt vanzelf terug op TCP (`webrtc_tcp`). Ook het
  voorbeeld-IP in `VIDEO.md` vervangen door een RFC 5737-adres.
- **iroh in de release-binaries** (`scripts/build.sh` bouwt met `--features iroh`), maar standaard uit: nieuwe
  sectie `[iroh]` met `enabled`, vaste UDP-poort `listen` (11204) en `extern_adres`. Docs in `FEDERATION.md`/`FEDERATIE.md`.
- **Mumble over UDP (branch `mumble-udp`):** native UDP-spraak naast de TCP-tunnel (`[mumble] udp = true`,
  zelfde poort): `CryptSetup` + resync, OCB2-AES128 (`mumble/crypt.rs`, getest met Mumbles eigen
  OCB2-testvectoren en TestCrypt-gevallen), adreskoppeling zoals murmur, serverlijst-ping, automatische
  terugval op de tunnel. Docs `VOICE.md`/`SPRAAK.md`: 64738 TCP én UDP openzetten. Nog niet getest met echte clients.
- **Opgeschoond voor publiek:** interne adressen, hostnamen, containernummers en thuispaden uit de docs gehaald
  (`OVERDRACHT.md`, `LOG.md`, `API.md`, `VOICE.md`/`SPRAAK.md`, …). `skirmtak-lcd` leest zijn adres nu uit
  `SKIRMTAK_LCD_URL` / `SKIRMTAK_LCD_ADRESSEN` (voorbeeldunit `crates/skirmtak-lcd/skirmtak-lcd.service`).

## 23-12-2026
- **Veldlab-project:** portaal, intern projectoverzicht, **Het Veldboek** (PDF, 109 blz.) en de samengevoegde ideeënboom samengebracht in een apart (privé) project. Generator blijft `scripts/idea-tree.py` hier.
- **Veldlab uitgebreid:** GPS-inmeetpakket voor de voorjaarsscan in 3 delen (6 GCP’s + 7 POI’s, GPX/CSV) en 2,5D AHN/PDOK-kaartset + ATAK Data Package (`ballsandarrows-25d-concept.zip`, open data) voor Balls & Arrows Lelystad (660 × 740 m, 50 GeoJSON-objecten).
- **Ideeënboom:** `docs/idea-tree.json` → `docs/IDEA-TREE.md` + `site/roadmap/tree/` (roadmap.skirmtak.com/tree/) via `scripts/idea-tree.py`; sectie *The idea tree* op de roadmap; afspraak `idee/<id>`-branches. meshtolk heeft dezelfde boom (meshtolk.barfu.nl/boom/).
- **Overdracht & Balls & Arrows POC (`d4bb5b3`):** `docs/nl/OVERDRACHT.md` bijgewerkt naar `v0.2.1` / Sprint 37; `docs/nl/BALLS-AND-ARROWS-POC.md` toegevoegd (50 bestaande GeoJSON-objecten, website-overzicht, wintervideo-analyse, POC-plan).
- **Veldlab-portaal:** alle veldscan- en ATAK-bevindingen (Blood Bounds + Balls & Arrows POC) gebundeld op een besloten portaalsubdomein (lokaal beheerd buiten deze publieke repo).
- **Sprint 37 (`d3d6429`, `3a89c71`):** opt-in MeshCore Open TAK-gateway (β, alleen posities, `[[meshcore]]`, `MC.<event>.<group>.<key4>`, `/api/meshcore`, **Mesh & LoRa**-paneel, `scripts/meshcore-e2e.sh`). Op beta ingericht in geïsoleerde testgroep `MCTest`; wacht op echte telefoon + companion-radio’s.
- **Sprint 36 + Mumble-codecfix (`cbe49c1`, `9d8476b`):** live PMR-spraak-toggle per kanaal + expliciete proto2-codecvelden (`beta=0`) voor Mumla. Op beta en productie uitgerold.
- **Branch `idee-3d-veldscan` (`ecd1c59`, `69a1af9`):** ontwerp en voortgang 3D-veldscan met Gaussian splatting (`docs/nl/3D-VELDSCAN.md`).

## Open
- MeshCore beta-proef met echte Android-telefoon + 2 companion-radio’s.
- Drie-serveruitvalproef (90 s), Mission Planning Editor, geo-getagde foto’s, Commandopost `SplitView`.
- Balls & Arrows: 2,5D AHN/PDOK-overlay + referentiepins na toestemming.

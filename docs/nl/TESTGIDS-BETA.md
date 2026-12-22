# Beta-testgids SkirmTAK / PewPatrol

> Welkom bij de beta-test! Deze gids geeft je in 2 minuten het volledige overzicht van wat er draait,
> hoe alles samenhangt en wat je vandaag kunt testen.

## 1. De belangrijkste links (beta)

| Pagina | Waarvoor |
|---|---|
| **`https://beta.pewpatrol.nl/`** | De volledige webcommandopost (inloggen met jouw account). |
| **`https://beta.pewpatrol.nl/todo`** | **Beta TODO & ideeën-bord:** vink af (`open` / `bezig` / `klaar`) of voeg zelf bugs en ideeën toe. |
| **`https://beta.pewpatrol.nl/welkom`** | Onboarding-pagina (gemaakt om in de team-WhatsApp vast te pinnen). |
| **`https://beta.pewpatrol.nl/team`** | Publiek teamoverzicht (toont *alleen* spelers die zelf `publiek` hebben aangevinkt). |
| **`https://beta.pewpatrol.nl/aanvraag`** | Publiek formulier waarmee nieuwe spelers een account kunnen aanvragen. |
| **`https://beta.pewpatrol.nl/publiek`** | Privacy-veilige publieke live stand (alleen aantallen / `<5`, nooit exacte GPS). |
| **`https://beta.pewpatrol.nl/speler/<callsign>`** | Persoonlijke spelerkaart (met Open Graph preview voor WhatsApp & ATAK remarks). |

> **Let op:** `beta.pewpatrol.nl` is de **testomgeving**. De echte teamserver (`app.pewpatrol.nl`) blijft veilig gescheiden.

## 2. Wat je vandaag zeker wilt testen

### Sprint 21 · veldpost met vijf testers

Test met fictieve meldingen. Wissel per tester de volgorde van de
[beta](https://beta.pewpatrol.nl/) en het [klikmodel](https://actiepunten.pewpatrol.nl/veldpost.html).
Noteer alleen schermbreedte, tijd, aantal verkeerde keuzes en eventuele hulp.

1. Vind een actieve oefenmelding en open de locatie. Doel: vier van vijf binnen tien seconden.
2. Leg het verschil uit tussen het aantal verbindingen en het aantal spelerposities.
3. Simuleer in het klikmodel uitval. Is de melding al bevestigd? Alle vijf moeten herkennen dat bevestigen zonder verbinding niet lukt.
4. Controleer in beta of na kort onderbreken van alleen je eigen internetverbinding een waarschuwing verschijnt en de stand vanzelf herstelt.
5. Noteer feedback op het testbord zonder persoonsgegevens of beelden van spelers.

### Overige controles

1. **Rollen & rechten (`server_admin` vs `admin`):**
   - Kijk onder ***Instellingen → Rollen & rechten***. Jij hebt op beta de rol **`server_admin`** (volledige toegang).
   - Controleer of *Spelers* de 6 rollen (`server_admin`, `admin`, `marshal`, `team_lead`, `user`, `kijker`) mooi met badges toont.
2. **Account-aanvraag & goedkeuren:**
   - Open `/aanvraag` op je telefoon, stuur een nep-aanvraag in en keur hem goed of wijs hem af bovenaan ***Spelers***.
3. **Spelerprofiel & eigen avatar uploaden:**
   - Ga naar ***Account → Spelerprofiel & avatar***.
   - Sleep een **PNG-, JPEG- of WebP-foto (max. 1 MB)** op het venster.
   - Vul weergavenaam, rol, replica en bio in, zet desgewenst **`publiek`** aan en bekijk `/team` en `/speler/ian`.
4. **Live Query-Builder & Topologie:**
   - ***Overzicht → Query:*** filter live spelers op team/rol/SOS, spring naar de kaart en kopieer de SurrealQL-query.
   - ***Verbindingen:*** bekijk de live topologiegraaf (hover over nodes!) en de kaart **`Veldserver koppelen`**.
5. **Bestanden, kaartpakketten & `.zip`-viewer:**
   - Klik in ***Bestanden*** op **`👁 Bekijk`** bij een kaartpakket (objecten + `Op kaart openen`) en op een `.zip`-bestand (inhoudslijst).
6. **Spraak (Mumble), Mesh (LoRa) & Team/Agenda:**
   - ***Spraak:*** test de drag-and-drop tussen kanalen en Mute/Deafen/Kick.
   - ***Mesh:*** check de nieuwe node-kaartjes (batterij-, SNR-, `hop`-, `ATAK`- en `5G`-badges).
   - ***Team:*** bekijk de vernieuwde pill-tabs (`Bevestigd`, `Datumprikker`, `Veldenagenda`, `Eigen datum`) en de WhatsApp-deelknop.
7. **API-explorer & ingebouwde Docs:**
   - ***API:*** probeer de zoekbalk en klik op **`▶`** bij veilige `GET`-endpoints (`/api/live/queries`, `/api/rollen`, `/api/spelerprofielen`).
   - ***Docs:*** 13 kennisbankpagina's direct in de app.

## 3. Handige externe links

- **SkirmTAK website & downloads:** [skirmtak.com](https://skirmtak.com) · [roadmap.skirmtak.com](https://roadmap.skirmtak.com)
- **PewPatrol website & roadmap:** [pewpatrol.nl](https://pewpatrol.nl) · [roadmap.pewpatrol.nl](https://roadmap.pewpatrol.nl)
- **Source & releases (GitHub):** [github.com/phendriksnl/skirmtak](https://github.com/phendriksnl/skirmtak)
- **Meshtastic (LoRa):** [meshtastic.org](https://meshtastic.org) (plugin `1.1.42` staat al in de beta-updateserver!)
- **Mumble / Mumla (spraak):** [mumble.info](https://www.mumble.info)
- **Rhai-scripts (uitleg):** [`docs/nl/RHAI.md`](RHAI.md)
- **Kaartpakket met AI:** [`docs/nl/VELDPAKKET-AI.md`](VELDPAKKET-AI.md)
- **NoModem ESP32-S3 notitie:** [`docs/nl/NOMODEM-ESP32.md`](NOMODEM-ESP32.md)

## 4. Bugs of ideeën doorgeven

Zet alles lekker direct op **`https://beta.pewpatrol.nl/todo`** (categorie `bug`, `ui`, `test` of `idee`). Dan zien we alles overzichtelijk bij elkaar en kunnen we gericht doorpakken!

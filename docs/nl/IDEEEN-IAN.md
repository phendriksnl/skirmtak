# Ideeën van Ian

Proeftuin: branch `ian`, testserver https://ian.beta.pewpatrol.nl. Per idee: wat, waarom op het veld, hoe testen, stand.
In de webapp staat rechtsboven en op de kaart een geel label **IAN-BRANCH** (constante `PROEFTUIN` in
`crates/skirmtak-ui/src/app.rs`; zet die op `None` als iets naar `main` gaat).

## Feedback v0.1: kleine toevoegingen en aanpassingen (december 2026)

### Kaartscherm (hoofdscherm van de app)

| # | Idee | Waarom (speldag) | Hoe testen | Stand |
|---|---|---|---|---|
| 1 | LifeState-knoppen op de kaart (ACTIEF, HIT, SPAWN, MEDIC, PAUZE) | Status zetten zonder naar Account te gaan | Kaart → veldbalk linksonder | gebouwd |
| 2 | Browser-GPS aan/uit op de kaart | Zonder ATAK toch live op de kaart; positie elke 10 s | Kaart → schakelaar 🛰 GPS; toont nauwkeurigheid | gebouwd |
| 3 | Snel naar: veld, actief doel, speler, POI of coördinaten | Snel de kaart op de goede plek | Zoekveld in de kaartbalk; Enter = eerste treffer; 🎯 = huidig doel | gebouwd |
| 4 | Speler volgen | — | bestond al (detailvenster → volgen) | was er al |
| 5 | Huidig doel volgen met bloodhound-lijn, springt vanzelf naar het volgende doel | Altijd weten waar het doel is en hoe ver | Start een missie met doelen; 🎯 volg doel. Stippellijn = **rechte lijn** (afstand en richting), geen padzoeker | gebouwd |
| 6 | Markers: positie in chat (ping), ping naar spelers in de buurt of naar iedereen | Snel een plek doorgeven | Rechtsklik op de kaart of 📍 marker / 📍 hier → Naar: mijn team / iedereen / in de buurt (straal) + 📣 ping | gebouwd |
| 7 | Marker-timer: doel (verloopt), vasthouden, start en eind | Doelen die pas later opengaan of maar even gelden | Marker → Timer; label op de kaart toont ⏱ resterende minuten | gebouwd |
| 8 | Routelijnen: aanval, verdediging, escorte (meerdere lijnen) | Flankbewegingen laten zien | ➜ route → punten tikken → soort → versturen. Ook in ATAK (lijn `u-d-f`, rood/blauw/groen) | gebouwd |
| 9 | Teamleider altijd aanwijzen | Iedereen weet waar de TL is | Speler met ATAK-rol *Team Lead* in je team: gouden ring, buiten beeld een pijl aan de rand met afstand | gebouwd |
| 10 | SOS: onder vuur / onderdrukt, geraakt | Team snel waarschuwen | 🔥 Onder vuur, 💥 Geraakt (zet ook HIT); gaat als ATAK-noodmelding + chat naar je groep; ✓ intrekken | gebouwd |
| 11 | Spraak: dempen en stil | Snel stil bij het sluipen | 🎙 dempen / 🔈 stil (werkt als je met Mumla/Mumble verbonden bent) | gebouwd |
| 12 | Beeld-in-beeld van een drone- of camerastream | Dronebeeld naast de kaart | Start een stream; op de kaart opent vanzelf een versleepbaar, schaalbaar videovenster (het venster uit `main`, zie Video → Venster en docs/nl/DRONE.md) | gebouwd |
| — | SOS "verplaatsen" en "vasthouden", kanaal hoger/lager | volgens Ian waarschijnlijk niet nodig | — | niet gedaan |

### Teamagenda

| # | Idee | Hoe testen | Stand |
|---|---|---|---|
| 13 | Slimme datum- en tijdinvoer: `20270101` → 2027-01-01, `1500` → 15:00 (ook `1-1`, `14-2-2027`, `930`, `15.30`) | Team → Eigen datum; voorbeeld "→ vr 1 januari 2027" | gebouwd (+ tests) |
| 14 | Waarschuwing bij afwijkende veiligheidsregels (joule, BB-gewicht), bijv. Combat City max 0,25 g | ⚠ regels bij een skirm of bij Eigen datum; rode badge, ook in WhatsApp-bericht, ATAK-chat bij bevestigen, herinnering en agenda. Regels gelden per veld | gebouwd |
| 15 | iCal (.ics) testen voor de telefoonagenda | ⬇ iCal, 📅 abonneren (webcal) en per skirm 📅 in mijn agenda. Nu volgens RFC 5545: tijdzone Europe/Amsterdam, begin- en eindtijd, DTSTAMP, afgelaste skirms (CANCELLED), herinnering 12 uur vooraf, regels netjes afgebroken | gebouwd (+ test); nog proberen op iPhone en Android |

### Mission Maker

| # | Idee | Hoe testen | Stand |
|---|---|---|---|
| 16 | Tactische info vooraf klaarzetten; missies op tijd of met de hand | Kaart → 🗺 missies (beheerders) → ➕ nieuwe missie | gebouwd |
| 17 | POI-pings op tijd | Stap "POI-ping": verschijnt op tijd + chatbericht met positie | gebouwd |
| 18 | Markers en routes op tijd (alleen op de kaart als het nodig is) | Stappen marker/route met "na x min" en "duur"; spelers zien alleen wat actief is | gebouwd |
| 19 | Verwachte opfor en voorgestelde FOB op tijd | Stappen "verwachte opfor" (vijand-symbool) en "voorgestelde FOB" | gebouwd |

Hoe de Mission Maker werkt:

- Een stap heeft een soort (doel, POI, marker, route, opfor, FOB), een plek (route: twee of meer punten), een tijd
  na de start (of *met de hand*) en een duur (of *tot het einde*). Plek kiezen: 📍 plek kiezen en op de kaart tikken.
- ▶ start: de server zet elke stap op de kaart (web én ATAK) zodra hij aan de beurt is en haalt hem weg als de
  duur om is. Nieuwe stappen worden in de chat aangekondigd. ■ stop haalt alles weg.
- Tijdens de missie: *nu tonen* (stap eerder laten zien), *✓ klaar* (doel afgerond: het volgende doel wordt het
  huidige; spelers met "volg doel" springen mee).
- Groep leeg = iedereen; anders alleen die TAK-groep. Spelers zien nooit het hele plan, alleen wat nu actief is
  (`GET /api/missies/status`).

API (server, `crates/skirmtak/src/missie.rs`): `GET/PUT/DELETE /api/missies[/{id}]`, `POST /api/missies/{id}/start`,
`POST /api/missies/{id}/stap/{stap}`, `GET /api/missies/status`, `POST /api/me/marker`, `POST /api/me/route`,
`POST /api/me/sos`, `POST /api/me/spraak`; team: `GET/POST /api/team/regels`, `GET /api/team/skirms/{id}/ics`.

Bekende beperkingen:

- De bloodhound-lijn is een rechte lijn (afstand en richting), geen route om obstakels heen.
- Een marker met timer naar "spelers in de buurt" gaat naar je eigen team (de planner kent geen wisselende ontvangers).
- Teamleider = ATAK-rol *Team Lead*; met alleen browser-GPS ben je altijd *Team Member*.
- Spraakknoppen werken alleen als je met de ingebouwde Mumble-spraak verbonden bent (Mumla/Mumble, met je eigen naam).

## Losse ideeën

| # | Idee | Waarom (speldag) | Stand |
|---|---|---|---|
| 1 | … | … | idee |

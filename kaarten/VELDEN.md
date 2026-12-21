# Airsoftvelden in Nederland – kaarten, spelvormen en kaartbronnen voor ATAK

Stand: 20 december 2026. Gemaakt voor skirmtak (TAK-server).

Bestanden in deze map:

| Bestand | Inhoud |
|---|---|
| `velden.geojson` | 39 punten (één per locatie) + 8 veldgrenzen (polygonen uit OpenStreetMap) |
| `velden.kml` | dezelfde data voor ATAK/iTAK/WinTAK; mappen per type/status, polygonen apart |
| `kaartbronnen/*.xml` | ATAK-mapsources voor PDOK (BRT, luchtfoto, BGT; WMS voor AHN en Top25raster) |

**Betrouwbaarheid.** Ik heb alleen locaties opgenomen die in minstens één openbare bron staan.
De coördinaten komen van de PDOK Locatieserver (BAG-adrespunt), tenzij `coord_bron` iets anders
zegt. Een adrespunt is meestal de ingang of kantine en dus níét het midden van het speelveld.
Onzekere informatie heb ik als zodanig gemarkeerd. De spelvormen heb ik in eigen woorden
samengevat. Er zijn geen afbeeldingen gedownload; de URL's van veldkaarten staan hieronder,
zodat iemand ze kan bekijken en natekenen.

---

## 1. Overzichtstabel

Legenda type: **O** = outdoor (bos/woodland, urban), **I** = indoor/CQB, **S** = schietbaan/QPS.
Kaart: **ja** = er staat een veldkaart of plattegrond online (URL's in §2).

### Actief (of geen sluiting bekend)

| # | Naam | Plaats | Type | Coördinaten (lat, lon) | Website | Kaart | Spelvormen/missies (kort) |
|---|---|---|---|---|---|---|---|
| 1 | **Balls and Arrows Lelystad** | Lelystad, De Serpeling 210 | O – bos ~15 ha | 52.52984, 5.52861 | ballsandarrows.nl | ja (+ OSM-polygoon) | open skirm, 2 teams, wisselende missies |
| 2 | Balls and Arrows Emmeloord | Bant (Kuinderbos), Schoterpad 9a | O – bos ~10 ha | 52.79423, 5.75869 | ballsandarrows.nl | ja | – |
| 3 | Gladiator Sports (Airsoft Heaven) | Almere, Hugo de Vriesweg 23b | O – bos ~10 ha + western-dorp | 52.41067, 5.27067 | gladiator.nl/open-skirm | ja | missieketen met intel, punten en teamcommandanten |
| 4 | Copperhead Tactical | Assen, De Haar 1 | O – urban (ex-verkeerspark 8 ha) | 52.96924, 6.54023 | copperheadtactical.eu | ja | open/themaskirms |
| 5 | Area 24 | Nijmegen, de Meeuwse Acker 2030 | O – bos/open/gebouwen | 51.83799, 5.79708 | area-24.nl | ja (+ OSM-polygoon, waarschijnlijk) | TDM met vlag-spawns, S&D, TacSim |
| 6 | HitAirsoft | Aarle-Rixtel (zandpad Bakelseweg/Asdonkseweg) | O – bos | 51.51009, 5.68443 | hitairsoft.nl | ja (+ OSM-polygoon) | raket, bom, S&D, domination |
| 7 | ATCX Veldhoven | Veldhoven, Turfweg 9 | O – bos 1,5 ha | 51.38580, 5.38037 | atcx.info | nee | urban, scenario, TDM, objectives, zombie |
| 8 | Airsoft Brothers | Horst, Dijkerheideweg 4 | O – 3 velden (Shipment-replica, CQB, bos) | 51.43830, 6.07969 | airsoftbrothers.nl | ja | missies (geen details) |
| 9 | Adventure Paradise | Sevenum, Midden Peelweg 5 | O – bosvelden | 51.38522, 5.96886 | adventureparadise.eu | ja | skirms, speedsoft pick-up |
| 10 | Blood Bounds Adventures | Lutjebroek, Wijzend 1-7 (veld: bos ~550 m oost) | O – 7.000 m² | 52.69373, 5.20530 | bloodboundsadventures.nl | ja | open skirm, clubavonden |
| 11 | De Basis 010 (Outdoor Delft) | Vlaardingen, Watersportweg 11 | O – 5.000 m², vliegtuigwrak | 51.92203, 4.33770 | – | nee | – |
| 12 | Outdoor Delft | Delft, Rotterdamseweg (t.o. 418) | O – "outdoor CQB" 180×50 m | 51.98184, 4.37895 ⚠ | – | nee | – |
| 13 | Outdoor Brielle | Zwartewaal, Kanaaldijk West 2 | O – bos | 51.87212, 4.23480 ⚠ | – | nee | – |
| 14 | The Facility (3Division) | Apeldoorn, Schorpioenstraat 19 | I – CQB 3.000 m² | 52.23580, 5.98467 | 3division.eu | nee | CQB-speldagen |
| 15 | Let's Airsoft | Leeuwarden, Snekertrekweg 87 | I + O (Favela) | 53.19767, 5.77133 | letspaintball.nl | ja | – |
| 16 | Combat City | Leiderdorp, Kabelbaan 12a | I – CQB/MOUT 2.200 m² | 52.16368, 4.51979 | combatcity.nl | nee | open skirm, speedsoft |
| 17 | Running the Target | Zoeterwoude, Burg. Smeetsweg 8 | I – modulaire CQB-hal | 52.13757, 4.53114 | – | nee | trainingen |
| 18 | Delta Airsoft Events | Waalwijk, Zanddonkweg 5 | I – themahallen >4.000 m² | 51.68059, 5.05456 | deltaairsoft.nl | ja | – |
| 19 | Nationaal Airsoft Centrum (NABV) | Geldermalsen, Tielerweg 9 | I – trainingshal | 51.88152, 5.30274 | nabv.nl | nee | trainingen, CQB-toernooi |
| 20 | Rush Battle Arena | Helenaveen, Oude Peelstraat 95 | I – CQB 3.000 m² | 51.39232, 5.88925 | rushbattlearena.nl | ja | elektronische FPS-modi |
| 21 | Realstrike Arena / NSL SpeedQB | Helenaveen, Oude Peelstraat 95 | I – speedsoft | 51.39232, 5.88925 | – | ja | speedsoft (NSL) |
| 22 | Area 077 | Venlo, Baarlosestraat 325 | I + O, bunker/gangen | 51.35154, 6.11787 | – | nee | open skirm |
| 23 | Unit 13 Outdoor Adventures | Nuth, Thermiekstraat 12 | I – CQB-stad | 50.92400, 5.87952 | unit13.eu | ja | stadsmissies, killhouse |
| 24 | Schietclub Loosduinsche Burgerwacht | Den Haag, De Werf 60 | S – QPS/IAPS | 52.04252, 4.24229 | sclbw.nl | nee | QPS-parcours |
| 25 | SDVV Almelo | Almelo, Robbenhaarsweg 29 | S | 52.37285, 6.71303 | – | nee | airsofttraining |

### Status onzeker, of het veld stopt

| # | Naam | Plaats | Type | Coördinaten | Status | Kaart |
|---|---|---|---|---|---|---|
| 26 | ACS Compound (Airsoft Combat Support / ACA) | Munnekezijl, Willem van der Ploegweg 1 | O – ex-kruitfabriek 15-18 ha, 13 gebouwen | 53.32229, 6.25781 | volgens airsoftmap.nl "komt Munnekezijl tot een einde"; laatste open event 10-01-2027, laatste TacSim 23-01-2027 | ja |
| 27 | Bunker Hill (3Division) | Daarle, Bruineveldweg 7b | O – ex-defensieterrein 14,5 ha, 9 bunkers | 52.41963, 6.53556 | "Operation ENDEX" (28-29 nov 2026) aangekondigd als laatste event op Bunker Hill (airsoft.bio) | nee |
| 28 | Blackout Airsoft | Didam, Vincwijcweg 1a | I – jungle 2.400 m² + CQB + O 3.500 m² | 51.94318, 6.12049 | stopt per 1 jan 2027 (volgens airsoftbazaar.com, die de eigen site citeert) | nee |
| 29 | Realistic Sports & Leisure – Outdoor Assendelft | Assendelft, Kagerweg (voorbij 1) | O + CQB | 52.45360, 4.69248 ⚠ | wel in NABV-lijst, verder niets gevonden | nee |
| 30 | Event Studio's Aalsmeer | Aalsmeer, van Cleeffkade 15 | I | 52.26965, 4.75309 | wel in NABV-lijst | nee |
| 31 | Starworld (Paintball Twente) | Enschede, J.J. van Deinselaan 28 | I | 52.20464, 6.90104 | wel in NABV-lijst | nee |
| 32 | Schietbaan Jaspers | Winterswijk, Jaspersweg 7 | S – QPS | 51.98331, 6.70715 | wel in NABV-lijst | nee |
| 33 | sv Frans Tromp | Hoevelaken, Stoutenburgerlaan 29a | S – QPS | 52.17000, 5.45853 | wel in NABV-lijst | nee |
| 34 | Target Point Assen | Assen, Zeilmakerstraat 26a | S – QPS | 53.01167, 6.57875 | wel in NABV-lijst | nee |
| 35 | Chapter Four Airsoft | Hippolytushoef, Molenveld 5 | I – CQB | 52.90129, 4.95058 | alleen in airsoftdb.nl en een bedrijvengids; status onbekend | nee |

### Gesloten (historisch; alleen ter info in de KML, map "Gesloten")

| # | Naam | Plaats | Coördinaten | Opmerking |
|---|---|---|---|---|
| 36 | Airsoft Warriors (Battle Lake / Forest Outpost) | Oldenzaal, Bornsedijk 105 | 52.30250, 6.89027 | sinds 2024 alleen nog paintball (eigen site) |
| 37 | Airsoft Jungle (Paintball Jungle) | Wormerveer, Wandelweg 12A | 52.48712, 4.79460 | "permanently closed" volgens airsoft.bio (⚠ niet bevestigd door de eigenaar) |
| 38 | Veluwe Airsoft | Hulshorst, Harderwijkerweg 497A | 52.35636, 5.71548 | gesloten; de eigenaar voert een procedure voor een nieuw terrein in Elst (AD, sept. 2026) |
| 39 | Outpost Delta 19 (ACS) | Gasselte, Bosweg 2 | 52.97513, 6.77259 | gesloten sinds dec. 2018 |

⚠ = coördinaat extra onzeker. Zie de notities per veld.

---

## 2. Notities per veld (kaarten, objecten, spelvormen)

Dit zijn mijn eigen samenvattingen. Kijk voor de actuele regels altijd op de site van het veld.

### Balls and Arrows Lelystad (verplichte controle) ✔
- **Coördinaat gecontroleerd.** PDOK geeft voor *De Serpeling 210, 8219PZ Lelystad* het punt
  **52.529839, 5.528613**. Dat komt overeen met de opgegeven 52.52984, 5.52861 (afwijking < 1 m).
  De NABV-kaartmarker ligt ~230 m noordelijker (52.53195, 5.52893). In OSM staat het terrein
  als polygoon `way 945845813` (*Balls & Arrows*, `sport=airsoft`, `leisure=sports_centre`,
  ~11 ha), met zwaartepunt 52.52815, 5.52849. De luchtfototegel (PDOK 8 cm) laat ten zuiden
  van de bedrijfsgebouwen het bosterrein zien.
- Terrein: volgens de eigen site ~15 ha bos (150.000 m²) met huisjes en forten, plus een
  inschietbaan van 30 m met chrono. airsoftdb.nl noemt als objecten een raketsilo, een fuel dump
  en een SAM-site. Dat zijn kandidaten voor ATAK-markers; ze moeten nog op de luchtfoto
  teruggevonden worden.
- Spel: bijna wekelijks een open skirm (za/zo, 10:00–16:00), twee teams en maximaal 210 spelers.
  Volgens de site zijn er "uitdagende en variërende missies, niet alleen team deathmatch".
- Kaart: alleen een kopie op airsoftmap.nl, `https://airsoftmap.nl/fieldmaps/67.webp`
  (originele bron niet vermeld). airsoftdb.nl heeft een sectie "Plattegrond", maar die site was
  in onderhoud.
- Bronnen: https://ballsandarrows.nl/airsoft/informatie, https://ballsandarrows.nl/airsoft/open-skirm,
  https://airsoftmap.nl/locatie/balls-and-arrows-lelystad/, https://www.airsoftdb.nl/airsoft-locaties/balls-and-arrows/

### Balls and Arrows Emmeloord (Kuinderbos)
- Bijna 10 ha oud bos op zandgrond. Volgens de veldkaart liggen er loopgraven, bunkers, een fort,
  een pillbox en een helipad. Het is een samenwerking met B&A Lelystad.
- Kaart: `https://airsoftmap.nl/fieldmaps/15231.jpg`

### Gladiator Sports, Almere
- 14 speelvelden op ~10 ha. Vijf velden vormen samen de arena voor de open skirm ("Airsoft
  Heaven": omgevallen bomen, een vervallen fort, bunkers, greppels). Daarnaast is er "Ghost Town",
  een westerndorp.
- **Missiestructuur (eigen samenvatting):** teamcommandanten krijgen de missie en bespreken die
  met hun team. Een speldag bestaat uit:
  1. een ochtendmissie met een verkenningsdeel, waarin intel wordt verzameld;
  2. lunchgames, waarbij de halve teams om de beurt spelen;
  3. middagmissie 1, die voortbouwt op het resultaat van de ochtend;
  4. middagmissie 2, het eindgevecht.

  Met punten per missie wordt de dagwinnaar bepaald. Portofoons worden aangeraden.
- Posten in het veld (afgeleid uit bestandsnamen van foto's, ⚠ onzeker): bunkerpost, sniperpost
  "Delta", nuclear depot "Echo", medicpost "India", piratenpost "Quebec" en een torenpost.
  Waarschijnlijk zijn de posten genoemd naar het NAVO-alfabet, wat handig is als markernamen in ATAK.
- Kaarten:
  - open-skirmvelden: `https://www.gladiator.nl/userfiles/gladiator.nl/images/Plattegrond%20airsoft%20velden%20open%20skirm.png`
  - hele park: `https://www.gladiator.nl/userfiles/gladiator.nl/images/Gladiator%20Sports%20combat%20par%2015%20velden.png`
  - voorbeeldmissie: `https://www.gladiator.nl/userfiles/gladiator.nl/images/Gladiator-open-airsoft-skirm-missie-1.png`
  - kopie: `https://airsoftmap.nl/fieldmaps/72.webp`
- Bron: https://www.gladiator.nl/open-skirm, https://www.gladiator.nl/plattegrond-park

### Copperhead Tactical, Assen
- Een voormalig verkeerspark van 8 ha met asfaltstraten, huizen, een treinstation, een tankstation,
  een haven en autowrakken. Politie en Defensie trainen er ook. Omdat het terrein een echt
  stratenplan heeft, is het goed in te tekenen vanaf BGT/BRT.
- Kaarten (de site biedt "download en print"):
  - `https://copperheadtactical.eu/wp-content/uploads/IK-dec-2026-achterkant-map.jpeg` (dec. 2026)
  - `https://copperheadtactical.eu/wp-content/uploads/Nieuwe-militaire-kaart-2022.png` ("militaire kaart")
  - kopie: `https://airsoftmap.nl/fieldmaps/65.webp`
- Spelvormen: niet online beschreven (er zijn wel themaskirms, zoals de kerstskirm op 20-12-2026).
- Bron: https://copperheadtactical.eu/het-terrein/

### Area 24, Nijmegen
- 20.250 m² volgens airsoftmap; de eigen site noemt 35.000 m². Bos, open stukken en
  zelfgebouwde dekking.
- **Spelvormen (site "Regels & gamemodes"):**
  - Team Deathmatch, waarbij vier vlaggenmasten te veroveren zijn; elke vlag geeft een nieuw spawnpunt;
  - een variant met kill-telling;
  - Search and Destroy;
  - spelers kunnen eigen gamemodes insturen.

  Er wordt semi-only gespeeld; er zijn ook TacSim-events.
- OSM: de naamloze `way 1197753514` (`leisure=pitch`, `sport=airsoft`, ~1,6 ha) ligt ~450 m ten
  westen van het adrespunt. Volgens de beschrijving in OSM bestaat de pitch uit 2 velden. Dit is
  **waarschijnlijk** Area 24 (⚠). Daarnaast liggen twee paintballpitches
  (`way 1102167791`, `way 1188639959`).
- Kaarten: 3D-veldkaart `https://app.area-24.nl/assets/img/site/v2/veldkaart-3d-1600.webp`
  (ook `-3200.webp`) en kopie `https://airsoftmap.nl/fieldmaps/42677.webp`
- Bron: https://area-24.nl/regels-gamemodes/

### HitAirsoft, Aarle-Rixtel
- "Old school woods" met dicht bos, open stukken, voertuigen en muren. Het veld deelt de locatie
  met Hit Paintball.
- **Spelvormen (eigen site):**
  - *Raket*: een raket veroveren, beschermen of activeren op een vast punt;
  - *Replica-bom*: één team plaatst en verdedigt, het andere team ontmantelt;
  - *Search and Destroy*;
  - *Domination*: meerdere controlepunten.
- OSM-polygoon `way 1552898258` ("Hit Airsoft", ~0,8 ha), zwaartepunt 51.51009, 5.68443. Het
  NABV-adres Asdonkseweg 6 ligt ~2 km westelijker. Daarom heb ik het OSM-punt gebruikt.
- Kaart: `https://airsoftmap.nl/fieldmaps/58558.jpg`

### ATCX, Veldhoven
- 1,5 ha naast Klimrijk Brabant, met forten, uitkijktorens, huisjes, loopgraven en een dorp in het midden.
- **Spelvormen (atcx.info/games):**
  - Urban Warfare, tussen de huisjes;
  - scenario: forten en uitkijktorens veroveren;
  - Team Deathmatch over de loopgraven;
  - objective-missies: pakketten bezorgen of posities verdedigen onder tijdsdruk;
  - Zombie Apocalypse: een fort barricaderen en verdedigen.
- Het "Urban Warfare Scenario" speelt volgens de site soms op een tweede locatie in **Liessel**
  (adres niet gevonden, niet opgenomen).
- Kaart: niet online gevonden.

### ACS Compound, Munnekezijl (ACS/ACA)
- Ex-kruitfabriek van Muiden Chemie (1986–1990), 15–18 ha, 13 bespeelbare gebouwen aan een
  verharde weg, met bos. Twee beschermde roofvogelnesten zijn afgezet en verboden terrein
  (goed om als no-go-zone in ATAK te zetten).
- **Spelvormen:**
  - open events met kortere gametypes en een "beetje denkwerk";
  - een TacSim per kwartaal;
  - het concept "Tactical Operations": single shot voor assault, beperkte munitie, PMR verplicht,
    loadoutregels, props/voertuigen en overnachten, met als doel weekend-milsims met hoofd- en
    bijmissies.
- Kaart: `https://airsoftmap.nl/fieldmaps/900001.jpg` (bron airsoftcombatsupport.nl)
- ⚠ Status: volgens airsoftmap.nl stopt het veld (laatste TacSim 23-01-2027).

### 3Division: Bunker Hill (Daarle) en The Facility (Apeldoorn)
- Bunker Hill: ex-defensieterrein van 14,5 ha met 9 bunkers uit de Koude Oorlog, een
  munitiedepot, heuvels en dicht bos. Er zijn maximaal 180 spelers. Er zijn altijd twee
  base commanders met een hiërarchie, vaak medics en soms nachtmissies (airsoftdb.nl).
- **Storyline-milsim:**
  - eerdere verhaallijn: S.F.R.T./Task Force ARES tegen Black Cobra, met een "Northern Conflict"
    op Bunker Hill en een "Southern Conflict" op The Trench in Landgraaf (status onbekend);
  - nieuwe verhaallijn: de facties **HAVOC GROUP** en **THE MARAUDERS**;
  - events: *Final Stand 7* (26–27 sep 2026), *Operation: Final Stand 8* (24 okt 2026),
    *Operation: ENDEX* (28–29 nov 2026, laatste event op Bunker Hill), *Operation: Genesis*
    (30–31 jan 2027, Fort Barchon in België, buiten NL).
- The Facility: CQB van 3.000 m² in een voormalige koelopslag (koelcellen, gangen); geen
  speedsoft-gameplay. Volgend event: 16–17 januari 2027.
- Kaarten: niet online gevonden.

### Rush Battle Arena en Realstrike Arena, Helenaveen
- Rush: CQB van 3.000 m² in een loods (een ex-mobilisatiecomplex uit de Koude Oorlog).
  Spawns en objectives zijn elektronisch en werken met een NFC-tag per speler.
- **Modi:** Domination, Rush, Conquest, King of the Hill, Headquarters, Coin Collector, Data
  Uplink en (volgens een review) Hostage.
- Realstrike/NSL: speedsoftveld (NSL-competitie).
- Kaarten: `https://airsoftmap.nl/fieldmaps/81.webp` (Rush) en `https://airsoftmap.nl/fieldmaps/85.jpg`
  (Realstrike; bron: `http://www.2dpaintball.com/map/2884/Realstrike-Arena-Helenaveen-SpeedQB`)

### Unit 13, Nuth
- CQB-stad met de themavelden *The City*, *Downtown* en *Lost City*. Op aanvraag is er een
  killhouse-scenario met acteurs.
- Kaart ("Tactical Battlemap"): `https://unit13.eu/wp-content/uploads/2019/10/2019-04-23-Tactische-kaart.jpg`
  en kopie `https://airsoftmap.nl/fieldmaps/39861.webp`

### Overige velden met een kaart online (alleen URL)

| Veld | Kaart-URL |
|---|---|
| Airsoft Brothers | `https://airsoftmap.nl/fieldmaps/48241.jpg` |
| Adventure Paradise | `https://airsoftmap.nl/fieldmaps/43332.jpg` |
| Blood Bounds | `https://airsoftmap.nl/fieldmaps/55035.webp` |
| Let's Airsoft | `https://airsoftmap.nl/fieldmaps/76.jpg` (bron: letspaintball.nl/over-ons/indoor-outdoor/) |
| Delta Airsoft | `https://impro.usercontent.one/appid/oneComWsb/domain/deltaairsoft.nl/media/deltaairsoft.nl/onewebmedia/map.png` en `https://airsoftmap.nl/fieldmaps/52118.png` |

### Nationaal Airsoft Centrum, Geldermalsen
- De NABV-trainingshal: een 60 m-baan, een speedsoftarena (Dutch Speed League) en een Tactical
  Training House.
- *NABV CQB-toernooi #1* op 14-03-2027: Last Man Standing 4 tegen 4, rondes van maximaal
  3 minuten, met een poulefase.
- In OSM staat een node (`2797551209`, `sport=airsoft`).

### Algemeen (NL)
- Spelen mag vanaf 18 jaar, als lid van een erkende vereniging (**NABV** of **ACA**). Een
  introducé mag maximaal 6 keer per jaar meedoen. De NABV-jouleklassen worden veel gebruikt:
  1,2 J assault, 1,7 J DMR (min. 15 m), 2,3 J bolt-action sniper (min. 25 m). In overdekte
  ruimtes geldt geen full-auto.
- Spelvormen die op meerdere velden terugkomen: Team Deathmatch, Domination/controlepunten,
  Search and Destroy, bom plaatsen/ontmantelen, capture-the-flag/vlagspawns, objective/pakket
  bezorgen, zombie-survival, King of the Hill, plus storyline-milsims/TacSims met base
  commanders, medics en PMR-comms.
- Agenda's: https://www.nabv.nl/evenementen/ (alle NABV-events) en https://airsoftmap.nl/events/
  (milsims, toernooien).

---

## 3. OSM-veldgrenzen (in `velden.geojson`/`velden.kml`)

| OSM way | Veld | Tags | Zekerheid |
|---|---|---|---|
| 945845813 | Balls and Arrows Lelystad | sport=airsoft, leisure=sports_centre, naam+adres | zeker |
| 1552898258 | HitAirsoft | leisure=pitch, naam "Hit Airsoft" | zeker |
| 1197753514 | Area 24 (?) | leisure=pitch, sport=airsoft, zonder naam | waarschijnlijk |
| 1102167791, 1188639959 | naast Area 24 | sport=paintball | paintball, geen airsoft |
| 523685492 | De Basis 010 | sport=lasergame;paintball ("Paintball 010") | gedeeld terrein, airsoft niet bevestigd |
| 830826325 | Let's (outdoor) | sport=paintball | waarschijnlijk de Favela |
| 107024439 | Paintball Jungle Wormerveer | sport=paintball | airsoft gesloten |

Licentie: © OpenStreetMap-bijdragers, **ODbL 1.0**. Vermeld deze bron bij hergebruik. Als je de
data aanpast en verspreidt, valt de afgeleide database ook onder ODbL.
De data komt uit de Overpass-query (stand OSM 2026-12-20 05:05Z):
`sport~airsoft`, `name~airsoft` en `name~paintball`+`sport` binnen de bbox van NL, plus
`leisure=pitch|sports_centre` binnen 350 m van elk adrespunt.
Andere resultaten met "airsoft" in de naam waren winkels (Airsoft Base Oss, Airsoft-Legends
Capelle, de ACS-shop) of lagen in België/Duitsland. Die heb ik niet opgenomen.

---

## 4. Kaartbronnen voor ATAK

Elke bron hieronder is op 20-12-2026 getest: ik heb één tegel opgehaald rond B&A Lelystad,
met HTTP 200 en een geldige PNG/JPEG van 256×256. De luchtfoto- en BRT-tegels heb ik ook
visueel gecontroleerd.

| Bron | XYZ-sjabloon (EPSG:3857) | Zoom | Licentie | XML |
|---|---|---|---|---|
| BRT Achtergrondkaart standaard | `https://service.pdok.nl/kadaster/brt-achtergrondkaart/wmts/v2_0/standaard/EPSG:3857/{z}/{x}/{y}.png` | 0–19 | CC BY 4.0, © Kadaster | `pdok-brt-standaard.xml` |
| BRT grijs | `…/brt-achtergrondkaart/wmts/v2_0/grijs/EPSG:3857/{z}/{x}/{y}.png` | 0–19 | CC BY 4.0, © Kadaster | `pdok-brt-grijs.xml` |
| BRT pastel | `…/brt-achtergrondkaart/wmts/v2_0/pastel/EPSG:3857/{z}/{x}/{y}.png` (ook `water`, `labels`) | 0–19 | CC BY 4.0, © Kadaster | `pdok-brt-pastel.xml` |
| Luchtfoto actueel 8 cm (winter, bladloos) | `https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0/Actueel_orthoHR/EPSG:3857/{z}/{x}/{y}.jpeg` | t/m 21 | CC BY 4.0, Beeldmateriaal Nederland | `pdok-luchtfoto-actueel-8cm.xml` |
| Luchtfoto actueel 25 cm (zomer) | `…/luchtfotorgb/wmts/v1_0/Actueel_ortho25/EPSG:3857/{z}/{x}/{y}.jpeg` | t/m 19 zinvol | CC BY 4.0, Beeldmateriaal Nederland | `pdok-luchtfoto-actueel-25cm.xml` |
| BGT standaardvisualisatie | `https://service.pdok.nl/lv/bgt/wmts/v1_0/standaardvisualisatie/EPSG:3857/{z}/{x}/{y}.png` | ±14–21 (matrix t/m 24) | CC0 | `pdok-bgt-standaard.xml` |
| AHN DTM/DSM 0,5 m (hoogte) | alleen WMS: `https://service.pdok.nl/rws/ahn/wms/v1_0?` lagen `dtm_05m`, `dsm_05m` (EPSG:3857 werkt) | – | CC0 | `pdok-ahn-dtm-wms.xml`, `pdok-ahn-dsm-wms.xml` |
| Top25raster | alleen WMS: `https://service.pdok.nl/brt/topraster/wms/v1_0?` laag `top25raster` (ook top50…top1000) | – | CC BY 4.0, © Kadaster | `pdok-top25raster-wms.xml` |
| Top10NL | WMS `https://service.pdok.nl/brt/top10nl/wms/v1_0?` (de WMTS is alleen EPSG:28992) | – | CC0 volgens de capabilities | (niet gemaakt) |

Opmerkingen:
- In de ATAK-XML's staan de placeholders `{$z}/{$x}/{$y}`. Ik heb de XML's geparsed en per
  bestand een ingevulde URL getest.
- Het oude BRT-pad `https://service.pdok.nl/brt/achtergrondkaart/wmts/v2_0/...` werkt ook nog. In de
  XML's staat het pad dat data.overheid.nl als officieel noemt (`/kadaster/brt-achtergrondkaart/`).
- Luchtfoto 8 cm is winteropname (bladloos). Daardoor zie je onder de bomen paden, loopgraven en
  bouwsels: het beste materiaal om bosvelden in te tekenen. Voor de 25 cm-opname (zomer, met blad)
  heb ik de maxZoom in de XML op 19 gezet.
- **AHN en Top25** zijn WMS-bronnen en geen XYZ-tegels. De XML's gebruiken het MOBAC-formaat
  `<customWmsMapSource>`. GetMap in EPSG:3857 (WMS 1.1.1) heb ik tegen PDOK getest, maar de
  **import in ATAK zelf niet**. Werkt dat niet, gebruik dan in ATAK *Map Manager → WMS toevoegen*
  met de capabilities-URL, of maak offline tegels met MOBAC of QGIS.
- PDOK heeft geen gebruikslimiet voor redelijk gebruik. Voor offline tegels (bijv. MOBAC, of
  QGIS → MBTiles → ATAK) is het verstandig alleen de bbox van een veld te downloaden.
  Bijvoorbeeld B&A Lelystad z14–21 ≈ een paar duizend tegels.
- Naamsvermelding in ATAK-packages: "Kaartgegevens © Kadaster / PDOK (CC BY 4.0); Luchtfoto
  © Beeldmateriaal Nederland (CC BY 4.0); © OpenStreetMap-bijdragers (ODbL)".

---

## 5. Volgende stappen (meest kansrijk om in te tekenen)

1. **Balls and Arrows Lelystad.** Het veld dat zeker in de set moest, en de grootste vaste
   outdoorlocatie. Er is al een OSM-polygoon, een veldkaart (airsoftmap 67.webp) en goede
   8 cm-winterluchtfoto. Stappen: objecten (raketsilo, fuel dump, SAM-site, forten, inschietbaan,
   safezone/parkeren) intekenen in QGIS of ATAK. Exporteer als KML of ATAK data package met de
   luchtfoto als offline MBTiles.
2. **Copperhead Tactical (Assen).** Een printbare veldkaart (dec. 2026) en een echt stratenplan.
   De BGT levert gebouwen en wegen al nauwkeurig, dus straatnamen en objecten van de veldkaart
   kunnen daar direct op worden overgenomen.
3. **Gladiator Sports (Almere).** Plattegrond van de open-skirmvelden plus een expliciete
   missiestructuur met posten (Delta/Echo/India/Quebec). Dat is ideaal om missies als ATAK-markers
   en -routes uit te werken.
4. **HitAirsoft en Area 24.** Er zijn OSM-polygonen en veldkaarten, en hun spelvormen
   (raket/bom/S&D/domination, TDM met 4 vlagspawns) laten zich goed vertalen naar ATAK-objectives.
   Bij Area 24 moet eerst bevestigd worden dat OSM-way 1197753514 echt het veld is.
5. **Balls and Arrows Emmeloord en Airsoft Brothers.** Veldkaarten via airsoftmap.nl.
6. ACS Compound en Bunker Hill alleen intekenen als het team daar nog speelt, want beide stoppen
   of zijn mogelijk al gestopt.
7. Indoorvelden (Rush, Unit 13, Delta, Let's) hebben plattegronden, maar binnen helpt GPS weinig.
   Deze zijn hooguit nuttig als statische plattegrond-overlay of als briefingplaatje in een data
   package.

Praktisch: vraag het veld om toestemming voordat je hun veldkaart (auteursrecht) natekent en
deelt. Verbeteringen van veldgrenzen kunnen ook terug naar OSM (`sport=airsoft`).

---

## 6. Bronnen

- NABV-locatielijst (33 locaties, met markers): https://www.nabv.nl/locaties/
- NABV-evenementen: https://www.nabv.nl/evenementen/
- airsoftmap.nl, fan-site met locatiepagina's en veldkaartkopieën: https://airsoftmap.nl/ en https://airsoftmap.nl/events/
- Airsoft Bazaar-gids (12-11-2026): https://www.airsoftbazaar.com/nl/blog/airsoft-locaties-nederland
- airsoftdb.nl (tijdens onderzoek in onderhoud; snippets via zoekmachine): https://www.airsoftdb.nl/airsoft-locaties-in-nederland/
- airsoft.bio / airsoft-hq.club (events en status): https://airsoft.bio/sites
- ACA: https://www.airsoftcombatassociation.nl/ · ACS: https://www.airsoftcombatsupport.nl/
- Veldsites: ballsandarrows.nl, gladiator.nl, copperheadtactical.eu, area-24.nl, hitairsoft.nl,
  atcx.info, 3division.eu, rushbattlearena.nl, unit13.eu, deltaairsoft.nl, letspaintball.nl,
  bloodboundsadventures.nl, paintballwarriors.nl, airsoftjungle.nl
- Geocodering: PDOK Locatieserver https://api.pdok.nl/bzk/locatieserver/search/v3_1/free (BAG, CC0)
- OpenStreetMap via Overpass (maps.mail.ru-mirror; overpass-api.de was overbelast), © OSM-bijdragers, ODbL
- PDOK-licenties: https://www.pdok.nl/copyright, https://www.beeldmateriaal.nl/dataroom,
  https://data.overheid.nl/dataset/48457-brt-achtergrondkaart

## 7. Wat niet (volledig) gelukt is

- Een complete lijst bestaat niet, en het aanbod verandert per seizoen. Locaties die niet in de
  NABV-lijst of op fan-sites staan (privéterreinen, eenmalige milsim-locaties, bijv. ATCX-Liessel
  en 3Division "The Trench" in Landgraaf) ontbreken of zijn alleen genoemd.
- Van Outdoor Brielle, Outdoor Delft, De Basis 010, Assendelft, Area 077, Running the Target en
  Realstrike heb ik geen website gecontroleerd. Brielle, Delft en Assendelft hebben bovendien een
  onzeker veldpunt.
- airsoftdb.nl was in onderhoud, dus hun plattegronden en after-action reports heb ik niet bekeken.
- Sommige sites (Adventure Paradise, Airsoft Brothers, Combat City) zijn met JavaScript opgebouwd,
  waardoor ik daar geen spelvormen of kaarten kon uitlezen.
- Voor de meeste velden staat er geen veldgrens in OSM (alleen B&A Lelystad en Hit zeker, Area 24
  waarschijnlijk).
- De AHN- en Top25-WMS-XML's zijn niet in ATAK zelf getest.

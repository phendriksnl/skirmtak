# Balls & Arrows Lelystad — POC-onderzoek kaartdata & video-referenties

**Onderzoek en POC-opzet · 23 december 2026 · nog niet gebundeld of verspreid**

## 1. Wat we al in SkirmTAK hebben

Voor **Balls & Arrows Lelystad** (*De Serpeling 210, 8219 PZ Lelystad*, ruim 15 ha / 150.000 m²) bestaat al een complete basis in deze repository:

- [`kaarten/velden/balls-and-arrows-lelystad/veld.toml`](../../kaarten/velden/balls-and-arrows-lelystad/veld.toml): metadata, bounding box (`[5.5240, 52.5252, 5.5325, 52.5310]`), open-skirmtijden, joule-limieten en quad-hoeken voor de geprinte veldkaart.
- [`kaarten/velden/balls-and-arrows-lelystad/objecten.geojson`](../../kaarten/velden/balls-and-arrows-lelystad/objecten.geojson): **50 GeoJSON-objecten**, waaronder de veldgrens (OSM), safe-zone hek, chrono/FPS, 2 safe-zone poorten, 4 blauwe spawns, 4 rode spawns en bekende herkenningspunten (*FOB, HQ Silo, Kasteel, Church, Nieuwe Kerk, Helipad, Plane, Oil Drill Tower, Silver Mine, Airstrip, Artillery Base, Radio Outpost, Power Plant, War Factory, Brandweer, Politiebureau, Bank, Ziekenhuis*, e.a.).
- [`scripts/veldkit-ba-lelystad.py`](../../scripts/veldkit-ba-lelystad.py): script dat een ATAK Data Package (`.zip`) samenstelt.

> **Nauwkeurigheid:** de posities uit `objecten.geojson` zijn affien geschat t.o.v. de OSM-veldgrens (±10–25 m). Vóór definitief gebruik op locatie nalopen met GPS.

## 2. Website (`ballsandarrows.nl`)

- Bevestigt het totale airsoftterrein van ruim **15 hectare (150.000 m²)** op zondagen.
- Biedt ook paintball, schietsport, workshops en een eigen airsoftwinkel (*airsofttotaal.nl*).
- Bevat een impressiegalerij (`img/home/1.png` t/m `8.png`) en verwijst naar de [officiële Facebook-pagina](https://www.facebook.com/ballsandarrows).
- **Licentie/toestemming:** kopieer geen foto’s of de geprinte veldkaart in publieke pakketten zonder expliciete toestemming van Balls & Arrows.

## 3. Video-analyse (`x4_JTREMOoQ` — `@airsoft-imre-nl`)

Geanalyseerd met 40 frames (elke 25 seconden) over de volledige lengte van **16:42** (geüpload mei 2026, opgenomen in **kale winter/vroeg voorjaar**):

- **Directe 3D-stitch / Gaussian splat uit deze video: niet geschikt.**
  - Vast kanaalwatermerk linksboven (*AIRSOFT IMRE NL*).
  - Veel scope-cam cuts met zwart dradenkruis (`2:42`, `3:07`, `3:32`, `7:42`, `11:02`, `11:27`, `13:07`).
  - Replica in beeld, rookgranaten (`6:02`–`6:27`), bewegende spelers en een glitch-outro (`15:12`–`16:02`).
- **Wél zeer bruikbaar als referentiepins** *(pas na toestemming van `@airsoft-imre-nl`)*:
  - Doordat er geen blad aan de bomen zit, zijn terreinhoogtes, paden en bouwsels goed te herkennen:
    - `1:02` — sloot en open veldgrens
    - `1:27` & `6:52` — houten village-schotten / doorgangen
    - `1:52` — bosbarricades + blauwe auto/wrak
    - `3:57`–`4:47` & `12:17` — binnenkant van witte/houten CQB-bouwsels
    - `6:02`–`6:27` — heuvel / loopgraaf
    - `8:57` — bosrand met wit gebouw in de verte
    - `14:22`–`14:47` — grijze/witte bunker met boogingang

## 4. Facebook als latere bron

Facebook kan later nuttig zijn voor actuele veldfoto’s (veranderingen in bouwsels, evenement-aankondigingen, winter/zomer). **Geen automatische scraping** van login-beveiligde of privéberichten; vraag bij voorkeur rechtstreeks aan Balls & Arrows om een actuele kaart en een mapje goedgekeurde referentiefoto’s.

## 5. Voorgesteld POC-plan (zelfde aanpak als Blood Bounds)

| Fase | Actie | Doel / resultaat |
|---|---|---|
| **1. Toestemming** | Contact opnemen met Balls & Arrows (en indien video-stills gebruikt worden) `@airsoft-imre-nl` | **Beide akkoord (23-12-2026).** 8 winter-referentiefoto’s met bronvermelding opgenomen in het Veldlab ATAK Data Package. |
| **2. 2,5D-basis zonder 3D-scan** | PDOK-luchtfoto + AHN (`dsm_05m`/`dtm_05m`) ophalen voor het 15 ha-gebied en combineren met `objecten.geojson` | **Uitgevoerd (23-12-2026):** 660 × 740 m, AHN DTM `-6,3` tot `-1,9 m` NAP, p95-hoogte `13,4 m`, `ballsandarrows-25d-concept.zip` (open data) |
| **3. Referentiepins in ATAK & SkirmTAK** | 8–12 vaste herkenningspunten (*Kasteel, FOB, HQ Silo, Kerk, Helipad, Safe-zone poorten*) voorzien van echte foto’s (zonder spelers/watermerk) | Eén downloadbaar ATAK Data Package (`.zip`) + preview op een gezamenlijke lab-/veldscan-site |
| **4. Optionele 3D-scan** | Alleen als er in de toekomst een LiDAR-/PortalCam-scan komt (bijv. in delen per zone) | Rechtstreeks aansluitbaar op dezelfde `/3d/{veld}`-pipeline als Blood Bounds |

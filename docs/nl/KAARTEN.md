*[English](en/MAPS.md) · Nederlands*

# Kaartpakketten (ATAK-data packages per veld)

Webapp → **📦 Bestanden → 🗺 Kaartpakketten**, of op de CLI:

```sh
skirmtak kaart lijst
skirmtak kaart pakket balls-and-arrows-lelystad --luchtfoto    # kaart-balls-and-arrows-lelystad.zip
```

## Inhoud van een pakket

| In de zip | Wat je in ATAK krijgt |
|---|---|
| `imagery/<veld>-luchtfoto.mbtiles` | Offline luchtfoto, PDOK 8 cm (winteropname, bladloos: paden onder de bomen zichtbaar), zoom 14–20. Voor B&A ~15 MB / 1050 tegels. Wordt één keer door de server opgehaald (`data/kaarten/`) en daarna meegenomen. |
| `<veld>/<veld>-veldkaart.kmz` | De **geprinte veldkaart** als overlay over de kaart (GroundOverlay met `gx:LatLonQuad`). Transparantie instelbaar in Overlay Manager. Het blok met veldregels is weggeknipt. |
| `<veld>/<veld>-objecten.kml` | Veldgrens, safe zone, **objecten** (SAM Site, HQ Silo, Power Plant, …) en **spawns** (blauw/rood), in mappen. |
| `mapsources/*.xml` | PDOK-lagen voor online gebruik: luchtfoto 8 cm en 25 cm, BRT, BGT. |
| `<veld>/LEESMIJ.txt` | Uitleg en bronnen (niet geïmporteerd). |

Het pakket heeft een vaste `uid` per veld: een nieuwe versie vervangt de oude in ATAK.

## Naar de telefoons

- **📦 .zip**: downloaden, op de telefoon openen in ATAK (Import Manager → Local SD) of via "Openen met → ATAK".
- **☁ op server**: het pakket staat dan in ATAK onder *Data Package Manager → Download (server)*.
- **📲 naar alle telefoons**: elke verbonden telefoon krijgt een melding en downloadt het pakket (CoT `b-f-t-r`
  fileshare; ATAK haalt het met het clientcertificaat op van `https://<server>:8443/Marti/sync/content?hash=…`).

Valt de luchtfoto na import niet onder de kaartlagen (dat hangt af van de ATAK-versie), kopieer de `.mbtiles`
dan naar `atak/imagery/mobile/` op de telefoon en herstart ATAK.

## Velden

- **Volledige veldkits** staan in `kaarten/velden/<slug>/` en worden in de binary ingebakken:
  `veld.toml` (naam, uid, gebied, zoom, overlay met hoeken), de overlay (`veldkaart.png`) en `objecten.geojson`.
  Nu: **Balls & Arrows Lelystad** (48 objecten en spawns).
- **Basiskits** voor de andere actieve velden uit `kaarten/velden.geojson` (24 stuks): veldgrens als die in OSM staat,
  het adrespunt en de luchtfoto (zoom 14–19).

## Balls & Arrows Lelystad

- Veldkaart: de geprinte "Veldregels Airsoft"-kaart van B&A (scan via airsoftmap.nl/fieldmaps/67.webp).
  Noord ligt op de kaart **links**; rooster A–Z × 01–22, vakken van ~21 m.
- Georeferentie: affiene transformatie op 5 hoekpunten van de OSM-veldgrens (way 945845813). Controle: het
  vliegtuigwrak (OSM `historic=aircraft`) valt op 3 m, het safe-zonehek (OSM 945869021) op 5–10 m. Objecten
  zijn ±10–25 m (iconen op de kaart zijn schematisch).
- Teams volgens B&A: **Rood = NAF, Blauw = LAW**. Briefing 10:00, pauze 12:15–13:00, einde 16:00.
- Opnieuw maken (bijv. met een betere scan of een foto van het kaartje van de balie):
  `python3 scripts/veldkit-ba-lelystad.py <kaart.jpg> <objecten.geojson> <overpass.json>` (Pillow nodig).
  Bij een nieuwe foto moeten de vier hoeken (`quad` in `veld.toml`) opnieuw bepaald worden.

**Auteursrecht:** de veldkaart is van Balls & Arrows. Gebruik binnen de groep; vraag B&A om toestemming voor
verdere verspreiding. In de publieke demo kunnen kijkers het pakket niet downloaden. Daarom staan de
`veldkaart.png`-bestanden **niet in git** (`.gitignore`): wie de broncode bouwt, krijgt de kits zonder overlay
(grens, objecten en luchtfoto werken wel). Zet je eigen overlay op je server in `data/velden/<slug>/veldkaart.png`
(zie hieronder); opnieuw bouwen is niet nodig.

## Een veld toevoegen

Eigen velden hoef je niet in te bouwen: zet ze in de **datamap** van je server, in `data/velden/<slug>/` (naast
`data/ca/`), en herstart. Een map daar met een `veld.toml` is een nieuw veld; bestanden daar vervangen of vullen ook
een ingebouwde kit met dezelfde slug aan (bijvoorbeeld alleen een `veldkaart.png` voor Balls & Arrows). Dezelfde
bestanden in `kaarten/velden/<slug>/` van de broncode worden juist in de binary gebouwd.

1. Map `data/velden/<slug>/` (of `kaarten/velden/<slug>/`) met `veld.toml` (zie het B&A-voorbeeld), eventueel `objecten.geojson`
   (Points/Polygons met `naam` en `soort`: `object`, `spawn-blauw`, `spawn-rood`, `safezone`, `safezone-vlak`, `grens`).
2. Overlay: een foto/scan van de veldkaart (max. ~4096 px), en de vier hoeken (lon, lat) van het beeld in de volgorde
   linksonder, rechtsonder, rechtsboven, linksboven. Tip: in ATAK met *Rubber Sheet* passend maken, of drie herkenbare
   punten (hoeken van het veld, gebouwen) op de luchtfoto opmeten.
3. Herstart SkirmTAK (of in de broncode: `cargo build`). Het veld staat onder 🗺 Kaartpakketten.

## Bronnen en licenties

- Luchtfoto: Kadaster / Beeldmateriaal.nl via PDOK, **CC BY 4.0**.
- Veldgrenzen, hekken: © OpenStreetMap-bijdragers, **ODbL**.
- Adrespunten: PDOK Locatieserver (BAG, CC0).

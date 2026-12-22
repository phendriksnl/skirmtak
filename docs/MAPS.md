*English · [Nederlands](../KAARTEN.md)*

# Map packages (ATAK data packages per field)

Web app → **📦 Files → 🗺 Map packages**, or on the CLI:

```sh
skirmtak kaart lijst
skirmtak kaart pakket balls-and-arrows-lelystad --luchtfoto    # kaart-balls-and-arrows-lelystad.zip
```

(`kaart lijst` = list maps, `kaart pakket` = build a map package, `--luchtfoto` = include aerial imagery.)

## Contents of a package

| In the zip | What you get in ATAK |
|---|---|
| `imagery/<veld>-luchtfoto.mbtiles` | Offline aerial imagery, PDOK 8 cm (winter photography, leafless: paths under the trees visible), zoom 14–20. For B&A ~15 MB / 1050 tiles. Fetched once by the server (`data/kaarten/`) and included from then on. |
| `<veld>/<veld>-veldkaart.kmz` | The **printed field map** as an overlay on the map (GroundOverlay with `gx:LatLonQuad`). Transparency adjustable in Overlay Manager. The block with field rules has been cropped out. |
| `<veld>/<veld>-objecten.kml` | Field boundary, safe zone, **objectives** (SAM Site, HQ Silo, Power Plant, …) and **spawns** (blue/red), in folders. |
| `mapsources/*.xml` | PDOK layers for online use: aerial imagery 8 cm and 25 cm, BRT, BGT (Dutch topographic and large-scale base maps). |
| `<veld>/LEESMIJ.txt` | Readme and sources (not imported). |

(`<veld>` = the field's slug.) PDOK is the Dutch government's open geodata service. The package has a fixed `uid`
per field: a new version replaces the old one in ATAK.

## Getting it to the phones

- **📦 .zip**: download, then open it on the phone in ATAK (Import Manager → Local SD) or via "Open with → ATAK".
- **☁ on server**: the package is then available in ATAK under *Data Package Manager → Download (server)*.
- **📲 to all phones**: every connected phone gets a notification and downloads the package (CoT `b-f-t-r`
  fileshare; ATAK fetches it with the client certificate from `https://<server>:8443/Marti/sync/content?hash=…`).

If the aerial imagery doesn't appear under the map layers after import (that depends on the ATAK version), copy the
`.mbtiles` to `atak/imagery/mobile/` on the phone and restart ATAK.

## Fields

- **Full field kits** are in `kaarten/velden/<slug>/` and are embedded in the binary:
  `veld.toml` (name, uid, area, zoom, overlay with corners), the overlay (`veldkaart.png`) and `objecten.geojson`.
  Currently: **Balls & Arrows Lelystad** (48 objectives and spawns).
- **Basic kits** for the other active fields from `kaarten/velden.geojson` (24 of them): field boundary if it is in
  OSM, the address point and the aerial imagery (zoom 14–19).

## Balls & Arrows Lelystad

- Field map: B&A's printed "Veldregels Airsoft" (airsoft field rules) map (scan via airsoftmap.nl/fieldmaps/67.webp).
  North is on the **left** of the map; grid A–Z × 01–22, squares of ~21 m.
- Georeferencing: affine transformation on 5 corner points of the OSM field boundary (way 945845813). Check: the
  aircraft wreck (OSM `historic=aircraft`) lands within 3 m, the safe zone fence (OSM 945869021) within 5–10 m.
  Objectives are ±10–25 m (icons on the map are schematic).
- Teams according to B&A: **Rood (Red) = NAF, Blauw (Blue) = LAW**. Briefing 10:00, break 12:15–13:00, end 16:00.
- Regenerating (e.g. with a better scan or a photo of the map at the front desk):
  `python3 scripts/veldkit-ba-lelystad.py <kaart.jpg> <objecten.geojson> <overpass.json>` (requires Pillow).
  With a new photo the four corners (`quad` in `veld.toml`) have to be determined again.

**Copyright:** the field map belongs to Balls & Arrows. Use it within the team; ask B&A for permission for
further distribution. In the public demo viewers cannot download the package. That is why the
`veldkaart.png` files are **not in git** (`.gitignore`): whoever builds from source gets the kits without overlay
(boundary, objectives and aerial imagery do work). Put your own overlay in `data/velden/<slug>/veldkaart.png` on your
server (see below); no rebuild needed.

## Adding a field

Your own fields don't need a rebuild: put them in the **data directory** of your server, in `data/velden/<slug>/`
(next to `data/ca/`), and restart. A directory there with a `veld.toml` is a new field; files there also override or
complete a built-in kit with the same slug (for example only a `veldkaart.png` for Balls & Arrows). The same files
in `kaarten/velden/<slug>/` of the source tree are built into the binary instead.

1. Directory `data/velden/<slug>/` (or `kaarten/velden/<slug>/`) with `veld.toml` (see the B&A example), optionally `objecten.geojson`
   (Points/Polygons with `naam` (name) and `soort` (kind): `object`, `spawn-blauw`, `spawn-rood`, `safezone`, `safezone-vlak`, `grens`).
2. Overlay: a photo/scan of the field map (max. ~4096 px), and the four corners (lon, lat) of the image in the order
   bottom left, bottom right, top right, top left. Tip: fit it in ATAK with *Rubber Sheet*, or measure three
   recognisable points (corners of the field, buildings) on the aerial imagery.
3. Restart SkirmTAK (or, in the source tree, `cargo build`). The field appears under 🗺 Map packages.

## Sources and licences

- Aerial imagery: Kadaster (the Dutch land registry) / Beeldmateriaal.nl via PDOK, **CC BY 4.0**.
- Field boundaries, fences: © OpenStreetMap contributors, **ODbL**.
- Address points: PDOK Locatieserver (BAG, the Dutch building and address register, CC0).

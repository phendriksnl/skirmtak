#!/usr/bin/env python3
"""Veldkit Balls & Arrows Lelystad maken (kaarten/velden/balls-and-arrows-lelystad/).

Invoer (zie docs/KAARTEN.md):
  - veldkaart: scan van de geprinte B&A-kaart (airsoftmap.nl/fieldmaps/67.webp), bijgesneden tot het kaartdeel;
  - objecten: geschatte posities (GeoJSON), affien gegeorefereerd op de OSM-veldgrens (way 945845813);
  - overpass: OSM-gegevens rond het veld (veldgrens, safe-zonehek 945869021).
Uitvoer: veldkaart.png (alleen het veld, de rest transparant), objecten.geojson, veld.toml.

  python3 scripts/veldkit-ba-lelystad.py <veldkaart.jpg> <objecten.geojson> <overpass.json>
Vereist Pillow (nix shell ... python3.withPackages (ps: [ ps.pillow ])).
"""
import json
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

UIT = Path(__file__).resolve().parent.parent / "kaarten/velden/balls-and-arrows-lelystad"
# Hoeken van de bijgesneden kaart (lon, lat): linksonder, rechtsonder, rechtsboven, linksboven (beeld).
# Noord ligt op de kaart links. Berekend met een affiene transformatie op 5 hoekpunten van de OSM-veldgrens;
# controle: OSM-vliegtuigwrak 3 m, safe-zonehek 5-10 m.
QUAD = [(5.524870, 52.530546), (5.525004, 52.525648), (5.531909, 52.525747), (5.531776, 52.530644)]


def affien(w, h):
    """Pixel (x, y) -> (lon, lat) via drie hoeken van de quad (ul, ur, ll), en terug."""
    (lo_ll, la_ll), _, (lo_ur, la_ur), (lo_ul, la_ul) = QUAD
    # x-richting: ul -> ur, y-richting: ul -> ll
    ax, bx = (lo_ur - lo_ul) / w, (la_ur - la_ul) / w
    ay, by = (lo_ll - lo_ul) / h, (la_ll - la_ul) / h

    def naar_px(lon, lat):
        dl, db = lon - lo_ul, lat - la_ul
        det = ax * by - ay * bx
        return ((dl * by - db * ay) / det, (ax * db - bx * dl) / det)

    return naar_px


def main(kaart, objecten, overpass):
    UIT.mkdir(parents=True, exist_ok=True)
    osm = json.load(open(overpass))
    ways = {e["id"]: e for e in osm["elements"] if e["type"] == "way"}
    nodes = {e["id"]: (e["lon"], e["lat"]) for e in osm["elements"] if e["type"] == "node" and "lat" in e}

    def ring(way_id):
        w = ways[way_id]
        if "geometry" in w:
            return [(p["lon"], p["lat"]) for p in w["geometry"]]
        return [nodes[n] for n in w["nodes"]]

    grens = ring(945845813)
    safe = ring(945869021)

    # --- overlay: alleen binnen de veldgrens (+ marge) zichtbaar ---
    img = Image.open(kaart).convert("RGBA")
    w, h = img.size
    naar_px = affien(w, h)
    masker = Image.new("L", (w, h), 0)
    ImageDraw.Draw(masker).polygon([naar_px(lo, la) for lo, la in grens], fill=255)
    masker = masker.filter(ImageFilter.MaxFilter(61)).filter(ImageFilter.GaussianBlur(6))
    # het blok met veldregels (rechtsonder) altijd weg
    ImageDraw.Draw(masker).rectangle([int(w * 0.355), int(h * 0.29), w, h], fill=0)
    img.putalpha(masker)
    # 256 kleuren is genoeg voor een geprinte kaart (6 MB -> ~1 MB)
    img.quantize(colors=256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE).save(UIT / "veldkaart.png", optimize=True)

    # --- objecten ---
    g = json.load(open(objecten))
    feats = []
    for f in g["features"]:
        naam = f["properties"]["naam"]
        if naam.startswith("Water ("):
            continue
        n = naam.lower()
        soort = "spawn-blauw" if n.startswith("spawn blauw") else "spawn-rood" if n.startswith("spawn rood") else (
            "safezone" if "safe" in n or "fps" in n else "object")
        feats.append({"type": "Feature", "geometry": f["geometry"], "properties": {"naam": naam, "soort": soort}})
    feats.append({"type": "Feature", "geometry": {"type": "Polygon", "coordinates": [[list(p) for p in grens]]},
                  "properties": {"naam": "Veldgrens Balls & Arrows", "soort": "grens"}})
    feats.append({"type": "Feature", "geometry": {"type": "Polygon", "coordinates": [[list(p) for p in safe]]},
                  "properties": {"naam": "Safe zone (hek)", "soort": "safezone-vlak"}})
    json.dump({"type": "FeatureCollection", "features": feats}, open(UIT / "objecten.geojson", "w"), ensure_ascii=False, indent=1)
    print(f"{UIT}: veldkaart.png {img.size}, {len(feats)} objecten")


if __name__ == "__main__":
    main(*sys.argv[1:4])

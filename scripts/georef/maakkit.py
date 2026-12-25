import json, math, os, sys, cv2, numpy as np
V = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../kaarten/velden"))
def georef(kaart):
    g = json.load(open(kaart + ".georef.json")); M = np.array(g["M"]); m = g["meta"]; z = m["z"]
    def ll(x, y):
        X, Y = M @ [x, y, 1]; X = m["tx0"] + X / 256; Y = m["ty0"] + Y / 256; n = 2 ** z
        return [round(X / n * 360 - 180, 6), round(math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * Y / n)))), 6)]
    return ll
def schrijf(slug, kaart, png, objecten, wh):
    d = f"{V}/{slug}"; os.makedirs(d, exist_ok=True)
    cv2.imwrite(f"{d}/veldkaart.png", png, [cv2.IMWRITE_PNG_COMPRESSION, 9])
    ll = georef(kaart); w, h = wh
    quad = [ll(0, h), ll(w, h), ll(w, 0), ll(0, 0)]
    feats = []
    for naam, soort, pts in objecten:
        if isinstance(pts[0], (int, float)):
            geom = {"type": "Point", "coordinates": ll(*pts)}
            if slug == "blood-bounds-lutjebroek" and soort == "safezone":
                # Midden van de schuur in de 3D-scan (RD 142706.414, 522945.382).
                geom["coordinates"] = [5.2053656, 52.6937897]
        else:
            ring = [ll(*p) for p in pts]; ring.append(ring[0]); geom = {"type": "Polygon", "coordinates": [ring]}
        feats.append({"type": "Feature", "geometry": geom, "properties": {"naam": naam, "soort": soort}})
    json.dump({"type": "FeatureCollection", "features": feats}, open(f"{d}/objecten.geojson", "w"), indent=1, ensure_ascii=False)
    lons = [p[0] for p in quad]; lats = [p[1] for p in quad]
    print(slug, "quad =", json.dumps(quad), "\n  bbox =", [round(min(lons) - 0.0008, 4), round(min(lats) - 0.0005, 4), round(max(lons) + 0.0008, 4), round(max(lats) + 0.0005, 4)], len(feats), "objecten")

os.chdir("/tmp/opencode/georef")
# --- Gladiator: alleen de rode veldgrenzen, transparant
A = cv2.imread("gladiator-park.png")
rood = ((A[:, :, 2] > 170) & (A[:, :, 1] < 90) & (A[:, :, 0] < 90)).astype(np.uint8) * 255
rood = cv2.dilate(rood, np.ones((2, 2), np.uint8))
png = np.zeros((A.shape[0], A.shape[1], 4), np.uint8); png[..., 2] = 255; png[..., 1] = 40; png[..., 0] = 40; png[..., 3] = rood
# 2x groter zodat de lijnen scherp blijven bij inzoomen
png = cv2.resize(png, (A.shape[1] * 2, A.shape[0] * 2), interpolation=cv2.INTER_LINEAR)
velden = {"Speedball": (65, 239), "The Maze": (200, 195), "Little Oakland": (260, 228), "Woodland": (135, 323),
          "The Waste": (240, 314), "No man's land": (318, 402), "Point Blank": (219, 468), "Sudden Death": (430, 316),
          "Osama's Hide-out": (468, 345), "Outpost": (535, 270), "Frontier": (598, 190), "Ghost Town (westerndorp)": (634, 235),
          "Battlefield": (643, 277), "Airsoft Heaven": (722, 149)}
obj = [(n, "object", p) for n, p in velden.items()]
obj += [("Safety zone (ingang)", "safezone", (128, 189)), ("Safety (midden)", "safezone", (365, 355)),
        ("Safety zone Ghost Town", "safezone", (593, 243)), ("Safety zone Frontier/Heaven", "safezone", (642, 164))]
# quad op de maat van het origineel (het PNG mag groter zijn, het wordt over de quad uitgerekt)
schrijf("gladiator-almere", "gladiator-park.png", png, obj, (A.shape[1], A.shape[0]))
# --- Blood Bounds: schematische kaart, half doorzichtig
B = cv2.imread("bloodbounds.png")
png = cv2.cvtColor(B, cv2.COLOR_BGR2BGRA); png[..., 3] = 185
obj = [("Safe Zone (overdekt)", "safezone", (893, 205)), ("Spawn rood", "spawn-rood", (145, 840)), ("Spawn blauw", "spawn-blauw", (1575, 880)),
       ("Ingang veld", "object", (880, 1070)), ("Zeecontainer", "object", (925, 855)), ("Legertruck noord", "object", (980, 390)),
       ("Legertruck zuid", "object", (530, 860)), ("Mortier", "object", (1430, 580)), ("Bunker west", "object", (343, 560)),
       ("Bunker oost", "object", (1455, 430)), ("Vlagpost / heuvel", "object", (1150, 410)),
       ("Veld (ongeveer)", "grens", [(40, 80), (1690, 80), (1690, 1000), (40, 1000)])]
schrijf("blood-bounds-lutjebroek", "bloodbounds.png", png, obj, (B.shape[1], B.shape[0]))

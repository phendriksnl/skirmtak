"""PDOK-luchtfoto (WebMercator) als één beeld voor een bbox, met de geo-transformatie erbij."""
import math, sys, io, json, urllib.request
from PIL import Image
def tile_xy(lon, lat, z):
    n = 2 ** z
    x = (lon + 180) / 360 * n
    y = (1 - math.log(math.tan(math.radians(lat)) + 1 / math.cos(math.radians(lat))) / math.pi) / 2 * n
    return x, y
def mozaiek(w, s, e, n, z, uit, laag="Actueel_orthoHR"):
    x0, y0 = tile_xy(w, n, z); x1, y1 = tile_xy(e, s, z)
    tx0, ty0, tx1, ty1 = int(x0), int(y0), int(x1), int(y1)
    img = Image.new("RGB", ((tx1 - tx0 + 1) * 256, (ty1 - ty0 + 1) * 256))
    for tx in range(tx0, tx1 + 1):
        for ty in range(ty0, ty1 + 1):
            u = f"https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0/{laag}/EPSG:3857/{z}/{tx}/{ty}.jpeg"
            d = urllib.request.urlopen(urllib.request.Request(u, headers={"User-Agent": "skirmtak-veldkit"}), timeout=30).read()
            img.paste(Image.open(io.BytesIO(d)), ((tx - tx0) * 256, (ty - ty0) * 256))
    img.save(uit)
    meta = {"z": z, "tx0": tx0, "ty0": ty0}
    json.dump(meta, open(uit + ".json", "w"))
    print(uit, img.size, meta)
if __name__ == "__main__":
    a = sys.argv
    mozaiek(float(a[1]), float(a[2]), float(a[3]), float(a[4]), int(a[5]), a[6], a[7] if len(a) > 7 else "Actueel_orthoHR")

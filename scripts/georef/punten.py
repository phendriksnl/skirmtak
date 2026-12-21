"""Georef met handmatige punten + ECC-verfijning. args: kaart foto 'kx,ky:fx,fy;...' [ecc]"""
import sys, json, math, cv2, numpy as np
kaart, foto, pts = sys.argv[1], sys.argv[2], sys.argv[3]
meta = json.load(open(foto + ".json"))
P = [tuple(map(float, a.split(","))) + tuple(map(float, b.split(","))) for a, b in (p.split(":") for p in pts.split(";"))]
src = np.float32([p[:2] for p in P]); dst = np.float32([p[2:] for p in P])
if len(P) >= 3:
    M = np.linalg.lstsq(np.hstack([src, np.ones((len(P), 1), np.float32)]), dst, rcond=None)[0].T.astype(np.float64) if len(P) > 3 else cv2.getAffineTransform(src[:3], dst[:3])
else:
    M, _ = cv2.estimateAffinePartial2D(src, dst)
A = cv2.imread(kaart); B = cv2.imread(foto)
def grad(im):
    g = cv2.GaussianBlur(cv2.cvtColor(im, cv2.COLOR_BGR2GRAY).astype(np.float32), (0, 0), 2)
    return cv2.magnitude(cv2.Sobel(g, cv2.CV_32F, 1, 0), cv2.Sobel(g, cv2.CV_32F, 0, 1))
if len(sys.argv) > 4 and sys.argv[4] == "ecc":
    # ECC: zoek W zodat B(W(x)) ~ A(x); W = M (kaart->foto)
    ga, gb = grad(A), grad(B)
    W = M.astype(np.float32).copy()
    try:
        cc, W = cv2.findTransformECC(ga, gb, W, cv2.MOTION_AFFINE, (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_COUNT, 300, 1e-6), None, 5)
        print("ECC cc", round(cc, 3), "verschuiving t.o.v. start (px):", np.round((W - M)[:, 2], 1))
        M = W.astype(np.float64)
    except cv2.error as e:
        print("ECC mislukt", e)
res = (src @ M[:, :2].T + M[:, 2]) - dst
z = meta["z"]; mpp = 156543.03392 * math.cos(math.radians(52.4)) / 2 ** z
print("restfout punten (m):", np.round(np.hypot(*res.T) * mpp, 1))
s = math.sqrt(abs(np.linalg.det(M[:, :2]))); print("schaal", round(s, 3), "draaiing", round(math.degrees(math.atan2(M[1, 0], M[0, 0])), 2))
def ll(x, y):
    X = meta["tx0"] + x / 256; Y = meta["ty0"] + y / 256; n = 2 ** z
    return [round(X / n * 360 - 180, 6), round(math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * Y / n)))), 6)]
h, w = A.shape[:2]
quad = [ll(*(M @ [x, y, 1])) for x, y in ((0, h), (w, h), (w, 0), (0, 0))]
print("quad", json.dumps(quad))
json.dump({"M": M.tolist(), "meta": meta}, open(kaart + ".georef.json", "w"))
warp = cv2.warpAffine(A, M, (B.shape[1], B.shape[0]))
mask = warp.sum(axis=2) > 0
mix = B.copy(); mix[mask] = (0.45 * B[mask] + 0.55 * warp[mask]).astype(np.uint8)
# rode lijnen van de kaart extra fel
rood = (A[:, :, 2] > 180) & (A[:, :, 1] < 80) & (A[:, :, 0] < 80)
rw = cv2.warpAffine(rood.astype(np.uint8) * 255, M, (B.shape[1], B.shape[0])) > 100
mix[rw] = (0, 0, 255)
x0, y0 = np.min(np.argwhere(mask), axis=0)[::-1]; x1, y1 = np.max(np.argwhere(mask), axis=0)[::-1]
cv2.imwrite(kaart + ".controle.jpg", mix[max(0, y0 - 80):y1 + 80, max(0, x0 - 80):x1 + 80])
cv2.imwrite(kaart + ".foto.jpg", np.where(rw[..., None], np.array([0, 0, 255], np.uint8), B)[max(0, y0 - 80):y1 + 80, max(0, x0 - 80):x1 + 80])

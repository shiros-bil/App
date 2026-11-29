# Relief pack: hillshade of the whole world from AWS Terrain Tiles (terrarium, zoom 5, public S3),
# reprojected to the game's equirectangular map (8192x4096), split into 4x2 grey JPEG tiles.
# relief.bin: 'RLF1' u16 cols u16 rows, then per tile (u32 off, u32 len), then the JPEGs.
import io, math, struct, sys, os, numpy as np, urllib.request
from concurrent.futures import ThreadPoolExecutor
from PIL import Image
Z = 5; N = 1 << Z
URL = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png"
cache = sys.argv[2] if len(sys.argv) > 2 else "relief_cache"
os.makedirs(cache, exist_ok=True)
def get(xy):
    x, y = xy
    p = f"{cache}/{x}_{y}.png"
    if not os.path.exists(p):
        for _ in range(5):
            try:
                d = urllib.request.urlopen(URL.format(z=Z, x=x, y=y), timeout=60).read(); open(p, "wb").write(d); break
            except Exception: pass
    a = np.asarray(Image.open(p).convert("RGB"), np.float32)
    return xy, a[..., 0] * 256 + a[..., 1] + a[..., 2] / 256 - 32768
merc = np.zeros((N * 256, N * 256), np.float32)
with ThreadPoolExecutor(24) as ex:
    for (x, y), e in ex.map(get, [(x, y) for x in range(N) for y in range(N)]):
        merc[y * 256:(y + 1) * 256, x * 256:(x + 1) * 256] = e
print("tiles ok", merc.shape, merc.min(), merc.max(), flush=True)
W, H = 8192, 4096
lon = (np.arange(W) + 0.5) / W * 360 - 180
lat = 90 - (np.arange(H) + 0.5) / H * 180
latc = np.clip(lat, -85.05, 85.05)
my = (1 - np.log(np.tan(np.radians(latc)) + 1 / np.cos(np.radians(latc))) / math.pi) / 2 * merc.shape[0]
mx = (lon + 180) / 360 * merc.shape[1]
iy = np.clip(my.astype(int), 0, merc.shape[0] - 1); ix = np.clip(mx.astype(int), 0, merc.shape[1] - 1)
el = merc[iy][:, ix]
land = el > 0
el = np.maximum(el, 0)
# hillshade (sun from north-west, 45 deg), metres per pixel corrected for latitude
cell = 40075000 / W
dzdx = (np.roll(el, -1, 1) - np.roll(el, 1, 1)) / (2 * cell * np.maximum(np.cos(np.radians(lat)), 0.05)[:, None])
dzdy = (np.roll(el, 1, 0) - np.roll(el, -1, 0)) / (2 * cell)
ex = 3.0  # vertical exaggeration
slope = np.arctan(ex * np.hypot(dzdx, dzdy)); asp = np.arctan2(dzdy, -dzdx)
az, alt = math.radians(315), math.radians(45)
hs = np.sin(alt) * np.cos(slope) + np.cos(alt) * np.sin(slope) * np.cos(az - math.pi / 2 - asp)
# 128 = neutral; brighter = sunlit slope, darker = shade; sea and flat land stay neutral
v = 128 + (hs - math.sin(alt)) * 200
v[~land] = 128
v = np.clip(v, 0, 255).astype(np.uint8)
cols, rows = 4, 2; tw, th = W // cols, H // rows
blobs = []
for r in range(rows):
    for c in range(cols):
        b = io.BytesIO(); Image.fromarray(v[r * th:(r + 1) * th, c * tw:(c + 1) * tw], "L").save(b, "JPEG", quality=82); blobs.append(b.getvalue())
hdr = 8 + 8 * len(blobs); idx = b""; body = b""
for b in blobs:
    idx += struct.pack("<II", hdr + len(body), len(b)); body += b
open(sys.argv[1], "wb").write(b"RLF1" + struct.pack("<HH", cols, rows) + idx + body)
print("relief", len(body))

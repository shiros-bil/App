#!/usr/bin/env python3
"""Builds geo/src/main/assets/terrain.bin: the terrain class of every map cell (GW x GH equirectangular grid,
the same as world.rs), from real data:
  - relief: AWS Terrain Tiles (Mapzen terrarium PNG, Web Mercator, zoom 6) -> how much the ground rises and falls
    inside a cell (mountains / hills)
  - land cover: ESA WorldCover 10 m 2021 v200 (CC BY 4.0, (c) ESA WorldCover project / Contains modified Copernicus
    Sentinel data (2021) processed by ESA WorldCover consortium), read from its overviews (~640 m)
Output: b'TER1', u16 GW, u16 GH, zlib(u8 class per cell, row-major from the north-west).
Classes: 0 plains, 1 forest, 2 jungle, 3 hills, 4 mountains, 5 marsh, 6 desert, 7 urban, 8 arctic.
usage: build.py <cache dir> <out file>
"""
import io, math, os, re, sys, zlib, struct, urllib.request
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from PIL import Image
from concurrent.futures import ProcessPoolExecutor

# GDAL must not list the bucket (thousands of files) every time it opens one
os.environ['GDAL_DISABLE_READDIR_ON_OPEN'] = 'EMPTY_DIR'
os.environ['CPL_VSIL_CURL_ALLOWED_EXTENSIONS'] = '.tif'
os.environ['GDAL_HTTP_MAX_RETRY'] = '4'

GW, GH = 6144, 3072
CACHE, OUT = sys.argv[1], sys.argv[2]
os.makedirs(CACHE, exist_ok=True)

def get(url, path):
    if os.path.exists(path):
        return open(path, 'rb').read()
    for _ in range(4):
        try:
            d = urllib.request.urlopen(url, timeout=60).read()
            open(path + '.t', 'wb').write(d)
            os.rename(path + '.t', path)
            return d
        except Exception as e:
            err = e
    raise err

# ---------- relief ----------
Z = 6
N = 1 << Z
def tile(xy):
    x, y = xy
    p = f'{CACHE}/t{Z}_{x}_{y}.png'
    d = get(f'https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{Z}/{x}/{y}.png', p)
    a = np.asarray(Image.open(io.BytesIO(d)).convert('RGB')).astype(np.float32)
    # the sea floor counts as sea level: a coast must not look like a cliff
    return xy, np.maximum(a[:, :, 0] * 256 + a[:, :, 1] + a[:, :, 2] / 256 - 32768, 0)

def relief():
    # per cell: lowest and highest ground, mean height (cells sampled from the mercator mosaic)
    lo = np.full((GH, GW), 1e9, np.float32)
    hi = np.full((GH, GW), -1e9, np.float32)
    sm = np.zeros((GH, GW), np.float64)
    cn = np.zeros((GH, GW), np.float64)
    jobs = [(x, y) for y in range(N) for x in range(N)]
    with ThreadPoolExecutor(24) as ex:
        for k, ((x, y), e) in enumerate(ex.map(tile, jobs)):
            if k % 512 == 0:
                print('relief', k, len(jobs), flush=True)
            px = (x * 256 + np.arange(256) + 0.5) / (256 * N)
            py = (y * 256 + np.arange(256) + 0.5) / (256 * N)
            lon = px * 360 - 180
            lat = np.degrees(np.arctan(np.sinh(math.pi * (1 - 2 * py))))
            ci = np.clip(((lon + 180) / 360 * GW).astype(int), 0, GW - 1)
            cj = np.clip(((90 - lat) / 180 * GH).astype(int), 0, GH - 1)
            J, I = np.meshgrid(cj, ci, indexing='ij')
            np.minimum.at(lo, (J, I), e)
            np.maximum.at(hi, (J, I), e)
            np.add.at(sm, (J, I), e)
            np.add.at(cn, (J, I), 1)
    mean = np.where(cn > 0, sm / np.maximum(cn, 1), 0).astype(np.float32)
    return lo, hi, mean, cn > 0

# ---------- land cover ----------
WC = 'https://esa-worldcover.s3.eu-central-1.amazonaws.com'
def wc_keys():
    keys, marker = [], ''
    while True:
        x = urllib.request.urlopen(f'{WC}/?prefix=v200/2021/map/&marker={marker}', timeout=60).read().decode()
        ks = re.findall(r'<Key>([^<]+_Map\.tif)</Key>', x)
        keys += ks
        if '<IsTruncated>true' not in x or not ks:
            return keys
        marker = ks[-1]

# classes counted per cell: tree, built, wetland (+mangrove), bare, snow, any land
def wc_tile(key):
    import rasterio
    m = re.search(r'_([NS])(\d\d)([EW])(\d\d\d)_Map', key)
    lat0 = int(m.group(2)) * (1 if m.group(1) == 'N' else -1)
    lon0 = int(m.group(4)) * (1 if m.group(3) == 'E' else -1)
    p = f'{CACHE}/wc_{m.group(1)}{m.group(2)}{m.group(3)}{m.group(4)}.npy'
    if os.path.exists(p):
        try:
            return lat0, lon0, np.load(p)
        except Exception:
            os.remove(p)
    for _ in range(4):
        try:
            with rasterio.open(f'/vsicurl/{WC}/{key}') as d:
                ov = d.overviews(1)[-1]
                a = d.read(1, out_shape=(d.height // ov, d.width // ov))
            np.save(p + '.t.npy', a)
            os.rename(p + '.t.npy', p)
            return lat0, lon0, a
        except Exception as e:
            err = e
    print('FAILED', key, err, flush=True)
    return lat0, lon0, None

def cover():
    keys = wc_keys()
    print('worldcover tiles', len(keys), flush=True)
    cnt = {c: np.zeros((GH, GW), np.float32) for c in ('tree', 'built', 'wet', 'bare', 'snow', 'land')}
    cls = {'tree': [10], 'built': [50], 'wet': [90, 95], 'bare': [60], 'snow': [70]}
    os.environ.setdefault('GDAL_HTTP_MAX_RETRY', '4')
    with ProcessPoolExecutor(24) as ex:
        for k, (lat0, lon0, a) in enumerate(ex.map(wc_tile, keys, chunksize=4)):
            if k % 200 == 0:
                print('cover', k, len(keys), flush=True)
            if a is None:
                continue
            h, w = a.shape
            # tile spans lon0..lon0+3, lat0..lat0+3 (north edge lat0+3)
            lon = lon0 + (np.arange(w) + 0.5) / w * 3
            lat = lat0 + 3 - (np.arange(h) + 0.5) / h * 3
            ci = np.clip(((lon + 180) / 360 * GW).astype(int), 0, GW - 1)
            cj = np.clip(((90 - lat) / 180 * GH).astype(int), 0, GH - 1)
            J, I = np.meshgrid(cj, ci, indexing='ij')
            land = (a != 0) & (a != 80)
            np.add.at(cnt['land'], (J[land], I[land]), 1)
            for c, vs in cls.items():
                mk = np.isin(a, vs)
                np.add.at(cnt[c], (J[mk], I[mk]), 1)
    return cnt

def main():
    lo, hi, mean, has = relief()
    # the rise and fall of the ground over a cell and its neighbours (a ridge line next to a cell still makes it
    # mountainous country)
    lo3, hi3 = lo.copy(), hi.copy()
    for dj in (-1, 0, 1):
        for di in (-1, 0, 1):
            lo3 = np.minimum(lo3, np.roll(np.roll(lo, dj, 0), di, 1))
            hi3 = np.maximum(hi3, np.roll(np.roll(hi, dj, 0), di, 1))
    rel = np.where(has, hi3 - lo3, 0)
    cnt = cover()
    land = np.maximum(cnt['land'], 1)
    f = {c: cnt[c] / land for c in cnt if c != 'land'}
    lat = 90 - (np.arange(GH) + 0.5) / GH * 180
    LAT = np.repeat(lat[:, None], GW, 1)
    t = np.zeros((GH, GW), np.uint8)
    t[f['bare'] > 0.5] = 6
    t[(f['tree'] > 0.45)] = 1
    t[(f['tree'] > 0.55) & (np.abs(LAT) < 20)] = 2
    t[f['wet'] > 0.15] = 5
    t[(rel > 450) | ((mean > 1500) & (rel > 250))] = 3
    t[(rel > 1200) | ((mean > 2500) & (rel > 600))] = 4
    t[(f['snow'] > 0.5) | ((cnt['land'] == 0) & (np.abs(LAT) > 60))] = 8
    t[f['built'] > 0.25] = 7
    names = ['plains', 'forest', 'jungle', 'hills', 'mountains', 'marsh', 'desert', 'urban', 'arctic']
    landc = (cnt['land'] > 0) | has
    for i, n in enumerate(names):
        print(n, int(((t == i) & landc).sum()))
    open(OUT, 'wb').write(b'TER1' + struct.pack('<HH', GW, GH) + zlib.compress(t.tobytes(), 9))
    print('written', OUT, os.path.getsize(OUT))

main()

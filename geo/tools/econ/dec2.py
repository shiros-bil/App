# ADM2 polygons from the z8 tiles (pieces per feature, lon/lat), pickled
import gzip, math, pickle, collections
from pmtiles.reader import Reader, MmapSource, all_tiles
import mapbox_vector_tile as mvt
from shapely.geometry import Polygon, MultiPolygon
from shapely.ops import unary_union
r = Reader(MmapSource(open('../adm2-gdp-map/data/adm2.pmtiles', 'rb')))
pieces = collections.defaultdict(list)
Z = 8; n = 2 ** Z
def ll(x, y, px, py, ext):
    X = (x + px / ext) / n; Y = (y + 1 - py / ext) / n
    return (X * 360 - 180, math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * Y)))))
for (z, x, y), data in all_tiles(r.get_bytes):
    if z != Z: continue
    L = mvt.decode(gzip.decompress(data)).get('adm2')
    if not L: continue
    ext = L.get('extent', 4096)
    for ft in L['features']:
        p = ft['properties']; key = (p.get('iso'), p.get('n1'), p.get('name'), p.get('tot'), p.get('pc'))
        g = ft['geometry']; c = g['coordinates']
        polys = [c] if g['type'] == 'Polygon' else c
        for pl in polys:
            rings = [[ll(x, y, a, b, ext) for a, b in rg] for rg in pl if len(rg) >= 4]
            if rings:
                try:
                    pg = Polygon(rings[0], rings[1:]).buffer(0)
                    if not pg.is_empty: pieces[key].append(pg)
                except Exception: pass
out = {}
for k, ps in pieces.items():
    try: out[k] = unary_union(ps)
    except Exception: out[k] = MultiPolygon([p for p in ps if p.geom_type == 'Polygon'])
pickle.dump(out, open('adm2poly.pkl', 'wb'))
print(len(out))

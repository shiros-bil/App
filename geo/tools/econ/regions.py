# game regions (world.json, 1:10m) -> shapely polygons in lon/lat, saved as WKB pickle
import json, pickle, sys
from shapely.geometry import Polygon, MultiPolygon
from shapely.validation import make_valid
w = json.load(open(sys.argv[1]))
sx, sy = w['transform']['scale']; tx, ty = w['transform']['translate']
arcs = []
for a in w['arcs']:
    x = y = 0; pts = []
    for dx, dy in a:
        x += dx; y += dy; pts.append((x * sx + tx, y * sy + ty))
    arcs.append(pts)
def ring(ix):
    pts = []
    for i in ix:
        s = arcs[i] if i >= 0 else arcs[~i][::-1]
        pts.extend(s if not pts else s[1:])
    return pts
out = []
for g in w['objects']['r']['geometries']:
    polys = []
    if g['type'] == 'Polygon': parts = [g['arcs']]
    elif g['type'] == 'MultiPolygon': parts = g['arcs']
    else: parts = []
    for p in parts:
        rs = [ring(r) for r in p]
        rs = [r for r in rs if len(r) >= 4]
        if rs: polys.append(Polygon(rs[0], rs[1:]))
    geom = make_valid(MultiPolygon(polys)) if polys else None
    out.append((g['properties'], geom))
pickle.dump(out, open(sys.argv[2], 'wb'))
print(len(out), sum(1 for _, x in out if x is None or x.is_empty))

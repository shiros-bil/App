# Meta HRSL population by GADM ADM2 (gadm_pop_2022-02-05.tsv) -> game regions by overlap
import csv, json, pickle, math, collections, sys
from shapely.geometry import shape
from shapely.strtree import STRtree
csv.field_size_limit(10**9)
regs = pickle.load(open('reg.pkl', 'rb'))
geoms = [g for _, g in regs]
tree = STRtree(geoms)
def garea(g):
    if g is None or g.is_empty: return 0.0
    return g.area * max(math.cos(math.radians(g.centroid.y)), 0.05)
rarea = [garea(g) for g in geoms]
oldp = [max(p.get('p', 0), 0) for p, _ in regs]
dens = [oldp[i] / rarea[i] if rarea[i] > 0 else 0 for i in range(len(regs))]
units = []
with open('../hrsl/pop.tsv') as f:
    for row in csv.DictReader(f, delimiter='\t'):
        try:
            g = shape(json.loads(row['polygon_geojson'])).buffer(0)
            p = float(row['population'] or 0)
        except Exception:
            continue
        units.append((row['gadm_id'], row['iso2'], p, g))
print('units', len(units), file=sys.stderr)
pop = [0.0] * len(regs); cov = [0.0] * len(regs); src = [collections.Counter() for _ in regs]
for uid, iso, p, g in units:
    ws = []
    for gi in tree.query(g):
        inter = g.intersection(geoms[gi])
        ar = garea(inter)
        if ar > 0: ws.append((int(gi), ar))
    if not ws: continue
    t = sum(w for _, w in ws)
    for gi, ar in ws: cov[gi] += ar; src[gi][iso] += ar
    # one to one: the district's inner point lies in a region of about its size -> all of it there
    rp = g.representative_point()
    ua = garea(g)
    one = [gi for gi, _ in ws if geoms[gi].contains(rp) and 0.33 <= rarea[gi] / max(ua, 1e-12) <= 3.0]
    if one:
        pop[one[0]] += p
        continue
    ws = [(gi, ar) for gi, ar in ws if ar / t >= 0.03 or ar / max(rarea[gi], 1e-12) >= 0.3] or ws
    t = sum(w for _, w in ws)
    top = max(ws, key=lambda q: q[1])
    # mostly in one region: all there, unless another region lies (mostly) inside it (an enclaved city)
    enclave = any(gi != top[0] and ar / max(rarea[gi], 1e-12) >= 0.5 for gi, ar in ws)
    if top[1] / t >= 0.7 and not enclave: ws = [top]; t = top[1]
    wd = [(gi, ar * (dens[gi] if ar / max(rarea[gi], 1e-12) >= 0.5 else min(dens[gi], dens[top[0]]))) for gi, ar in ws]  # inside regions: own density; fringes: not denser than the main region
    s = sum(w for _, w in wd)
    if s <= 0: wd = ws; s = t
    for gi, w in wd: pop[gi] += p * w / s
covf = [min(cov[i] / rarea[i], 1.0) if rarea[i] > 0 else 0 for i in range(len(regs))]
json.dump({'p': pop, 'cov': covf, 'iso': [s.most_common(1)[0][0] if s else None for s in src]}, open('hrslvals.json', 'w'))
print('done', sum(pop) / 1e9)

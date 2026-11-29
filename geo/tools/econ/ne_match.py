# game region -> Natural Earth admin-1 feature (Wikidata id) by name + location
import json, pickle
from shapely.geometry import shape
from shapely.strtree import STRtree
regs = pickle.load(open('reg.pkl', 'rb'))
v = json.load(open('regvals.json'))
f = json.load(open('../ne/a1.geojson'))['features']
geo = []; props = []
for x in f:
    try: geo.append(shape(x['geometry']).buffer(0)); props.append(x['properties'])
    except Exception: pass
tree = STRtree(geo)
out = []; byname = 0; bypoint = 0
for i, (p, g) in enumerate(regs):
    nm = v['names'][i]
    rp = g.representative_point()
    cand = [int(j) for j in tree.query(g)]
    best = None
    named = [j for j in cand if props[j].get('name_ru') == nm or props[j].get('name_ru') == p['n']]
    if named:
        best = max(named, key=lambda j: geo[j].intersection(g).area); byname += 1
    else:
        inside = [j for j in cand if geo[j].contains(rp)]
        if inside:
            best = inside[0]
            # only when the outlines really match (the region is one admin-1 unit)
            a = geo[best].intersection(g).area
            if a < 0.8 * g.area or a < 0.6 * geo[best].area: best = None
            else: bypoint += 1
    out.append((props[best].get('wikidataid'), geo[best].intersection(g).area / max(geo[best].area, 1e-12)) if best is not None else None)
# one Wikidata item, one region: the region covering most of the admin-1 unit keeps it
top = {}
for i, x in enumerate(out):
    if x and x[0] and (x[0] not in top or x[1] > out[top[x[0]]][1]): top[x[0]] = i
out = [x[0] if x and x[0] and top.get(x[0]) == i and x[1] >= 0.5 else None for i, x in enumerate(out)]
json.dump(out, open('qids.json', 'w'))
print('by name', byname, 'by outline', bypoint, 'with qid', sum(1 for q in out if q), 'of', len(out))

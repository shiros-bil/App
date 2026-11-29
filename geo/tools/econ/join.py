import json, pickle, collections
from shapely.geometry import Point
from shapely.strtree import STRtree
regs = pickle.load(open('reg.pkl', 'rb'))
geoms = [g for _, g in regs]
tree = STRtree(geoms)
a = json.load(open('../adm2.json'))
pts = [Point(x['lon'], x['lat']) for x in a]
res = [-1] * len(a)
inside, near, far = 0, 0, 0
hits = tree.query(pts, predicate='within')  # (2, n): point idx, geom idx
for pi, gi in zip(*hits):
    if res[pi] < 0: res[pi] = int(gi)
inside = sum(1 for r in res if r >= 0)
miss = [i for i, r in enumerate(res) if r < 0]
if miss:
    idx, d = tree.query_nearest([pts[i] for i in miss], return_distance=True, all_matches=False)
    for k, (pi, gi) in enumerate(zip(*idx)):
        i = miss[pi]
        if d[k] < 1.5: res[i] = int(gi); near += 1
        else: far += 1
print('inside', inside, 'nearest', near, 'unassigned', far)
json.dump(res, open('assign.json', 'w'))
# lost GDP by country
lost = collections.Counter()
for i, r in enumerate(res):
    if r < 0: lost[a[i]['iso']] += max(a[i]['tot'], 0)
print(lost.most_common(15))

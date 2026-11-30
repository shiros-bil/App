# region GDP/pop 2020: Kummu et al. 2025 ADM2 GDP & population shares (GADM 4.1), scaled per country to
# World Bank 2020 totals (current USD, population); a few countries/territories from other 2020 sources
import json, csv, pickle, collections, math
from shapely.strtree import STRtree
regs = pickle.load(open('reg.pkl', 'rb'))
geoms = [g for _, g in regs]
tree = STRtree(geoms)
oldp = [max(p.get('p', 0), 0) for p, _ in regs]
def garea(g):
    if g is None or g.is_empty: return 0.0
    c = math.cos(math.radians(g.centroid.y))
    return g.area * max(c, 0.05)
rarea = [garea(g) for g in geoms]
dens = [oldp[i] / rarea[i] if rarea[i] > 0 else 0 for i in range(len(regs))]
polys = pickle.load(open('adm2poly.pkl', 'rb'))
a = json.load(open('../adm2.json'))
pt = {(x['iso'], x['n1'], x['name'], x['tot'], x['pc']): (x['lon'], x['lat']) for x in a}
assign_pt = json.load(open('assign.json'))
keys = [(x['iso'], x['n1'], x['name'], x['tot'], x['pc']) for x in a]

# country groups: territories inside another country's national accounts
MERGE = {'REU': 'FRA', 'GLP': 'FRA', 'MTQ': 'FRA', 'GUF': 'FRA', 'MYT': 'FRA', 'ALA': 'FIN', 'SJM': 'NOR', 'XKO': 'XKX',
         'Z01': 'IND', 'Z04': 'IND', 'Z05': 'IND', 'Z07': 'IND', 'Z09': 'IND', 'Z02': 'CHN', 'Z03': 'CHN', 'Z08': 'CHN', 'Z06': 'PAK'}
N1 = {('CHN', 'HongKong'): 'HKG', ('CHN', 'Macau'): 'MAC'}
def cg(k): return N1.get((k[0], k[1])) or MERGE.get(k[0], k[0])
gdp = {r['Country Code']: float(r['Value']) for r in csv.DictReader(open('../wb/gdp.csv')) if r['Year'] == '2020'}
pop = {r['Country Code']: float(r['Value']) for r in csv.DictReader(open('../wb/population.csv')) if r['Year'] == '2020'}
# 2020, USD / people: national statistics, IMF WEO, UN estimates (WB has no 2020 figure for these)
SUP = {
    'TWN': (673.2e9, 23.56e6), 'PRK': (16.0e9, None), 'SSD': (4.0e9, None), 'ERI': (2.07e9, None), 'YEM': (18.8e9, None),
    'ESH': (0.9e9, 0.597e6), 'GIB': (3.0e9, None), 'VGB': (1.0e9, None), 'GGY': (3.4e9, 63.3e3), 'JEY': (6.0e9, 103.0e3),
    'AIA': (0.27e9, 15.0e3), 'BLM': (0.40e9, 10.1e3), 'MAF': (0.6e9, None), 'MSR': (0.065e9, 4.5e3), 'SPM': (0.26e9, 5.9e3),
    'WLF': (0.2e9, 11.2e3), 'SHN': (0.04e9, 5.6e3), 'FLK': (0.25e9, 3.5e3), 'NFK': (0.05e9, 1.7e3), 'COK': (0.3e9, 17.5e3),
    'NIU': (0.01e9, 1.6e3), 'TKL': (0.01e9, 1.4e3), 'PCN': (0.0, 50), 'CCK': (0.0, 600), 'CXR': (0.0, 1.8e3), 'VAT': (0.0, 800),
    'ZNC': (3.6e9, 0.38e6), 'XAD': (0.1e9, 15.7e3), 'BES': (0.5e9, 26.0e3), 'IOT': (0.0, 3.0e3), 'UMI': (0.0, 300),
    'ATA': (0.0, 0), 'ATF': (0.0, 0), 'BVT': (0.0, 0), 'HMD': (0.0, 0), 'SGS': (0.0, 0), 'XCA': (0.0, 0), 'XCL': (0.0, 0),
    'XPI': (0.0, 0), 'XSP': (0.0, 0),
}
def nat_tot(c):
    g = gdp.get(c); p = pop.get(c)
    if c in SUP:
        sg, sp = SUP[c]
        if g is None: g = sg
        if p is None: p = sp
    return g, p
try:
    F20 = json.load(open('f2020.json'))
except Exception:
    F20 = {}
# raw shares per ADM2
grp = collections.defaultdict(list)
for i, k in enumerate(keys):
    grp[cg(k)].append(i)
val = [(0.0, 0.0)] * len(keys)
missing = []
for c, idx in grp.items():
    G, P = nat_tot(c)
    if G is None or P is None:
        missing.append(c); G = G or 0.0; P = P or 0.0
    # 2020 GDP of the district: its 2022 total x (GDP per capita 2020 / 2022) from the Kummu tables (f2020.py)
    rg = [max(a[i]['tot'], 0) * F20.get('|'.join(map(str, keys[i])), 1.0) if a[i]['pc'] > 0 else 0 for i in idx]
    rp = [a[i]['tot'] * 1e6 / a[i]['pc'] if a[i]['pc'] > 0 and a[i]['tot'] > 0 else 0 for i in idx]
    sg, sp = sum(rg), sum(rp)
    for j, i in enumerate(idx):
        # no usable ADM2 data in the whole country: equal shares
        fg = rg[j] / sg if sg > 0 else 1 / len(idx)
        fp = rp[j] / sp if sp > 0 else 1 / len(idx)
        val[i] = (G * fg, P * fp)
print('no national total:', missing)
# overlaps of every ADM2 with the game regions (boundary slivers dropped)
ov = {}
for i, k in enumerate(keys):
    poly = polys.get(k)
    ws = []
    if poly is not None and not poly.is_empty:
        for gi in tree.query(poly):
            ar = garea(poly.intersection(geoms[gi]))
            if ar > 0: ws.append((int(gi), ar))
    if ws:
        t = sum(w for _, w in ws)
        # a sliver: small for the district AND for the region (a small region fully inside stays)
        ws = [(gi, ar) for gi, ar in ws if ar / t >= 0.03 or ar / max(rarea[gi], 1e-12) >= 0.3] or ws
    ov[i] = ws
# pass 1: which country each region belongs to (the one covering most of it)
cover = [collections.Counter() for _ in regs]
for i, k in enumerate(keys):
    for gi, ar in ov[i]: cover[gi][cg(k)] += ar
    if not ov[i] and assign_pt[i] >= 0: cover[assign_pt[i]][cg(k)] += 1e-9
cof = [cover[i].most_common(1)[0][0] if cover[i] else None for i in range(len(regs))]
# pass 2: every ADM2 goes to the overlapping regions of its own country (no leaks across borders);
# mostly inside one region: all of it there; split: by area x the old population density
byc0 = collections.defaultdict(list)
for j, c in enumerate(cof):
    if c: byc0[c].append(j)
rg_ = [0.0] * len(regs); rp_ = [0.0] * len(regs)
lost = 0
for i, k in enumerate(keys):
    G, P = val[i]
    if G == 0 and P == 0: continue
    c = cg(k)
    ws = ov[i]
    own = [(gi, ar) for gi, ar in ws if cof[gi] == c]
    if not own and c in byc0:
        # outline mismatch: the nearest region of the same country
        from shapely.geometry import Point
        q = Point(pt[k])
        gi = min(byc0[c], key=lambda j: geoms[j].distance(q))
        own = [(gi, 1.0)]
    ws = own or ws
    if ws:
        t = sum(w for _, w in ws)
        top = max(ws, key=lambda q: q[1])
        # mostly in one region: all there, unless another region lies (mostly) inside it (an enclaved city)
        enclave = any(gi != top[0] and ar / max(rarea[gi], 1e-12) >= 0.5 for gi, ar in ws)
        if top[1] / t >= 0.7 and not enclave: ws = [top]; t = top[1]
        wd = [(gi, ar * (dens[gi] if ar / max(rarea[gi], 1e-12) >= 0.5 else min(dens[gi], dens[top[0]]))) for gi, ar in ws]  # inside regions: own density; fringes: not denser than the main region
        s_ = sum(w for _, w in wd)
        if s_ <= 0: wd = ws; s_ = t
        for gi, w in wd:
            rg_[gi] += G * w / s_; rp_[gi] += P * w / s_
    elif assign_pt[i] >= 0:
        rg_[assign_pt[i]] += G; rp_[assign_pt[i]] += P
    else:
        lost += G
print('lost gdp (USD)', lost)
# regions that got (almost) nothing although they are inhabited (tiny islands, outlines that do not match):
# their old share of the country's population, GDP at the country's average per person; the rest of the
# country gives that back proportionally, so national totals stay as they are
byk = collections.defaultdict(list)
for i, (p, _) in enumerate(regs): byk[p['k']].append(i)
fixed = 0
for k, idx in byk.items():
    P = sum(rp_[i] for i in idx); G = sum(rg_[i] for i in idx); O = sum(oldp[i] for i in idx)
    if P <= 0 or O <= 0: continue
    small = [i for i in idx if oldp[i] > 0 and rp_[i] < 0.05 * oldp[i] * P / O]
    if not small or len(small) == len(idx): continue
    addp = {i: oldp[i] * P / O for i in small}
    addg = {i: addp[i] * G / P for i in small}
    rest = [i for i in idx if i not in addp]
    rp0 = sum(rp_[i] for i in rest); rg0 = sum(rg_[i] for i in rest)
    kp = (rp0 - sum(addp.values()) + sum(rp_[i] for i in small)) / rp0
    kg = (rg0 - sum(addg.values()) + sum(rg_[i] for i in small)) / rg0 if rg0 > 0 else 1
    for i in rest: rp_[i] *= kp; rg_[i] *= kg
    for i in small: rp_[i] = addp[i]; rg_[i] = addg[i]
    fixed += len(small)
print('filled regions', fixed)
# population: the regional split derived from the gridded GDP (total / per capita) is not reliable (Japan
# comes out 137 M, Tokyo 21.6 M), so each region keeps its share of its country's population from the
# game's regional figures, scaled to the country's 2020 total
# regions nothing fed (tiny islands): the country most of their game nation's regions belong to
kc = collections.defaultdict(collections.Counter)
for i, (p, _) in enumerate(regs):
    if cof[i]: kc[p['k']][cof[i]] += 1
for i, (p, _) in enumerate(regs):
    if cof[i] is None and kc[p['k']]: cof[i] = kc[p['k']].most_common(1)[0][0]
byc = collections.defaultdict(list)
for i, c in enumerate(cof):
    if c: byc[c].append(i)
for c, idx in byc.items():
    G, P = nat_tot(c)
    O = sum(oldp[i] for i in idx)
    if P is None: continue
    if O > 0:
        for i in idx: rp_[i] = P * oldp[i] / O
    else:
        for i in idx: rp_[i] = P / len(idx)
for i, c in enumerate(cof):
    if c is None: rp_[i] = oldp[i]
json.dump({'g': rg_, 'p': rp_, 'c': cof}, open('regvals.json', 'w'))
print('world gdp', sum(rg_) / 1e12, 'T  pop', sum(rp_) / 1e9, 'B')

# final 2020 population of every region:
#  1. Meta HRSL (GADM ADM2, census-calibrated ~2020) where it covers the region;
#  2. official 2020 statistics (official.py) for Russia, China, Ukraine, Canada, Australia;
#  3. elsewhere the region's census-based share in the map data;
# then every country group is scaled to its World Bank 2020 total (as in build.py)
import json, pickle, collections, csv
from official import TABLES, RENAME, OVERRIDE
regs = pickle.load(open('reg.pkl', 'rb'))
v = json.load(open('regvals.json')); h = json.load(open('hrslvals.json'))
n = json.load(open('/home/user/App/geo/src/main/assets/nations.json'))
names = v.get('names') or [RENAME.get(i, p['n']) for i, (p, _) in enumerate(regs)]
oldp = [max(p.get('p', 0), 0) for p, _ in regs]
cof = v['c']
src_ = open('build.py').read()
ns = {'csv': csv, 'collections': collections, 'json': json}
exec(src_[src_.index('MERGE = {'):src_.index('# raw shares per ADM2')], ns)
nat_tot = ns['nat_tot']
raw = [None] * len(regs); how = [''] * len(regs)
# 2. official tables
for i, (p, _) in enumerate(regs):
    t = TABLES.get(n[p['k']]['e'])
    if t and names[i] in t[0]:
        raw[i] = t[0][names[i]] * t[1]; how[i] = 'official'
for i, (p, _) in enumerate(regs):
    o = OVERRIDE.get((n[p['k']]['e'], names[i]))
    if o: raw[i] = o; how[i] = 'official'
# DNR/LNR-held districts: their own 2020 estimates (the map's figures)
for i, (p, _) in enumerate(regs):
    if n[p['k']]['e'] in ('ДНР', 'ЛНР'): raw[i] = oldp[i]; how[i] = 'official'
# Wikidata: population with point in time 2020 (else 2019 / 2021), from national statistics offices
try:
    _w = json.load(open('wd2020.json'))['pop']
except Exception:
    _w = {}
for i in range(len(regs)):
    if raw[i] is None and str(i) in _w:
        raw[i] = _w[str(i)][0]; how[i] = 'wikidata-%d' % _w[str(i)][1]
# 1. HRSL
for i in range(len(regs)):
    if raw[i] is None and h['cov'][i] >= 0.5 and (h['p'][i] > 0.05 * oldp[i] or oldp[i] == 0):
        raw[i] = h['p'][i]; how[i] = 'hrsl'
# 3. the rest: census-based shares, put on the same scale as the measured regions of their country
byc = collections.defaultdict(list)
for i, c in enumerate(cof): byc[c].append(i)
for c, idx in byc.items():
    known = [i for i in idx if raw[i] is not None]
    k = (sum(raw[i] for i in known) / sum(oldp[i] for i in known)) if known and sum(oldp[i] for i in known) > 0 else 1.0
    for i in idx:
        if raw[i] is None: raw[i] = oldp[i] * k; how[i] = 'census-share'
# scale to the 2020 national totals
pop = [0.0] * len(regs)
for c, idx in byc.items():
    if c is None:
        for i in idx: pop[i] = raw[i]
        continue
    G, P = nat_tot(c)
    s = sum(raw[i] for i in idx)
    for i in idx: pop[i] = P * raw[i] / s if s > 0 and P else raw[i]
v['p'] = pop; v['how'] = how; v['names'] = names
json.dump(v, open('regvals.json', 'w'))
print(collections.Counter(how), sum(pop) / 1e9)

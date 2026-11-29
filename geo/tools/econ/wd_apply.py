# Wikidata 2020 figures for the regions: population (P1082) and nominal GDP (P2131) with point in time
# 2020 (else the nearest of 2019 / 2021). They go in as raw figures before the country is scaled to its
# World Bank 2020 total (pop2020.py / gdp_official.py priorities: official tables > Wikidata > HRSL/grid).
import json, collections
wd = json.load(open('wd.json')); qids = json.load(open('qids.json'))
def pick(rows, prop):
    best = None
    for p, amt, unit, t in rows:
        if p != prop or not t or amt <= 0: continue
        y = int(t[:4]); d = abs(y - 2020)
        if d > 1: continue
        if best is None or d < best[0]: best = (d, amt, unit, y)
    return best
pop = {}; gdp = {}
for i, q in enumerate(qids):
    if not q or q not in wd: continue
    a = pick(wd[q], 'pop')
    if a: pop[i] = (a[1], a[3])
    b = pick(wd[q], 'gdp')
    if b: gdp[i] = (b[1], b[2], b[3])
json.dump({'pop': pop, 'gdp': gdp}, open('wd2020.json', 'w'))
print('regions with 2019-21 population:', len(pop), 'exactly 2020:', sum(1 for x in pop.values() if x[1] == 2020))
print('regions with 2019-21 GDP:', len(gdp), 'units', collections.Counter(x[1] for x in gdp.values()).most_common(8))

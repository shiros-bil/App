# GDP 2020 / 2022 factor per ADM2 district from the Kummu et al. tables (Zenodo 16741980):
# district table (by name, the price-base ratio checked) > ADM1 table > national table
import csv, json, re, collections, statistics
from unidecode import unidecode
norm = lambda s: re.sub(r'[^a-z0-9]', '', unidecode(s or '').lower())
a = json.load(open('../adm2.json'))
key = lambda x: '|'.join(map(str, [x['iso'], x['n1'], x['name'], x['tot'], x['pc']]))
def fac(r):
    try:
        p20, p22 = float(r['2020']), float(r['2022'])
        return (p20, p22) if p22 > 0 else None
    except Exception: return None
idx = collections.defaultdict(list)
for r in csv.DictReader(open('../kz/tabulated_adm2_gdp_perCapita.csv')):
    v = fac(r)
    if v: idx[(r['iso3'], norm(r['NAME_2']))].append(v)
rat = collections.defaultdict(list)
for x in a:
    c = idx.get((x['iso'], norm(x['name'])))
    if c and len(c) == 1 and x['pc'] > 0: rat[x['iso']].append(x['pc'] / c[0][1])
rc = {k: statistics.median(v) for k, v in rat.items()}
a1 = {}
for r in csv.DictReader(open('../kz/tabulated_adm1_gdp_perCapita.csv')):
    v = fac(r)
    if v and r['Subnat'] not in ('', 'NA'): a1[(r['iso3'], norm(r['Subnat']))] = v[0] / v[1]
a0 = {}
for r in csv.DictReader(open('../kz/tabulated_adm0_gdp_perCapita.csv')):
    v = fac(r)
    if v: a0[r['iso3']] = v[0] / v[1]
F = {}; src = collections.Counter(); w = collections.Counter()
for x in a:
    k = key(x); fr = None
    c = idx.get((x['iso'], norm(x['name'])))
    if c and x['pc'] > 0 and x['iso'] in rc:
        best = min(c, key=lambda t: abs(t[1] * rc[x['iso']] - x['pc']))
        if abs(best[1] * rc[x['iso']] / x['pc'] - 1) < 0.15: fr = best[0] / best[1]; s = 'adm2'
    if fr is None and (x['iso'], norm(x['n1'])) in a1: fr = a1[(x['iso'], norm(x['n1']))]; s = 'adm1'
    if fr is None and x['iso'] in a0: fr = a0[x['iso']]; s = 'adm0'
    if fr is None: continue
    F[k] = fr; src[s] += 1; w[s] += max(x['tot'], 0)
t = sum(w.values())
print({s: (src[s], '%.1f%% GDP' % (w[s] / t * 100)) for s in src})
json.dump(F, open('f2020.json', 'w'))

import json, collections, sys
v = json.load(open('/tmp/claude-0/pipe/regvals.json'))
D = '/home/user/App/geo/src/main/assets/'
lo = json.load(open(D + 'world_lo.json'))
old = [g['properties'].get('p', 0) for g in lo['objects']['r']['geometries']]
pop = []; gdp = []
for i, p in enumerate(v['p']):
    q = int(round(p))
    if q == 0 and old[i] > 0 and v['g'][i] <= 0: q = old[i]   # stations, garrisons: keep the head count
    pop.append(q); gdp.append(round(v['g'][i] / 1e6, 2))      # GDP in millions of USD (as nations.json)
for f in ['world_lo.json', 'world_mid.json', 'world.json']:
    t = json.load(open(D + f))
    for i, g in enumerate(t['objects']['r']['geometries']):
        if v.get('names') and v['names'][i] is not None: g['properties']['n'] = v['names'][i]
        g['properties']['p'] = pop[i]
        g['properties']['g'] = gdp[i]
    json.dump(t, open(D + f, 'w'), ensure_ascii=False, separators=(',', ':'))
n = json.load(open(D + 'nations.json'))
P = collections.Counter(); G = collections.Counter(); C = collections.Counter()
for i, g in enumerate(lo['objects']['r']['geometries']):
    k = g['properties']['k']; P[k] += pop[i]; G[k] += gdp[i]; C[k] += 1
for k, x in enumerate(n):
    if C[k]:
        x['pop'] = int(P[k]); x['gdp'] = round(G[k], 1)
json.dump(n, open(D + 'nations.json', 'w'), ensure_ascii=False, separators=(',', ':'))
print('ok', sum(pop), sum(gdp))

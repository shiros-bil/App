import json, time, urllib.request, urllib.parse, sys
q = sorted(set(x for x in json.load(open('qids.json')) if x)) + sys.argv[1:]
out = {}
def run(s):
    for att in range(4):
        try:
            req = urllib.request.Request('https://query.wikidata.org/sparql?' + urllib.parse.urlencode({'query': s, 'format': 'json'}), headers={'User-Agent': 'geo-data-script/1.0'})
            return json.load(urllib.request.urlopen(req, timeout=90))['results']['bindings']
        except Exception as e:
            print('retry', e, flush=True); time.sleep(3 * (att + 1))
    return []
for k in range(0, len(q), 100):
    vals = ' '.join('wd:' + x for x in q[k:k + 100])
    for prop, key in (('P1082', 'pop'), ('P2131', 'gdp')):
        unit = "OPTIONAL { ?st psv:%s/wikibase:quantityUnit ?unit }" % prop if key == 'gdp' else ''
        s = f"SELECT ?it ?amt ?t ?unit WHERE {{ VALUES ?it {{ {vals} }} ?it p:{prop} ?st . ?st ps:{prop} ?amt . OPTIONAL {{ ?st pq:P585 ?t }} {unit} }}"
        for b in run(s):
            it = b['it']['value'].rsplit('/', 1)[1]
            try: a = float(b['amt']['value'])
            except Exception: continue
            out.setdefault(it, []).append([key, a, b.get('unit', {}).get('value', '').rsplit('/', 1)[-1], b.get('t', {}).get('value', '')[:10]])
    print(k, len(out), flush=True)
json.dump(out, open('wd.json', 'w'))
print('done items', len(out), flush=True)

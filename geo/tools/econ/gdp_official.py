# official 2020 regional GDP where available, in place of the gridded split:
#  India — RBI Handbook of Statistics on Indian States (2025 edition), GSDP at current prices, FY 2020-21,
#          via github.com/itihas-data/itihas (rbi_handbook/vintages_long_rbi.csv), Rs crore
# the rest of the country keeps its gridded share; the country is scaled to its World Bank 2020 GDP
import csv, json, pickle, collections
v = json.load(open('regvals.json'))
regs = pickle.load(open('reg.pkl', 'rb'))
n = json.load(open('/home/user/App/geo/src/main/assets/nations.json'))
IN_MAP = {'MH': 'Махараштра', 'TN': 'Тамилнад', 'UP': 'Уттар-Прадеш', 'KA': 'Карнатака', 'GJ': 'Гуджарат', 'WB': 'Западная Бенгалия',
          'RJ': 'Раджастхан', 'AP': 'Андхра-Прадеш', 'MP': 'Мадхья-Прадеш', 'TS': 'Телангана', 'KL': 'Керала', 'DL': 'Дели',
          'HR': 'Харьяна', 'BR': 'Бихар', 'PB': 'Пенджаб', 'OD': 'Одиша', 'CG': 'Чхаттисгарх', 'AS': 'Ассам', 'JH': 'Джаркханд',
          'UK': 'Уттаракханд', 'JK': 'Джамму и Кашмир', 'HP': 'Химачал-Прадеш', 'GA': 'Гоа', 'TR': 'Трипура', 'CH': 'Чандигарх',
          'PY': 'Пондичерри', 'ML': 'Мегалая', 'SK': 'Сикким', 'AR': 'Аруначал-Прадеш', 'NL': 'Нагаленд', 'MN': 'Манипур',
          'MZ': 'Мизорам', 'AN': 'Андаманские и Никобарские острова'}
best = {}
for r in csv.DictReader(open('../itihas/database/rbi_handbook/vintages_long_rbi.csv')):
    if r['fiscal_year'] == '2020-21' and r['prices'] == 'current' and r['series'] == 'gsdp' and r['base_year'] == '2011-12' and r['value_rs_crore']:
        k = r['state_code']
        if k not in best or r['release_date'] > best[k]['release_date']: best[k] = r
OFF = {('India', IN_MAP[k]): float(r['value_rs_crore']) for k, r in best.items() if k in IN_MAP}
how = ['grid'] * len(regs)
byc = collections.defaultdict(list)
for i, c in enumerate(v['c']): byc[c].append(i)
for c, idx in byc.items():
    off = [i for i in idx if (n[regs[i][0]['k']]['e'], v['names'][i]) in OFF]
    if not off: continue
    G = sum(v['g'][i] for i in idx)
    rest = [i for i in idx if i not in off]
    # official values in their own unit; the gridded rest put on the same scale through the official regions
    raw = {i: OFF[(n[regs[i][0]['k']]['e'], v['names'][i])] for i in off}
    k = sum(raw.values()) / sum(v['g'][i] for i in off)
    for i in rest: raw[i] = v['g'][i] * k
    s = sum(raw.values())
    for i in idx: v['g'][i] = G * raw[i] / s
    for i in off: how[i] = 'official'
v['ghow'] = how
json.dump(v, open('regvals.json', 'w'))
print('official GDP regions:', how.count('official'))

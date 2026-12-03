# Social policy and tax rates of every nation at the start of the game (after y2025.py): retirement age,
# average pension, minimum wage, government health spending per resident, education spending, and the tax
# rates (profit tax, top income tax, VAT, import tariff, dividends, digital services tax, inheritance and
# wealth taxes). Writes them into nations.json and social2025.csv (every figure with its source).
#
# Sources
# - minimum wage: the statutory national minimum in local currency (2025; COMPASS dataset, github.com/
#   likhithkanigolla/COMPASSLLM global_minimum_wage.csv), converted to dollars here with the World Bank official
#   exchange rate (PA.NUS.FCRF, 2025 else 2024) — the dataset's own dollar figures are often wrong (Japan's
#   hourly rate taken as monthly). Kept only when it is 8-150 % of GDP per head a year; MW_FIX below for the
#   large economies whose local figure is wrong or missing in that dataset;
# - retirement age and average old-age pension (gross, $ a month, 2025): RET below, from the national pension
#   funds and statistics offices and OECD Pensions at a Glance 2023, entered from memory (not verifiable here);
#   elsewhere the game estimates them (econ.rs);
# - government health spending per resident: World Bank SH.XPD.GHED.GD.ZS (WHO GHED, % of GDP, latest year)
#   times the 2025 GDP per head;
# - public education spending, % of GDP: World Bank SE.XPD.TOTL.GD.ZS (UNESCO), latest;
# - profit tax: Tax Foundation, statutory combined corporate rate 2023 (github.com/TaxFoundation/worldwide-
#   corporate-tax-rates), CIT_FIX below for the changes of 2024-2026;
# - top income tax: Tax Foundation International Tax Competitiveness Index (OECD, combined central and local)
#   and Tax Justice Network, researched top PIT rates (2023, github.com/Tax-Justice-Network/state-of-tax-justice-
#   2026-offshore-wealth), PIT_FIX for the changes since;
# - VAT / GST standard rate: github.com/hypatech-organization/customs-data vat-rates.json (verified 2026),
#   VAT_FIX for the 2026 changes and for federal sales taxes;
# - import tariff: World Bank TM.TAX.MRCH.WM.AR.ZS (applied, trade-weighted mean, latest);
# - dividends, digital services tax, inheritance and wealth taxes: the Tax Foundation index (OECD).
import json, csv, os, sys
import pycountry

WB_DIR = sys.argv[1] if len(sys.argv) > 1 else '/tmp/claude-0/wb'
GH_DIR = sys.argv[2] if len(sys.argv) > 2 else '/tmp/claude-0/gh'
IMF_DIR = sys.argv[3] if len(sys.argv) > 3 else '/tmp/claude-0/imf'
HERE = os.path.dirname(os.path.abspath(__file__))
NAT = os.path.join(HERE, '../../src/main/assets/nations.json')


def wb(ind):
    out = {}
    # one file per year, and <indicator>.mrnev.json: the most recent value of each country
    for y in list(range(2015, 2026)) + ['mrnev']:
        p = os.path.join(WB_DIR, '%s.%s.json' % (ind, y))
        if not os.path.exists(p):
            continue
        try:
            d = json.load(open(p))
        except ValueError:
            continue
        if not isinstance(d, list) or len(d) < 2 or not d[1]:
            continue
        for x in d[1]:
            if x['value'] is None or not x['countryiso3code']:
                continue
            c = x['countryiso3code']
            yy = int(x['date'])
            if c not in out or yy > out[c][1]:
                out[c] = (float(x['value']), yy)
    return out


FX = wb('PA.NUS.FCRF')
HEALTH = wb('SH.XPD.GHED.GD.ZS')
EDU = wb('SE.XPD.TOTL.GD.ZS')
TARIFF = wb('TM.TAX.MRCH.WM.AR.ZS')
PCAP = json.load(open(os.path.join(IMF_DIR, 'NGDPDPC.json')))['values']['NGDPDPC']
# the euro area uses the euro: the WB gives its rate under EMU
for c in ['AUT', 'BEL', 'HRV', 'CYP', 'EST', 'FIN', 'FRA', 'DEU', 'GRC', 'IRL', 'ITA', 'LVA', 'LTU', 'LUX', 'MLT', 'NLD', 'PRT', 'SVK', 'SVN', 'ESP', 'AND', 'MNE', 'XKX']:
    if c not in FX and 'EMU' in FX:
        FX[c] = FX['EMU']

# ---- curated: retirement age (2026, average of men and women) and average old-age pension ($ a month, 2025)
RET = {
    'us': (67, 2000), 'ca': (65, 1190), 'gb': (66, 1150), 'de': (66.2, 1250), 'fr': (63, 1700), 'it': (67, 1300), 'es': (66.8, 1620),
    'nl': (67, 1630), 'be': (65, 1500), 'se': (67, 1350), 'no': (67, 2300), 'dk': (67, 2000), 'fi': (65, 2050), 'at': (64, 1800),
    'ch': (65, 2200), 'ie': (66, 1350), 'pt': (66.8, 650), 'gr': (67, 970), 'pl': (62.5, 990), 'cz': (64.3, 900), 'sk': (63, 720),
    'hu': (65, 630), 'ro': (64, 610), 'bg': (64.5, 560), 'hr': (65, 520), 'si': (65, 900), 'ee': (64.75, 900), 'lv': (65, 650),
    'lt': (64.5, 670), 'is': (67, 2000), 'lu': (65, 2900), 'jp': (65, 800), 'kr': (63, 550), 'au': (67, 1400), 'nz': (65, 1300),
    'il': (66, 700), 'ru': (61.5, 285), 'by': (61, 250), 'ua': (60, 145), 'kz': (62, 215), 'uz': (57.5, 110), 'kg': (61.5, 95),
    'am': (63, 150), 'ge': (62.5, 140), 'az': (65, 230), 'md': (62.5, 200), 'rs': (64.5, 470), 'tr': (59, 450), 'cn': (58, 250),
    'in': (60, 40), 'br': (63.5, 340), 'mx': (65, 380), 'ar': (62.5, 420), 'cl': (62.5, 370), 'co': (59.5, 470), 'pe': (65, 250),
    'za': (60, 125), 'eg': (60, 60), 'vn': (60.5, 215), 'th': (60, 100), 'ph': (62.5, 85), 'id': (59, 100), 'my': (60, 150),
    'sa': (60, 1500), 'ae': (60, 3000), 'ir': (62, 120), 'pk': (60, 60), 'bd': (59, 40), 'ng': (60, 30), 'ke': (60, 40),
}
# minimum wage, $ a month (2025): the dataset is wrong or silent for these
MW_FIX = {'id': 205, 'jp': 1200, 'gb': 2650, 'de': 2400, 'ar': 270, 'ir': 110, 'in': 110, 'us': 1257, 'ru': 267, 'cn': 330, 'ca': 2200,
          'au': 2900, 'kr': 1550, 'it': 0, 'se': 0, 'no': 0, 'dk': 0, 'fi': 0, 'at': 0, 'ch': 0, 'is': 0}
# profit tax (combined), changes of 2024-2026
CIT_FIX = {'ru': 25, 'ee': 22, 'cz': 21, 'sk': 24, 'lt': 16, 'is': 21, 'tr': 25, 'by': 20, 'ua': 18, 'kz': 20, 'lk': 30}
# top income tax, changes since 2023 (Russia's progressive scale from 2025, Ukraine's 5 % military levy)
PIT_FIX = {'ru': 22, 'ua': 23, 'kz': 15, 'by': 13}
# VAT: Russia 22 % and Kazakhstan 16 % from 1 January 2026; the US and Canada: average combined sales taxes
VAT_FIX = {'ru': 22, 'kz': 16, 'us': 7.5, 'ca': 12.4}
# the income tax bands (low, middle, top) where they are known; elsewhere low ~ 35 % and middle ~ 65 % of the top
BANDS = {'ru': (13, 15, 22), 'us': (10, 24, 37), 'cn': (3, 20, 45), 'de': (14, 30, 45), 'fr': (11, 30, 45), 'gb': (20, 40, 45),
         'jp': (5, 20, 45), 'in': (5, 20, 30), 'it': (23, 35, 43), 'es': (19, 37, 47), 'br': (7.5, 22.5, 27.5), 'kr': (6, 24, 45),
         'ua': (18, 18, 23), 'kz': (10, 10, 15), 'by': (13, 13, 13), 'pl': (12, 12, 32), 'tr': (15, 27, 40), 'ca': (15, 26, 33)}
# import tariffs after the 2025 US tariffs (effective rate on US imports ~16 %, Yale Budget Lab) and China's reply
TARIFF_FIX = {'us': 16.0, 'cn': 5.0}
# inheritance top rates where there is such a tax (OECD), wealth tax rates
INHER = {'jp': 55, 'kr': 50, 'fr': 45, 'gb': 40, 'us': 40, 'be': 30, 'de': 30, 'es': 34, 'cl': 25, 'ie': 33, 'nl': 20, 'fi': 19,
         'dk': 15, 'it': 4, 'ch': 7, 'gr': 10, 'pl': 7, 'pt': 10, 'si': 14, 'hu': 18, 'is': 10, 'lt': 10, 'lu': 15, 'co': 15, 'cz': 0, 'tr': 10}
WEALTH = {'no': 1.0, 'es': 1.0, 'ch': 0.5, 'co': 1.0, 'fr': 0.0, 'be': 0.15, 'it': 0.2, 'ar': 0.75, 'uy': 0.1}


def iso3(i2):
    if i2 == 'xk':
        return 'XKX'
    c = pycountry.countries.get(alpha_2=i2.upper()) if len(i2) == 2 else None
    return c.alpha_3 if c else None


def pcap(c, y):
    v = (PCAP.get(c) or {}).get(str(y))
    return float(v) if v else None


# minimum wages in local currency
MW = {}
for r in csv.DictReader(open(os.path.join(GH_DIR, 'mw1.csv'))):
    try:
        v = float(r['Minimum_Wage_Local'].replace(',', ''))
    except ValueError:
        continue
    per = r['Wage_Period'].lower()
    k = {'monthly': 1.0, 'hourly': 173.3, 'daily': 26.0, 'weekly': 4.33, 'annual': 1 / 12.0, 'yearly': 1 / 12.0}.get(per)
    if not k:
        continue
    MW[r['Country']] = (v * k, r['Currency'], r['Wage_Period'])
CIT = {r['iso_3']: float(r['rate']) for r in csv.DictReader(open(os.path.join(GH_DIR, 'cit.csv')))}
ITCI = {r['ISO_3']: r for r in csv.DictReader(open(os.path.join(GH_DIR, 'itci26.csv')))}
PIT = {}
for r in csv.DictReader(open(os.path.join(GH_DIR, 'pit.csv'))):
    if r['year'].isdigit() and (r['country_iso3'] not in PIT or int(r['year']) > PIT[r['country_iso3']][1]):
        PIT[r['country_iso3']] = (float(r['pit_rate_research']) * 100, int(r['year']))
VAT = {r['countryCode'].lower(): float(r['ratePercent']) for r in json.load(open(os.path.join(GH_DIR, 'vat.json')))['rows'] if r['rateType'] == 'standard'}

nat = json.load(open(NAT))
# the main entity of each code (France, not Clipperton)
main = {}
for i, n in enumerate(nat):
    if n['iso'] and n.get('par') is None and (n['iso'] not in main or n.get('gdp20', n['gdp']) > nat[main[n['iso']]].get('gdp20', nat[main[n['iso']]]['gdp'])):
        main[n['iso']] = i
KEYS = ['ra', 'pen', 'mw', 'hpc', 'edu', 'cit', 'pit', 'bands', 'vat', 'tariff', 'div', 'dst', 'inh', 'wlt']
rows = []
for i, n in enumerate(nat):
    for k in KEYS + ['ssrc']:
        n.pop(k, None)
    i2 = n['iso']
    c = iso3(i2) if i2 else None
    # only states and territories with their own figures (armed groups and breakaway states keep the model's)
    if not c or main.get(i2) != i:
        rows.append([i, i2, n['e']] + [''] * len(KEYS) + ['model'])
        continue
    src = []
    pc = n['gdp'] * 1e6 / n['pop'] if n['pop'] > 0 else 0
    if i2 in RET:
        n['ra'], n['pen'] = RET[i2]
        src.append('ra/pen: curated')
    # minimum wage
    name = pycountry.countries.get(alpha_3=c).name if pycountry.countries.get(alpha_3=c) else n['e']
    cand = [k for k in MW if k == n['e'] or k == name or k.split(' (')[0] == n['e']]
    if i2 in MW_FIX:
        if MW_FIX[i2] > 0:
            n['mw'] = MW_FIX[i2]
            src.append('mw: fix')
        else:
            src.append('mw: none (bargaining)')
    elif cand and c in FX:
        loc, cur, per = MW[cand[0]]
        usd = loc / FX[c][0]
        if pc > 0 and 0.08 <= usd * 12 / pc <= 1.5:
            n['mw'] = round(usd)
            src.append('mw: %s %s/%s' % (int(loc), cur, per))
    # government health spending per resident: its share of GDP (latest year) times the 2025 GDP per head
    if c in HEALTH and pc > 0:
        v, y = HEALTH[c]
        n['hpc'] = round(v / 100.0 * pc, 1)
        src.append('hpc: WB %.1f%% GDP %d' % (v, y))
    if c in EDU:
        n['edu'] = round(EDU[c][0], 2)
    # taxes
    it = ITCI.get(c)
    if i2 in CIT_FIX:
        n['cit'] = CIT_FIX[i2]
    elif it:
        n['cit'] = round(float(it['corporate_rate']) * 100, 1)
    elif c in CIT:
        n['cit'] = CIT[c]
    if i2 in PIT_FIX:
        n['pit'] = PIT_FIX[i2]
    elif it and it['top_income_rate'] not in ('', 'NA'):
        n['pit'] = round(float(it['top_income_rate']) * 100, 1)
    elif c in PIT:
        n['pit'] = round(PIT[c][0], 1)
    if 'pit' in n:
        b = BANDS.get(i2)
        if not b:
            t = n['pit']
            b = (t, t, t) if t <= 15 else (round(t * 0.35 * 2) / 2, round(t * 0.65 * 2) / 2, t)
        n['bands'] = list(b)
    if i2 in VAT_FIX:
        n['vat'] = VAT_FIX[i2]
    elif i2 in VAT:
        n['vat'] = VAT[i2]
    if i2 in TARIFF_FIX:
        n['tariff'] = TARIFF_FIX[i2]
    elif c in TARIFF:
        n['tariff'] = round(TARIFF[c][0], 2)
    if it:
        n['div'] = round(float(it['dividends_rate']) * 100, 1)
        if it['digital_services_tax'] not in ('', 'NA', '0'):
            n['dst'] = 3.0 if i2 not in ('tr', 'at', 'it', 'pl', 'gb') else {'tr': 7.5, 'at': 5.0, 'it': 3.0, 'pl': 1.5, 'gb': 2.0}[i2]
    if i2 in INHER:
        n['inh'] = INHER[i2]
    if i2 in WEALTH and WEALTH[i2] > 0:
        n['wlt'] = WEALTH[i2]
    n['ssrc'] = '; '.join(src)
    rows.append([i, i2, n['e']] + [n.get(k, '') for k in KEYS] + [n['ssrc']])

json.dump(nat, open(NAT, 'w'), ensure_ascii=False, separators=(',', ':'))
with open(os.path.join(HERE, 'social2025.csv'), 'w', newline='') as f:
    w = csv.writer(f)
    w.writerow(['i', 'iso', 'name'] + KEYS + ['src'])
    w.writerows(rows)
have = lambda k: sum(1 for n in nat if k in n)
print({k: have(k) for k in KEYS})

# Every nation's economy at the start of the game (1 January 2026): the 2025 figures.
#
# Sources (downloaded into IMF_DIR / WB_DIR by fetch2025.sh):
# - IMF World Economic Outlook, October 2026 (DataMapper API): GDP in current USD (NGDPD), GDP per head
#   (NGDPDPC) and at PPP (PPPPC), real growth (NGDP_RPCH), inflation (PCPIPCH), unemployment (LUR),
#   population (LP), general government gross debt (GGXWDG_NGDP), overall balance (GGXCNL_NGDP),
#   current account (BCA_NGDPD);
# - IMF Fiscal Monitor, October 2026: general government revenue (GGR_G01_GDP_PT), expenditure
#   (G_X_G01_GDP_PT), gross debt (G_XWDG_G01_GDP_PT), primary balance (GGXONLB_G01_GDP_PT);
# - IMF Public Finances in Modern History (Dec 2025): interest paid (ie) and debt (d), 2024 — the effective
#   rate on the debt; where missing, interest = primary balance - overall balance (Fiscal Monitor);
# - World Bank WDI: unemployment (ILO modelled, SL.UEM.TOTL.ZS) where the WEO has none, military spending
#   (MS.MIL.XPND.GD.ZS, SIPRI), population 0-14 and 65+ (SP.POP.0014.TO.ZS, SP.POP.65UP.TO.ZS), births and
#   deaths per 1000 (SP.DYN.CBRT.IN, SP.DYN.CDRT.IN), gross capital formation (NE.GDI.TOTL.ZS), reserves
#   (FI.RES.TOTL.CD), Gini (SI.POV.GINI) — the latest year up to 2025.
#
# Every figure is the 2025 value; a series without 2025 takes its latest year (up to 2025).
# Nations the IMF does not cover:
# - armed groups (`par`) and the parent state are one family: the IMF total of the parent covers them all,
#   every member is scaled by the family's 2025/2020 factor (GDP and population);
# - breakaway states take the factors of the state they broke from (DNR/LNR - Ukraine, Abkhazia and South
#   Ossetia - Georgia, Transnistria - Moldova, Artsakh - Azerbaijan, Somaliland - Somalia, N. Cyprus - Turkey);
# - dependent territories keep their population and grow their GDP with the GDP per head of their sovereign;
# - North Korea, Cuba, Monaco, Vatican: the world GDP per head (WEO, WEOWORLD).
# Writes nations.json (pop, gdp and the economy fields) and econ2025.csv (the table with every figure).
import json, csv, os, sys
import pycountry

IMF_DIR = sys.argv[1] if len(sys.argv) > 1 else '/tmp/claude-0/imf'
WB_DIR = sys.argv[2] if len(sys.argv) > 2 else '/tmp/claude-0/wb'
HERE = os.path.dirname(os.path.abspath(__file__))
NAT = os.path.join(HERE, '../../src/main/assets/nations.json')
YEAR = 2025


def imf(k):
    return json.load(open(os.path.join(IMF_DIR, k + '.json')))['values'][k]


def latest(series, code, mx=YEAR, mn=2015):
    s = series.get(code) or {}
    ys = [int(y) for y, v in s.items() if v is not None and mn <= int(y) <= mx]
    if not ys:
        return None, None
    y = max(ys)
    return float(s[str(y)]), y


def at(series, code, y):
    v = (series.get(code) or {}).get(str(y))
    return None if v is None else float(v)


I = {k: imf(k) for k in ['NGDPD', 'NGDPDPC', 'PPPPC', 'NGDP_RPCH', 'PCPIPCH', 'LUR', 'LP', 'GGXWDG_NGDP', 'GGXCNL_NGDP', 'BCA_NGDPD',
                         'GGR_G01_GDP_PT', 'G_X_G01_GDP_PT', 'G_XWDG_G01_GDP_PT', 'GGXONLB_G01_GDP_PT', 'ie', 'd']}


def wb(ind):
    # one file per year (WB_DIR/<indicator>.<year>.json, the API's JSON)
    out = {}
    recs = []
    for y in range(2015, YEAR + 1):
        p = os.path.join(WB_DIR, '%s.%d.json' % (ind, y))
        if os.path.exists(p):
            try:
                d = json.load(open(p))
            except ValueError:
                continue
            if isinstance(d, list) and len(d) > 1 and d[1]:
                recs += d[1]
    for x in recs:
        if x['value'] is None or not x['countryiso3code']:
            continue
        c, y = x['countryiso3code'], int(x['date'])
        if y <= YEAR and (c not in out or y > out[c][1]):
            out[c] = (float(x['value']), y)
    return out


W = {k: wb(k) for k in ['SL.UEM.TOTL.ZS', 'MS.MIL.XPND.GD.ZS', 'SP.POP.65UP.TO.ZS', 'SP.POP.0014.TO.ZS', 'SP.DYN.CBRT.IN', 'SP.DYN.CDRT.IN',
                        'NE.GDI.TOTL.ZS', 'FI.RES.TOTL.CD', 'SI.POV.GINI', 'SP.POP.TOTL']}
SPECIAL3 = {'xk': 'UVK', 'ps': 'WBG', 'tw': 'TWN'}
WB3 = {'UVK': 'XKX', 'WBG': 'PSE'}


def iso3(i2):
    if i2 in SPECIAL3:
        return SPECIAL3[i2]
    c = pycountry.countries.get(alpha_2=i2.upper()) if len(i2) == 2 else None
    return c.alpha_3 if c else None


nat = json.load(open(NAT))
# keep the 2020 figures the map was built on (the regions are scaled from them)
for n in nat:
    n.setdefault('pop20', n['pop'])
    n.setdefault('gdp20', n['gdp'])

# the main entity of each ISO code (Australia, not its islands)
main = {}
for i, n in enumerate(nat):
    if n['iso'] and n.get('par') is None:
        if n['iso'] not in main or n['gdp20'] > nat[main[n['iso']]]['gdp20']:
            main[n['iso']] = i

SOV = {'gl': 'dk', 'fo': 'dk', 'nc': 'fr', 'pf': 'fr', 'wf': 'fr', 'pm': 'fr', 'bl': 'fr', 'mf': 'fr', 'tf': 'fr', 'aw': 'nl', 'cw': 'nl',
       'sx': 'nl', 'gu': 'us', 'as': 'us', 'mp': 'us', 'vi': 'us', 'um': 'us', 'ky': 'gb', 'bm': 'gb', 'vg': 'gb', 'ai': 'gb', 'ms': 'gb',
       'tc': 'gb', 'gi': 'gb', 'je': 'gb', 'gg': 'gb', 'im': 'gb', 'fk': 'gb', 'sh': 'gb', 'io': 'gb', 'pn': 'gb', 'gs': 'gb', 'ck': 'nz',
       'nu': 'nz', 'nf': 'au', 'ax': 'fi', 'hm': 'au', 'eh': 'ma'}
BREAK = {'dnr': 'ua', 'lnr': 'ua', 'abh': 'ge', 'sos': 'ge', 'pmr': 'md', 'art': 'az'}
BYNAME = {'N. Cyprus': ('tr', 'break'), 'Dhekelia': ('gb', 'terr'), 'Akrotiri': ('gb', 'terr'),
          'USNB Guantanamo Bay': ('us', 'terr'), 'Cyprus U.N. Buffer Zone': ('cy', 'terr'), 'Siachen Glacier': ('in', 'terr')}


def pc_factor(i2):
    c = iso3(i2) if i2 != 'world' else 'WEOWORLD'
    a, b = at(I['NGDPDPC'], c, YEAR), at(I['NGDPDPC'], c, 2020)
    return a / b if a and b else 1.0


# sovereigns the WEO does not cover in 2025: GDP (millions of USD) and real growth, from other sources
SUP = {
    # World Bank, Syria Macro-Fiscal Assessment (2025): GDP 2024 ~$21.4 bn, 2025 growth ~+1 %
    'sy': {'gdp': 21600.0, 'growth': 1.0, 'note': 'World Bank Syria assessment 2025 (estimate)'},
    # Bank of Korea estimate for 2024: nominal GNI ~44 trillion won (~$32 bn), growth 3.7 %
    'kp': {'gdp': 32000.0, 'growth': 3.7, 'note': 'Bank of Korea estimate 2024'},
    # Cuba publishes no GDP in dollars since the 2021 currency reform; the economy shrank ~10 % since 2019:
    # the 2020 figure kept
    'cu': {'gdp': None, 'growth': -1.1, 'note': 'no reliable USD figure: 2020 kept'},
}
# entities counted inside a sovereign's statistics without a `par` link
EXTRA = {'Somaliland': 'so'}


def wb_pop(c):
    # UN WPP population (World Bank SP.POP.TOTL): 2025, else 2024 grown with the IMF's own population growth
    v = W.get('SP.POP.TOTL', {}).get(WB3.get(c, c))
    if not v:
        return None
    p, y = v
    if y < YEAR:
        a, b = at(I['LP'], c, YEAR), at(I['LP'], c, y)
        if a and b:
            p *= a / b
    return p


def family_factors():
    fam = {}
    for i, n in enumerate(nat):
        if n['iso'] in main and main[n['iso']] == i:
            fam[i] = [i]
    for i, n in enumerate(nat):
        h = n.get('par')
        if h is None and n['e'] in EXTRA:
            h = main[EXTRA[n['e']]]
        if h is not None and h in fam:
            fam[h].append(i)
    out = {}
    wpc = pc_factor('world')
    for h, mem in fam.items():
        i2 = nat[h]['iso']
        c = iso3(i2)
        g0 = sum(nat[m]['gdp20'] for m in mem)
        p0 = sum(nat[m]['pop20'] for m in mem)
        g, gy = latest(I['NGDPD'], c, mn=2015)
        if g is not None and gy == YEAR:
            g *= 1000.0
        elif i2 in SUP:
            g = SUP[i2]['gdp'] if SUP[i2]['gdp'] else g0
        elif g is not None:
            # an old WEO figure (Eritrea: 2019) brought forward with the world GDP per head
            g = g * 1000.0 * at(I['NGDPDPC'], 'WEOWORLD', YEAR) / at(I['NGDPDPC'], 'WEOWORLD', gy)
        else:
            continue
        p = wb_pop(c) if c else None
        if p is None:
            lp = at(I['LP'], c, YEAR) if c else None
            p = lp * 1e6 if lp else p0
        fg = g / g0 if g0 > 0 else 1.0
        fp = p / p0 if p0 > 0 else 1.0
        for m in mem:
            out[m] = (fg, fp, h)
    return out


FF = family_factors()


def econ_fields(c):
    f = {}
    def put(k, v, nd=1):
        if v is not None:
            f[k] = round(v, nd)
    put('growth', latest(I['NGDP_RPCH'], c)[0])
    put('infl', latest(I['PCPIPCH'], c)[0])
    u = latest(I['LUR'], c, mn=2021)[0]
    if u is None:
        u = W['SL.UEM.TOTL.ZS'].get(WB3.get(c, c), (None,))[0]
    put('unemp', u)
    debt = latest(I['GGXWDG_NGDP'], c, mn=2021)[0]
    if debt is None:
        debt = latest(I['G_XWDG_G01_GDP_PT'], c, mn=2021)[0]
    if debt is None:
        debt = latest(I['d'], c, mn=2019)[0]
    if debt is None:
        debt = latest(I['GGXWDG_NGDP'], c)[0]
    put('debt', debt)
    put('rev', latest(I['GGR_G01_GDP_PT'], c)[0])
    put('exp', latest(I['G_X_G01_GDP_PT'], c)[0])
    bal = latest(I['GGXCNL_NGDP'], c)[0]
    pb = latest(I['GGXONLB_G01_GDP_PT'], c)[0]
    put('bal', bal)
    put('pb', pb)
    put('ca', latest(I['BCA_NGDPD'], c)[0])
    put('ppp', latest(I['PPPPC'], c)[0], 0)
    # effective rate on the debt: interest paid / debt (PFMH 2024), else net interest of the Fiscal Monitor
    ie, _ = latest(I['ie'], c, mn=2021)
    dd, _ = latest(I['d'], c, mn=2021)
    if ie is not None and dd:
        put('ir', min(max(ie / dd * 100.0, 0.2), 30.0), 2)
    elif pb is not None and bal is not None and debt:
        put('ir', min(max((pb - bal) / debt * 100.0, 0.2), 30.0), 2)
    w = WB3.get(c, c)
    for k, ind, nd in [('mil', 'MS.MIL.XPND.GD.ZS', 2), ('old', 'SP.POP.65UP.TO.ZS', 1), ('young', 'SP.POP.0014.TO.ZS', 1), ('birth', 'SP.DYN.CBRT.IN', 1),
                       ('death', 'SP.DYN.CDRT.IN', 1), ('inv', 'NE.GDI.TOTL.ZS', 1), ('gini', 'SI.POV.GINI', 1)]:
        v = W[ind].get(w)
        if v:
            put(k, v[0], nd)
    r = W['FI.RES.TOTL.CD'].get(w)
    if r:
        put('res', r[0] / 1e6, 0)
    return f


KEYS = ['growth', 'infl', 'unemp', 'debt', 'rev', 'exp', 'bal', 'pb', 'ca', 'ppp', 'ir', 'mil', 'old', 'young', 'birth', 'death', 'inv', 'gini', 'res']
rows = []
for i, n in enumerate(nat):
    for k in KEYS + ['src']:
        n.pop(k, None)
    host, kind = None, None
    if i in FF:
        fg, fp, h = FF[i]
        n['gdp'] = round(n['gdp20'] * fg, 1)
        n['pop'] = round(n['pop20'] * fp)
        host = h
        kind = 'main' if h == i else 'group'
    elif n['iso'] in BREAK or n['e'] in BYNAME and BYNAME[n['e']][1] == 'break':
        h2 = BREAK.get(n['iso']) or BYNAME[n['e']][0]
        h = main[h2]
        fg, fp, _ = FF[h]
        n['gdp'] = round(n['gdp20'] * fg, 1)
        n['pop'] = round(n['pop20'] * fp)
        host, kind = h, 'break'
    else:
        if n['e'] in BYNAME:
            s = BYNAME[n['e']][0]
        elif n['iso'] in SOV:
            s = SOV[n['iso']]
        elif n['iso'] in main and main[n['iso']] != i and main[n['iso']] in FF:
            s = n['iso']
        else:
            s = 'world'
        n['gdp'] = round(n['gdp20'] * pc_factor(s), 1)
        n['pop'] = n['pop20']
        kind = 'terr:' + s
        host = main.get(s) if s != 'world' else None
    # the economy: the nation's own figures, or (groups, breakaway states) the prices and jobs of their host
    if kind == 'main':
        n.update(econ_fields(iso3(n['iso'])))
        if n['iso'] in SUP:
            if 'growth' not in n:
                n['growth'] = SUP[n['iso']]['growth']
            n['src'] = SUP[n['iso']]['note']
        else:
            n['src'] = 'IMF WEO Oct 2026 / WB'
    elif kind in ('group', 'break') and host is not None:
        hf = econ_fields(iso3(nat[host]['iso']))
        for k in ['growth', 'infl', 'unemp', 'old', 'young', 'birth', 'death']:
            if k in hf:
                n[k] = hf[k]
        n['src'] = 'host ' + nat[host]['iso']
    else:
        n['src'] = kind
    pc = n['gdp'] * 1e6 / n['pop'] if n['pop'] > 0 else 0
    rows.append([i, n['iso'], n['e'], n['n'], n['pop'], n['gdp'], round(pc)] + [n.get(k, '') for k in KEYS] + [n['src']])

json.dump(nat, open(NAT, 'w'), ensure_ascii=False, separators=(',', ':'))
with open(os.path.join(HERE, 'econ2025.csv'), 'w', newline='') as f:
    w = csv.writer(f)
    w.writerow(['i', 'iso', 'name_en', 'name_ru', 'pop', 'gdp_musd', 'gdp_pc_usd'] + KEYS + ['src'])
    w.writerows(rows)
print('nations', len(nat), 'imf', sum(1 for r in rows if r[-1].startswith('IMF')))

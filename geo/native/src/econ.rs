// State economies of every nation: taxes, a budget by function (UN COFOG), public debt with a market interest
// rate, and a macro model: a Cobb-Douglas production function (capital, labour, human capital, productivity),
// an output gap driven by demand, inflation (Phillips), unemployment (Okun) and demography by age groups.
// The player sets the budget; the computer nations run a simple fiscal policy of their own. The computer
// nations' treasuries still fill the old way (their war chests), their GDP, population and debt follow the model.
//
// Calibration (real-world orders of magnitude):
// - spending by function, % of GDP: OECD average social protection ~13-16, health ~8-9, education ~5, economic
//   affairs (infrastructure) ~4, defence ~1.5-2.5, public order and administration ~4 (OECD Government at a Glance);
// - revenue: taxes and social contributions ~25-40 % of GDP; tax compliance falls with weak institutions;
// - interest: a sovereign pays ~2 % plus inflation, +3 bp per point of debt to GDP and ~25 bp per point of
//   deficit (Laubach 2009; CBO), a risk premium in unstable states and a steep one past ~90 % of GDP;
// - public investment multiplier ~0.2-0.6 short-run, larger when capital is scarce (IMF WP/17/217, World Bank
//   PRWP 10954); education acts slowly through human capital, science through technology;
// - Okun's law: each point of growth above trend cuts unemployment by about half a point;
// - poorer economies converge: they grow faster for the same policies;
// - production: Y = A · K^0.35 · (h·L)^0.65 (capital share ~0.35, Penn World Table), capital/output ~2.5-3.5,
//   depreciation 5 %/yr, private investment 15-40 % of GDP; human capital index 1.5-3.7 (PWT, Barro-Lee);
//   frontier productivity growth ~1 %/yr with catch-up for poorer economies;
// - demography (UN WPP orders): 0-14 / 15-64 / 65+ shares, birth and death rates per 1000 that fall with income
//   (and, for deaths, with health spending) and rise with age; pensions cost more as the population ages.
// Figures are in the game's money unit (millions of dollars) per year unless said otherwise.
use crate::sim::Sim;
use serde::{Deserialize, Serialize};

pub const NTAX: usize = 20;
pub const NSPEND: usize = 20;
// the seven functions of the macro model (COFOG groups); every spending line feeds one or more of them
pub const NGRP: usize = 7;

// taxes: name, base as a share of GDP (the mining tax: of the value of what is extracted), default rate (%),
// the most the player may set, how the base answers the rate (form and elasticity, see `base_resp`), and what
// it does.
//
// How a base shrinks under a higher rate, from the empirical literature (long run; the response builds up over
// ~1.5-3 years, `Budget::tlag`):
// - NET: the base follows the net-of-tax share, B ~ (1-t)^e: the elasticity of taxable income (Saez, Slemrod,
//   Giertz 2012, JEL: ~0.1 low earners, ~0.25 on average, 0.5-0.7 for the top 1 %; with the Pareto tail a~1.5
//   the top band acts as ~0.8, revenue peaks near 1/(1+e) ~ 55 %, Diamond-Saez); profits shift abroad and into
//   the shadow (Clausing 2007: the revenue-maximising profit tax ~33 % -> e~1.8 for big firms; de Mooij &
//   Ederveen 2008); dividends and gains (Chetty-Saez 2005: ~0.75); resource rent (IMF 2012, extractive regimes);
// - PRICE: a tax on a price, B ~ ((100+t0)/(100+t))^e: import demand (Broda-Weinstein 2006, Fajgelbaum et al.
//   2020: e~2.5-3, so tariffs peak near 40-50 %), excise with smuggling (Chaloupka; e~1.8), energy (Labandeira
//   et al. 2017: ~0.6 long run), tourism (Peng et al. 2015: ~1.5), luxury goods bought abroad (the US luxury tax
//   of 1991: e~2.5), VAT compliance falling as the rate climbs (Keen 2013, C-efficiency: e~1.5);
// - SEMI: a tax on a stock, B ~ exp(-e*(t-t0)) with t in %: reported wealth falls ~25-35 % per point of wealth
//   tax (Brulhart et al. 2022, Switzerland; Jakobsen et al. 2020, Denmark); house prices capitalise a property
//   tax (Oates 1969: ~6 % per point).
pub const NET: u8 = 0;
pub const PRICE: u8 = 1;
pub const SEMI: u8 = 2;
pub struct Tax {
    pub name: &'static str,
    pub base: f64,
    pub def: f64,
    pub max: f64,
    pub form: u8,
    pub el: f64,
    pub hint: &'static str,
}
pub const TAXES: [Tax; NTAX] = [
    Tax { name: "Подоходный: низкие доходы", base: 0.13, def: 10.0, max: 50.0, form: NET, el: 0.1, hint: "бьёт по бедным: стабильность" },
    Tax { name: "Подоходный: средние доходы", base: 0.17, def: 15.0, max: 55.0, form: NET, el: 0.25, hint: "основа бюджета" },
    Tax { name: "Подоходный: высокие доходы", base: 0.12, def: 20.0, max: 75.0, form: NET, el: 0.8, hint: "богатые уходят в тень и уезжают" },
    // profit tax by the size of the firm (the base: each size's share of profits, ~20 / 30 / 50 %)
    Tax { name: "Налог на прибыль: малый бизнес", base: 0.025, def: 10.0, max: 50.0, form: NET, el: 1.2, hint: "малый бизнес уходит в тень: рабочие места, стабильность" },
    Tax { name: "Налог на прибыль: средний бизнес", base: 0.035, def: 18.0, max: 50.0, form: NET, el: 1.0, hint: "рабочие места и инвестиции" },
    Tax { name: "Налог на прибыль: крупный бизнес", base: 0.06, def: 22.0, max: 50.0, form: NET, el: 1.8, hint: "инвестиции, вывод прибыли за рубеж" },
    Tax { name: "НДС", base: 0.55, def: 15.0, max: 30.0, form: PRICE, el: 1.5, hint: "дорожают товары: стабильность" },
    Tax { name: "Социальные взносы", base: 0.42, def: 14.0, max: 40.0, form: NET, el: 0.3, hint: "дороже нанимать: безработица" },
    Tax { name: "Акцизы (алкоголь, табак, топливо)", base: 0.06, def: 30.0, max: 100.0, form: PRICE, el: 1.8, hint: "меньше пьют и курят" },
    Tax { name: "Таможенные пошлины", base: 0.22, def: 4.0, max: 50.0, form: PRICE, el: 2.8, hint: "меньше торговли: рост" },
    Tax { name: "Налог на имущество", base: 3.0, def: 0.4, max: 3.0, form: SEMI, el: 0.06, hint: "недовольство владельцев" },
    Tax { name: "НДПИ (налог на добычу сырья)", base: 1.0, def: 33.0, max: 80.0, form: NET, el: 0.7, hint: "доля сырьевой выручки" },
    Tax { name: "Налог на дивиденды и капитал", base: 0.06, def: 13.0, max: 50.0, form: NET, el: 0.75, hint: "меньше инвестиций" },
    Tax { name: "Налог на богатство", base: 0.8, def: 0.0, max: 5.0, form: SEMI, el: 0.3, hint: "бегство капитала" },
    // the new ones start at zero almost everywhere
    Tax { name: "Налог на банки (сверхприбыль)", base: 0.035, def: 0.0, max: 40.0, form: NET, el: 1.0, hint: "банки дают меньше кредитов: инвестиции" },
    Tax { name: "Углеродный налог", base: 0.05, def: 0.0, max: 40.0, form: PRICE, el: 0.6, hint: "дороже энергия: рост; чище воздух: здоровье" },
    Tax { name: "Налог на наследство", base: 0.015, def: 0.0, max: 60.0, form: NET, el: 0.3, hint: "богатые семьи уезжают; меньше неравенства" },
    Tax { name: "Налог на роскошь", base: 0.02, def: 0.0, max: 50.0, form: PRICE, el: 2.5, hint: "богатые покупают за границей" },
    Tax { name: "Туристический сбор", base: 0.03, def: 0.0, max: 20.0, form: PRICE, el: 1.5, hint: "меньше туристов" },
    Tax { name: "Налог на цифровые услуги (IT-гиганты)", base: 0.012, def: 0.0, max: 20.0, form: PRICE, el: 0.5, hint: "злит США; иностранные сервисы дорожают" },
];
const T_LOW: usize = 0;
const T_HIGH: usize = 2;
const T_SMALL: usize = 3;
const T_MIDB: usize = 4;
const T_CORP: usize = 5;
const T_VAT: usize = 6;
const T_SOC: usize = 7;
const T_EXC: usize = 8;
const T_CUST: usize = 9;
const T_PROP: usize = 10;
const T_NDPI: usize = 11;
const T_DIV: usize = 12;
const T_WEALTH: usize = 13;
const T_BANK: usize = 14;
const T_CARBON: usize = 15;
const T_INHER: usize = 16;
const T_LUX: usize = 17;
const T_TOUR: usize = 18;
pub const T_DIGI: usize = 19;

// what is left of a tax's base at rate `t` (%) against the rate `t0` it was calibrated at (1 at the start)
pub fn base_resp(k: usize, t: f64, t0: f64) -> f64 {
    let x = &TAXES[k];
    match x.form {
        NET => ((1.0 - (t / 100.0).min(0.95)) / (1.0 - (t0 / 100.0).min(0.95))).powf(x.el),
        PRICE => ((100.0 + t0) / (100.0 + t)).powf(x.el),
        _ => (-x.el * (t - t0)).exp(),
    }
}
// what a worker keeps of the labour cost, in goods (OECD tax wedge: income tax, social contributions, and the
// VAT on what the wage buys, ~60 % of consumption): 1 - wedge
pub fn net_wage_share(t: &dyn Fn(usize) -> f64) -> f64 {
    let inc = (TAXES[0].base * t(0) + TAXES[1].base * t(1) + TAXES[2].base * t(2)) / (TAXES[0].base + TAXES[1].base + TAXES[2].base) / 100.0;
    (1.0 - inc) / (1.0 + t(7) / 100.0) / (1.0 + 0.6 * t(6) / 100.0)
}
// the profit tax firms pay on average (small, medium and large firms make ~20 / 30 / 50 % of profits)
pub fn corp_rate(t: &dyn Fn(usize) -> f64) -> f64 {
    0.2 * t(T_SMALL) + 0.3 * t(T_MIDB) + 0.5 * t(T_CORP)
}
// hours and participation answer the net wage: Hicksian macro elasticity ~0.3 (Chetty et al. 2011/2012;
// Prescott 2004: the tax wedge explains why Europeans work a third less than Americans)
const LAB_EL: f64 = 0.3;

// spending lines: name, the share it takes of its function's usual budget (to split a function's total among
// its lines), the most the player may set (% of GDP), the functions it feeds (weights), and what it does
pub struct Line {
    pub name: &'static str,
    pub max: f64,
    pub w: [f64; NGRP],
    pub hint: &'static str,
}
const fn line(name: &'static str, max: f64, w: [f64; NGRP], hint: &'static str) -> Line {
    Line { name, max, w, hint }
}
pub const LINES: [Line; NSPEND] = [
    line("Оборона", 25.0, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], "армия: набор и содержание"),
    line("Спецслужбы и разведка", 3.0, [0.0; NGRP], "перевороты и защита от них"),
    line("Полиция и правопорядок", 5.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0], "стабильность"),
    line("Суды и госуправление", 6.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0], "сбор налогов"),
    line("Школы и колледжи", 8.0, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0], "человеческий капитал"),
    line("Университеты", 4.0, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0], "человеческий капитал"),
    line("Здравоохранение", 15.0, [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0], "смертность, стабильность"),
    line("Пенсии", 20.0, [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0], "нужны стареющему населению"),
    line("Социальные пособия", 10.0, [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0], "стабильность"),
    line("Жильё и ЖКХ", 5.0, [0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0], "стабильность, инфраструктура"),
    line("Дороги и транспорт", 8.0, [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0], "капитал, рост"),
    line("Энергетика", 5.0, [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0], "капитал, рост"),
    line("Связь и цифровизация", 3.0, [0.0, 0.0, 0.0, 0.0, 0.8, 0.2, 0.0], "капитал, технологии"),
    line("Наука и НИОКР", 5.0, [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], "технологии, рост"),
    line("Космос", 2.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.6, 0.0], "технологии, престиж"),
    line("Сельское хозяйство", 4.0, [0.0; NGRP], "субсидии фермерам: стабильность"),
    line("Промышленность", 4.0, [0.0; NGRP], "субсидии заводам: рост, рабочие места"),
    line("Экология", 3.0, [0.0; NGRP], "здоровье, стабильность"),
    line("Культура и спорт", 2.0, [0.0; NGRP], "стабильность, престиж"),
    line("Иностранная помощь", 2.0, [0.0; NGRP], "отношения с другими странами"),
];
// functions (groups) of the macro model
const DEF: usize = 0;
const EDU: usize = 1;
const HEALTH: usize = 2;
const SOCIAL: usize = 3;
const INFRA: usize = 4;
const SCI: usize = 5;
const ADMIN: usize = 6;
// lines with effects of their own
const L_DEF: usize = 0;
pub const L_INTEL: usize = 1;
pub const L_SCHOOL: usize = 4;
pub const L_HEALTH: usize = 6;
pub const L_PENS: usize = 7;
pub const L_SCI: usize = 13;
pub const L_BEN: usize = 8;
// lines paid per person: the line, payments a year, what is paid for
pub const PP_LINES: [(usize, f64, &str); 4] = [(L_PENS, 12.0, "в месяц на пенсионера"), (L_BEN, 12.0, "в месяц на получателя"), (L_SCHOOL, 1.0, "в год на школьника"), (L_HEALTH, 1.0, "в год на жителя")];
// statutory retirement ages (2026, the average of men and women where they differ)
const RET_AGE: &[(&str, f64)] = &[("us", 67.0), ("ca", 65.0), ("gb", 66.0), ("de", 66.0), ("fr", 64.0), ("it", 67.0), ("es", 66.0), ("nl", 67.0), ("jp", 65.0),
    ("kr", 63.0), ("au", 67.0), ("ru", 62.0), ("cn", 58.0), ("in", 60.0), ("br", 63.0), ("tr", 60.0), ("ua", 60.0), ("pl", 63.0), ("kz", 61.0), ("id", 58.0),
    ("mx", 65.0), ("sa", 60.0), ("za", 60.0), ("by", 61.0), ("se", 66.0), ("no", 67.0), ("ch", 65.0), ("ar", 62.0), ("eg", 60.0), ("ir", 62.0)];
// statutory minimum wages, $ a month (2025)
const MIN_WAGE: &[(&str, f64)] = &[("us", 1257.0), ("ru", 255.0), ("cn", 330.0), ("de", 2400.0), ("fr", 1950.0), ("gb", 2650.0), ("jp", 1200.0), ("in", 110.0),
    ("br", 270.0), ("tr", 560.0), ("ua", 190.0), ("kz", 165.0), ("pl", 1200.0), ("es", 1380.0), ("it", 0.0), ("kr", 1550.0), ("ca", 2200.0), ("au", 2900.0),
    ("mx", 480.0), ("id", 200.0), ("by", 260.0), ("ar", 250.0)];
const L_AGRI: usize = 15;
const L_IND: usize = 16;
const L_ECO: usize = 17;
const L_CULT: usize = 18;
pub const L_AID: usize = 19;

// a function's total split among its lines (old 7-line budgets and the starting shares): defence, admin,
// education, health, social, infrastructure, science, plus the small own-effect lines
pub fn split_groups(g: [f64; NGRP]) -> Vec<f64> {
    vec![
        g[DEF] * 0.92,
        g[DEF] * 0.08,
        g[ADMIN] * 0.45,
        g[ADMIN] * 0.55,
        g[EDU] * 0.75,
        g[EDU] * 0.25,
        g[HEALTH],
        g[SOCIAL] * 0.66,
        g[SOCIAL] * 0.30,
        g[SOCIAL] * 0.04 * 2.0,
        g[INFRA] * 0.55,
        g[INFRA] * 0.2,
        g[INFRA] * 0.15,
        g[SCI] * 0.85,
        g[SCI] * 0.15 / 0.6,
        0.4,
        0.4,
        0.4,
        0.4,
        0.1,
    ]
}

// a loan: domestic bonds, eurobonds, a loan from a country, the IMF, or a loan against a region's mining rent
#[derive(Serialize, Deserialize, Clone)]
pub struct Loan {
    pub kind: u8,
    // the lending country (-1: the market or the IMF); the pledged region (-1: none)
    pub lender: i64,
    pub region: i64,
    // principal left (millions), rate (% a year), months left
    pub amount: f64,
    pub rate: f64,
    pub months: i64,
    // the IMF's condition was broken (the rate went up)
    #[serde(default)]
    pub broke: bool,
    #[serde(default)]
    pub start: i64,
}
pub const LOAN_KINDS: [&str; 5] = ["Облигации внутреннего займа", "Еврооблигации", "Кредит страны", "Кредит МВФ", "Кредит под залог ренты"];

// non-tax revenue (state companies, rents, fees), % of GDP
const OTHER_REV: f64 = 2.5;

#[derive(Serialize, Deserialize, Clone)]
pub struct Budget {
    pub tax: Vec<f64>,
    pub spend: Vec<f64>,
    // public debt (millions), annual inflation and unemployment (%), last year's real growth (%)
    pub debt: f64,
    pub infl: f64,
    pub unemp: f64,
    pub growth: f64,
    // human capital (relative to the starting level) and public capital (1.0 = what the default budget keeps up)
    pub human: f64,
    pub capital: f64,
    // last month's figures (millions a year): revenue, spending, interest; the debt's rate (% a year)
    pub rev: f64,
    pub exp: f64,
    pub interest: f64,
    pub rate: f64,
    pub months: i64,
    // production: capital stock (millions), total factor productivity, human capital index (PWT scale),
    // private investment (% of GDP), output gap (% of potential)
    #[serde(default)]
    pub k: f64,
    #[serde(default)]
    pub tfp: f64,
    #[serde(default)]
    pub hc: f64,
    #[serde(default)]
    pub inv: f64,
    #[serde(default)]
    pub gap: f64,
    // demography: shares of 0-14, 15-64, 65+ (sum 1), births and deaths per 1000 a year
    #[serde(default)]
    pub age: [f64; 3],
    #[serde(default)]
    pub birth: f64,
    #[serde(default)]
    pub death: f64,
    // births per 1000 and GDP per head at the start (the birth rate falls from there as incomes rise)
    #[serde(default)]
    pub birth0: f64,
    #[serde(default)]
    pub pc0: f64,
    // non-resource GDP after last month's step (a change since then is land won or lost)
    #[serde(default)]
    pub nonres: f64,
    // commodity output a year (millions), what imports cost over the start prices (% of GDP, + = a burden)
    #[serde(default)]
    pub resva: f64,
    #[serde(default)]
    pub tot: f64,
    // share of the work force under arms (%)
    #[serde(default)]
    pub mob: f64,
    // share of the world economy that sanctions this nation (0..1, standing.rs)
    #[serde(default)]
    pub sanc: f64,
    // the player's monthly history: GDP, population, debt % of GDP, inflation, unemployment, stability
    #[serde(default)]
    pub hist: Vec<[f32; 6]>,
    // loans with their own creditor, rate and term (the rest of `debt` is old market debt rolled over)
    #[serde(default)]
    pub loans: Vec<Loan>,
    // domestic bonds bought lately crowd out private investment (% of GDP, fading)
    #[serde(default)]
    pub crowd: f64,
    // a default: markets charge more until this day
    #[serde(default)]
    pub default_until: i64,
    // calibration to the real 2025 economy: the country's own spread over the model's rate (points: what the
    // markets charge this state beyond its debt, deficit and inflation), the unemployment its labour market
    // settles at under the starting taxes (%), the inflation people expect (drifts to ~3 %), private investment
    // the economy returns to (% of GDP), and GDP per head at PPP over the nominal one
    #[serde(default)]
    pub spread: f64,
    #[serde(default)]
    pub u0: f64,
    #[serde(default)]
    pub pie: f64,
    #[serde(default)]
    pub inv0: f64,
    #[serde(default)]
    pub pppk: f64,
    // the average rate paid on the old market debt (% a year): it follows the market rate slowly, as bonds
    // mature (~7 years); debt to GDP at the start (%: markets already live with it); the education and health
    // effort of the starting budget (human capital moves only with a change from it)
    #[serde(default)]
    pub eff: f64,
    #[serde(default)]
    pub d0: f64,
    #[serde(default)]
    pub h0: f64,
    // the productivity an economic union's market has added so far (fraction; −1: not set yet)
    #[serde(default = "unset")]
    pub ul: f64,
    // social policy set per person, in dollars: pension a month per pensioner, unemployment benefit a month per
    // jobless person, schooling a year per pupil, health care a year per resident (PP_LINES; 0: not set yet —
    // taken from the budget line). The budget line follows: its cost is the amount times the people it pays for
    #[serde(default)]
    pub pp: [f64; 4],
    // retirement age (years), minimum wage ($ a month); at the start: pension and minimum wage over the
    // average wage (the anger and relief come from changing them)
    #[serde(default)]
    pub ra: f64,
    #[serde(default)]
    pub mw: f64,
    #[serde(default)]
    pub pr0: f64,
    // how much of the statutory taxes is collected against the model's bases (exemptions, reduced rates,
    // evasion; 0: not set, taken as 1)
    #[serde(default)]
    pub teff: f64,
    // the interest groups (groups.rs): satisfaction, their interests at the start; the shadow economy (share of
    // the tax base hidden); the tax burden people were used to and last month's; strikes (output gap points),
    // months of a forced strike and of a banking crisis; the day each kind of event last came
    #[serde(default)]
    pub grp: [f64; crate::groups::NG],
    #[serde(default)]
    pub gt0: Vec<Vec<f64>>,
    #[serde(default)]
    pub shadow: f64,
    #[serde(default)]
    pub burden0: f64,
    #[serde(default)]
    pub burden_prev: f64,
    #[serde(default)]
    pub strike: f64,
    #[serde(default)]
    pub strike_m: i64,
    #[serde(default)]
    pub crisis_m: i64,
    #[serde(default)]
    pub ev_last: Vec<i64>,
    #[serde(default)]
    pub kz0: f64,
    // the tax rates of the start (what bases, investment and labour supply were calibrated to); the rates
    // behaviour has adjusted to so far (people and firms answer a change over ~1.5 years: a rise brings money
    // first, then the base shrinks); the rates people are used to (~3 years: a fresh rise angers and squeezes
    // demand, an old one much less); last month's rates; the one-off rise of the price level a consumption tax
    // brought, still in the year-on-year inflation (points)
    #[serde(default)]
    pub tax0: Vec<f64>,
    #[serde(default)]
    pub tlag: Vec<f64>,
    #[serde(default)]
    pub tref: Vec<f64>,
    #[serde(default)]
    pub tprev: Vec<f64>,
    #[serde(default)]
    pub pshock: f64,
}
fn unset() -> f64 {
    -1.0
}
impl Budget {
    // a tax rate as it was at the start / as behaviour has adjusted to it / as people are used to (the present one
    // when not set yet)
    pub fn t0(&self, k: usize) -> f64 {
        self.tax0.get(k).copied().unwrap_or(self.tax[k])
    }
    pub fn tl(&self, k: usize) -> f64 {
        self.tlag.get(k).copied().unwrap_or(self.tax[k])
    }
    pub fn tr(&self, k: usize) -> f64 {
        self.tref.get(k).copied().unwrap_or(self.tax[k])
    }
    // the start rates and the adjusted ones set to the present rates (a new budget, an old save)
    pub fn tax_anchor(&mut self) {
        if self.tax0.len() != NTAX {
            self.tax0 = self.tax.clone();
        }
        if self.tlag.len() != NTAX {
            self.tlag = self.tax.clone();
        }
        if self.tref.len() != NTAX {
            self.tref = self.tax.clone();
        }
        if self.tprev.len() != NTAX {
            self.tprev = self.tax.clone();
        }
    }
    // a month of adjustment: behaviour (half the way in ~a year), habits (~3 years)
    pub fn tax_adjust(&mut self) {
        self.tax_anchor();
        for k in 0..NTAX {
            self.tlag[k] += (self.tax[k] - self.tlag[k]) / 18.0;
            self.tref[k] += (self.tax[k] - self.tref[k]) / 36.0;
        }
    }
    // a function's spending (% of GDP) from its lines
    pub fn g(&self, grp: usize) -> f64 {
        self.spend.iter().zip(LINES.iter()).map(|(v, l)| v * l.w[grp]).sum()
    }
    // budgets saved with the four taxes and seven lines: spread them over the new ones
    pub fn migrate(&mut self) {
        if self.tax.len() == 4 {
            let t = self.tax.clone();
            self.tax = vec![t[0] * 0.7, t[0], t[0] * 1.3, t[1], t[2], t[3], 30.0, 4.0, 0.4, 33.0, 13.0, 0.0];
        }
        // twelve taxes: the profit tax split by the size of the firm, the new taxes at zero
        if self.tax.len() == 12 {
            let t = self.tax.clone();
            let r = |v: f64| (v * 2.0).round() / 2.0;
            self.tax = vec![t[0], t[1], t[2], r(t[3] * 0.5), r(t[3] * 0.9), r(t[3] * 1.1), t[4], t[5], t[6], t[7], t[8], t[9], t[10], t[11], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        }
        if self.tax.len() != NTAX {
            self.tax = TAXES.iter().map(|t| t.def).collect();
        }
        if self.spend.len() == 7 {
            let o = &self.spend;
            self.spend = split_groups([o[0], o[1], o[2], o[3], o[4], o[5], o[6]]);
        }
        if self.spend.len() != NSPEND {
            self.spend = split_groups([2.0, 4.5, 5.5, 9.0, 3.5, 0.8, 3.5]);
        }
    }
    // old market debt: what is not in a named loan
    pub fn market_debt(&self) -> f64 {
        (self.debt - self.loans.iter().map(|l| l.amount).sum::<f64>()).max(0.0)
    }
}
impl Default for Budget {
    fn default() -> Self {
        Budget {
            tax: TAXES.iter().map(|t| t.def).collect(),
            spend: split_groups([2.0, 4.5, 5.5, 9.0, 3.5, 0.8, 3.5]),
            debt: 0.0,
            infl: 3.0,
            unemp: 6.0,
            growth: 2.5,
            human: 1.0,
            capital: 1.0,
            rev: 0.0,
            exp: 0.0,
            interest: 0.0,
            rate: 4.0,
            months: 0,
            k: 0.0,
            tfp: 0.0,
            hc: 0.0,
            inv: 20.0,
            gap: 0.0,
            age: [0.25, 0.65, 0.10],
            birth: 18.0,
            death: 8.0,
            birth0: 18.0,
            pc0: 10000.0,
            nonres: 0.0,
            resva: 0.0,
            tot: 0.0,
            mob: 0.0,
            sanc: 0.0,
            hist: Vec::new(),
            loans: Vec::new(),
            crowd: 0.0,
            default_until: 0,
            spread: 0.0,
            u0: 0.0,
            pie: 0.0,
            inv0: 0.0,
            pppk: 0.0,
            eff: 0.0,
            d0: 0.0,
            h0: 0.0,
            ul: -1.0,
            pp: [0.0; 4],
            ra: 0.0,
            mw: 0.0,
            pr0: 0.0,
            teff: 0.0,
            grp: [60.0; crate::groups::NG],
            gt0: Vec::new(),
            shadow: 0.0,
            tax0: Vec::new(),
            tlag: Vec::new(),
            tref: Vec::new(),
            tprev: Vec::new(),
            pshock: 0.0,
            burden0: 0.0,
            burden_prev: 0.0,
            strike: 0.0,
            strike_m: 0,
            crisis_m: 0,
            ev_last: Vec::new(),
            kz0: 0.0,
        }
    }
}

// one factor of the growth forecast: label and contribution (percentage points a year)
pub type Factor = (&'static str, f64);

// world commodity markets: oil, gas, coal, metals and minerals (everything else that is mined)
pub const NCOM: usize = 4;
pub const COM_NAMES: [&str; NCOM] = ["Нефть", "Газ", "Уголь", "Металлы и минералы"];
// share of the yearly output that is reserves, by resource (world production / proven reserves: oil ~2.1 %,
// gas ~2.2 %, coal ~0.8 %, iron ore ~1.3 %, gold ~7 %, the rest ~3 %)
fn depletion(id: &str) -> f64 {
    match id {
        "oil" => 0.021,
        "gas" => 0.022,
        "coal" => 0.008,
        "iron" => 0.013,
        "gold" | "silver" | "platinum" | "diamond" => 0.07,
        _ => 0.03,
    }
}
fn group(id: &str) -> Option<usize> {
    match id {
        "oil" => Some(0),
        "gas" => Some(1),
        "coal" => Some(2),
        "wood" | "peat" | "sand" | "gravel" | "stone" | "clay" => None,
        _ => Some(3),
    }
}
// short-run price response: price = (demand / supply) ^ PRICE_POW; demand of oil is very inelastic in the
// short run (~-0.05..-0.1), so losing a tenth of supply lifts prices by about a third, as in 1973, 1990, 2022
const PRICE_POW: f64 = 3.0;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Market {
    // price index (1.0 = the start), yearly supply at the start and now (base-price millions), world GDP at
    // the start
    pub price: [f64; NCOM],
    pub s0: [f64; NCOM],
    pub supply: [f64; NCOM],
    pub w0: f64,
    // production capacity (1.0 = the start): new fields and mines, faster when prices are high
    #[serde(default)]
    pub cap: [f64; NCOM],
}

const ALPHA: f64 = 0.35;
const DEPREC: f64 = 0.05;
// people of 15-64 who work or look for work
const PARTICIPATION: f64 = 0.68;

// real starting figures for the biggest or most unusual economies (others follow their income level):
// iso, 65+ share %, 0-14 share %, private investment % of GDP, births per 1000, deaths per 1000
const START: &[(&str, f64, f64, f64, f64, f64)] = &[
    ("jp", 29.0, 11.5, 22.0, 6.6, 12.9),
    ("it", 24.0, 12.5, 18.0, 6.7, 12.1),
    ("de", 22.0, 14.0, 19.0, 8.6, 12.3),
    ("fr", 21.5, 17.0, 21.0, 10.5, 9.8),
    ("gb", 19.0, 17.5, 16.0, 9.9, 9.1),
    ("us", 17.5, 18.0, 18.0, 10.8, 9.2),
    ("ru", 16.5, 17.5, 19.0, 8.6, 12.5),
    ("cn", 14.5, 17.0, 38.0, 6.4, 7.9),
    ("kr", 18.5, 11.0, 28.0, 4.7, 7.3),
    ("ca", 19.5, 15.5, 20.0, 9.0, 8.3),
    ("au", 17.0, 18.0, 21.0, 11.0, 6.7),
    ("br", 10.5, 20.0, 15.0, 12.0, 7.1),
    ("mx", 8.5, 24.0, 18.0, 14.5, 6.5),
    ("in", 7.0, 25.0, 28.0, 16.0, 7.4),
    ("id", 7.0, 25.0, 27.0, 15.5, 6.8),
    ("tr", 10.0, 22.0, 25.0, 12.5, 5.6),
    ("ir", 7.5, 23.0, 25.0, 13.0, 4.9),
    ("sa", 3.0, 25.0, 22.0, 14.0, 3.6),
    ("ua", 18.0, 15.0, 13.0, 5.5, 15.0),
    ("pl", 19.0, 15.0, 17.0, 8.0, 11.0),
    ("ng", 3.0, 42.0, 15.0, 36.0, 12.0),
    ("ne", 2.6, 48.0, 15.0, 44.0, 8.0),
    ("et", 3.5, 39.0, 25.0, 30.0, 6.0),
    ("eg", 5.0, 33.0, 15.0, 22.0, 5.8),
    ("pk", 4.5, 36.0, 14.0, 27.0, 6.7),
    ("bd", 6.0, 26.0, 30.0, 17.5, 5.6),
];

impl Sim {
    pub fn bud(&self, o: u16) -> Option<&Budget> {
        self.g.econ.get(o as usize).and_then(|b| b.as_ref())
    }
    pub fn set_bud(&mut self, o: u16, b: Budget) {
        let n = self.w.nations.len();
        if self.g.econ.len() < n {
            self.g.econ.resize(n, None);
        }
        self.g.econ[o as usize] = Some(b);
    }
    // every nation's budget and economy, from its present GDP, population and army (also takes over a
    // budget saved by an older version of the game)
    pub fn econ_init_all(&mut self) {
        self.market_init();
        self.unions_init();
        let n = self.w.nations.len();
        if self.g.econ.len() < n {
            self.g.econ.resize(n, None);
        }
        if let Some(b) = self.g.budget.take() {
            let p = self.g.player as usize;
            if self.g.econ[p].is_none() {
                self.g.econ[p] = Some(b);
            }
        }
        for o in self.nations() {
            if let Some(Some(b)) = self.g.econ.get_mut(o as usize) {
                b.migrate();
            }
            let fresh = self.bud(o).map_or(true, |b| b.k <= 0.0);
            if fresh {
                self.budget_init(o);
            }
        }
    }
    // the starting demography and investment: the real 2025 figures (World Bank) where known, else the table
    // above, else the usual values of a country this rich: (65+ %, 0-14 %, private investment % of GDP,
    // births and deaths per 1000)
    fn start_figs(&self, o: u16) -> (f64, f64, f64, f64, f64) {
        let nd = &self.w.nations[o as usize];
        let w = (self.gdp_pc(o) / 40000.0).clamp(0.0, 1.0);
        let st = START.iter().find(|x| x.0 == nd.iso);
        let old = nd.old.or(st.map(|x| x.1)).unwrap_or(3.0 + 19.0 * w.powf(1.3));
        let young = nd.young.or(st.map(|x| x.2)).unwrap_or(44.0 - 28.0 * w);
        let death = nd.death.or(st.map(|x| x.5)).unwrap_or(5.0 + 0.3 * old);
        let birth = nd.birth.or(st.map(|x| x.4)).unwrap_or((death + nd.g * 1000.0).max(5.0));
        // gross capital formation includes the state's own investment (roads, energy), which the budget pays
        let inv = nd.inv.map(|v| v - (3.5 + 1.0 * w) * 0.9).or(st.map(|x| x.3)).unwrap_or(15.0 + 8.0 * w);
        (old, young, inv.clamp(5.0, 45.0), birth, death)
    }
    pub fn budget_init(&mut self, o: u16) {
        let gdp = self.income(o).max(1.0);
        let pc = self.gdp_pc(o);
        let nd = self.w.nations[o as usize].clone();
        let mut b = self.bud(o).cloned().unwrap_or_default();
        let w = (pc / 40000.0).clamp(0.0, 1.0);
        let (old, young, inv, birth, death) = self.start_figs(o);
        // the retirement age decides who works: set before productivity is calibrated
        if b.ra <= 0.0 {
            b.ra = nd.ra.or(RET_AGE.iter().find(|x| x.0 == nd.iso).map(|x| x.1)).unwrap_or((58.0 + 7.0 * w).round());
        }
        // production side
        b.k = gdp * (2.5 + 1.0 * w);
        b.hc = 1.5 + 2.2 * w.sqrt();
        b.inv = inv;
        b.inv0 = inv;
        // demography
        b.age = [young / 100.0, 1.0 - (young + old) / 100.0, old / 100.0];
        b.death = death;
        b.birth = birth;
        b.birth0 = b.birth;
        b.pc0 = pc.max(500.0);
        b.pppk = nd.ppp.filter(|_| pc > 0.0).map(|v| v / pc).unwrap_or(0.0);
        // fiscal side (the player's may already exist: keep its policy, add what is missing)
        if b.months == 0 {
            // prices, jobs and growth of 2025
            b.infl = nd.infl.unwrap_or(3.0);
            b.pie = b.infl;
            b.unemp = nd.unemp.unwrap_or(6.0).clamp(1.5, 40.0);
            b.growth = nd.growth.unwrap_or(2.5);
            b.debt = match nd.debt {
                Some(d) => gdp * d / 100.0,
                None => gdp * if pc > 30000.0 { 0.75 } else if pc > 10000.0 { 0.55 } else { 0.45 },
            };
            b.d0 = b.debt / gdp * 100.0;
            b.eff = 0.0;
            b.spend = self.default_spend(o, &b);
            // the real defence budget (SIPRI) rather than one guessed from the army
            if let Some(m) = nd.mil {
                let m = m.clamp(0.0, LINES[L_DEF].max);
                b.spend[L_DEF] = (m * 0.92 * 10.0).round() / 10.0;
                b.spend[L_INTEL] = (m * 0.08 * 10.0).round() / 10.0;
            }
            // the lines known from the data: government health spending (WHO), public education (UNESCO: three
            // quarters schools, a quarter universities), pensions (the average pension times the pensioners)
            let mut fixed = vec![L_DEF, L_INTEL];
            if let Some(h) = nd.hpc.filter(|_| pc > 0.0) {
                b.spend[L_HEALTH] = (h / pc * 100.0).clamp(0.1, LINES[L_HEALTH].max);
                fixed.push(L_HEALTH);
            }
            if let Some(e) = nd.edu {
                b.spend[L_SCHOOL] = (e * 0.75).clamp(0.1, LINES[L_SCHOOL].max);
                b.spend[5] = (e * 0.25).clamp(0.0, LINES[5].max);
                fixed.push(L_SCHOOL);
                fixed.push(5);
            }
            if let Some(pn) = nd.pen {
                b.spend[L_PENS] = (pn * 12.0 * self.pensioners(&b, o) / 1e6 / gdp * 100.0).clamp(0.1, LINES[L_PENS].max);
                fixed.push(L_PENS);
            }
            // science: the state's real spending on R&D (research.rs), which is all the research money there is
            b.spend[L_SCI] = (crate::research::public_rd(&nd.iso, w) * 10.0).round() / 10.0;
            fixed.push(L_SCI);
            // the real tax rates: income tax bands, profit tax by the size of the firm (small firms usually pay
            // a reduced or simplified rate, ~60 % of the standard), VAT, tariffs, dividends, special taxes
            let real_tax = nd.cit.is_some() || nd.vat.is_some() || nd.bands.is_some();
            if let Some(bd) = nd.bands.as_ref().filter(|v| v.len() == 3) {
                for k in 0..3 {
                    b.tax[k] = bd[k].clamp(0.0, TAXES[k].max);
                }
            }
            if let Some(c) = nd.cit {
                b.tax[T_CORP] = c.clamp(0.0, TAXES[T_CORP].max);
                b.tax[T_MIDB] = c.clamp(0.0, TAXES[T_MIDB].max);
                b.tax[T_SMALL] = ((c * 0.6) * 2.0).round() / 2.0;
            }
            if let Some(v) = nd.vat {
                b.tax[T_VAT] = v.clamp(0.0, TAXES[T_VAT].max);
            }
            if let Some(v) = nd.tariff {
                b.tax[T_CUST] = v.clamp(0.0, TAXES[T_CUST].max);
            }
            if let Some(v) = nd.div {
                b.tax[T_DIV] = v.clamp(0.0, TAXES[T_DIV].max);
            }
            if let Some(v) = nd.dst {
                b.tax[T_DIGI] = v.clamp(0.0, TAXES[T_DIGI].max);
            }
            if let Some(v) = nd.inh {
                b.tax[T_INHER] = v.clamp(0.0, TAXES[T_INHER].max);
            }
            if let Some(v) = nd.wlt {
                b.tax[T_WEALTH] = v.clamp(0.0, TAXES[T_WEALTH].max);
            }
            b.teff = 1.0;
            b.spread = 0.0;
            b.rate = self.interest_rate(&b, o);
            // the real size of the state: the other civil lines scaled so spending and interest make the real
            // expenditure; then the market rate tied to what this state really pays on its debt
            for _ in 0..3 {
                if let Some(e) = nd.exp {
                    let fx: f64 = fixed.iter().map(|&k| b.spend[k]).sum();
                    let civil: f64 = b.spend.iter().sum::<f64>() - fx;
                    let want = e - fx - self.interest_total(&b, o) / gdp * 100.0;
                    if civil > 0.0 && want > 1.0 {
                        let f = want / civil;
                        for (i, l) in LINES.iter().enumerate() {
                            if !fixed.contains(&i) {
                                b.spend[i] = ((b.spend[i] * f).clamp(0.0, l.max) * 10.0).round() / 10.0;
                            }
                        }
                    }
                }
                // the state starts with its real overall balance (a deficit of ~2 % of GDP where it is unknown,
                // as most real ones have): with the real rates the collection (exemptions, evasion, the shadow
                // economy) is what is fitted; without them the rates are
                let deficit = nd.bal.map(|x| -x).unwrap_or(2.0).clamp(-10.0, 15.0);
                if real_tax {
                    self.fit_collection(&mut b, o, deficit);
                } else {
                    self.fit_taxes(&mut b, o, deficit);
                }
                b.rev = self.revenue(&b, o);
                b.exp = self.spending(&b, o);
                // the market rate tied to what this state really pays: the spread is the country's own (its
                // currency, who holds the debt, its record), within limits — inflation stays in the rate
                b.spread = 0.0;
                let r = self.interest_rate(&b, o);
                let real = nd.ir.unwrap_or_else(|| r.min(4.0 + 0.5 * b.infl.max(0.0)));
                b.spread = (real - r).clamp(-(3.0 + 0.02 * b.d0), 6.0);
                // the old debt pays what it really pays
                b.eff = real.max(0.2);
            }
            b.rate = self.interest_rate(&b, o);
            // the labour market settles where it is now under the starting taxes
            b.u0 = b.unemp - self.unemp_policy(&b, o);
            b.h0 = 0.0;
            b.h0 = self.human_target(&b);
            b.capital = b.g(INFRA) / 3.5;
        }
        // productivity calibrated so the production function gives today's non-commodity GDP (what a union's
        // market adds is already in it)
        b.ul = self.union_level(o);
        b.gap = 0.0;
        b.nonres = (gdp - self.nation_rva(o)).max(gdp * 0.05);
        self.recalibrate(&mut b, o);
        // the start rates: bases, labour supply and investment were calibrated to them
        b.tax_anchor();
        b.rev = self.revenue(&b, o);
        b.exp = self.spending(&b, o);
        b.rate = self.interest_rate(&b, o);
        b.interest = self.interest_total(&b, o);
        self.social_init(&mut b, o);
        if o == self.g.player && b.months == 0 {
            self.groups_init(&mut b, o);
        }
        self.set_bud(o, b);
    }
    // how taxes and industrial subsidies move the natural rate of unemployment (points)
    // ... and the profit tax on small and medium firms (they hire most people), generous benefits (people
    // look for work longer) and a minimum wage high against wages (the Kaitz index past ~0.5 prices the
    // least skilled out of work)
    fn unemp_policy(&self, b: &Budget, o: u16) -> f64 {
        let aw = self.avg_wage(b, o).max(1.0);
        // the tax wedge: ~0.2 points of unemployment per point of wedge where wages are rigid (Nickell, Nunziata
        // & Ochel 2005; Daveri & Tabellini 2000), against the wedge of the start
        let wedge = (net_wage_share(&|k| b.t0(k)) - net_wage_share(&|k| b.tax[k])) * 100.0;
        0.2 * wedge - 0.3 * (b.spend[L_IND] - 0.4).max(0.0)
            + 0.06 * (b.tax[T_SMALL] - 10.0).max(0.0)
            + 0.03 * (b.tax[T_MIDB] - 18.0).max(0.0)
            + 6.0 * (b.pp[1] / aw - 0.35).max(0.0)
            + 10.0 * (b.mw / (aw * 0.8) - 0.5).max(0.0)
    }
    // people at work (millions of person-years are not needed: the scale cancels in the calibration)
    fn labour(&self, b: &Budget, o: u16) -> f64 {
        self.workforce(b, o) * (1.0 - b.unemp / 100.0) * (1.0 - b.mob / 100.0) * self.labour_tax(b)
    }
    // hours and participation against the start, as the net wage has changed (behaviour adjusts with a lag)
    pub fn labour_tax(&self, b: &Budget) -> f64 {
        let now = net_wage_share(&|k| b.tl(k));
        let start = net_wage_share(&|k| b.t0(k));
        (now / start.max(0.05)).powf(LAB_EL)
    }
    // the labour force: working-age people who work or look for work; a retirement age above 65 keeps about half
    // of each year's cohort (~1.3 % of the people) at work, a lower one sends them home
    pub fn workforce(&self, b: &Budget, o: u16) -> f64 {
        let ra = if b.ra > 0.0 { b.ra } else { 65.0 };
        (self.pop_of(o) * (b.age[1] * PARTICIPATION + (ra - 65.0) * 0.013 * 0.5)).max(1.0)
    }
    // people drawing a pension: the over-65s and each year's cohort below 65 the retirement age lets go
    pub fn pensioners(&self, b: &Budget, o: u16) -> f64 {
        let ra = if b.ra > 0.0 { b.ra } else { 65.0 };
        self.pop_of(o) * (b.age[2] + (65.0 - ra) * 0.013).max(b.age[2] * 0.4)
    }
    pub fn unemployed(&self, b: &Budget, o: u16) -> f64 {
        self.workforce(b, o) * b.unemp / 100.0
    }
    // the people a per-person line pays for
    pub fn recipients(&self, b: &Budget, o: u16, slot: usize) -> f64 {
        let pop = self.pop_of(o);
        match slot {
            0 => self.pensioners(b, o),
            // the jobless and the poor families, disabled and carers the benefits also pay (~12 % of people)
            1 => self.unemployed(b, o) + pop * 0.12,
            2 => pop * b.age[0] * 0.8,
            _ => pop,
        }
    }
    // average gross wage, $ a month (wages are ~35 % of GDP)
    pub fn avg_wage(&self, b: &Budget, o: u16) -> f64 {
        self.income(o) * 0.35 * 1e6 / self.labour(b, o).max(1.0) / 12.0
    }
    // the per-person amounts from the budget lines (a new budget, or lines the government just changed)
    pub fn spend_to_pp(&self, b: &mut Budget, o: u16) {
        let gdp = self.income(o).max(1.0);
        for (i, &(k, per, _)) in PP_LINES.iter().enumerate() {
            let n = self.recipients(b, o, i);
            if n > 0.0 {
                b.pp[i] = b.spend[k] / 100.0 * gdp * 1e6 / (per * n);
            }
        }
    }
    // the budget lines from the per-person amounts: more pensioners or a smaller economy cost a bigger share
    pub fn pp_to_spend(&self, b: &mut Budget, o: u16) {
        let gdp = self.income(o).max(1.0);
        for (i, &(k, per, _)) in PP_LINES.iter().enumerate() {
            if b.pp[i] > 0.0 {
                b.spend[k] = (b.pp[i] * per * self.recipients(b, o, i) / 1e6 / gdp * 100.0).clamp(0.0, LINES[k].max);
            }
        }
    }
    // pension and minimum wage over the average wage
    pub fn pension_ratio(&self, b: &Budget, o: u16) -> f64 {
        b.pp[0] / self.avg_wage(b, o).max(1.0)
    }
    pub fn kaitz(&self, b: &Budget, o: u16) -> f64 {
        b.mw / (self.avg_wage(b, o) * 0.8).max(1.0)
    }
    // the social policy of a new budget: retirement age and minimum wage of the country, amounts per person
    fn social_init(&self, b: &mut Budget, o: u16) {
        let iso = self.w.nations[o as usize].iso.as_str();
        let w = (self.gdp_pc(o) / 40000.0).clamp(0.0, 1.0);
        if b.ra <= 0.0 {
            b.ra = RET_AGE.iter().find(|x| x.0 == iso).map(|x| x.1).unwrap_or((58.0 + 7.0 * w).round());
        }
        let fresh = b.mw <= 0.0;
        if b.mw <= 0.0 {
            let aw = self.avg_wage(b, o);
            b.mw = self.w.nations[o as usize].mw.or(MIN_WAGE.iter().find(|x| x.0 == iso && x.1 > 0.0).map(|x| x.1)).unwrap_or((aw * 0.8 * 0.45 / 10.0).round() * 10.0);
        }
        self.spend_to_pp(b, o);
        b.pr0 = self.pension_ratio(b, o);
        b.kz0 = self.kaitz(b, o);
        // the labour market settles where it is now, with this minimum wage and these benefits
        if fresh && b.months == 0 {
            b.u0 = b.unemp - self.unemp_policy(b, o);
        }
    }
    // potential output of the production function (millions a year)
    fn potential(&self, b: &Budget, o: u16) -> f64 {
        b.tfp * b.k.max(1.0).powf(ALPHA) * (b.hc * b.human * self.labour(b, o)).max(1.0).powf(1.0 - ALPHA)
    }
    // the usual spending of a country this rich and this old (% of GDP by line); defence pays the present army
    pub fn default_spend(&self, o: u16, b: &Budget) -> Vec<f64> {
        let gdp = self.income(o).max(1.0);
        let w = (self.gdp_pc(o) / 40000.0).clamp(0.0, 1.0);
        let def = (self.g.nat[o as usize].army * self.soldier_cost(o) / gdp * 100.0).clamp(0.6, 8.0) / 0.92;
        let mut v = split_groups([def, 3.5 + 1.0 * w, 2.5 + 3.0 * w, self.social_need(b).min(20.0), 3.5, 0.3 + 0.8 * w, 3.5]);
        for x in v.iter_mut() {
            *x = (*x * 10.0).round() / 10.0;
        }
        v
    }
    // the main taxes (income, profit, VAT, contributions) scaled together so the deficit is `deficit` % of GDP
    pub fn fit_taxes(&self, b: &mut Budget, o: u16, deficit: f64) {
        let gdp = self.income(o).max(1.0);
        let need = self.spending(b, o) + self.interest_total(b, o) - gdp * deficit / 100.0;
        for _ in 0..40 {
            let r = self.revenue(b, o);
            let f = (need / r.max(1.0)).clamp(0.9, 1.1);
            for k in 0..=T_SOC {
                b.tax[k] = (b.tax[k] * f).clamp(0.0, TAXES[k].max);
            }
        }
        for k in 0..=T_SOC {
            b.tax[k] = (b.tax[k] * 2.0).round() / 2.0;
        }
    }
    // the share of the statutory taxes actually collected, fitted so the state starts with `deficit` % of GDP
    // (the real rates stay as they are)
    fn fit_collection(&self, b: &mut Budget, o: u16, deficit: f64) {
        let gdp = self.income(o).max(1.0);
        let need = self.spending(b, o) + self.interest_total(b, o) - gdp * deficit / 100.0;
        b.teff = 1.0;
        let taxes: f64 = self.tax_revenue(b, o).iter().sum();
        let other = self.revenue(b, o) - taxes;
        if taxes > 0.0 {
            b.teff = ((need - other) / taxes).clamp(0.2, 3.0);
        }
    }
    // interest a year: the old market debt at the market rate, every loan at its own
    pub fn interest_total(&self, b: &Budget, o: u16) -> f64 {
        let r = if b.eff > 0.0 { b.eff } else { self.interest_rate(b, o) };
        let market = b.market_debt() * r / 100.0;
        market + b.loans.iter().map(|l| l.amount * l.rate / 100.0).sum::<f64>()
    }
    // what one soldier costs the state a year (millions): pay, kit and training follow the country's wages
    pub fn soldier_cost(&self, o: u16) -> f64 {
        (30000.0 + 4.0 * self.gdp_pc(o)) / 1e6
    }
    // GDP per person in dollars
    pub fn gdp_pc(&self, o: u16) -> f64 {
        let pop = self.pop_of(o);
        if pop > 0.0 {
            self.income(o) * 1e6 / pop
        } else {
            0.0
        }
    }
    // share of taxes actually collected: weak states lose much to evasion and the shadow economy
    fn compliance(&self, b: &Budget, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        (0.6 + 0.3 * n.stab / 100.0 + 0.05 * (b.g(ADMIN) - 3.5) + if self.gdp_pc(o) > 20000.0 { 0.1 } else { 0.0 }).clamp(0.35, 0.98)
    }
    // revenue by tax (millions a year); high rates shrink their own base (the Laffer effect, through the
    // elasticities of the table)
    pub fn tax_revenue(&self, b: &Budget, o: u16) -> Vec<f64> {
        let gdp = self.income(o);
        let c = self.compliance(b, o);
        // the mining tax is levied on the value of what is extracted (less the rent pledged to creditors)
        let mining = (self.nation_rva(o) - self.pledged_rent(b)).max(0.0);
        (0..NTAX)
            .map(|k| {
                let r = b.tax.get(k).copied().unwrap_or(0.0) / 100.0;
                let base = if k == T_NDPI { mining } else { gdp * TAXES[k].base };
                // ... less what has gone into the shadow economy
                // ... shrunk by people and firms answering the rate (as far as they have adjusted to it yet)
                base * r * base_resp(k, b.tl(k), b.t0(k)) * c * if b.teff > 0.0 { b.teff } else { 1.0 } * (1.0 - b.shadow)
            })
            .collect()
    }
    // what each tax will bring once behaviour has fully adjusted to today's rates
    pub fn tax_revenue_lr(&self, b: &Budget, o: u16) -> Vec<f64> {
        let mut x = b.clone();
        x.tlag = x.tax.clone();
        self.tax_revenue(&x, o)
    }
    pub fn revenue(&self, b: &Budget, o: u16) -> f64 {
        self.tax_revenue(b, o).iter().sum::<f64>() + self.income(o) * OTHER_REV / 100.0 + self.union_funds(o)
    }
    // structural funds from a union's common budget (millions a year; unions.rs), and the contribution to it
    pub fn union_funds(&self, o: u16) -> f64 {
        self.income(o) * self.union_transfer(o).max(0.0) / 100.0
    }
    pub fn union_fee(&self, o: u16) -> f64 {
        self.income(o) * (-self.union_transfer(o)).max(0.0) / 100.0
    }
    // what the mining tax brings
    pub fn res_rent(&self, o: u16) -> f64 {
        match self.bud(o) {
            Some(b) => self.tax_revenue(b, o)[T_NDPI],
            None => 0.0,
        }
    }
    // mining rent of regions pledged against loans, or handed over as concessions after a default: it goes to the
    // creditor, not the budget
    fn pledged_rent(&self, b: &Budget) -> f64 {
        let rent = |r: i64| self.g.rva.get(r as usize).copied().unwrap_or(0.0) * 0.5;
        let p = self.g.player;
        b.loans.iter().filter(|l| l.region >= 0).map(|l| rent(l.region)).sum::<f64>()
            + self.g.conc.iter().filter(|c| self.g.owner.get(c[0] as usize) == Some(&p)).map(|c| rent(c[0])).sum::<f64>()
    }
    // what a region pledged against a loan gives the creditor a year: its mining rent and a share of the taxes
    // collected there (2 % of its GDP), so any region can be put up, a rich mining one for more
    pub fn pledge_income(&self, r: usize) -> f64 {
        self.g.rva.get(r).copied().unwrap_or(0.0) * 0.5 + self.g.gdp.get(r).copied().unwrap_or(0.0).max(0.0) * 0.02
    }
    // the most a lender gives against a region: five years of what it brings, at most a tenth of GDP
    pub fn pledge_limit(&self, r: usize) -> f64 {
        (self.pledge_income(r) * 5.0).min(self.income(self.g.player).max(1.0) * 0.1)
    }
    // a loan against a region: the player picks the region, the lender, the sum (tenths of a % of GDP, capped by
    // what the region is worth) and the term
    pub fn pledge_loan(&mut self, r: usize, lender: u16, amount: i64, years: i64) {
        let p = self.g.player;
        if self.bud(p).is_none() {
            self.econ_init_all();
        }
        let Some(mut b) = self.bud(p).cloned() else { return };
        b.migrate();
        let gdp = self.income(p).max(1.0);
        let lim = self.pledge_limit(r);
        let v = if amount > 0 { (gdp * amount as f64 / 1000.0).min(lim) } else { lim };
        if r >= self.g.owner.len() || self.g.owner[r] != p || lim <= 0.0 {
            self.toast("Этот регион нельзя заложить");
            return;
        } else if b.loans.iter().any(|l| l.region == r as i64) {
            self.toast("Этот регион уже в залоге");
            return;
        }
        match self.lender_rate(lender, p) {
            Err(why) => self.toast(why),
            Ok(_) if self.g.nat[lender as usize].money < v => self.toast(format!("У {} нет столько свободных денег", self.nm(lender))),
            Ok(_) => {
                self.g.nat[lender as usize].money -= v;
                self.take_loan(&mut b, 4, lender as i64, r as i64, v, years.clamp(1, 30));
            }
        }
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        b.rate = self.interest_rate(&b, p);
        b.interest = self.interest_total(&b, p);
        self.set_bud(p, b);
        self.dirty_ui = true;
    }
    // what the army and divisions cost a year: the defence line never falls below it
    pub fn army_upkeep(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        n.army * 0.000015 * 365.0 + self.div_upkeep(o) * 12.0
    }
    pub fn budget_line_cost(&self, b: &Budget, o: u16, k: usize) -> f64 {
        let v = self.income(o) * b.spend[k] / 100.0;
        // the player's army is paid from this line (the computer nations pay theirs from their war chest)
        if k == L_DEF && o == self.g.player {
            v.max(self.army_upkeep(o))
        } else {
            v
        }
    }
    pub fn spending(&self, b: &Budget, o: u16) -> f64 {
        (0..NSPEND).map(|k| self.budget_line_cost(b, o, k)).sum::<f64>() + self.union_fee(o) + self.reserve_fund(o)
    }
    // the government's reserve for the player's own decisions (divisions, research, operations): 2 % of GDP a
    // year goes to the treasury; it is spending like any other, but the treasury never starves while the budget
    // runs a deficit (the deficit is borrowed)
    pub fn reserve_fund(&self, o: u16) -> f64 {
        if o == self.g.player { self.income(o) * 0.02 } else { 0.0 }
    }
    // the burden the statutory taxes would make without the shadow economy (what people feel)
    pub fn tax_burden_gross(&self, b: &Budget, o: u16) -> f64 {
        self.tax_burden(b, o) / (1.0 - b.shadow).max(0.5)
    }
    // tax burden, % of GDP (taxes and fees: not the union's funds)
    pub fn tax_burden(&self, b: &Budget, o: u16) -> f64 {
        let gdp = self.income(o).max(1.0);
        (self.revenue(b, o) - self.union_funds(o)) / gdp * 100.0
    }
    // pensions and benefits an ageing population needs, % of GDP (OECD: ~0.45 points per point of 65+)
    pub fn social_need(&self, b: &Budget) -> f64 {
        2.0 + 45.0 * b.age[2]
    }
    // the market rate on public debt, % a year
    pub fn interest_rate(&self, b: &Budget, o: u16) -> f64 {
        let gdp = self.income(o).max(1.0);
        let stab = self.g.nat[o as usize].stab;
        let dg = b.debt / gdp * 100.0;
        // markets look at the primary deficit (before interest): otherwise interest would feed on itself
        let deficit = ((b.exp - b.rev) / gdp * 100.0).max(0.0);
        // at war: lenders fear less for a nation with stronger military allies behind it
        let war = if self.at_war_any(o) { if self.union_shield(o) { 0.75 } else { 1.5 } } else { 0.0 };
        // after a default the markets charge a lot more for years
        let burnt = if b.default_until > self.g.day { 6.0 } else { 0.0 };
        // the steep premium starts past ~100 % of GDP, or past the debt this state already carries (Japan
        // borrows at home in its own currency: the markets know it)
        let steep = 0.08 * (dg - b.d0.max(100.0)).max(0.0);
        (1.0 + 1.0 * b.infl.max(0.0) + 0.02 * dg + 0.25 * deficit + steep + 0.08 * (60.0 - stab).max(0.0) + war + burnt + b.spread).clamp(0.3, 45.0)
    }
    pub fn at_war_any_pub(&self, o: u16) -> bool {
        self.at_war_any(o)
    }
    fn at_war_any(&self, o: u16) -> bool {
        if o == self.g.player {
            !self.g.war.is_empty()
        } else {
            self.g.aw_t.keys().any(|&k| (k >> 16) as u16 == o || (k & 0xffff) as u16 == o) || self.g.war.contains(&o)
        }
    }
    fn deficit_pct(&self, b: &Budget, o: u16) -> f64 {
        let gdp = self.income(o).max(1.0);
        (self.spending(b, o) + self.interest_total(b, o) - self.revenue(b, o)) / gdp * 100.0
    }
    // taxes raised lately (rates against those people are used to) take spending power: the deficit term already
    // counts ~0.4 of a point of output per point of GDP; tax-based consolidations cost about twice that over two
    // years (IMF WEO Oct 2010 ch. 3: 1 % of GDP -> -1.3 %; Alesina, Favero & Giavazzi 2019: ~2 %; Romer & Romer
    // 2010: up to 3 %), consumption taxes hitting demand fastest. The extra is ~0.7 per point, fading in ~3 years
    pub fn tax_impulse(&self, b: &Budget, o: u16) -> f64 {
        let c = self.compliance(b, o) * if b.teff > 0.0 { b.teff } else { 1.0 } * (1.0 - b.shadow);
        let sb = |t: &dyn Fn(usize) -> f64| (0..NTAX).filter(|&k| k != T_NDPI).map(|k| TAXES[k].base * t(k)).sum::<f64>();
        -0.7 * (sb(&|k| b.tax[k]) - sb(&|k| b.tr(k))) * c
    }
    // the target of the output gap (% of potential): fiscal impulse, real interest rate, confidence, war
    fn gap_target(&self, b: &Budget, o: u16) -> f64 {
        let gdp = self.income(o).max(1.0);
        let dg = b.debt / gdp * 100.0;
        let stab = self.g.nat[o as usize].stab;
        let real_rate = b.rate - b.infl;
        let mut t = (self.deficit_pct(b, o) - 2.0).clamp(-8.0, 10.0) * if dg > 100.0 { 0.15 } else { 0.4 };
        t -= (real_rate - 2.0).max(-4.0) * 0.25;
        t += (stab - 60.0) * 0.03;
        // the partners' boom or slump spills over inside an economic union
        t += 0.3 * self.union_gap(o);
        // strikes and a banking crisis (the player's groups)
        t += self.group_gap(b);
        // a tax rise squeezes demand beyond what the smaller deficit does, until people get used to it
        t += self.tax_impulse(b, o);
        // sanctions bite as hard as the share of the world economy that imposes them (a full blockade ~ -5 %)
        t -= 5.0 * b.sanc;
        // dearer imported fuel and metals take spending power away (a terms-of-trade shock)
        t -= b.tot.max(0.0) * 0.6;
        if self.at_war_any(o) {
            t -= 2.0;
        }
        t.clamp(-15.0, 6.0)
    }
    // growth over the next year and where it comes from (percentage points): the change of potential output
    // split into its inputs, plus the demand gap moving toward its target
    pub fn growth_factors(&self, b: &Budget, o: u16) -> Vec<Factor> {
        let gdp = self.income(o).max(1.0);
        let invest = (b.inv + b.g(INFRA)) / 100.0 * gdp;
        let dk = (invest - DEPREC * b.k) / b.k.max(1.0);
        let popg = (b.birth - b.death) / 1000.0;
        let ageing = -0.02 * (b.age[2] - 0.15).max(0.0) * 10.0;
        let dh = self.human_target(b) / b.human.max(0.1) - 1.0;
        let (cust, subs) = self.policy_tfp(b, o);
        let ttfp = self.tax_tfp(b);
        let da = self.tfp_growth(b, o) - cust - subs - ttfp;
        // the taxes: labour supply moving toward what the present rates give (half the way in a year), their
        // squeeze on demand fading, their pull on investment and innovation
        let mut lt = b.clone();
        lt.tlag = lt.tax.clone();
        let lab = (1.0 - ALPHA) * ((self.labour_tax(&lt) / self.labour_tax(b).max(0.01)).powf(0.5) - 1.0) * 100.0;
        let imp = self.tax_impulse(b, o);
        let gap_move = (self.gap_target(b, o) - imp - b.gap) * 0.85;
        let p = &self.g.market.price;
        let mut f: Vec<Factor> = vec![
            ("Капитал (инвестиции)", ALPHA * dk * 100.0),
            ("Рабочая сила (демография)", (1.0 - ALPHA) * (popg + ageing / 100.0) * 100.0),
            ("Человеческий капитал", (1.0 - ALPHA) * (dh / 10.0) * 100.0),
            ("Производительность (технологии)", da * 100.0),
            ("Пошлины (меньше торговли)", cust * 100.0),
            ("Субсидии промышленности и селу", subs * 100.0),
            ("Спрос (бюджет, ставки)", gap_move),
        ];
        if lab.abs() > 0.005 {
            f.push(("Налоги: занятость (налоговый клин)", lab));
        }
        if ttfp.abs() > 0.00005 {
            f.push(("Налоги: инновации и бегство капитала", ttfp * 100.0));
        }
        if imp.abs() > 0.02 {
            f.push(("Налоги: сжатие спроса", imp * 0.85));
        }
        if b.resva > 0.0 && gdp > 0.0 {
            // the commodity sector: its value moves with world prices (an export windfall or a slump)
            let avg = (0..NCOM).map(|g| p[g]).sum::<f64>() / NCOM as f64;
            f.push(("Сырьевой сектор (цены)", (avg - 1.0) * b.resva / gdp * 100.0 * 0.3));
        }
        if b.tot > 0.05 {
            f.push(("Дорогой импорт сырья", -b.tot * 0.6));
        }
        if b.mob > 0.5 {
            f.push(("Мобилизация", -(1.0 - ALPHA) * b.mob * 0.1));
        }
        if self.at_war_any(o) {
            f.push(("Война (уверенность, торговля)", -1.0));
        }
        // regions fought over or occupied lose ~1.5 % of their output a month (factories, roads, homes)
        let zoned = self.zoned_regions();
        let hit: f64 = self.terr(o).iter().filter(|r| zoned.contains(r)).map(|&r| (self.g.gdp[r as usize] - self.g.rva.get(r as usize).copied().unwrap_or(0.0)).max(0.0)).sum();
        if hit > 0.0 {
            f.push(("Разрушения в зонах боёв", -hit / gdp * (1.0 - 0.985f64.powi(12)) * 100.0));
        }
        if b.sanc > 0.02 {
            f.push(("Санкции", -5.0 * b.sanc * 0.85));
        }
        // a union's market builds up (or, after leaving, fades) over ~5 years; its funds are invested
        if b.ul >= 0.0 {
            let du = (self.union_level(o) - b.ul) / 60.0 * 12.0 * 100.0;
            if du.abs() > 0.005 {
                f.push(("Экономический союз (рынок)", du));
            }
        }
        // what the interest groups do: strikes, a banking crisis, capital fleeing an angry business
        if !b.gt0.is_empty() {
            let gg = self.group_gap(b);
            if gg < -0.05 {
                f.push(("Забастовки и кризисы", gg * 0.85));
            }
            if b.grp[crate::groups::G_BIZ] < 40.0 {
                f.push(("Бегство капитала", -ALPHA * 0.0003 * (40.0 - b.grp[crate::groups::G_BIZ]) * 12.0 * 100.0));
            }
        }
        let funds = self.union_funds(o);
        if funds > 0.0 {
            f.push(("Фонды союза (инвестиции)", ALPHA * funds / b.k.max(1.0) * 100.0));
        }
        f
    }
    fn human_target(&self, b: &Budget) -> f64 {
        let raw = b.g(EDU) / 4.5 * (0.7 + 0.3 * b.g(HEALTH) / 5.5);
        if b.h0 > 0.0 {
            raw / b.h0
        } else {
            raw
        }
    }
    // private investment the taxes on capital add or take (% of GDP) against the start: Djankov et al. 2010 (AEJ
    // Macro: 10 points of effective profit tax, -2.2 points of investment to GDP); the cost of equity through
    // dividend taxes (Yagan 2015 finds little, Becker et al. 2013 some: ~0.08); bank levies cut lending (~0.12);
    // a wealth tax drives capital abroad (~1 point of investment per point of tax: Brulhart et al. 2022)
    pub fn tax_inv(&self, b: &Budget) -> f64 {
        let d = |k: usize| b.tax[k] - b.t0(k);
        -0.22 * (corp_rate(&|k| b.tax[k]) - corp_rate(&|k| b.t0(k))) - 0.08 * d(T_DIV) - 0.12 * d(T_BANK) - 0.05 * d(T_CARBON) - 1.0 * d(T_WEALTH)
    }
    // productivity growth taxes add or take a year: innovation answers the net-of-tax return of inventors and
    // firms (Akcigit, Grigsby, Nicholas & Stantcheva 2022, QJE: elasticity ~0.8 to the top personal rate, ~0.6
    // to the profit tax) on the ~0.6 %/yr of the frontier's growth that comes from new ideas; the rich leaving
    // (wealth, inheritance, luxury); dearer energy, fewer tourists, dearer foreign services, less bank credit
    pub fn tax_tfp(&self, b: &Budget) -> f64 {
        let net = |k: usize, t: &dyn Fn(usize) -> f64| (1.0 - t(k) / 100.0).max(0.05);
        let top = (net(T_HIGH, &|k| b.tl(k)) / net(T_HIGH, &|k| b.t0(k))).powf(0.8);
        let corp = ((1.0 - corp_rate(&|k| b.tl(k)) / 100.0) / (1.0 - corp_rate(&|k| b.t0(k)) / 100.0).max(0.05)).powf(0.6);
        let d = |k: usize| b.tl(k) - b.t0(k);
        0.006 * (top * corp - 1.0) - d(T_WEALTH) * 0.0015 - d(T_INHER) * 0.00005 - d(T_LUX) * 0.00005 - d(T_CARBON) * 0.0003 - d(T_TOUR) * 0.0002
            - d(T_DIGI) * 0.0002
            - d(T_BANK) * 0.0002
    }
    // productivity effects of trade and industrial policy: tariffs cut trade (~-0.06 pt a year per point above
    // 4 %), subsidies help a little (and less the more is spent)
    fn policy_tfp(&self, b: &Budget, o: u16) -> (f64, f64) {
        let t = |k: usize| b.tax.get(k).copied().unwrap_or(0.0);
        let s = |k: usize| b.spend.get(k).copied().unwrap_or(0.0);
        // inside a customs union most trade is with the partners and pays no tariff
        let cust = -(t(T_CUST) - 4.0) * 0.0006 * (1.0 - self.union_tariff_relief(o));
        let subs = (s(L_IND).sqrt() - 0.63) * 0.002 + (s(L_AGRI).sqrt() - 0.63) * 0.0008;
        (cust, subs)
    }
    // productivity growth a year: the frontier's ~1 %, catch-up for poorer economies, science, institutions,
    // high inflation and taxes on innovation as drags
    fn tfp_growth(&self, b: &Budget, o: u16) -> f64 {
        let pc = self.gdp_pc(o);
        let stab = self.g.nat[o as usize].stab;
        let catch = 0.018 * (1.0 - (pc / 60000.0).min(1.0)).powf(1.5);
        let sci = (b.g(SCI) - 0.8) * 0.003;
        let inst = (stab - 60.0) * 0.0002;
        let infl = -(b.infl - 6.0).max(0.0) * 0.0008;
        // the overall burden: across rich countries 10 points more taxes to GDP go with 0.5-1 point slower growth
        // (Bergh & Henrekson 2011, J. Econ. Surveys; Romero-Avila & Strauch 2008); and what changed rates do to
        // innovation and the rich (`tax_tfp`)
        let tax = -(self.tax_burden(b, o) - 30.0).max(0.0) * 0.0004 + self.tax_tfp(b);
        let (cust, subs) = self.policy_tfp(b, o);
        0.01 + catch + sci + inst + infl + tax + cust + subs
    }
    // a month of a nation's economy
    pub fn econ_month(&mut self, o: u16) {
        if self.bud(o).map_or(true, |b| b.k <= 0.0) {
            self.budget_init(o);
        }
        let me = self.g.player;
        let mut b = self.bud(o).cloned().unwrap();
        let gdp = self.income(o).max(1.0);
        // consumption taxes raised or cut this month move the price level at once (Benedek, de Mooij, Keen &
        // Wingender 2020: a standard VAT rate passes ~fully into the prices of what it covers, ~60 % of the CPI;
        // excise ~7 %, energy ~8 % of the basket; Amiti, Redding & Weinstein 2019: tariffs pass through ~fully to
        // imports, ~20 % of the basket). It stays in the year-on-year inflation for about a year
        b.tax_anchor();
        let lvl = |k: usize, w: f64, b: &Budget| w * (b.tax[k] - b.tprev[k]) / (100.0 + b.tprev[k]) * 100.0;
        let jump = lvl(T_VAT, 0.6, &b) + lvl(T_EXC, 0.07, &b) + lvl(T_CARBON, 0.08, &b) + lvl(T_CUST, 0.2, &b);
        let pshock0 = b.pshock;
        b.pshock = b.pshock * 11.0 / 12.0 + jump;
        b.tprev = b.tax.clone();
        // behaviour and habits follow the rates
        b.tax_adjust();
        // social policy per person: a budget saved before it takes it from its lines; otherwise the lines follow
        // the amounts (more pensioners, more jobless, a smaller economy: a bigger share of GDP)
        if b.mw <= 0.0 {
            self.social_init(&mut b, o);
        } else {
            self.pp_to_spend(&mut b, o);
        }
        // land won or lost since last month (or GDP destroyed in the fighting): the capital stock follows the
        // economy it belongs to, and productivity is set again so the model goes on from the new level
        let nonres = (gdp - self.nation_rva(o)).max(gdp * 0.05);
        if b.nonres <= 0.0 {
            // a budget saved before the commodity markets existed
            b.nonres = nonres;
            self.recalibrate(&mut b, o);
        } else if (nonres / b.nonres - 1.0).abs() > 0.0005 {
            b.k *= nonres / b.nonres;
            b.nonres = nonres;
            self.recalibrate(&mut b, o);
        }
        // the share of working-age people under arms (the computer nations' armies are capped: their numbers
        // are a war-game abstraction)
        let lf = (self.pop_of(o) * b.age[1] * PARTICIPATION).max(1.0);
        b.mob = (self.g.nat[o as usize].army / lf * 100.0).min(if o == me { 30.0 } else { 3.0 });
        // terms of trade: what this nation's net imports of fuel and metals cost over the start prices
        // ... less as the nation's own energy technology improves (research.rs)
        b.tot = self.import_burden(o) / gdp * 100.0 * self.energy_relief(o);
        // sanctions: worked out every quarter (they need everyone's view of this nation)
        if b.months % 3 == 0 {
            b.sanc = self.sanctions(o);
        }
        b.rev = self.revenue(&b, o);
        b.exp = self.spending(&b, o);
        b.rate = self.interest_rate(&b, o);
        // the old debt rolls over into new bonds at the market rate (~1/84 of it a month)
        if b.eff > 0.0 {
            b.eff += (b.rate - b.eff) / 84.0;
        }
        b.interest = self.interest_total(&b, o);
        // inflation eats the debt in the national currency (the model's GDP is in constant dollars); loans in
        // foreign currency and from creditors keep their value. Past ~50 % a year the debt is mostly in dollars
        b.debt = (b.debt - b.market_debt() * b.infl.clamp(0.0, 50.0) / 1200.0).max(0.0);
        // the computer nations' deficits are borrowed directly (the player's go through the treasury)
        if o != me {
            b.debt = (b.debt + (b.exp + b.interest - b.rev) / 12.0).max(0.0);
        } else {
            self.loans_month(&mut b, o);
        }
        b.crowd *= 0.9;
        // private investment follows the cost of money, the profit tax and confidence
        let base = if b.inv0 > 0.0 { b.inv0 } else { START.iter().find(|x| x.0 == self.w.nations[o as usize].iso).map(|x| x.3).unwrap_or(20.0) };
        let stab = self.g.nat[o as usize].stab;
        // ... and the taxes on capital against the start, and the state's own borrowing at home
        let inv_t = (base - 0.6 * (b.rate - 4.0) + self.tax_inv(&b) - 0.4 * b.crowd + 0.1 * (stab - 60.0) + self.group_inv(&b)
            - if self.at_war_any(o) { if self.union_shield(o) { 1.5 } else { 3.0 } } else { 0.0 })
        .clamp(5.0, 45.0);
        b.inv += (inv_t - b.inv) * 0.05;
        // capital, human capital, public capital, productivity
        b.k += ((b.inv + b.g(INFRA)) / 100.0 * gdp + self.union_funds(o) - DEPREC * b.k) / 12.0;
        // a union's market: productivity moves a sixtieth of the way to what it is worth each month
        let ut = self.union_level(o);
        if b.ul < 0.0 {
            b.ul = ut;
        }
        let nl = b.ul + (ut - b.ul) / 60.0;
        b.tfp *= (1.0 + nl) / (1.0 + b.ul);
        b.ul = nl;
        b.human += (self.human_target(&b) - b.human) / 120.0;
        b.capital += (b.g(INFRA) / 3.5 - b.capital) / 60.0;
        b.tfp *= 1.0 + self.tfp_growth(&b, o) / 12.0;
        // (science feeds the research branches: research.rs)
        // demography: births, deaths and ageing of the three age groups; regions follow the total
        let pop = self.pop_of(o).max(1.0);
        let (mut p0, mut p1, mut p2) = (pop * b.age[0], pop * b.age[1], pop * b.age[2]);
        let births = pop * b.birth / 1000.0 / 12.0;
        let deaths = pop * b.death / 1000.0 / 12.0;
        let up0 = p0 / 15.0 / 12.0;
        let up1 = p1 / 50.0 / 12.0;
        p0 += births - up0 - deaths * 0.05;
        p1 += up0 - up1 - deaths * 0.25;
        p2 += up1 - deaths * 0.70;
        let (p0, p1, p2) = (p0.max(0.0), p1.max(0.0), p2.max(0.0));
        let npop = (p0 + p1 + p2).max(1.0);
        b.age = [p0 / npop, p1 / npop, p2 / npop];
        // birth rates fall as incomes rise (demographic transition), deaths follow age and health care
        let pc = self.gdp_pc(o);
        let w = (pc / 40000.0).clamp(0.0, 1.0);
        let _ = w;
        // the demographic transition: births fall about a quarter for every doubling of income (UN WPP)
        let birth_t = (b.birth0 * (b.pc0 / pc.max(100.0)).powf(0.4)).clamp(5.0, 50.0);
        b.birth += (birth_t - b.birth) / 600.0;
        // deaths: age, health care, clean air and water, and fewer drinkers and smokers when excise is high
        let death_t = (3.0 + 0.35 * b.age[2] * 100.0 - (b.g(HEALTH) - 5.0) * 0.4 - (b.spend[L_ECO] - 0.4) * 0.5 - (b.tax[T_EXC] - 30.0) * 0.008 - b.tax[T_CARBON] * 0.01
            + if self.at_war_any(o) { 1.0 } else { 0.0 })
        .max(3.0);
        b.death += (death_t - b.death) / 120.0;
        // output: potential from the production function, the gap moving toward its demand target
        b.gap += (self.gap_target(&b, o) - b.gap) * 0.15;
        let pot = self.potential(&b, o);
        let target = pot * (1.0 + b.gap / 100.0);
        // the non-commodity economy moves a quarter of the way to that level each month (at most 2 %)
        let k = (1.0 + (target / nonres - 1.0) / 4.0).clamp(0.98, 1.02);
        let pk = npop / pop;
        let zoned = self.zoned_regions();
        for r in self.terr(o).clone() {
            let r = r as usize;
            let rv = self.g.rva.get(r).copied().unwrap_or(0.0);
            let mut base = (self.g.gdp[r] - rv).max(0.0) * k;
            // fighting and occupation destroy factories, roads and homes (~1.5 % of the region a month)
            if zoned.contains(&(r as u32)) {
                base *= 0.985;
            }
            self.g.gdp[r] = base + rv;
            self.g.pop[r] *= pk;
        }
        let new_nonres: f64 = self.terr(o).iter().map(|&r| (self.g.gdp[r as usize] - self.g.rva.get(r as usize).copied().unwrap_or(0.0)).max(0.0)).sum();
        let total = new_nonres + self.nation_rva(o);
        // (a month's jump from land changing hands in an occupied zone is not growth)
        b.growth = b.growth * 0.85 + ((total / gdp).clamp(0.97, 1.03).powf(12.0) - 1.0) * 100.0 * 0.15;
        b.nonres = new_nonres;
        b.resva = self.nation_rva(o);
        // inflation (Phillips): the gap and deficits push it up, it drifts back toward ~3 %
        let deficit = (b.exp - b.rev) / gdp * 100.0;
        // expectations: a country used to high inflation keeps some of it for years (a third gone a year)
        if b.pie == 0.0 {
            b.pie = 3.0;
        }
        b.pie += (3.0 - b.pie) / 30.0;
        let infl_t = b.pie + 0.5 * b.gap + 0.6 * (deficit - 3.0).max(0.0) + 0.5 * b.tot.max(0.0) + if self.at_war_any(o) { 2.0 } else { 0.0 };
        // (the core moves slowly; the one-off price rise from consumption taxes sits on top of it)
        let mut core = b.infl - pshock0;
        core += (infl_t - core) * 0.08;
        b.infl = core + b.pshock;
        // unemployment (Okun): a negative gap puts people out of work
        // ... around the country's own natural rate (South Africa ~30 %, Japan ~2.5 %)
        let natural = (if b.u0 != 0.0 { b.u0 } else { 5.0 }) + self.unemp_policy(&b, o);
        b.unemp += (natural - 0.5 * b.gap - b.unemp) * 0.1;
        b.unemp = b.unemp.clamp(1.5, 40.0);
        // stability: welfare against what an ageing population needs, health and order calm people; taxes,
        // prices and joblessness anger them
        // ... and who pays: the poor (low income tax, VAT, excise), owners (property), farmers, culture
        let t = &b.tax;
        // ... a rise people have not got used to yet (~3 years) angers them, an old one much less (loss aversion
        // and habituation: Kahneman & Tversky; the gilets jaunes rose against a fresh fuel tax)
        let up = |k: usize| (t[k] - b.tr(k)).max(0.0);
        let fresh = -self.tax_impulse(&b, o) / 0.7;
        let ds = (b.g(SOCIAL) - self.social_need(&b)) * 0.06 + (b.g(HEALTH) - 5.5) * 0.05 + (b.g(ADMIN) - 3.5) * 0.08
            - up(T_LOW) * 0.04
            - up(T_VAT) * 0.04
            - up(T_PROP) * 0.6
            - up(T_EXC) * 0.008
            + (b.spend[L_AGRI] - 0.4) * 0.05
            + (b.spend[L_ECO] - 0.4) * 0.03
            + (b.spend[L_CULT] - 0.4) * 0.06
            - fresh.max(0.0) * 0.08
            - (b.infl - 6.0).max(0.0) * 0.08
            - (b.unemp - 8.0).max(0.0) * 0.1
            // small business owners, the rich, drivers and heating bills
            - up(T_SMALL) * 0.02
            - up(T_LUX) * 0.006
            - up(T_INHER) * 0.006
            - up(T_CARBON) * 0.012
            // pensions and the minimum wage against wages, as against the start; pensioners in poverty
            + (self.pension_ratio(&b, o) - b.pr0).clamp(-0.3, 0.3) * 0.15
            - (0.2 - self.pension_ratio(&b, o)).max(0.0) * 0.3
            + (self.kaitz(&b, o) - b.kz0).clamp(-0.2, 0.2) * 0.1;
        // the computer nations' stability keeps its old drift; the economy only nudges it
        let f = if o == me { 1.0 } else { 0.3 };
        let n = &mut self.g.nat[o as usize];
        n.stab = (n.stab + ds * f).clamp(0.0, 100.0);
        // the shadow economy; the player's interest groups, what they do, the events (groups.rs)
        self.groups_month(&mut b, o);
        // the player's army follows what the defence budget can keep
        // a tax on the American tech giants: Washington takes it badly
        if o == me && b.tax[T_DIGI] > 2.0 {
            if let Some(us) = self.w.nations.iter().position(|n| n.iso == "us").map(|i| i as u16) {
                let r = self.g.rel.entry(us).or_insert(0.0);
                *r = (*r - 0.04 * b.tax[T_DIGI]).max(-100.0);
            }
        }
        if o == me {
            let can = (gdp * b.spend[L_DEF] / 100.0 - self.div_upkeep(o) * 12.0).max(0.0) / self.soldier_cost(o);
            let a = self.g.nat[o as usize].army;
            self.g.nat[o as usize].army = a + (can - a) * 0.02;
        } else {
            // governments cut pensions last: unless the deficit is dire the pension per head stays
            let pension = b.pp[0];
            self.ai_fiscal(&mut b, o);
            self.spend_to_pp(&mut b, o);
            if self.deficit_pct(&b, o) < 8.0 && pension > 0.0 {
                b.pp[0] = pension;
                self.pp_to_spend(&mut b, o);
            }
        }
        if o == me {
            let gdp_now = self.income(o);
            b.hist.push([gdp_now as f32, self.pop_of(o) as f32, (b.debt / gdp_now.max(1.0) * 100.0) as f32, b.infl as f32, b.unemp as f32, self.g.nat[o as usize].stab as f32]);
            if b.hist.len() > 240 {
                b.hist.remove(0);
            }
        }
        b.months += 1;
        self.set_bud(o, b);
    }
    // a computer government's budget policy: consolidate when the deficit or debt is high, spend or cut taxes
    // when there is room, arm when at war
    fn ai_fiscal(&self, b: &mut Budget, o: u16) {
        let gdp = self.income(o).max(1.0);
        let deficit = self.deficit_pct(b, o);
        let dg = b.debt / gdp * 100.0;
        // scale every line of a function by `f`
        let scale = |b: &mut Budget, grp: usize, f: f64| {
            for (i, l) in LINES.iter().enumerate() {
                if l.w[grp] > 0.0 {
                    b.spend[i] = (b.spend[i] * f).clamp(0.0, l.max);
                }
            }
        };
        // an ageing state deep in debt raises the retirement age a year, every few years
        if dg > 90.0 && deficit > 3.0 && b.age[2] > 0.15 && b.ra < 67.0 && b.months % 48 == 47 {
            b.ra += 1.0;
        }
        if deficit > 4.0 || (dg > 90.0 && deficit > 1.0) {
            // raise the lowest main tax half a point and trim welfare and investment a little
            let k = (0..=T_SOC).min_by(|&a, &c| (b.tax[a] / TAXES[a].max).partial_cmp(&(b.tax[c] / TAXES[c].max)).unwrap()).unwrap_or(T_VAT);
            b.tax[k] = (b.tax[k] + 0.5).min(TAXES[k].max);
            scale(b, SOCIAL, 0.99);
            scale(b, INFRA, 0.98);
        } else if deficit < 0.5 && dg < 60.0 {
            scale(b, EDU, 1.01);
            scale(b, INFRA, 1.015);
        }
        let need = self.social_need(b);
        if b.g(SOCIAL) < need - 1.0 && deficit < 4.0 {
            scale(b, SOCIAL, 1.01);
        }
        if self.at_war_any(o) {
            b.spend[L_DEF] = (b.spend[L_DEF] + 0.2).min(10.0);
        } else if b.spend[L_DEF] > 4.0 {
            b.spend[L_DEF] -= 0.05;
        }
        // a military union's defence target (NATO): members creep toward it
        let dt = self.defence_target(o);
        if dt > 0.0 && b.spend[L_DEF] + b.spend[L_INTEL] < dt {
            b.spend[L_DEF] = (b.spend[L_DEF] + 0.02).min(LINES[L_DEF].max);
        }
    }
    // a month of every nation's economy
    pub fn econ_month_all(&mut self) {
        if self.g.econ.is_empty() || self.g.budget.is_some() {
            self.econ_init_all();
        }
        self.market_month();
        self.unions_month();
        for o in self.nations() {
            self.econ_month(o);
        }
        self.recalc();
    }
    // yearly commodity output of every region at base prices (millions), from its proven reserves
    pub fn region_prod(&self) -> &Vec<[f64; NCOM]> {
        self.rprod.get_or_init(|| {
            let res = crate::mapmode::build_reserves(&self.w);
            res.iter()
                .enumerate()
                .map(|(i, x)| {
                    let mut v = [0.0; NCOM];
                    for (k, r) in crate::mapmode::RES.iter().enumerate() {
                        if let Some(g) = group(r.id) {
                            v[g] += x[k] * depletion(r.id) * r.usd / 1e6;
                        }
                    }
                    // reserves say what could be pumped, not what is: countries with centuries of reserves
                    // (Venezuela, the Gulf) produce far less than their share; a region's mining output stays
                    // within half of its economy
                    let cap = self.g.gdp.get(i).copied().unwrap_or(0.0) * 0.5;
                    let tot: f64 = v.iter().sum();
                    if tot > cap && tot > 0.0 {
                        let f = cap / tot;
                        v.iter_mut().for_each(|y| *y *= f);
                    }
                    v
                })
                .collect()
        })
    }
    fn zoned_regions(&self) -> std::collections::HashSet<u32> {
        self.g.zones.iter().filter(|z| z.c > 0).map(|z| z.r).collect()
    }
    // how much of a region's output reaches the market: little where it is fought over or occupied, a little
    // less in a country at war (risk, blockades, insurance)
    fn avail(&self, r: usize, zoned: &std::collections::HashSet<u32>) -> f64 {
        if zoned.contains(&(r as u32)) {
            0.2
        } else if self.at_war_any(self.g.owner[r]) {
            0.92
        } else {
            1.0
        }
    }
    fn nation_rva(&self, o: u16) -> f64 {
        self.terr(o).iter().map(|&r| self.g.rva.get(r as usize).copied().unwrap_or(0.0)).sum()
    }
    // a month of the world commodity markets: supply from every region (what war leaves of it), demand from the
    // world economy, prices from both; each region's GDP takes the change of its mines' and wells' value
    // the start of the markets: today's commodity output is already inside every region's GDP
    pub fn market_init(&mut self) {
        let n = self.w.nreg();
        if self.g.rva.len() == n && self.g.market.w0 > 0.0 {
            return;
        }
        let prod = self.region_prod().clone();
        let world: f64 = self.nations().iter().map(|&o| self.income(o)).sum();
        self.g.rva = prod.iter().map(|x| x.iter().sum()).collect();
        let mut s0 = [0.0; NCOM];
        for x in &prod {
            for g in 0..NCOM {
                s0[g] += x[g];
            }
        }
        self.g.market = Market { price: [1.0; NCOM], s0, supply: s0, w0: world.max(1.0), cap: [1.0; NCOM] };
    }
    fn market_month(&mut self) {
        self.market_init();
        let n = self.w.nreg();
        let prod = self.region_prod().clone();
        let zoned = self.zoned_regions();
        let world: f64 = self.nations().iter().map(|&o| self.income(o)).sum();
        // capacity keeps up with world demand (new fields and mines), plus extra investment when prices pay for it
        // (or less when they slump); `cap` holds that extra
        for g in 0..NCOM {
            let c = &mut self.g.market.cap[g];
            if *c <= 0.0 {
                *c = 1.0;
            }
            *c *= 1.0 + (0.03 * (self.g.market.price[g] - 1.0)).clamp(-0.03, 0.06) / 12.0;
        }
        let grow = (world / self.g.market.w0.max(1.0)).powf(0.5);
        let capf = self.g.market.cap.map(|c| c * grow);
        let mut sup = [0.0; NCOM];
        for r in 0..n {
            let a = self.avail(r, &zoned);
            for g in 0..NCOM {
                sup[g] += prod[r][g] * a * capf[g];
            }
        }
        let m = &mut self.g.market;
        for g in 0..NCOM {
            // demand grows with the world economy (income elasticity ~0.5)
            let demand = m.s0[g] * (world / m.w0).powf(0.5);
            let target = (demand / sup[g].max(1.0)).powf(PRICE_POW).clamp(0.25, 5.0);
            m.price[g] += (target - m.price[g]) * 0.3;
        }
        m.supply = sup;
        let price = m.price;
        for r in 0..n {
            let a = self.avail(r, &zoned);
            let v: f64 = (0..NCOM).map(|g| prod[r][g] * a * capf[g] * price[g]).sum();
            let old = self.g.rva[r];
            self.g.gdp[r] = (self.g.gdp[r] + v - old).max(self.g.gdp[r] * 0.1);
            self.g.rva[r] = v;
        }
    }
    // what a nation's net imports of fuel and metals cost over the start prices (millions a year): its use
    // follows its share of the world economy
    fn import_burden(&self, o: u16) -> f64 {
        let m = &self.g.market;
        if m.w0 <= 0.0 {
            return 0.0;
        }
        let prod = self.region_prod();
        let world: f64 = self.nations().iter().map(|&x| self.income(x)).sum::<f64>().max(1.0);
        let share = self.income(o) / world;
        let mut cost = 0.0;
        for g in 0..NCOM {
            let own: f64 = self.terr(o).iter().map(|&r| prod[r as usize][g]).sum();
            let use_ = m.s0[g] * (world / m.w0).powf(0.5) * share;
            cost += (use_ - own) * (m.price[g] - 1.0);
        }
        cost
    }
    // productivity set so the production function gives the present non-commodity output
    fn recalibrate(&self, b: &mut Budget, o: u16) {
        let l = self.labour(b, o);
        let gdp = self.income(o).max(1.0);
        let nonres = (gdp - self.nation_rva(o)).max(gdp * 0.05);
        b.tfp = nonres / (1.0 + b.gap / 100.0) / (b.k.max(1.0).powf(ALPHA) * (b.hc * b.human * l).max(1.0).powf(1.0 - ALPHA));
    }
    // the player's balance a day: revenue minus spending and interest (the treasury takes the rest)
    pub fn budget_daily(&self) -> Option<f64> {
        let p = self.g.player;
        let b = self.bud(p)?;
        Some((self.revenue(b, p) - self.spending(b, p) - self.interest_total(b, p)) / 365.0)
    }
    // the treasury ran dry: the state borrows to pay its bills
    pub fn budget_cover(&mut self) {
        let p = self.g.player;
        let m = self.g.nat[p as usize].money;
        if m < 0.0 {
            if let Some(Some(b)) = self.g.econ.get_mut(p as usize) {
                b.debt += -m;
                self.g.nat[p as usize].money = 0.0;
            }
        }
    }
    // the player's commands. Budget: "tax"/"spend" k ±1 step, "taxset"/"spendset" k to a value (tenths),
    // "preset" k. Debt: "dom" / "euro" / "imf" amount (tenths of a % of GDP) for a term (years), "country"
    // lender amount term, "coll" region lender amount, "repayloan" i, "default" i, "borrow" / "repay" 1 %.
    pub fn budget_cmd(&mut self, what: &str, k: i64, d: i64) {
        self.budget_cmd3(what, k, d, 0)
    }
    pub fn budget_cmd3(&mut self, what: &str, k: i64, d: i64, e: i64) {
        let p = self.g.player;
        if self.bud(p).is_none() {
            self.econ_init_all();
        }
        let Some(mut b) = self.bud(p).cloned() else { return };
        b.migrate();
        let gdp = self.income(p).max(1.0);
        let money = self.g.nat[p as usize].money;
        let ku = k as usize;
        match what {
            "tax" if ku < NTAX => {
                let st = if TAXES[ku].max <= 5.0 { 0.1 } else { 0.5 };
                b.tax[ku] = ((b.tax[ku] + d as f64 * st) * 10.0).round() / 10.0;
                b.tax[ku] = b.tax[ku].clamp(0.0, TAXES[ku].max);
            }
            "taxset" if ku < NTAX => b.tax[ku] = (d as f64 / 10.0).clamp(0.0, TAXES[ku].max),
            "spend" if ku < NSPEND => {
                b.spend[ku] = ((b.spend[ku] + d as f64 * 0.1) * 10.0).round() / 10.0;
                b.spend[ku] = b.spend[ku].clamp(0.0, LINES[ku].max);
            }
            "spendset" if ku < NSPEND => b.spend[ku] = (d as f64 / 10.0).clamp(0.0, LINES[ku].max),
            // a ready budget: functions set for a goal, split among their lines, taxes fitted to the deficit
            "preset" => {
                let need = self.social_need(&b);
                let w = (self.gdp_pc(p) / 40000.0).clamp(0.0, 1.0);
                let def = b.spend[L_DEF] / 0.92;
                let (grp, extra, deficit): ([f64; NGRP], [f64; 5], f64) = match k {
                    // a welfare state: schools, hospitals and pensions first, paid by higher taxes
                    1 => ([1.5, 6.0, 8.0, need + 3.0, 3.0, 1.5, 3.5], [0.6, 0.4, 0.8, 0.6, 0.4], 1.5),
                    // a war economy: a big army, industry for the front, a bigger deficit
                    2 => ([8.0, 3.5, 4.0, (need - 1.0).max(2.0), 3.0, 1.2, 3.0], [0.4, 1.5, 0.2, 0.2, 0.0], 4.0),
                    // growth: roads, energy, science and universities, help to industry, a moderate deficit
                    3 => ([def.min(3.0), 5.5, 5.0, (need - 1.0).max(2.0), 6.0, 2.5, 3.0], [0.5, 1.0, 0.4, 0.3, 0.1], 3.0),
                    // austerity: every function cut, a surplus to pay the debt down
                    4 => ([def, b.g(EDU) * 0.85, b.g(HEALTH) * 0.85, b.g(SOCIAL) * 0.85, b.g(INFRA) * 0.85, b.g(SCI) * 0.85, b.g(ADMIN) * 0.85], [0.2, 0.2, 0.2, 0.2, 0.0], -1.0),
                    // balanced: the usual shares for a country this rich
                    _ => ([def, 3.5 + w, 2.5 + 3.0 * w, need, 3.5, 0.3 + 0.8 * w, 3.5], [0.4, 0.4, 0.4, 0.4, 0.1], 1.0),
                };
                let mut v = split_groups(grp);
                v[L_AGRI] = extra[0];
                v[L_IND] = extra[1];
                v[L_ECO] = extra[2];
                v[L_CULT] = extra[3];
                v[L_AID] = extra[4];
                for i in 0..NSPEND {
                    b.spend[i] = ((v[i].clamp(0.0, LINES[i].max)) * 10.0).round() / 10.0;
                }
                if k == 3 {
                    b.tax[T_CORP] = (b.tax[T_CORP] - 5.0).max(5.0);
                    b.tax[T_MIDB] = (b.tax[T_MIDB] - 5.0).max(5.0);
                    b.tax[T_SMALL] = (b.tax[T_SMALL] - 5.0).max(0.0);
                }
                b.rate = self.interest_rate(&b, p);
                self.fit_taxes(&mut b, p, deficit);
            }
            // old quick actions: borrow / repay 1 % of GDP at the market rate
            "borrow" => self.take_loan(&mut b, 0, -1, -1, gdp * 0.01, 5),
            "repay" => {
                let v = (gdp * 0.01).min(money).min(b.market_debt()).max(0.0);
                b.debt -= v;
                self.g.nat[p as usize].money -= v;
            }
            // bonds sold at home: households and banks buy them (they crowd out private investment)
            "dom" => {
                let v = gdp * (d as f64 / 1000.0).clamp(0.001, 0.1);
                self.take_loan(&mut b, 0, -1, -1, v, e.clamp(1, 30));
                b.crowd += v / gdp * 100.0;
            }
            // eurobonds: the world market, cheaper while the country is trusted, shut under heavy sanctions
            "euro" => {
                if b.sanc > 0.3 || b.default_until > self.g.day {
                    self.toast("Мировые рынки закрыты для вас: санкции или недавний дефолт");
                } else {
                    let v = gdp * (d as f64 / 1000.0).clamp(0.001, 0.1);
                    self.take_loan(&mut b, 1, -1, -1, v, e.clamp(1, 30));
                }
            }
            // the IMF: cheap, at most 10 % of GDP, on condition that the deficit comes down within two years;
            // the West must not be hostile
            "imf" => {
                let us = self.w.nations.iter().position(|n| n.iso == "us").map(|i| i as u16);
                let hostile = us.map_or(false, |u| self.view_of(u, p).0 < -30.0);
                let have: f64 = b.loans.iter().filter(|l| l.kind == 3).map(|l| l.amount).sum();
                let v = gdp * (d as f64 / 1000.0).clamp(0.001, 0.1);
                if hostile {
                    self.toast("МВФ отказывает: Запад против вас");
                } else if have + v > gdp * 0.1 {
                    self.toast("МВФ даёт не больше 10% ВВП");
                } else {
                    self.take_loan(&mut b, 3, -1, -1, v, e.clamp(1, 10));
                }
            }
            // a loan from a country: its rate follows what it thinks of us; it must have the money
            "country" => {
                let lender = k as u16;
                let v = gdp * (e as f64 / 1000.0).clamp(0.001, 0.1);
                match self.lender_rate(lender, p) {
                    Err(why) => self.toast(why),
                    Ok(_) if self.g.nat[lender as usize].money < v => self.toast(format!("У {} нет столько свободных денег", self.nm(lender))),
                    Ok(_) => {
                        self.g.nat[lender as usize].money -= v;
                        self.take_loan(&mut b, 2, lender as i64, -1, v, d.clamp(1, 30));
                        *self.g.rel.entry(lender).or_insert(0.0) += 5.0;
                    }
                }
            }
            // a loan against a region's mining rent: cheap, paid from that rent; the lender gets the rent until
            // it is repaid (and for good, after a default)
            "coll" => {
                let r = k as usize;
                let lender = e as u16;
                let v = self.pledge_limit(r);
                if r >= self.g.owner.len() || self.g.owner[r] != p || v <= 0.0 {
                    self.toast("Этот регион нельзя заложить");
                } else if b.loans.iter().any(|l| l.region == r as i64) {
                    self.toast("Рента этого региона уже в залоге");
                } else {
                    match self.lender_rate(lender, p) {
                        Err(why) => self.toast(why),
                        Ok(_) if self.g.nat[lender as usize].money < v => self.toast(format!("У {} нет столько свободных денег", self.nm(lender))),
                        Ok(_) => {
                            self.g.nat[lender as usize].money -= v;
                            self.take_loan(&mut b, 4, lender as i64, r as i64, v, d.clamp(3, 15));
                        }
                    }
                }
            }
            "repayloan" if ku < b.loans.len() => {
                let v = b.loans[ku].amount;
                if money < v {
                    self.toast("В казне не хватает денег на досрочное погашение");
                } else {
                    let l = b.loans.remove(ku);
                    b.debt = (b.debt - v).max(0.0);
                    self.g.nat[p as usize].money -= v;
                    if l.lender >= 0 {
                        self.g.nat[l.lender as usize].money += v;
                        *self.g.rel.entry(l.lender as u16).or_insert(0.0) += 3.0;
                    }
                    self.toast(format!("Долг погашен: ${}", crate::sim::fmt(v)));
                }
            }
            // a default: the debt is gone, the lender is furious, markets charge far more for three years, a
            // pledged region's rent stays with the lender for good
            "default" if ku < b.loans.len() => {
                let l = b.loans.remove(ku);
                b.debt = (b.debt - l.amount).max(0.0);
                b.default_until = self.g.day + 3 * 360;
                if l.lender >= 0 {
                    self.g.rel.insert(l.lender as u16, -70.0);
                }
                if l.region >= 0 && l.lender >= 0 {
                    self.g.conc.push([l.region, l.lender]);
                }
                let who = if l.lender >= 0 { self.nm(l.lender as u16).to_string() } else { "держатели облигаций".into() };
                let msg = format!("Дефолт: ${} не будет выплачено ({}). Рынки поднимут ставки на 3 года", crate::sim::fmt(l.amount), who);
                self.add_log(msg.clone());
                self.toast(msg);
                let n = &mut self.g.nat[p as usize];
                n.stab -= if l.kind == 0 { 10.0 } else { 3.0 };
            }
            // social policy: k = 0 pension ($ a month per pensioner), 1 unemployment benefit ($ a month), 2 schooling
            // ($ a year per pupil), 3 health care ($ a year per resident), 4 retirement age (years), 5 minimum
            // wage ($ a month); d = the new value in tenths
            "soc" => {
                let v = (d as f64 / 10.0).max(0.0);
                match ku {
                    0..=3 => {
                        let old = b.pp[ku];
                        let (line, per, _) = PP_LINES[ku];
                        // no more than the line's ceiling of GDP
                        let cap = LINES[line].max / 100.0 * gdp * 1e6 / (per * self.recipients(&b, p, ku).max(1.0));
                        b.pp[ku] = v.min(cap).round();
                        // a pension cut hurts at once (a raise is welcome slowly, through stability)
                        if ku == 0 && old > 0.0 && b.pp[0] < old * 0.97 {
                            let cut = (old - b.pp[0]) / old;
                            let n = &mut self.g.nat[p as usize];
                            n.stab = (n.stab - (cut * 30.0).min(10.0)).max(0.0);
                            self.toast(format!("Пенсии урезаны на {:.0}%: пенсионеры протестуют", cut * 100.0));
                        }
                        self.pp_to_spend(&mut b, p);
                    }
                    4 => {
                        let nv = v.round().clamp(50.0, 75.0);
                        let dy = nv - b.ra;
                        // raising the retirement age is among the least popular reforms there are (Russia 2018,
                        // France 2023)
                        let n = &mut self.g.nat[p as usize];
                        if dy > 0.0 {
                            n.stab = (n.stab - 3.0 * dy).max(0.0);
                            self.toast(format!("Пенсионный возраст повышен до {:.0} лет: протесты по стране", nv));
                        } else if dy < 0.0 {
                            n.stab = (n.stab + 1.0 * -dy).min(100.0);
                        }
                        b.ra = nv;
                        self.pp_to_spend(&mut b, p);
                    }
                    5 => b.mw = (v / 5.0).round() * 5.0,
                    _ => {}
                }
            }
            _ => {}
        }
        // lines set as a share of GDP: the amounts per person follow them
        if matches!(what, "spend" | "spendset" | "preset") {
            self.spend_to_pp(&mut b, p);
        }
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        b.rate = self.interest_rate(&b, p);
        b.interest = self.interest_total(&b, p);
        self.set_bud(p, b);
        self.dirty_ui = true;
    }
    // what a country charges to lend to `p` (% a year), or why it will not: friends lend cheap, the hostile not
    // at all
    pub fn lender_rate(&self, lender: u16, p: u16) -> Result<f64, String> {
        if lender == p || (lender as usize) >= self.w.nations.len() || self.terr(lender).is_empty() {
            return Err("Такого кредитора нет".into());
        }
        if self.g.war.contains(&lender) {
            return Err(format!("{} воюет с вами", self.nm(lender)));
        }
        let v = self.view_of(lender, p).0;
        if v < -10.0 {
            return Err(format!("{} не даёт в долг: слишком плохие отношения", self.nm(lender)));
        }
        let base = self.bud(lender).map(|b| b.rate).unwrap_or(4.0).max(2.0);
        Ok((base + 1.0 + (40.0 - v).max(0.0) / 20.0).clamp(1.5, 18.0))
    }
    // a new loan: the money goes to the treasury, the debt grows
    fn take_loan(&mut self, b: &mut Budget, kind: u8, lender: i64, region: i64, amount: f64, years: i64) {
        let p = self.g.player;
        let market = self.interest_rate(b, p);
        let rate = match kind {
            0 => market,
            // eurobonds: a little cheaper while trusted, dearer for a poor or sanctioned country
            1 => (market - 0.5 + b.sanc * 10.0 + if self.gdp_pc(p) < 10000.0 { 1.5 } else { 0.0 }).max(0.8),
            3 => 2.5,
            2 => self.lender_rate(lender as u16, p).unwrap_or(market),
            // against a pledge: two points below what the lender would ask
            _ => (self.lender_rate(lender as u16, p).unwrap_or(market) - 2.0).max(1.0),
        };
        b.loans.push(Loan { kind, lender, region, amount, rate, months: years * 12, broke: false, start: self.g.day });
        b.debt += amount;
        self.g.nat[p as usize].money += amount;
        let what = match kind {
            0 => format!("Выпущены облигации внутреннего займа на {} лет", years),
            1 => format!("Размещены еврооблигации на {} лет", years),
            2 => format!("Кредит от «{}» на {} лет", self.nm(lender as u16), years),
            3 => format!("МВФ дал кредит на {} лет: дефицит должен опуститься ниже 3% за два года", years),
            _ => format!("Кредит от «{}» под залог региона «{}» на {} лет", self.nm(lender as u16), self.rn[region as usize], years),
        };
        let msg = format!("{}: +${} под {:.1}%", what, crate::sim::fmt(amount), rate);
        self.add_log(msg.clone());
        self.toast(msg);
    }
    // a month of the player's loans: principal paid back in equal parts (a pledged loan from its rent first),
    // the IMF checks its condition
    fn loans_month(&mut self, b: &mut Budget, p: u16) {
        let gdp = self.income(p).max(1.0);
        let primary = (self.spending(b, p) - self.revenue(b, p)) / gdp * 100.0;
        let mut done = Vec::new();
        for (i, l) in b.loans.iter_mut().enumerate() {
            let part = l.amount / l.months.max(1) as f64;
            l.amount -= part;
            l.months -= 1;
            b.debt = (b.debt - part).max(0.0);
            // a pledged region's rent pays it; anything else from the treasury
            let from_rent = if l.region >= 0 { (self.g.rva.get(l.region as usize).copied().unwrap_or(0.0) * 0.5 / 12.0).min(part) } else { 0.0 };
            self.g.nat[p as usize].money -= part - from_rent;
            if l.lender >= 0 {
                self.g.nat[l.lender as usize].money += part;
            }
            if l.kind == 3 && !l.broke && self.g.day - l.start > 720 && primary > 3.0 {
                l.broke = true;
                l.rate += 3.0;
                self.toasts.push("МВФ: условие нарушено, дефицит выше 3%. Ставка по кредиту +3 п.п.".into());
            }
            if l.months <= 0 || l.amount <= 1e-6 {
                done.push(i);
            }
        }
        // concessions: the rent of regions lost to creditors after a default
        for c in self.g.conc.clone() {
            if self.g.owner.get(c[0] as usize) == Some(&p) {
                let v = self.g.rva.get(c[0] as usize).copied().unwrap_or(0.0) * 0.5 / 12.0;
                // and the share of the region's taxes, out of the treasury
                let t = self.g.gdp.get(c[0] as usize).copied().unwrap_or(0.0).max(0.0) * 0.02 / 12.0;
                self.g.nat[c[1] as usize].money += v + t;
                self.g.nat[p as usize].money -= t;
            }
        }
        for i in done.into_iter().rev() {
            let l = b.loans.remove(i);
            let s = format!("Кредит выплачен: {}", LOAN_KINDS[l.kind as usize]);
            self.add_log(s);
        }
    }
}

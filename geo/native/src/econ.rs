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

pub const NTAX: usize = 4;
pub const NSPEND: usize = 7;

// taxes: name, base as a share of GDP, default rate (%), the range the player may set
pub struct Tax {
    pub name: &'static str,
    pub base: f64,
    pub def: f64,
    pub max: f64,
}
pub const TAXES: [Tax; NTAX] = [
    Tax { name: "Подоходный налог", base: 0.42, def: 15.0, max: 60.0 },
    Tax { name: "Налог на прибыль", base: 0.12, def: 20.0, max: 50.0 },
    Tax { name: "НДС", base: 0.55, def: 15.0, max: 30.0 },
    Tax { name: "Социальные взносы", base: 0.42, def: 14.0, max: 40.0 },
];

// spending lines (COFOG): name, default % of GDP, maximum
pub struct Line {
    pub name: &'static str,
    pub def: f64,
    pub max: f64,
}
pub const LINES: [Line; NSPEND] = [
    Line { name: "Оборона", def: 2.0, max: 25.0 },
    Line { name: "Образование", def: 4.5, max: 12.0 },
    Line { name: "Здравоохранение", def: 5.5, max: 15.0 },
    Line { name: "Социальная защита и пенсии", def: 9.0, max: 30.0 },
    Line { name: "Инфраструктура и транспорт", def: 3.5, max: 12.0 },
    Line { name: "Наука и технологии", def: 0.8, max: 5.0 },
    Line { name: "Госуправление и правопорядок", def: 3.5, max: 10.0 },
];
const DEF: usize = 0;
const EDU: usize = 1;
const HEALTH: usize = 2;
const SOCIAL: usize = 3;
const INFRA: usize = 4;
const SCI: usize = 5;
const ADMIN: usize = 6;
// non-tax revenue (state companies, rents, fees), % of GDP
const OTHER_REV: f64 = 2.5;

#[derive(Serialize, Deserialize, Clone)]
pub struct Budget {
    pub tax: [f64; NTAX],
    pub spend: [f64; NSPEND],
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
}
impl Default for Budget {
    fn default() -> Self {
        Budget {
            tax: TAXES.map(|t| t.def),
            spend: LINES.map(|l| l.def),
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
    fn set_bud(&mut self, o: u16, b: Budget) {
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
            let fresh = self.bud(o).map_or(true, |b| b.k <= 0.0);
            if fresh {
                self.budget_init(o);
            }
        }
    }
    pub fn budget_init(&mut self, o: u16) {
        let gdp = self.income(o).max(1.0);
        let pc = self.gdp_pc(o);
        let iso = self.w.nations[o as usize].iso.clone();
        let mut b = self.bud(o).cloned().unwrap_or_default();
        let w = (pc / 40000.0).clamp(0.0, 1.0);
        let start = START.iter().find(|x| x.0 == iso);
        // production side
        b.k = gdp * (2.5 + 1.0 * w);
        b.hc = 1.5 + 2.2 * w.sqrt();
        b.inv = start.map(|x| x.3).unwrap_or(15.0 + 8.0 * w);
        // demography
        let old = start.map(|x| x.1).unwrap_or(3.0 + 19.0 * w.powf(1.3));
        let young = start.map(|x| x.2).unwrap_or(44.0 - 28.0 * w);
        b.age = [young / 100.0, 1.0 - (young + old) / 100.0, old / 100.0];
        let g = self.w.nations[o as usize].g;
        b.death = start.map(|x| x.5).unwrap_or(5.0 + 0.3 * old);
        b.birth = start.map(|x| x.4).unwrap_or((b.death + g * 1000.0).max(5.0));
        b.birth0 = b.birth;
        b.pc0 = pc.max(500.0);
        // fiscal side (the player's may already exist: keep its policy, add what is missing)
        if b.months == 0 {
            b.debt = gdp * if pc > 30000.0 { 0.75 } else if pc > 10000.0 { 0.55 } else { 0.45 };
            b.spend[EDU] = 3.5 + 1.0 * w;
            b.spend[HEALTH] = 2.5 + 3.0 * w;
            b.spend[SOCIAL] = (2.0 + 0.45 * old).min(20.0);
            b.spend[SCI] = 0.3 + 0.8 * w;
            b.spend[DEF] = (self.g.nat[o as usize].army * self.soldier_cost(o) / gdp * 100.0).clamp(0.6, 8.0);
            b.spend[DEF] = (b.spend[DEF] * 10.0).round() / 10.0;
            b.rate = self.interest_rate(&b, o);
            // taxes set so the state starts with a deficit of ~2 % of GDP, as most real ones do
            let need = self.spending(&b, o) + b.debt * b.rate / 100.0 - gdp * 0.02;
            for _ in 0..30 {
                let r = self.revenue(&b, o);
                let f = (need / r.max(1.0)).clamp(0.9, 1.1);
                for k in 0..NTAX {
                    b.tax[k] = (b.tax[k] * f).clamp(0.0, TAXES[k].max);
                }
            }
            for k in 0..NTAX {
                b.tax[k] = (b.tax[k] * 2.0).round() / 2.0;
            }
        }
        // productivity calibrated so the production function gives today's non-commodity GDP
        b.gap = 0.0;
        b.nonres = (gdp - self.nation_rva(o)).max(gdp * 0.05);
        self.recalibrate(&mut b, o);
        b.rev = self.revenue(&b, o);
        b.exp = self.spending(&b, o);
        b.rate = self.interest_rate(&b, o);
        b.interest = b.debt * b.rate / 100.0;
        self.set_bud(o, b);
    }
    // people at work (millions of person-years are not needed: the scale cancels in the calibration)
    fn labour(&self, b: &Budget, o: u16) -> f64 {
        self.pop_of(o) * b.age[1] * PARTICIPATION * (1.0 - b.unemp / 100.0) * (1.0 - b.mob / 100.0)
    }
    // potential output of the production function (millions a year)
    fn potential(&self, b: &Budget, o: u16) -> f64 {
        b.tfp * b.k.max(1.0).powf(ALPHA) * (b.hc * b.human * self.labour(b, o)).max(1.0).powf(1.0 - ALPHA)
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
        (0.6 + 0.3 * n.stab / 100.0 + 0.05 * (b.spend[ADMIN] - 3.5) + if self.gdp_pc(o) > 20000.0 { 0.1 } else { 0.0 }).clamp(0.35, 0.98)
    }
    // revenue by tax (millions a year); high rates shrink their own base (the Laffer effect)
    pub fn tax_revenue(&self, b: &Budget, o: u16) -> Vec<f64> {
        let gdp = self.income(o);
        let c = self.compliance(b, o);
        (0..NTAX)
            .map(|k| {
                let r = b.tax[k] / 100.0;
                gdp * TAXES[k].base * r * (1.0 - 0.9 * r * r).max(0.1) * c
            })
            .collect()
    }
    pub fn revenue(&self, b: &Budget, o: u16) -> f64 {
        self.tax_revenue(b, o).iter().sum::<f64>() + self.income(o) * OTHER_REV / 100.0 + self.res_rent(o)
    }
    // royalties and state oil and mining companies: about a third of the value of what is extracted
    pub fn res_rent(&self, o: u16) -> f64 {
        self.terr(o).iter().map(|&r| self.g.rva.get(r as usize).copied().unwrap_or(0.0)).sum::<f64>() * 0.33
    }
    // what the army and divisions cost a year: the defence line never falls below it
    pub fn army_upkeep(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        n.army * 0.000015 * 365.0 + self.div_upkeep(o) * 12.0
    }
    pub fn budget_line_cost(&self, b: &Budget, o: u16, k: usize) -> f64 {
        let v = self.income(o) * b.spend[k] / 100.0;
        // the player's army is paid from this line (the computer nations pay theirs from their war chest)
        if k == DEF && o == self.g.player {
            v.max(self.army_upkeep(o))
        } else {
            v
        }
    }
    pub fn spending(&self, b: &Budget, o: u16) -> f64 {
        (0..NSPEND).map(|k| self.budget_line_cost(b, o, k)).sum()
    }
    // tax burden, % of GDP
    pub fn tax_burden(&self, b: &Budget, o: u16) -> f64 {
        let gdp = self.income(o).max(1.0);
        self.revenue(b, o) / gdp * 100.0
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
        let war = if self.at_war_any(o) { 1.5 } else { 0.0 };
        (1.0 + 1.0 * b.infl.max(0.0) + 0.02 * dg + 0.25 * deficit + 0.08 * (dg - 100.0).max(0.0) + 0.08 * (60.0 - stab).max(0.0) + war).clamp(0.5, 45.0)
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
        (self.spending(b, o) + b.debt * b.rate / 100.0 - self.revenue(b, o)) / gdp * 100.0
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
        let invest = (b.inv + b.spend[INFRA]) / 100.0 * gdp;
        let dk = (invest - DEPREC * b.k) / b.k.max(1.0);
        let popg = (b.birth - b.death) / 1000.0;
        let ageing = -0.02 * (b.age[2] - 0.15).max(0.0) * 10.0;
        let dh = self.human_target(b) / b.human.max(0.1) - 1.0;
        let da = self.tfp_growth(b, o);
        let gap_move = (self.gap_target(b, o) - b.gap) * 0.85;
        let p = &self.g.market.price;
        let mut f: Vec<Factor> = vec![
            ("Капитал (инвестиции)", ALPHA * dk * 100.0),
            ("Рабочая сила (демография)", (1.0 - ALPHA) * (popg + ageing / 100.0) * 100.0),
            ("Человеческий капитал", (1.0 - ALPHA) * (dh / 10.0) * 100.0),
            ("Производительность (технологии)", da * 100.0),
            ("Спрос (бюджет, ставки)", gap_move),
        ];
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
        if b.sanc > 0.02 {
            f.push(("Санкции", -5.0 * b.sanc * 0.85));
        }
        f
    }
    fn human_target(&self, b: &Budget) -> f64 {
        b.spend[EDU] / 4.5 * (0.7 + 0.3 * b.spend[HEALTH] / 5.5)
    }
    // productivity growth a year: the frontier's ~1 %, catch-up for poorer economies, science, institutions,
    // high inflation and taxes as drags
    fn tfp_growth(&self, b: &Budget, o: u16) -> f64 {
        let pc = self.gdp_pc(o);
        let stab = self.g.nat[o as usize].stab;
        let catch = 0.018 * (1.0 - (pc / 60000.0).min(1.0)).powf(1.5);
        let sci = (b.spend[SCI] - 0.8) * 0.003;
        let inst = (stab - 60.0) * 0.0002;
        let infl = -(b.infl - 6.0).max(0.0) * 0.0008;
        let tax = -(self.tax_burden(b, o) - 30.0).max(0.0) * 0.0004;
        0.01 + catch + sci + inst + infl + tax
    }
    // a month of a nation's economy
    pub fn econ_month(&mut self, o: u16) {
        if self.bud(o).map_or(true, |b| b.k <= 0.0) {
            self.budget_init(o);
        }
        let me = self.g.player;
        let mut b = self.bud(o).cloned().unwrap();
        let gdp = self.income(o).max(1.0);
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
        b.tot = self.import_burden(o) / gdp * 100.0;
        // sanctions: worked out every quarter (they need everyone's view of this nation)
        if b.months % 3 == 0 {
            b.sanc = self.sanctions(o);
        }
        b.rev = self.revenue(&b, o);
        b.exp = self.spending(&b, o);
        b.rate = self.interest_rate(&b, o);
        b.interest = b.debt * b.rate / 100.0;
        // the computer nations' deficits are borrowed directly (the player's go through the treasury)
        if o != me {
            b.debt = (b.debt + (b.exp + b.interest - b.rev) / 12.0).max(0.0);
        }
        // private investment follows the cost of money, the profit tax and confidence
        let base = START.iter().find(|x| x.0 == self.w.nations[o as usize].iso).map(|x| x.3).unwrap_or(20.0);
        let stab = self.g.nat[o as usize].stab;
        let inv_t = (base - 0.6 * (b.rate - 4.0) - 0.15 * (b.tax[1] - 20.0) + 0.1 * (stab - 60.0) - if self.at_war_any(o) { 3.0 } else { 0.0 }).clamp(5.0, 45.0);
        b.inv += (inv_t - b.inv) * 0.05;
        // capital, human capital, public capital, productivity
        b.k += ((b.inv + b.spend[INFRA]) / 100.0 * gdp - DEPREC * b.k) / 12.0;
        b.human += (self.human_target(&b) - b.human) / 120.0;
        b.capital += (b.spend[INFRA] / 3.5 - b.capital) / 60.0;
        b.tfp *= 1.0 + self.tfp_growth(&b, o) / 12.0;
        self.g.nat[o as usize].tech += b.spend[SCI] * 0.0015 * b.human.max(0.3);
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
        let death_t = (3.0 + 0.35 * b.age[2] * 100.0 - (b.spend[HEALTH] - 5.0) * 0.4 + if self.at_war_any(o) { 1.0 } else { 0.0 }).max(3.0);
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
        b.growth = b.growth * 0.85 + ((total / gdp).powf(12.0) - 1.0) * 100.0 * 0.15;
        b.nonres = new_nonres;
        b.resva = self.nation_rva(o);
        // inflation (Phillips): the gap and deficits push it up, it drifts back toward ~3 %
        let deficit = (b.exp - b.rev) / gdp * 100.0;
        let infl_t = 3.0 + 0.5 * b.gap + 0.6 * (deficit - 3.0).max(0.0) + 0.5 * b.tot.max(0.0) + if self.at_war_any(o) { 2.0 } else { 0.0 };
        b.infl += (infl_t - b.infl) * 0.08;
        // unemployment (Okun): a negative gap puts people out of work
        let natural = 5.0 + 0.08 * (b.tax[3] - 14.0).max(0.0) + 0.05 * (b.tax[0] - 25.0).max(0.0);
        b.unemp += (natural - 0.5 * b.gap - b.unemp) * 0.1;
        b.unemp = b.unemp.clamp(1.5, 40.0);
        // stability: welfare against what an ageing population needs, health and order calm people; taxes,
        // prices and joblessness anger them
        let burden = self.tax_burden(&b, o);
        let ds = (b.spend[SOCIAL] - self.social_need(&b)) * 0.06 + (b.spend[HEALTH] - 5.5) * 0.05 + (b.spend[ADMIN] - 3.5) * 0.08
            - (burden - 30.0).max(0.0) * 0.04
            - (b.infl - 6.0).max(0.0) * 0.08
            - (b.unemp - 8.0).max(0.0) * 0.1;
        // the computer nations' stability keeps its old drift; the economy only nudges it
        let f = if o == me { 1.0 } else { 0.3 };
        let n = &mut self.g.nat[o as usize];
        n.stab = (n.stab + ds * f).clamp(0.0, 100.0);
        // the player's army follows what the defence budget can keep
        if o == me {
            let can = (gdp * b.spend[DEF] / 100.0 - self.div_upkeep(o) * 12.0).max(0.0) / self.soldier_cost(o);
            let a = self.g.nat[o as usize].army;
            self.g.nat[o as usize].army = a + (can - a) * 0.02;
        } else {
            self.ai_fiscal(&mut b, o);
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
        if deficit > 4.0 || (dg > 90.0 && deficit > 1.0) {
            // raise the lowest tax half a point and trim the biggest line a little
            let k = (0..NTAX).min_by(|&a, &c| (b.tax[a] / TAXES[a].max).partial_cmp(&(b.tax[c] / TAXES[c].max)).unwrap()).unwrap_or(2);
            b.tax[k] = (b.tax[k] + 0.5).min(TAXES[k].max);
            b.spend[SOCIAL] = (b.spend[SOCIAL] - 0.1).max(1.0);
            b.spend[INFRA] = (b.spend[INFRA] - 0.1).max(1.0);
        } else if deficit < 0.5 && dg < 60.0 {
            b.spend[EDU] = (b.spend[EDU] + 0.05).min(LINES[EDU].max);
            b.spend[INFRA] = (b.spend[INFRA] + 0.05).min(LINES[INFRA].max);
        }
        let need = self.social_need(b);
        if b.spend[SOCIAL] < need - 1.0 && deficit < 4.0 {
            b.spend[SOCIAL] += 0.1;
        }
        if self.at_war_any(o) {
            b.spend[DEF] = (b.spend[DEF] + 0.2).min(10.0);
        } else if b.spend[DEF] > 4.0 {
            b.spend[DEF] -= 0.05;
        }
    }
    // a month of every nation's economy
    pub fn econ_month_all(&mut self) {
        if self.g.econ.is_empty() || self.g.budget.is_some() {
            self.econ_init_all();
        }
        self.market_month();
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
        Some((self.revenue(b, p) - self.spending(b, p) - b.debt * b.rate / 100.0) / 365.0)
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
    // the player's commands: "tax" k ±0.5 pt, "spend" k ±0.1 pt (given in tenths), borrow / repay 1 % of GDP
    pub fn budget_cmd(&mut self, what: &str, k: i64, d: i64) {
        let p = self.g.player;
        if self.bud(p).is_none() {
            self.econ_init_all();
        }
        let Some(mut b) = self.bud(p).cloned() else { return };
        let gdp = self.income(p);
        let money = self.g.nat[p as usize].money;
        match what {
            "tax" if (k as usize) < NTAX => {
                let t = &TAXES[k as usize];
                b.tax[k as usize] = (b.tax[k as usize] + d as f64 * 0.5).clamp(0.0, t.max);
            }
            "spend" if (k as usize) < NSPEND => {
                let l = &LINES[k as usize];
                b.spend[k as usize] = ((b.spend[k as usize] + d as f64 * 0.1) * 10.0).round() / 10.0;
                b.spend[k as usize] = b.spend[k as usize].clamp(0.0, l.max);
            }
            "borrow" => {
                let v = gdp * 0.01;
                b.debt += v;
                self.g.nat[p as usize].money += v;
            }
            // a ready budget: spending lines set for a goal, taxes fitted to the deficit it accepts
            "preset" => {
                let need = self.social_need(&b);
                let (lines, deficit): ([f64; NSPEND], f64) = match k {
                    // a welfare state: schools, hospitals and pensions first, paid by higher taxes
                    1 => ([1.5, 6.0, 8.0, need + 3.0, 3.0, 1.5, 3.5], 1.5),
                    // a war economy: a quarter of the budget to defence, a bigger deficit
                    2 => ([8.0, 3.5, 4.0, (need - 1.0).max(2.0), 3.0, 1.2, 3.0], 4.0),
                    // growth: roads, science and schools, lower profit tax, a moderate deficit
                    3 => ([2.0, 5.5, 5.0, (need - 1.0).max(2.0), 6.0, 2.5, 3.0], 3.0),
                    // austerity: every line cut, a surplus to pay the debt down
                    4 => {
                        let mut l = b.spend;
                        for (i, x) in l.iter_mut().enumerate() {
                            if i != DEF {
                                *x *= 0.85;
                            }
                        }
                        (l, -1.0)
                    }
                    // balanced: the usual shares for a country this rich
                    _ => {
                        let w = (self.gdp_pc(p) / 40000.0).clamp(0.0, 1.0);
                        ([b.spend[DEF], 3.5 + w, 2.5 + 3.0 * w, need, 3.5, 0.3 + 0.8 * w, 3.5], 1.0)
                    }
                };
                for i in 0..NSPEND {
                    b.spend[i] = ((lines[i].clamp(0.0, LINES[i].max)) * 10.0).round() / 10.0;
                }
                if k == 3 {
                    b.tax[1] = (b.tax[1] - 5.0).max(5.0);
                }
                // fit the taxes so the deficit is what the plan accepts
                b.rate = self.interest_rate(&b, p);
                let target = self.spending(&b, p) + b.debt * b.rate / 100.0 - gdp * deficit / 100.0;
                for _ in 0..40 {
                    let r = self.revenue(&b, p);
                    let f = (target / r.max(1.0)).clamp(0.9, 1.1);
                    for t in 0..NTAX {
                        b.tax[t] = (b.tax[t] * f).clamp(0.0, TAXES[t].max);
                    }
                }
                for t in 0..NTAX {
                    b.tax[t] = (b.tax[t] * 2.0).round() / 2.0;
                }
            }
            "repay" => {
                let v = (gdp * 0.01).min(money).min(b.debt).max(0.0);
                b.debt -= v;
                self.g.nat[p as usize].money -= v;
            }
            _ => {}
        }
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        b.rate = self.interest_rate(&b, p);
        b.interest = b.debt * b.rate / 100.0;
        self.set_bud(p, b);
        self.dirty_ui = true;
    }
}

// The player's state economy: taxes, a budget by function (as in the UN COFOG classification), public debt with
// a market interest rate, and a macro model (growth, inflation, unemployment) that answers to them.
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
// - poorer economies converge: they grow faster for the same policies.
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
    // human capital and public capital stocks (1.0 = what the default budget keeps up)
    pub human: f64,
    pub capital: f64,
    // last month's figures (millions a year): revenue, spending, interest
    pub rev: f64,
    pub exp: f64,
    pub interest: f64,
    pub rate: f64,
    // months since the start (for the first-year smoothing)
    pub months: i64,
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
        }
    }
}

// one factor of the growth forecast: label and contribution (percentage points a year)
pub type Factor = (&'static str, f64);

impl Sim {
    pub fn budget_init(&mut self) {
        let p = self.g.player;
        let gdp = self.income(p).max(1.0);
        let pc = self.gdp_pc(p);
        let mut b = Budget::default();
        // a starting debt like the real world's: ~75 % of GDP in rich states, ~45 % in poor ones
        b.debt = gdp * if pc > 30000.0 { 0.75 } else if pc > 10000.0 { 0.55 } else { 0.45 };
        // poorer states spend less on welfare (OECD vs low-income averages)
        let w = (pc / 40000.0).clamp(0.0, 1.0);
        b.spend[EDU] = 3.5 + 1.0 * w;
        b.spend[HEALTH] = 2.5 + 3.0 * w;
        b.spend[SOCIAL] = 3.5 + 6.0 * w;
        b.spend[SCI] = 0.3 + 0.8 * w;
        // defence: what the present army costs (it stays the size it is until the player changes the line)
        b.spend[DEF] = (self.g.nat[p as usize].army * self.soldier_cost(p) / gdp * 100.0).clamp(0.6, 8.0);
        b.spend[DEF] = (b.spend[DEF] * 10.0).round() / 10.0;
        b.rate = self.interest_rate(&b, gdp);
        // taxes set so the state starts with a deficit of ~2 % of GDP, as most real ones do
        let need = self.spending(&b, p) + b.debt * b.rate / 100.0 - gdp * 0.02;
        for _ in 0..30 {
            let r = self.revenue(&b, p);
            let f = (need / r.max(1.0)).clamp(0.9, 1.1);
            for k in 0..NTAX {
                b.tax[k] = (b.tax[k] * f).clamp(0.0, TAXES[k].max);
            }
        }
        for k in 0..NTAX {
            b.tax[k] = (b.tax[k] * 2.0).round() / 2.0;
        }
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        b.interest = b.debt * b.rate / 100.0;
        self.g.budget = Some(b);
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
        self.tax_revenue(b, o).iter().sum::<f64>() + self.income(o) * OTHER_REV / 100.0
    }
    // what the army and divisions cost a year: the defence line never falls below it
    pub fn army_upkeep(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        n.army * 0.000015 * 365.0 + self.div_upkeep(o) * 12.0
    }
    pub fn budget_line_cost(&self, b: &Budget, o: u16, k: usize) -> f64 {
        let v = self.income(o) * b.spend[k] / 100.0;
        if k == DEF {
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
    // the market rate on public debt, % a year
    pub fn interest_rate(&self, b: &Budget, gdp: f64) -> f64 {
        let p = self.g.player;
        let stab = self.g.nat[p as usize].stab;
        let dg = b.debt / gdp.max(1.0) * 100.0;
        let deficit = ((b.exp + b.interest - b.rev) / gdp.max(1.0) * 100.0).max(0.0);
        let war = if self.g.war.is_empty() { 0.0 } else { 1.5 };
        (1.0 + 0.5 * b.infl.max(0.0) + 0.02 * dg + 0.25 * deficit + 0.08 * (dg - 100.0).max(0.0) + 0.08 * (60.0 - stab).max(0.0) + war).clamp(0.5, 45.0)
    }
    // next year's real growth and what makes it (percentage points)
    pub fn growth_factors(&self, b: &Budget, o: u16) -> Vec<Factor> {
        let gdp = self.income(o).max(1.0);
        let pc = self.gdp_pc(o);
        let n = &self.g.nat[o as usize];
        let burden = self.tax_burden(b, o);
        let deficit = (self.spending(b, o) + b.interest - self.revenue(b, o)) / gdp * 100.0;
        let dg = b.debt / gdp * 100.0;
        let mut f: Vec<Factor> = Vec::new();
        // convergence: poor economies catch up, rich ones grow at the frontier's ~1.5 %
        f.push(("Догоняющее развитие", 1.5 + 3.5 * (1.0 - (pc / 50000.0).min(1.0))));
        f.push(("Инфраструктура", (b.capital - 1.0) * 2.5 + (b.spend[INFRA] - 3.5) * 0.12));
        f.push(("Человеческий капитал", (b.human - 1.0) * 3.0));
        f.push(("Наука и технологии", (b.spend[SCI] - 0.8) * 0.35 + (n.tech - 1.0) * 0.5));
        f.push(("Здоровье населения", (b.spend[HEALTH] - 5.5) * 0.05));
        f.push(("Налоговая нагрузка", -(burden - 28.0) * 0.05));
        // demand: a deficit stimulates in the short run (multiplier), unless the debt is already heavy
        f.push(("Госспрос (дефицит)", deficit.clamp(-6.0, 8.0) * if dg > 100.0 { 0.05 } else { 0.25 }));
        f.push(("Госдолг", -(dg - 90.0).max(0.0) * 0.03));
        f.push(("Инфляция", -(b.infl - 4.0).max(0.0) * 0.12 - (-b.infl).max(0.0) * 0.3));
        f.push(("Стабильность", (n.stab - 60.0) * 0.025));
        if !self.g.war.is_empty() {
            f.push(("Война", -1.5 - 0.5 * (self.g.war.len() as f64 - 1.0)));
        }
        f
    }
    // a month of the player's economy: collect, spend, borrow, grow
    pub fn econ_month(&mut self) {
        let p = self.g.player;
        if self.g.budget.is_none() {
            self.budget_init();
        }
        let mut b = self.g.budget.clone().unwrap();
        let gdp = self.income(p).max(1.0);
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        b.rate = self.interest_rate(&b, gdp);
        b.interest = b.debt * b.rate / 100.0;
        // growth this month (annual rate / 12), applied to every province the player owns
        let factors = self.growth_factors(&b, p);
        let g: f64 = factors.iter().map(|x| x.1).sum::<f64>().clamp(-15.0, 15.0);
        b.growth = b.growth * 0.85 + g * 0.15;
        let k = 1.0 + b.growth / 100.0 / 12.0;
        for r in self.terr(p).clone() {
            self.g.gdp[r as usize] *= k;
        }
        // the army drifts toward what the defence budget can keep (recruiting or demobilising ~2 % a month)
        let can = (gdp * b.spend[DEF] / 100.0 - self.div_upkeep(p) * 12.0).max(0.0) / self.soldier_cost(p);
        let a = self.g.nat[p as usize].army;
        self.g.nat[p as usize].army = a + (can - a) * 0.02;
        // stocks: public capital and human capital follow their spending slowly (years)
        b.capital += (b.spend[INFRA] / 3.5 - b.capital) / 60.0;
        b.human += (b.spend[EDU] / 4.5 * (0.7 + 0.3 * b.spend[HEALTH] / 5.5) - b.human) / 120.0;
        self.g.nat[p as usize].tech += b.spend[SCI] * 0.0015 * b.human.max(0.3);
        // inflation: deficits and an overheating economy push it up, it drifts back toward ~3 %
        let deficit = (b.exp + b.interest - b.rev) / gdp * 100.0;
        let target = 3.0 + 0.6 * (deficit - 3.0).max(0.0) + 0.4 * (b.growth - 4.0).max(0.0) - 0.3 * (-b.growth).max(0.0);
        b.infl += (target - b.infl) * 0.08;
        // unemployment (Okun): growth above ~2.5 % brings it down
        let natural = 5.0 + 0.08 * (b.tax[3] - 14.0).max(0.0) + 0.05 * (b.tax[0] - 25.0).max(0.0);
        b.unemp += (natural - 0.5 * (b.growth - 2.5) - b.unemp) * 0.1;
        b.unemp = b.unemp.clamp(1.5, 40.0);
        // stability: welfare, health and order calm people, taxes, prices and joblessness anger them
        let burden = self.tax_burden(&b, p);
        let ds = (b.spend[SOCIAL] - 9.0) * 0.06 + (b.spend[HEALTH] - 5.5) * 0.05 + (b.spend[ADMIN] - 3.5) * 0.08
            - (burden - 30.0).max(0.0) * 0.04
            - (b.infl - 6.0).max(0.0) * 0.08
            - (b.unemp - 8.0).max(0.0) * 0.1;
        let n = &mut self.g.nat[p as usize];
        n.stab = (n.stab + ds).clamp(0.0, 100.0);
        b.months += 1;
        self.g.budget = Some(b);
        self.recalc();
    }
    // the player's balance a day: revenue minus spending and interest (the treasury takes the rest)
    pub fn budget_daily(&self) -> Option<f64> {
        let b = self.g.budget.as_ref()?;
        let p = self.g.player;
        Some((self.revenue(b, p) - self.spending(b, p) - b.debt * b.rate / 100.0) / 365.0)
    }
    // the treasury ran dry: the state borrows to pay its bills
    pub fn budget_cover(&mut self) {
        let p = self.g.player;
        let m = self.g.nat[p as usize].money;
        if m < 0.0 {
            if let Some(b) = self.g.budget.as_mut() {
                b.debt += -m;
                self.g.nat[p as usize].money = 0.0;
            }
        }
    }
    // the player's commands: "tax" k ±0.5 pt, "spend" k ±0.1 pt (given in tenths), borrow / repay a share of GDP
    pub fn budget_cmd(&mut self, what: &str, k: i64, d: i64) {
        if self.g.budget.is_none() {
            self.budget_init();
        }
        let p = self.g.player;
        let gdp = self.income(p);
        let money = self.g.nat[p as usize].money;
        let mut b = self.g.budget.clone().unwrap();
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
            // borrow 1 % of GDP into the treasury
            "borrow" => {
                let v = gdp * 0.01;
                b.debt += v;
                self.g.nat[p as usize].money += v;
            }
            // repay up to 1 % of GDP from the treasury
            "repay" => {
                let v = (gdp * 0.01).min(money).min(b.debt).max(0.0);
                b.debt -= v;
                self.g.nat[p as usize].money -= v;
            }
            _ => {}
        }
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        b.rate = self.interest_rate(&b, gdp);
        b.interest = b.debt * b.rate / 100.0;
        self.g.budget = Some(b);
        self.dirty_ui = true;
    }
}

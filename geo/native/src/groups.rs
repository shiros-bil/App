// The player's economy has people behind it: five interest groups (business, workers, the middle class,
// pensioners, the security services), each content or angry with the policy, a shadow economy that grows
// when taxes stay high, the shock of a sudden tax rise, and events that ask for a decision.
//
// A group's satisfaction (0..100) starts at 60 and moves a quarter of the way each month toward 60 plus how much
// better or worse its interests are than at the start (each interest is a term: a tax, a spending line, prices,
// jobs). What angry groups do:
// - business (below 40): capital leaves (the capital stock shrinks up to ~0.6 %/month), investment falls, firms
//   hide in the shadow economy;
// - workers (below 35): strikes, output falls (up to ~2 % below potential);
// - the middle class (below 40): emigration of skilled people (people and human capital leave);
// - pensioners (below 35): protests (stability);
// - the security services (below 25): a coup becomes possible.
// Content groups help: investment, output, human capital.
// The shadow economy: a tax burden above what people were used to (the start, +1 point of GDP), contributions
// and the small-firm tax, and an angry business push activity out of sight over two to three years (up to 35 %
// of the tax base), faster where institutions are weak: high taxes first bring money, then less and less.
// A tax rise of more than ~1 % of GDP in a month: strikes and protests at once, business confidence falls.
use crate::econ::{Budget, PP_LINES};
use crate::sim::Sim;
use serde::{Deserialize, Serialize};

pub const NG: usize = 5;
pub const G_BIZ: usize = 0;
pub const G_WORK: usize = 1;
pub const G_MID: usize = 2;
pub const G_PENS: usize = 3;
pub const G_SEC: usize = 4;
pub const GROUP_NAMES: [&str; NG] = ["Бизнес", "Рабочие", "Средний класс", "Пенсионеры", "Силовики"];
// how much each group weighs in the country's stability
const WEIGHT: [f64; NG] = [0.2, 0.25, 0.25, 0.15, 0.15];

// an event asking for a decision: what, since when, until when (then the second answer is taken)
#[derive(Serialize, Deserialize, Clone)]
pub struct EcoEvent {
    pub kind: u8,
    pub day: i64,
    pub until: i64,
}
pub const EV_DAYS: i64 = 30;
// title, what happened, the two answers and what each does
pub const EVENTS: [(&str, &str, &str, &str, &str, &str); 6] = [
    ("Забастовка", "Профсоюзы останавливают заводы и порты: зарплаты не поспевают за ценами",
        "Поднять МРОТ на 10%", "рабочие довольны, бизнес недоволен", "Отказать бастующим", "три месяца забастовок: ВВП ниже, стабильность падает"),
    ("Бегство капитала", "Компании выводят деньги за рубеж и прячут доходы",
        "Налоговая амнистия", "часть тени выходит на свет, бизнес доволен, средний класс возмущён", "Запретить вывод капитала", "бизнес в ярости, инвестиции падают"),
    ("Протесты пенсионеров", "Пенсионеры выходят на улицы: пенсии съедают цены",
        "Проиндексировать пенсии на 7%", "пенсионеры довольны, бюджет дороже", "Отказать", "стабильность падает"),
    ("Утечка мозгов", "Врачи, инженеры и программисты уезжают за границу",
        "Программа удержания специалистов", "0,3% ВВП из казны, средний класс доволен, человеческий капитал растёт", "Ничего не делать", "люди и человеческий капитал уходят"),
    ("Банковский кризис", "Крупные банки на грани краха: вкладчики снимают деньги",
        "Спасти банки за счёт бюджета", "госдолг +4% ВВП, экономика устоит", "Дать банкам обанкротиться", "полгода спада, безработица растёт, бизнес в ярости"),
    ("Ропот в армии и спецслужбах", "Генералы недовольны жалованьем и снабжением: ходят слухи о заговоре",
        "Поднять денежное довольствие", "+0,3% ВВП на оборону, силовики довольны", "Чистка генералитета", "стабильность падает, армия слабеет"),
];

impl Sim {
    // each group's interests: (what, value now); satisfaction follows their change since the start
    pub fn group_terms(&self, b: &Budget, o: u16, g: usize) -> Vec<(&'static str, f64)> {
        let t = &b.tax;
        let infl = b.infl.max(0.0);
        let corp = t[3] * 0.2 + t[4] * 0.3 + t[5] * 0.5;
        let kz = self.kaitz(b, o) * 100.0;
        let war = if self.at_war_any_pub(o) { 1.0 } else { 0.0 };
        match g {
            G_BIZ => vec![
                ("налог на прибыль", -1.5 * corp),
                ("налоги на дивиденды и капитал", -1.0 * t[12] - 10.0 * t[13]),
                ("налог на банки, углеродный", -0.8 * t[14] - 0.5 * t[15]),
                ("социальные взносы", -0.6 * t[7]),
                ("МРОТ", -0.25 * kz),
                ("ставки по кредитам", -0.8 * b.rate),
                ("инфляция", -0.4 * infl),
                ("спрос в экономике", 1.2 * b.gap),
                ("субсидии промышленности", 4.0 * b.spend[16]),
                ("санкции", -30.0 * b.sanc),
            ],
            G_WORK => vec![
                ("подоходный налог с низких доходов", -1.2 * t[0]),
                ("НДС и акцизы", -0.6 * t[6] - 0.15 * t[8]),
                ("МРОТ", 0.4 * kz),
                ("пособия", 0.3 * self.pension_ratio_k(b, o, 1) * 100.0),
                ("безработица", -2.0 * b.unemp),
                ("инфляция", -0.7 * infl),
                ("соцзащита", 1.5 * b.g(3)),
                ("субсидии заводам", 3.0 * b.spend[16]),
            ],
            G_MID => vec![
                ("подоходный налог со средних доходов", -1.3 * t[1]),
                ("налог на высокие доходы", -0.25 * t[2]),
                ("НДС", -0.6 * t[6]),
                ("налог на имущество", -6.0 * t[10]),
                ("образование", 1.5 * b.g(1)),
                ("здравоохранение", 1.0 * b.g(2)),
                ("инфляция", -0.8 * infl),
                ("безработица", -0.8 * b.unemp),
                ("углеродный налог", -0.3 * t[15]),
            ],
            G_PENS => vec![
                ("пенсия к зарплате", 100.0 * self.pension_ratio(b, o)),
                ("пенсионный возраст", -3.0 * b.ra),
                ("инфляция", -1.0 * infl),
                ("здравоохранение", 1.5 * b.g(2)),
                ("НДС", -0.5 * t[6]),
            ],
            _ => vec![
                ("расходы на оборону и разведку", 8.0 * (b.spend[0] + b.spend[1])),
                ("полиция", 3.0 * b.spend[2]),
                ("война", 5.0 * war),
                ("инфляция", -0.5 * infl),
            ],
        }
    }
    // benefits per recipient over the average wage (slot 1)
    fn pension_ratio_k(&self, b: &Budget, o: u16, slot: usize) -> f64 {
        let _ = PP_LINES;
        b.pp[slot] / self.avg_wage(b, o).max(1.0)
    }
    // the groups of a new budget: every interest remembered as it is now, satisfaction 60
    pub fn groups_init(&self, b: &mut Budget, o: u16) {
        b.gt0 = (0..NG).map(|g| self.group_terms(b, o, g).iter().map(|x| x.1).collect()).collect();
        b.grp = [60.0; NG];
        b.burden0 = self.tax_burden(b, o);
        b.burden_prev = b.burden0;
    }
    // where a group's satisfaction is heading, and the interests that anger it most (what, points)
    pub fn group_target(&self, b: &Budget, o: u16, g: usize) -> (f64, Vec<(&'static str, f64)>) {
        let terms = self.group_terms(b, o, g);
        let mut d: Vec<(&'static str, f64)> = terms.iter().enumerate().map(|(i, x)| (x.0, x.1 - b.gt0.get(g).and_then(|v| v.get(i)).copied().unwrap_or(x.1))).collect();
        let sum: f64 = d.iter().map(|x| x.1).sum();
        d.sort_by(|a, c| a.1.partial_cmp(&c.1).unwrap_or(std::cmp::Ordering::Equal));
        ((60.0 + sum).clamp(0.0, 100.0), d)
    }
    // the shadow economy heads for: the burden above what people were used to, an angry business. Schneider &
    // Buehn (2018) and Medina & Schneider (IMF WP/18/17): the tax and social-security burden is the strongest
    // driver, ~0.4 of a point of shadow output per point of burden where institutions are sound; weak rule of
    // law and corruption make it two to three times that (Johnson, Kaufmann & Zoido-Lobaton 1998; Friedman et
    // al. 2000). Contributions and the tax on small firms push work off the books most (informal employment)
    pub fn shadow_target(&self, b: &Budget, o: u16) -> f64 {
        let burden = self.tax_burden_gross(b, o);
        let biz = if b.gt0.is_empty() { 60.0 } else { b.grp[G_BIZ] };
        let weak = 1.0 + ((60.0 - self.g.nat[o as usize].stab) / 30.0).clamp(0.0, 2.0);
        let informal = 0.1 * ((b.tax[7] - b.t0(7)).max(0.0) + (b.tax[3] - b.t0(3)).max(0.0));
        ((0.004 * (burden - b.burden0 - 1.0) + 0.001 * informal) * weak + 0.004 * (40.0 - biz).max(0.0)).clamp(0.0, 0.35)
    }
    // a month of the shadow economy (every nation) and, for the player, of the groups, their deeds and events
    pub fn groups_month(&mut self, b: &mut Budget, o: u16) {
        if b.burden0 <= 0.0 {
            b.burden0 = self.tax_burden(b, o);
            b.burden_prev = b.burden0;
        }
        let st = self.shadow_target(b, o);
        b.shadow += (st - b.shadow) / 30.0;
        let me = self.g.player;
        if o != me {
            return;
        }
        if b.gt0.len() != NG {
            self.groups_init(b, o);
        }
        // a sudden tax rise: strikes, protests and nervous business at once
        let burden = self.tax_burden(b, o);
        let dlt = burden - b.burden_prev;
        b.burden_prev = burden;
        if dlt > 0.8 {
            b.grp[G_BIZ] -= 6.0 * dlt;
            b.grp[G_MID] -= 4.0 * dlt;
            b.grp[G_WORK] -= 4.0 * dlt;
            b.gap -= 0.4 * dlt;
            let n = &mut self.g.nat[o as usize];
            n.stab = (n.stab - 1.5 * dlt).max(0.0);
            self.toast(format!("Резкий рост налогов (+{:.1}% ВВП за месяц): протесты, бизнес встревожен", dlt).replace('.', ","));
        }
        for g in 0..NG {
            let (t, _) = self.group_target(b, o, g);
            b.grp[g] += (t - b.grp[g]) * 0.25;
            b.grp[g] = b.grp[g].clamp(0.0, 100.0);
        }
        // what angry and content groups do
        let s = b.grp;
        if s[G_BIZ] < 40.0 {
            b.k *= 1.0 - 0.0003 * (40.0 - s[G_BIZ]);
        }
        b.strike = if s[G_WORK] < 35.0 { 0.08 * (35.0 - s[G_WORK]) } else { 0.0 } + if b.strike_m > 0 { 1.5 } else { 0.0 };
        b.strike_m = (b.strike_m - 1).max(0);
        b.crisis_m = (b.crisis_m - 1).max(0);
        if s[G_MID] < 40.0 {
            let k = 1.0 - 0.0002 * (40.0 - s[G_MID]);
            for r in self.terr(o).clone() {
                self.g.pop[r as usize] *= k;
            }
            b.human *= 1.0 - 0.0003 * (40.0 - s[G_MID]);
        } else if s[G_MID] > 75.0 {
            b.human *= 1.0 + 0.0001 * (s[G_MID] - 75.0);
        }
        let mut ds: f64 = (0..NG).map(|g| WEIGHT[g] * (s[g] - 60.0) * 0.03).sum();
        if s[G_PENS] < 35.0 {
            ds -= 0.05 * (35.0 - s[G_PENS]);
        }
        let n = &mut self.g.nat[o as usize];
        n.stab = (n.stab + ds).clamp(0.0, 100.0);
        // a coup when the security services have had enough
        if s[G_SEC] < 25.0 && self.rand() < 0.02 * (25.0 - s[G_SEC]) / 5.0 {
            let n = &mut self.g.nat[o as usize];
            n.stab = (n.stab - 20.0).max(0.0);
            n.army *= 0.85;
            b.grp[G_SEC] = 45.0;
            let s = "Попытка военного переворота подавлена: страна потрясена, армия расколота (−20 стабильности, −15% армии)".to_string();
            self.add_log(s.clone());
            self.toast(s);
        }
        self.events_month(b, o);
    }
    // the effects on output: strikes and a banking crisis (points of the output gap)
    pub fn group_gap(&self, b: &Budget) -> f64 {
        -b.strike - if b.crisis_m > 0 { 3.0 } else { 0.0 } + if b.grp[G_WORK] > 75.0 { 0.3 } else { 0.0 }
    }
    // the effect on private investment (% of GDP)
    pub fn group_inv(&self, b: &Budget) -> f64 {
        if b.gt0.is_empty() {
            return 0.0;
        }
        let s = b.grp[G_BIZ];
        if s < 40.0 { -0.15 * (40.0 - s) } else if s > 70.0 { 0.05 * (s - 70.0) } else { 0.0 }
    }
    // events: an angry group (or chance) brings one at most every few months; each kind waits half a year
    fn events_month(&mut self, b: &mut Budget, o: u16) {
        let day = self.g.day;
        // the ones left unanswered take the second answer
        let due: Vec<EcoEvent> = self.g.events.iter().filter(|e| e.until <= day).cloned().collect();
        self.g.events.retain(|e| e.until > day);
        for e in due {
            self.event_apply(b, o, e.kind, 1);
            let s = format!("Решение не принято вовремя — «{}»: {}", EVENTS[e.kind as usize].0, EVENTS[e.kind as usize].4);
            self.add_log(s.clone());
            self.toast(s);
        }
        if !self.g.events.is_empty() || self.rand() > 0.35 {
            return;
        }
        let s = b.grp;
        let dg = b.debt / self.income(o).max(1.0) * 100.0;
        let cand: Vec<u8> = [
            (0u8, s[G_WORK] < 38.0),
            (1, s[G_BIZ] < 38.0 || b.shadow > 0.12),
            (2, s[G_PENS] < 38.0),
            (3, s[G_MID] < 38.0),
            (4, self.rand() < 0.03 + if dg > 90.0 { 0.04 } else { 0.0 } + if b.infl > 15.0 { 0.04 } else { 0.0 }),
            (5, s[G_SEC] < 32.0),
        ]
        .iter()
        .filter(|x| x.1 && day - b.ev_last.get(x.0 as usize).copied().unwrap_or(-9999) > 180)
        .map(|x| x.0)
        .collect();
        if cand.is_empty() {
            return;
        }
        let k = cand[(self.rand() * cand.len() as f64) as usize % cand.len()];
        if b.ev_last.len() < EVENTS.len() {
            b.ev_last.resize(EVENTS.len(), -9999);
        }
        b.ev_last[k as usize] = day;
        self.g.events.push(EcoEvent { kind: k, day, until: day + EV_DAYS });
        let s = format!("Требует решения: {} — экран государства → Экономика", EVENTS[k as usize].0);
        self.add_log(s.clone());
        self.toast(s);
    }
    // an answer (0 the first, 1 the second)
    fn event_apply(&mut self, b: &mut Budget, o: u16, kind: u8, ans: u8) {
        let gdp = self.income(o).max(1.0);
        let n = o as usize;
        match (kind, ans) {
            (0, 0) => {
                b.mw *= 1.1;
                b.grp[G_WORK] += 18.0;
                b.grp[G_BIZ] -= 8.0;
            }
            (0, _) => {
                b.strike_m = 3;
                b.grp[G_WORK] -= 8.0;
                self.g.nat[n].stab -= 3.0;
            }
            (1, 0) => {
                b.shadow = (b.shadow - 0.05).max(0.0);
                b.grp[G_BIZ] += 15.0;
                b.grp[G_MID] -= 6.0;
                self.g.nat[n].money += gdp * 0.003;
            }
            (1, _) => {
                b.grp[G_BIZ] -= 10.0;
                b.inv = (b.inv - 3.0).max(5.0);
            }
            (2, 0) => {
                b.pp[0] *= 1.07;
                b.grp[G_PENS] += 20.0;
                self.pp_to_spend(b, o);
            }
            (2, _) => {
                b.grp[G_PENS] -= 8.0;
                self.g.nat[n].stab -= 4.0;
            }
            (3, 0) => {
                self.g.nat[n].money -= gdp * 0.003;
                b.grp[G_MID] += 15.0;
                b.human *= 1.01;
            }
            (3, _) => {
                b.human *= 0.98;
                for r in self.terr(o).clone() {
                    self.g.pop[r as usize] *= 0.997;
                }
            }
            (4, 0) => {
                b.debt += gdp * 0.04;
                b.grp[G_BIZ] += 5.0;
                b.grp[G_MID] -= 5.0;
            }
            (4, _) => {
                b.crisis_m = 6;
                b.grp[G_BIZ] -= 15.0;
                b.unemp += 2.0;
            }
            (5, 0) => {
                b.spend[0] += 0.3;
                b.grp[G_SEC] += 20.0;
            }
            _ => {
                b.grp[G_SEC] -= 5.0;
                self.g.nat[n].stab -= 5.0;
                self.g.nat[n].army *= 0.95;
            }
        }
        for g in b.grp.iter_mut() {
            *g = g.clamp(0.0, 100.0);
        }
        self.g.nat[n].stab = self.g.nat[n].stab.clamp(0.0, 100.0);
    }
    // the player answers event `i` with answer `ans`
    pub fn event_answer(&mut self, i: usize, ans: u8) {
        if i >= self.g.events.len() {
            return;
        }
        let e = self.g.events.remove(i);
        let p = self.g.player;
        let Some(mut b) = self.bud(p).cloned() else { return };
        self.event_apply(&mut b, p, e.kind, ans);
        let (t, a) = (EVENTS[e.kind as usize].0, if ans == 0 { EVENTS[e.kind as usize].2 } else { EVENTS[e.kind as usize].4 });
        let s = format!("{}: {}", t, a);
        self.add_log(s);
        b.rev = self.revenue(&b, p);
        b.exp = self.spending(&b, p);
        if let Some(Some(x)) = self.g.econ.get_mut(p as usize) {
            *x = b;
        }
        self.dirty_ui = true;
    }
}

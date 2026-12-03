// Peace conference: paint occupied cells into treaty items (new region / join region), then sign.
// The conference the player opens goes in turns: each side has points from how the war went (its share of the
// balance x 100); the demands cost points by the share of the loser's people and output they take (all of
// it ~120), a puppet 30, each step of reparations 3. The sides move in turn, the one with more points first:
// the player makes demands and ends the turn, the enemy (with its whole coalition) claims the player's land
// it holds, or reparations. When both sides pass in a row the treaty is fixed and can be signed; white peace
// only while the enemy has few points.
use crate::sim::{fmt, fmt_n, Sim, Zone};
use crate::world::{GH, GW};
use std::collections::BTreeMap;

pub const PCOL: [[u8; 3]; 7] = [[80, 200, 255], [255, 120, 200], [140, 255, 120], [255, 170, 60], [180, 140, 255], [255, 90, 90], [90, 255, 220]];

#[derive(Clone)]
pub struct PcItem {
    pub k: String,
    pub n: String,
    pub t: i64,
    pub dead: bool,
}

pub struct Peace {
    pub x: u16,
    pub av: Vec<u32>,
    pub ps: Vec<u8>,
    pub avs: Vec<bool>,
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    pub bbox: [f32; 4],
    pub items: Vec<PcItem>,
    pub tool: String,
    pub br: f32,
    pub ver: u64,
    pub hi_ver: u64,
    pub cam: [f32; 3], // x, y, k (screen = map*k + xy)
    pub cam_init: bool,
    // treaty terms besides land: make the enemy a puppet; reparations (monthly share step 0..10 of the cap, months)
    pub puppet: bool,
    pub rep_step: i64,
    pub rep_n: i64,
    // cells changed since the last upload to the GPU (x0, y0, x1, y1), and the last brush point of the stroke
    pub dirty: Option<[usize; 4]>,
    pub last: Option<[f32; 2]>,
    // the enemy's terms to the player (it is winning): shown on the map, accepted or (if the war is not lost) refused
    pub inc: Option<Inc>,
    pub pr_up: bool,
    // the enemy coalition (its leader `x` first) and the turn-based bargaining (the conference the player opens)
    pub members: Vec<u16>,
    pub conf: Option<Conf>,
}

// one nation at the table besides the player: a member of the enemy coalition (side 1) or a military ally
// of the player in the same war (side 2), with its own points; only nations that really fought get a seat
pub struct Party {
    pub o: u16,
    pub side: u8,
    pub pts: f64,
    pub spent: f64,
    // land it holds and may still claim (region, cells): the player's (side 1) or the enemy's (side 2)
    pub cand: Vec<(u32, Vec<u32>)>,
    // it asked for a demilitarised zone / that the player leave an alliance (once each)
    pub asked_buf: bool,
    pub asked_union: bool,
}

// one demand at the table: who makes it (side 0 the player, 1 the enemy, 2 the player's allies), what (0 land,
// 1 demilitarised zone, 2 leaving an alliance, 3 reparations, 4 puppet), its cost, and its fate: 0 on the table
// (the other side may still turn it down), 1 agreed, 2 turned down
pub struct Claim {
    pub id: u32,
    pub by: u16,
    pub side: u8,
    pub kind: u8,
    pub r: u32,
    pub cells: Vec<u32>,
    pub steps: i64,
    pub union: usize,
    pub cost: f64,
    pub st: u8,
}

pub struct Conf {
    // the player's own points and the enemy side's total
    pub pts: [f64; 2],
    pub parties: Vec<Party>,
    pub claims: Vec<Claim>,
    pub next_id: u32,
    // points the player spent turning demands down
    pub veto: f64,
    // demands turned down on both sides: past TENSION_MAX the talks break down
    pub tension: u32,
    pub round: i64,
    pub turn: u8,
    pub done: bool,
    pub log: Vec<String>,
}
// what a demand costs: the whole of a country 100 points (a capitulated enemy leaves the winner 150); a puppet,
// a step of reparations, a demilitarised zone, leaving an alliance
pub const PTS_ALL: f64 = 100.0;
pub const PTS_CAPIT: f64 = 150.0;
pub const PTS_PUPPET: f64 = 30.0;
pub const PTS_REP: f64 = 3.0;
pub const PTS_BUF: f64 = 8.0;
pub const PTS_UNION: f64 = 20.0;
// turning a demand down costs half of it; this many refusals and the talks break down (30 days before new ones)
pub const VETO_SHARE: f64 = 0.5;
pub const TENSION_MAX: u32 = 5;
pub const TALKS_COOLDOWN: i64 = 30;
// a claim of the player's allies is drawn with this value (the second last colour), the enemy's with 250
pub const PS_ALLY: u8 = 249;
// white peace is accepted while the enemy has at most this many points
pub const WHITE_PTS: f64 = 25.0;

pub struct Inc {
    pub plan: crate::ai::PeacePlan,
    pub total: bool,
    pub terms: Vec<String>,
    pub share: f64,
    pub can_refuse: bool,
}

// the player may turn the enemy's terms down while holding at least this share of the war's balance
pub const REFUSE_SHARE: f64 = 0.3;

pub const ADJ: &[(&str, &str)] = &[
    ("ru", "Русск"), ("cn", "Китайск"), ("us", "Американск"), ("de", "Немецк"), ("ua", "Украинск"), ("fr", "Французск"), ("gb", "Британск"), ("tr", "Турецк"), ("jp", "Японск"),
    ("in", "Индийск"), ("pl", "Польск"), ("by", "Белорусск"), ("kz", "Казахск"), ("it", "Итальянск"), ("es", "Испанск"), ("ir", "Иранск"), ("br", "Бразильск"), ("ca", "Канадск"),
    ("mx", "Мексиканск"), ("kr", "Корейск"), ("kp", "Северокорейск"), ("sa", "Саудовск"), ("eg", "Египетск"), ("il", "Израильск"), ("ge", "Грузинск"), ("am", "Армянск"),
    ("az", "Азербайджанск"), ("ro", "Румынск"), ("hu", "Венгерск"), ("fi", "Финск"), ("se", "Шведск"), ("no", "Норвежск"), ("pk", "Пакистанск"), ("af", "Афганск"), ("iq", "Иракск"),
    ("sy", "Сирийск"), ("mn", "Монгольск"), ("vn", "Вьетнамск"), ("th", "Тайск"), ("id", "Индонезийск"), ("au", "Австралийск"), ("ar", "Аргентинск"), ("at", "Австрийск"),
    ("ch", "Швейцарск"), ("nl", "Голландск"), ("be", "Бельгийск"), ("gr", "Греческ"), ("rs", "Сербск"), ("md", "Молдавск"), ("lt", "Литовск"), ("lv", "Латвийск"), ("ee", "Эстонск"),
    ("cz", "Чешск"), ("sk", "Словацк"), ("bg", "Болгарск"), ("uz", "Узбекск"), ("tm", "Туркменск"), ("kg", "Киргизск"), ("tj", "Таджикск"), ("dnr", "Донецк"), ("lnr", "Луганск"),
];

// money in millions of $: up to a billion in millions, then billions, then trillions ("$850 млн", "$12.4 млрд")
pub fn money_ru(m: f64) -> String {
    let a = m.abs();
    if a >= 1e6 {
        format!("${:.2} трлн", m / 1e6)
    } else if a >= 1e3 {
        let v = m / 1e3;
        if v >= 100.0 { format!("${:.0} млрд", v) } else { format!("${:.1} млрд", v) }
    } else if a >= 10.0 {
        format!("${:.0} млн", m)
    } else {
        format!("${:.1} млн", m)
    }
}
// a term in months: under a year in months, from 12 on in years (and the months left): "7 мес.", "1 год", "1 год 6 мес."
pub fn term_ru(n: i64) -> String {
    if n < 12 {
        return format!("{} мес.", n);
    }
    let (y, m) = (n / 12, n % 12);
    let w = if y % 10 == 1 && y % 100 != 11 {
        "год"
    } else if (2..=4).contains(&(y % 10)) && !(12..=14).contains(&(y % 100)) {
        "года"
    } else {
        "лет"
    };
    if m == 0 { format!("{} {}", y, w) } else { format!("{} {} {} мес.", y, w, m) }
}

impl Sim {
    pub fn auto_name(&self, o: u16, r: u32) -> String {
        let n = if self.rn[r as usize].is_empty() { "регион".to_string() } else { self.rn[r as usize].clone() };
        let iso = &self.w.nations[o as usize].iso;
        let st = match ADJ.iter().find(|a| a.0 == iso) {
            Some(a) => a.1,
            None => return format!("{} ({})", n, self.nm(o)),
        };
        let w = n.split(' ').next().unwrap_or("").to_lowercase();
        let ends = |s: &[&str]| s.iter().any(|e| w.ends_with(e));
        let g = if ends(&["ая", "яя", "а", "я", "ь"]) && !ends(&["ий", "ый", "ой"]) {
            "ая"
        } else if ends(&["ое", "ее", "о", "е"]) {
            "ое"
        } else {
            "ий"
        };
        format!("{}{} {}", st, g, n)
    }

    pub fn open_peace(&mut self, x: u16) {
        self.speed = 0;
        let me = self.g.player;
        // the whole coalition the player fights on x's side
        let x = if self.g.war.contains(&x) { self.war_leader(x) } else { x };
        // talks that broke down are not resumed at once
        if let Some(&d) = self.pc_cool.get(&x) {
            if self.g.day < d {
                self.toast(format!("Переговоры зашли в тупик: новые возможны через {} дн.", d - self.g.day));
                return;
            }
        }
        let members: Vec<u16> = if self.g.war.contains(&x) { self.coalition_of(x) } else { vec![x] };
        let mut av = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (GW, GH, 0, 0);
        // the player's land the coalition holds: what the enemy may claim, by occupier and region
        let mut cand: std::collections::BTreeMap<(u16, u32), Vec<u32>> = std::collections::BTreeMap::new();
        for i in self.zone_cells(|zz| zz.k == 'o' && members.contains(&zz.o) && self.g.owner[zz.r as usize] == me) {
            let z = &self.g.zones[self.ctl[i] as usize - 1];
            cand.entry((z.o, z.r)).or_default().push(i as u32);
            let (cx, cy) = (i % GW, i / GW);
            x0 = x0.min(cx);
            x1 = x1.max(cx);
            y0 = y0.min(cy);
            y1 = y1.max(cy);
        }
        let cand: Vec<(u16, u32, Vec<u32>)> = cand.into_iter().map(|((o, r), c)| (o, r, c)).collect();
        for i in self.zone_cells(|zz| zz.k == 'o' && zz.o == me && members.contains(&self.g.owner[zz.r as usize])) {
            av.push(i as u32);
            let (cx, cy) = (i % GW, i / GW);
            x0 = x0.min(cx);
            x1 = x1.max(cx);
            y0 = y0.min(cy);
            y1 = y1.max(cy);
        }
        let bbox = if !av.is_empty() {
            [x0 as f32 * crate::topo::MW / GW as f32, y0 as f32 * crate::topo::MH / GH as f32, (x1 + 1) as f32 * crate::topo::MW / GW as f32, (y1 + 1) as f32 * crate::topo::MH / GH as f32]
        } else {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for &r in self.terr(x) {
                let bb = self.w.bb(r as usize);
                b = [b[0].min(bb[0]), b[1].min(bb[1]), b[2].max(bb[2]), b[3].max(bb[3])];
            }
            x0 = 0;
            y0 = 0;
            x1 = 0;
            y1 = 0;
            b
        };
        let mut avs = vec![false; GW * GH];
        for &i in &av {
            avs[i as usize] = true;
        }
        if av.is_empty() && !cand.is_empty() {
            // nothing of ours to take, but the enemy holds our land: the box is its land
            x0 = GW;
            y0 = GH;
            for c in &cand {
                for &i in &c.2 {
                    let (cx, cy) = (i as usize % GW, i as usize / GW);
                    x0 = x0.min(cx);
                    x1 = x1.max(cx);
                    y0 = y0.min(cy);
                    y1 = y1.max(cy);
                }
            }
        }
        // points from how the war went (a capitulated enemy has none), split inside each side by what each
        // nation put into the war
        let capit = members.iter().all(|m| self.g.capit.contains(m));
        let share = if capit { 1.0 } else { self.coalition_share(&members) };
        let (ptot, etot) = if capit { (PTS_CAPIT, 0.0) } else { ((share * 100.0).round(), ((1.0 - share) * 100.0).round()) };
        // the player's allies in this war: military partners and puppets fighting a member of the coalition;
        // a seat only for those who really fought (held land, lost land, or stood with troops on the other side)
        let allies: Vec<u16> = self.nations().into_iter().filter(|&o| o != me && !members.contains(&o)
            && (self.same_union(o, me, crate::unions::MIL) || self.is_pup_of(o, me)) && members.iter().any(|&m| self.at_war(o, m))
            && self.fought(o, &members)).collect();
        let mut ours = allies.clone();
        ours.push(me);
        let seated: Vec<u16> = members.iter().copied().filter(|&m| m == x || self.fought(m, &ours)).collect();
        // weight inside a side: the root of what a nation put into the war, three times over for the two
        // principals (the player and the enemy leader): the main belligerents get the most say
        let wgt = |s: &Self, m: u16| s.war_pot(m).max(1.0).sqrt() * if m == me || m == x { 3.0 } else { 1.0 };
        let ep: f64 = seated.iter().map(|&m| wgt(self, m)).sum::<f64>().max(1.0);
        let ap: f64 = wgt(self, me) + allies.iter().map(|&a| wgt(self, a)).sum::<f64>();
        let mut parties: Vec<Party> = Vec::new();
        for &m in &seated {
            let c: Vec<(u32, Vec<u32>)> = cand.iter().filter(|c| c.0 == m).map(|c| (c.1, c.2.clone())).collect();
            parties.push(Party { o: m, side: 1, pts: (etot * wgt(self, m) / ep).round(), spent: 0.0, cand: c, asked_buf: false, asked_union: false });
        }
        for &a in &allies {
            let mut per: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
            for i in self.zone_cells(|zz| zz.k == 'o' && zz.o == a && members.contains(&self.g.owner[zz.r as usize])) {
                per.entry(self.g.zones[self.ctl[i] as usize - 1].r).or_default().push(i as u32);
            }
            parties.push(Party { o: a, side: 2, pts: (ptot * wgt(self, a) / ap).round(), spent: 0.0, cand: per.into_iter().collect(), asked_buf: false, asked_union: false });
        }
        // a nation without a single point has no seat
        parties.retain(|p| p.pts >= 1.0);
        parties.sort_by(|a, b| a.side.cmp(&b.side).then(b.pts.partial_cmp(&a.pts).unwrap_or(std::cmp::Ordering::Equal)));
        let pts = [(ptot * wgt(self, me) / ap).round(), etot];
        let first = if etot > ptot { 1 } else { 0 };
        let mut log = vec![if capit {
            format!("Противник капитулировал: у вас {:.0} очк., он требовать ничего не может.", pts[0])
        } else {
            format!("Очки: ваша сторона {:.0} (у вас {:.0}), сторона противника {:.0}. Первым ходит {}.", ptot, pts[0], etot, if first == 0 { "игрок" } else { "противник" })
        }];
        let absent: Vec<String> = members.iter().filter(|m| !seated.contains(m)).map(|&m| self.nm(m).to_string()).collect();
        if !absent.is_empty() {
            log.push(format!("Без места за столом (не воевали всерьёз): {}", absent.join(", ")));
        }
        let conf = Conf { pts, parties, claims: Vec::new(), next_id: 1, veto: 0.0, tension: 0, round: 1, turn: first, done: false, log };
        self.pc = Some(Peace { x, av, ps: vec![0; GW * GH], avs, x0, y0, x1, y1, bbox, items: vec![], tool: "brush".into(), br: 4.0, ver: 1, hi_ver: 0, cam: [0.0, 0.0, 1.0], cam_init: false, puppet: false, rep_step: 0, rep_n: 6, dirty: None, last: None, inc: None, pr_up: false, members, conf: Some(conf) });
        // the enemy has more points: it moves first
        if first == 1 {
            self.pc_ai_turn(true);
        }
        self.dirty_ui = true;
    }
    // whether `o` really fought against `opp`: it holds their land, they hold its land, or its troops stand on
    // their land or next to it
    pub fn fought(&self, o: u16, opp: &[u16]) -> bool {
        if self.g.zones.iter().any(|z| z.k == 'o' && z.c > 0 && ((z.o == o && opp.contains(&self.g.owner[z.r as usize])) || (opp.contains(&z.o) && self.g.owner[z.r as usize] == o))) {
            return true;
        }
        self.g.divs.iter().filter(|d| d.o == o).any(|d| {
            let k = self.cell_at(d.x, d.y);
            let r = self.w.reg[k];
            if r == 0 {
                return false;
            }
            let r = r as usize - 1;
            opp.contains(&self.g.owner[r]) || self.w.nb[r].iter().any(|&n| opp.contains(&self.g.owner[n as usize]))
        })
    }
    // the player's painting not yet put on the table: the cells still free to edit, by region
    fn pc_new_land(&self) -> BTreeMap<u32, Vec<u32>> {
        let mut m: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        if let Some(pc) = self.pc.as_ref() {
            for &i in &pc.av {
                let v = pc.ps[i as usize];
                if pc.avs[i as usize] && v >= 1 && v < PS_ALLY {
                    m.entry(self.w.reg[i as usize] as u32 - 1).or_default().push(i);
                }
            }
        }
        m
    }
    // what the player's demands cost now: those on the table (not turned down), the new painting, puppet and
    // reparations not yet put forward, and the points spent turning the enemy's demands down
    pub fn pc_my_cost(&self) -> f64 {
        let pc = match self.pc.as_ref() {
            Some(p) => p,
            None => return 0.0,
        };
        let me = self.g.player;
        let mut v = 0.0;
        if let Some(cf) = pc.conf.as_ref() {
            v += cf.claims.iter().filter(|c| c.side == 0 && c.st != 2).map(|c| c.cost).sum::<f64>() + cf.veto;
        }
        for (r, cells) in self.pc_new_land() {
            v += self.land_cost(r, cells.len(), &pc.members);
        }
        let (pup, steps) = self.pc_unclaimed_terms();
        if pup {
            v += PTS_PUPPET;
        }
        let _ = me;
        v + steps as f64 * PTS_REP
    }
    // the puppet and the reparations steps the player set but has not yet put on the table
    fn pc_unclaimed_terms(&self) -> (bool, i64) {
        let pc = match self.pc.as_ref() {
            Some(p) => p,
            None => return (false, 0),
        };
        let cf = match pc.conf.as_ref() {
            Some(c) => c,
            None => return (pc.puppet, pc.rep_step),
        };
        let has_pup = cf.claims.iter().any(|c| c.side == 0 && c.kind == 4 && c.st != 2);
        let steps: i64 = cf.claims.iter().filter(|c| c.side == 0 && c.kind == 3 && c.st != 2).map(|c| c.steps).sum();
        (pc.puppet && !has_pup, (pc.rep_step - steps).max(0))
    }
    // the output and people of all the land the nations own, occupied or not (an occupied region's income goes
    // to the occupier, but it is still the loser's to give away)
    fn land_totals(&self, from: &[u16]) -> (f64, f64) {
        let (mut g, mut p) = (0.0, 0.0);
        for &m in from {
            for &r in self.terr(m) {
                g += self.g.gdp[r as usize];
                p += self.g.pop[r as usize];
            }
        }
        (g.max(1.0), p.max(1.0))
    }
    // what a piece of land costs: its share of the people and output of the nation(s) it is taken from
    fn land_cost(&self, r: u32, cells: usize, from: &[u16]) -> f64 {
        let f = cells as f64 / self.w.rc[r as usize].max(1) as f64;
        let (g, p) = self.land_totals(from);
        (0.5 * self.g.gdp[r as usize] * f / g + 0.5 * self.g.pop[r as usize] * f / p) * PTS_ALL
    }
    fn add_claim(&mut self, by: u16, side: u8, kind: u8, r: u32, cells: Vec<u32>, steps: i64, union: usize, cost: f64) {
        if let Some(cf) = self.pc.as_mut().and_then(|p| p.conf.as_mut()) {
            let id = cf.next_id;
            cf.next_id += 1;
            cf.claims.push(Claim { id, by, side, kind, r, cells, steps, union, cost, st: 0 });
        }
    }
    // a demand in words: what it is and what it means
    pub fn claim_text(&self, c: &Claim) -> (String, String) {
        let rname = |r: u32| if self.rn[r as usize].is_empty() { "регион".to_string() } else { self.rn[r as usize].clone() };
        let me = self.g.player;
        let x = self.pc.as_ref().map(|p| p.x).unwrap_or(me);
        match c.kind {
            0 => {
                let whole = c.cells.len() as u32 >= self.w.rc[c.r as usize];
                let from = self.g.owner[c.r as usize];
                let pop = self.g.pop[c.r as usize] * c.cells.len() as f64 / self.w.rc[c.r as usize].max(1) as f64;
                (format!("{}{}", rname(c.r), if whole { "" } else { " (часть)" }), format!("земля {} · {} чел.", self.nm(from), fmt_n(pop)))
            }
            1 => ("Демилитаризованная зона".into(), "у вашей новой границы: войска туда не входят".into()),
            2 => (format!("Выход из {}", self.udef(c.union).short), "вы покидаете военный союз".into()),
            3 => {
                let payer = if c.side == 1 { me } else { x };
                (format!("Репарации {}/мес", money_ru(self.rep_step_of(payer, c.by) * c.steps as f64)), format!("{} платит год", self.nm(payer)))
            }
            _ => (format!("{} — марионетка", self.nm(x)), "союзник без своей воли, платит дань".into()),
        }
    }
    // the others' moves after the player's: every party in turn (the enemy first, the player's allies after),
    // each spending about half of what it has left, the enemy maybe turning one of the player's new demands
    // down; `enemy_only` at the opening. Returns whether anyone did anything
    pub fn pc_ai_turn(&mut self, enemy_only: bool) -> bool {
        let n = self.pc.as_ref().and_then(|p| p.conf.as_ref()).map(|c| c.parties.len()).unwrap_or(0);
        let mut any = false;
        // the enemy looks at the player's new demands: the dearest one, if it is big, may be turned down by the
        // party it hurts most (once a round)
        if !enemy_only {
            if let Some(m) = self.pc_ai_veto() {
                any = true;
                self.pc.as_mut().unwrap().conf.as_mut().unwrap().log.push(m);
            }
        }
        for k in 0..n {
            let (side, left) = {
                let p = &self.pc.as_ref().unwrap().conf.as_ref().unwrap().parties[k];
                (p.side, p.pts - p.spent)
            };
            if enemy_only && side != 1 {
                continue;
            }
            let goal = (left / 2.0).max(6.0);
            let mut spent = 0.0;
            let mut msgs: Vec<String> = Vec::new();
            while let Some((m, c)) = self.pc_party_claim(k) {
                msgs.push(m);
                spent += c;
                if spent >= goal {
                    break;
                }
            }
            let o = self.pc.as_ref().unwrap().conf.as_ref().unwrap().parties[k].o;
            if !msgs.is_empty() {
                any = true;
                let line = format!("{} требует: {}", self.nm(o), msgs.join("; "));
                self.pc.as_mut().unwrap().conf.as_mut().unwrap().log.push(line);
            }
        }
        // the player's demands that stood the enemy's turn are agreed
        let cf = self.pc.as_mut().unwrap().conf.as_mut().unwrap();
        for c in cf.claims.iter_mut() {
            if c.side == 0 && c.st == 0 {
                c.st = 1;
            }
        }
        if !any {
            cf.log.push("Остальные участники больше ничего не требуют".to_string());
        }
        cf.turn = 0;
        self.dirty_ui = true;
        any
    }
    // the enemy turns down the player's dearest new demand when it is big (10+ points) and the party it hurts
    // (the land's owner, else the leader) can pay half of it
    fn pc_ai_veto(&mut self) -> Option<String> {
        let x = self.pc.as_ref()?.x;
        let cf = self.pc.as_ref()?.conf.as_ref()?;
        let (ci, cost) = cf.claims.iter().enumerate().filter(|(_, c)| c.side == 0 && c.st == 0 && c.cost >= 10.0)
            .max_by(|a, b| a.1.cost.partial_cmp(&b.1.cost).unwrap_or(std::cmp::Ordering::Equal)).map(|(i, c)| (i, c.cost))?;
        let c = &cf.claims[ci];
        let hurt = if c.kind == 0 { self.g.owner[c.r as usize] } else { x };
        let pk = cf.parties.iter().position(|p| p.o == hurt && p.side == 1).or_else(|| cf.parties.iter().position(|p| p.o == x && p.side == 1))?;
        let p = &cf.parties[pk];
        if p.pts - p.spent < cost * VETO_SHARE {
            return None;
        }
        // a bolder demand is the likelier to be turned down: more than a third of the player's points
        if cost < cf.pts[0] / 3.0 && cost < 25.0 {
            return None;
        }
        let who = p.o;
        let (t, _) = self.claim_text(&cf.claims[ci]);
        self.pc_drop_claim(ci, 2);
        let cf = self.pc.as_mut()?.conf.as_mut()?;
        cf.parties[pk].spent += cost * VETO_SHARE;
        cf.tension += 1;
        Some(format!("{} отклоняет ваше требование: {} (−{:.0} очк. у него)", self.nm(who), t, cost * VETO_SHARE))
    }
    // a demand leaves the table: turned down (st 2) or withdrawn (removed). Its land is drawn plain again; a
    // turned-down piece of the player's painting stays locked
    fn pc_drop_claim(&mut self, ci: usize, st: u8) {
        let pc = match self.pc.as_mut() {
            Some(p) => p,
            None => return,
        };
        let (side, kind, cells, steps) = {
            let c = &pc.conf.as_ref().unwrap().claims[ci];
            (c.side, c.kind, c.cells.clone(), c.steps)
        };
        if kind == 0 {
            for &i in &cells {
                if side == 0 && st != 2 {
                    // withdrawn: the painting is the player's to edit again
                    pc.avs[i as usize] = true;
                } else {
                    Sim::pc_set(pc, i as usize, 0);
                }
            }
        }
        if side == 0 && st == 2 {
            if kind == 4 {
                pc.puppet = false;
            }
            if kind == 3 {
                pc.rep_step = (pc.rep_step - steps).max(0);
            }
        }
        let cf = pc.conf.as_mut().unwrap();
        if st == 2 {
            cf.claims[ci].st = 2;
        } else {
            cf.claims.remove(ci);
        }
    }
    // the player turns an enemy demand down (it pays half of it); the claimant gets its points back
    pub fn pc_reject(&mut self, id: u32) {
        let (ci, cost, by) = match self.pc.as_ref().and_then(|p| p.conf.as_ref()).and_then(|cf| cf.claims.iter().position(|c| c.id == id && c.side == 1 && c.st == 0).map(|i| (i, cf.claims[i].cost, cf.claims[i].by))) {
            Some(v) => v,
            None => return,
        };
        let pts = self.pc.as_ref().unwrap().conf.as_ref().unwrap().pts[0];
        let need = cost * VETO_SHARE;
        if self.pc_my_cost() + need > pts + 0.5 {
            self.toast(format!("Отказ стоит {:.0} очк. — у вас не хватает", need));
            return;
        }
        let (t, _) = self.claim_text(&self.pc.as_ref().unwrap().conf.as_ref().unwrap().claims[ci]);
        self.pc_drop_claim(ci, 2);
        let nm = self.nm(by).to_string();
        let cf = self.pc.as_mut().unwrap().conf.as_mut().unwrap();
        cf.veto += need;
        if let Some(p) = cf.parties.iter_mut().find(|p| p.o == by) {
            p.spent = (p.spent - cost).max(0.0);
        }
        cf.tension += 1;
        cf.log.push(format!("Вы отклоняете требование {}: {} (−{:.0} очк.)", nm, t, need));
        cf.done = false;
        self.pc_check_deadlock();
        self.dirty_ui = true;
    }
    // the player takes back one of its own demands still on the table
    pub fn pc_withdraw(&mut self, id: u32) {
        let ci = match self.pc.as_ref().and_then(|p| p.conf.as_ref()).and_then(|cf| cf.claims.iter().position(|c| c.id == id && c.side == 0 && c.st == 0)) {
            Some(v) => v,
            None => return,
        };
        let kind = self.pc.as_ref().unwrap().conf.as_ref().unwrap().claims[ci].kind;
        self.pc_drop_claim(ci, 0);
        if let Some(pc) = self.pc.as_mut() {
            if kind == 4 {
                pc.puppet = false;
            }
        }
        self.dirty_ui = true;
    }
    // too many refusals: the talks break down, the war goes on
    fn pc_check_deadlock(&mut self) -> bool {
        let (t, x) = match self.pc.as_ref() {
            Some(p) => (p.conf.as_ref().map(|c| c.tension).unwrap_or(0), p.x),
            None => return false,
        };
        if t < TENSION_MAX {
            return false;
        }
        self.pc_cool.insert(x, self.g.day + TALKS_COOLDOWN);
        self.pc = None;
        let s = format!("Переговоры зашли в тупик (противник: {}): слишком много отказов. Война продолжается, новые переговоры — через {} дн.", self.nm(x), TALKS_COOLDOWN);
        self.add_log(s.clone());
        self.toast(s);
        self.dirty_ui = true;
        true
    }
    // one demand of a party: the dearest piece of land it holds and can pay for; the enemy then a
    // demilitarised zone and that the player leave a hostile alliance; else a step of reparations. None: it passes
    fn pc_party_claim(&mut self, k: usize) -> Option<(String, f64)> {
        let me = self.g.player;
        let (members, x) = match self.pc.as_ref() {
            Some(p) => (p.members.clone(), p.x),
            None => return None,
        };
        let (o, side, left, cand, asked_buf, asked_union) = {
            let p = &self.pc.as_ref()?.conf.as_ref()?.parties[k];
            (p.o, p.side, p.pts - p.spent, p.cand.clone(), p.asked_buf, p.asked_union)
        };
        let (has_land, rep) = {
            let cf = self.pc.as_ref()?.conf.as_ref()?;
            (cf.claims.iter().any(|c| c.by == o && c.kind == 0 && c.st != 2), cf.claims.iter().filter(|c| c.by == o && c.kind == 3 && c.st != 2).map(|c| c.steps).sum::<i64>())
        };
        let from: Vec<u16> = if side == 1 { vec![me] } else { members.clone() };
        let mut best: Option<(usize, f64)> = None;
        for (i, (r, cells)) in cand.iter().enumerate() {
            let c = self.land_cost(*r, cells.len(), &from).max(1.0);
            if c <= left + 0.01 && best.map_or(true, |b| c > b.1) {
                best = Some((i, c));
            }
        }
        if let Some((i, c)) = best {
            let (r, cells) = cand[i].clone();
            let pc = self.pc.as_mut().unwrap();
            for &j in &cells {
                Sim::pc_set(pc, j as usize, if side == 1 { 250 } else { PS_ALLY });
            }
            let p = &mut pc.conf.as_mut().unwrap().parties[k];
            p.cand.remove(i);
            p.spent += c;
            self.add_claim(o, side, 0, r, cells, 0, 0, c);
            let t = self.claim_text(self.pc.as_ref().unwrap().conf.as_ref().unwrap().claims.last().unwrap()).0;
            return Some((t, c));
        }
        if side == 1 && has_land && !asked_buf && left >= PTS_BUF {
            let p = &mut self.pc.as_mut().unwrap().conf.as_mut().unwrap().parties[k];
            p.asked_buf = true;
            p.spent += PTS_BUF;
            self.add_claim(o, side, 1, 0, Vec::new(), 0, 0, PTS_BUF);
            return Some(("демилитаризованная зона".into(), PTS_BUF));
        }
        // a hostile military union of the player: only a nation of a rival bloc asks it
        let asked = self.pc.as_ref()?.conf.as_ref()?.parties.iter().any(|p| p.asked_union);
        if side == 1 && !asked_union && !asked && left >= PTS_UNION {
            let sides: Vec<u8> = self.unions_of(o, crate::unions::MIL).iter().map(|&v| self.udef(v).side).collect();
            let u = self.unions_of(me, crate::unions::MIL).into_iter().find(|&u| {
                let sd = self.udef(u).side;
                !self.g.unions[u].members.iter().any(|m| members.contains(m)) && sides.iter().any(|&x| x != 0 && sd != 0 && x != sd)
            });
            if let Some(u) = u {
                let short = self.udef(u).short;
                let p = &mut self.pc.as_mut().unwrap().conf.as_mut().unwrap().parties[k];
                p.asked_union = true;
                p.spent += PTS_UNION;
                self.add_claim(o, side, 2, 0, Vec::new(), 0, u, PTS_UNION);
                return Some((format!("выход из {}", short), PTS_UNION));
            }
        }
        let payer = if side == 1 { me } else { x };
        if left >= PTS_REP && rep < 10 && self.gross_daily(payer) > 0.0 {
            // one more step joins its earlier reparations demand still on the table, or starts a new one
            let p = &mut self.pc.as_mut().unwrap().conf.as_mut().unwrap().parties[k];
            p.spent += PTS_REP;
            let cf = self.pc.as_mut().unwrap().conf.as_mut().unwrap();
            if let Some(c) = cf.claims.iter_mut().find(|c| c.by == o && c.kind == 3 && c.st == 0) {
                c.steps += 1;
                c.cost += PTS_REP;
            } else {
                self.add_claim(o, side, 3, 0, Vec::new(), 1, 0, PTS_REP);
            }
            return Some((format!("репарации {}/мес", money_ru(self.rep_step_of(payer, o) * (rep + 1) as f64)), PTS_REP));
        }
        None
    }
    // the player ends its turn: the enemy's demands it did not turn down are agreed; its new demands go on the
    // table (and must fit its points); then everyone else moves; a round in which nobody does anything ends the
    // bargaining
    pub fn pc_turn(&mut self) {
        let me = self.g.player;
        let cost = self.pc_my_cost();
        let (pts, done) = match self.pc.as_ref().and_then(|p| p.conf.as_ref()) {
            Some(c) => (c.pts[0], c.done),
            None => return,
        };
        if done {
            return;
        }
        if cost > pts + 0.5 {
            self.toast(format!("Требования стоят {:.0} очк., а у вас {:.0}: уберите часть", cost, pts));
            return;
        }
        // the enemy's and the allies' demands of the last turn stand
        for c in self.pc.as_mut().unwrap().conf.as_mut().unwrap().claims.iter_mut() {
            if c.side != 0 && c.st == 0 {
                c.st = 1;
            }
        }
        // the new demands: a claim per region painted, the puppet, the reparations steps
        let members = self.pc.as_ref().unwrap().members.clone();
        let mut new: Vec<String> = Vec::new();
        for (r, cells) in self.pc_new_land() {
            let c = self.land_cost(r, cells.len(), &members);
            let pc = self.pc.as_mut().unwrap();
            for &i in &cells {
                pc.avs[i as usize] = false;
            }
            self.add_claim(me, 0, 0, r, cells, 0, 0, c);
            new.push(self.claim_text(self.pc.as_ref().unwrap().conf.as_ref().unwrap().claims.last().unwrap()).0);
        }
        let (pup, steps) = self.pc_unclaimed_terms();
        if pup {
            self.add_claim(me, 0, 4, 0, Vec::new(), 0, 0, PTS_PUPPET);
            new.push("марионетка".into());
        }
        if steps > 0 {
            self.add_claim(me, 0, 3, 0, Vec::new(), steps, 0, steps as f64 * PTS_REP);
            new.push(format!("репарации ({} шаг.)", steps));
        }
        let acted = !new.is_empty();
        {
            let cf = self.pc.as_mut().unwrap().conf.as_mut().unwrap();
            cf.log.push(if acted { format!("Вы требуете: {}", new.join("; ")) } else { "Вы больше ничего не требуете".to_string() });
            cf.turn = 1;
        }
        let t0 = self.pc.as_ref().unwrap().conf.as_ref().unwrap().tension;
        let others = self.pc_ai_turn(false);
        if self.pc_check_deadlock() {
            return;
        }
        let cf = self.pc.as_mut().unwrap().conf.as_mut().unwrap();
        cf.round += 1;
        if !acted && !others && cf.tension == t0 {
            cf.done = true;
            for c in cf.claims.iter_mut() {
                if c.st == 0 {
                    c.st = 1;
                }
            }
            cf.log.push("Торг окончен: договор можно подписать".into());
        }
        self.dirty_ui = true;
    }
    // white peace: only while the enemy side has few points; everything demanded on all sides is dropped
    pub fn pc_white(&mut self) {
        let (ep, x) = match self.pc.as_ref() {
            Some(p) => (p.conf.as_ref().map(|c| c.pts[1]).unwrap_or(0.0), p.x),
            None => return,
        };
        if ep > WHITE_PTS {
            self.toast(format!("{} отвергает белый мир: у её стороны {:.0} очк. (нужно не больше {:.0})", self.nm(x), ep, WHITE_PTS));
            return;
        }
        if let Some(pc) = self.pc.as_mut() {
            let av = pc.av.clone();
            for i in av {
                Sim::pc_set(pc, i as usize, 0);
            }
            for it in pc.items.iter_mut() {
                it.dead = true;
            }
            pc.puppet = false;
            pc.rep_step = 0;
            if let Some(cf) = pc.conf.as_mut() {
                let cells: Vec<u32> = cf.claims.iter().flat_map(|c| c.cells.clone()).collect();
                cf.claims.clear();
                for i in cells {
                    pc.ps[i as usize] = 0;
                }
                cf.done = true;
            }
        }
        self.pc_sign();
    }
    // the player's share of the balance in the war with x (the bar of the conflict window), 0..1
    pub fn war_share(&self, x: u16) -> f64 {
        if self.g.capit.contains(&x) {
            return 1.0;
        }
        let me = self.g.player;
        let occ_foe = 1.0 - self.held_share(x);
        let occ_me = self.lost_share(x);
        let (am, ax) = (self.g.nat[me as usize].army.max(1.0), self.g.nat[x as usize].army.max(1.0));
        (0.5 + 0.5 * (occ_foe - occ_me) + 0.1 * (am - ax) / (am + ax)).clamp(0.02, 0.98)
    }
    // the enemy x is winning and names its terms: the conference opens with its demands drawn on the map
    pub fn offer_peace(&mut self, x: u16, total: bool) {
        let p = self.g.player;
        let plan = self.peace_plan(x, p, total, true);
        let terms = self.plan_terms(x, p, total, &plan);
        let share = self.war_share(x);
        let can_refuse = !total && share >= REFUSE_SHARE;
        let mut av: Vec<u32> = plan.part_c.iter().flatten().copied().collect();
        av.sort();
        av.dedup();
        let (mut x0, mut y0, mut x1, mut y1) = (GW, GH, 0, 0);
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &i in &av {
            let (cx, cy) = (i as usize % GW, i as usize / GW);
            x0 = x0.min(cx);
            x1 = x1.max(cx);
            y0 = y0.min(cy);
            y1 = y1.max(cy);
            let (mx, my) = (cx as f32 * crate::topo::MW / GW as f32, cy as f32 * crate::topo::MH / GH as f32);
            b = [b[0].min(mx), b[1].min(my), b[2].max(mx), b[3].max(my)];
        }
        if av.is_empty() {
            (x0, y0, x1, y1) = (0, 0, 0, 0);
        }
        let regs: Vec<u32> = if plan.whole.is_empty() && av.is_empty() { self.terr(p).clone() } else { plan.whole.clone() };
        for r in regs {
            let bb = self.w.bb(r as usize);
            b = [b[0].min(bb[0]), b[1].min(bb[1]), b[2].max(bb[2]), b[3].max(bb[3])];
        }
        let mut avs = vec![false; GW * GH];
        let mut ps = vec![0u8; GW * GH];
        for &i in &av {
            avs[i as usize] = true;
            ps[i as usize] = 2;
        }
        self.speed = 0;
        let s = format!("{} выдвигает условия мира{}", self.nm(x), if total { " (капитуляция)" } else { "" });
        self.add_log(s);
        self.pc = Some(Peace {
            x, av, ps, avs, x0, y0, x1, y1, bbox: b, items: vec![], tool: "pan".into(), br: 4.0, ver: 1, hi_ver: 0, cam: [0.0, 0.0, 1.0], cam_init: false,
            puppet: false, rep_step: 0, rep_n: 6, dirty: None, last: None, inc: Some(Inc { plan, total, terms, share, can_refuse }), pr_up: false,
            members: vec![x], conf: None,
        });
        self.dirty_ui = true;
    }
    // a step of reparations at the conference (ten at most): a twentieth of what the payer can pay, and never more
    // than a fortieth of the receiver's own monthly earnings (a small winner can not bleed a giant)
    pub fn rep_step_of(&self, payer: u16, to: u16) -> f64 {
        (self.rep_cap(payer) / 20.0).min(self.gross_daily(to) * 30.0 * 0.025)
    }
    // the most a defeated nation can be made to pay per month: half of its own monthly earnings
    pub fn rep_cap(&self, x: u16) -> f64 {
        (self.gross_daily(x) * 30.0 * 0.5).max(1.0)
    }
    pub fn pc_rep(&mut self, step: i64, months: i64) {
        if let Some(pc) = self.pc.as_mut() {
            pc.rep_step = step.clamp(0, 10);
            pc.rep_n = months.clamp(1, 24);
            pc.ver += 0;
        }
    }
    pub fn pc_puppet(&mut self, on: bool) {
        if let Some(pc) = self.pc.as_mut() {
            pc.puppet = on;
        }
    }
    fn pc_set(pc: &mut Peace, i: usize, v: u8) {
        if pc.ps[i] != v {
            pc.ps[i] = v;
            pc.ver += 1;
            let (x, y) = (i % GW, i / GW);
            pc.dirty = Some(match pc.dirty {
                Some(d) => [d[0].min(x), d[1].min(y), d[2].max(x), d[3].max(y)],
                None => [x, y, x, y],
            });
        }
    }
    // one brush stroke: phase 0 starts it, every next point paints the whole segment from the previous one
    // (stamps half a radius apart), so a quick swipe leaves a continuous band and not a row of dots
    pub fn pc_stroke(&mut self, phase: i32, cx: f32, cy: f32) {
        let (prev, step, tool) = match self.pc.as_ref() {
            Some(p) if p.inc.is_some() => return,
            Some(p) => (if phase == 0 { None } else { p.last }, (p.br * 0.45).max(0.5), p.tool.clone()),
            None => return,
        };
        if tool == "zone" {
            if phase == 0 {
                self.pc_brush(cx, cy);
            }
            return;
        }
        match prev {
            Some([px, py]) => {
                let mut dx = cx - px;
                // the shorter way round the antimeridian
                if dx > GW as f32 / 2.0 {
                    dx -= GW as f32;
                } else if dx < -(GW as f32) / 2.0 {
                    dx += GW as f32;
                }
                let dy = cy - py;
                let n = ((dx * dx + dy * dy).sqrt() / step).ceil().clamp(1.0, 4000.0) as i32;
                for k in 1..=n {
                    let t = k as f32 / n as f32;
                    self.pc_brush((px + dx * t).rem_euclid(GW as f32), py + dy * t);
                }
            }
            None => self.pc_brush(cx, cy),
        }
        if let Some(p) = self.pc.as_mut() {
            p.last = if phase == 2 { None } else { Some([cx, cy]) };
        }
    }
    pub fn pc_brush(&mut self, cx: f32, cy: f32) {
        let ctl = &self.ctl;
        let pc = match self.pc.as_mut() {
            Some(p) => p,
            None => return,
        };
        if pc.tool == "zone" {
            let i = (cy as usize).min(GH - 1) * GW + (cx as usize).min(GW - 1);
            if !pc.avs[i] {
                return;
            }
            let z = ctl[i];
            let av = pc.av.clone();
            for j in av {
                if ctl[j as usize] == z && pc.ps[j as usize] < 2 {
                    Sim::pc_set(pc, j as usize, 1);
                }
            }
            return;
        }
        let ry = pc.br;
        let rx = ry / ((90.0 - cy / GH as f32 * 180.0) * std::f32::consts::PI / 180.0).cos().max(0.2);
        let erase = pc.tool == "erase";
        if pc.av.is_empty() || cx + rx < pc.x0 as f32 || cx - rx > (pc.x1 + 1) as f32 || cy + ry < pc.y0 as f32 || cy - ry > (pc.y1 + 1) as f32 {
            return;
        }
        for j in (cy - ry).floor() as i64..=(cy + ry).ceil() as i64 {
            if j < 0 || j >= GH as i64 {
                continue;
            }
            let dy = (j as f32 + 0.5 - cy) / ry;
            if dy * dy > 1.0 {
                continue;
            }
            let hw = rx * (1.0 - dy * dy).sqrt();
            for ii in (cx - hw).floor() as i64..=(cx + hw).ceil() as i64 {
                if ii < 0 || ii >= GW as i64 {
                    continue;
                }
                let i = j as usize * GW + ii as usize;
                if !pc.avs[i] {
                    continue;
                }
                if erase {
                    Sim::pc_set(pc, i, 0);
                } else if pc.ps[i] == 0 {
                    Sim::pc_set(pc, i, 1);
                }
            }
        }
    }
    pub fn pc_all(&mut self, v: bool) {
        if let Some(pc) = self.pc.as_mut() {
            let av = pc.av.clone();
            for i in av {
                let i = i as usize;
                if v && pc.ps[i] == 0 {
                    Sim::pc_set(pc, i, 1);
                } else if !v && pc.ps[i] == 1 {
                    Sim::pc_set(pc, i, 0);
                }
            }
        }
    }
    fn pc_stats(&self, f: &dyn Fn(u8) -> bool) -> (usize, f64, f64, BTreeMap<u32, u32>) {
        let pc = self.pc.as_ref().unwrap();
        let mut n = 0;
        let mut per: BTreeMap<u32, u32> = BTreeMap::new();
        for &i in &pc.av {
            if !f(pc.ps[i as usize]) {
                continue;
            }
            n += 1;
            *per.entry(self.w.reg[i as usize] as u32 - 1).or_insert(0) += 1;
        }
        let (mut p, mut g) = (0.0, 0.0);
        for (&r, &c) in &per {
            let rc = self.w.rc[r as usize].max(1) as f64;
            p += self.g.pop[r as usize] * c as f64 / rc;
            g += self.g.gdp[r as usize] * c as f64 / rc;
        }
        (n, p, g, per)
    }
    pub fn pc_state_json(&self) -> String {
        let pc = match self.pc.as_ref() {
            Some(p) => p,
            None => return "null".into(),
        };
        let me = self.g.player;
        if let Some(inc) = pc.inc.as_ref() {
            return serde_json::json!({
                "x": pc.x, "me": me, "meName": self.nm(me), "xName": self.nm(pc.x),
                "meFlag": self.w.nations[me as usize].f, "xFlag": self.w.nations[pc.x as usize].f, "tool": "pan",
                "inc": {"terms": inc.terms, "total": inc.total, "share": inc.share, "can_refuse": inc.can_refuse, "need": REFUSE_SHARE,
                        "regs": inc.plan.whole.len(), "parts": inc.plan.part.len()},
            })
            .to_string();
        }
        let sel = self.pc_stats(&|v| v == 1);
        let all_sel = self.pc_stats(&|v| v >= 1);
        let taken = self.pc_stats(&|_| true);
        let info = if !pc.av.is_empty() {
            format!("Занято вами: {} чел.\nВыделено: {} чел. · ${}\nМожно забрать только оккупированные земли. Неразмеченное вернётся стране: {}.", fmt_n(taken.1), fmt_n(sel.1), fmt(sel.2), self.nm(pc.x))
        } else {
            format!("Нет оккупированных земель ({}): требовать можно только репарации и марионетку.", self.nm(pc.x))
        };
        let mut cand: Vec<u32> = Vec::new();
        for &r in all_sel.3.keys() {
            for &n in &self.w.nb[r as usize] {
                if self.g.owner[n as usize] == me && !cand.contains(&n) {
                    cand.push(n);
                }
            }
        }
        let mut list: Vec<u32> = if cand.is_empty() { self.terr(me).clone() } else { cand };
        list.retain(|&r| !self.rn[r as usize].is_empty());
        list.sort_by(|a, b| self.rn[*a as usize].cmp(&self.rn[*b as usize]));
        let items: Vec<serde_json::Value> = pc
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| !it.dead)
            .map(|(k, it)| {
                let v = (k + 2) as u8;
                let st = self.pc_stats(&|x| x == v);
                let c = PCOL[k % PCOL.len()];
                serde_json::json!({"k":k,"label":if it.k=="buf" {"Буферная зона (демилитаризована)".to_string()} else {format!("{} «{}»", if it.k=="new" {"Новый регион"} else {"К региону"}, it.n)},"pop":fmt_n(st.1),"color":if it.k=="buf" {"#c8cdd8".to_string()} else {format!("#{:02x}{:02x}{:02x}",c[0],c[1],c[2])}})
            })
            .collect();
        let mut items = items;
        let cap = self.rep_cap(pc.x);
        let rep_m = cap * pc.rep_step as f64 / 10.0;
        if pc.puppet {
            items.push(serde_json::json!({"k":-1,"label":format!("{} становится марионеткой", self.nm(pc.x)),"pop":format!("дань {}%", (crate::sim::PUP_TRIBUTE * 100.0) as i64),"color":"#f2c14e"}));
        }
        if rep_m > 0.0 {
            items.push(serde_json::json!({"k":-2,"label":format!("Репарации: {} за {}", money_ru(rep_m * pc.rep_n as f64), term_ru(pc.rep_n)),"pop":format!("{}/мес", money_ru(rep_m)),"color":"#3fd07a"}));
        }
        // the bargaining: points, what each side's demands cost, the moves so far
        let conf = pc.conf.as_ref().map(|cf| {
            let cost = self.pc_my_cost();
            let parties: Vec<serde_json::Value> = cf.parties.iter().map(|p| {
                serde_json::json!({"flag": self.w.nations[p.o as usize].f, "name": self.nm(p.o), "side": p.side, "pts": p.pts, "spent": p.spent})
            }).collect();
            // the demands: newest first; what the player may do with each
            let claims: Vec<serde_json::Value> = cf.claims.iter().rev().map(|c| {
                let (t, sub) = self.claim_text(c);
                serde_json::json!({"id": c.id, "flag": self.w.nations[c.by as usize].f, "by": self.nm(c.by), "side": c.side, "kind": c.kind,
                    "title": t, "sub": sub, "cost": c.cost, "st": c.st,
                    "reject": c.side == 1 && c.st == 0 && !cf.done, "rcost": c.cost * VETO_SHARE, "withdraw": c.side == 0 && c.st == 0 && cf.turn == 0})
            }).collect();
            let n = cf.log.len();
            serde_json::json!({"pts": cf.pts, "cost": cost, "round": cf.round, "turn": cf.turn, "done": cf.done,
                "over": cost > cf.pts[0] + 0.5, "log": cf.log[n.saturating_sub(8)..].to_vec(), "parties": parties, "claims": claims,
                "tension": cf.tension, "tension_max": TENSION_MAX,
                "white_ok": cf.pts[1] <= WHITE_PTS, "white_need": WHITE_PTS,
                "members": pc.members.iter().map(|&m| serde_json::json!([self.w.nations[m as usize].f, self.nm(m)])).collect::<Vec<_>>()})
        });
        serde_json::json!({
            "conf": conf,
            "x": pc.x, "me": me, "meName": self.nm(me), "xName": if pc.members.len() > 1 { self.coalition_name(&pc.members) } else { self.nm(pc.x).to_string() },
            "puppet": pc.puppet, "rep_step": pc.rep_step, "rep_n": pc.rep_n,
            "rep_text": if rep_m > 0.0 { format!("{} всего · {}/мес · {}", money_ru(rep_m * pc.rep_n as f64), money_ru(rep_m), term_ru(pc.rep_n)) } else { format!("Без репараций (максимум {}/мес)", money_ru(cap)) },
            "rep_cap": cap, "rep_m": rep_m,
            "meFlag": self.w.nations[me as usize].f, "xFlag": self.w.nations[pc.x as usize].f,
            "info": info, "tool": pc.tool, "br": pc.br,
            "regs": list.iter().map(|&r| serde_json::json!([r, self.rn[r as usize]])).collect::<Vec<_>>(),
            "items": items,
        })
        .to_string()
    }
    pub fn pc_item(&mut self, kind: &str, name: &str, reg: i64) {
        if self.pc_stats(&|v| v == 1).0 == 0 {
            self.toast("Сначала выделите территорию кистью");
            return;
        }
        let n = if kind == "buf" {
            "Буферная зона".to_string()
        } else if kind == "new" {
            let n = name.trim().to_string();
            if n.is_empty() {
                self.toast("Введите название региона");
                return;
            }
            n
        } else {
            if reg < 0 {
                return;
            }
            self.rn[reg as usize].clone()
        };
        let pc = self.pc.as_mut().unwrap();
        pc.items.push(PcItem { k: kind.into(), n, t: if kind == "add" { reg } else { -1 }, dead: false });
        let v = (pc.items.len() + 1) as u8;
        let av = pc.av.clone();
        for i in av {
            if pc.ps[i as usize] == 1 {
                Sim::pc_set(pc, i as usize, v);
            }
        }
    }
    pub fn pc_del(&mut self, k: usize) {
        if let Some(pc) = self.pc.as_mut() {
            if k < pc.items.len() {
                pc.items[k].dead = true;
                let v = (k + 2) as u8;
                let av = pc.av.clone();
                for i in av {
                    if pc.ps[i as usize] == v {
                        Sim::pc_set(pc, i as usize, 0);
                    }
                }
            }
        }
    }
    pub fn fill_holes(&mut self, r: u32, zid: u16) {
        let me = self.ao;
        let [x0, y0, x1, y1] = self.cell_box(r as usize);
        let w = x1 - x0 + 1;
        let h = y1 - y0 + 1;
        let mut vis = vec![0u8; w * h];
        let r1 = (r + 1) as u16;
        let mut q: Vec<usize> = Vec::new();
        for j in y0..=y1 {
            for i in x0..=x1 {
                let li = (j - y0) * w + i - x0;
                let k = j * GW + i;
                if vis[li] != 0 || self.w.reg[k] != r1 || self.ctl[k] == zid {
                    continue;
                }
                q.clear();
                q.push(k);
                vis[li] = 1;
                let mut ok = true;
                // edges against the annexed zone vs against water: an island piece off the coast is not a hole
                let (mut in_e, mut water_e) = (0u32, 0u32);
                let mut a = 0;
                while a < q.len() {
                    let c = q[a];
                    a += 1;
                    // keep walking the whole component (so none of it is mistaken for a small hole later);
                    // it just can't be filled
                    if q.len() > crate::ai::SPECK_MAX {
                        ok = false;
                    }
                    for o in [-1i64, 1, -(GW as i64), GW as i64] {
                        let n = (c as i64 + o) as usize;
                        let (ni, nj) = (n % GW, n / GW);
                        if ni < x0 || ni > x1 || nj < y0 || nj > y1 {
                            ok = false;
                            continue;
                        }
                        let nl = (nj - y0) * w + ni - x0;
                        if self.w.reg[n] == 0 {
                            water_e += 1;
                        } else if self.ctl[n] == zid {
                            in_e += 1;
                        }
                        if self.w.reg[n] == r1 && self.ctl[n] != zid {
                            if vis[nl] == 0 {
                                vis[nl] = 1;
                                q.push(n);
                            }
                        } else if self.w.reg[n] != r1 && self.w.reg[n] != 0 && self.ctrl_of(n) != me {
                            // touches land of another province we don't hold: not an enclosed hole
                            ok = false;
                        }
                    }
                }
                if ok && in_e >= 3 && in_e >= water_e {
                    for &c in q.clone().iter() {
                        self.set_cell(c, zid);
                    }
                }
            }
        }
    }
    pub fn pc_sign(&mut self) {
        // the enemy's own terms: the player accepts them
        if self.pc.as_ref().map(|p| p.inc.is_some()).unwrap_or(false) {
            let pc = self.pc.take().unwrap();
            let inc = pc.inc.unwrap();
            let p = self.g.player;
            self.apply_peace(pc.x, p, inc.total, inc.plan);
            self.ao = p;
            self.zone_full = true;
            self.dirty_ui = true;
            return;
        }
        // a turn-based conference: only once the bargaining is over
        let (pup, steps) = self.pc_unclaimed_terms();
        let changed = pup || steps > 0 || !self.pc_new_land().is_empty();
        if let Some(cf) = self.pc.as_mut().and_then(|p| p.conf.as_mut()) {
            // new demands after the bargaining ended: it opens again
            if cf.done && changed {
                cf.done = false;
                cf.log.push("Вы изменили требования: торг продолжается".into());
            }
            if !cf.done {
                self.toast("Торг не окончен: завершайте ходы, пока обе стороны не перестанут выдвигать требования");
                self.dirty_ui = true;
                return;
            }
        }
        // the enemy only signs terms that match how the war went (a conference without turns)
        if let Some(pc) = self.pc.as_ref().filter(|p| p.conf.is_none()) {
            let x = pc.x;
            let dem = pc.av.iter().filter(|&&i| pc.ps[i as usize] != 0).count();
            let (pup, rs) = (pc.puppet, pc.rep_step);
            if self.g.war.contains(&x) && !self.ai_accepts(x, dem, pup, rs) {
                let s = if dem == 0 && !pup && rs == 0 {
                    format!("{} отвергает белый мир: она выигрывает войну.", self.nm(x))
                } else {
                    format!("{} отвергает условия: требования больше, чем вы добились на фронте.", self.nm(x))
                };
                self.toast(s);
                return;
            }
        }
        let mut pc = match self.pc.take() {
            Some(p) => p,
            None => return,
        };
        let me = self.g.player;
        let x = pc.x;
        let members: Vec<u16> = if pc.members.is_empty() { vec![x] } else { pc.members.clone() };
        // what the others won at the conference: the enemy our land it holds, a demilitarised zone, our leaving a
        // union, reparations; our allies the enemy's land they hold and reparations from it
        let mut lost = 0;
        let mut foe_rep = 0.0;
        let mut ally_got: Vec<String> = Vec::new();
        let mut bufs_for: Vec<u16> = Vec::new();
        if let Some(cf) = pc.conf.take() {
            for c in cf.claims.iter().filter(|c| c.side != 0 && c.st != 2) {
                match c.kind {
                    0 => {
                        let ao0 = self.ao;
                        if c.cells.len() as u32 >= self.w.rc[c.r as usize] {
                            self.g.owner[c.r as usize] = c.by;
                            self.occ_clear_region(c.r);
                        } else {
                            self.ao = c.by;
                            self.annex_part(c.by, c.r, &c.cells);
                        }
                        self.ao = ao0;
                        if c.side == 1 {
                            lost += 1;
                        } else {
                            ally_got.push(format!("{} — {}", self.nm(c.by), self.rn[c.r as usize]));
                        }
                    }
                    1 => bufs_for.push(c.by),
                    2 => {
                        let pups = self.puppets_of(me);
                        self.g.unions[c.union].members.retain(|m| *m != me && !pups.contains(m));
                        let s = format!("По мирному договору вы выходите из {}.", self.udef(c.union).name);
                        self.add_log(s);
                    }
                    3 => {
                        if c.side == 1 {
                            let m = self.rep_step_of(me, c.by) * c.steps as f64;
                            foe_rep += m;
                            self.g.reps.push(crate::sim::Rep { from: me, to: c.by, m, n: 12 });
                        } else {
                            self.g.reps.push(crate::sim::Rep { from: x, to: c.by, m: self.rep_step_of(x, c.by) * c.steps as f64, n: 12 });
                        }
                    }
                    _ => {}
                }
            }
        }
        self.ao = me;
        // the enemy's occupation of our land ends with the war
        for i in self.zone_cells(|zz| zz.k == 'o' && members.contains(&zz.o) && self.g.owner[zz.r as usize] == me) {
            self.set_cell(i, 0);
        }
        self.g.socc.retain(|&r, o| !(members.contains(o) && self.g.owner[r as usize] == me));
        for &m in &members {
            self.g.truce.push([me as i64, m as i64, self.g.day + 720]);
            self.ai.asked.remove(&m);
        }
        let (mut got, mut _whole) = (0, 0);
        let mut bufs = 0;
        let mut sel1: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &i in &pc.av {
            if pc.ps[i as usize] == 1 {
                sel1.entry(self.w.reg[i as usize] as u32 - 1).or_default().push(i);
            }
        }
        for (r, cells) in sel1 {
            let n = self.auto_name(me, r);
            pc.items.push(PcItem { k: "auto".into(), n, t: -1, dead: false });
            let v = (pc.items.len() + 1) as u8;
            for i in cells {
                pc.ps[i as usize] = v;
            }
        }
        let items = pc.items.clone();
        for (k, it) in items.iter().enumerate() {
            if it.dead {
                continue;
            }
            self.g.gid += 1;
            let mut gid = self.g.gid;
            if it.k == "add" && it.t >= 0 && self.g.owner[it.t as usize] == me {
                if let Some(&g) = self.g.rg.get(&(it.t as u32)) {
                    gid = g;
                } else {
                    self.g.rg.insert(it.t as u32, gid);
                }
            }
            let v = (k + 2) as u8;
            let mut per: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for &i in &pc.av {
                if pc.ps[i as usize] == v {
                    per.entry(self.w.reg[i as usize] as u32 - 1).or_default().push(i);
                }
            }
            if it.k == "buf" {
                // demilitarised buffer zone: the land stays the enemy's, but no troops may enter it
                for (r, cells) in per {
                    self.g.zones.push(Zone { r, o: x, k: 'b', c: 0, n: it.n.clone(), m: -1, g: 0 });
                    let zid = self.g.zones.len() as u16;
                    for i in cells {
                        self.set_cell(i as usize, zid);
                    }
                    bufs += 1;
                }
                continue;
            }
            for (r, cells) in per {
                got += 1;
                if cells.len() as u32 >= self.w.rc[r as usize] {
                    self.g.owner[r as usize] = me;
                    self.occ_clear_region(r);
                    _whole += 1;
                    if it.k != "add" {
                        self.g.rg.insert(r, gid);
                    }
                    if it.k == "new" {
                        self.g.rn.insert(r, it.n.clone());
                        self.rn[r as usize] = it.n.clone();
                    }
                    continue;
                }
                self.g.zones.push(Zone { r, o: me, k: 'a', c: 0, n: it.n.clone(), m: it.t, g: gid });
                let zid = self.g.zones.len() as u16;
                for i in cells {
                    self.set_cell(i as usize, zid);
                }
                self.fill_holes(r, zid);
            }
        }
        for &i in &pc.av {
            let z = self.ctl[i as usize];
            if z != 0 && self.g.zones[z as usize - 1].k == 'o' && self.g.zones[z as usize - 1].o == me {
                self.set_cell(i as usize, 0);
            }
        }
        // occupied slivers of the defeated nations: kept if the land around them is now ours
        let sl: Vec<u32> = self.g.socc.iter().filter(|(&r, &o)| o == me && members.contains(&self.g.owner[r as usize])).map(|(&r, _)| r).collect();
        for r in sl {
            if self.sliver_surrounded(me, r) {
                self.g.owner[r as usize] = me;
                self.occ_clear_region(r);
            }
            self.g.socc.remove(&r);
        }
        self.g.war.retain(|w| !members.contains(w));
        let mut extra: Vec<String> = Vec::new();
        if lost > 0 {
            extra.push(format!("уступлено противнику: {}", lost));
        }
        if !ally_got.is_empty() {
            extra.push(format!("союзникам: {}", ally_got.join(", ")));
        }
        // demilitarised strips on our side of the new borders
        for w in bufs_for {
            if self.buffer_strip(w, me) > 0 {
                extra.push(format!("демилитаризованная зона у границы с {}", self.nm(w)));
            }
        }
        if foe_rep > 0.0 {
            extra.push(format!("мы платим репарации {}/мес на 1 год", money_ru(foe_rep)));
        }
        if pc.puppet && !self.terr(x).is_empty() {
            self.g.pup.insert(x, me);
            if !self.g.allies.contains(&x) {
                self.g.allies.push(x);
            }
            self.end_ai_wars_where(|w| w[0] == x || w[1] == x);
            extra.push("марионетка".into());
        }
        let rep_m = self.rep_cap(x) * pc.rep_step as f64 / 10.0;
        if rep_m > 0.0 && pc.rep_n > 0 {
            self.g.reps.push(crate::sim::Rep { from: x, to: me, m: rep_m, n: pc.rep_n });
            extra.push(format!("репарации {}/мес на {}", money_ru(rep_m), term_ru(pc.rep_n)));
        }
        if bufs > 0 {
            extra.push("буферная зона".into());
        }
        self.g.capit.retain(|w| !members.contains(w));
        self.g.war_me.retain(|w| !members.contains(w));
        for &m in &members {
            self.g.war_t.remove(&m);
            self.g.wl.remove(&m);
        }
        self.socc_clean();
        for &m in &members {
            self.drop_dead_fronts(m);
            self.g.rel.insert(m, if self.is_pup_of(m, me) { 100.0 } else { -20.0 });
            // the enemy's fronts against us are disbanded as well
            self.ao = m;
            self.drop_dead_fronts(me);
        }
        self.drop_stale_occupation();
        self.ao = me;
        // the war is over: both sides' troops on land that is not their own (also a new puppet's) go home
        for &m in &members {
            self.divs_home(me, m);
            self.divs_home(m, me);
        }
        // the nations that fought beside either side go home too
        self.coalition_peace(me, x);
        let word = if got % 10 == 1 && got % 100 != 11 {
            "территория"
        } else if (2..=4).contains(&(got % 10)) && !(10..20).contains(&(got % 100)) {
            "территории"
        } else {
            "территорий"
        };
        let foe_name = if members.len() > 1 { self.coalition_name(&members) } else { self.nm(x).to_string() };
        let mut s = if got > 0 { format!("Мирный договор — {}: присоединено {} {}", foe_name, got, word) } else if extra.is_empty() { format!("Мирный договор — {} (белый мир)", foe_name) } else { format!("Мирный договор — {}", foe_name) };
        if !extra.is_empty() {
            s = format!("{}; {}", s, extra.join(", "));
        }
        if !s.ends_with('.') {
            s.push('.');
        }
        self.add_log(s.clone());
        self.toast(s);
        self.recalc();
        self.zone_full = true;
        self.dirty_ui = true;
    }
    pub fn pc_close(&mut self) {
        if let Some(pc) = self.pc.as_ref() {
            if let Some(inc) = pc.inc.as_ref() {
                let x = pc.x;
                if !inc.can_refuse {
                    self.toast(if inc.total { "Капитуляция: отказаться от условий нельзя".to_string() } else { format!("Отказаться нельзя: перевес меньше {}%", (REFUSE_SHARE * 100.0) as i64) });
                    return;
                }
                self.ai.refused.insert(x, self.g.day);
                let s = format!("Вы отвергли условия: {}. Война продолжается.", self.nm(x));
                self.add_log(s.clone());
                self.toast(s);
            }
        }
        self.pc = None;
        self.dirty_ui = true;
    }
    // selection cells for the map fill shader, box (x0, y0, w, h): 0 = not ours to take, 1 = free, 2 = brushed, 3+ = item.
    // Everything at the first call (or `full`), then only the rectangle changed since; None if nothing to send.
    pub fn pc_cells(&mut self, full: bool) -> Option<([i32; 4], bool, [usize; 4], Vec<u8>)> {
        let pc = self.pc.as_mut()?;
        if pc.av.is_empty() && pc.conf.as_ref().map_or(true, |c| c.parties.iter().all(|p| p.cand.is_empty()) && c.claims.is_empty()) {
            return None;
        }
        let bx = [pc.x0 as i32, pc.y0 as i32, (pc.x1 - pc.x0 + 1) as i32, (pc.y1 - pc.y0 + 1) as i32];
        let [a0, b0, a1, b1] = if full {
            [pc.x0, pc.y0, pc.x1, pc.y1]
        } else {
            match pc.dirty {
                Some(d) => [d[0].max(pc.x0), d[1].max(pc.y0), d[2].min(pc.x1), d[3].min(pc.y1)],
                None => return None,
            }
        };
        pc.dirty = None;
        if a1 < a0 || b1 < b0 {
            return None;
        }
        let (w, h) = (a1 - a0 + 1, b1 - b0 + 1);
        let mut d = vec![0u8; w * h];
        for j in 0..h {
            let row = (b0 + j) * GW;
            for i in 0..w {
                let c = row + a0 + i;
                if pc.avs[c] || pc.ps[c] >= PS_ALLY {
                    // the allies' claims in the second last colour, the enemy's in the last
                    d[j * w + i] = if pc.ps[c] == PS_ALLY { 16 } else { pc.ps[c].min(250) + 1 };
                }
            }
        }
        Some((bx, full, [a0 - pc.x0, b0 - pc.y0, w, h], d))
    }
}


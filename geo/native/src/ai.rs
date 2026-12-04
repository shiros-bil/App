// Computer nations: when to go to war (never against a stronger neighbour, never all at once), their armies
// (divisions, several fronts per war, offensive plans aimed at a weak spot or as pincers to encircle enemy
// divisions, stopping failed attacks), battles between divisions, encirclements, and peace treaties whose new
// borders follow provinces and the line of the front instead of straight cuts.
use crate::front::{pl_at, pl_len, OP_BLED, OP_BROKEN, OP_CANCEL, OP_LONG, OP_NOSTART, OP_NO_ATK, OP_PINCER_RB, OP_STALLED, OP_STALL_H};
use crate::sim::{Rep, Sim, Zone, CAPIT_SHARE};
use crate::topo::MW;
use crate::world::{GH, GW};
use std::collections::{HashMap, HashSet};

// ---------------- tuning ----------------
// contact distance between hostile divisions (map units, ~20 km each)
const CONTACT: f32 = 1.6;
// strength lost per hour per unit of enemy power in contact
const K_STR: f32 = 0.006;
// organisation lost per hour at even odds
const K_ORG: f32 = 0.017;
// below this organisation a division is broken: it cannot hold back an attacker nor push itself
const ORG_BROKEN: f32 = 0.22;
// a division under this strength is destroyed
const STR_DEAD: f32 = 1500.0;
// encirclement (HOI4-like): hours a cut-off division lives on what it carries before supply runs out
pub const SUPPLY_GRACE: f32 = 48.0;
// after that, every hour: strength lost to hunger, cold and desertion, and organisation lost
const ENC_ATTRITION: f32 = 45.0;
const ENC_ORG_LOSS: f32 = 0.02;
// combat power of a starving division
const ENC_POWER: f32 = 0.6;
// a cut-off division that loses a battle (its organisation gone) has nowhere to retreat: it is destroyed
const ENC_ORG_DEAD: f32 = 0.05;
// a breakout needs at least this much organisation
pub const BREAKOUT_ORG: f32 = 0.3;
// a defence behind a major river: the defender takes this share of the losses, the attacker crossing it more
const RIVER_DEF: f32 = 0.6;
const RIVER_ATK: f32 = 1.25;
// a nation never declares war unless its military is this many times the target's
const WAR_RATIO: f64 = 1.6;
const WAR_RATIO_PLAYER: f64 = 2.0;
// no new war between two nations for this many days after a peace
const TRUCE_DAYS: i64 = 720;
// most divisions a computer nation fields
const MAX_DIVS: usize = 400;
// most new divisions per army pass (every 6 hours) — no endless spam
const DIVS_PER_PASS: usize = 12;

#[derive(Default)]
pub struct AiState {
    // divisions a nation lost (keeps division numbers growing)
    pub lost_n: HashMap<u16, u32>,
    // running offensives: front id -> (start hour, attack strength at start)
    pub ops: HashMap<u32, (i64, f32)>,
    // front id -> hour before which it starts no new offensive (rest after an attack)
    pub cool: HashMap<u32, i64>,
    // war key -> (score, day it last changed)
    pub ws: HashMap<u32, (f64, i64)>,
    // last time a nation's fronts were re-cut into sectors
    pub split_h: HashMap<(u16, u16), i64>,
    // nations that already asked the player for peace
    pub asked: HashSet<u16>,
    // nations whose terms the player turned down, and the day (they wait before naming terms again)
    pub refused: HashMap<u16, i64>,
    // statistics (for tests): offensives, pincers, called off, destroyed in battle, in pockets, pulled back,
    // counter-attacks, breakthroughs (spearheads), fallback lines drawn, enemy bulges cut off at the neck
    pub st: [u32; 10],
    // treaty terms used by the AI: whole provinces, parts along the front, full annexation, buffer zones,
    // puppets, reparations, white peace
    pub pt: [u32; 7],
    // consecutive encirclement checks per division (+ cut off, - in contact with the main land)
    pub cut: HashMap<u32, i8>,
    // encirclement check: component label per map cell (pass stamp << 16 | component), reused between passes
    pub lab: Vec<u32>,
    pub lab_pass: u32,
    // tests: the next treaty always draws a buffer zone
    pub force_buf: bool,
    // divisions pulled out of the line to recover
    pub rest: HashSet<u32>,
    // pockets on the map (recomputed with every encirclement check): for drawing and the UI
    pub kessels: Vec<Kessel>,
    // each nation's reserve (divisions kept off the fronts)
    pub res: HashMap<u16, Vec<u32>>,
    // how offensives ended (all sides, for tests): see the OP_* codes in front.rs
    pub os: [u32; 10],
    // game hours spent by offensives that reached their goal (with os[OP_DONE]: the average length)
    pub op_hours: i64,
}

// the largest piece of unoccupied land a treaty still hands over (closed in by the winner): leftovers only
pub const SPECK_MAX: usize = crate::world::area_cells(12);

// land a state counts as its own though another holds it: (the breakaway, by ISO code or name; the state, by ISO
// code; where it goes back to, for the message). Rebel groups count for the state they rose against
// (nations.json "par"). When that state wins a war against it, it takes all of it back.
const CLAIMS: &[(&str, &str, &str)] = &[
    ("dnr", "ua", "к Донецкой области"),
    ("lnr", "ua", "к Луганской области"),
    ("abh", "ge", ""),
    ("sos", "ge", ""),
    ("pmr", "md", ""),
    ("art", "az", ""),
    ("xk", "rs", ""),
    ("tw", "cn", ""),
    ("eh", "ma", ""),
    ("Сомалиленд", "so", ""),
    ("Северный Кипр", "cy", ""),
];
// ready-made war aims of the computer (named as taken: accusative): when `w` beats `l` and holds at least half of these provinces of `l`,
// it takes all of them (the rest of what it holds follows the usual rules: they are never extended to everything
// it occupied)
const AIMS: &[(&str, &str, &str, &[&str])] = &[
    ("ru", "cn", "Желтороссию", &["Хэйлунцзян", "Гирин", "Ляонин"]),
    ("cn", "ru", "Внешнюю Маньчжурию", &["Приморский край", "Хабаровский край", "Амурская область", "Еврейская автономная область"]),
    ("ru", "ua", "Новороссию", &["Донецкая область", "Луганская область", "Запорожская область", "Херсонская область", "Николаевская область", "Одесская область", "Харьковская область", "Днепропетровская область"]),
    ("fi", "ru", "Восточную Карелию", &["Карелия"]),
    ("cn", "mn", "Внешнюю Монголию", &["Дорнод", "Сухэ-Батор", "Дорноговь", "Хэнтий", "Говь-Сумбэр", "Дундговь", "Умнеговь"]),
];

// a treaty worked out before it is signed (see peace_plan)
#[derive(Clone, Default)]
pub struct PeacePlan {
    pub whole: Vec<u32>,
    pub part: Vec<u32>,
    pub part_c: Vec<Vec<u32>>,
    pub r_buf: Option<f64>,
    pub r_rep: Option<f64>,
    pub rep_m: Option<f64>,
    // what the treaty is called in the news (a claim taken back, a ready-made war aim)
    pub label: Option<String>,
}

// one pocket: the land a side still holds inside the ring, and its divisions there
#[derive(Clone, Default)]
pub struct Kessel {
    pub o: u16,
    pub cells: Vec<u32>,
    pub divs: Vec<u32>,
    // label point (map units)
    pub x: f32,
    pub y: f32,
}

pub fn pk(a: u16, b: u16) -> u32 {
    let (a, b) = if a < b { (a, b) } else { (b, a) };
    a as u32 * 65536 + b as u32
}

fn bez(a: [f32; 2], c: [f32; 2], b: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            [u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1]]
        })
        .collect()
}

// length of a border polyline, jumps between separate pieces not counted
fn flen(l: &[[f32; 2]]) -> f32 {
    let mut s = 0.0;
    for i in 1..l.len() {
        let d = (l[i][0] - l[i - 1][0]).hypot(l[i][1] - l[i - 1][1]);
        if d < 3.0 {
            s += d;
        }
    }
    s
}

fn wrap_d(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let mut dx = (ax - bx).abs();
    if dx > MW / 2.0 {
        dx = MW - dx;
    }
    dx.hypot(ay - by)
}

impl Sim {
    // ================= one game hour =================
    pub fn hour_step(&mut self, pf: &mut dyn FnMut(&'static str, f64), clock: &dyn Fn() -> f64) -> bool {
        for d in self.g.divs.iter_mut() {
            d.ox = d.x;
            d.oy = d.y;
        }
        let t0 = clock();
        let mv = !self.g.divs.is_empty() && self.move_divs(1.0);
        self.g.hour += 1;
        let t1 = clock();
        pf("движение", t1 - t0);
        if mv {
            self.hmv = true;
        }
        // marches to front posts still waiting for a route (normally worked off between frames already)
        self.route_queue(4.0, clock);
        let t1b = clock();
        pf("бои:маршруты", t1b - t1);
        if !self.g.divs.is_empty() {
            // pockets are checked every 6 hours (a global walk over the land around every division)
            if self.g.hour % 6 == 1 {
                self.encircle_tick();
            }
            let t1c = clock();
            pf("бои:окружения", t1c - t1b);
            self.combat_tick();
        }
        let t2 = clock();
        pf("бои", t2 - t1);
        if !self.g.fronts.is_empty() {
            let mut fi = 0;
            while fi < self.g.fronts.len() {
                if self.g.fronts[fi].exec {
                    if self.g.fronts[fi].plan.is_some() {
                        self.ao = self.g.fronts[fi].o;
                        self.plan_tick(fi);
                    } else {
                        self.g.fronts[fi].exec = false;
                    }
                }
                fi += 1;
            }
            self.ao = self.g.player;
            let t3 = clock();
            pf("план", t3 - t2);
            self.cover_tick();
            pf("бреши", clock() - t3);
        }
        self.ao = self.g.player;
        if self.g.hour % 6 == 3 && !self.g.war.is_empty() {
            self.capit_check();
        }
        let t4 = clock();
        self.ai_armies();
        self.ao = self.g.player;
        pf("ИИ армии", clock() - t4);
        if self.g.hour % 24 == 0 {
            let t5 = clock();
            self.day_tick();
            let t6 = clock();
            pf("эк:день", t6 - t5);
            self.ai_diplomacy();
            let t7 = clock();
            pf("эк:дипломатия", t7 - t6);
            self.ai_peace();
            pf("эк:мир", clock() - t7);
            self.ao = self.g.player;
            pf("экономика", clock() - t5);
        }
        mv
    }

    // ================= strength =================
    // military power: soldiers in reserve plus those in divisions, times technology
    pub fn mil(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        let ds: f64 = self.g.divs.iter().filter(|d| d.o == o).map(|d| d.str_ as f64 * (0.4 + 0.6 * d.org as f64)).sum();
        (n.army.max(0.0) + ds) * n.tech
    }
    // what a nation can put into a war: its army now plus what its economy and people can still mobilise
    // (a giant worn down in one war is still no prey for a small neighbour)
    pub fn war_pot(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        self.mil(o) + (self.income(o).max(0.0) * 0.1 + self.pop_of(o).max(0.0) * 0.0005) * n.tech
    }
    // power of a nation with its overlord / puppets standing behind it
    fn bloc_mil(&self, o: u16) -> f64 {
        let mut m = self.war_pot(o);
        if let Some(&ov) = self.g.pup.get(&o) {
            m += self.war_pot(ov);
        }
        for (&p, &ov) in &self.g.pup {
            if ov == o {
                m += self.war_pot(p) * 0.5;
            }
        }
        if o == self.g.player {
            for &a in &self.g.allies {
                m += self.war_pot(a) * 0.4;
            }
        }
        m
    }
    // the strength an attacker must face: the target with its military union behind it (the partners are bound
    // to come only to defend: a member that attacks fights alone)
    fn defended_mil(&self, o: u16) -> f64 {
        self.bloc_mil(o) + self.union_cover(o) * 0.5
    }
    // temperament 0.15..1: how readily a nation fights (fixed per nation)
    pub fn aggr(&self, o: u16) -> f64 {
        let mut h = (o as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58476D1CE4E5B9);
        h ^= h >> 32;
        0.15 + 0.85 * ((h % 1000) as f64 / 1000.0)
    }
    // share of x's land occupied by `by`
    pub fn occ_share(&self, by: u16, x: u16) -> f64 {
        let tot: u64 = self.terr(x).iter().map(|&r| self.w.rc[r as usize] as u64).sum();
        if tot == 0 {
            return 0.0;
        }
        let mut occ = 0u64;
        for z in &self.g.zones {
            if z.k == 'o' && z.o == by && self.g.owner[z.r as usize] == x {
                occ += z.c as u64;
            }
        }
        for (&r, &o) in &self.g.socc {
            if o == by && self.g.owner[r as usize] == x {
                occ += self.w.rc[r as usize] as u64;
            }
        }
        (occ as f64 / tot as f64).min(1.0)
    }
    // share of x's land it still holds against all its enemies
    pub fn held_frac(&self, x: u16) -> f64 {
        let mut f = 1.0;
        for e in self.wars_of(x) {
            f -= self.occ_share(e, x);
        }
        f.max(0.0)
    }
    // nations that own land next to x's
    pub fn neighbours(&self, x: u16) -> Vec<u16> {
        let mut v: HashSet<u16> = HashSet::new();
        for &r in self.terr(x) {
            for &n in &self.w.nb[r as usize] {
                let o = self.g.owner[n as usize];
                if o != x {
                    v.insert(o);
                }
            }
        }
        let mut v: Vec<u16> = v.into_iter().collect();
        v.sort();
        v
    }
    fn truce(&self, a: u16, b: u16) -> bool {
        let d = self.g.day;
        self.g.truce.iter().any(|t| ((t[0] == a as i64 && t[1] == b as i64) || (t[0] == b as i64 && t[1] == a as i64)) && t[2] > d)
    }

    // allies, overlord and puppets: their land is a way out of a pocket; a neutral's border is not
    pub fn friendly(&self, a: u16, b: u16) -> bool {
        if a == b || self.is_pup_of(a, b) || self.is_pup_of(b, a) {
            return true;
        }
        let p = self.g.player;
        (a == p && self.g.allies.contains(&b)) || (b == p && self.g.allies.contains(&a))
    }

    // ================= battles =================
    // a division pushing into enemy land (on its own orders or in an offensive)
    fn attacking(&self, i: usize) -> bool {
        let d = &self.g.divs[i];
        if (d.pf != 0 && !d.path.is_empty()) || d.tk.is_some() {
            return true;
        }
        if d.hold || d.path.is_empty() {
            return false;
        }
        let q = d.path[0];
        let k = self.cell_at(q[0], q[1]);
        self.w.reg[k] != 0 && self.ctrl_of(k) != d.o
    }
    // a major river runs between two divisions (on the straight line from one to the other)
    fn river_between(&self, i: usize, j: usize) -> bool {
        let (a, b) = (&self.g.divs[i], &self.g.divs[j]);
        let mut dx = b.x - a.x;
        if dx > MW / 2.0 {
            dx -= MW;
        } else if dx < -MW / 2.0 {
            dx += MW;
        }
        let dy = b.y - a.y;
        let (sx, sy) = (GW as f32 / MW, GH as f32 / crate::topo::MH);
        let steps = ((dx * sx).hypot(dy * sy) * 2.0).ceil() as i32 + 1;
        for q in 0..=steps {
            let t = q as f32 / steps as f32;
            let x = (((a.x + dx * t) * sx).floor() as i32).rem_euclid(GW as i32) as usize;
            let y = (((a.y + dy * t) * sy).floor() as i32).clamp(0, GH as i32 - 1) as usize;
            if self.w.riv[y * GW + x] != 0 {
                return true;
            }
        }
        false
    }
    pub fn combat_tick(&mut self) {
        let n = self.g.divs.len();
        let cs = 2.0f32;
        let gx = (MW / cs) as i32;
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, d) in self.g.divs.iter().enumerate() {
            let k = (((d.x.rem_euclid(MW)) / cs) as i32, (d.y / cs) as i32);
            grid.entry(k).or_default().push(i);
        }
        let atk: Vec<bool> = (0..n).map(|i| self.attacking(i)).collect();
        let tech: Vec<f32> = self.g.divs.iter().map(|d| self.g.nat[d.o as usize].tech as f32).collect();
        let own: Vec<bool> = self
            .g
            .divs
            .iter()
            .map(|d| {
                let k = self.cell_at(d.x, d.y);
                self.w.reg[k] != 0 && self.ctrl_of(k) == d.o
            })
            .collect();
        let pw: Vec<f32> = (0..n)
            .map(|i| {
                let d = &self.g.divs[i];
                let sup = if d.enc && d.enc_h > SUPPLY_GRACE { ENC_POWER } else { 1.0 };
                d.str_ * tech[i] * (0.35 + 0.65 * d.org) * sup
            })
            .collect();
        // an entrenched division on its own land takes less from an attack
        // an entrenched division on its own land takes less from an attack — but not one cut off in a pocket,
        // which takes more
        // (more so once its supply is gone)
        let def: Vec<f32> = (0..n)
            .map(|i| {
                let d = &self.g.divs[i];
                if d.enc {
                    if d.enc_h > SUPPLY_GRACE { 1.5 } else { 1.15 }
                } else if !atk[i] && own[i] {
                    0.6
                } else {
                    1.0
                }
            })
            .collect();
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let mut cnt = vec![0u32; n];
        for i in 0..n {
            let d = &self.g.divs[i];
            let (ci, cj) = (((d.x.rem_euclid(MW)) / cs) as i32, (d.y / cs) as i32);
            for dj in -1..=1 {
                for di in -1..=1 {
                    let key = ((ci + di).rem_euclid(gx), cj + dj);
                    if let Some(v) = grid.get(&key) {
                        for &j in v {
                            if j <= i {
                                continue;
                            }
                            let e = &self.g.divs[j];
                            // the ring presses a pocket: troops cut off are always in battle with it
                            if e.o == d.o || !(atk[i] || atk[j] || d.enc || e.enc) {
                                continue;
                            }
                            if wrap_d(d.x, d.y, e.x, e.y) > CONTACT || !self.at_war(d.o, e.o) {
                                continue;
                            }
                            pairs.push((i, j));
                            cnt[i] += 1;
                            cnt[j] += 1;
                        }
                    }
                }
            }
        }
        let mut dm = vec![0f32; n];
        let mut om = vec![0f32; n];
        let mut eng = vec![0u8; n];
        for &(i, j) in &pairs {
            let (ai, aj) = (pw[i] / cnt[i] as f32, pw[j] / cnt[j] as f32);
            // an attack across a major river: the side holding behind it takes much less, the one wading over
            // takes more
            let (mut fi, mut fj) = (1f32, 1f32);
            if atk[i] != atk[j] {
                let (a, b) = if atk[i] { (&mut fi, &mut fj) } else { (&mut fj, &mut fi) };
                if self.river_between(i, j) {
                    *a = RIVER_ATK;
                    *b = RIVER_DEF;
                }
                // the ground the defender holds: forests, hills, mountains, marshes and cities favour it
                let dd = if atk[i] { &self.g.divs[j] } else { &self.g.divs[i] };
                let fx = crate::terrain::FX[self.w.ter(self.cell_at(dd.x, dd.y)) as usize];
                *a *= fx.atk;
                *b *= fx.def;
            }
            dm[j] += ai * K_STR * def[j] * fj;
            dm[i] += aj * K_STR * def[i] * fi;
            om[j] += (ai / pw[j].max(1.0)).min(3.0) * K_ORG * def[j] * fj;
            om[i] += (aj / pw[i].max(1.0)).min(3.0) * K_ORG * def[i] * fi;
            // a broken division no longer holds anyone back
            if self.g.divs[j].org >= ORG_BROKEN {
                eng[i] = eng[i].saturating_add(1);
            }
            if self.g.divs[i].org >= ORG_BROKEN {
                eng[j] = eng[j].saturating_add(1);
            }
        }
        let ter_attr: Vec<f32> = self.g.divs.iter().map(|d| crate::terrain::FX[self.w.ter(self.cell_at(d.x, d.y)) as usize].attr).collect();
        let mut dead: Vec<usize> = Vec::new();
        let mut starved = 0u32;
        let mut annihil = 0u32;
        for i in 0..n {
            let o = self.g.divs[i].o;
            let d = &mut self.g.divs[i];
            // a pocket (as in HOI4): for SUPPLY_GRACE hours the division lives on what it carries, with no
            // reinforcements and no rest; then hunger and desertion eat its strength and order. One that loses a
            // battle inside the ring has nowhere to retreat and is destroyed outright.
            if d.enc {
                d.enc_h += 1.0;
                if d.enc_h > SUPPLY_GRACE {
                    // no land of its own around it at all: it is pressed from every side and goes faster
                    let k = if own[i] { 1.0 } else { 3.0 };
                    d.str_ -= ENC_ATTRITION * k;
                    d.org = (d.org - ENC_ORG_LOSS * k).max(0.0);
                }
                if cnt[i] > 0 {
                    d.str_ -= dm[i];
                    d.org = (d.org - om[i]).max(0.0);
                    d.eng = eng[i];
                    if d.org <= ENC_ORG_DEAD {
                        dead.push(i);
                        annihil += 1;
                        continue;
                    }
                } else {
                    d.eng = 0;
                }
                if d.str_ < STR_DEAD {
                    dead.push(i);
                    starved += 1;
                }
                continue;
            }
            d.enc_h = 0.0;
            // rough country away from home (jungle, mountains, marsh, desert, arctic) wears troops out
            if !own[i] && ter_attr[i] > 0.0 {
                d.str_ -= ter_attr[i];
            }
            if cnt[i] > 0 {
                d.str_ -= dm[i];
                d.org = (d.org - om[i]).max(0.0);
                d.eng = eng[i];
                // a broken attacker stops pushing
                if atk[i] && d.org < ORG_BROKEN {
                    d.eng = d.eng.max(1);
                }
                if d.str_ < STR_DEAD {
                    dead.push(i);
                }
            } else {
                d.eng = if atk[i] && d.org < ORG_BROKEN { 1 } else { 0 };
                d.org = (d.org + 0.012).min(1.0);
                // reinforcements from the reserve while resting on own land
                if own[i] && d.str_ < 10000.0 {
                    let a = &mut self.g.nat[o as usize].army;
                    let add = (10000.0 - d.str_).min(70.0).min(a.max(0.0) as f32);
                    d.str_ += add;
                    *a -= add as f64;
                }
            }
        }
        if !dead.is_empty() {
            let p = self.g.player;
            let mut lost_p = 0;
            let mut kill_p = 0;
            let mut lost_enc = 0;
            let mut kill_enc = 0;
            for &i in &dead {
                let d = &self.g.divs[i];
                if d.o == p {
                    lost_p += 1;
                    if d.enc {
                        lost_enc += 1;
                    }
                } else if self.at_war(p, d.o) {
                    kill_p += 1;
                    if d.enc {
                        kill_enc += 1;
                    }
                }
            }
            if lost_p > 0 {
                let s = if lost_enc > 0 { format!("Разгромлено наших дивизий: {} (из них в котле: {})", lost_p, lost_enc) } else { format!("Разгромлено наших дивизий: {}", lost_p) };
                self.add_log(s.clone());
                self.toast(s);
            }
            if kill_p > 0 {
                let s = if kill_enc > 0 { format!("Разгромлено дивизий противника: {} (из них в котле: {})", kill_p, kill_enc) } else { format!("Разгромлено дивизий противника: {}", kill_p) };
                self.add_log(s.clone());
                self.toast(s);
            }
            self.ai.st[3] += dead.len() as u32 - starved - annihil;
            self.ai.st[4] += starved + annihil;
            self.remove_divs(dead);
        }
        // every hour: a division left standing on water with no march (stopped on a bridge or a river crossing)
        // steps onto the nearest own land
        for i in 0..self.g.divs.len() {
            let d = &self.g.divs[i];
            if d.path.is_empty() && self.w.reg[self.cell_at(d.x, d.y)] == 0 {
                let (o, x, y) = (d.o, d.x, d.y);
                if let Some(t) = self.free_mine(o, x, y, 40).or_else(|| self.home_point(o, x, y)) {
                    let d = &mut self.g.divs[i];
                    d.x = t[0];
                    d.y = t[1];
                    d.r = t[2] as u32;
                }
            }
        }
        // every few hours: divisions cut off on enemy-held cells (their post overrun) fall back to own land
        if self.g.hour % 4 == 0 {
            let ao0 = self.ao;
            for i in 0..self.g.divs.len() {
                // on the land of a nation it is not at war with (and not a friend of): land changed hands under
                // it (liberated, a treaty between others) — it is taken home at once, whatever it was doing
                {
                    let d = &self.g.divs[i];
                    let k = self.cell_at(d.x, d.y);
                    if self.w.reg[k] != 0 {
                        let c = self.ctrl_of(k);
                        if c != d.o && !self.at_war(d.o, c) && !self.friendly(d.o, c) {
                            let o = d.o;
                            let (x, y) = (d.x, d.y);
                            if let Some(t) = self.free_mine(o, x, y, 80) {
                                let d = &mut self.g.divs[i];
                                d.x = t[0];
                                d.y = t[1];
                                d.ox = d.x;
                                d.oy = d.y;
                                d.vx = 0.0;
                                d.vy = 0.0;
                                d.r = t[2] as u32;
                                d.path.clear();
                                d.cv = None;
                                d.pf = 0;
                                d.tk = None;
                            }
                            continue;
                        }
                    }
                }
                if self.attacking(i) {
                    continue;
                }
                let d = &self.g.divs[i];
                if !d.path.is_empty() || d.pf != 0 || d.enc {
                    continue;
                }
                let o = d.o;
                let (x, y) = (d.x, d.y);
                let k = self.cell_at(x, y);
                if self.w.reg[k] == 0 || self.ctrl_of(k) == o {
                    continue;
                }
                self.ao = o;
                if let Some(p) = self.snap_mine(x, y, 24) {
                    self.route_own = true;
                    let ok = self.order_div(i, p[0], p[1], p[2] as u32, true);
                    self.route_own = false;
                    // back over our own land if possible; otherwise it fights its way back (taking the land it
                    // walks over back, see move_divs)
                    if !ok && !self.order_div(i, p[0], p[1], p[2] as u32, true) {
                        // no way back over land it may enter (e.g. the war is over): it is shipped home
                        let ow = self.ctrl_of(k);
                        if !self.at_war(o, ow) {
                            let d = &mut self.g.divs[i];
                            d.x = p[0];
                            d.y = p[1];
                            d.vx = 0.0;
                d.ox = d.x;
                d.oy = d.y;
                            d.vy = 0.0;
                            d.r = p[2] as u32;
                        }
                    }
                    self.g.divs[i].cv = None;
                }
            }
            self.ao = ao0;
        }
    }
    // take divisions off the map (destroyed or disbanded): fronts and selection forget them
    pub fn remove_divs(&mut self, mut idx: Vec<usize>) {
        idx.sort();
        idx.dedup();
        let ids: HashSet<u32> = idx.iter().map(|&i| self.g.divs[i].id).collect();
        for &i in &idx {
            let o = self.g.divs[i].o;
            *self.ai.lost_n.entry(o).or_insert(0) += 1;
        }
        for &i in idx.iter().rev() {
            self.g.divs.remove(i);
        }
        for f in self.g.fronts.iter_mut() {
            f.divs.retain(|id| !ids.contains(id));
            f.atk.retain(|id| !ids.contains(id));
            f.fol.retain(|id| !ids.contains(id));
        }
        self.sels.retain(|id| !ids.contains(id));
        if self.sel_div.map(|id| ids.contains(&id)).unwrap_or(false) {
            self.sel_div = None;
        }
        self.dirty_ui = true;
    }
    // an encirclement closed by `me`: enemy divisions standing inside it surrender
    pub fn pocket_divs(&mut self, me: u16, cells: &[u32]) {
        if self.g.divs.is_empty() || cells.is_empty() {
            return;
        }
        let set: HashSet<u32> = cells.iter().copied().collect();
        let mut caught: Vec<usize> = Vec::new();
        for (i, d) in self.g.divs.iter().enumerate() {
            if d.o == me || !self.at_war(me, d.o) || d.enc {
                continue;
            }
            let k = self.cell_at(d.x, d.y) as u32;
            if set.contains(&k) {
                caught.push(i);
            }
        }
        if caught.is_empty() {
            return;
        }
        // whether they are really cut off (or stand right next to their own land) is decided by encircle_tick
        // a moment later: one check is advanced so the pocket starts to bite soon
        for &i in &caught {
            let id = self.g.divs[i].id;
            let c = self.ai.cut.entry(id).or_insert(0);
            *c = (*c).max(1);
        }
    }
    fn encircle_msg(&mut self, caught: &[usize]) {
        let p = self.g.player;
        let mine = caught.iter().filter(|&&i| self.g.divs[i].o == p).count();
        let theirs = caught.iter().filter(|&&i| self.g.divs[i].o != p && self.at_war(p, self.g.divs[i].o)).count();
        if mine > 0 {
            let s = format!("Наши дивизии в котле: {} — без снабжения они долго не продержатся, пробейте к ним коридор!", mine);
            self.add_log(s.clone());
            self.toast(s);
        }
        if theirs > 0 {
            let s = format!("Котёл: окружено дивизий противника — {}", theirs);
            self.add_log(s.clone());
            self.toast(s);
        }
    }
    // which divisions are cut off: the land their side holds around them is a small piece surrounded only by
    // enemies at war (and the sea). Checked every few hours; a corridor to the main land ends the encirclement.
    pub fn encircle_tick(&mut self) {
        // a piece of our land bigger than this is no pocket (about 1200 km across): the walk stops there
        const LIMIT: usize = crate::world::area_cells(2000);
        let n = self.g.divs.len();
        if n == 0 {
            return;
        }
        // cell -> component id (stamped with this pass); comp -> encircled?
        let mut lab = std::mem::take(&mut self.ai.lab);
        if lab.len() != GW * GH {
            lab = vec![0u32; GW * GH];
        }
        self.ai.lab_pass = (self.ai.lab_pass + 1) & 0xffff;
        if self.ai.lab_pass == 0 {
            lab.iter_mut().for_each(|v| *v = 0);
            self.ai.lab_pass = 1;
        }
        let stamp = self.ai.lab_pass << 16;
        let get = |lab: &Vec<u32>, k: usize| -> Option<u32> {
            let v = lab[k];
            if v & 0xffff0000 == stamp {
                Some(v & 0xffff)
            } else {
                None
            }
        };
        let mut comp_enc: Vec<bool> = Vec::new();
        // cells of each component walked (kept for pockets only)
        let mut comp_cells: Vec<Vec<u32>> = Vec::new();
        // division -> its component (None: no land of its own under or near it)
        let mut div_comp: Vec<Option<u32>> = vec![None; n];
        let mut newly: Vec<usize> = Vec::new();
        let mut freed: Vec<usize> = Vec::new();
        for i in 0..n {
            let (o, x, y) = (self.g.divs[i].o, self.g.divs[i].x, self.g.divs[i].y);
            let foes = self.wars_of(o);
            if foes.is_empty() {
                if self.g.divs[i].enc {
                    freed.push(i);
                }
                continue;
            }
            // no enemy anywhere near: it cannot be in a pocket (a pocket is at most LIMIT cells across)
            if !self.g.divs[i].enc {
                let k0 = self.cell_at(x, y);
                let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
                let mut near = false;
                'n: for dj in (-45i64..=45).step_by(3) {
                    let j = cj + dj;
                    if j < 0 || j >= GH as i64 {
                        continue;
                    }
                    for di in (-45i64..=45).step_by(3) {
                        let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                        if self.w.reg[k] != 0 {
                            let c = self.ctrl_of(k);
                            if c != o && foes.contains(&c) {
                                near = true;
                                break 'n;
                            }
                        }
                    }
                }
                if !near {
                    let id = self.g.divs[i].id;
                    self.ai.cut.insert(id, -3);
                    continue;
                }
            }
            // the division's own land: its cell, or the nearest own cell close by
            let k0 = self.cell_at(x, y);
            let mut start: Option<usize> = None;
            if self.w.reg[k0] != 0 && self.ctrl_of(k0) == o {
                start = Some(k0);
            } else {
                let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
                'f: for r in 1..=12i64 {
                    for dj in -r..=r {
                        for di in -r..=r {
                            let j = cj + dj;
                            if j < 1 || j >= GH as i64 - 1 {
                                continue;
                            }
                            let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                            if self.w.reg[k] != 0 && self.ctrl_of(k) == o {
                                start = Some(k);
                                break 'f;
                            }
                        }
                    }
                }
            }
            let enc = match start {
                None => {
                    // deep in enemy-held land with nothing of ours around: cut off, unless it is attacking
                    let d = &self.g.divs[i];
                    !(d.pf != 0 || d.tk.is_some() || !d.path.is_empty() && !d.hold)
                }
                Some(s0) => {
                    if let Some(c) = get(&lab, s0) {
                        div_comp[i] = Some(c);
                        comp_enc[c as usize]
                    } else {
                        let cid = (comp_enc.len() as u32).min(0xfffe);
                        let tot: u64 = self.terr(o).iter().map(|&r| self.w.rc[r as usize] as u64).sum();
                        let mut st = vec![s0];
                        let mut cells: Vec<u32> = vec![s0 as u32];
                        lab[s0] = stamp | cid;
                        let (mut cnt, mut big, mut en_e, mut wat_e, mut oth_e) = (1usize, false, 0u32, 0u32, 0u32);
                        while let Some(k) = st.pop() {
                            let x = k % GW;
                            // 8-connected: land touching only at a corner still links up
                            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                                let y = (k / GW) as i64 + dy;
                                if y < 0 || y >= GH as i64 {
                                    big = true;
                                    continue;
                                }
                                let m = y as usize * GW + (x as i64 + dx).rem_euclid(GW as i64) as usize;
                                if m < GW || m >= GW * (GH - 1) {
                                    big = true;
                                    continue;
                                }
                                if self.w.reg[m] == 0 {
                                    wat_e += 1;
                                    continue;
                                }
                                let c = self.ctrl_of(m);
                                if c == o {
                                    if let Some(other) = get(&lab, m) {
                                        // touching land already walked from another division: connected to it,
                                        // so it shares its fate (an open, big area means no pocket here)
                                        if other != cid && !comp_enc[other as usize] {
                                            big = true;
                                            break;
                                        }
                                        continue;
                                    }
                                    lab[m] = stamp | cid;
                                    cells.push(m as u32);
                                    cnt += 1;
                                    if cnt >= LIMIT {
                                        big = true;
                                        break;
                                    }
                                    st.push(m);
                                } else if self.at_war(o, c) {
                                    en_e += 1;
                                } else if self.friendly(o, c) {
                                    // an ally's land: supply and a way out
                                    oth_e += 1;
                                } else {
                                    // a neutral border closes the pocket just like the enemy
                                    en_e += 1;
                                }
                            }
                            if big {
                                break;
                            }
                        }
                        // a piece much smaller than the nation, closed in by enemies only (sea at most as much)
                        let e = !big && oth_e == 0 && en_e > 0 && en_e >= wat_e && (cnt as f64) < tot as f64 * 0.5;

                        comp_enc.push(e);
                        comp_cells.push(if e { cells } else { Vec::new() });
                        div_comp[i] = Some(cid);
                        e
                    }
                }
            };
            // two checks in a row (6 hours) before a division counts as cut off or as out of the pocket,
            // so a pocket that is closed and reopened at once does not flicker
            let id = self.g.divs[i].id;
            let c = self.ai.cut.entry(id).or_insert(0);
            *c = if enc { (*c).max(0) + 1 } else { (*c).min(0) - 1 };
            *c = (*c).clamp(-3, 3);
            let c = *c;
            let was = self.g.divs[i].enc;
            if !was && c >= 2 {
                newly.push(i);
                self.g.divs[i].enc = true;
            } else if was && c <= -2 {
                freed.push(i);
            }
        }
        self.ai.lab = lab;
        for &i in &freed {
            self.g.divs[i].enc = false;
            self.g.divs[i].enc_h = 0.0;
        }
        // the pockets for the map: each closed piece of land with cut-off divisions in it; divisions with no land
        // of their own left around them form a pocket of their own (no area, just the label)
        let mut ks: Vec<crate::ai::Kessel> = Vec::new();
        let mut by_comp: HashMap<u32, usize> = HashMap::new();
        for i in 0..n {
            let d = &self.g.divs[i];
            if !d.enc {
                continue;
            }
            let ki = match div_comp[i].filter(|&c| comp_enc.get(c as usize).copied().unwrap_or(false)) {
                Some(c) => *by_comp.entry(c).or_insert_with(|| {
                    ks.push(crate::ai::Kessel { o: d.o, cells: std::mem::take(&mut comp_cells[c as usize]), ..Default::default() });
                    ks.len() - 1
                }),
                None => {
                    // join a landless pocket of the same side close by
                    match ks.iter().position(|k| k.cells.is_empty() && k.o == d.o && (k.x / k.divs.len() as f32 - d.x).abs() < 6.0 && (k.y / k.divs.len() as f32 - d.y).abs() < 6.0) {
                        Some(p) => p,
                        None => {
                            ks.push(crate::ai::Kessel { o: d.o, ..Default::default() });
                            ks.len() - 1
                        }
                    }
                }
            };
            ks[ki].divs.push(d.id);
            ks[ki].x += d.x;
            ks[ki].y += d.y;
        }
        for k in ks.iter_mut() {
            let n = k.divs.len().max(1) as f32;
            k.x /= n;
            k.y /= n;
        }
        self.ai.kessels = ks;
        if self.ai.cut.len() > 4 * n + 64 {
            let ids: HashSet<u32> = self.g.divs.iter().map(|d| d.id).collect();
            self.ai.cut.retain(|k, _| ids.contains(k));
        }
        if !newly.is_empty() {
            self.encircle_msg(&newly);
        }
        let p = self.g.player;
        let out = freed.iter().filter(|&&i| self.g.divs[i].o == p).count();
        if out > 0 {
            let s = format!("Коридор пробит: из котла вышли дивизии — {}", out);
            self.add_log(s.clone());
            self.toast(s);
        }
    }

    // ================= armies of computer nations =================
    fn ai_armies(&mut self) {
        let p = self.g.player;
        let h = self.g.hour;
        let mut set: HashSet<u16> = HashSet::new();
        for w in &self.g.ai_war {
            set.insert(w[0]);
            set.insert(w[1]);
        }
        for &x in &self.g.war {
            set.insert(x);
        }
        for pr in &self.g.prep {
            set.insert(pr[0] as u16);
            set.insert(pr[1] as u16);
        }
        for d in &self.g.divs {
            set.insert(d.o);
        }
        // every nation keeps a standing army in peacetime too
        for o in self.nations() {
            set.insert(o);
        }
        set.remove(&p);
        let mut v: Vec<u16> = set.into_iter().collect();
        v.sort();
        for o in v {
            // every nation thinks once per 8 hours, spread over the hours
            if (h + o as i64) % 8 != 0 {
                continue;
            }
            if self.terr(o).is_empty() {
                let idx: Vec<usize> = (0..self.g.divs.len()).filter(|&i| self.g.divs[i].o == o).collect();
                if !idx.is_empty() {
                    self.remove_divs(idx);
                }
                continue;
            }
            self.ai_army(o);
        }
        self.ao = p;
    }
    // enemies a nation fights or is about to attack (with whether the war is on)
    fn foes(&self, o: u16) -> Vec<(u16, bool)> {
        let mut v: Vec<(u16, bool)> = self.wars_of(o).into_iter().map(|x| (x, true)).collect();
        for pr in &self.g.prep {
            if pr[0] as u16 == o && !v.iter().any(|x| x.0 == pr[1] as u16) {
                v.push((pr[1] as u16, false));
            }
            // the target sees the troops massing and mans its border too
            if pr[1] as u16 == o && !v.iter().any(|x| x.0 == pr[0] as u16) {
                v.push((pr[0] as u16, false));
            }
        }
        v
    }
    fn ai_army(&mut self, o: u16) {
        self.ao = o;
        let foes = self.foes(o);
        if foes.is_empty() {
            self.ai_demob(o);
            return;
        }
        // 1) fronts: the border with every enemy, cut into sectors (several fronts on a long border)
        let mut sect: Vec<(u16, bool, f32)> = Vec::new();
        for &(t, live) in &foes {
            let g = match self.front_geom(t) {
                Some(g) => g,
                None => {
                    // no common border left: fronts against it are pointless
                    let dead: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == o && self.g.fronts[fi].t == Some(t) && !self.g.fronts[fi].exec).collect();
                    for fi in dead.into_iter().rev() {
                        self.drop_front_quiet(fi);
                    }
                    continue;
                }
            };
            let len = flen(&g.0);
            if len < 0.5 {
                continue;
            }
            self.ensure_sectors(o, t, &g.0, len);
            sect.push((t, live, len));
        }
        if sect.is_empty() {
            return;
        }
        // 2) how many divisions: enough to man the borders, scaled by the enemy's strength, within the reserve
        let total: f32 = sect.iter().map(|s| s.2).sum();
        // enough to man every border, and more than the enemy brings (as far as the reserve allows)
        let en: usize = self.g.divs.iter().filter(|d| sect.iter().any(|s| s.0 == d.o)).count();
        // a nation that was attacked builds up harder (it must hold and then hit back); the aggressor keeps a
        // steady edge over what it faces
        let defending = sect.iter().any(|s| s.1 && !self.aggressor(o, s.0));
        let edge = if defending { 2.0 } else { 1.8 };
        let live_war = sect.iter().any(|s| s.1);
        let have = self.g.divs.iter().filter(|d| d.o == o).count();
        // a nation at war mobilises: up to 2% of its people under arms (a big country fields hundreds of
        // divisions, a small one a handful), paid from the treasury
        if live_war {
            let cap_men = self.pop_of(o) * 0.02;
            let under = have as f64 * 10000.0 + self.g.nat[o as usize].army;
            let c = self.income(o) * 0.002 + 10.0;
            if self.g.nat[o as usize].army < 150000.0 && under < cap_men && self.g.nat[o as usize].money + self.income(o) * 0.15 > c {
                let add = (self.g.nat[o as usize].army * 0.15).max(60000.0).min(cap_men - under);
                let n = &mut self.g.nat[o as usize];
                n.army += add;
                n.money -= c;
            }
        }
        let pool = (self.g.nat[o as usize].army / 10000.0).max(0.0) as usize;
        // enough to man every border thickly and well more than the enemy brings; at war, most of what the
        // reserve of men allows
        let mut need = ((total / 0.7 + 4.0) as usize).max((en as f32 * edge) as usize + 4);
        if live_war {
            need = need.max(have + pool * 7 / 10);
        }
        let target = need.min(have + pool).min(MAX_DIVS);
        let mut made = 0;
        // a nation at war mobilises on credit (its treasury may go into the red; debt costs stability later)
        let credit = if sect.iter().any(|s| s.1) { self.income(o) * 0.15 } else { 0.0 };
        let per_pass = if defending { DIVS_PER_PASS + 4 } else { DIVS_PER_PASS };
        while have + made < target && made < per_pass {
            let c = self.div_cost_of(o);
            let n = &self.g.nat[o as usize];
            if n.money + credit < c || n.army < 15000.0 {
                break;
            }
            if !self.spawn_div(o) {
                break;
            }
            made += 1;
        }
        // 3) divisions without a front go where the line is thinnest (a reserve is held back)
        self.assign_free(o);
        // 3b) direct orders to single divisions: worn-out ones stopped and pulled back, reserves thrown at
        //     breakthroughs or sent deep where the enemy has nobody
        let live: Vec<u16> = sect.iter().filter(|s| s.1).map(|s| s.0).collect();
        self.ai_manual(o, &live);
        // 4) offensives
        self.watch_ops(o);
        for &(t, live, _) in &sect {
            if live {
                self.plan_offensives(o, t);
            }
        }
    }
    fn drop_front_quiet(&mut self, fi: usize) {
        if self.g.fronts[fi].exec {
            self.ai.os[OP_CANCEL] += 1;
        }
        self.op_reset(fi);
        let f = self.g.fronts.remove(fi);
        self.cover.remove(&f.id);
        self.fseg.remove(&f.id);
        self.parea.remove(&f.id);
        self.ai.ops.remove(&f.id);
        let ids: HashSet<u32> = f.divs.iter().copied().collect();
        for d in self.g.divs.iter_mut() {
            if ids.contains(&d.id) {
                d.cv = None;
                d.tk = None;
                d.ln = None;
                d.pf = 0;
                d.role = 0;
            }
        }
    }
    // keep k fronts against t, each holding one stretch of the border
    fn ensure_sectors(&mut self, o: u16, t: u16, pts: &[[f32; 2]], len: f32) {
        let k = ((len / 16.0).round() as usize).clamp(1, 4);
        let mut fr: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == o && self.g.fronts[fi].t == Some(t)).collect();
        let busy = fr.iter().any(|&fi| self.g.fronts[fi].exec || self.g.fronts[fi].plan.is_some());
        let last = self.ai.split_h.get(&(o, t)).copied().unwrap_or(-99999);
        if fr.len() == k && (busy || self.g.hour - last < 24 * 12) {
            return;
        }
        if busy && !fr.is_empty() {
            return;
        }
        self.ai.split_h.insert((o, t), self.g.hour);
        // sector ends at equal distances along the border
        let c = pl_len(pts, 3.0);
        let ends: Vec<[f32; 2]> = (0..=k).map(|i| pl_at(pts, &c, i as f32 / k as f32)).collect();
        while fr.len() > k {
            let fi = fr.pop().unwrap();
            let ids = self.g.fronts[fi].divs.clone();
            self.drop_front_quiet(fi);
            fr = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == o && self.g.fronts[fi].t == Some(t)).collect();
            if let Some(&f0) = fr.first() {
                self.g.fronts[f0].divs.extend(ids);
                self.g.fronts[f0].cv_s = 0;
            }
        }
        while fr.len() < k {
            self.make_front_ds(Vec::new(), pts.to_vec(), Some(t), None);
            fr.push(self.g.fronts.len() - 1);
        }
        for (i, &fi) in fr.iter().enumerate() {
            self.g.fronts[fi].ends = if k == 1 { None } else { Some([ends[i], ends[i + 1]]) };
            self.g.fronts[fi].cv_s = 0;
            self.g.fronts[fi].v = 0;
            let ds = self.plan_divs(&self.g.fronts[fi]);
            for d in ds {
                self.g.divs[d].cv = None;
            }
            self.front_upd(fi);
        }
    }
    // a new division of o in its own land behind the front that needs it most
    fn spawn_div(&mut self, o: u16) -> bool {
        let mut best: Option<(usize, f32)> = None;
        for fi in 0..self.g.fronts.len() {
            let f = &self.g.fronts[fi];
            if f.o != o || f.t.is_none() || f.line.is_empty() {
                continue;
            }
            let s = flen(&f.line).max(1.0) / (f.divs.len() as f32 + 1.0);
            if best.map(|b| s > b.1).unwrap_or(true) {
                best = Some((fi, s));
            }
        }
        let fi = match best {
            Some(b) => b.0,
            None => return false,
        };
        let l = self.g.fronts[fi].line.clone();
        let c = pl_len(&l, 3.0);
        let u = self.rand() as f32;
        let q = pl_at(&l, &c, u);
        let p = match self.back_post(q, 4.0).or_else(|| self.snap_mine(q[0], q[1], 30)) {
            Some(p) => p,
            None => return false,
        };
        let i = self.new_div_for(o, p[2] as u32, Some(p[0]), Some(p[1]), false);
        let id = self.g.divs[i].id;
        self.g.fronts[fi].divs.push(id);
        true
    }
    fn assign_free(&mut self, o: u16) {
        let infront: HashSet<u32> = self.g.fronts.iter().filter(|f| f.o == o).flat_map(|f| f.divs.iter().copied()).collect();
        // recovered divisions leave the rest list
        let ready: Vec<u32> = self.g.divs.iter().filter(|d| d.o == o && self.ai.rest.contains(&d.id) && d.org >= 0.8 && d.str_ >= 8000.0).map(|d| d.id).collect();
        for id in ready {
            self.ai.rest.remove(&id);
        }
        let total = self.g.divs.iter().filter(|d| d.o == o).count();
        // one division in eight stays in reserve behind the line (one in five for a nation on the defence: its
        // reserve is what counter-attacks and closes the breaches)
        let defending = self.wars_of(o).iter().any(|&t| !self.aggressor(o, t));
        let want_res = if total >= 8 { total / if defending { 5 } else { 8 } } else { 0 };
        let mut free: Vec<u32> = self.g.divs.iter().filter(|d| d.o == o && !infront.contains(&d.id) && d.path.is_empty() && !self.ai.rest.contains(&d.id)).map(|d| d.id).collect();
        let keep = want_res.min(free.len());
        let res: Vec<u32> = free.drain(..keep).collect();
        self.ai.res.insert(o, res);
        for id in free {
            let mut best: Option<(usize, f32)> = None;
            for fi in 0..self.g.fronts.len() {
                let f = &self.g.fronts[fi];
                if f.o != o || f.t.is_none() {
                    continue;
                }
                let s = flen(&f.line).max(1.0) / (f.divs.len() as f32 + 1.0);
                if best.map(|b| s > b.1).unwrap_or(true) {
                    best = Some((fi, s));
                }
            }
            if let Some((fi, _)) = best {
                self.g.fronts[fi].divs.push(id);
            }
        }
    }
    // the commander's own hand: orders to single divisions besides the fronts
    fn ai_manual(&mut self, o: u16, live: &[u16]) {
        // a) worn-out divisions are stopped, taken off their front and sent to the rear to recover
        let atk: HashSet<u32> = self.g.fronts.iter().filter(|f| f.o == o && f.exec).flat_map(|f| f.atk.iter().copied()).collect();
        let worn: Vec<usize> = (0..self.g.divs.len())
            .filter(|&i| {
                let d = &self.g.divs[i];
                d.o == o && d.org < 0.3 && d.str_ < 6000.0 && !atk.contains(&d.id) && !self.ai.rest.contains(&d.id)
            })
            .collect();
        for i in worn {
            let id = self.g.divs[i].id;
            for f in self.g.fronts.iter_mut() {
                if f.o == o {
                    f.divs.retain(|&x| x != id);
                    f.fol.retain(|&x| x != id);
                }
            }
            let (x, y) = (self.g.divs[i].x, self.g.divs[i].y);
            {
                let d = &mut self.g.divs[i];
                d.path.clear();
                d.cv = None;
                d.tk = None;
                d.ln = None;
                d.pf = 0;
                d.hold = true;
            }
            if let Some(p) = self.back_post([x, y], 6.0) {
                self.route_own = true;
                self.order_div(i, p[0], p[1], p[2] as u32, true);
                self.route_own = false;
                self.g.divs[i].hold = true;
            }
            self.ai.rest.insert(id);
            self.ai.st[5] += 1;
        }
        if live.is_empty() {
            return;
        }
        let res: Vec<u32> = self.ai.res.get(&o).cloned().unwrap_or_default();
        let mut idle: Vec<usize> = res.iter().filter_map(|&id| self.div_index(id)).filter(|&i| self.g.divs[i].path.is_empty() && self.g.divs[i].org > 0.6).collect();
        if idle.is_empty() {
            return;
        }
        // b0) losing ground: a defence line is drawn behind the front and manned by the reserve
        let has_line = self.g.fronts.iter().any(|f| f.o == o && f.t.is_none());
        if !has_line && !idle.is_empty() && self.held_frac(o) < 0.9 {
            if let Some(fi) = (0..self.g.fronts.len()).find(|&fi| self.g.fronts[fi].o == o && self.g.fronts[fi].t.is_some() && self.g.fronts[fi].line.len() >= 4) {
                let l = self.g.fronts[fi].line.clone();
                let mut back: Vec<[f32; 2]> = Vec::new();
                for q in l.iter().step_by((l.len() / 12).max(1)) {
                    if let Some(p) = self.back_post(*q, 10.0) {
                        if back.last().map(|b| (b[0] - p[0]).hypot(b[1] - p[1]) < 6.0).unwrap_or(true) {
                            back.push([p[0], p[1]]);
                        }
                    }
                }
                if back.len() >= 2 {
                    let n = (idle.len() / 2).max(1).min(idle.len());
                    let ds: Vec<usize> = idle.drain(..n).collect();
                    self.make_front_ds(ds, back, None, None);
                    self.ai.st[8] += 1;
                }
            }
        }
        // b) counter-attack: enemy divisions standing on our own land are hit by the nearest reserve
        let mut threats: Vec<[f32; 2]> = Vec::new();
        for d in &self.g.divs {
            if !live.contains(&d.o) {
                continue;
            }
            let k = self.cell_at(d.x, d.y);
            if self.w.reg[k] != 0 && self.g.owner[self.w.reg[k] as usize - 1] == o {
                threats.push([d.x, d.y]);
            }
        }
        for q in threats.into_iter().take(3) {
            if idle.is_empty() {
                break;
            }
            let (bi, _) = idle.iter().enumerate().fold((0, f32::MAX), |b, (j, &i)| {
                let d = wrap_d(self.g.divs[i].x, self.g.divs[i].y, q[0], q[1]);
                if d < b.1 {
                    (j, d)
                } else {
                    b
                }
            });
            let i = idle.remove(bi);
            let r = self.region_at(q[0], q[1]);
            if r >= 0 && self.order_div(i, q[0], q[1], r as u32, true) {
                self.ai.st[6] += 1;
            }
        }
        // c) exploitation: where the enemy has no divisions near our line, a reserve division drives deep
        for &t in live {
            if idle.is_empty() {
                break;
            }
            let fr: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == o && self.g.fronts[fi].t == Some(t)).collect();
            // on the defence the reserve looks harder for empty stretches to break through and cut off the attacker
            let (pr, nd) = if self.aggressor(o, t) { (0.5, 2) } else { (0.75, 3) };
            for fi in fr {
                if idle.is_empty() || self.rand() > pr {
                    break;
                }
                let u = 0.2 + 0.6 * self.rand() as f32;
                let q = match self.front_mid(fi, u) {
                    Some(q) => q,
                    None => continue,
                };
                if self.enemy_near(o, q, 10.0).1 > 0 {
                    continue;
                }
                let d = match self.into_dir(o, t, q) {
                    Some(d) => d,
                    None => continue,
                };
                let depth = 6.0 + 6.0 * self.rand() as f32;
                let tgt = [q[0] + d[0] * depth, q[1] + d[1] * depth];
                let k = self.cell_at(tgt[0], tgt[1]);
                if self.w.reg[k] == 0 || self.ctrl_of(k) != t {
                    continue;
                }
                // a breakthrough (spearhead): one or two reserve divisions along a curved route
                let side = (self.rand() as f32 - 0.5) * depth * 0.5;
                let c = [q[0] + d[0] * depth * 0.5 - d[1] * side, q[1] + d[1] * depth * 0.5 + d[0] * side];
                let path = bez(q, c, tgt, 8);
                let n = nd.min(idle.len());
                let mut ok = false;
                for _ in 0..n {
                    let i = idle.remove(0);
                    ok |= self.order_path(i, &path);
                }
                if ok {
                    self.ai.st[7] += 1;
                }
            }
        }
    }
    // the standing army a nation keeps in peacetime: about 0.05% of its people under arms (a big country a few
    // dozen divisions, a small one one or two), no more than a sixth of its earnings can pay for
    pub fn standing_army(&self, o: u16) -> usize {
        let by_pop = (self.pop_of(o) * 0.0005 / 10000.0) as usize;
        let by_money = (self.gross_daily(o) * 30.0 / 6.0 / crate::sim::DIV_UPKEEP) as usize;
        by_pop.min(by_money).clamp(1, 60)
    }
    // peace: fronts are disbanded; the divisions raised for the war beyond the standing army are sent home a few
    // at a time (the newest first: those formed for the war), back into the reserve; a nation below its standing
    // army raises one division at a time in peacetime (as the player can)
    fn ai_demob(&mut self, o: u16) {
        let fr: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == o).collect();
        for fi in fr.into_iter().rev() {
            self.drop_front_quiet(fi);
        }
        let want = self.standing_army(o);
        let mut mine: Vec<usize> = (0..self.g.divs.len()).filter(|&i| self.g.divs[i].o == o).collect();
        if mine.len() > want {
            // the newest (highest id) go first; those still marching home stay until they are back
            mine.sort_by_key(|&i| std::cmp::Reverse(self.g.divs[i].id));
            let idx: Vec<usize> = mine.iter().copied().filter(|&i| self.g.divs[i].ret.is_none()).take((mine.len() - want).min(3)).collect();
            if idx.is_empty() {
                return;
            }
            let back: f64 = idx.iter().map(|&i| self.g.divs[i].str_ as f64).sum();
            self.g.nat[o as usize].army += back;
            let n = idx.len() as u32;
            self.remove_divs(idx);
            if let Some(l) = self.ai.lost_n.get_mut(&o) {
                *l = l.saturating_sub(n);
            }
            return;
        }
        if mine.len() < want {
            let c = self.div_cost_of(o);
            let n = &self.g.nat[o as usize];
            // only from money in hand (no war credit) and with men in the reserve
            if n.money < c * 3.0 || n.army < 20000.0 {
                return;
            }
            // formed in one of its provinces (near the borders and the capital as much as anywhere)
            let t = self.terr(o).clone();
            if t.is_empty() {
                return;
            }
            // a province whose middle is really its land (not a lake, not a piece someone else holds); a nation
            // with no such land (a city state on a few cells) keeps no standing division
            for _ in 0..6 {
                let r = t[(self.rand() * t.len() as f64) as usize % t.len()];
                let lp = self.w.lp(r as usize);
                let k = self.cell_at(lp[0], lp[1]);
                if self.w.reg[k] != 0 && self.ctrl_of(k) == o && !self.is_buf(k) {
                    self.new_div_for(o, r, None, None, false);
                    break;
                }
            }
        }
    }
    // power of the enemy's divisions within r map units of a point
    fn enemy_near(&self, o: u16, q: [f32; 2], r: f32) -> (f32, usize) {
        let mut s = 0.0;
        let mut n = 0;
        for d in &self.g.divs {
            if d.o != o && self.at_war(o, d.o) && wrap_d(d.x, d.y, q[0], q[1]) < r {
                s += d.str_ * (0.35 + 0.65 * d.org) * self.g.nat[d.o as usize].tech as f32;
                n += 1;
            }
        }
        (s, n)
    }
    // direction from our land into t's land at a border point (unit vector, map units)
    fn into_dir(&self, me: u16, t: u16, q: [f32; 2]) -> Option<[f32; 2]> {
        let k0 = self.cell_at(q[0], q[1]);
        let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
        let (mut vx, mut vy) = (0f32, 0f32);
        let r = 10i64;
        for dj in (-r..=r).step_by(2) {
            for di in (-r..=r).step_by(2) {
                let j = cj + dj;
                if j < 0 || j >= GH as i64 || di * di + dj * dj > r * r || (di == 0 && dj == 0) {
                    continue;
                }
                let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                if self.w.reg[k] == 0 {
                    continue;
                }
                let c = self.ctrl_of(k);
                let w = if c == t { 1.0 } else if c == me { -1.0 } else { 0.0 };
                let l = ((di * di + dj * dj) as f32).sqrt();
                vx += w * di as f32 / l;
                vy += w * dj as f32 / l;
            }
        }
        let l = vx.hypot(vy);
        if l < 1.0 {
            // fall back to the heart of the enemy (its biggest region)
            let r = self.terr(t).iter().copied().max_by_key(|&r| self.w.rc[r as usize])?;
            let lp = self.w.lp(r as usize);
            let (dx, dy) = (lp[0] - q[0], lp[1] - q[1]);
            let l = dx.hypot(dy).max(1e-3);
            return Some([dx / l, dy / l]);
        }
        Some([vx / l, vy / l])
    }
    // the arrow is cut back until it ends on enemy land we are at war with
    fn clip_arrow(&self, me: u16, mut p: Vec<[f32; 2]>) -> Option<Vec<[f32; 2]>> {
        while p.len() >= 3 {
            let e = *p.last().unwrap();
            let k = self.cell_at(e[0], e[1]);
            if self.w.reg[k] != 0 {
                let c = self.ctrl_of(k);
                if c != me && self.at_war(me, c) && !self.is_buf(k) {
                    return Some(p);
                }
            }
            p.pop();
        }
        None
    }
    fn front_str(&self, fi: usize) -> (f32, usize) {
        let ds = self.plan_divs(&self.g.fronts[fi]);
        let s: f32 = ds.iter().map(|&d| self.g.divs[d].str_ * (0.35 + 0.65 * self.g.divs[d].org)).sum();
        (s * self.g.nat[self.g.fronts[fi].o as usize].tech as f32, ds.len())
    }
    fn front_mid(&self, fi: usize, t: f32) -> Option<[f32; 2]> {
        let l = &self.g.fronts[fi].line;
        if l.len() < 2 {
            return l.first().copied();
        }
        let c = pl_len(l, 3.0);
        Some(pl_at(l, &c, t))
    }
    // whether o started its war with t (the aggressor) or was attacked
    pub fn aggressor(&self, o: u16, t: u16) -> bool {
        let p = self.g.player;
        if t == p {
            return !self.g.war_me.contains(&o);
        }
        if o == p {
            return self.g.war_me.contains(&t);
        }
        if self.g.ai_war.iter().any(|w| w[0] == o && w[1] == t) {
            return true;
        }
        false
    }
    // strength of o's divisions on its fronts against t, and of t's whole field army
    fn war_balance(&self, o: u16, t: u16) -> (f32, f32, f32) {
        let ids: HashSet<u32> = self.g.fronts.iter().filter(|f| f.o == o && f.t == Some(t)).flat_map(|f| f.divs.iter().copied()).collect();
        let (mut ms, mut org, mut n) = (0f32, 0f32, 0f32);
        let mut es = 0f32;
        for d in &self.g.divs {
            let p = d.str_ * (0.35 + 0.65 * d.org) * self.g.nat[d.o as usize].tech as f32;
            if d.o == o && ids.contains(&d.id) {
                ms += p;
                org += d.org;
                n += 1.0;
            } else if d.o == t {
                es += p;
            }
        }
        (ms, es, if n > 0.0 { org / n } else { 1.0 })
    }
    // an enemy bulge into our land: the land of ours t holds is cut off at its base by one plan arrow drawn across
    // the neck, from flank to flank — the divisions advance to it and the bulge falls into a pocket
    fn cut_salient(&mut self, o: u16, t: u16, fr: &[usize]) -> Option<usize> {
        let [x0, y0, x1, y1] = self.nat_box(o)?;
        let (mut cx, mut cy, mut n) = (0f64, 0f64, 0usize);
        let mut pts: Vec<[f32; 2]> = Vec::new();
        let (cwm, chm) = (MW / GW as f32, crate::topo::MH / GH as f32);
        if (x1 - x0) * (y1 - y0) > 4_000_000 {
            return None;
        }
        for j in (y0..=y1).step_by(2) {
            for i in (x0..=x1).step_by(2) {
                let k = j * GW + i;
                let r = self.w.reg[k];
                if r != 0 && self.g.owner[r as usize - 1] == o && self.ctrl_of(k) == t {
                    let (x, y) = ((i as f32 + 0.5) * cwm, (j as f32 + 0.5) * chm);
                    cx += x as f64;
                    cy += y as f64;
                    n += 1;
                    pts.push([x, y]);
                }
            }
        }
        // only a real bulge (a few hundred cells), not a scrap of border land
        if n < 40 {
            return None;
        }
        let c = [(cx / n as f64) as f32, (cy / n as f64) as f32];
        // where the enemy's own land lies, seen from the bulge
        let (mut ex, mut ey, mut m) = (0f32, 0f32, 0f32);
        let rr = 40i64;
        let k0 = self.cell_at(c[0], c[1]);
        let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
        for dj in (-rr..=rr).step_by(3) {
            for di in (-rr..=rr).step_by(3) {
                let j = cj + dj;
                if j < 0 || j >= GH as i64 {
                    continue;
                }
                let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                let r = self.w.reg[k];
                if r != 0 && self.g.owner[r as usize - 1] == t && self.ctrl_of(k) == t {
                    ex += di as f32;
                    ey += dj as f32;
                    m += 1.0;
                }
            }
        }
        if m < 4.0 {
            return None;
        }
        let l = ex.hypot(ey).max(1e-3);
        let d = [ex / l, ey / l * (chm / cwm)];
        let dl = d[0].hypot(d[1]);
        let d = [d[0] / dl, d[1] / dl];
        let pp = [-d[1], d[0]];
        // extent of the bulge across the direction to the enemy, and how far it reaches toward him
        let (mut wmin, mut wmax, mut fmax) = (f32::MAX, f32::MIN, f32::MIN);
        for q in &pts {
            let (vx, vy) = (q[0] - c[0], q[1] - c[1]);
            let a = vx * pp[0] + vy * pp[1];
            wmin = wmin.min(a);
            wmax = wmax.max(a);
            fmax = fmax.max(vx * d[0] + vy * d[1]);
        }
        let w = wmax - wmin;
        if w < 2.0 {
            return None;
        }
        // the neck: across the bulge, near the old border (its far end toward the enemy)
        let neck = [c[0] + d[0] * fmax * 0.8, c[1] + d[1] * fmax * 0.8];
        let mid = (wmin + wmax) / 2.0;
        let a = [neck[0] + pp[0] * (wmin - w * 0.15) - d[0] * w * 0.25, neck[1] + pp[1] * (wmin - w * 0.15) - d[1] * w * 0.25];
        let b = [neck[0] + pp[0] * (wmax + w * 0.15) - d[0] * w * 0.25, neck[1] + pp[1] * (wmax + w * 0.15) - d[1] * w * 0.25];
        let m0 = [neck[0] + pp[0] * mid + d[0] * w * 0.2, neck[1] + pp[1] * mid + d[1] * w * 0.2];
        let arrow = bez(a, m0, b, 12);
        // the sector nearest the neck runs it, if it is free and strong enough against what stands in the bulge
        let mut best: Option<(usize, f32)> = None;
        for &fi in fr {
            let f = &self.g.fronts[fi];
            if f.exec || f.plan.is_some() || f.line.len() < 2 || self.ai.cool.get(&f.id).map(|&c| self.g.hour < c).unwrap_or(false) {
                continue;
            }
            let dd = f.line.iter().map(|q| wrap_d(q[0], q[1], neck[0], neck[1])).fold(f32::MAX, f32::min);
            if best.map(|b| dd < b.1).unwrap_or(true) {
                best = Some((fi, dd));
            }
        }
        let (fi, _) = best?;
        let (ms, mn) = self.front_str(fi);
        let (es, _) = self.enemy_near(o, c, w.max(6.0));
        if mn < 3 || ms < es * 0.9 {
            return None;
        }
        // a cut that cannot start (nothing of the enemy under the arrow) costs the sector nothing: it stays ready
        self.g.fronts[fi].plan = Some(arrow);
        self.g.fronts[fi].exec = false;
        self.g.fronts[fi].atk.clear();
        self.g.fronts[fi].fol.clear();
        self.ao = o;
        if !self.exec_front(fi) {
            self.g.fronts[fi].plan = None;
            return None;
        }
        let id = self.g.fronts[fi].id;
        let s: f32 = self.atk_divs(&self.g.fronts[fi]).iter().map(|&d| self.g.divs[d].str_).sum();
        self.ai.ops.insert(id, (self.g.hour, s));
        self.ai.st[0] += 1;
        self.ai.st[9] += 1;
        Some(fi)
    }
    fn plan_offensives(&mut self, o: u16, t: u16) {
        let h = self.g.hour;
        let fr: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == o && self.g.fronts[fi].t == Some(t)).collect();
        let a = self.aggr(o) as f32;
        let ready = |s: &Sim, fi: usize| -> bool {
            let f = &s.g.fronts[fi];
            !f.exec && f.plan.is_none() && f.line.len() >= 2 && s.ai.cool.get(&f.id).map(|&c| h >= c).unwrap_or(true)
        };
        // the posture in this war. The aggressor attacks — but stands and builds up when it is outnumbered or its
        // troops are worn out; the attacked side holds its line, builds up, counter-attacks where the attacker is
        // spent or overstretched, cuts off his bulges and breaks into empty stretches, and goes over to the
        // offensive itself only once it is clearly the stronger and has its land back
        let agg = self.aggressor(o, t);
        let (gms, ges, gorg) = self.war_balance(o, t);
        let gr = gms / ges.max(1.0);
        let held = self.held_frac(o);
        let attack = if agg { !(held < 0.8 && gr < 0.9) } else { gr >= 1.4 && held > 0.95 };
        let mut used: HashSet<usize> = HashSet::new();
        // a bulge of the enemy into our land is cut off at its neck (more readily on the defence)
        if held < 0.995 && self.rand() < if attack { 0.3 } else { 0.6 } {
            if let Some(fi) = self.cut_salient(o, t, &fr) {
                used.insert(fi);
            }
        }
        if attack && (gr < 0.6 || gorg < 0.35) && held > 0.9 {
            // operational pause: hold the line and bring up divisions before the next push
            return;
        }
        // superiority of each sector against the enemy divisions in front of it (and how worn they are); the
        // enemy divisions are binned on a 6-unit grid once, not scanned whole for every point of every line
        let egx = (MW / 6.0).ceil() as i32;
        let mut egrid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, d) in self.g.divs.iter().enumerate() {
            if d.o != o && self.at_war(o, d.o) {
                egrid.entry(((d.x.rem_euclid(MW) / 6.0) as i32, (d.y / 6.0) as i32)).or_default().push(i);
            }
        }
        let mut sup: Vec<(usize, f32, usize, f32)> = Vec::new();
        for &fi in &fr {
            if !ready(self, fi) {
                continue;
            }
            let (ms, mn) = self.front_str(fi);
            if mn < 2 {
                continue;
            }
            // a worn-out sector rests before it attacks (an attack with troops at a third of their
            // organisation breaks on the first line)
            let fd = self.plan_divs(&self.g.fronts[fi]);
            let forg = fd.iter().map(|&d| self.g.divs[d].org).sum::<f32>() / fd.len().max(1) as f32;
            if forg < 0.55 {
                continue;
            }
            let l = self.g.fronts[fi].line.clone();
            let mut es = 0.0;
            let mut eorg = 0.0;
            let mut seen: HashSet<u32> = HashSet::new();
            for q in l.iter().step_by(4) {
                let (ci, cj) = ((q[0].rem_euclid(MW) / 6.0) as i32, (q[1] / 6.0) as i32);
                for dj in -1..=1 {
                    for di in -1..=1 {
                        if let Some(v) = egrid.get(&((ci + di).rem_euclid(egx), cj + dj)) {
                            for &e in v {
                                let d = &self.g.divs[e];
                                if !seen.contains(&d.id) && wrap_d(d.x, d.y, q[0], q[1]) < 6.0 {
                                    seen.insert(d.id);
                                    es += d.str_ * (0.35 + 0.65 * d.org) * self.g.nat[d.o as usize].tech as f32;
                                    eorg += d.org;
                                }
                            }
                        }
                    }
                }
            }
            let ratio = ms / es.max(1.0);
            let eorg = if seen.is_empty() { 1.0 } else { eorg / seen.len() as f32 };
            sup.push((fi, ratio, seen.len(), eorg));
        }
        let need = 1.25 - 0.4 * a;
        // pincers: two neighbouring sectors both strong enough close in behind the enemy where they meet
        for w in 0..sup.len() {
            for v in w + 1..sup.len() {
                let (fa, ra, _, _) = sup[w];
                let (fb, rb, _, _) = sup[v];
                // on the defence a pincer needs a clear edge on both arms
                let nd = if attack { need } else { need + 0.3 };
                if used.contains(&fa) || used.contains(&fb) || ra < nd || rb < nd {
                    continue;
                }
                let (ea, eb) = match (self.g.fronts[fa].ends, self.g.fronts[fb].ends) {
                    (Some(x), Some(y)) => (x, y),
                    _ => continue,
                };
                // the shared corner of the two sectors
                let mut j = None;
                for p in ea {
                    for q in eb {
                        if wrap_d(p[0], p[1], q[0], q[1]) < 2.0 {
                            j = Some([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
                        }
                    }
                }
                let j = match j {
                    Some(j) => j,
                    None => continue,
                };
                let (_, en) = self.enemy_near(o, j, 14.0);
                if en < 2 || self.rand() > if attack { 0.75 } else { 0.4 } {
                    continue;
                }
                if self.pincer(o, t, fa, fb, j) {
                    used.insert(fa);
                    used.insert(fb);
                }
            }
        }
        // single thrusts at the weakest spot of a sector
        for &(fi, ratio, en, eorg) in &sup {
            if used.contains(&fi) {
                continue;
            }
            let go = if attack {
                ratio >= need || (en == 0 && ratio > 0.0)
            } else {
                // counter-attack: only a clear edge, an attacker that has spent itself in front of us, or an
                // empty stretch to break into
                ratio >= need + 0.6 || (eorg < 0.45 && ratio >= 1.0) || (en == 0 && ratio > 0.0)
            };
            let pr = if attack { 0.65 + 0.35 * a } else { 0.6 };
            if !go || self.rand() as f32 > pr {
                continue;
            }
            if self.thrust(o, t, fi) {
                used.insert(fi);
            }
        }
        // the main blow: stronger overall but with no sector strong enough on its own, the aggressor still
        // strikes on its best sector (the offensive draws more divisions in as it goes)
        if attack && used.is_empty() && gr >= 1.0 && self.rand() < 0.8 {
            if let Some(&(fi, _, _, _)) = sup.iter().filter(|x| x.1 >= 0.6).max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()) {
                self.thrust(o, t, fi);
            }
        }
    }
    fn start_op(&mut self, fi: usize, plan: Vec<[f32; 2]>) -> bool {
        self.op_reset(fi);
        self.g.fronts[fi].plan = Some(plan);
        if !self.exec_front(fi) {
            self.g.fronts[fi].plan = None;
            let id = self.g.fronts[fi].id;
            self.ai.cool.insert(id, self.g.hour + 24);
            self.ai.os[OP_NOSTART] += 1;
            return false;
        }
        self.commit_reserve(fi);
        let id = self.g.fronts[fi].id;
        let s: f32 = self.atk_divs(&self.g.fronts[fi]).iter().map(|&d| self.g.divs[d].str_).sum();
        self.ai.ops.insert(id, (self.g.hour, s));
        self.ai.st[0] += 1;
        true
    }
    // the reserve backs the blow: up to two rested reserve divisions standing near where the arrow starts join
    // the strike group (the reserve is what turns a local push into a breakthrough)
    fn commit_reserve(&mut self, fi: usize) {
        let o = self.g.fronts[fi].o;
        let p0 = match self.g.fronts[fi].plan.as_ref().and_then(|p| p.first().copied()) {
            Some(p) => p,
            None => return,
        };
        let res: Vec<u32> = self.ai.res.get(&o).cloned().unwrap_or_default();
        let mut cand: Vec<(f32, u32)> = res
            .iter()
            .filter_map(|&id| self.div_index(id))
            .filter(|&i| {
                let d = &self.g.divs[i];
                d.path.is_empty() && d.org > 0.7 && !d.enc && !self.ai.rest.contains(&d.id)
            })
            .map(|i| (wrap_d(self.g.divs[i].x, self.g.divs[i].y, p0[0], p0[1]), self.g.divs[i].id))
            .filter(|c| c.0 < 15.0)
            .collect();
        if cand.is_empty() {
            return;
        }
        cand.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        // a nation on the defence keeps most of its reserve for counter-attacks
        let n = if self.wars_of(o).iter().any(|&t| !self.aggressor(o, t)) { 1 } else { 2 };
        let add: Vec<u32> = cand.iter().take(n).map(|c| c.1).collect();
        if let Some(r) = self.ai.res.get_mut(&o) {
            r.retain(|id| !add.contains(id));
        }
        for &id in &add {
            if let Some(i) = self.div_index(id) {
                let d = &mut self.g.divs[i];
                d.cv = None;
                d.tk = None;
                d.ln = None;
                d.pf = 0;
            }
        }
        let f = &mut self.g.fronts[fi];
        f.divs.extend_from_slice(&add);
        f.atk.extend_from_slice(&add);
        f.op_n = f.atk.len();
        if let Some(a) = self.parea.get_mut(&f.id) {
            a.nd = 0;
            a.tot_n = 0;
        }
    }
    fn thrust(&mut self, o: u16, t: u16, fi: usize) -> bool {
        let len = flen(&self.g.fronts[fi].line);
        // where to strike: of a few points along the sector, the one where our divisions outweigh the enemy's
        // the most (a weak spot in his line that we actually stand in front of, not a gap far from our troops)
        let mine: Vec<(f32, f32, f32)> = self
            .plan_divs(&self.g.fronts[fi])
            .iter()
            .map(|&d| {
                let dv = &self.g.divs[d];
                (dv.x, dv.y, dv.str_ * (0.35 + 0.65 * dv.org))
            })
            .collect();
        let mut best: Option<([f32; 2], f32)> = None;
        for i in 0..5 {
            let u = 0.15 + 0.7 * i as f32 / 4.0;
            if let Some(q) = self.front_mid(fi, u) {
                let (es, _) = self.enemy_near(o, q, 5.0);
                let ms: f32 = mine.iter().filter(|m| wrap_d(m.0, m.1, q[0], q[1]) < 7.0).map(|m| m.2).sum();
                let r = (ms + 2000.0) / (es + 2000.0) * (0.85 + 0.3 * self.rand() as f32);
                if best.map(|b| r > b.1).unwrap_or(true) {
                    best = Some((q, r));
                }
            }
        }
        let q = match best {
            Some(b) => b.0,
            None => return false,
        };
        let d = match self.into_dir(o, t, q) {
            Some(d) => d,
            None => return false,
        };
        // the blow leans toward the enemy's heartland (its biggest region): attacks go somewhere that matters,
        // not just straight away from the border wherever it bends
        let d = match self.terr(t).iter().copied().max_by_key(|&r| self.w.rc[r as usize]) {
            Some(r) => {
                let lp = self.w.lp(r as usize);
                let mut hx = lp[0] - q[0];
                if hx > MW / 2.0 {
                    hx -= MW;
                } else if hx < -MW / 2.0 {
                    hx += MW;
                }
                let (hy, hl) = (lp[1] - q[1], hx.hypot(lp[1] - q[1]).max(1e-3));
                let (hx, hy) = (hx / hl, hy / hl);
                if hx * d[0] + hy * d[1] > 0.0 {
                    let (bx, by) = (d[0] * 0.7 + hx * 0.3, d[1] * 0.7 + hy * 0.3);
                    let bl = bx.hypot(by).max(1e-3);
                    [bx / bl, by / bl]
                } else {
                    d
                }
            }
            None => d,
        };
        let depth = (len * 0.45).clamp(6.0, 22.0) * (0.8 + 0.4 * self.rand() as f32);
        let side = (self.rand() as f32 - 0.5) * 0.7 * depth;
        let a = [q[0] - d[0] * 0.4, q[1] - d[1] * 0.4];
        let b = [q[0] + d[0] * depth + -d[1] * side * 0.4, q[1] + d[1] * depth + d[0] * side * 0.4];
        let c = [q[0] + d[0] * depth * 0.5 + -d[1] * side, q[1] + d[1] * depth * 0.5 + d[0] * side];
        let p = match self.clip_arrow(o, bez(a, c, b, 10)) {
            Some(p) => p,
            None => return false,
        };
        self.start_op(fi, p)
    }
    fn pincer(&mut self, o: u16, t: u16, fa: usize, fb: usize, j: [f32; 2]) -> bool {
        let d = match self.into_dir(o, t, j) {
            Some(d) => d,
            None => return false,
        };
        let (ca, cb) = match (self.front_mid(fa, 0.5), self.front_mid(fb, 0.5)) {
            (Some(a), Some(b)) => (a, b),
            _ => return false,
        };
        let w = wrap_d(ca[0], ca[1], cb[0], cb[1]);
        let depth = (w * 0.45).clamp(5.0, 20.0);
        let tgt = [j[0] + d[0] * depth, j[1] + d[1] * depth];
        let arm = |s: [f32; 2]| -> Vec<[f32; 2]> {
            let m = [(s[0] + tgt[0]) / 2.0 + d[0] * depth * 0.35, (s[1] + tgt[1]) / 2.0 + d[1] * depth * 0.35];
            bez(s, m, tgt, 10)
        };
        let (pa, pb) = match (self.clip_arrow(o, arm(ca)), self.clip_arrow(o, arm(cb))) {
            (Some(a), Some(b)) => (a, b),
            _ => return false,
        };
        // both arms or none: one arm alone is no pincer, only a thrust that the other side can meet in full
        if !self.start_op(fa, pa) {
            return false;
        }
        if !self.start_op(fb, pb) {
            let id = self.g.fronts[fa].id;
            self.abort_op(fa, OP_PINCER_RB);
            self.ai.ops.remove(&id);
            self.ai.st[0] -= 1;
            return false;
        }
        self.ai.st[1] += 1;
        true
    }
    // offensives that bleed out or stall are called off (the attack group goes back to holding the line):
    // judged by what the attack achieves (ground taken), not only by the clock
    fn watch_ops(&mut self, o: u16) {
        let h = self.g.hour;
        for fi in (0..self.g.fronts.len()).rev() {
            let f = &self.g.fronts[fi];
            if f.o != o {
                continue;
            }
            let id = f.id;
            if !f.exec {
                if self.ai.ops.remove(&id).is_some() {
                    // the offensive is over: the troops rest a day before the next one
                    self.ai.cool.insert(id, h + 24);
                }
                continue;
            }
            let (h0, s0) = match self.ai.ops.get(&id) {
                Some(&x) => x,
                None => {
                    let s: f32 = self.atk_divs(f).iter().map(|&d| self.g.divs[d].str_).sum();
                    self.ai.ops.insert(id, (h, s));
                    continue;
                }
            };
            let ad = self.atk_divs(f);
            let s: f32 = ad.iter().map(|&d| self.g.divs[d].str_).sum();
            let org = if ad.is_empty() { 0.0 } else { ad.iter().map(|&d| self.g.divs[d].org).sum::<f32>() / ad.len() as f32 };
            // the strength it started with grows with the divisions sent in later: those are not losses
            let s0 = s0.max(1.0);
            let why = if ad.is_empty() {
                Some(OP_NO_ATK)
            } else if s < s0 * 0.55 {
                Some(OP_BLED)
            } else if org < 0.3 && h - h0 > 36 {
                Some(OP_BROKEN)
            } else if h - f.op_best_h > OP_STALL_H && h - h0 > OP_STALL_H {
                Some(OP_STALLED)
            } else if h - h0 > 24 * 28 {
                Some(OP_LONG)
            } else {
                None
            };
            if let Some(why) = why {
                self.abort_op(fi, why);
                self.ai.st[2] += 1;
                self.ai.ops.remove(&id);
                // a beaten attack rests longer than one that simply ran out of steam
                let rest = match why {
                    OP_BLED | OP_BROKEN => 3,
                    OP_STALLED => 2,
                    _ => 1,
                };
                self.ai.cool.insert(id, h + 24 * rest);
            }
        }
    }

    // ================= war declarations =================
    fn ai_diplomacy(&mut self) {
        let p = self.g.player;
        let day = self.g.day;
        self.g.truce.retain(|t| t[2] > day);
        // troops massed: the war begins (if the attacker is still strong enough)
        let due: Vec<[i64; 3]> = self.g.prep.iter().filter(|x| x[2] <= day).cloned().collect();
        self.g.prep.retain(|x| x[2] > day);
        for pr in due {
            let (o, n) = (pr[0] as u16, pr[1] as u16);
            if self.terr(o).is_empty() || self.terr(n).is_empty() || self.at_war(o, n) {
                continue;
            }
            let need = if n == p { WAR_RATIO_PLAYER } else { WAR_RATIO } * 0.8;
            if self.bloc_mil(o) >= self.defended_mil(n) * need && self.wars_of(o).is_empty() {
                self.declare_ai_war(o, n);
            } else if n == p {
                let s = format!("{} отводит войска от границы.", self.nm(o));
                self.add_log(s);
            }
        }
        if day < 30 {
            return;
        }
        let ns = self.nations();
        let live = self.g.ai_war.len() + self.g.war.iter().filter(|x| !self.g.war_me.contains(x)).count();
        let maxw = 3 + ns.len() / 70;
        if live + self.g.prep.len() >= maxw {
            return;
        }
        for _ in 0..4 {
            if ns.is_empty() {
                break;
            }
            let o = ns[((self.rand() * ns.len() as f64) as usize).min(ns.len() - 1)];
            if o == p || self.g.pup.contains_key(&o) || !self.wars_of(o).is_empty() || self.g.prep.iter().any(|x| x[0] == o as i64 || x[1] == o as i64) {
                continue;
            }
            let a = self.aggr(o);
            let n = &self.g.nat[o as usize];
            if n.stab < 35.0 || n.money <= 0.0 || self.rand() > 0.01 + 0.035 * a {
                continue;
            }
            let mo = self.bloc_mil(o);
            let mut best: Option<(u16, f64)> = None;
            for t in self.neighbours(o) {
                if self.truce(o, t) || self.g.pup.contains_key(&t) || self.is_pup_of(o, t) || self.terr(t).is_empty() {
                    continue;
                }
                // partners in a union do not attack each other (an attack would cost the military union)
                if self.same_union(o, t, crate::unions::MIL) || self.same_union(o, t, crate::unions::ECON) {
                    continue;
                }
                // microstates and tiny enclaves are left alone
                let cells: u64 = self.terr(t).iter().map(|&r| self.w.rc[r as usize] as u64).sum();
                if cells < 25 {
                    continue;
                }
                if self.g.pup.values().any(|&ov| ov == o) && self.is_pup_of(t, o) {
                    continue;
                }
                if t == p {
                    // the player: only a much stronger, hostile neighbour, not in the first months, not piling on
                    let rel = self.g.rel.get(&o).copied().unwrap_or(0.0);
                    if day < 120 || self.g.war.len() >= 2 || (rel > -25.0 && a < 0.7) || self.g.allies.contains(&o) {
                        continue;
                    }
                }
                // nuclear deterrence: no one without the bomb attacks a state that has it; between two nuclear
                // states a war is rare (research.rs)
                let deter = if self.has_bomb(t) { if self.has_bomb(o) { 0.25 } else { 0.0 } } else { 1.0 };
                if deter == 0.0 {
                    continue;
                }
                let mt = self.defended_mil(t);
                let need = if t == p { WAR_RATIO_PLAYER } else { WAR_RATIO };
                // never against someone stronger; only with a clear edge
                if mt <= 0.0 || mo < mt * need {
                    continue;
                }
                // a nation already fighting someone else is a tempting but not a sure target
                let busy = if self.wars_of(t).is_empty() { 1.0 } else { 1.3 };
                let rel = if t == p { self.g.rel.get(&o).copied().unwrap_or(0.0) } else { 0.0 };
                let sc = (mo / mt).min(4.0) * busy * (1.0 + (-rel).max(0.0) / 100.0) * (0.6 + self.rand()) * deter;
                if deter < 1.0 && self.rand() > deter {
                    continue;
                }
                if best.map(|b| sc > b.1).unwrap_or(true) {
                    best = Some((t, sc));
                }
            }
            if let Some((t, _)) = best {
                let d = day + 8 + (self.rand() * 10.0) as i64;
                self.g.prep.push([o as i64, t as i64, d]);
                if t == p {
                    let s = format!("Разведка: {} стягивает войска к нашей границе!", self.nm(o));
                    self.add_log(s.clone());
                    self.toast(s);
                } else {
                    let s = format!("{} стягивает войска к границе: {}.", self.nm(o), self.nm(t));
                    self.add_log(s);
                }
                break;
            }
        }
    }
    // a war declared by a computer nation: the victim's military allies come to its aid (unions.rs)
    pub fn declare_ai_war(&mut self, o: u16, n: u16) {
        self.declare_war_raw(o, n);
        self.call_allies(o, n);
        self.pup_follow_war(o, n);
    }
    pub fn declare_war_raw(&mut self, o: u16, n: u16) {
        let p = self.g.player;
        self.note_aggression(o, n);
        // demilitarised zones between them stop existing
        let mut broke = false;
        for i in self.zone_cells(|zz| zz.k == 'b' && ((zz.o == o && (zz.m == n as i64 || zz.m < 0)) || (zz.o == n && (zz.m == o as i64 || zz.m < 0)))) {
            self.set_cell(i, 0);
            broke = true;
        }
        if broke {
            self.zone_full = true;
        }
        if n == p {
            if !self.g.war.contains(&o) {
                self.g.war.push(o);
            }
            self.g.wl.entry(o).or_insert(o);
            self.g.war_t.insert(o, self.g.day);
            self.g.rel.insert(o, -100.0);
            self.g.allies.retain(|&a| a != o);
            let s = format!("{} объявляет вам войну!", self.nm(o));
            self.add_log(s.clone());
            self.toast(s);
        } else {
            self.g.ai_war.push([o, n]);
            self.g.aw_t.insert(pk(o, n), self.g.day);
            let s = format!("{} объявляет войну: {}.", self.nm(o), self.nm(n));
            self.add_log(s.clone());
            self.toast(s);
        }
        self.own_ver += 1;
        self.dirty_ui = true;
    }

    // ================= peace =================
    fn ai_peace(&mut self) {
        let p = self.g.player;
        let day = self.g.day;
        let wars = self.g.ai_war.clone();
        for w in wars {
            let (a, b) = (w[0], w[1]);
            if !self.g.ai_war.contains(&w) || self.terr(a).is_empty() || self.terr(b).is_empty() {
                continue;
            }
            if self.held_frac(b) < CAPIT_SHARE {
                self.sign_peace(a, b, true);
                continue;
            }
            if self.held_frac(a) < CAPIT_SHARE {
                self.sign_peace(b, a, true);
                continue;
            }
            // a puppet fighting for its overlord makes no peace of its own (it ends with the overlord's war)
            if self.pup_bound(a, b) || self.pup_bound(b, a) {
                continue;
            }
            let key = pk(a, b);
            let start = *self.g.aw_t.entry(key).or_insert(day);
            let dur = day - start;
            let sc = self.occ_share(a, b) - self.occ_share(b, a);
            let e = self.ai.ws.entry(key).or_insert((sc, day));
            if (sc - e.0).abs() > 0.02 {
                *e = (sc, day);
            }
            let stall = day - e.1;
            if dur < 40 {
                continue;
            }
            let (win, los) = if sc >= 0.0 { (a, b) } else { (b, a) };
            let m = sc.abs();
            let goal = 0.18 + 0.25 * self.aggr(win);
            let exhausted = self.mil(los) < self.mil(win) * 0.25 && m > 0.04;
            // a state fighting for land it counts as its own goes on until it holds at least half of it
            // (then it takes it all back), unless the war has long stalled
            let reclaim = self.claimant(los).map(|c| c.0 == win).unwrap_or(false);
            if reclaim && m < 0.5 && !exhausted && !(stall > 120 && dur > 180) {
                continue;
            }
            if (m >= goal && self.rand() < 0.25) || exhausted || (stall > 75 && dur > 120 && self.rand() < 0.3) || (reclaim && m >= 0.5) {
                self.sign_peace(win, los, false);
            }
        }
        // wars with the player: the player capitulates, or a beaten enemy asks for peace
        for x in self.g.war.clone() {
            if self.terr(x).is_empty() {
                continue;
            }
            // a conference already open (ours, or another enemy's terms): one at a time
            if self.pc.is_some() {
                break;
            }
            if self.held_frac(p) < CAPIT_SHARE {
                // the player has lost: the terms are shown, but cannot be refused
                self.offer_peace(x, true);
                break;
            }
            // an enemy that is clearly winning names its terms (the player may refuse while the war is not lost)
            if !self.g.capit.contains(&x) {
                let sc = self.occ_share(x, p) - self.occ_share(p, x);
                let dur = day - self.g.war_t.get(&x).copied().unwrap_or(day);
                let rest = self.ai.refused.get(&x).map(|&d| day - d < 30).unwrap_or(false);
                if dur >= 30 && !rest && sc > 0.04 && ((sc >= 0.12 + 0.2 * self.aggr(x) && self.rand() < 0.3) || self.mil(p) < self.mil(x) * 0.25) {
                    self.offer_peace(x, false);
                    break;
                }
            }
            let lost = self.occ_share(p, x);
            if lost > 0.25 && self.mil(x) < self.mil(p) * 0.7 && !self.ai.asked.contains(&x) && !self.g.capit.contains(&x) {
                self.ai.asked.insert(x);
                let s = format!("{} просит мира — откройте мирную конференцию.", self.nm(x));
                self.add_log(s.clone());
                self.toast(s);
            }
        }
    }
    // whether x accepts the player's terms (share of its land demanded, puppet, reparation step 0..10)
    pub fn ai_accepts(&self, x: u16, demand_cells: usize, puppet: bool, rep_step: i64) -> bool {
        if self.g.capit.contains(&x) {
            return true;
        }
        let p = self.g.player;
        let tot: u64 = self.terr(x).iter().map(|&r| self.w.rc[r as usize] as u64).sum::<u64>().max(1);
        let score = self.occ_share(p, x) - self.occ_share(x, p) + 0.15 * ((self.mil(p) - self.mil(x)) / (self.mil(p) + self.mil(x)).max(1.0));
        let demand = demand_cells as f64 / tot as f64 + if puppet { 0.25 } else { 0.0 } + rep_step as f64 * 0.015;
        demand <= score.max(0.0) + 0.03 || (demand == 0.0 && score > -0.05)
    }
    // treaty dictated by the winner `w` to the loser `l` (computer nations, or the player beaten by one)
    // the state that counts x's land as its own, and where it goes back to (for the news)
    pub fn claimant(&self, x: u16) -> Option<(u16, &'static str)> {
        if let Some(p) = self.w.nations[x as usize].par {
            return Some((p as u16, ""));
        }
        let nd = &self.w.nations[x as usize];
        for &(who, st, to) in CLAIMS {
            if (!nd.iso.is_empty() && nd.iso == who) || nd.n == who {
                return self.w.nations.iter().position(|n| n.iso == st).map(|i| (i as u16, to));
            }
        }
        None
    }
    // a ready-made war aim of w against l: its name and the provinces of it l still owns
    fn war_aim(&self, w: u16, l: u16) -> Option<(&'static str, Vec<u32>)> {
        let (wi, li) = (&self.w.nations[w as usize].iso, &self.w.nations[l as usize].iso);
        for &(a, b, name, regs) in AIMS {
            if a == wi && b == li {
                let v: Vec<u32> = self.terr(l).iter().copied().filter(|&r| regs.contains(&self.w.regions[r as usize].name.as_str())).collect();
                if !v.is_empty() {
                    return Some((name, v));
                }
            }
        }
        None
    }
    pub fn sign_peace(&mut self, w: u16, l: u16, total: bool) {
        let pl = self.peace_plan(w, l, total, false);
        self.apply_peace(w, l, total, pl);
    }
    // what the winner takes: whole provinces, parts of provinces (their cells), and with `preset` the chance
    // draws of the other terms made now, so the treaty shown to the player is exactly the one signed
    pub fn peace_plan(&mut self, w: u16, l: u16, total: bool, preset: bool) -> PeacePlan {
        // occupied cells of w in each region of l
        let mut per: HashMap<u32, Vec<u32>> = HashMap::new();
        for i in self.zone_cells(|zz| zz.k == 'o' && zz.o == w && self.g.owner[zz.r as usize] == l) {
            let zr = self.g.zones[self.ctl[i] as usize - 1].r;
            per.entry(zr).or_default().push(i as u32);
        }
        for (&r, &o) in &self.g.socc {
            if o == w && self.g.owner[r as usize] == l {
                per.entry(r).or_default();
            }
        }
        // whole provinces where most of the land is held (the border then follows the province), the front
        // line itself inside big provinces held in part, nothing where only a raid passed
        let mut whole: HashSet<u32> = HashSet::new();
        let mut part: HashSet<u32> = HashSet::new();
        for (&r, cells) in &per {
            let rc = self.w.rc[r as usize].max(1) as f64;
            let sh = if self.g.socc.get(&r) == Some(&w) { 1.0 } else { cells.len() as f64 / rc };
            // only what is held: a whole province only when all of it is occupied, otherwise exactly the occupied part
            // (a raid's thin trail through a province is no conquest: tiny parts are left out, so the border
            // does not come out in scraps)
            if sh >= 1.0 {
                whole.insert(r);
            } else if cells.len() as f64 >= (rc * 0.04).max(15.0) {
                part.insert(r);
            }
        }
        // only land connected to the winner's own: no islands of conquest deep in the enemy
        let mut keep: HashSet<u32> = HashSet::new();
        let mut q: Vec<u32> = Vec::new();
        for &r in whole.iter().chain(part.iter()) {
            if self.w.nb[r as usize].iter().any(|&n| self.g.owner[n as usize] == w) {
                keep.insert(r);
                q.push(r);
            }
        }
        while let Some(r) = q.pop() {
            for &n in &self.w.nb[r as usize] {
                if (whole.contains(&n) || part.contains(&n)) && keep.insert(n) {
                    q.push(n);
                }
            }
        }
        whole.retain(|r| keep.contains(r));
        part.retain(|r| keep.contains(r) && !whole.contains(r));
        // the loser is beaten almost entirely: the winner decides how much it keeps. Sometimes all of it (then
        // no buffer zone: there is nobody left to keep out), more often it gives the heartland back — the
        // provinces farthest from its own border, a third to two thirds of the country
        let cells_of = |s: &Sim, r: u32| s.w.rc[r as usize] as u64;
        let l_tot: u64 = self.terr(l).iter().map(|&r| cells_of(self, r)).sum::<u64>().max(1);
        let taken: u64 = whole.iter().map(|&r| cells_of(self, r)).sum::<u64>() + part.iter().map(|r| per.get(r).map(|c| c.len() as u64).unwrap_or(0)).sum::<u64>();
        if total && taken as f64 >= l_tot as f64 * 0.85 && self.rand() >= 0.3 + 0.4 * self.aggr(w) {
            let share = 0.35 + 0.3 * self.rand();
            // depth of each of the loser's provinces from the winner's own land (province graph)
            let mut depth: HashMap<u32, u32> = HashMap::new();
            let mut q: std::collections::VecDeque<u32> = std::collections::VecDeque::new();
            for &r in self.terr(l) {
                if self.w.nb[r as usize].iter().any(|&n| self.g.owner[n as usize] == w) {
                    depth.insert(r, 0);
                    q.push_back(r);
                }
            }
            while let Some(r) = q.pop_front() {
                let d = depth[&r];
                for &n in &self.w.nb[r as usize] {
                    if self.g.owner[n as usize] == l && !depth.contains_key(&n) {
                        depth.insert(n, d + 1);
                        q.push_back(n);
                    }
                }
            }
            let mut regs: Vec<u32> = self.terr(l).clone();
            regs.sort_by_key(|r| std::cmp::Reverse(depth.get(r).copied().unwrap_or(u32::MAX)));
            let mut back = 0u64;
            for r in regs {
                if back as f64 >= l_tot as f64 * share {
                    break;
                }
                back += cells_of(self, r);
                whole.remove(&r);
                part.remove(&r);
            }
        }
        let mut label: Option<String> = None;
        // a state that wins against land it counts as its own (rebels, a breakaway republic) takes all of it back
        if let Some((c, to)) = self.claimant(l) {
            if c == w {
                whole = self.terr(l).iter().copied().collect();
                part.clear();
                label = Some(if to.is_empty() { format!("{} возвращает всю свою территорию", self.nm(w)) } else { format!("{} присоединена {}", self.nm(l), to) });
            }
        }
        // a ready-made war aim mostly in hand: all of it is taken
        if label.is_none() {
            if let Some((name, regs)) = self.war_aim(w, l) {
                let tot: u64 = regs.iter().map(|&r| cells_of(self, r)).sum::<u64>().max(1);
                let held: u64 = regs.iter().map(|r| if whole.contains(r) { cells_of(self, *r) } else { per.get(r).map(|c| c.len() as u64).unwrap_or(0) }).sum();
                if held * 2 >= tot {
                    for &r in &regs {
                        whole.insert(r);
                        part.remove(&r);
                    }
                    label = Some(format!("{} получает {}", self.nm(w), name));
                }
            }
        }
        let mut whole_v: Vec<u32> = whole.iter().copied().collect();
        whole_v.sort();
        let mut part_v: Vec<u32> = part.iter().copied().collect();
        part_v.sort();
        let part_c: Vec<Vec<u32>> = part_v.iter().map(|r| per.get(r).cloned().unwrap_or_default()).collect();
        let (mut r_buf, mut r_rep, mut rep_m) = (None, None, None);
        if preset {
            r_buf = Some(self.rand());
            r_rep = Some(self.rand());
            rep_m = Some((self.rep_cap(l) * if total { 0.6 } else { 0.3 }).min(self.gross_daily(w) * 30.0 * 0.25));
        }
        PeacePlan { whole: whole_v, part: part_v, part_c, r_buf, r_rep, rep_m, label }
    }
    // the plan's terms in words, for the player who is offered them (land, buffer zone, reparations)
    pub fn plan_terms(&self, w: u16, l: u16, total: bool, pl: &PeacePlan) -> Vec<String> {
        let mut t: Vec<String> = Vec::new();
        let gone = self.terr(l).iter().all(|r| pl.whole.contains(r));
        if gone {
            t.push(format!("{} присоединяет всю вашу страну", self.nm(w)));
            return t;
        }
        let nm = |r: u32| if self.rn[r as usize].is_empty() { "регион".to_string() } else { self.rn[r as usize].clone() };
        for &r in &pl.whole {
            t.push(format!("Отходит {}: {}", self.nm(w), nm(r)));
        }
        for &r in &pl.part {
            t.push(format!("Часть региона {} по линии фронта", nm(r)));
        }
        if pl.r_buf.map(|v| v < if total { 0.25 } else { 0.4 }).unwrap_or(false) {
            t.push("Демилитаризованная зона на вашей стороне новой границы".into());
        }
        if let Some(m) = pl.rep_m {
            let n = if total { 18 } else { 10 };
            if m >= 1.0 && (total || (pl.whole.len() + pl.part.len() > 0 && pl.r_rep.unwrap_or(1.0) < 0.5)) {
                t.push(format!("Репарации {}/мес на {} (всего {})", crate::peace::money_ru(m), crate::peace::term_ru(n), crate::peace::money_ru(m * n as f64)));
            }
        }
        if t.is_empty() {
            t.push("Белый мир: всё возвращается как было до войны".into());
        }
        t
    }
    pub fn apply_peace(&mut self, w: u16, l: u16, total: bool, pl: PeacePlan) {
        let p = self.g.player;
        let ao0 = self.ao;
        let whole_v = pl.whole.clone();
        let part_v = pl.part.clone();
        for &r in &whole_v {
            self.g.owner[r as usize] = w;
            self.occ_clear_region(r);
        }
        self.ao = w;
        for (k, &r) in part_v.iter().enumerate() {
            let cells = pl.part_c[k].clone();
            self.annex_part(w, r, &cells);
        }
        // the rest of the occupation between the two ends: each side's land goes back to it
        for i in self.zone_cells(|zz| {
            let own = self.g.owner[zz.r as usize];
            zz.k == 'o' && ((zz.o == w && own == l) || (zz.o == l && own == w))
        }) {
            self.set_cell(i, 0);
        }
        let sl: Vec<u32> = self.g.socc.iter().filter(|(&r, &o)| (o == w && self.g.owner[r as usize] == l) || (o == l && self.g.owner[r as usize] == w)).map(|(&r, _)| r).collect();
        for r in sl {
            if self.g.socc.get(&r) == Some(&w) && self.sliver_surrounded(w, r) {
                self.g.owner[r as usize] = w;
                self.occ_clear_region(r);
            }
            self.g.socc.remove(&r);
        }
        // small specks of the loser left closed in by the winner's land go to the winner too (no holes)
        self.ao = w;
        // territories first (the specks are found by the nations' new boxes)
        self.recalc();
        self.absorb_specks(w, l);
        self.recalc();
        let gone = self.terr(l).is_empty();
        let mut extra: Vec<String> = Vec::new();
        // a demilitarised strip on the loser's side of the new border (more likely after a stalemate)
        if !gone && (self.ai.force_buf || pl.r_buf.unwrap_or_else(|| self.rand()) < if total { 0.25 } else { 0.4 }) {
            if self.buffer_strip(w, l) > 0 {
                self.ai.pt[3] += 1;
                extra.push("демилитаризованная зона".into());
            }
        }
        let big_win = whole_v.len() + part_v.len() >= 3;
        if !gone && (total || big_win) && l != p && !self.g.pup.contains_key(&w) && !self.g.pup.contains_key(&l) && self.rand() < if total { 0.6 } else { 0.3 } {
            self.g.pup.insert(l, w);
            self.end_ai_wars_where(|x| (x[0] == l || x[1] == l) && !x.contains(&w));
            if w == p && !self.g.allies.contains(&l) {
                self.g.allies.push(l);
            }
            extra.push(format!("{} — марионетка", self.nm(l)));
            self.ai.pt[4] += 1;
        }
        if !gone {
            // what the loser can pay, never more than a fair part of what the winner earns itself
            let m = pl.rep_m.unwrap_or_else(|| (self.rep_cap(l) * if total { 0.6 } else { 0.3 }).min(self.gross_daily(w) * 30.0 * 0.25));
            if m >= 1.0 && (total || (part_v.len() + whole_v.len() > 0 && pl.r_rep.unwrap_or_else(|| self.rand()) < 0.5)) {
                let n = if total { 18 } else { 10 };
                self.g.reps.push(Rep { from: l, to: w, m, n });
                self.ai.pt[5] += 1;
                extra.push(format!("репарации {}/мес на {}", crate::peace::money_ru(m), crate::peace::term_ru(n)));
            }
        }
        // the war ends
        self.g.ai_war.retain(|x| !(x.contains(&w) && x.contains(&l)));
        self.g.aw_t.remove(&pk(w, l));
        self.ai.ws.remove(&pk(w, l));
        if w == p || l == p {
            let x = if w == p { l } else { w };
            self.g.war.retain(|&y| y != x);
            self.g.war_me.retain(|&y| y != x);
            self.g.war_t.remove(&x);
            self.g.capit.retain(|&y| y != x);
            self.ai.asked.remove(&x);
            self.g.rel.insert(x, -30.0);
        }
        self.g.truce.push([w as i64, l as i64, self.g.day + TRUCE_DAYS]);
        // the coalitions on both sides go home with them
        self.coalition_peace(w, l);
        // land that changed hands may carry a third nation's occupation it is not at war with any more
        self.drop_stale_occupation();
        self.ao = w;
        self.drop_dead_fronts(l);
        self.ao = l;
        self.drop_dead_fronts(w);
        // divisions left on the other side's land go home
        let t_home = std::time::Instant::now();
        for di in 0..self.g.divs.len() {
            let o = self.g.divs[di].o;
            if o != w && o != l {
                continue;
            }
            self.ao = o;
            let k = self.cell_at(self.g.divs[di].x, self.g.divs[di].y);
            if self.w.reg[k] != 0 && self.ctrl_of(k) == o && !self.is_buf(k) {
                continue;
            }
            let (dx, dy) = (self.g.divs[di].x, self.g.divs[di].y);
            let to = self.free_mine(o, dx, dy, 60).or_else(|| self.home_point(o, dx, dy));
            if let Some(t) = to {
                // the division walks home over the former enemy's land (taking nothing on its way); only one with
                // no way back by land (an island, a cut-off coast) is brought home at once
                {
                    let d = &mut self.g.divs[di];
                    d.path.clear();
                    d.cv = None;
                    d.tk = None;
                    d.ln = None;
                    d.pf = 0;
                    d.enc = false;
                    d.ret = Some(if o == w { l } else { w });
                }
                // routes are laid within ~25 ms in all (a big army walking home must not freeze the game at the
                // signing); the ones left over are brought home at once as before
                let ok = if t_home.elapsed().as_secs_f64() < 0.025 {
                    let cap = self.astar_cap;
                    self.astar_cap = crate::front::astar_cap_for((dx - t[0]).hypot(dy - t[1]), 6.0, 10_000, 60_000);
                    let ok = self.order_div(di, t[0], t[1], t[2] as u32, true);
                    self.astar_cap = cap;
                    ok
                } else {
                    false
                };
                if ok {
                    self.g.divs[di].hold = false;
                    continue;
                }
                let d = &mut self.g.divs[di];
                d.ret = None;
                d.x = t[0];
                d.y = t[1];
                d.vx = 0.0;
                d.ox = d.x;
                d.oy = d.y;
                d.vy = 0.0;
                d.r = t[2] as u32;
                d.path.clear();
                d.cv = None;
            }
        }
        self.ao = ao0;
        if gone {
            let idx: Vec<usize> = (0..self.g.divs.len()).filter(|&i| self.g.divs[i].o == l).collect();
            self.remove_divs(idx);
            self.end_ai_wars_where(|x| x.contains(&l));
            if self.g.war.contains(&l) {
                self.g.war.retain(|&y| y != l);
                self.war_cleanup(p, l);
            }
            self.g.pup.remove(&l);
            if l == p {
                self.game_over = Some(false);
            }
        }
        let n = whole_v.len();
        self.ai.pt[0] += n as u32;
        self.ai.pt[1] += part_v.len() as u32;
        if n + part_v.len() == 0 && !gone {
            self.ai.pt[6] += 1;
        }
        let mut s = if gone {
            format!("{} полностью присоединяет: {}", self.nm(w), self.nm(l))
        } else if n + part_v.len() > 0 {
            let mut s = format!("Мир: {} — {}. {} получает регионов: {}", self.nm(w), self.nm(l), self.nm(w), n);
            if !part_v.is_empty() {
                s += &format!(", части ещё {}", part_v.len());
            }
            s
        } else {
            format!("Белый мир: {} — {}", self.nm(w), self.nm(l))
        };
        if let Some(lb) = pl.label.as_ref().filter(|_| !gone || self.claimant(l).map(|c| c.0 == w).unwrap_or(false)) {
            s = format!("{} ({})", s, lb);
        }
        if !extra.is_empty() {
            s = format!("{}; {}", s, extra.join(", "));
        }
        if !s.ends_with('.') {
            s.push('.');
        }
        if l == p && total {
            s = format!("Капитуляция! {}", s);
        }
        self.add_log(s.clone());
        self.toast(s);
        self.recalc();
        self.zone_full = true;
        self.own_ver += 1;
        self.dirty_ui = true;
    }
    // nearest cell of o's own land that is not a demilitarised zone, within r cells
    // wars between computer nations matching `f` end at once (a nation turned into a puppet, or gone): each
    // is wound up properly, as a peace treaty would (no occupation, fronts or troops left over)
    pub fn end_ai_wars_where(&mut self, f: impl Fn(&[u16; 2]) -> bool) {
        let gone: Vec<[u16; 2]> = self.g.ai_war.iter().copied().filter(|w| f(w)).collect();
        if gone.is_empty() {
            return;
        }
        self.g.ai_war.retain(|w| !f(w));
        for w in gone {
            self.g.aw_t.remove(&pk(w[0], w[1]));
            self.ai.ws.remove(&pk(w[0], w[1]));
            self.war_cleanup(w[0], w[1]);
        }
    }
    // what is left of a war once it is over: occupation both ways, fronts both ways, troops on the other's land
    pub fn war_cleanup(&mut self, a: u16, b: u16) {
        for i in self.zone_cells(|z| {
            let own = self.g.owner[z.r as usize];
            z.k == 'o' && ((z.o == a && own == b) || (z.o == b && own == a))
        }) {
            self.set_cell(i, 0);
        }
        self.g.socc.retain(|&r, o| {
            let own = self.g.owner[r as usize];
            !((*o == a && own == b) || (*o == b && own == a))
        });
        let ao0 = self.ao;
        self.ao = a;
        self.drop_dead_fronts(b);
        self.ao = b;
        self.drop_dead_fronts(a);
        self.ao = ao0;
        if !self.terr(a).is_empty() {
            self.divs_home(a, b);
        }
        if !self.terr(b).is_empty() {
            self.divs_home(b, a);
        }
        self.drop_stale_occupation();
        self.zone_full = true;
        self.own_ver += 1;
    }
    // after a peace treaty: o's divisions standing on land it does not hold (the former enemy, a new puppet,
    // a buffer zone) are brought back to the nearest own land, and marches that would end abroad are cancelled
    pub fn divs_home(&mut self, o: u16, x: u16) {
        let ao0 = self.ao;
        let t_home = std::time::Instant::now();
        self.ao = o;
        for di in 0..self.g.divs.len() {
            if self.g.divs[di].o != o {
                continue;
            }
            // fine to stay: anywhere but the former enemy's land (or a buffer zone)
            let own = |s: &Self, px: f32, py: f32| {
                let k = s.cell_at(px, py);
                if s.w.reg[k] == 0 {
                    return true;
                }
                if s.is_buf(k) {
                    return false;
                }
                s.ctrl_of(k) != x && s.g.owner[s.w.reg[k] as usize - 1] != x || s.ctrl_of(k) == o
            };
            let (dx, dy) = (self.g.divs[di].x, self.g.divs[di].y);
            if own(self, dx, dy) {
                if let Some(l) = self.g.divs[di].path.last().copied() {
                    if !own(self, l[0], l[1]) {
                        let d = &mut self.g.divs[di];
                        d.path.clear();
                        d.cv = None;
                    }
                }
                continue;
            }
            let to = self.free_mine(o, dx, dy, 60).or_else(|| self.home_point(o, dx, dy));
            if let Some(t) = to {
                // the division walks home over the former enemy's land (taking nothing on its way); only one with
                // no way back by land (an island, a cut-off coast) is brought home at once
                {
                    let d = &mut self.g.divs[di];
                    d.path.clear();
                    d.cv = None;
                    d.tk = None;
                    d.ln = None;
                    d.pf = 0;
                    d.enc = false;
                    d.ret = Some(x);
                }
                // routes are laid within ~25 ms in all (a big army walking home must not freeze the game at the
                // signing); the ones left over are brought home at once as before
                let ok = if t_home.elapsed().as_secs_f64() < 0.025 {
                    let cap = self.astar_cap;
                    self.astar_cap = crate::front::astar_cap_for((dx - t[0]).hypot(dy - t[1]), 6.0, 10_000, 60_000);
                    let ok = self.order_div(di, t[0], t[1], t[2] as u32, true);
                    self.astar_cap = cap;
                    ok
                } else {
                    false
                };
                if ok {
                    self.g.divs[di].hold = false;
                    continue;
                }
                let d = &mut self.g.divs[di];
                d.ret = None;
                d.x = t[0];
                d.y = t[1];
                d.ox = d.x;
                d.oy = d.y;
                d.vx = 0.0;
                d.vy = 0.0;
                d.r = t[2] as u32;
                d.path.clear();
                d.cv = None;
                d.hold = false;
                d.pf = 0;
            }
        }
        self.ao = ao0;
    }
    // the nearest of o's provinces whose middle is really o's land (not a piece held by someone else, not a
    // lake, not a buffer zone): where a division far from home goes back to
    pub(crate) fn home_point(&self, o: u16, x: f32, y: f32) -> Option<[f32; 3]> {
        let mut rs: Vec<(f32, u32)> = self
            .terr(o)
            .iter()
            .map(|&r| {
                let lp = self.w.lp(r as usize);
                ((lp[0] - x).powi(2) + (lp[1] - y).powi(2), r)
            })
            .collect();
        rs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for &(_, r) in rs.iter().take(64) {
            let lp = self.w.lp(r as usize);
            let k = self.cell_at(lp[0], lp[1]);
            if self.w.reg[k] != 0 && self.ctrl_of(k) == o && !self.is_buf(k) {
                return Some([lp[0], lp[1], r as f32]);
            }
            if let Some(p) = self.free_mine(o, lp[0], lp[1], 12) {
                return Some(p);
            }
        }
        None
    }
    pub(crate) fn free_mine(&self, o: u16, x: f32, y: f32, rr: i64) -> Option<[f32; 3]> {
        let k0 = self.cell_at(x, y);
        let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
        for r in 0..=rr {
            let mut best: Option<(i64, usize)> = None;
            for dj in -r..=r {
                for di in -r..=r {
                    if di.abs().max(dj.abs()) != r {
                        continue;
                    }
                    let j = cj + dj;
                    if j < 0 || j >= GH as i64 {
                        continue;
                    }
                    let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                    if self.w.reg[k] != 0 && self.ctrl_of(k) == o && !self.is_buf(k) {
                        let d = di * di + dj * dj;
                        if best.map(|b| d < b.0).unwrap_or(true) {
                            best = Some((d, k));
                        }
                    }
                }
            }
            if let Some((_, k)) = best {
                return Some([((k % GW) as f32 + 0.5) * MW / GW as f32, ((k / GW) as f32 + 0.5) * crate::topo::MH / GH as f32, (self.w.reg[k] - 1) as f32]);
            }
        }
        None
    }
    // groups of l's provinces (many are municipalities with hardly any map cells) enclosed only by w's
    // provinces (and the sea): they pass to w
    fn absorb_small_regions(&mut self, w: u16, l: u16) {
        let lim = SPECK_MAX as u64;
        let regs: Vec<u32> = self.terr(l).clone();
        let mut seen: HashSet<u32> = HashSet::new();
        let mut moved = false;
        for r0 in regs {
            if seen.contains(&r0) || self.g.owner[r0 as usize] != l {
                continue;
            }
            let mut comp = vec![r0];
            let mut st = vec![r0];
            seen.insert(r0);
            let (mut ok, mut wn, mut cells) = (true, 0u32, 0u64);
            while let Some(r) = st.pop() {
                cells += self.w.rc[r as usize] as u64;
                for &n in &self.w.nb[r as usize] {
                    let o = self.g.owner[n as usize];
                    if o == l {
                        if seen.insert(n) {
                            comp.push(n);
                            st.push(n);
                        }
                    } else if o == w {
                        wn += 1;
                    } else {
                        ok = false;
                    }
                }
            }
            if ok && wn > 0 && cells <= lim {
                for r in comp {
                    self.g.owner[r as usize] = w;
                    self.occ_clear_region(r);
                }
                moved = true;
            }
        }
        if moved {
            self.recalc();
        }
    }
    // l's pieces enclosed by w's land (and the sea) and small: they pass to w
    fn absorb_specks(&mut self, w: u16, l: u16) {
        self.absorb_small_regions(w, l);
        // the whole of the loser's box: every piece it still holds is checked
        let bl = match self.nat_box(l) {
            Some(a) => a,
            None => return,
        };
        let (x0, y0) = (bl[0].max(1), bl[1].max(1));
        let (x1, y1) = (bl[2].min(GW - 2), bl[3].min(GH - 2));
        if x1 < x0 || y1 < y0 || (x1 - x0 + 1) * (y1 - y0 + 1) > 4_000_000 {
            return;
        }
        // only tiny leftovers (a few cells the occupation missed), not real land nobody took
        let lim = SPECK_MAX;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut take: Vec<Vec<usize>> = Vec::new();
        for j in y0..=y1 {
            for i in x0..=x1 {
                let k = j * GW + i;
                if seen.contains(&k) || self.w.reg[k] == 0 || self.ctrl_of(k) != l {
                    continue;
                }
                let mut comp = vec![k];
                let mut st = vec![k];
                seen.insert(k);
                let (mut w_e, mut wat_e, mut oth_e, mut big) = (0u32, 0u32, 0u32, false);
                while let Some(c) = st.pop() {
                    for n in [c - 1, c + 1, c - GW, c + GW] {
                        if n < GW || n >= GW * (GH - 1) {
                            continue;
                        }
                        if self.w.reg[n] == 0 {
                            wat_e += 1;
                            continue;
                        }
                        let o = self.ctrl_of(n);
                        if o == w {
                            w_e += 1;
                        } else if o != l {
                            oth_e += 1;
                        } else if seen.insert(n) {
                            comp.push(n);
                            if comp.len() > lim {
                                big = true;
                            }
                            st.push(n);
                        }
                    }
                }
                if !big && oth_e == 0 && w_e >= 3 && w_e >= wat_e {
                    take.push(comp);
                }
            }
        }
        for comp in take {
            let mut per: HashMap<u32, Vec<usize>> = HashMap::new();
            for k in comp {
                per.entry(self.w.reg[k] as u32 - 1).or_default().push(k);
            }
            for (r, cells) in per {
                if self.g.owner[r as usize] == l && cells.len() as u32 >= self.w.rc[r as usize] {
                    self.g.owner[r as usize] = w;
                    self.occ_clear_region(r);
                    continue;
                }
                if self.g.owner[r as usize] == w {
                    // the loser's zone inside our province: simply ours again
                    for k in cells {
                        self.set_cell(k, 0);
                    }
                    continue;
                }
                let gid = {
                    self.g.gid += 1;
                    self.g.gid
                };
                let name = self.auto_name(w, r);
                self.g.zones.push(Zone { r, o: w, k: 'a', c: 0, n: name, m: -1, g: gid });
                let zid = self.g.zones.len() as u16;
                for k in cells {
                    self.set_cell(k, zid);
                }
            }
        }
    }
    // part of a province passes to w along the front line: the occupied cells, smoothed into a natural
    // curve (no ragged teeth or straight cuts), holes filled
    pub(crate) fn annex_part(&mut self, w: u16, r: u32, cells: &[u32]) {
        if cells.is_empty() {
            return;
        }
        let [x0, y0, x1, y1] = self.cell_box(r as usize);
        let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
        let r1 = (r + 1) as u16;
        let mut m = vec![0u8; bw * bh];
        for &c in cells {
            let (i, j) = (c as usize % GW, c as usize / GW);
            if i >= x0 && i <= x1 && j >= y0 && j <= y1 {
                m[(j - y0) * bw + i - x0] = 1;
            }
        }
        // the winner's own land around counts as "in" (the new border runs on smoothly from it)
        let outside = |s: &Sim, k: usize| -> u8 {
            if s.w.reg[k] == 0 {
                2
            } else if s.ctrl_of(k) == w {
                1
            } else {
                0
            }
        };
        // a clean new border, not the ragged trail of the divisions: (1) notches and holes up to two cells
        // wide are closed, (2) strips and spikes one or two cells thin are cut off, (3) the edge is smoothed by
        // the majority of the neighbours, (4) small pieces cut off from the rest are dropped
        let v_at = |s: &Sim, m: &Vec<u8>, ii: i64, jj: i64| -> u8 {
            let (ax, ay) = (x0 as i64 + ii, y0 as i64 + jj);
            if ay < 0 || ay >= GH as i64 {
                return 2;
            }
            let k = ay as usize * GW + ax.rem_euclid(GW as i64) as usize;
            if ii >= 0 && jj >= 0 && ii < bw as i64 && jj < bh as i64 && s.w.reg[k] == r1 {
                m[jj as usize * bw + ii as usize]
            } else {
                outside(s, k)
            }
        };
        const N8: [(i64, i64); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
        let in_reg = |s: &Sim, i: usize, j: usize| s.w.reg[(y0 + j) * GW + x0 + i] == r1;
        // (1) closing, only ever adding: dilate, then keep an added cell only if it is closed in all round
        {
            let mut dil = m.clone();
            for j in 0..bh {
                for i in 0..bw {
                    if m[j * bw + i] == 0 && in_reg(self, i, j) && N8.iter().any(|&(di, dj)| v_at(self, &m, i as i64 + di, j as i64 + dj) == 1) {
                        dil[j * bw + i] = 1;
                    }
                }
            }
            let mut nm = m.clone();
            for j in 0..bh {
                for i in 0..bw {
                    if m[j * bw + i] == 0 && dil[j * bw + i] == 1 && N8.iter().all(|&(di, dj)| v_at(self, &dil, i as i64 + di, j as i64 + dj) != 0) {
                        nm[j * bw + i] = 1;
                    }
                }
            }
            m = nm;
        }
        // (2) opening, only ever removing: a cell stays if some cell of its 3x3 block has all its neighbours in
        {
            let core = |s: &Sim, m: &Vec<u8>, i: i64, j: i64| -> bool { v_at(s, m, i, j) != 0 && N8.iter().all(|&(di, dj)| v_at(s, m, i + di, j + dj) != 0) };
            let mut nm = m.clone();
            for j in 0..bh {
                for i in 0..bw {
                    if m[j * bw + i] == 1 && !core(self, &m, i as i64, j as i64) && !N8.iter().any(|&(di, dj)| core(self, &m, i as i64 + di, j as i64 + dj)) {
                        nm[j * bw + i] = 0;
                    }
                }
            }
            m = nm;
        }
        // (3) majority smoothing: teeth off, small bays filled (the winner's land around counts as in)
        for _ in 0..3 {
            let mut nm = m.clone();
            for j in 0..bh {
                for i in 0..bw {
                    if !in_reg(self, i, j) {
                        continue;
                    }
                    let (mut inn, mut land) = (0, 0);
                    for &(di, dj) in &N8 {
                        let v = v_at(self, &m, i as i64 + di, j as i64 + dj);
                        if v == 2 {
                            continue;
                        }
                        land += 1;
                        if v == 1 {
                            inn += 1;
                        }
                    }
                    let li = j * bw + i;
                    if m[li] == 1 && land > 0 && inn * 8 < land * 3 {
                        nm[li] = 0;
                    } else if m[li] == 0 && land > 0 && inn * 8 >= land * 6 {
                        nm[li] = 1;
                    }
                }
            }
            m = nm;
        }
        // (4) pieces not touching the winner's land and smaller than 16 cells go back
        {
            let mut seen = vec![false; bw * bh];
            for s0 in 0..bw * bh {
                if m[s0] != 1 || seen[s0] {
                    continue;
                }
                let mut comp = vec![s0];
                let mut st = vec![s0];
                seen[s0] = true;
                let mut tied = false;
                while let Some(c) = st.pop() {
                    let (ci, cj) = ((c % bw) as i64, (c / bw) as i64);
                    for &(di, dj) in &N8 {
                        let (ni, nj) = (ci + di, cj + dj);
                        if ni >= 0 && nj >= 0 && ni < bw as i64 && nj < bh as i64 && in_reg(self, ni as usize, nj as usize) {
                            let q = nj as usize * bw + ni as usize;
                            if m[q] == 1 && !seen[q] {
                                seen[q] = true;
                                comp.push(q);
                                st.push(q);
                            }
                        } else if v_at(self, &m, ni, nj) == 1 {
                            tied = true;
                        }
                    }
                }
                if !tied && comp.len() < 16 {
                    for c in comp {
                        m[c] = 0;
                    }
                }
            }
        }
        let gid = {
            self.g.gid += 1;
            self.g.gid
        };
        let name = self.auto_name(w, r);
        self.g.zones.push(Zone { r, o: w, k: 'a', c: 0, n: name, m: -1, g: gid });
        let zid = self.g.zones.len() as u16;
        let mut any = false;
        for j in 0..bh {
            for i in 0..bw {
                let k = (y0 + j) * GW + x0 + i;
                if self.w.reg[k] == r1 && m[j * bw + i] == 1 {
                    self.set_cell(k, zid);
                    any = true;
                }
            }
        }
        if any {
            self.fill_holes(r, zid);
            // all of it ends up annexed: the whole province changes hands
            if self.g.zones[zid as usize - 1].c >= self.w.rc[r as usize] {
                self.g.owner[r as usize] = w;
                self.occ_clear_region(r);
            }
        }
    }
    // the loser's land within a few cells of the new border with w becomes a demilitarised zone: one unbroken
    // strip of even depth that follows the border line exactly, through every province it crosses
    pub(crate) fn buffer_strip(&mut self, w: u16, l: u16) -> usize {
        let (bl, bw) = match (self.nat_box(l), self.nat_box(w)) {
            (Some(a), Some(b)) => (a, b),
            _ => return 0,
        };
        let depth = 4i64;
        let d = depth as usize + 1;
        let (x0, y0) = (bl[0].max(bw[0].saturating_sub(d)).max(1), bl[1].max(bw[1].saturating_sub(d)).max(1));
        let (x1, y1) = (bl[2].min(bw[2] + d).min(GW - 2), bl[3].min(bw[3] + d).min(GH - 2));
        if x1 < x0 || y1 < y0 {
            return 0;
        }
        // distance (in cells) from w's land, by a two-pass chamfer over the box
        let (bwd, bht) = (x1 - x0 + 1, y1 - y0 + 1);
        let mut dist = vec![99u8; bwd * bht];
        for j in 0..bht {
            for i in 0..bwd {
                let k = (y0 + j) * GW + x0 + i;
                if self.w.reg[k] != 0 && self.ctrl_of(k) == w {
                    dist[j * bwd + i] = 0;
                }
            }
        }
        for j in 0..bht {
            for i in 0..bwd {
                let mut v = dist[j * bwd + i];
                if i > 0 {
                    v = v.min(dist[j * bwd + i - 1].saturating_add(2));
                }
                if j > 0 {
                    v = v.min(dist[(j - 1) * bwd + i].saturating_add(2));
                    if i > 0 {
                        v = v.min(dist[(j - 1) * bwd + i - 1].saturating_add(3));
                    }
                    if i + 1 < bwd {
                        v = v.min(dist[(j - 1) * bwd + i + 1].saturating_add(3));
                    }
                }
                dist[j * bwd + i] = v;
            }
        }
        for j in (0..bht).rev() {
            for i in (0..bwd).rev() {
                let mut v = dist[j * bwd + i];
                if i + 1 < bwd {
                    v = v.min(dist[j * bwd + i + 1].saturating_add(2));
                }
                if j + 1 < bht {
                    v = v.min(dist[(j + 1) * bwd + i].saturating_add(2));
                    if i + 1 < bwd {
                        v = v.min(dist[(j + 1) * bwd + i + 1].saturating_add(3));
                    }
                    if i > 0 {
                        v = v.min(dist[(j + 1) * bwd + i - 1].saturating_add(3));
                    }
                }
                dist[j * bwd + i] = v;
            }
        }
        let lim = (depth * 2) as u8;
        let mut per: HashMap<u32, Vec<usize>> = HashMap::new();
        for j in 0..bht {
            for i in 0..bwd {
                let v = dist[j * bwd + i];
                if v == 0 || v > lim {
                    continue;
                }
                let k = (y0 + j) * GW + x0 + i;
                if self.w.reg[k] == 0 || self.ctl[k] != 0 || self.ctrl_of(k) != l {
                    continue;
                }
                per.entry(self.w.reg[k] as u32 - 1).or_default().push(k);
            }
        }
        let mut regs: Vec<u32> = per.keys().copied().collect();
        regs.sort();
        let mut made = 0;
        for r in regs {
            let cells = per.remove(&r).unwrap();
            self.g.zones.push(Zone { r, o: l, k: 'b', c: 0, n: "Буферная зона".into(), m: w as i64, g: 0 });
            let zid = self.g.zones.len() as u16;
            for k in cells {
                self.set_cell(k, zid);
            }
            made += 1;
        }
        made
    }
}

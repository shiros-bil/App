// Game state and core rules: economy, diplomacy, conquest, occupation cells/zones (port of the JS game).
use crate::topo::{MH, MW};
use crate::world::{World, GH, GW};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Nat {
    pub money: f64,
    pub army: f64,
    pub stab: f64,
    pub tech: f64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Zone {
    pub r: u32,
    pub o: u16,
    pub k: char, // 'o' occupation, 'a' annexed
    #[serde(default)]
    pub c: u32,
    #[serde(default)]
    pub n: String,
    #[serde(default)]
    pub m: i64,
    #[serde(default)]
    pub g: u32,
}

pub fn one() -> f32 {
    1.0
}
pub fn no_owner() -> u16 {
    u16::MAX
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Div {
    pub id: u32,
    // owning nation (u16::MAX in old saves = the player)
    #[serde(default = "no_owner")]
    pub o: u16,
    pub n: String,
    pub x: f32,
    pub y: f32,
    pub r: u32,
    pub str_: f32,
    pub path: Vec<[f32; 3]>,
    #[serde(default)]
    pub hold: bool,
    #[serde(default)]
    pub pf: u32,
    #[serde(default)]
    pub tk: Option<u32>,
    #[serde(default)]
    pub ln: Option<usize>,
    #[serde(default)]
    pub cv: Option<[f32; 2]>,
    #[serde(default)]
    pub cv_t: i64,
    #[serde(default)]
    pub role: u8,
    #[serde(default)]
    pub k: f32,
    #[serde(default)]
    pub dist: f32,
    #[serde(default)]
    pub p_tot: f32,
    #[serde(default)]
    pub p_done: f32,
    #[serde(default)]
    pub wait: f32,
    #[serde(default)]
    pub kmh: f32,
    #[serde(skip)]
    pub ox: f32,
    #[serde(skip)]
    pub oy: f32,
    // in battle this hour: number of enemy divisions in contact (holds the advance into enemy land)
    #[serde(skip)]
    pub eng: u8,
    // cut off in a pocket: no supply, loses strength and organisation every hour, cannot break out alone
    #[serde(default)]
    pub enc: bool,
    // withdrawing home after a peace: it may walk over this nation's land (the former enemy) and takes nothing
    #[serde(default)]
    pub ret: Option<u16>,
    // hours spent in the pocket (supply runs out after SUPPLY_GRACE, as in HOI4)
    #[serde(default)]
    pub enc_h: f32,
    // division's organisation / morale 0..1 (falls in battle, recovers at rest)
    #[serde(default = "one")]
    pub org: f32,
    // on-screen position, eased toward the simulated one every frame (0,0 = not placed yet)
    #[serde(skip)]
    pub vx: f32,
    #[serde(skip)]
    pub vy: f32,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Front {
    pub id: u32,
    #[serde(default = "no_owner")]
    pub o: u16,
    pub divs: Vec<u32>,
    pub line: Vec<[f32; 2]>,
    pub plan: Option<Vec<[f32; 2]>>,
    pub exec: bool,
    pub t: Option<u16>,
    #[serde(default)]
    pub line0: Option<Vec<[f32; 2]>>,
    // divisions executing the plan (the rest keep holding the front)
    #[serde(default)]
    pub atk: Vec<u32>,
    // the holding group of the attack sector: follows the strike group as a second line
    #[serde(default)]
    pub fol: Vec<u32>,
    // the front covers only the stretch of the border between these two points (dragged ends); None = all of it
    #[serde(default)]
    pub ends: Option<[[f32; 2]; 2]>,
    // the running offensive's progress: start hour, enemy cells left in its area at the start, the fewest left
    // so far and the hour that low was reached (no progress for days = the attack has stalled)
    #[serde(default)]
    pub op_h0: i64,
    #[serde(default)]
    pub op_left0: usize,
    #[serde(default)]
    pub op_best: usize,
    #[serde(default)]
    pub op_best_h: i64,
    // last hour any attacker still found enemy land to go for (none for a day = nothing reachable is left)
    #[serde(default)]
    pub op_tgt_h: i64,
    // the size the strike group should have (at the start, plus divisions sent in later): losses are made up
    // from the front's holders
    #[serde(default)]
    pub op_n: usize,
    #[serde(skip)]
    pub v: u64,
    #[serde(skip)]
    pub cv_t: i64,
    #[serde(skip)]
    pub cv_v: u64,
    #[serde(skip)]
    pub cv_s: i64,
}

// reparations: `from` pays `to` the sum `m` every month for `n` more months
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Rep {
    pub from: u16,
    pub to: u16,
    pub m: f64,
    pub n: i64,
}

// a puppet pays its overlord this share of its own income
pub const PUP_TRIBUTE: f64 = 0.2;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Game {
    pub player: u16,
    pub day: i64,
    #[serde(default)]
    pub hour: i64,
    pub owner: Vec<u16>,
    pub gdp: Vec<f64>,
    pub pop: Vec<f64>,
    pub nat: Vec<Nat>,
    pub allies: Vec<u16>,
    pub war: Vec<u16>,
    pub rel: HashMap<u16, f64>,
    pub log: Vec<String>,
    pub ai_war: Vec<[u16; 2]>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub rg: HashMap<u32, u32>,
    // sliver provinces (too small for the cell grid) occupied during a war: province -> occupier
    #[serde(default)]
    pub socc: HashMap<u32, u16>,
    #[serde(default)]
    pub rn: HashMap<u32, String>,
    #[serde(default)]
    pub gid: u32,
    #[serde(default)]
    pub divs: Vec<Div>,
    #[serde(default)]
    pub div_n: u32,
    #[serde(default)]
    pub fronts: Vec<Front>,
    #[serde(default)]
    pub fr_n: u32,
    // nations that capitulated to us (all their land occupied, waiting for the peace treaty)
    #[serde(default)]
    pub capit: Vec<u16>,
    // wars the player declared (the player is the aggressor in those)
    #[serde(default)]
    pub war_me: Vec<u16>,
    // day each of the player's wars began
    #[serde(default)]
    pub war_t: HashMap<u16, i64>,
    // puppets: puppet -> overlord
    #[serde(default)]
    pub pup: HashMap<u16, u16>,
    // reparations being paid
    #[serde(default)]
    pub reps: Vec<Rep>,
    #[serde(default)]
    pub ctl: Vec<u32>,
    // the grid the occupation above was saved on (an older save: 4096 x 2048; it is brought to this one on load)
    #[serde(default)]
    pub grid: [u32; 2],
    // day each war between computer nations began: key a*65536+b (a < b)
    #[serde(default)]
    pub aw_t: HashMap<u32, i64>,
    // truces after a peace: [a, b, until day] — no new war between them before that
    #[serde(default)]
    pub truce: Vec<[i64; 3]>,
    // a nation massing troops on a border before it attacks: [nation, target, day the war is due]
    #[serde(default)]
    pub prep: Vec<[i64; 3]>,
    // the player's budget from an older save (moved into `econ` on load)
    #[serde(default)]
    pub budget: Option<crate::econ::Budget>,
    // every nation's budget, taxes, debt, production and demography (econ.rs), by nation index
    #[serde(default)]
    pub econ: Vec<Option<crate::econ::Budget>>,
    // economic and military unions and their members (unions.rs)
    #[serde(default)]
    pub unions: Vec<crate::unions::UState>,
    // coalition wars (unions.rs): the player's enemies by the leader of their side; computer nations that joined
    // a war to help another: [member, enemy, leader]; allies attacked that ask the player for help: [ally,
    // aggressor, day]
    #[serde(default)]
    pub wl: HashMap<u16, u16>,
    #[serde(default)]
    pub cw: Vec<[u16; 3]>,
    #[serde(default)]
    pub calls: Vec<[i64; 3]>,
    // economic events waiting for the player's decision (groups.rs)
    #[serde(default)]
    pub events: Vec<crate::groups::EcoEvent>,
    // world commodity markets (econ.rs) and what each region's mines and wells added to its GDP last month
    #[serde(default)]
    pub market: crate::econ::Market,
    #[serde(default)]
    pub rva: Vec<f64>,
    // reputation of an older save (unused now: standing is worked out from blocs, weight and aggressions)
    #[serde(default)]
    pub rep: Vec<f64>,
    // wars started: [aggressor, victim, day] (standing.rs judges them)
    #[serde(default)]
    pub aggr: Vec<[i64; 3]>,
    // concessions after a default: [region, creditor] (the creditor takes the region's mining rent)
    #[serde(default)]
    pub conc: Vec<[i64; 2]>,
    // every nation's research: branches, steps done, priorities (research.rs)
    #[serde(default)]
    pub res: Vec<crate::research::Res>,
}

// a nation capitulates once it holds less than this share of its land
pub const CAPIT_SHARE: f64 = 0.08;
// upkeep of one division a month (millions of dollars), paid from income by every nation
pub const DIV_UPKEEP: f64 = 7.0;

pub struct Pocket {
    pub me: u16,
    pub c: Vec<u32>,
    // ring index of each cell (distance from the encircling line), same order as `c`
    pub d: Vec<u16>,
    pub i: usize,
    pub t0: f64,
    pub dur: f64,
}

pub const MONTHS: [&str; 12] = ["янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
pub const SPEEDS: [f64; 5] = [0.0, 1.0, 3.0, 8.0, 20.0];

pub fn fmt(n: f64) -> String {
    let n = n.round();
    let a = n.abs();
    if a >= 1e6 {
        format!("{:.2}трлн", n / 1e6)
    } else if a >= 1e3 {
        format!("{:.1}млрд", n / 1e3)
    } else {
        format!("{}млн", n as i64)
    }
}
pub fn fmt_n(n: f64) -> String {
    if n >= 1e6 {
        format!("{:.2} млн", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.0} тыс", n / 1e3)
    } else {
        format!("{}", n.round() as i64)
    }
}

pub struct Sim {
    // yearly output of every region in the four commodity groups at base prices (millions), from its reserves
    pub rprod: std::sync::OnceLock<Vec<[f64; crate::econ::NCOM]>>,
    pub w: Arc<World>,
    pub g: Game,
    pub rn: Vec<String>,
    pub ter: Vec<Vec<u32>>,
    pub inc: Vec<f64>,
    pub ppn: Vec<f64>,
    pub zi: Vec<f64>,
    pub zp: Vec<f64>,
    pub ctl: Vec<u16>,
    pub zk: HashMap<(u32, u16), u16>,
    pub ctl_ver: u64,
    pub own_ver: u64,
    // bumped only when provinces change owner (recalc): offensive areas rebuild on it, not on every map change
    pub owner_ver: u64,
    // cells whose controller changed, in order (offensive areas update from it); clog_base counts entries dropped
    pub clog: Vec<u32>,
    pub clog_base: u64,
    pub econ_ver: u64,
    pub chr: HashMap<u32, [usize; 4]>,
    pub dbl: Vec<([f32; 4], u16)>,
    pub osq: Vec<([f32; 4], u16)>,
    pub anq: Vec<Pocket>,
    pub toasts: Vec<String>,
    pub rng: u64,
    pub speed: usize,
    pub h_acc: f64,
    pub divf: f32,
    pub caplog: Option<Vec<u32>>,
    pub route_own: bool,
    // routing for a march to a post: own and friendly land only, never across land the enemy holds
    pub route_safe: bool,
    // while routing or moving a withdrawing division: the nation whose land it may cross
    pub pass_nat: Option<u16>,
    // peace talks that broke down: no new ones with this leader before the day
    pub pc_cool: HashMap<u16, i64>,
    // military access: the partners whose land each nation may march over in a common war (unions.rs)
    pub access: Vec<Vec<u16>>,
    // marches to front posts waiting for their route (worked off a few ms at a time, so laying out a big front
    // never freezes the game): division id -> post, in order
    pub rq: std::collections::VecDeque<u32>,
    pub rq_t: HashMap<u32, [f32; 3]>,
    // posts found unreachable: division id -> (post, hour); not tried again for a day
    pub rq_bad: HashMap<u32, ([f32; 2], i64)>,
    // most A* steps for a route (smaller for background marches to posts, so a hopeless one fails fast)
    pub astar_cap: usize,
    pub game_over: Option<bool>,
    pub dirty_ui: bool,
    pub lbl_dirty: bool,
    pub rcn: u64,
    pub now_ms: f64,
    pub hmv: bool,
    pub sm_t: f64,
    pub caps: Vec<CityState>,
    pub cap_key: (u64, u64),
    pub astar: crate::divs::AStar,
    pub sel_div: Option<u32>,
    pub sels: Vec<u32>,
    pub fseg: HashMap<u32, Vec<f32>>,
    pub parea: HashMap<u32, crate::front::Area>,
    pub cover: HashMap<u32, Vec<crate::front::CoverSlot>>,
    pub spears: Vec<(Vec<[f32; 2]>, f64)>,
    pub pc: Option<crate::peace::Peace>,
    pub zone_full: bool,
    // the nation whose divisions / fronts are being handled right now (the player outside AI turns)
    pub ao: u16,
    pub ai: crate::ai::AiState,
    pub geo_cache: std::cell::RefCell<HashMap<(u16, u16), (u64, u64, Option<(Vec<[f32; 2]>, Vec<f32>)>, i64)>>,
}

#[derive(Clone, Default)]
pub struct CityState {
    pub k: i64,
    pub on: i32,
    pub ctl: i32,
    pub cap: bool,
}

// debugging hooks for the headless tools (aisim): trace one map cell, or occupation set up without a war
pub static DBG_CELL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
pub static DBG_NOWAR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

impl Sim {
    pub fn new(w: Arc<World>) -> Sim {
        let nn = w.nations.len();
        let n = w.nreg();
        Sim {
            rprod: std::sync::OnceLock::new(),
            rn: w.regions.iter().map(|r| r.name.clone()).collect(),
            w,
            g: Game::default(),
            ter: vec![Vec::new(); nn],
            inc: vec![0.0; nn],
            ppn: vec![0.0; nn],
            zi: vec![0.0; nn],
            zp: vec![0.0; nn],
            ctl: vec![0u16; GW * GH],
            zk: HashMap::new(),
            ctl_ver: 1,
            own_ver: 1,
            owner_ver: 1,
            clog: Vec::new(),
            clog_base: 0,
            econ_ver: 0,
            chr: HashMap::new(),
            dbl: Vec::new(),
            osq: Vec::new(),
            anq: Vec::new(),
            toasts: Vec::new(),
            rng: 0x9E3779B97F4A7C15 ^ (n as u64),
            speed: 0,
            h_acc: 0.0,
            divf: 0.0,
            caplog: None,
            route_own: false,
            route_safe: false,
            pass_nat: None,
            pc_cool: HashMap::new(),
            access: Vec::new(),
            rq: Default::default(),
            rq_t: Default::default(),
            rq_bad: Default::default(),
            astar_cap: 400_000,
            game_over: None,
            dirty_ui: true,
            lbl_dirty: true,
            rcn: 0,
            now_ms: 0.0,
            hmv: false,
            sm_t: 0.0,
            caps: Vec::new(),
            cap_key: (u64::MAX, 0),
            astar: Default::default(),
            sel_div: None,
            sels: Vec::new(),
            fseg: HashMap::new(),
            parea: HashMap::new(),
            cover: HashMap::new(),
            spears: Vec::new(),
            pc: None,
            zone_full: false,
            ao: 0,
            ai: Default::default(),
            geo_cache: Default::default(),
        }
    }
    pub fn seed(&mut self, s: u64) {
        self.rng = s | 1;
    }
    pub fn rand(&mut self) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
    // a toast only when the player is the one acting (AI turns stay silent)
    pub fn say(&mut self, s: impl Into<String>) {
        if self.ao == self.g.player {
            self.toasts.push(s.into());
        }
    }
    // everyone nation `o` is at war with
    pub fn wars_of(&self, o: u16) -> Vec<u16> {
        let p = self.g.player;
        if o == p {
            return self.g.war.clone();
        }
        let mut v: Vec<u16> = self.g.ai_war.iter().filter_map(|w| if w[0] == o { Some(w[1]) } else if w[1] == o { Some(w[0]) } else { None }).collect();
        if self.g.war.contains(&o) {
            v.push(p);
        }
        v.sort();
        v.dedup();
        v
    }
    pub fn toast(&mut self, s: impl Into<String>) {
        self.toasts.push(s.into());
    }
    pub fn nm(&self, n: u16) -> &str {
        &self.w.nations[n as usize].n
    }
    // (year, month 0-11, day 1-31) of a day number
    pub fn ymd(&self, day: i64) -> (i64, usize, i64) {
        let mut d = day.max(0);
        let mut y = 2026i64;
        loop {
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let yl = if leap { 366 } else { 365 };
            if d < yl {
                break;
            }
            d -= yl;
            y += 1;
        }
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let ml = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let mut m = 0;
        while m < 11 && d >= ml[m] {
            d -= ml[m];
            m += 1;
        }
        (y, m, d + 1)
    }
    pub fn date_str(&self) -> String {
        self.day_str(self.g.day)
    }
    pub fn day_str(&self, day: i64) -> String {
        // days since 2026-01-01
        let mut d = day;
        let mut y = 2026i64;
        loop {
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let yl = if leap { 366 } else { 365 };
            if d < yl {
                break;
            }
            d -= yl;
            y += 1;
        }
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let ml = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let mut m = 0;
        while d >= ml[m] {
            d -= ml[m];
            m += 1;
        }
        format!("{} {} {}", d + 1, MONTHS[m], y)
    }
    pub fn add_log(&mut self, t: String) {
        let s = format!("{} {}", self.date_str(), t);
        self.g.log.insert(0, s);
        self.g.log.truncate(50);
    }

    // ---------------- new game / start ----------------
    pub fn new_game(&mut self, p: u16) {
        let w = self.w.clone();
        let n = w.nreg();
        let mut g = Game { player: p, owner: w.regions.iter().map(|r| r.nat).collect(), gdp: vec![0.0; n], grid: [GW as u32, GH as u32], ..Default::default() };
        let mut ws: HashMap<u16, f64> = HashMap::new();
        for r in 0..n {
            let x = (w.area(r) as f64 + 0.01).sqrt();
            g.gdp[r] = x;
            *ws.entry(w.regions[r].nat).or_insert(0.0) += x;
        }
        for r in 0..n {
            let k = w.regions[r].nat;
            g.gdp[r] = g.gdp[r] / ws[&k] * w.nations[k as usize].gdp.max(30.0);
        }
        // real regional GDP (2020) where the map has it: a nation whose regions all carry a figure uses them
        let mut known: HashMap<u16, bool> = HashMap::new();
        for r in 0..n {
            let e = known.entry(w.regions[r].nat).or_insert(true);
            *e = *e && w.regions[r].gdp >= 0.0;
        }
        for r in 0..n {
            if known[&w.regions[r].nat] {
                g.gdp[r] = w.regions[r].gdp;
            }
        }
        g.pop = w.regions.iter().map(|r| r.pop).collect();
        for nd in &w.nations {
            let gdp = nd.gdp.max(30.0);
            let army = nd.army.unwrap_or_else(|| (500f64).max(nd.pop.max(0.0).sqrt() * 25.0 + gdp * 0.004));
            g.nat.push(Nat { money: gdp * 0.05, army, stab: 60.0 + self.rand() * 30.0, tech: 1.0 });
        }
        for (i, nd) in w.nations.iter().enumerate() {
            let par = match nd.par {
                Some(p) => p as u16,
                None => continue,
            };
            let peace = nd.peace.as_ref().map(|v| v.as_bool().unwrap_or(false) || v.as_f64().unwrap_or(0.0) != 0.0).unwrap_or(false);
            if peace {
                continue;
            }
            if i as u16 == p {
                g.war.push(par);
            } else if par == p {
                g.war.push(i as u16);
            } else {
                g.ai_war.push([i as u16, par]);
            }
        }
        let hou = w.nations.iter().position(|x| x.iso == "hou");
        let stc = w.nations.iter().position(|x| x.iso == "stc");
        if let (Some(h), Some(s)) = (hou, stc) {
            if p as usize == h {
                g.war.push(s as u16);
            }
        }
        self.g = g;
        let nmp = self.nm(p).to_string();
        self.add_log(format!("Вы возглавили: {}.", nmp));
        if !self.g.war.is_empty() {
            let l: Vec<String> = self.g.war.iter().map(|&x| self.nm(x).to_string()).collect();
            self.add_log(format!("Гражданская война! Противники: {}.", l.join(", ")));
        }
        self.start_game();
    }

    pub fn start_game(&mut self) {
        // the unions exist from the first frame (the union map modes), also in a game saved before them
        self.unions_init();
        self.own_ver += 1;
        let p = self.g.player;
        self.ao = p;
        self.g.divs.sort_by_key(|d| d.id);
        for d in self.g.divs.iter_mut() {
            if d.o == u16::MAX {
                d.o = p;
            }
        }
        for f in self.g.fronts.iter_mut() {
            if f.o == u16::MAX {
                f.o = p;
            }
        }
        self.rn = self.w.regions.iter().map(|r| r.name.clone()).collect();
        self.occ_init_game();
        self.recalc();
        // every economy (budgets, pensions, demography) ready from the first frame, not after the first day
        if self.g.econ.is_empty() || self.g.budget.is_some() {
            self.econ_init_all();
        }
        self.research_init();
        self.access_update();
        if self.g.hour == 0 {
            self.g.hour = self.g.day * 24;
        }
        self.speed = 0;
        self.game_over = None;
        self.dirty_ui = true;
    }

    pub fn recalc(&mut self) {
        self.rcn += 1;
        let nn = self.w.nations.len();
        for t in self.ter.iter_mut() {
            t.clear();
        }
        self.inc = vec![0.0; nn];
        self.ppn = vec![0.0; nn];
        for r in 0..self.w.nreg() {
            let o = self.g.owner[r] as usize;
            self.ter[o].push(r as u32);
            self.inc[o] += self.g.gdp[r];
            self.ppn[o] += self.g.pop[r];
        }
        self.zone_econ();
        self.lbl_dirty = true;
        self.own_ver += 1;
        self.owner_ver += 1;
    }
    pub fn terr(&self, o: u16) -> &Vec<u32> {
        &self.ter[o as usize]
    }
    pub fn income(&self, o: u16) -> f64 {
        self.inc[o as usize] + self.zi[o as usize]
    }
    pub fn pop_of(&self, o: u16) -> f64 {
        self.ppn[o as usize] + self.zp[o as usize]
    }
    pub fn power(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        n.army * n.tech
    }
    pub fn nations(&self) -> Vec<u16> {
        (0..self.ter.len()).filter(|&o| !self.ter[o].is_empty()).map(|o| o as u16).collect()
    }
    // own earnings per day (economy minus the upkeep of the reserve and of every division), before payments to /
    // from other nations
    pub fn base_daily(&self, o: u16) -> f64 {
        // the player runs a real budget (econ.rs): the treasury gets the reserve fund and half of a surplus (the
        // other half pays the debt down while there is any); a deficit is borrowed (day_tick)
        if o == self.g.player {
            if let Some(v) = self.budget_daily() {
                let debt = self.bud(o).map(|b| b.debt).unwrap_or(0.0);
                let keep = if debt > 0.0 { 0.5 } else { 1.0 };
                return self.reserve_fund(o) / 365.0 + v.max(0.0) * keep;
            }
        }
        let n = &self.g.nat[o as usize];
        self.income(o) * 0.0009 * (n.stab / 100.0 + 0.3) - n.army * 0.000015 - self.div_upkeep(o) / 30.0
    }
    pub fn div_count(&self, o: u16) -> usize {
        self.g.divs.iter().filter(|d| d.o == o).count()
    }
    // what a nation's divisions cost a month
    pub fn div_upkeep(&self, o: u16) -> f64 {
        self.div_count(o) as f64 * DIV_UPKEEP
    }
    // economy part only (what tribute and reparation limits are based on)
    pub fn gross_daily(&self, o: u16) -> f64 {
        let n = &self.g.nat[o as usize];
        (self.income(o) * 0.0009 * (n.stab / 100.0 + 0.3)).max(0.0)
    }
    // monthly payments of a nation: (label, +received / -paid)
    pub fn transfers(&self, o: u16) -> Vec<(String, f64)> {
        let mut v = Vec::new();
        for r in &self.g.reps {
            if r.from == o {
                v.push((format!("Репарации → {} ({} мес.)", self.nm(r.to), r.n), -r.m));
            } else if r.to == o {
                v.push((format!("Репарации ← {} ({} мес.)", self.nm(r.from), r.n), r.m));
            }
        }
        if let Some(&ov) = self.g.pup.get(&o) {
            v.push((format!("Дань сюзерену: {}", self.nm(ov)), -self.gross_daily(o) * 30.0 * PUP_TRIBUTE));
        }
        for (&p, &ov) in &self.g.pup {
            if ov == o && !self.terr(p).is_empty() {
                v.push((format!("Дань марионетки: {}", self.nm(p)), self.gross_daily(p) * 30.0 * PUP_TRIBUTE));
            }
        }
        v
    }
    pub fn daily_inc(&self, o: u16) -> f64 {
        self.base_daily(o) + self.transfers(o).iter().map(|t| t.1).sum::<f64>() / 30.0
    }
    pub fn is_pup_of(&self, p: u16, ov: u16) -> bool {
        self.g.pup.get(&p) == Some(&ov)
    }
    pub fn at_war(&self, a: u16, b: u16) -> bool {
        let p = self.g.player;
        if a == p {
            return self.g.war.contains(&b);
        }
        if b == p {
            return self.g.war.contains(&a);
        }
        self.g.ai_war.iter().any(|w| (w[0] == a && w[1] == b) || (w[0] == b && w[1] == a))
    }
    // a province a division may enter: by its owner (war, ally, puppet), or one where part of the land is ours
    // (a part annexed by a treaty stays inside the old owner's province, and we march over our own land)
    pub fn can_enter(&self, r: u32) -> bool {
        self.can_enter_owner(r) || self.holds_part(self.ao, r)
    }
    pub fn holds_part(&self, me: u16, r: u32) -> bool {
        self.g.zones.iter().any(|z| z.r == r && z.o == me && z.c > 0 && (z.k == 'a' || z.k == 'o'))
    }
    // a map cell a division may step on: our own land always, otherwise by the province's owner
    // by who holds the cell: a piece of our province annexed by another nation after a peace is theirs, not ours
    pub fn can_enter_k(&self, k: usize) -> bool {
        self.w.reg[k] != 0 && self.can_enter_nat(self.ctrl_of(k))
    }
    pub fn can_enter_owner(&self, r: u32) -> bool {
        self.can_enter_nat(self.g.owner[r as usize])
    }
    pub fn can_enter_nat(&self, o: u16) -> bool {
        let me = self.ao;
        if o == me || self.at_war(me, o) || self.pass_nat == Some(o) {
            return true;
        }
        // a military ally in a common war: its land is open to our troops (and to attacks from it)
        if self.access.get(me as usize).map_or(false, |v| v.contains(&o)) {
            return true;
        }
        if me == self.g.player {
            self.g.allies.contains(&o) || self.is_pup_of(o, me)
        } else {
            self.is_pup_of(o, me) || self.is_pup_of(me, o)
        }
    }

    pub fn rec_cost(&self) -> f64 {
        self.income(self.g.player) * 0.03 + 20.0
    }
    pub fn inv_cost(&self, i: usize) -> f64 {
        self.g.gdp[i] * 0.08 + 5.0
    }
    pub fn tech_cost(&self) -> f64 {
        self.income(self.g.player) * 0.06 * self.g.nat[self.g.player as usize].tech + 30.0
    }
    pub fn spy_cost(&self) -> f64 {
        self.income(self.g.player) * 0.05 + 40.0
    }
    pub fn div_cost(&self) -> f64 {
        self.div_cost_of(self.g.player)
    }
    pub fn div_cost_of(&self, o: u16) -> f64 {
        let c = self.income(o) * 0.004 + 8.0;
        // computer nations run a war economy: a division costs them a third (so a big country fields hundreds)
        if o == self.g.player { c } else { c * 0.3 }
    }

    // occupy a sliver province: its few cells become an occupation zone and the whole polygon is drawn as
    // occupied (hatched) until a peace treaty decides who keeps it
    pub fn occupy_sliver(&mut self, me: u16, r: u32) {
        if self.g.socc.get(&r) == Some(&me) {
            return;
        }
        // only a sliver of a nation we are at war with (a cached territory list can still name a province
        // that has just become ours)
        let own = self.g.owner[r as usize];
        if own == me || !self.at_war(me, own) {
            return;
        }
        self.g.socc.insert(r, me);
        let [x0, y0, x1, y1] = self.cell_box(r as usize);
        for j in y0..=y1 {
            for i in x0..=x1 {
                let k = j * GW + i;
                if self.w.reg[k] as u32 == r + 1 && self.ctrl_of(k) != me {
                    let z = self.occ_zone(r, me);
                    self.set_cell(k, z);
                }
            }
        }
        self.own_ver += 1;
        self.dirty_ui = true;
    }
    // drop sliver occupations that no longer stand (war over / province changed hands)
    pub fn socc_clean(&mut self) {
        let before = self.g.socc.len();
        // a sliver stays occupied only by a nation still at war with its owner
        let drop: Vec<u32> = self.g.socc.iter().filter(|(&r, &o)| { let ow = self.g.owner[r as usize]; ow == o || !self.at_war(o, ow) }).map(|(&r, _)| r).collect();
        for r in drop {
            self.g.socc.remove(&r);
        }
        if self.g.socc.len() != before {
            self.own_ver += 1;
        }
    }
    // share of a nation's land it still controls (the rest occupied by us)
    pub fn held_share(&self, x: u16) -> f64 {
        let me = self.g.player;
        let mut occ: HashMap<u32, u64> = HashMap::new();
        for z in &self.g.zones {
            if z.k == 'o' && z.o == me {
                *occ.entry(z.r).or_insert(0) += z.c as u64;
            }
        }
        let (mut tot, mut held) = (0u64, 0u64);
        for &r in self.terr(x) {
            let rc = self.w.rc[r as usize] as u64;
            tot += rc;
            if self.g.socc.get(&r) == Some(&me) {
                continue;
            }
            held += rc.saturating_sub(occ.get(&r).copied().unwrap_or(0));
        }
        if tot == 0 {
            0.0
        } else {
            held as f64 / tot as f64
        }
    }
    // capitulation: an enemy left with only a small piece of its land gives up. All of its remaining land
    // becomes our occupation zone; the terms are set at the peace conference whenever we open it.
    // share of the player's land occupied by nation x
    pub fn lost_share(&self, x: u16) -> f64 {
        let me = self.g.player;
        let mut occ: HashMap<u32, u64> = HashMap::new();
        for z in &self.g.zones {
            if z.k == 'o' && z.o == x {
                *occ.entry(z.r).or_insert(0) += z.c as u64;
            }
        }
        let (mut tot, mut lost) = (0u64, 0u64);
        for &r in self.terr(me) {
            let rc = self.w.rc[r as usize] as u64;
            tot += rc;
            lost += occ.get(&r).copied().unwrap_or(0).min(rc);
        }
        if tot == 0 {
            0.0
        } else {
            lost as f64 / tot as f64
        }
    }
    pub fn capit_check(&mut self) {
        let me = self.g.player;
        for x in self.g.war.clone() {
            if self.g.capit.contains(&x) || self.terr(x).is_empty() {
                continue;
            }
            let sh = self.held_share(x);
            if sh >= CAPIT_SHARE {
                continue;
            }
            let regs: Vec<u32> = self.terr(x).clone();
            for r in regs {
                if self.w.rc[r as usize] < 4 {
                    self.occupy_sliver(me, r);
                    continue;
                }
                let [x0, y0, x1, y1] = self.cell_box(r as usize);
                for j in y0..=y1 {
                    for i in x0..=x1 {
                        let k = j * GW + i;
                        if self.w.reg[k] as u32 == r + 1 && self.ctrl_of(k) != me {
                            let z = self.occ_zone(r, me);
                            self.set_cell(k, z);
                        }
                    }
                }
            }
            self.g.capit.push(x);
            // its army lays down its arms
            let idx: Vec<usize> = (0..self.g.divs.len()).filter(|&i| self.g.divs[i].o == x).collect();
            self.remove_divs(idx);
            // nothing is left to fight: our fronts against it and its fronts against us are disbanded
            let ao = self.ao;
            self.ao = me;
            self.drop_dead_fronts(x);
            self.ao = x;
            self.drop_dead_fronts(me);
            self.ao = ao;
            self.dirty_ui = true;
            self.own_ver += 1;
            let s = format!("{}: капитуляция! Вся оставшаяся территория под вашим контролем — условия мира можно продиктовать на мирной конференции.", self.nm(x));
            self.add_log(s.clone());
            self.toast(s);
            return;
        }
    }

    // ---------------- daily economy ----------------
    pub fn day_tick(&mut self) {
        self.g.day += 1;
        if self.econ_ver != self.ctl_ver {
            self.zone_econ();
        }
        let me = self.g.player;
        if self.g.econ.is_empty() || self.g.budget.is_some() {
            self.econ_init_all();
        }
        self.research_init();
        // puppets in their overlord's unions; military access follows the wars of the day; the calls for help
        // fade after two months
        self.pup_unions();
        self.access_update();
        let day = self.g.day;
        self.g.calls.retain(|c| day - c[2] < 60);
        let ns = self.nations();
        for &o in &ns {
            let di = self.daily_inc(o);
            self.g.nat[o as usize].money += di;
            // the player's treasury never goes below zero: the state borrows instead (the budget deficit too)
            if o == me {
                if let Some(bd) = self.budget_daily() {
                    if let Some(Some(b)) = self.g.econ.get_mut(me as usize) {
                        if bd < 0.0 {
                            b.debt += -bd;
                        } else {
                            b.debt = (b.debt - bd * 0.5).max(0.0);
                        }
                    }
                }
                self.budget_cover();
            }
            let n = &mut self.g.nat[o as usize];
            n.stab += (65.0 - n.stab) * 0.004;
            if n.money < 0.0 {
                n.stab -= 0.15;
                n.army *= 0.998;
            }
            if o != me {
                n.army *= 1.0004;
            }
        }
        if self.g.day % 30 == 0 && !self.g.reps.is_empty() {
            for r in self.g.reps.iter_mut() {
                r.n -= 1;
            }
            let done: Vec<Rep> = self.g.reps.iter().filter(|r| r.n <= 0).cloned().collect();
            self.g.reps.retain(|r| r.n > 0);
            for r in done {
                if r.from == me || r.to == me {
                    let s = format!("Репарации {} → {} выплачены полностью.", self.nm(r.from), self.nm(r.to));
                    self.add_log(s.clone());
                    self.toast(s);
                }
            }
        }
        // occupation that no longer stands (the owner took it back, or the two are not at war any more):
        // the land simply gets its owner's colour again, with no occupation hatch left behind
        self.drop_stale_occupation();
        self.socc_clean();
        // puppets that lost all their land are no longer puppets
        let gone: Vec<u16> = self.g.pup.keys().copied().filter(|&p| self.terr(p).is_empty()).collect();
        for p in gone {
            self.g.pup.remove(&p);
        }
        // a month of every economy: production, demography (population now grows by births and deaths),
        // budgets, debt, prices and jobs (econ.rs)
        if self.g.day % 30 == 0 {
            self.econ_month_all();
            self.research_month();
        }
        for _ in 0..6 {
            if ns.is_empty() {
                break;
            }
            let i = (self.rand() * ns.len() as f64) as usize;
            self.ai_think(ns[i.min(ns.len() - 1)]);
        }
        if self.rand() < 0.004 {
            self.random_event();
        }
        if ns.len() == 1 {
            self.game_over = Some(true);
        }
        self.dirty_ui = true;
    }
    fn ai_think(&mut self, o: u16) {
        if o == self.g.player || self.ter[o as usize].is_empty() {
            return;
        }
        let inc = self.income(o);
        let n = &mut self.g.nat[o as usize];
        if n.money > inc * 0.06 {
            n.army *= 1.06;
            n.money -= inc * 0.04;
        }
    }
    fn random_event(&mut self) {
        let me = self.g.player;
        let k = (self.rand() * 5.0) as usize;
        let inc = self.income(me);
        let m = &mut self.g.nat[me as usize];
        let s = match k {
            0 => {
                m.money += inc * 0.02;
                "Найдено месторождение нефти!"
            }
            1 => {
                m.stab -= 7.0;
                "Массовые протесты в столице."
            }
            2 => {
                let t = self.ter[me as usize].clone();
                for r in t {
                    self.g.gdp[r as usize] *= 0.97;
                }
                self.recalc();
                "Мировой кризис ударил по экономике."
            }
            3 => {
                m.tech += 0.1;
                "Учёные совершили открытие."
            }
            _ => {
                m.army *= 0.96;
                "Стихийное бедствие."
            }
        };
        self.add_log(s.to_string());
    }

    // ---------------- player actions ----------------
    pub fn act(&mut self, a: &str, x: i64) {
        let me = self.g.player;
        match a {
            "rec" => {
                let c = self.rec_cost();
                let m = &mut self.g.nat[me as usize];
                m.money -= c;
                let add = (2000f64).max(m.army * 0.12);
                m.army += add;
                m.stab -= 1.5;
                self.add_log(format!("Мобилизовано {} солдат.", fmt_n(add)));
            }
            "inv" => {
                let c = self.inv_cost(x as usize);
                self.g.nat[me as usize].money -= c;
                self.g.gdp[x as usize] *= 1.08;
                self.recalc();
                let s = format!("Инвестиции: {}, ВВП +8%.", self.rn[x as usize]);
                self.add_log(s);
            }
            "tech" => {
                let c = self.tech_cost();
                let m = &mut self.g.nat[me as usize];
                m.money -= c;
                // a crash programme: the money goes into the research branches by their priorities
                self.research_grant(c);
                let s = format!("Наука: ${:.0} млн на ускорение исследований.", c);
                self.add_log(s);
            }
            "war" => {
                let x = x as u16;
                if self.is_pup_of(x, me) || self.g.war.contains(&x) {
                    return;
                }
                self.g.war.push(x);
                // demilitarised buffer zones with this nation stop existing: the war breaks the treaty
                let mut broke = false;
                for i in self.zone_cells(|z| z.k == 'b' && z.o == x) {
                    self.set_cell(i, 0);
                    broke = true;
                }
                if broke {
                    self.g.nat[me as usize].stab -= 3.0;
                    let s = format!("Буферная зона нарушена ({}).", self.nm(x));
                    self.add_log(s);
                    self.zone_full = true;
                }
                if !self.g.war_me.contains(&x) {
                    self.g.war_me.push(x);
                }
                self.g.war_t.insert(x, self.g.day);
                self.g.rel.insert(x, -100.0);
                self.g.nat[me as usize].stab -= 4.0;
                // the world will judge it, each nation by its own interests (standing.rs)
                self.note_aggression(me, x);
                // a war of its own (it may grow into a coalition), and the victim's military allies come to its aid
                self.g.wl.insert(x, x);
                self.call_allies(me, x);
                self.pup_follow_war(me, x);
                let s = format!("Вы объявили войну: {}!", self.nm(x));
                self.add_log(s);
                self.own_ver += 1;
            }
            "ally" => {
                let x = x as u16;
                if let Err(e) = self.will_deal(me, x) {
                    self.toast(e);
                    return;
                }
                // pragmatism: what it thinks of us (blocs, weight, wars, common enemies), and how strong we are
                let r = self.view_of(x, me).0 + self.rand() * 40.0 - 15.0 + if self.power(me) > self.power(x) { 15.0 } else { 0.0 };
                if r > 45.0 {
                    self.g.allies.push(x);
                    self.g.rel.insert(x, 80.0);
                    let s = format!("{} — ваш союзник!", self.nm(x));
                    self.add_log(s.clone());
                    self.toast(s);
                } else {
                    *self.g.rel.entry(x).or_insert(0.0) += 5.0;
                    let s = format!("{} отклоняет союз.", self.nm(x));
                    self.add_log(s.clone());
                    self.toast(s);
                }
            }
            "trade" => {
                let x = x as u16;
                if let Err(e) = self.will_deal(me, x) {
                    self.toast(e);
                    return;
                }
                let gg = self.income(x).min(self.income(me)) * 0.03;
                self.g.nat[me as usize].money += gg;
                self.g.nat[x as usize].money += gg * 0.5;
                *self.g.rel.entry(x).or_insert(0.0) += 10.0;
                let s = format!("Сделка · {}: +${}.", self.nm(x), fmt(gg));
                self.add_log(s.clone());
                self.toast(s);
            }
            "sanc" => {
                let x = x as u16;
                if self.is_pup_of(x, me) {
                    return;
                }
                let n = &mut self.g.nat[x as usize];
                n.money *= 0.85;
                n.stab -= 5.0;
                *self.g.rel.entry(x).or_insert(0.0) -= 30.0;
                self.g.allies.retain(|&y| y != x);
                let inc = self.income(me);
                self.g.nat[me as usize].money -= inc * 0.01;
                let s = format!("Санкции введены: {}.", self.nm(x));
                self.add_log(s.clone());
                self.toast(s);
            }
            "spy" => {
                let x = x as u16;
                let c = self.spy_cost();
                self.g.nat[me as usize].money -= c;
                let st = self.g.nat[x as usize].stab;
                // intelligence money makes a coup likelier (~+5 points per 0.1 % of GDP above the usual 0.15 %)
                let intel = self.bud(me).map(|b| b.spend.get(crate::econ::L_INTEL).copied().unwrap_or(0.15)).unwrap_or(0.15);
                if self.rand() < (100.0 - st) / 130.0 + (intel - 0.15) * 0.5 {
                    let n = &mut self.g.nat[x as usize];
                    n.stab -= 25.0;
                    n.army *= 0.7;
                    let s = format!("Переворот удался: {}!", self.nm(x));
                    self.add_log(s.clone());
                    self.toast(s);
                } else {
                    self.g.rel.insert(x, -80.0);
                    let s = format!("Агенты раскрыты: {}!", self.nm(x));
                    self.add_log(s.clone());
                    self.toast(s);
                }
            }
            // release a puppet: it stays an ally but is independent again
            "pupfree" => {
                let x = x as u16;
                if self.is_pup_of(x, me) {
                    self.g.pup.remove(&x);
                    let s = format!("{} получает независимость.", self.nm(x));
                    self.add_log(s.clone());
                    self.toast(s);
                }
            }
            // annex a puppet outright (costs money)
            "pupannex" => {
                let x = x as u16;
                if self.is_pup_of(x, me) {
                    let c = self.pup_annex_cost(x);
                    if self.g.nat[me as usize].money < c {
                        self.toast("Недостаточно средств");
                        return;
                    }
                    self.g.nat[me as usize].money -= c;
                    for r in self.terr(x).clone() {
                        self.occ_clear_region(r);
                        self.g.owner[r as usize] = me;
                    }
                    self.g.pup.remove(&x);
                    self.g.allies.retain(|&a| a != x);
                    self.g.reps.retain(|r| r.from != x && r.to != x);
                    self.recalc();
                    self.zone_full = true;
                    self.own_ver += 1;
                    let s = format!("{} аннексирована.", self.nm(x));
                    self.add_log(s.clone());
                    self.toast(s);
                }
            }
            _ => {}
        }
        self.dirty_ui = true;
    }
    pub fn pup_annex_cost(&self, x: u16) -> f64 {
        self.gross_daily(x) * 30.0 * 6.0 + 10.0
    }

    pub fn rel_str(&self, o: u16) -> &'static str {
        let r = self.g.rel.get(&o).copied().unwrap_or(0.0);
        if self.is_pup_of(o, self.g.player) {
            "Марионетка"
        } else if self.g.allies.contains(&o) {
            "Союзник"
        } else if self.g.war.contains(&o) {
            "Война"
        } else if r > 30.0 {
            "Дружба"
        } else if r < -30.0 {
            "Враждебность"
        } else {
            "Нейтралитет"
        }
    }

    // ================= OCCUPATION =================
    #[inline]
    pub fn reg(&self, i: usize) -> u16 {
        self.w.reg[i]
    }
    #[inline]
    pub fn ctrl_of(&self, i: usize) -> u16 {
        let z = self.ctl[i];
        if z != 0 {
            self.g.zones[z as usize - 1].o
        } else {
            self.g.owner[self.w.reg[i] as usize - 1]
        }
    }
    pub fn set_cell(&mut self, i: usize, z: u16) {
        let o = self.ctl[i];
        if o == z {
            return;
        }
        if o != 0 {
            self.g.zones[o as usize - 1].c -= 1;
        }
        if z != 0 {
            self.g.zones[z as usize - 1].c += 1;
        }
        self.ctl[i] = z;
        self.ctl_ver += 1;
        if self.clog.len() >= 400_000 {
            self.clog_base += self.clog.len() as u64;
            self.clog.clear();
        }
        self.clog.push(i as u32);
        if z != 0 && *DBG_NOWAR.get_or_init(|| std::env::var("DBG_NOWAR").is_ok()) {
            let zz = &self.g.zones[z as usize - 1];
            let own = self.g.owner[zz.r as usize];
            if zz.k == 'o' && !self.at_war(zz.o, own) {
                eprintln!("NOWAR zone o {} on {} h{}\n{}", self.nm(zz.o), self.nm(own), self.g.hour, std::backtrace::Backtrace::force_capture().to_string().lines().filter(|l| l.contains("Sim>::")).take(6).collect::<Vec<_>>().join("\n"));
            }
        }
        if let Some(w) = DBG_CELL.get() {
            if *w == i {
                eprintln!("CELL {} -> zone {} (o {:?}) h{}\n{}", i, z, if z != 0 { Some(self.g.zones[z as usize - 1].o) } else { None }, self.g.hour, std::backtrace::Backtrace::force_capture().to_string().lines().filter(|l| l.contains("geopolit") || l.contains("sim::") || l.contains("front::") || l.contains("ai::")).take(14).collect::<Vec<_>>().join("\n"));
            }
        }
        let rg = self.w.reg[i];
        if rg != 0 {
            // dirty cell box per region: zone textures are recomputed only around it
            let (ci, cj) = (i % GW, i / GW);
            let e = self.chr.entry(rg as u32 - 1).or_insert([ci, cj, ci, cj]);
            e[0] = e[0].min(ci);
            e[1] = e[1].min(cj);
            e[2] = e[2].max(ci);
            e[3] = e[3].max(cj);
        }
    }
    // cell inside a demilitarised buffer zone (no troops may enter, nobody captures it)
    #[inline]
    pub fn is_buf(&self, i: usize) -> bool {
        let z = self.ctl[i];
        z != 0 && self.g.zones[z as usize - 1].k == 'b'
    }
    // the zone a cell taken by o goes to: o's occupation of that region — or none (the land is liberated and goes
    // back to its owner) when o took it from a third nation holding land of somebody o is not at war with
    pub fn occ_zone(&mut self, r: u32, o: u16) -> u16 {
        let own = self.g.owner[r as usize];
        if own != o && !self.at_war(o, own) {
            return 0;
        }
        self.zone_for(r, o)
    }
    pub fn zone_for(&mut self, r: u32, o: u16) -> u16 {
        if let Some(&id) = self.zk.get(&(r, o)) {
            return id;
        }
        self.g.zones.push(Zone { r, o, k: 'o', c: 0, n: String::new(), m: 0, g: 0 });
        let id = self.g.zones.len() as u16;
        self.zk.insert((r, o), id);
        id
    }
    pub fn cap_cell(&mut self, me: u16, i: usize) -> bool {
        if let Some(l) = self.caplog.as_mut() {
            l.push(i as u32);
        }
        let rg = self.w.reg[i];
        if rg == 0 {
            return false;
        }
        let r = rg as u32 - 1;
        let own = self.g.owner[r as usize];
        let c = self.ctrl_of(i);
        if c == me || self.is_buf(i) {
            return false;
        }
        if own == me {
            self.set_cell(i, 0);
            return true;
        }
        if !self.at_war(me, c) {
            return false;
        }
        let z = self.occ_zone(r, me);
        self.set_cell(i, z);
        true
    }
    pub fn occ_paint(&mut self, me: u16, x: f32, y: f32, ry: f32) {
        let x = ((x % MW) + MW) % MW;
        let cx = x * GW as f32 / MW;
        let cy = y * GH as f32 / MH;
        let mut found = false;
        for (b, bo) in self.dbl.iter_mut() {
            if *bo != me {
                continue;
            }
            if cx > b[0] - 24.0 && cx < b[2] + 24.0 && cy > b[1] - 24.0 && cy < b[3] + 24.0 && b[2] - b[0] < 120.0 && b[3] - b[1] < 120.0 {
                b[0] = b[0].min(cx);
                b[1] = b[1].min(cy);
                b[2] = b[2].max(cx);
                b[3] = b[3].max(cy);
                found = true;
                break;
            }
        }
        if !found {
            self.dbl.push(([cx, cy, cx, cy], me));
        }
        let rx = ry / ((90.0 - y / MH * 180.0) * std::f32::consts::PI / 180.0).cos().max(0.2);
        let j0 = ((cy - ry).floor() as i32).max(0);
        let j1 = ((cy + ry).ceil() as i32).min(GH as i32 - 1);
        for j in j0..=j1 {
            let dy = (j as f32 + 0.5 - cy) / ry;
            if dy * dy > 1.0 {
                continue;
            }
            let hw = rx * (1.0 - dy * dy).sqrt();
            for ii in (cx - hw).floor() as i32..=(cx + hw).ceil() as i32 {
                let i = j as usize * GW + (ii.rem_euclid(GW as i32)) as usize;
                let rg = self.w.reg[i];
                if rg == 0 {
                    continue;
                }
                let r = rg as u32 - 1;
                let own = self.g.owner[r as usize];
                let c = self.ctrl_of(i);
                if c == me {
                    continue;
                }
                // only land of a nation we are at war with changes hands (also our own province back from an
                // enemy): a part annexed by someone at peace with us stays theirs
                if !self.at_war(me, c) {
                    continue;
                }
                if own == me {
                    self.set_cell(i, 0);
                    continue;
                }
                let z = self.occ_zone(r, me);
                self.set_cell(i, z);
            }
        }
    }
    pub fn occ_trail(&mut self, me: u16, ax: f32, ay: f32, bx: f32, by: f32, di: Option<usize>) {
        let l = ((bx - ax).hypot(by - ay)) * GW as f32 / MW;
        let n = ((l / 0.6).ceil() as i32).max(1);
        let (s0, sd) = match di {
            Some(i) => (self.g.divs[i].dist, self.g.divs[i].id as f32 * 7.13),
            None => (0.0, 0.0),
        };
        for k in 1..=n {
            let t = (s0 + l * k as f32 / n as f32) / 5.0;
            // a wide band with a gently wavy edge (long, low waves, no blotches): neighbouring divisions' bands
            // merge into one front line moving forward instead of separate fingers
            let ry = 1.7 + 0.3 * (t * 0.55 + sd).sin() + 0.15 * (t * 1.3 + sd * 1.7).sin();
            let f = k as f32 / n as f32;
            self.occ_paint(me, ax + (bx - ax) * f, ay + (by - ay) * f, ry.max(1.2));
        }
        if let Some(i) = di {
            self.g.divs[i].dist = s0 + l;
        }
    }
    pub fn cell_box(&self, r: usize) -> [usize; 4] {
        let b = self.w.bb(r);
        let x0 = ((b[0] * GW as f32 / MW).floor() as i32 - 1).max(0) as usize;
        let x1 = ((b[2] * GW as f32 / MW).ceil() as i32 + 1).min(GW as i32 - 1) as usize;
        let y0 = ((b[1] * GH as f32 / MH).floor() as i32 - 1).max(0) as usize;
        let y1 = ((b[3] * GH as f32 / MH).ceil() as i32 + 1).min(GH as i32 - 1) as usize;
        [x0, y0, x1, y1]
    }
    // cells held by zones matching `f`, in map order: only the zones' own regions are scanned, never the whole
    // map (a peace treaty or a declaration of war used to walk all 8 million cells and stall the game)
    pub fn zone_cells(&self, f: impl Fn(&Zone) -> bool) -> Vec<usize> {
        let mut out = Vec::new();
        for (zi, z) in self.g.zones.iter().enumerate() {
            if z.c == 0 || !f(z) {
                continue;
            }
            let zid = zi as u16 + 1;
            let [x0, y0, x1, y1] = self.cell_box(z.r as usize);
            for j in y0..=y1 {
                for i in j * GW + x0..=j * GW + x1 {
                    if self.ctl[i] == zid {
                        out.push(i);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
    pub fn occ_clear_region(&mut self, r: u32) {
        let [x0, y0, x1, y1] = self.cell_box(r as usize);
        for j in y0..=y1 {
            for i in j * GW + x0..=j * GW + x1 {
                if self.ctl[i] != 0 && self.w.reg[i] as u32 == r + 1 {
                    self.set_cell(i, 0);
                }
            }
        }
    }
    pub fn occ_smooth(&mut self, me: u16) {
        let l = std::mem::take(&mut self.dbl);
        for (b, o) in l {
            if o == me {
                self.occ_smooth_box(me, b);
            } else {
                self.dbl.push((b, o));
            }
        }
    }
    fn mine(&self, me: u16, i: usize) -> bool {
        self.w.reg[i] != 0 && self.ctrl_of(i) == me
    }
    // what the cells of a box (with a 2-cell margin) are to `me`, once per pass: land, ours, enemy (a nation
    // `me` fights), ours under occupation; the neighbourhood tests then read these instead of resolving the
    // owner of every neighbour again
    fn smooth_maps(&self, me: u16, war: &[bool], ex0: usize, ey0: usize, ew: usize, eh: usize) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
        let n = ew * eh;
        let (mut land, mut mine, mut cand, mut zm) = (vec![0u8; n], vec![0u8; n], vec![0u8; n], vec![0u8; n]);
        for j in 0..eh {
            let row = (ey0 + j) * GW + ex0;
            for i in 0..ew {
                let k = row + i;
                if self.w.reg[k] == 0 {
                    continue;
                }
                let li = j * ew + i;
                land[li] = 1;
                let c = self.ctrl_of(k);
                if c == me {
                    mine[li] = 1;
                    if self.ctl[k] != 0 {
                        zm[li] = 1;
                    }
                } else if war.get(c as usize).copied().unwrap_or(false) {
                    cand[li] = 1;
                }
            }
        }
        (land, mine, cand, zm)
    }
    pub fn occ_smooth_box(&mut self, me: u16, db: [f32; 4]) {
        let mg = 14;
        let x0 = ((db[0].floor() as i32) - mg).max(2) as usize;
        let y0 = ((db[1].floor() as i32) - mg).max(2) as usize;
        let x1 = ((db[2].ceil() as i32) + mg).min(GW as i32 - 3) as usize;
        let y1 = ((db[3].ceil() as i32) + mg).min(GH as i32 - 3) as usize;
        if x1 < x0 || y1 < y0 {
            return;
        }
        // whom `me` fights, once for the whole box
        let war: Vec<bool> = (0..self.w.nations.len() as u16).map(|n| n != me && self.at_war(me, n)).collect();
        let (ex0, ey0) = (x0 - 2, y0 - 2);
        let (ew, eh) = (x1 - x0 + 5, y1 - y0 + 5);
        let li = |i: usize, j: usize| (j - ey0) * ew + (i - ex0);
        // the maps are built once; a cell taken becomes ours in them at once
        let (land, mut mine, mut cand, mut zm) = self.smooth_maps(me, &war, ex0, ey0, ew, eh);
        let take = |s: &mut Self, k: usize, mine: &mut Vec<u8>, cand: &mut Vec<u8>, zm: &mut Vec<u8>| {
            let r = s.w.reg[k] as u32 - 1;
            if s.g.owner[r as usize] == me {
                s.set_cell(k, 0);
            } else {
                let z = s.occ_zone(r, me);
                s.set_cell(k, z);
            }
            let c = ((k / GW) - ey0) * ew + (k % GW - ex0);
            mine[c] = 1;
            cand[c] = 0;
            zm[c] = (s.ctl[k] != 0) as u8;
        };
        // enemy cells mostly surrounded by ours (5 of 8 neighbours, one of them occupied land) are taken
        for _pass in 0..2 {
            let mut fl = Vec::new();
            for j in y0..=y1 {
                for i in x0..=x1 {
                    let c = li(i, j);
                    if cand[c] == 0 {
                        continue;
                    }
                    let (mut m, mut z) = (0, 0);
                    for (di, dj) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                        let q = li((i as i64 + di) as usize, (j as i64 + dj) as usize);
                        m += mine[q] as u32;
                        z += zm[q] as u32;
                    }
                    if m >= 5 && z > 0 {
                        fl.push(j * GW + i);
                    }
                }
            }
            if fl.is_empty() {
                break;
            }
            for k in fl {
                take(self, k, &mut mine, &mut cand, &mut zm);
            }
        }
        // thin strips (2-3 cells) of enemy land left between two pieces we hold close up: a cell whose 5x5
        // neighbourhood is mostly ours is taken (the window sums come from summed-area tables)
        for _pass in 0..2 {
            let sw = ew + 1;
            let mut sl = vec![0u32; sw * (eh + 1)];
            let mut sm = vec![0u32; sw * (eh + 1)];
            for j in 0..eh {
                for i in 0..ew {
                    let c = j * ew + i;
                    let o = (j + 1) * sw + i + 1;
                    sl[o] = land[c] as u32 + sl[o - 1] + sl[o - sw] - sl[o - sw - 1];
                    sm[o] = mine[c] as u32 + sm[o - 1] + sm[o - sw] - sm[o - sw - 1];
                }
            }
            let win = |t: &[u32], ci: usize, cj: usize| -> u32 {
                // the 5x5 window centred on local cell (ci, cj)
                let (a0, b0, a1, b1) = (ci - 2, cj - 2, ci + 3, cj + 3);
                t[b1 * sw + a1] + t[b0 * sw + a0] - t[b0 * sw + a1] - t[b1 * sw + a0]
            };
            let mut fl = Vec::new();
            for j in y0..=y1 {
                for i in x0..=x1 {
                    let (ci, cj) = (i - ex0, j - ey0);
                    let c = cj * ew + ci;
                    if cand[c] == 0 {
                        continue;
                    }
                    let l = win(&sl, ci, cj) - land[c] as u32;
                    let m = win(&sm, ci, cj) - mine[c] as u32;
                    if l >= 8 && m * 100 >= l * 60 {
                        fl.push(j * GW + i);
                    }
                }
            }
            if fl.is_empty() {
                break;
            }
            for k in fl {
                take(self, k, &mut mine, &mut cand, &mut zm);
            }
        }
        // small pockets of enemy land closed in by ours and by our occupation
        let w = x1 - x0 + 1;
        let h = y1 - y0 + 1;
        let mut vis = vec![0u8; w * h];
        let mut q: Vec<usize> = Vec::new();
        let g = GW as isize;
        for j in y0..=y1 {
            for i in x0..=x1 {
                let lv = (j - y0) * w + (i - x0);
                let k = j * GW + i;
                if vis[lv] != 0 || cand[li(i, j)] == 0 {
                    continue;
                }
                let (mut ok, mut zn, mut on) = (true, 0, 0);
                q.clear();
                q.push(k);
                vis[lv] = 1;
                let mut h2 = 0;
                while h2 < q.len() {
                    let c = q[h2];
                    h2 += 1;
                    let (ci, cj) = (c % GW, c / GW);
                    if ci <= x0 || ci >= x1 || cj <= y0 || cj >= y1 {
                        ok = false;
                    }
                    // big areas are walked to the end (so no leftover piece looks like a small pocket) but not taken
                    if q.len() > crate::world::area_cells(1500) {
                        ok = false;
                    }
                    for o in [-g, g, -1, 1] {
                        let n2 = (c as isize + o) as usize;
                        let (ni, nj) = (n2 % GW, n2 / GW);
                        if ni < x0 || ni > x1 || nj < y0 || nj > y1 {
                            continue;
                        }
                        let nl = (nj - y0) * w + (ni - x0);
                        if vis[nl] != 0 {
                            continue;
                        }
                        let e = li(ni, nj);
                        if cand[e] != 0 {
                            vis[nl] = 1;
                            q.push(n2);
                        } else if land[e] != 0 && mine[e] == 0 {
                            ok = false;
                        } else if land[e] != 0 {
                            if self.ctl[n2] != 0 {
                                zn += 1;
                            } else {
                                on += 1;
                            }
                        }
                    }
                }
                if ok && zn >= 3 && zn >= on {
                    let cells: Vec<u32> = q.iter().map(|&c| c as u32).collect();
                    self.queue_pocket(me, cells);
                }
            }
        }
    }
    pub fn queue_pocket(&mut self, me: u16, cells: Vec<u32>) {
        let mut set: HashMap<u32, i32> = HashMap::with_capacity(cells.len());
        for &c in &cells {
            set.insert(c, -1);
        }
        let mut order = Vec::with_capacity(cells.len());
        let mut fr: Vec<u32> = Vec::new();
        let g = GW as i64;
        for &c in &cells {
            for o in [-1i64, 1, -g, g] {
                let n = (c as i64 + o) as u32;
                if !set.contains_key(&n) && self.mine(me, n as usize) {
                    set.insert(c, 0);
                    fr.push(c);
                    break;
                }
            }
        }
        let mut h = 0;
        let mut dist: Vec<u16> = Vec::with_capacity(cells.len());
        while h < fr.len() {
            let c = fr[h];
            h += 1;
            let d = set[&c];
            order.push(c);
            dist.push(d.max(0) as u16);
            for o in [-1i64, 1, -g, g] {
                let n = (c as i64 + o) as u32;
                if set.get(&n) == Some(&-1) {
                    set.insert(n, d + 1);
                    fr.push(n);
                }
            }
        }
        let maxd = dist.last().copied().unwrap_or(0);
        for &c in &cells {
            if set[&c] == -1 {
                order.push(c);
                dist.push(maxd + 1);
            }
        }
        // the wave crosses the pocket at a steady visual pace: bigger pockets take a bit longer
        let dur = (1200.0 + (maxd as f64 + 1.0) * 70.0).clamp(1500.0, 5000.0);
        // enemy divisions caught inside surrender
        self.pocket_divs(me, &order);
        self.anq.push(Pocket { me, c: order, d: dist, i: 0, t0: self.now_ms, dur });
    }
    pub fn step_pockets(&mut self) {
        let now = self.now_ms;
        let mut anq = std::mem::take(&mut self.anq);
        for a in anq.iter_mut() {
            let n = a.c.len();
            let t = ((now - a.t0) / a.dur).clamp(0.0, 1.0);
            // smoothstep: the ring tightens softly at the start, quickly in the middle, softly at the end
            let e = t * t * (3.0 - 2.0 * t);
            let maxd = a.d.last().copied().unwrap_or(0) as f64 + 1.0;
            let radius = if t >= 1.0 { f64::MAX } else { e * maxd };
            while a.i < n && (a.d[a.i] as f64) <= radius {
                let k = a.c[a.i] as usize;
                a.i += 1;
                let rg = self.w.reg[k];
                if rg == 0 {
                    continue;
                }
                let r = rg as u32 - 1;
                let c = self.ctrl_of(k);
                if c == a.me {
                    continue;
                }
                if !self.at_war(a.me, c) {
                    continue;
                }
                if self.g.owner[r as usize] == a.me {
                    self.set_cell(k, 0);
                } else {
                    let z = self.occ_zone(r, a.me);
                    self.set_cell(k, z);
                }
            }
        }
        anq.retain(|a| a.i < a.c.len());
        anq.extend(std::mem::take(&mut self.anq));
        self.anq = anq;
    }
    pub fn zone_econ(&mut self) {
        let nn = self.w.nations.len();
        self.zi = vec![0.0; nn];
        self.zp = vec![0.0; nn];
        for z in &self.g.zones {
            let rc = self.w.rc[z.r as usize];
            if z.c == 0 || rc == 0 {
                continue;
            }
            let own = self.g.owner[z.r as usize];
            if own == z.o {
                continue;
            }
            let sh = (z.c as f64 / rc as f64).min(1.0);
            let gg = self.g.gdp[z.r as usize] * sh;
            let p = self.g.pop[z.r as usize] * sh;
            self.zi[own as usize] -= gg;
            self.zi[z.o as usize] += gg;
            self.zp[own as usize] -= p;
            self.zp[z.o as usize] += p;
        }
        self.econ_ver = self.ctl_ver;
    }
    pub fn drop_stale_occupation(&mut self) {
        self.socc_clean();
        let stale: Vec<(usize, u32)> = self
            .g
            .zones
            .iter()
            .enumerate()
            .filter(|(_, z)| {
                let own = self.g.owner[z.r as usize];
                z.c > 0 && ((z.k == 'o' && (z.o == own || !self.at_war(z.o, own))) || (z.k == 'a' && z.o == own))
            })
            .map(|(i, z)| (i, z.r))
            .collect();
        if stale.is_empty() {
            return;
        }
        for (i, r) in stale {
            let id = (i + 1) as u16;
            let [x0, y0, x1, y1] = self.cell_box(r as usize);
            for j in y0..=y1 {
                for k in j * GW + x0..=j * GW + x1 {
                    if self.ctl[k] == id {
                        self.set_cell(k, 0);
                    }
                }
            }
        }
        self.zone_econ();
        self.zone_full = true;
        self.own_ver += 1;
    }
    pub fn region_zoned(&self, r: u32) -> bool {
        self.g.zones.iter().any(|z| z.r == r && z.c > 0)
    }
    pub fn zone_sum(&self, r: u32) -> u32 {
        self.g.zones.iter().filter(|z| z.r == r).map(|z| z.c).sum()
    }
    pub fn occ_init_game(&mut self) {
        self.ctl.iter_mut().for_each(|c| *c = 0);
        self.zk.clear();
        for z in self.g.zones.iter_mut() {
            z.c = 0;
        }
        for (i, z) in self.g.zones.iter().enumerate() {
            if z.k == 'o' {
                self.zk.insert((z.r, z.o), i as u16 + 1);
            }
        }
        let a = std::mem::take(&mut self.g.ctl);
        // the grid it was saved on (older saves: 4096 x 2048)
        let (sw, sh) = if self.g.grid[0] > 0 { (self.g.grid[0] as usize, self.g.grid[1] as usize) } else { (4096, 2048) };
        let mut src = vec![0u16; sw * sh];
        let mut k = 0;
        while k + 2 < a.len() {
            let (s, n, v) = (a[k] as usize, a[k + 1] as usize, a[k + 2] as u16);
            k += 3;
            if v == 0 || v as usize > self.g.zones.len() {
                continue;
            }
            for i in s..(s + n).min(src.len()) {
                src[i] = v;
            }
        }
        let grid = if (sw, sh) == (GW, GH) { src } else { crate::world::resample(&src, sw, sh, GW, GH) };
        for (i, &v) in grid.iter().enumerate() {
            // a resampled cell keeps its zone only inside the zone's own province
            if v != 0 && (self.g.grid[0] as usize == GW || self.w.reg[i] as u32 == self.g.zones[v as usize - 1].r + 1) {
                self.ctl[i] = v;
                self.g.zones[v as usize - 1].c += 1;
            }
        }
        self.g.grid = [GW as u32, GH as u32];
        for (k, v) in self.g.rn.clone() {
            if (k as usize) < self.rn.len() {
                self.rn[k as usize] = v;
            }
        }
        self.drop_stray_occ();
        self.ctl_ver += 1;
        self.zone_econ();
        self.chr.clear();
    }
    // occupied specks cut off from all of the occupier's land (islands taken as "holes" by older versions)
    pub fn drop_stray_occ(&mut self) {
        let mut seen = vec![false; GW * GH];
        let g = GW as isize;
        let offs8 = [-g - 1, -g, -g + 1, -1, 1, g - 1, g, g + 1];
        let mut st: Vec<usize> = Vec::new();
        for s in GW..GW * (GH - 1) {
            let z = self.ctl[s];
            if seen[s] || z == 0 || self.g.zones[z as usize - 1].k != 'o' {
                continue;
            }
            let o = self.g.zones[z as usize - 1].o;
            let mut comp = vec![s];
            st.clear();
            st.push(s);
            seen[s] = true;
            let (mut anchored, mut land_e, mut water_e) = (false, 0u32, 0u32);
            while let Some(k) = st.pop() {
                let x = k % GW;
                for &d in &offs8 {
                    let n = (k as isize + d) as usize;
                    if n < GW || n >= GW * (GH - 1) || x == 0 || x == GW - 1 {
                        anchored = true;
                        continue;
                    }
                    if self.w.reg[n] == 0 {
                        water_e += 1;
                        continue;
                    }
                    if self.ctrl_of(n) != o {
                        land_e += 1;
                        continue;
                    }
                    let zn = self.ctl[n];
                    if zn == 0 || self.g.zones[zn as usize - 1].k != 'o' {
                        anchored = true;
                    }
                    if !seen[n] {
                        seen[n] = true;
                        st.push(n);
                        comp.push(n);
                    }
                }
            }
            if !anchored && comp.len() <= 300 && water_e >= land_e {
                for k in comp {
                    self.set_cell(k, 0);
                }
            }
        }
    }
    pub fn occ_rle(&self) -> Vec<u32> {
        let mut o = Vec::new();
        let mut i = 0;
        let n = self.ctl.len();
        while i < n {
            let v = self.ctl[i];
            if v == 0 {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while j < n && self.ctl[j] == v {
                j += 1;
            }
            o.extend_from_slice(&[i as u32, (j - i) as u32, v as u32]);
            i = j;
        }
        o
    }
    pub fn region_at(&self, x: f32, y: f32) -> i64 {
        let x = ((x % MW) + MW) % MW;
        let j = ((y * GH as f32 / MH) as i32).clamp(0, GH as i32 - 1) as usize;
        let i = ((x * GW as f32 / MW) as i32).min(GW as i32 - 1).max(0) as usize;
        let v = self.w.reg[j * GW + i];
        if v != 0 {
            v as i64 - 1
        } else {
            -1
        }
    }
    pub fn cell_at(&self, x: f32, y: f32) -> usize {
        let x = ((x % MW) + MW) % MW;
        let j = ((y * GH as f32 / MH) as i32).clamp(0, GH as i32 - 1) as usize;
        let i = ((x * GW as f32 / MW) as i32).clamp(0, GW as i32 - 1) as usize;
        j * GW + i
    }

    pub fn save_json(&mut self) -> String {
        self.g.ctl = self.occ_rle();
        self.g.grid = [GW as u32, GH as u32];
        let s = serde_json::to_string(&self.g).unwrap_or_default();
        self.g.ctl.clear();
        s
    }
    pub fn load_json(&mut self, s: &str) -> bool {
        match serde_json::from_str::<Game>(s) {
            Ok(g) => {
                if g.owner.len() != self.w.nreg() {
                    return false;
                }
                self.g = g;
                self.start_game();
                true
            }
            Err(_) => false,
        }
    }

    // dynamic capitals (star follows the nation's remaining cities)
    pub fn cap_update(&mut self) {
        let key = (self.ctl_ver, self.rcn);
        if key == self.cap_key {
            return;
        }
        self.cap_key = key;
        let n = self.w.cities.len();
        if self.caps.len() != n {
            self.caps = vec![CityState { k: -1, on: i32::MIN, ctl: -1, cap: false }; n];
        }
        for (i, c) in self.w.cities.iter().enumerate() {
            let k = self.cell_at(c.x, c.y);
            let st = &mut self.caps[i];
            st.k = if self.w.reg[k] != 0 { k as i64 } else { -1 };
            if st.on == i32::MIN {
                st.on = if st.k >= 0 { self.w.regions[self.w.reg[k] as usize - 1].nat as i32 } else { -1 };
            }
            st.cap = false;
        }
        for i in 0..n {
            let k = self.caps[i].k;
            self.caps[i].ctl = if k >= 0 { self.ctrl_of(k as usize) as i32 } else { -1 };
        }
        let mut done = HashSet::new();
        for (i, c) in self.w.cities.iter().enumerate() {
            let s = &self.caps[i];
            if c.cap && s.ctl == s.on && s.on >= 0 && !done.contains(&s.on) {
                done.insert(s.on);
                self.caps[i].cap = true;
            }
        }
        for i in 0..n {
            let s = self.caps[i].clone();
            if s.ctl >= 0 && !done.contains(&s.ctl) && s.on == s.ctl && !self.ter[s.ctl as usize].is_empty() {
                done.insert(s.ctl);
                self.caps[i].cap = true;
            }
        }
    }
}

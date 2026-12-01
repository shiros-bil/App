// Peace conference: paint occupied cells into treaty items (new region / join region), then sign.
use crate::sim::{fmt, fmt_n, Sim, Zone};
use crate::world::{GH, GW};
use std::collections::{BTreeMap, HashMap};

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
}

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
        let mut av = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (GW, GH, 0, 0);
        for i in self.zone_cells(|zz| zz.k == 'o' && zz.o == me && self.g.owner[zz.r as usize] == x) {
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
        self.pc = Some(Peace { x, av, ps: vec![0; GW * GH], avs, x0, y0, x1, y1, bbox, items: vec![], tool: "brush".into(), br: 4.0, ver: 1, hi_ver: 0, cam: [0.0, 0.0, 1.0], cam_init: false, puppet: false, rep_step: 0, rep_n: 6, dirty: None, last: None, inc: None, pr_up: false });
        self.dirty_ui = true;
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
        });
        self.dirty_ui = true;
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
            format!("Нет оккупированных земель ({}). Можно подписать белый мир.", self.nm(pc.x))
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
        serde_json::json!({
            "x": pc.x, "me": me, "meName": self.nm(me), "xName": self.nm(pc.x),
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
        // the enemy only signs terms that match how the war went
        if let Some(pc) = self.pc.as_ref() {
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
        self.ao = me;
        // the enemy's occupation of our land ends with the war
        for i in self.zone_cells(|zz| zz.k == 'o' && zz.o == x && self.g.owner[zz.r as usize] == me) {
            self.set_cell(i, 0);
        }
        self.g.socc.retain(|&r, o| !(*o == x && self.g.owner[r as usize] == me));
        self.g.truce.push([me as i64, x as i64, self.g.day + 720]);
        self.ai.asked.remove(&x);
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
        // occupied slivers of the defeated nation: kept if the land around them is now ours
        let sl: Vec<u32> = self.g.socc.iter().filter(|(&r, &o)| o == me && self.g.owner[r as usize] == x).map(|(&r, _)| r).collect();
        for r in sl {
            if self.sliver_surrounded(me, r) {
                self.g.owner[r as usize] = me;
                self.occ_clear_region(r);
            }
            self.g.socc.remove(&r);
        }
        self.g.war.retain(|&w| w != x);
        let mut extra: Vec<String> = Vec::new();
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
        self.g.capit.retain(|&w| w != x);
        self.g.war_me.retain(|&w| w != x);
        self.g.war_t.remove(&x);
        self.socc_clean();
        self.drop_dead_fronts(x);
        self.g.rel.insert(x, if self.is_pup_of(x, me) { 100.0 } else { -20.0 });
        // the enemy's fronts against us are disbanded as well
        self.ao = x;
        self.drop_dead_fronts(me);
        self.drop_stale_occupation();
        self.ao = me;
        // the war is over: both sides' troops on land that is not their own (also a new puppet's) go home
        self.divs_home(me, x);
        self.divs_home(x, me);
        let word = if got % 10 == 1 && got % 100 != 11 {
            "территория"
        } else if (2..=4).contains(&(got % 10)) && !(10..20).contains(&(got % 100)) {
            "территории"
        } else {
            "территорий"
        };
        let mut s = if got > 0 { format!("Мирный договор — {}: присоединено {} {}", self.nm(x), got, word) } else if extra.is_empty() { format!("Мирный договор — {} (белый мир)", self.nm(x)) } else { format!("Мирный договор — {}", self.nm(x)) };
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
        if pc.av.is_empty() {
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
                if pc.avs[c] {
                    d[j * w + i] = pc.ps[c].min(250) + 1;
                }
            }
        }
        Some((bx, full, [a0 - pc.x0, b0 - pc.y0, w, h], d))
    }
}

pub fn _unused(_: HashMap<u8, u8>) {}

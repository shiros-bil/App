// Fronts (by nation border), offensive plans (target area + lanes), front coverage (no gaps), spearheads.
use crate::sim::{Front, Sim};
use crate::topo::{MH, MW};
use crate::world::{GH, GW};
use std::collections::{HashMap, HashSet};

pub struct Cfg {
    pub plan_full_ticks: i64,
    pub sector_len: f32,
    pub cover_h: i64,
    pub cover_safety_h: i64,
    pub arrive_dist: f32,
    pub plan_gap: f32,
    pub min_spacing: f32,
    pub hold_slack: f32,
    pub hold_back: f32,
}
pub const CFG: Cfg = Cfg {
    plan_full_ticks: 24,
    sector_len: 1.6,
    cover_h: 6,
    cover_safety_h: 48,
    arrive_dist: 0.35,
    plan_gap: 0.2,
    min_spacing: 0.7,
    hold_slack: 0.6,
    hold_back: 0.6,
};

pub struct Area {
    pub cells: Vec<u32>,
    pub t: Vec<f32>,
    pub set: HashSet<u32>,
    pub ix: HashMap<u32, u32>,
    pub nd: usize,
    pub tot: Vec<i32>,
    pub tot_n: usize,
    // time of the last full pass over the area (once a day, the rest from the change log)
    pub lv_h: i64,
    pub left: usize,
    pub fr: Vec<u8>,
    pub in_l: Vec<u32>,
    pub gen: u32,
    // still to be taken (per cell), how many per lane, frontier candidates, change-log position, owners version
    pub lf: Vec<u8>,
    pub rem: Vec<i32>,
    pub fl: Vec<u32>,
    pub seq: u64,
    pub ov: u64,
}

#[derive(Clone)]
pub struct CoverSlot {
    pub p: [f32; 2],
    pub pr: f32,
    pub res: bool,
    pub ech: bool,
    pub d: u32,
    pub state: u8, // 0 ok 1 move 2 gap 3 open
}

const MSQ: [&[usize]; 16] = [&[], &[3, 0], &[0, 1], &[3, 1], &[1, 2], &[3, 0, 1, 2], &[0, 2], &[3, 2], &[2, 3], &[0, 2], &[0, 1, 2, 3], &[1, 2], &[1, 3], &[0, 1], &[3, 0], &[]];

pub fn pl_len(p: &[[f32; 2]], gap: f32) -> Vec<f32> {
    let mut c = vec![0f32];
    for i in 1..p.len() {
        let d = (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
        c.push(c[i - 1] + if gap > 0.0 && d > gap { 0.0 } else { d });
    }
    c
}
pub fn pl_at(p: &[[f32; 2]], c: &[f32], t: f32) -> [f32; 2] {
    if p.len() < 2 {
        return p[0];
    }
    let l = c[c.len() - 1] * t;
    let mut i = 1;
    while i < c.len() - 1 && c[i] < l {
        i += 1;
    }
    let s = if c[i] - c[i - 1] != 0.0 { c[i] - c[i - 1] } else { 1.0 };
    let f = (l - c[i - 1]) / s;
    [p[i - 1][0] + (p[i][0] - p[i - 1][0]) * f, p[i - 1][1] + (p[i][1] - p[i - 1][1]) * f]
}
pub fn pl_proj(p: &[[f32; 2]], c: &[f32], x: f32, y: f32) -> f32 {
    let (mut bt, mut bd) = (0f32, f32::MAX);
    let tot = if c[c.len() - 1] != 0.0 { c[c.len() - 1] } else { 1.0 };
    for i in 1..p.len() {
        let (ax, ay) = (p[i - 1][0], p[i - 1][1]);
        let (dx, dy) = (p[i][0] - ax, p[i][1] - ay);
        let l2 = if dx * dx + dy * dy != 0.0 { dx * dx + dy * dy } else { 1.0 };
        let u = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
        let d = (ax + u * dx - x).powi(2) + (ay + u * dy - y).powi(2);
        if d < bd {
            bd = d;
            bt = (c[i - 1] + u * (c[i] - c[i - 1])) / tot;
        }
    }
    bt
}
// A* node budget for a route of about `d` map units: a box a few times the straight distance (in coarse
// route cells, 1 map unit ≈ 0.5 cell), squared, times `k`; within [lo, hi]
pub fn astar_cap_for(d: f32, k: f32, lo: usize, hi: usize) -> usize {
    let c = d * 0.512 * 3.0 + 30.0;
    ((c * c * k) as usize).clamp(lo, hi)
}
fn lane_of(t: f32, n: usize) -> usize {
    ((t * n as f32).floor() as i64).clamp(0, n as i64 - 1) as usize
}

thread_local! {
    // route queue statistics for the headless tools: own-land routes tried, failed, ms spent
    pub static RQ_STAT: std::cell::RefCell<(u32, u32, f64)> = std::cell::RefCell::new((0, 0, 0.0));
}
// one holder per this much front line (map units): closer than that the line has no holes
const HOLD_SPAN: f32 = 2.4;

// how an offensive ended (AiState::os): goal reached, attack group bled white, broken (no organisation left),
// stalled (no ground taken for days), ran too long, nothing reachable left to take, could not start, one arm of
// a pincer that could not start taken back, called off by hand or replaced by a new plan, no attackers left
pub const OP_DONE: usize = 0;
pub const OP_BLED: usize = 1;
pub const OP_BROKEN: usize = 2;
pub const OP_STALLED: usize = 3;
pub const OP_LONG: usize = 4;
pub const OP_EXHAUSTED: usize = 5;
pub const OP_NOSTART: usize = 6;
pub const OP_PINCER_RB: usize = 7;
pub const OP_CANCEL: usize = 8;
pub const OP_NO_ATK: usize = 9;
// an offensive that has taken no ground for this many hours has stalled
pub const OP_STALL_H: i64 = 72;
// no attacker found anything of the enemy to go for during this many hours: nothing reachable is left
const OP_EXHAUST_H: i64 = 24;

impl Sim {
    // the fewest holders that keep a front's whole line manned (the line comes first: attacks only take
    // what is left over)
    pub fn min_holders(&self, fi: usize) -> usize {
        let l = &self.g.fronts[fi].line;
        let mut len = 0.0;
        for i in 1..l.len() {
            let d = (l[i][0] - l[i - 1][0]).hypot(l[i][1] - l[i - 1][1]);
            if d < 3.0 {
                len += d;
            }
        }
        let by_len = (len / HOLD_SPAN).ceil() as usize;
        // a long border against a weak enemy needs no wall of divisions: about two holders for each division the
        // enemy can bring
        // counted in front of this front only (a long border is cut into sectors, each one faces its own part)
        let f = &self.g.fronts[fi];
        let en = match f.t {
            Some(_) => {
                let pts: Vec<[f32; 2]> = l.iter().step_by(3).copied().collect();
                self.g.divs
                    .iter()
                    .filter(|d| d.o != f.o && self.at_war(f.o, d.o) && pts.iter().any(|q| (q[0] - d.x).abs() < 8.0 && (q[1] - d.y).abs() < 8.0 && (q[0] - d.x).hypot(q[1] - d.y) < 8.0))
                    .count()
            }
            None => by_len,
        };
        by_len.min(en * 3 / 2 + 1)
    }
    pub fn plan_divs(&self, f: &Front) -> Vec<usize> {
        f.divs.iter().filter_map(|&id| self.div_index(id)).collect()
    }
    fn ids_to_idx(&self, ids: &[u32]) -> Vec<usize> {
        let mut v: Vec<usize> = ids.iter().filter_map(|&id| self.div_index(id)).collect();
        v.sort();
        v.dedup();
        v
    }
    // divisions attacking with the plan (all of the front's if no group was chosen)
    // (while the offensive runs only its strike group: the rest of the front never joins in by itself)
    pub fn atk_divs(&self, f: &Front) -> Vec<usize> {
        if f.exec {
            let ok: HashSet<u32> = f.divs.iter().copied().collect();
            let ids: Vec<u32> = f.atk.iter().copied().filter(|i| ok.contains(i)).collect();
            self.ids_to_idx(&ids)
        } else {
            self.plan_divs(f)
        }
    }
    // an offensive is one piece of state: plan, strike and follow groups, the old line, the plan area, the
    // progress counters and every division's target. This clears all of it at once (nothing is left half
    // done: no division keeps chasing a target of an offensive that is over). Lines and posts are not touched.
    pub fn op_reset(&mut self, fi: usize) {
        let id = self.g.fronts[fi].id;
        let mine: HashSet<u32> = {
            let f = &self.g.fronts[fi];
            f.divs.iter().chain(f.atk.iter()).chain(f.fol.iter()).copied().collect()
        };
        {
            let f = &mut self.g.fronts[fi];
            f.plan = None;
            f.exec = false;
            f.atk.clear();
            f.fol.clear();
            f.line0 = None;
            f.op_h0 = 0;
            f.op_left0 = 0;
            f.op_best = 0;
            f.op_best_h = 0;
            f.op_tgt_h = 0;
            f.op_n = 0;
        }
        self.parea.remove(&id);
        for d in self.g.divs.iter_mut() {
            if d.pf == id || (mine.contains(&d.id) && (d.pf != 0 || d.tk.is_some() || d.ln.is_some() || d.role != 0)) {
                d.tk = None;
                d.ln = None;
                d.pf = 0;
                d.role = 0;
            }
        }
    }
    // end an offensive that did not reach its goal: state cleared, the whole front goes back to holding the line
    pub fn abort_op(&mut self, fi: usize, why: usize) {
        if self.g.fronts[fi].exec {
            self.ai.os[why] += 1;
        }
        let ds = self.plan_divs(&self.g.fronts[fi]);
        self.op_reset(fi);
        for &d in &ds {
            self.g.divs[d].cv = None;
        }
        if self.g.fronts[fi].t.is_some() {
            self.front_upd(fi);
            self.g.fronts[fi].cv_s = 0;
            self.cover_front(fi, true);
        } else {
            let l = self.g.fronts[fi].line.clone();
            self.send_along(&ds, &l);
        }
        self.dirty_ui = true;
    }
    // the groups of a running offensive stay consistent: only divisions still in the front, never in both
    // groups; a strike group wiped out ends the offensive (the holders never become the attack by themselves)
    fn op_sanitize(&mut self, fi: usize) -> bool {
        let f = &mut self.g.fronts[fi];
        let ids: HashSet<u32> = f.divs.iter().copied().collect();
        let had = !f.atk.is_empty();
        f.atk.retain(|i| ids.contains(i));
        let atk: HashSet<u32> = f.atk.iter().copied().collect();
        f.fol.retain(|i| ids.contains(i) && !atk.contains(i));
        // an offensive from an old save (no group recorded): the group is picked now
        if !had && f.op_h0 == 0 && !f.divs.is_empty() {
            let a = self.pick_attackers(fi);
            if !a.is_empty() {
                let h = self.g.hour;
                let f = &mut self.g.fronts[fi];
                f.op_n = a.len();
                f.atk = a;
                f.op_h0 = h;
                f.op_best_h = h;
                f.op_tgt_h = h;
                f.op_left0 = usize::MAX;
                f.op_best = usize::MAX;
                return true;
            }
        }
        // divisions of the strike group that fell (or were taken away) are replaced by the front's holders
        if self.g.fronts[fi].atk.len() < self.g.fronts[fi].op_n {
            self.top_up_attack(fi);
        }
        if !self.g.fronts[fi].atk.is_empty() {
            return true;
        }
        if self.g.fronts[fi].o == self.g.player {
            self.say("Наступление прекращено: ударная группа выбыла, заменить её некем");
        }
        self.abort_op(fi, OP_NO_ATK);
        false
    }
    // fill the strike group back up to its size from the front's holders: the follow group first (it stands
    // right behind the attack), then the holders nearest to the attack (or to where the arrow starts, if the
    // whole group is gone). The line keeps the holders the enemy facing it calls for; with none to spare, a
    // group wiped out is still replaced by one or two divisions while the front has three or more
    fn top_up_attack(&mut self, fi: usize) {
        let f = &self.g.fronts[fi];
        let want = f.op_n.saturating_sub(f.atk.len());
        if want == 0 {
            return;
        }
        let atk: HashSet<u32> = f.atk.iter().copied().collect();
        let fol: HashSet<u32> = f.fol.iter().copied().collect();
        let holders: Vec<usize> = self.plan_divs(f).into_iter().filter(|&d| !atk.contains(&self.g.divs[d].id)).collect();
        let spare = holders.len().saturating_sub(self.min_holders(fi));
        let floor = if atk.is_empty() && holders.len() >= 3 { 2.min(holders.len() / 3).max(1) } else { 0 };
        let n = want.min(spare.max(floor));
        if n == 0 {
            return;
        }
        let ad = self.atk_divs(f);
        let c = if ad.is_empty() {
            match f.plan.as_ref().and_then(|p| p.first().copied()) {
                Some(p) => p,
                None => return,
            }
        } else {
            let (x, y) = ad.iter().fold((0f32, 0f32), |a, &d| (a.0 + self.g.divs[d].x, a.1 + self.g.divs[d].y));
            [x / ad.len() as f32, y / ad.len() as f32]
        };
        let mut cand: Vec<(f32, u32)> = holders
            .iter()
            .filter(|&&d| !self.g.divs[d].enc && self.g.divs[d].org > 0.35)
            .map(|&d| {
                let dv = &self.g.divs[d];
                let mut ex = (dv.x - c[0]).abs();
                if ex > MW / 2.0 {
                    ex = MW - ex;
                }
                // the follow group goes in first
                let pen = if fol.contains(&dv.id) { 0.0 } else { 1000.0 };
                (ex.hypot(dv.y - c[1]) + pen, dv.id)
            })
            .collect();
        cand.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let add: Vec<u32> = cand.iter().take(n).map(|x| x.1).collect();
        if add.is_empty() {
            return;
        }
        for &id in &add {
            if let Some(i) = self.div_index(id) {
                let d = &mut self.g.divs[i];
                d.path.clear();
                d.cv = None;
                d.tk = None;
                d.ln = None;
                d.pf = 0;
                d.role = 0;
            }
        }
        let k = add.len();
        let f = &mut self.g.fronts[fi];
        f.fol.retain(|i| !add.contains(i));
        f.atk.extend(add);
        let id = f.id;
        f.cv_s = 0;
        if let Some(a) = self.parea.get_mut(&id) {
            a.nd = 0;
            a.tot_n = 0;
        }
        if self.g.fronts[fi].o == self.g.player {
            self.say(format!("Ударная группа пополнена: +{} див. вместо выбывших", k));
        }
    }

    // divisions holding the line: everyone not in the attack group
    pub fn hold_divs(&self, f: &Front) -> Vec<usize> {
        if !f.exec {
            return self.plan_divs(f);
        }
        let atk: HashSet<u32> = f.atk.iter().copied().collect();
        let ids: Vec<u32> = f.divs.iter().copied().filter(|i| !atk.contains(i)).collect();
        self.ids_to_idx(&ids)
    }
    // pick the attack group: divisions whose post is near the plan's start line (area cells touching
    // our territory). Divisions on other parts of the front stay where they are.
    fn pick_attackers(&mut self, fi: usize) -> Vec<u32> {
        self.g.fronts[fi].fol.clear();
        let ds = self.plan_divs(&self.g.fronts[fi]);
        let id = self.g.fronts[fi].id;
        let a = match self.parea.get(&id) {
            Some(a) => a,
            None => return ds.iter().map(|&d| self.g.divs[d].id).collect(),
        };
        let me = self.ao;
        let mut start: Vec<(f32, f32)> = Vec::new();
        for (i, &c) in a.cells.iter().enumerate() {
            let k = c as usize;
            if k < GW || k + GW >= GW * GH {
                continue;
            }
            let nb = [k - 1, k + 1, k - GW, k + GW].iter().any(|&q| self.w.reg[q] != 0 && self.ctrl_of(q) == me);
            if nb && i % 2 == 0 {
                start.push(((k % GW) as f32, (k / GW) as f32));
            }
        }
        if start.is_empty() {
            return ds.iter().map(|&d| self.g.divs[d].id).collect();
        }
        let mut dist: Vec<(f32, u32)> = ds
            .iter()
            .map(|&d| {
                let dv = &self.g.divs[d];
                let (x, y) = match dv.cv {
                    Some(c) => (c[0], c[1]),
                    None => (dv.x, dv.y),
                };
                let (cx, cy) = (x * GW as f32 / MW, y * GH as f32 / MH);
                let mut bd = f32::MAX;
                for &(sx, sy) in &start {
                    let mut ex = (sx - cx).abs();
                    if ex > GW as f32 / 2.0 {
                        ex = GW as f32 - ex;
                    }
                    bd = bd.min(ex * ex + (sy - cy) * (sy - cy));
                }
                (bd.sqrt(), dv.id)
            })
            .collect();
        dist.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        // distance of each to the contact line of the plan area (in map cells)
        let contact = dist.clone();
        // only the divisions nearest to where the arrow starts attack, as many as the arrow's length calls for
        // (never most of the front: the rest keep holding the line; more come only if the attack stalls)
        let alen = self.g.fronts[fi].plan.as_ref().map(|p| pl_len(p, 0.0).last().copied().unwrap_or(0.0)).unwrap_or(0.0);
        // the front line is manned first: the strike group gets only the divisions the line can spare (and at
        // most 60% of the front); with too few for both, a small group of one or two still attacks
        let spare = ds.len().saturating_sub(self.min_holders(fi));
        let cap = ((ds.len() * 3) / 4).min(spare).max(2.min(ds.len() / 3).max(1)).min(ds.len());
        let need = ((alen / 2.0).ceil() as usize + 2).min(cap).max(1);
        // nearest to where the arrow leaves our land (normally its first point; an arrow drawn from the far
        // side, or across the enemy, is anchored at its point closest to our land), not to any spot along a
        // long border
        let anchor = self.g.fronts[fi].plan.clone().and_then(|p| {
            let p0 = *p.first()?;
            let d0 = self.snap_mine(p0[0], p0[1], 60).map(|m| (m[0] - p0[0]).hypot(m[1] - p0[1])).unwrap_or(f32::MAX);
            if d0 < 2.0 {
                return Some(p0);
            }
            let c = pl_len(&p, 0.0);
            let mut best = (p0, d0);
            for i in 0..=24 {
                let q = pl_at(&p, &c, i as f32 / 24.0);
                if let Some(m) = self.snap_mine(q[0], q[1], 60) {
                    let d = (m[0] - q[0]).hypot(m[1] - q[1]);
                    if d < best.1 {
                        best = (q, d);
                    }
                }
            }
            Some(best.0)
        });
        if let Some(p0) = anchor {
            for e in dist.iter_mut() {
                if let Some(d) = self.div_index(e.1) {
                    let dv = &self.g.divs[d];
                    let (x, y) = dv.cv.map(|c| (c[0], c[1])).unwrap_or((dv.x, dv.y));
                    let mut ex = (x - p0[0]).abs();
                    if ex > MW / 2.0 {
                        ex = MW - ex;
                    }
                    e.0 = ex.hypot(y - p0[1]);
                }
            }
            dist.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        }
        // who attacks: the divisions standing along the stretch of our line that touches the plan area (each
        // then pushes straight ahead from where it stands), picked evenly along it — every other one, not a
        // block at the start of the arrow — so the holders left between them keep the line closed. Only if
        // that stretch has too few, the nearest ones from up to ~800 km of where the arrow starts join in
        const ATK_REACH: f32 = 40.0;
        const CONTACT: f32 = 8.0;
        let gpu = GW as f32 / MW;
        let near_contact: Vec<u32> = contact.iter().filter(|x| x.0 <= CONTACT * gpu).map(|x| x.1).collect();
        // at least every other division of that stretch attacks (a wide area is attacked on its whole width),
        // as far as the line can spare them
        let need = need.max(near_contact.len() / 2).min(cap).max(1);
        let mut out: Vec<u32> = Vec::new();
        {
            let line = self.g.fronts[fi].line.clone();
            let mut along: Vec<(f32, u32)> = if line.len() >= 2 {
                let c = pl_len(&line, 0.0);
                near_contact
                    .iter()
                    .filter_map(|&id| {
                        let dv = &self.g.divs[self.div_index(id)?];
                        let (x, y) = dv.cv.map(|c| (c[0], c[1])).unwrap_or((dv.x, dv.y));
                        Some((pl_proj(&line, &c, x, y), id))
                    })
                    .collect()
            } else {
                near_contact.iter().map(|&id| (0.0, id)).collect()
            };
            along.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let m = along.len();
            if m <= need {
                out.extend(along.iter().map(|x| x.1));
            } else {
                for i in 0..need {
                    let j = (((i as f32 + 0.5) * m as f32 / need as f32) as usize).min(m - 1);
                    out.push(along[j].1);
                }
                out.dedup();
            }
        }
        if out.len() < need {
            let near_n = dist.iter().filter(|x| x.0 <= ATK_REACH).count().max(1);
            for x in dist.iter().take(near_n) {
                if out.len() >= need {
                    break;
                }
                if !out.contains(&x.1) {
                    out.push(x.1);
                }
            }
        }
        let line = self.g.fronts[fi].line.clone();
        // two groups on the attack sector: a strike group that breaks through, and a holding group (every
        // third division along the line) that stays on the front and follows the advance, covering the
        // flanks of the breach as they grow
        if out.len() >= 4 && line.len() >= 2 {
            let c = pl_len(&line, 0.0);
            let mut ord: Vec<(f32, u32)> = out
                .iter()
                .filter_map(|&id| {
                    let d = self.div_index(id)?;
                    let dv = &self.g.divs[d];
                    let (x, y) = dv.cv.map(|c| (c[0], c[1])).unwrap_or((dv.x, dv.y));
                    Some((pl_proj(&line, &c, x, y), id))
                })
                .collect();
            ord.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            self.g.fronts[fi].fol = ord.iter().enumerate().filter(|(i, _)| i % 4 == 3).map(|(_, x)| x.1).collect();
            out = ord.iter().enumerate().filter(|(i, _)| i % 4 != 3).map(|(_, x)| x.1).collect();
        }
        out
    }
    pub fn sel_divs(&self) -> Vec<usize> {
        let mut s: Vec<usize> = self.sels.iter().filter_map(|&id| self.div_index(id)).collect();
        if s.is_empty() {
            if let Some(id) = self.sel_div {
                if let Some(i) = self.div_index(id) {
                    s.push(i);
                }
            }
        }
        s
    }
    pub fn snap_mine(&self, x: f32, y: f32, rr: i32) -> Option<[f32; 3]> {
        let me = self.ao;
        let ci = (((x % MW) + MW) % MW * GW as f32 / MW).floor() as i32;
        let cj = (y * GH as f32 / MH).floor() as i32;
        let mut best: Option<[f32; 3]> = None;
        let mut bd = i32::MAX;
        for r in 0..=rr {
            if best.is_some() {
                break;
            }
            for b in -r..=r {
                for a in -r..=r {
                    if a.abs().max(b.abs()) != r {
                        continue;
                    }
                    let j = cj + b;
                    if j < 0 || j >= GH as i32 {
                        continue;
                    }
                    let i = (ci + a).rem_euclid(GW as i32) as usize;
                    let k = j as usize * GW + i;
                    if self.w.reg[k] != 0 && self.ctrl_of(k) == me {
                        let d = a * a + b * b;
                        if d < bd {
                            bd = d;
                            best = Some([x + a as f32 * MW / GW as f32, (j as f32 + 0.5) * MH / GH as f32, (self.w.reg[k] - 1) as f32]);
                        }
                    }
                }
            }
        }
        best
    }
    // a holding post a little behind the front line, on our side (as real lines are held: not on the very
    // border but some way back from it). `f` scales the distance (per division, so the line looks natural).
    pub fn back_post(&self, q: [f32; 2], f: f32) -> Option<[f32; 3]> {
        let me = self.ao;
        let k0 = self.cell_at(q[0], q[1]);
        let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
        let (mut vx, mut vy) = (0f32, 0f32);
        let r = 6i64;
        for dj in -r..=r {
            for di in -r..=r {
                let j = cj + dj;
                if j < 0 || j >= GH as i64 || di * di + dj * dj > r * r || (di == 0 && dj == 0) {
                    continue;
                }
                let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                if self.w.reg[k] == 0 {
                    continue;
                }
                let w = if self.ctrl_of(k) == me { 1.0 } else { -1.0 };
                let l = ((di * di + dj * dj) as f32).sqrt();
                vx += w * di as f32 / l;
                vy += w * dj as f32 / l;
            }
        }
        let l = vx.hypot(vy);
        if l > 2.0 {
            let d = CFG.hold_back * f;
            // cell units -> map units
            let (mx, my) = (vx / l * d, vy / l * d * (MH / GH as f32) / (MW / GW as f32));
            let t = [q[0] + mx, q[1] + my];
            if let Some(p) = self.snap_mine(t[0], t[1], 3).filter(|p| (p[0] - q[0]).hypot(p[1] - q[1]) < d * 2.5) {
                return Some(p);
            }
        }
        self.snap_mine(q[0], q[1], 8).or_else(|| self.snap_mine(q[0], q[1], 20))
    }
    // a frontier cell on the line itself, not the tip of a thin corridor: at least a fifth of the land around it
    // (7x7) is ours (a straight or bulging line has a quarter to a half, a corridor's tip much less)
    fn solid_front(&self, me: u16, k: usize) -> bool {
        let (ci, cj) = ((k % GW) as i64, (k / GW) as i64);
        let (mut land, mut mine) = (0, 0);
        for dj in -3i64..=3 {
            let j = cj + dj;
            if j < 0 || j >= GH as i64 {
                continue;
            }
            for di in -3i64..=3 {
                let q = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                if self.w.reg[q] == 0 {
                    continue;
                }
                land += 1;
                if self.ctrl_of(q) == me {
                    mine += 1;
                }
            }
        }
        land > 0 && mine * 5 >= land
    }
    fn is_frontier(&self, k: usize) -> bool {
        let me = self.ao;
        let i = k % GW;
        (i > 0 && self.w.reg[k - 1] != 0 && self.ctrl_of(k - 1) == me)
            || (i < GW - 1 && self.w.reg[k + 1] != 0 && self.ctrl_of(k + 1) == me)
            || (k >= GW && self.w.reg[k - GW] != 0 && self.ctrl_of(k - GW) == me)
            || (k + GW < GW * GH && self.w.reg[k + GW] != 0 && self.ctrl_of(k + GW) == me)
    }

    pub fn send_along(&mut self, divs: &[usize], p: &[[f32; 2]]) -> usize {
        let gap = if p.len() > 40 { 3.0 } else { 0.0 };
        let c = pl_len(p, gap);
        let n = divs.len();
        if n == 0 || p.is_empty() {
            return 0;
        }
        let len = c[c.len() - 1];
        let slots = ((len / 0.7).floor() as usize + 1).min(n).max(1);
        let mut ord: Vec<(usize, f32)> = divs.iter().map(|&d| (d, pl_proj(p, &c, self.g.divs[d].x, self.g.divs[d].y))).collect();
        ord.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let mut ok = 0;
        for (i, &(di, _)) in ord.iter().enumerate() {
            let sl = i * slots / n;
            let ech = i as i64 - ((sl * n) as f32 / slots as f32).ceil() as i64;
            let pt = pl_at(p, &c, (sl as f32 + 0.5) / slots as f32);
            let (dx, dy) = (self.g.divs[di].x, self.g.divs[di].y);
            let (mut x, mut y) = (pt[0], pt[1]);
            while x - dx > MW / 2.0 {
                x -= MW;
            }
            while x - dx < -MW / 2.0 {
                x += MW;
            }
            if ech > 0 {
                let (vx, vy) = (dx - x, dy - y);
                let l = vx.hypot(vy).max(1e-6);
                x += vx / l * 0.8 * ech as f32;
                y += vy / l * 0.8 * ech as f32;
            }
            let sp = match self.snap_mine(x, y, 8).or_else(|| self.snap_mine(x, y, 30)) {
                Some(s) => s,
                None => continue,
            };
            self.g.divs[di].tk = None;
            if (sp[0] - dx).hypot(sp[1] - dy) < 0.05 {
                self.g.divs[di].path.clear();
                self.g.divs[di].hold = true;
                ok += 1;
                continue;
            }
            if self.order_div(di, sp[0], sp[1], sp[2] as u32, true) {
                ok += 1;
            }
            self.g.divs[di].hold = true;
            self.g.divs[di].pf = 0;
        }
        ok
    }

    // exact border between me and nation t: ordered points + marching-squares segments
    // cell box of everything a nation holds (its provinces and its zones)
    pub fn nat_box(&self, o: u16) -> Option<[usize; 4]> {
        let (mut bx0, mut by0, mut bx1, mut by1) = (GW, GH, 0usize, 0usize);
        let mut ext = |b: [usize; 4]| {
            bx0 = bx0.min(b[0]);
            by0 = by0.min(b[1]);
            bx1 = bx1.max(b[2]);
            by1 = by1.max(b[3]);
        };
        for &r in self.terr(o) {
            ext(self.cell_box(r as usize));
        }
        for z in &self.g.zones {
            if z.o == o && z.c > 0 {
                ext(self.cell_box(z.r as usize));
            }
        }
        if bx1 < bx0 {
            None
        } else {
            Some([bx0, by0, bx1, by1])
        }
    }
    // border between the acting nation and t; remembered until the map changes
    pub fn front_geom(&self, t: u16) -> Option<(Vec<[f32; 2]>, Vec<f32>)> {
        let key = (self.ao, t);
        if let Some(c) = self.geo_cache.borrow().get(&key) {
            // the player's fronts follow the map within the game hour; computer nations may use a line up to six
            // hours old while the map keeps changing (same rules, far fewer rebuilds)
            if c.1 == self.owner_ver && (c.0 == self.ctl_ver || self.g.hour == c.3 || (self.ao != self.g.player && self.g.hour - c.3 < 6)) {
                return c.2.clone();
            }
        }
        let g = self.front_geom_raw(t);
        let mut cache = self.geo_cache.borrow_mut();
        if cache.len() > 256 {
            cache.clear();
        }
        cache.insert(key, (self.ctl_ver, self.owner_ver, g.clone(), self.g.hour));
        g
    }
    fn front_geom_raw(&self, t: u16) -> Option<(Vec<[f32; 2]>, Vec<f32>)> {
        let me = self.ao;
        let bt = self.nat_box(t)?;
        // only where the two can meet: the overlap of both boxes
        let bm = self.nat_box(me)?;
        let (bx0, by0) = (bt[0].max(bm[0].saturating_sub(4)), bt[1].max(bm[1].saturating_sub(4)));
        let (bx1, by1) = (bt[2].min(bm[2] + 4), bt[3].min(bm[3] + 4));
        if bx1 < bx0 || by1 < by0 {
            return None;
        }
        let (gx0, gy0, gx1, gy1) = (bx0.saturating_sub(3).max(1), by0.saturating_sub(3).max(1), (bx1 + 3).min(GW - 2), (by1 + 3).min(GH - 2));
        let (mut x0, mut y0, mut x1, mut y1) = (GW, GH, 0usize, 0usize);
        let mut bins: HashMap<usize, [f32; 2]> = HashMap::new();
        let mut order: Vec<usize> = Vec::new();
        // tiny enemy specks left inside our land are not a front (pockets take them); memo of component size
        // (0 unknown, 1 small, 2 big) in a flat array over the box and its rim
        let (mx0, my0) = (gx0 - 1, gy0 - 1);
        let (mw, mh) = (gx1 + 1 - mx0 + 1, gy1 + 1 - my0 + 1);
        let mut memo = vec![0u8; mw * mh];
        let mi = |k: usize| -> Option<usize> {
            let (i, j) = (k % GW, k / GW);
            if i >= mx0 && j >= my0 && i - mx0 < mw && j - my0 < mh {
                Some((j - my0) * mw + i - mx0)
            } else {
                None
            }
        };
        let mut real_t = |k: usize, s: &Sim| -> bool {
            if s.w.reg[k] == 0 || s.ctrl_of(k) != t {
                return false;
            }
            if let Some(m) = mi(k) {
                if memo[m] != 0 {
                    return memo[m] == 2;
                }
            }
            let mut q: Vec<usize> = Vec::with_capacity(26);
            q.push(k);
            let mut h = 0;
            let mut is_big = false;
            while h < q.len() && !is_big {
                let c = q[h];
                h += 1;
                for n in [c - 1, c + 1, c - GW, c + GW] {
                    if n < GW || n + GW >= GW * GH || q.contains(&n) || s.w.reg[n] == 0 || s.ctrl_of(n) != t {
                        continue;
                    }
                    if mi(n).map(|m| memo[m] == 2).unwrap_or(false) {
                        is_big = true;
                        break;
                    }
                    q.push(n);
                    if q.len() >= 25 {
                        is_big = true;
                        break;
                    }
                }
            }
            for &c in &q {
                if let Some(m) = mi(c) {
                    memo[m] = if is_big { 2 } else { 1 };
                }
            }
            is_big
        };
        for j in gy0..=gy1 {
            for i in gx0..=gx1 {
                let k = j * GW + i;
                if self.w.reg[k] == 0 || self.ctrl_of(k) != me {
                    continue;
                }
                let hit = real_t(k - 1, self) || real_t(k + 1, self) || real_t(k - GW, self) || real_t(k + GW, self);
                if hit {
                    x0 = x0.min(i);
                    x1 = x1.max(i);
                    y0 = y0.min(j);
                    y1 = y1.max(j);
                    let b = (j / 2) * 4096 + i / 2;
                    if !bins.contains_key(&b) {
                        bins.insert(b, [(i as f32 + 0.5) * MW / GW as f32, (j as f32 + 0.5) * MH / GH as f32]);
                        order.push(b);
                    }
                }
            }
        }
        if order.is_empty() {
            return None;
        }
        let pt: Vec<[f32; 2]> = order.iter().map(|b| bins[b]).collect();
        let (mut cx, mut cy) = (0f32, 0f32);
        for q in &pt {
            cx += q[0];
            cy += q[1];
        }
        cx /= pt.len() as f32;
        cy /= pt.len() as f32;
        let mut si = 0;
        let mut sd = -1f32;
        for (i, q) in pt.iter().enumerate() {
            let d = (q[0] - cx).powi(2) + (q[1] - cy).powi(2);
            if d > sd {
                sd = d;
                si = i;
            }
        }
        let mut used = vec![false; pt.len()];
        let mut p = vec![pt[si]];
        used[si] = true;
        for _ in 1..pt.len() {
            let a = *p.last().unwrap();
            let (mut bi, mut bd) = (0, f32::MAX);
            for i in 0..pt.len() {
                if !used[i] {
                    let d = (pt[i][0] - a[0]).powi(2) + (pt[i][1] - a[1]).powi(2);
                    if d < bd {
                        bd = d;
                        bi = i;
                    }
                }
            }
            used[bi] = true;
            p.push(pt[bi]);
        }
        // contour
        let (x0, y0, x1, y1) = (x0.saturating_sub(3).max(1), y0.saturating_sub(3).max(1), (x1 + 3).min(GW - 2), (y1 + 3).min(GH - 2));
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        let mut m = vec![0f32; w * h];
        let mut tn = vec![0u8; w * h];
        for j in 0..h {
            for i in 0..w {
                let k = (y0 + j) * GW + x0 + i;
                if self.w.reg[k] != 0 {
                    let c = self.ctrl_of(k);
                    if c == me {
                        m[j * w + i] = 1.0;
                    } else if c == t {
                        tn[j * w + i] = 1;
                    }
                }
            }
        }
        let mut f = vec![0f32; w * h];
        for j in 0..h {
            for i in 0..w {
                let (mut sm, mut n) = (0f32, 0f32);
                for b in -1i32..=1 {
                    for a in -1i32..=1 {
                        let (ii, jj) = (i as i32 + a, j as i32 + b);
                        if ii < 0 || jj < 0 || ii >= w as i32 || jj >= h as i32 {
                            continue;
                        }
                        // same 2-1 weighted kernel as the zone fill field, so the front line sits exactly on the fill edge
                        let wt = (if a != 0 { 1.0 } else { 2.0 }) * (if b != 0 { 1.0 } else { 2.0 });
                        sm += m[jj as usize * w + ii as usize] * wt;
                        n += wt;
                    }
                }
                f[j * w + i] = sm / n;
            }
        }
        let near_t = |i: usize, j: usize| {
            for b in -2i32..=2 {
                for a in -2i32..=2 {
                    let (ii, jj) = (i as i32 + a, j as i32 + b);
                    if ii >= 0 && jj >= 0 && ii < w as i32 && jj < h as i32 && tn[jj as usize * w + ii as usize] != 0 {
                        return true;
                    }
                }
            }
            false
        };
        let mut seg = Vec::new();
        let (sx, sy) = (MW / GW as f32, MH / GH as f32);
        for j in 0..h - 1 {
            for i in 0..w - 1 {
                let (fa, fb, fc, fd) = (f[j * w + i], f[j * w + i + 1], f[(j + 1) * w + i + 1], f[(j + 1) * w + i]);
                let id = (fa > 0.5) as usize | ((fb > 0.5) as usize) << 1 | ((fc > 0.5) as usize) << 2 | ((fd > 0.5) as usize) << 3;
                if id == 0 || id == 15 || !near_t(i, j) {
                    continue;
                }
                let e = |q: usize| {
                    let (ax, ay, bx, by, va, vb) = match q {
                        0 => (i, j, i + 1, j, fa, fb),
                        1 => (i + 1, j, i + 1, j + 1, fb, fc),
                        2 => (i, j + 1, i + 1, j + 1, fd, fc),
                        _ => (i, j, i, j + 1, fa, fd),
                    };
                    let dv = vb - va;
                    let u = (0.5 - va) / if dv != 0.0 { dv } else { 1e-6 };
                    [(x0 as f32 + ax as f32 + (bx as f32 - ax as f32) * u + 0.5) * sx, (y0 as f32 + ay as f32 + (by as f32 - ay as f32) * u + 0.5) * sy]
                };
                let l = MSQ[id];
                let mut q = 0;
                while q < l.len() {
                    let (a, b) = (e(l[q]), e(l[q + 1]));
                    seg.extend_from_slice(&[a[0], a[1], b[0], b[1]]);
                    q += 2;
                }
            }
        }
        if p.len() == 1 {
            p.push(p[0]);
        }
        Some((p, seg))
    }
    // keep only the stretch of a border between two end points (front ends dragged by the player)
    pub fn trim_geom(pts: Vec<[f32; 2]>, seg: Vec<f32>, ends: [[f32; 2]; 2]) -> (Vec<[f32; 2]>, Vec<f32>) {
        if pts.len() < 2 {
            return (pts, seg);
        }
        let near = |e: [f32; 2]| -> usize {
            let mut b = (0usize, f32::MAX);
            for (i, q) in pts.iter().enumerate() {
                let d = (q[0] - e[0]).powi(2) + (q[1] - e[1]).powi(2);
                if d < b.1 {
                    b = (i, d);
                }
            }
            b.0
        };
        let (a, b) = (near(ends[0]), near(ends[1]));
        let (lo, hi) = (a.min(b), a.max(b));
        let kept: Vec<[f32; 2]> = pts[lo..=hi].to_vec();
        // border segments near the kept stretch (coarse hash of the kept points, 1 map unit cells)
        let mut cells: HashSet<(i32, i32)> = HashSet::new();
        for i in 0..kept.len() {
            let q = kept[i];
            cells.insert((q[0].floor() as i32, q[1].floor() as i32));
            if i + 1 < kept.len() {
                let r = kept[i + 1];
                let n = ((r[0] - q[0]).hypot(r[1] - q[1]) * 2.0).ceil() as i32;
                if n < 40 {
                    for k in 1..n {
                        let f = k as f32 / n as f32;
                        cells.insert(((q[0] + (r[0] - q[0]) * f).floor() as i32, (q[1] + (r[1] - q[1]) * f).floor() as i32));
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(seg.len());
        for c in seg.chunks(4) {
            let (mx, my) = (((c[0] + c[2]) * 0.5).floor() as i32, ((c[1] + c[3]) * 0.5).floor() as i32);
            if (-1..=1).any(|dx| (-1..=1).any(|dy| cells.contains(&(mx + dx, my + dy)))) {
                out.extend_from_slice(c);
            }
        }
        (kept, out)
    }
    // the border with the front's enemy, limited to the front's own stretch
    pub fn front_geom_f(&self, fi: usize) -> Option<(Vec<[f32; 2]>, Vec<f32>)> {
        let f = &self.g.fronts[fi];
        let g = self.front_geom(f.t?)?;
        Some(match f.ends {
            Some(e) => Sim::trim_geom(g.0, g.1, e),
            None => g,
        })
    }
    pub fn front_upd(&mut self, fi: usize) -> Option<Vec<[f32; 2]>> {
        let _ = self.g.fronts[fi].t?;
        let g = self.front_geom_f(fi);
        self.g.fronts[fi].v = self.ctl_ver;
        let id = self.g.fronts[fi].id;
        match g {
            None => {
                self.fseg.remove(&id);
                None
            }
            Some((pts, seg)) => {
                self.fseg.insert(id, seg);
                if !self.g.fronts[fi].exec {
                    self.g.fronts[fi].line = pts.clone();
                }
                Some(pts)
            }
        }
    }

    pub fn make_front(&mut self, p: Vec<[f32; 2]>, tn: Option<u16>) {
        let ds = self.sel_divs();
        if ds.is_empty() {
            self.toast("Сначала выберите дивизии");
            return;
        }
        self.make_front_ds(ds, p, tn, None);
    }
    // a new front of the acting nation made of divisions `ds` (any previous fronts lose them)
    pub fn make_front_ds(&mut self, ds: Vec<usize>, p: Vec<[f32; 2]>, tn: Option<u16>, ends: Option<[[f32; 2]; 2]>) {
        let ids: Vec<u32> = ds.iter().map(|&i| self.g.divs[i].id).collect();
        for f in self.g.fronts.iter_mut() {
            f.divs.retain(|id| !ids.contains(id));
        }
        // the player's fronts left without divisions go away (computer nations keep theirs to refill)
        let pl = self.g.player;
        self.g.fronts.retain(|f| !f.divs.is_empty() || f.o != pl);
        self.g.fr_n += 1;
        let f = Front { id: self.g.fr_n, o: self.ao, divs: ids.clone(), line: p.clone(), plan: None, exec: false, t: tn, ends, ..Default::default() };
        self.g.fronts.push(f);
        let fi = self.g.fronts.len() - 1;
        if tn.is_some() {
            for &i in &ds {
                self.g.divs[i].cv = None;
            }
            self.cover_front(fi, true);
            self.g.fronts[fi].cv_t = self.g.hour;
            self.g.fronts[fi].cv_v = self.ctl_ver;
        } else {
            self.send_along(&ds, &p);
        }
        if self.ao != self.g.player {
            return;
        }
        if self.speed == 0 {
            self.speed = 1;
        }
        let s = match tn {
            Some(t) => format!("Фронт · {}: {} див.", self.nm(t), ids.len()),
            None => format!("Фронт: {} див.", ids.len()),
        };
        self.toast(s);
        self.dirty_ui = true;
    }
    pub fn front_on_nation(&mut self, mx: f32, my: f32) {
        let me = self.ao;
        let k0 = self.cell_at(mx, my);
        if self.w.reg[k0] == 0 {
            self.toast("Нажмите на страну");
            return;
        }
        let t = self.ctrl_of(k0);
        if t == me {
            self.toast("Это ваша территория");
            return;
        }
        let g = match self.front_geom(t) {
            Some(g) => g,
            None => {
                let s = format!("Нет общей границы: {}", self.nm(t));
                self.toast(s);
                return;
            }
        };
        if self.sels.is_empty() && self.sel_div.is_none() {
            self.sels = self.g.divs.iter().filter(|d| d.o == me).map(|d| d.id).collect();
        }
        self.make_front(g.0, Some(t));
        if let Some(f) = self.g.fronts.last() {
            if f.t == Some(t) {
                let id = f.id;
                self.fseg.insert(id, g.1);
                let fi = self.g.fronts.len() - 1;
                self.g.fronts[fi].v = self.ctl_ver;
            }
        }
    }
    // enemy (at war with us) that owns most of the land under a drawn line
    fn line_enemy(&self, p: &[[f32; 2]]) -> Option<u16> {
        let me = self.ao;
        let mut cnt: HashMap<u16, usize> = HashMap::new();
        let c = pl_len(p, 0.0);
        for i in 0..=60 {
            let q = pl_at(p, &c, i as f32 / 60.0);
            let k = self.cell_at(q[0], q[1]);
            if self.w.reg[k] == 0 {
                continue;
            }
            let o = self.ctrl_of(k);
            if o != me && self.at_war(me, o) {
                *cnt.entry(o).or_insert(0) += 1;
            }
        }
        if cnt.is_empty() {
            // line drawn on our side of the border: look for an enemy right next to it
            for i in 0..=30 {
                let q = pl_at(p, &c, i as f32 / 30.0);
                let k0 = self.cell_at(q[0], q[1]);
                let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
                for dj in (-10i64..=10).step_by(2) {
                    for di in (-10i64..=10).step_by(2) {
                        let j = cj + dj;
                        if j < 0 || j >= GH as i64 {
                            continue;
                        }
                        let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                        if self.w.reg[k] == 0 {
                            continue;
                        }
                        let o = self.ctrl_of(k);
                        if o != me && self.at_war(me, o) {
                            *cnt.entry(o).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        cnt.into_iter().max_by_key(|x| x.1).map(|x| x.0)
    }
    // front against `t` for the current selection (or for everyone if nothing is selected)
    // with several fronts against the same nation (among those holding the selection, if any) the plan goes
    // to the one whose divisions stand closest to where the arrow starts
    fn front_vs(&mut self, t: u16, p: &[[f32; 2]]) -> Option<usize> {
        let sel: Vec<u32> = self.sel_divs().iter().map(|&i| self.g.divs[i].id).collect();
        let ao = self.ao;
        let cands: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == ao && self.g.fronts[fi].t == Some(t) && (sel.is_empty() || sel.iter().any(|id| self.g.fronts[fi].divs.contains(id)))).collect();
        if !cands.is_empty() {
            if cands.len() == 1 || p.is_empty() {
                return Some(cands[0]);
            }
            let s0 = p[0];
            let mut best = (cands[0], f32::MAX);
            for &fi in &cands {
                let f = &self.g.fronts[fi];
                let mut bd = f32::MAX;
                for d in self.plan_divs(f) {
                    let dv = &self.g.divs[d];
                    let (x, y) = dv.cv.map(|c| (c[0], c[1])).unwrap_or((dv.x, dv.y));
                    let mut ex = (x - s0[0]).abs();
                    if ex > MW / 2.0 {
                        ex = MW - ex;
                    }
                    bd = bd.min(ex.hypot(y - s0[1]));
                }
                if bd < best.1 {
                    best = (fi, bd);
                }
            }
            return Some(best.0);
        }
        let g = match self.front_geom(t) {
            Some(g) => g,
            None => {
                let s = format!("Нет общей границы: {}", self.nm(t));
                self.toast(s);
                return None;
            }
        };
        if sel.is_empty() {
            self.sels = self.g.divs.iter().filter(|d| d.o == ao).map(|d| d.id).collect();
        }
        if self.sels.is_empty() && self.sel_div.is_none() {
            self.toast("Нет дивизий: сначала создайте их");
            return None;
        }
        let n0 = self.g.fr_n;
        self.make_front(g.0, Some(t));
        if self.g.fr_n == n0 {
            return None;
        }
        let fi = self.g.fronts.len() - 1;
        let id = self.g.fronts[fi].id;
        self.fseg.insert(id, g.1);
        self.g.fronts[fi].v = self.ctl_ver;
        Some(fi)
    }
    // enemies (at war) under a drawn line, in the order the line reaches them
    fn line_enemies(&self, p: &[[f32; 2]]) -> Vec<u16> {
        let me = self.ao;
        let c = pl_len(p, 0.0);
        let mut out: Vec<u16> = Vec::new();
        for i in 0..=120 {
            let q = pl_at(p, &c, i as f32 / 120.0);
            let k = self.cell_at(q[0], q[1]);
            if self.w.reg[k] == 0 {
                continue;
            }
            let mut o = self.ctrl_of(k);
            if o == me {
                // our occupation zone inside an enemy province: the line still runs through that enemy
                o = self.g.owner[self.w.reg[k] as usize - 1];
            }
            if o != me && self.at_war(me, o) && !out.contains(&o) {
                out.push(o);
            }
        }
        out
    }
    pub fn make_plan(&mut self, p: Vec<[f32; 2]>) {
        // a plan may run through several enemies (e.g. through one country into the next one behind it):
        // it goes to the front against the first enemy on the line we can actually reach
        let mut cands = self.line_enemies(&p);
        if let Some(t) = self.line_enemy(&p) {
            if !cands.contains(&t) {
                cands.push(t);
            }
        }
        if cands.is_empty() {
            self.toast("План должен идти по территории врага, с которым идёт война");
            self.dirty_ui = true;
            return;
        }
        let ao = self.ao;
        let mut t = cands.iter().copied().find(|&t| self.g.fronts.iter().any(|f| f.o == ao && f.t == Some(t)) || self.front_geom(t).is_some()).unwrap_or(cands[0]);
        // the arrow lies wholly in an enemy we don't border (e.g. South Korea behind North Korea): it goes to
        // the front against another enemy at war that stands closest to the arrow, and the attack goes through
        if !self.g.fronts.iter().any(|f| f.o == ao && f.t == Some(t)) && self.front_geom(t).is_none() {
            let me = self.ao;
            let s0 = p[0];
            let mut best: Option<(u16, f32)> = None;
            for f in &self.g.fronts {
                if f.o != me {
                    continue;
                }
                let ft = match f.t {
                    Some(ft) if self.at_war(me, ft) => ft,
                    _ => continue,
                };
                let d = f.line.iter().map(|q| (q[0] - s0[0]).hypot(q[1] - s0[1])).fold(f32::MAX, f32::min);
                if best.map(|b| d < b.1).unwrap_or(true) {
                    best = Some((ft, d));
                }
            }
            if best.is_none() {
                for w in self.wars_of(me) {
                    if let Some((pts, _)) = self.front_geom(w) {
                        let d = pts.iter().map(|q| (q[0] - s0[0]).hypot(q[1] - s0[1])).fold(f32::MAX, f32::min);
                        if best.map(|b| d < b.1).unwrap_or(true) {
                            best = Some((w, d));
                        }
                    }
                }
            }
            if let Some((ft, _)) = best {
                t = ft;
            }
        }
        if let Some(fi) = self.front_vs(t, &p) {
            // a new plan over a running offensive: that offensive ends first (its groups go back to the line)
            if self.g.fronts[fi].exec {
                self.abort_op(fi, OP_CANCEL);
            } else {
                self.op_reset(fi);
            }
            self.g.fronts[fi].plan = Some(p);
            let s = format!("План готов ({}) · нажмите «Наступать»", self.nm(t));
            self.toast(s);
        }
        self.dirty_ui = true;
    }
    pub fn order_path(&mut self, di: usize, p: &[[f32; 2]]) -> bool {
        let (mut x, mut y) = (self.g.divs[di].x, self.g.divs[di].y);
        let mut out: Vec<[f32; 3]> = Vec::new();
        let step = (p.len() / 12).max(1);
        let mut i = step - 1;
        while i < p.len() {
            let q = p[i.min(p.len() - 1)];
            let mut tx = q[0];
            while tx - x > MW / 2.0 {
                tx -= MW;
            }
            while tx - x < -MW / 2.0 {
                tx += MW;
            }
            let r = self.region_at(tx, q[1]);
            if r < 0 || !self.can_enter(r as u32) {
                break;
            }
            match self.grid_route(x, y, tx, q[1]) {
                None => break,
                Some(g) => {
                    for pp in g {
                        out.push([pp[0], pp[1], -1.0]);
                    }
                }
            }
            x = tx;
            y = q[1];
            i += step;
        }
        if out.is_empty() {
            return false;
        }
        let r = self.region_at(x, y);
        if let Some(l) = out.last_mut() {
            l[2] = r as f32;
        }
        let d = &mut self.g.divs[di];
        d.path = out;
        d.hold = false;
        d.pf = 0;
        d.p_tot = Sim::path_km(d);
        d.p_done = 0.0;
        true
    }

    // ---------------- plan execution ----------------
    pub fn build_area(&mut self, fi: usize) {
        let me = self.ao;
        let f = &self.g.fronts[fi];
        let p = f.plan.clone().unwrap_or_default();
        if p.len() < 2 {
            return;
        }
        let ds = self.plan_divs(f);
        let (sx, sy) = (GW as f32 / MW, GH as f32 / MH);
        let side = |x: f32, y: f32| -> i32 {
            let (mut bd, mut bs, mut end) = (f32::MAX, 0i32, false);
            for i in 1..p.len() {
                let (ax, ay) = (p[i - 1][0], p[i - 1][1]);
                let (dx, dy) = (p[i][0] - ax, p[i][1] - ay);
                let l2 = if dx * dx + dy * dy != 0.0 { dx * dx + dy * dy } else { 1e-9 };
                let mut u = ((x - ax) * dx + (y - ay) * dy) / l2;
                let e = (i == 1 && u < 0.0) || (i == p.len() - 1 && u > 1.0);
                u = u.clamp(0.0, 1.0);
                let d = (ax + u * dx - x).powi(2) + (ay + u * dy - y).powi(2);
                if d < bd {
                    bd = d;
                    end = e;
                    let cr = dx * (y - ay) - dy * (x - ax);
                    bs = if cr > 0.0 { 1 } else if cr < 0.0 { -1 } else { 0 };
                }
            }
            if end {
                0
            } else {
                bs
            }
        };
        // the plan only covers land near its arrow: up to how far our own land lies from the arrow (plus a
        // margin), never the whole front (a short arrow at one end of a long front stays a local operation)
        let dist2 = |x: f32, y: f32| -> f32 {
            let mut bd = f32::MAX;
            for i in 1..p.len() {
                let (ax, ay) = (p[i - 1][0], p[i - 1][1]);
                let (dx, dy) = (p[i][0] - ax, p[i][1] - ay);
                let l2 = (dx * dx + dy * dy).max(1e-9);
                let u = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
                bd = bd.min((ax + u * dx - x).powi(2) + (ay + u * dy - y).powi(2));
            }
            bd
        };
        let alen = pl_len(&p, 0.0).last().copied().unwrap_or(0.0);
        let mut dfar = 0f32;
        {
            let c = pl_len(&p, 0.0);
            for i in 0..=24 {
                let q = pl_at(&p, &c, i as f32 / 24.0);
                let d = self.snap_mine(q[0], q[1], 180).map(|m| (m[0] - q[0]).hypot(m[1] - q[1])).unwrap_or(90.0);
                dfar = dfar.max(d);
            }
        }
        let dmax = (dfar + 6.0).max(alen * 0.3).clamp(8.0, 90.0);
        let dmax2 = dmax * dmax;
        let mut s: i32 = 0;
        {
            // which side of the arrow our land is on, judged by our land next to the arrow
            let (mut bx0, mut by0, mut bx1, mut by1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for q in &p {
                bx0 = bx0.min(q[0]);
                by0 = by0.min(q[1]);
                bx1 = bx1.max(q[0]);
                by1 = by1.max(q[1]);
            }
            let (i0, i1) = (((bx0 - dmax) * sx) as i32, ((bx1 + dmax) * sx) as i32);
            let (j0, j1) = ((((by0 - dmax) * sy) as i32).max(1), (((by1 + dmax) * sy) as i32).min(GH as i32 - 2));
            for j in (j0..=j1).step_by(3) {
                for ii in (i0..=i1).step_by(3) {
                    let k = j as usize * GW + ii.rem_euclid(GW as i32) as usize;
                    if self.w.reg[k] == 0 || self.ctrl_of(k) != me {
                        continue;
                    }
                    let (x, y) = ((ii as f32 + 0.5) / sx, (j as f32 + 0.5) / sy);
                    if dist2(x, y) <= dmax2 {
                        s += side(x, y);
                    }
                }
            }
        }
        if s == 0 {
            for &di in &ds {
                s += side(self.g.divs[di].x, self.g.divs[di].y);
            }
        }
        if s == 0 {
            if let Some(l0) = &f.line0 {
                for q in l0 {
                    s += side(q[0], q[1]);
                }
            }
        }
        let s = if s > 0 { 1 } else if s < 0 { -1 } else { 1 };
        let mut bar: HashSet<usize> = HashSet::new();
        for i in 1..p.len() {
            let (ax, ay, bx, by) = (p[i - 1][0] * sx, p[i - 1][1] * sy, p[i][0] * sx, p[i][1] * sy);
            let n = ((bx - ax).hypot(by - ay) * 2.0).ceil() as i32 + 1;
            for q in 0..=n {
                let x = (ax + (bx - ax) * q as f32 / n as f32).floor() as i32;
                let y = (ay + (by - ay) * q as f32 / n as f32).floor() as i32;
                if y < 1 || y >= GH as i32 - 1 {
                    continue;
                }
                let k = y as usize * GW + x.rem_euclid(GW as i32) as usize;
                bar.insert(k);
                bar.insert(k + 1);
                bar.insert(k + GW);
            }
        }
        let en = |k: usize| -> bool {
            if self.w.reg[k] == 0 {
                return false;
            }
            let c = self.ctrl_of(k);
            c != me && (self.g.owner[self.w.reg[k] as usize - 1] == me || self.at_war(me, c))
        };
        for (a, b) in [(p[1], p[0]), (p[p.len() - 2], p[p.len() - 1])] {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-6);
            for q in 1..=80 {
                let x = b[0] + dx / l * q as f32 * 0.25;
                let y = b[1] + dy / l * q as f32 * 0.25;
                let j = (y * sy).floor() as i32;
                if j < 1 || j >= GH as i32 - 1 {
                    break;
                }
                let k = j as usize * GW + ((x * sx).floor() as i32).rem_euclid(GW as i32) as usize;
                if !en(k) {
                    break;
                }
                bar.insert(k);
                bar.insert(k + 1);
                bar.insert(k + GW);
            }
        }
        // the reach of the plan wavers smoothly along its edge (no ruler-straight limit to the advance)
        let seed = self.g.fronts[fi].id as f32 * 1.37;
        let wob = |k: usize| -> f32 {
            let (x, y) = ((k % GW) as f32, (k / GW) as f32);
            1.0 + 0.16 * (x * 0.071 + seed).sin() * (y * 0.053 - seed).cos() + 0.1 * (x * 0.19 + y * 0.13 + seed * 2.0).sin()
        };
        let ok = |k: usize| !bar.contains(&k) && en(k) && dist2(((k % GW) as f32 + 0.5) / sx, ((k / GW) as f32 + 0.5) / sy) <= dmax2 * wob(k) * wob(k);
        let mut sd: HashMap<usize, i32> = HashMap::new();
        let mut side_k = |k: usize| -> i32 {
            *sd.entry(k).or_insert_with(|| side(((k % GW) as f32 + 0.5) / sx, ((k / GW) as f32 + 0.5) / sy))
        };
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for q in &p {
            x0 = x0.min(q[0]);
            x1 = x1.max(q[0]);
            y0 = y0.min(q[1]);
            y1 = y1.max(q[1]);
        }
        let mg = (dmax * sx).ceil() as i32 + 2;
        let gx0 = (x0 * sx).floor() as i32 - mg;
        let gx1 = (x1 * sx).ceil() as i32 + mg;
        let gy0 = ((y0 * sy).floor() as i32 - mg).max(1);
        let gy1 = ((y1 * sy).ceil() as i32 + mg).min(GH as i32 - 2);
        let mut seeds = Vec::new();
        for j in gy0..=gy1 {
            for ii in gx0..=gx1 {
                let k = j as usize * GW + ii.rem_euclid(GW as i32) as usize;
                if !ok(k) {
                    continue;
                }
                let nb = (self.w.reg[k - 1] != 0 && self.ctrl_of(k - 1) == me)
                    || (self.w.reg[k + 1] != 0 && self.ctrl_of(k + 1) == me)
                    || (self.w.reg[k - GW] != 0 && self.ctrl_of(k - GW) == me)
                    || (self.w.reg[k + GW] != 0 && self.ctrl_of(k + GW) == me);
                if nb {
                    seeds.push(k);
                }
            }
        }
        let flood = |strict: bool, side_k: &mut dyn FnMut(usize) -> i32| -> (Vec<u32>, HashSet<u32>) {
            let mut a: HashSet<u32> = HashSet::new();
            let mut order = Vec::new();
            let mut st = Vec::new();
            for &k in &seeds {
                let sv = side_k(k);
                if if strict { sv != s } else { sv == -s } {
                    continue;
                }
                if a.insert(k as u32) {
                    order.push(k as u32);
                    st.push(k);
                }
            }
            while let Some(k) = st.pop() {
                if a.len() >= 400000 {
                    break;
                }
                for o in [-1i64, 1, -(GW as i64), GW as i64] {
                    let n = (k as i64 + o) as usize;
                    if n < GW || n >= GW * (GH - 1) || a.contains(&(n as u32)) || !ok(n) {
                        continue;
                    }
                    if strict && side_k(n) != s {
                        continue;
                    }
                    a.insert(n as u32);
                    order.push(n as u32);
                    st.push(n);
                }
            }
            (order, a)
        };
        let (mut all, mut set) = flood(false, &mut side_k);
        let far = all.iter().filter(|&&k| side_k(k as usize) == -s).count();
        if far as f32 > all.len() as f32 * 0.05 || all.len() >= 400000 {
            let r = flood(true, &mut side_k);
            all = r.0;
            set = r.1;
        }
        // an arrow that cuts the enemy apart (from our border to the sea or another border): the whole piece it
        // cuts off on our side is the target, not only a band along the arrow. The arrow (carried on to the edge
        // of the enemy's land) is a wall; the enemy land reachable from our border without crossing it is the
        // piece (the one holding most of our front with that enemy). It counts only if the arrow really cut: the
        // piece touches the arrow and leaves the enemy at least 8% of its land (otherwise the band stays)
        // (the same for the player and the computer; the computer's walk is kept shorter, its operations start
        // many times a day)
        {
            let tt = self.g.fronts[fi].t;
            let tot_enemy: u64 = tt.map(|t| self.terr(t).iter().map(|&r| self.w.rc[r as usize] as u64).sum()).unwrap_or(0);
            // only the land of this front's enemy (a war with its neighbours must not join them into one piece)
            let en_t = |k: usize| -> bool { self.w.reg[k] != 0 && Some(self.ctrl_of(k)) == tt };
            let lim = ((tot_enemy as f64 * 0.92) as usize).min(if me == self.g.player { 1_500_000 } else { 200_000 });
            let mut seen: HashSet<u32> = HashSet::new();
            let mut keep: Vec<u32> = Vec::new();
            let mut best_front = 0usize;
            let nb4 = |k: usize| -> [usize; 4] {
                let (x, y) = (k % GW, k / GW);
                [y * GW + (x + GW - 1) % GW, y * GW + (x + 1) % GW, k - GW, k + GW]
            };
            // where our front with this enemy runs: the piece holding most of it is the one cut off for us
            let mut fseeds: Vec<usize> = seeds.clone();
            for q in self.g.fronts[fi].line.iter() {
                let k0 = self.cell_at(q[0], q[1]);
                let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
                for dj in -1i64..=1 {
                    for di in -1i64..=1 {
                        let j = cj + dj;
                        if j >= 1 && j < GH as i64 - 1 {
                            fseeds.push(j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize);
                        }
                    }
                }
            }
            let fset: HashSet<usize> = fseeds.iter().copied().filter(|&k| !bar.contains(&k) && en_t(k)).collect();
            for &s0 in &fseeds {
                if seen.contains(&(s0 as u32)) || bar.contains(&s0) || !en_t(s0) {
                    continue;
                }
                let mut comp: Vec<u32> = vec![s0 as u32];
                let mut st = vec![s0];
                seen.insert(s0 as u32);
                let (mut touch, mut big) = (false, false);
                while let Some(k) = st.pop() {
                    for n in nb4(k) {
                        if n < GW || n >= GW * (GH - 1) {
                            continue;
                        }
                        if bar.contains(&n) {
                            touch = true;
                            continue;
                        }
                        if seen.contains(&(n as u32)) || !en_t(n) {
                            continue;
                        }
                        seen.insert(n as u32);
                        comp.push(n as u32);
                        st.push(n);
                    }
                    if comp.len() > lim {
                        big = true;
                        break;
                    }
                }
                if big {
                    // the arrow does not cut the country (or the walk was cut short): no piece at all
                    keep.clear();
                    break;
                }
                if !touch || lim == 0 {
                    continue;
                }
                let nf = comp.iter().filter(|&&k| fset.contains(&(k as usize))).count();
                if nf > best_front {
                    best_front = nf;
                    keep = comp;
                }
            }
            if keep.len() > all.len() {
                set = keep.iter().copied().collect();
                all = keep;
            }
        }
        all.sort();
        let c = pl_len(&p, 0.0);
        let mut cache: HashMap<usize, f32> = HashMap::new();
        let t: Vec<f32> = all
            .iter()
            .map(|&k| {
                let k = k as usize;
                let bk = ((k / GW) / 3) * 2048 + (k % GW) / 3;
                *cache.entry(bk).or_insert_with(|| pl_proj(&p, &c, ((k % GW) as f32 + 0.5) / sx, ((k / GW) as f32 + 0.5) / sy))
            })
            .collect();
        let ix: HashMap<u32, u32> = all.iter().enumerate().map(|(i, &k)| (k, i as u32)).collect();
        let id = self.g.fronts[fi].id;
        self.parea.insert(id, Area { cells: all, t, set, ix, nd: 0, tot: vec![], tot_n: 0, lv_h: 0, left: 0, fr: vec![], in_l: vec![], gen: 0, lf: vec![], rem: vec![], fl: vec![], seq: 0, ov: 0 });
    }

    pub fn plan_bubble(&mut self, di: usize) {
        if self.g.divs[di].eng > 0 {
            return;
        }
        let pf = self.g.divs[di].pf;
        let me = self.ao;
        let (cx, cy, r) = {
            let d = &mut self.g.divs[di];
            let cx = ((d.x % MW) + MW) % MW * GW as f32 / MW;
            let cy = d.y * GH as f32 / MH;
            d.dist += 0.7;
            let t = d.dist / 5.0;
            let sd = d.id as f32 * 7.13;
            (cx, cy, 1.6 + 0.6 * (t * 0.83 + sd).sin() + 0.4 * (t * 2.1 + sd * 1.7).sin())
        };
        if !self.parea.contains_key(&pf) {
            return;
        }
        let mut any = false;
        for _pass in 0..2 {
            for j in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
                for ii in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
                    let (dx, dy) = (ii as f32 + 0.5 - cx, j as f32 + 0.5 - cy);
                    if dx * dx + dy * dy > r * r || j < 1 || j >= GH as i32 - 1 {
                        continue;
                    }
                    let i = j as usize * GW + ii.rem_euclid(GW as i32) as usize;
                    if !self.parea[&pf].set.contains(&(i as u32)) || self.ctrl_of(i) == me {
                        continue;
                    }
                    let nb = (self.w.reg[i - 1] != 0 && self.ctrl_of(i - 1) == me)
                        || (self.w.reg[i + 1] != 0 && self.ctrl_of(i + 1) == me)
                        || (self.w.reg[i - GW] != 0 && self.ctrl_of(i - GW) == me)
                        || (self.w.reg[i + GW] != 0 && self.ctrl_of(i + GW) == me);
                    if !nb {
                        continue;
                    }
                    if self.cap_cell(me, i) {
                        any = true;
                    }
                }
            }
        }
        if any {
            self.dbl.push(([cx - r, cy - r, cx + r, cy + r], me));
        }
    }

    fn clean_holes(&mut self, id: u32) {
        let me = self.ao;
        let (mut x0, mut y0, mut x1, mut y1) = (GW, GH, 0usize, 0usize);
        if let Some(a) = self.parea.get(&id) {
            for &k in &a.cells {
                let (x, y) = (k as usize % GW, k as usize / GW);
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        } else {
            return;
        }
        if x1 < x0 {
            return;
        }
        let (x0, y0, x1, y1) = (x0.saturating_sub(6).max(1), y0.saturating_sub(6).max(1), (x1 + 6).min(GW - 2), (y1 + 6).min(GH - 2));
        let w = x1 - x0 + 1;
        let mut seen = vec![0u8; w * (y1 - y0 + 1)];
        let l = |k: usize| (k / GW - y0) * w + k % GW - x0;
        let mut out = Vec::new();
        for j in y0..=y1 {
            for i in x0..=x1 {
                let k0 = j * GW + i;
                if seen[l(k0)] != 0 || self.w.reg[k0] == 0 {
                    continue;
                }
                if self.ctrl_of(k0) == me {
                    seen[l(k0)] = 1;
                    continue;
                }
                let mut comp = vec![k0];
                let mut st = vec![k0];
                seen[l(k0)] = 1;
                let mut open = false;
                // edges against our land vs against water: an island off the coast (only water around) is not a hole
                let (mut mine_e, mut water_e) = (0u32, 0u32);
                while let Some(k) = st.pop() {
                    for o in [-1i64, 1, -(GW as i64), GW as i64] {
                        let n = (k as i64 + o) as usize;
                        let (x, y) = (n % GW, n / GW);
                        if x < x0 || x > x1 || y < y0 || y > y1 {
                            open = true;
                            continue;
                        }
                        if self.w.reg[n] == 0 {
                            water_e += 1;
                            continue;
                        }
                        if self.ctrl_of(n) == me {
                            mine_e += 1;
                            continue;
                        }
                        if seen[l(n)] != 0 {
                            continue;
                        }
                        seen[l(n)] = 1;
                        st.push(n);
                        comp.push(n);
                    }
                }
                if !open && comp.len() <= 120 && mine_e >= 3 && mine_e >= water_e {
                    for k in comp {
                        let c = self.ctrl_of(k);
                        if self.g.owner[self.w.reg[k] as usize - 1] == me || self.at_war(me, c) {
                            out.push(k as u32);
                        }
                    }
                }
            }
        }
        if !out.is_empty() {
            self.queue_pocket(me, out);
        }
    }

    pub fn plan_tick(&mut self, fi: usize) {
        // routes are laid within a time budget per pass; divisions left over get theirs in the next hours
        let t_route = std::time::Instant::now();
        let mut routed = 0;
        let me = self.ao;
        if !self.op_sanitize(fi) {
            return;
        }
        let ds = self.atk_divs(&self.g.fronts[fi]);
        let id = self.g.fronts[fi].id;
        if ds.is_empty() {
            self.abort_op(fi, OP_NO_ATK);
            return;
        }
        if !self.parea.contains_key(&id) {
            self.build_area(fi);
        }
        let mut a = match self.parea.remove(&id) {
            Some(a) => a,
            None => {
                self.abort_op(fi, OP_EXHAUSTED);
                return;
            }
        };
        let n = ds.len();
        let plan = self.g.fronts[fi].plan.clone().unwrap_or_default();
        if a.nd != n {
            let pc = pl_len(&plan, 0.0);
            let mut o: Vec<(usize, f32)> = ds.iter().map(|&d| (d, pl_proj(&plan, &pc, self.g.divs[d].x, self.g.divs[d].y))).collect();
            o.sort_by(|x, y| x.1.partial_cmp(&y.1).unwrap());
            for (i, (d, _)) in o.iter().enumerate() {
                self.g.divs[*d].ln = Some(i);
            }
            a.nd = n;
        }
        if a.tot_n != n {
            a.tot = vec![0; n];
            for i in 0..a.cells.len() {
                a.tot[lane_of(a.t[i], n)] += 1;
            }
            a.tot_n = n;
            a.rem.clear();
        }
        // what is still to be taken (per cell and per lane) and the frontier among it: kept up to date from the
        // cells that changed hands since the last pass, with a full pass once a day (or when the log ran over,
        // or provinces changed owner) — not a walk over the whole area every hour
        let seq_now = self.clog_base + self.clog.len() as u64;
        let full = a.lf.len() != a.cells.len() || a.rem.len() != n || a.seq < self.clog_base || self.g.hour - a.lv_h >= CFG.plan_full_ticks || a.ov != self.owner_ver;
        if full {
            let nc = a.cells.len();
            a.lf = vec![0; nc];
            a.fr = vec![0; nc];
            a.rem = vec![0; n];
            a.fl.clear();
            a.left = 0;
            for i in 0..nc {
                let k = a.cells[i] as usize;
                if self.ctrl_of(k) != me {
                    a.lf[i] = 1;
                    a.rem[lane_of(a.t[i], n)] += 1;
                    a.left += 1;
                    if self.is_frontier(k) {
                        a.fr[i] = 1;
                        a.fl.push(i as u32);
                    }
                }
            }
            a.lv_h = self.g.hour;
            a.ov = self.owner_ver;
        } else {
            let from = (a.seq - self.clog_base) as usize;
            for q in from..self.clog.len() {
                let c = self.clog[q] as i64;
                for o in [0i64, -1, 1, -(GW as i64), GW as i64] {
                    let k = c + o;
                    if k < 0 || k >= (GW * GH) as i64 {
                        continue;
                    }
                    let j = match a.ix.get(&(k as u32)) {
                        Some(&j) => j as usize,
                        None => continue,
                    };
                    let l = (self.ctrl_of(k as usize) != me) as u8;
                    if l != a.lf[j] {
                        let ln = lane_of(a.t[j], n);
                        if l == 1 {
                            a.rem[ln] += 1;
                            a.left += 1;
                        } else {
                            a.rem[ln] -= 1;
                            a.left -= 1;
                        }
                        a.lf[j] = l;
                    }
                    let f = (l == 1 && self.is_frontier(k as usize)) as u8;
                    if f == 1 && a.fr[j] == 0 {
                        a.fl.push(j as u32);
                    }
                    a.fr[j] = f;
                }
            }
        }
        a.seq = seq_now;
        let rem = a.rem.clone();
        // progress: the fewest enemy cells left so far, and when that low was reached (a gain counts once it is
        // worth half a percent of the area, so a cell won and lost again is no progress)
        {
            let h = self.g.hour;
            let f = &mut self.g.fronts[fi];
            if f.op_left0 == usize::MAX {
                f.op_left0 = a.left;
                f.op_best = a.left;
            }
            let step = (f.op_left0 / 200).max(2);
            if a.left + step <= f.op_best || (a.left < f.op_best && a.left == 0) {
                f.op_best = a.left;
                f.op_best_h = h;
            }
        }
        if a.left == 0 {
            self.parea.insert(id, a);
            for &d in &ds {
                if self.g.divs[d].tk.is_some() {
                    self.g.divs[d].path.clear();
                    self.g.divs[d].tk = None;
                }
            }
            self.finish_plan(fi, &ds);
            return;
        }
        let tot = a.tot.clone();
        let prog = |l: usize, rem: &Vec<i32>| if tot[l] != 0 { 1.0 - rem[l] as f32 / tot[l] as f32 } else { 1.0 };
        // frontier flags / lane lists
        if a.fr.len() != a.cells.len() {
            a.fr = vec![0; a.cells.len()];
        }
        if a.in_l.len() != a.cells.len() {
            a.in_l = vec![0; a.cells.len()];
        }
        let mut built = false;
        let mut ll: Vec<Vec<u32>> = Vec::new();
        let mut fa: Vec<u32> = Vec::new();
        // whether any attacker still has (or found) enemy land to go for this hour
        let mut busy = false;
        // spots (6x6 map cells) other attackers are already going for
        let mut claimed: HashSet<usize> = ds.iter().filter_map(|&d| self.g.divs[d].tk).map(|t| (t as usize / GW) / 6 * 4096 + (t as usize % GW) / 6).collect();
        for &di in &ds {
            let own = self.g.divs[di].ln.unwrap_or(0).min(n - 1);
            let tk = self.g.divs[di].tk;
            // in battle: the attack is going on right here
            if self.g.divs[di].eng > 0 {
                busy = true;
            }
            if !self.g.divs[di].path.is_empty() {
                if let Some(t) = tk {
                    if self.ctrl_of(t as usize) != me {
                        busy = true;
                        continue;
                    }
                    // its target was taken meanwhile, but it is still far away: it keeps marching toward the
                    // front and picks a new target on the way in (not a new long route every time a cell falls)
                    let (tx, ty) = (((t as usize % GW) as f32 + 0.5) * MW / GW as f32, ((t as usize / GW) as f32 + 0.5) * MH / GH as f32);
                    let dv = &self.g.divs[di];
                    let mut ex = (dv.x - tx).abs();
                    if ex > MW / 2.0 {
                        ex = MW - ex;
                    }
                    if ex.hypot(dv.y - ty) > 8.0 {
                        continue;
                    }
                }
            }
            if self.g.divs[di].path.is_empty() {
                if let Some(t) = tk {
                    if self.ctrl_of(t as usize) != me {
                        self.g.divs[di].pf = id;
                        self.caplog = Some(Vec::new());
                        self.parea.insert(id, a);
                        self.plan_bubble(di);
                        a = self.parea.remove(&id).unwrap();
                        let lg = self.caplog.take().unwrap_or_default();
                        if built {
                            for c in lg {
                                for o in [0i64, -1, 1, -(GW as i64), GW as i64] {
                                    let k = (c as i64 + o) as u32;
                                    if let Some(&j) = a.ix.get(&k) {
                                        if a.lf[j as usize] == 0 {
                                            continue;
                                        }
                                        let f = (self.ctrl_of(k as usize) != me && self.is_frontier(k as usize)) as u8;
                                        if f == 1 && a.fr[j as usize] == 0 {
                                            ll[lane_of(a.t[j as usize], n)].push(j);
                                            fa.push(j);
                                        }
                                        a.fr[j as usize] = f;
                                    }
                                }
                            }
                        }
                        self.g.divs[di].tk = None;
                    }
                }
            }
            if routed >= 3 && t_route.elapsed().as_secs_f64() > 0.012 {
                // left for the next hour: not a sign that nothing is reachable
                busy = true;
                continue;
            }
            let mut lane = own;
            if rem[own] == 0 {
                let mut bd = usize::MAX;
                for l in 0..n {
                    if rem[l] != 0 && (l as i64 - own as i64).unsigned_abs() as usize <= bd {
                        if ((l as i64 - own as i64).unsigned_abs() as usize) < bd {
                            bd = (l as i64 - own as i64).unsigned_abs() as usize;
                            lane = l;
                        }
                    }
                }
            } else {
                let (mut lo, mut lp) = (None, 2.0f32);
                for l in [own as i64 - 1, own as i64 + 1] {
                    if l >= 0 && (l as usize) < n && rem[l as usize] != 0 {
                        let pv = prog(l as usize, &rem);
                        if pv < lp {
                            lp = pv;
                            lo = Some(l as usize);
                        }
                    }
                }
                if let Some(lo) = lo {
                    if prog(own, &rem) > lp + CFG.plan_gap {
                        lane = lo;
                    }
                }
            }
            if !built {
                built = true;
                ll = vec![Vec::new(); n];
                fa.clear();
                a.gen = a.gen.wrapping_add(1);
                let g = a.gen;
                // the frontier list: stale and repeated entries dropped
                let (fr, in_l) = (&a.fr, &mut a.in_l);
                a.fl.retain(|&j| {
                    let j = j as usize;
                    if fr[j] == 1 && in_l[j] != g {
                        in_l[j] = g;
                        true
                    } else {
                        false
                    }
                });
                for &i in &a.fl {
                    ll[lane_of(a.t[i as usize], n)].push(i);
                    fa.push(i);
                }
            }
            let (dx, dy) = (self.g.divs[di].x * GW as f32 / MW, self.g.divs[di].y * GH as f32 / MH);
            if let Some(t) = self.g.divs[di].tk {
                claimed.remove(&((t as usize / GW) / 6 * 4096 + (t as usize % GW) / 6));
            }
            let (mut bk, mut bd, mut bi) = (-1i64, f32::MAX, u32::MAX);
            // the advance takes the front line forward as a whole: first only 'solid' frontier cells (with plenty
            // of our land around them), so an attacker never keeps biting the tip of its own thin corridor and
            // drags a long finger deep into the enemy; a tip only when nothing else is left
            // passes: solid cells of its own lane, solid cells of the two neighbouring lanes, any cell of its own
            // lane, then anything left
            let nb_l: Vec<u32> = [lane as i64 - 1, lane as i64 + 1].iter().filter(|&&l| l >= 0 && (l as usize) < n).flat_map(|&l| ll[l as usize].iter().copied()).collect();
            // first: a solid stretch of the enemy right in front of the division (within ~6 map units) that no
            // other attacker is going for — each division pushes ahead from where it stands, side by side,
            // instead of all of them crowding onto one spot; then the lanes as before
            for pass in 0..5 {
                let lst: &[u32] = match pass {
                    0 => &fa,
                    1 | 3 => &ll[lane],
                    2 => &nb_l,
                    _ => &fa,
                };
                let need_solid = pass < 3;
                let near_only = pass == 0;
                for &ii in lst.iter() {
                    if a.fr[ii as usize] == 0 {
                        continue;
                    }
                    let k = a.cells[ii as usize] as usize;
                    let (x, y) = ((k % GW) as f32, (k / GW) as f32);
                    let mut ex = (x - dx).abs();
                    if ex > GW as f32 / 2.0 {
                        ex = GW as f32 - ex;
                    }
                    let dd = ex * ex + (y - dy) * (y - dy);
                    if near_only && (dd > 150.0 || claimed.contains(&((k / GW) / 6 * 4096 + (k % GW) / 6))) {
                        continue;
                    }
                    if (dd < bd || (dd == bd && ii < bi)) && (!need_solid || self.solid_front(me, k)) {
                        bd = dd;
                        bk = k as i64;
                        bi = ii;
                    }
                }
                if bk >= 0 {
                    break;
                }
            }
            if bk < 0 {
                self.g.divs[di].tk = None;
                continue;
            }
            let bk = bk as usize;
            claimed.insert((bk / GW) / 6 * 4096 + (bk % GW) / 6);
            let tx = ((bk % GW) as f32 + 0.5) * MW / GW as f32;
            let ty = ((bk / GW) as f32 + 0.5) * MH / GH as f32;
            self.g.divs[di].tk = Some(bk as u32);
            let rr = self.w.reg[bk] as u32 - 1;
            // over our own land first: a target next to our land is found quickly, so a search that has to
            // explore far is given up early (the second search goes over any passable land)
            self.route_own = true;
            self.astar_cap = 25_000;
            routed += 1;
            let mut okr = self.order_div(di, tx, ty, rr, true);
            self.route_own = false;
            if !okr {
                let dv = &self.g.divs[di];
                self.astar_cap = astar_cap_for((dv.x - tx).hypot(dv.y - ty), 6.0, 20_000, 150_000);
                okr = self.order_div(di, tx, ty, rr, true);
            }
            self.astar_cap = 400_000;
            if !okr {
                self.g.divs[di].tk = None;
            } else {
                busy = true;
                self.g.divs[di].pf = id;
                self.g.divs[di].hold = true;
            }
        }
        let left = a.left;
        self.parea.insert(id, a);
        let h = self.g.hour;
        if busy {
            self.g.fronts[fi].op_tgt_h = h;
        } else if h - self.g.fronts[fi].op_tgt_h >= OP_EXHAUST_H {
            // a whole day with no attacker able to reach anything of the enemy in the area (the rest lies over
            // water, behind a neutral border or deep in a pocket the ring will take): the offensive is over —
            // won if most of the area is ours, otherwise stopped where it stands
            let l0 = self.g.fronts[fi].op_left0.max(1);
            if left * 5 <= l0 {
                self.finish_plan(fi, &ds);
            } else {
                if self.g.fronts[fi].o == self.g.player {
                    self.say("Наступление остановлено: дальше в области плана пройти нельзя");
                }
                self.abort_op(fi, OP_EXHAUSTED);
            }
        }
    }
    fn finish_plan(&mut self, fi: usize, ds: &[usize]) {
        let id = self.g.fronts[fi].id;
        self.clean_holes(id);
        // whatever the advance cut off surrenders now, not up to half a day later
        self.close_pockets();
        let all = self.plan_divs(&self.g.fronts[fi]);
        let ds: Vec<usize> = if all.is_empty() { ds.to_vec() } else { all };
        let ds: &[usize] = &ds;
        let pl = self.g.fronts[fi].plan.clone().unwrap_or_default();
        self.ai.os[OP_DONE] += 1;
        self.ai.op_hours += self.g.hour - self.g.fronts[fi].op_h0;
        self.op_reset(fi);
        if self.g.fronts[fi].t.is_some() {
            match self.front_upd(fi) {
                Some(pts) => {
                    self.g.fronts[fi].line = pts;
                    for &d in ds {
                        self.g.divs[d].cv = None;
                    }
                    self.cover_front(fi, true);
                }
                None => {
                    self.g.fronts[fi].line = pl.clone();
                    self.send_along(ds, &pl);
                }
            }
        } else {
            self.g.fronts[fi].line = pl.clone();
            self.send_along(ds, &pl);
        }
        self.say("Наступление завершено: область захвачена");
        self.rebalance_from(fi, false);
        self.dirty_ui = true;
    }
    // after an offensive: if another front against an enemy is much thinner, a couple of divisions from this
    // one (those closest to it) are sent there
    // `idle_only`: only divisions already standing at their posts leave (the daily check: whoever is still
    // marching keeps going; once reinforcements have arrived, the surplus moves on and the rest stay)
    fn rebalance_from(&mut self, fi: usize, idle_only: bool) {
        let me = self.ao;
        let n0 = self.g.fronts[fi].divs.len();
        if n0 < 5 || self.g.fronts[fi].t.is_none() || self.g.fronts[fi].exec {
            return;
        }
        let flen = |l: &[[f32; 2]]| -> f32 {
            let mut s = 0.0;
            for i in 1..l.len() {
                let d = (l[i][0] - l[i - 1][0]).hypot(l[i][1] - l[i - 1][1]);
                if d < 3.0 {
                    s += d;
                }
            }
            s
        };
        let s0 = flen(&self.g.fronts[fi].line) / n0 as f32;
        let mut best: Option<(usize, f32)> = None;
        for fj in 0..self.g.fronts.len() {
            let f = &self.g.fronts[fj];
            if fj == fi || f.o != me || f.exec || f.line.len() < 2 {
                continue;
            }
            let t = match f.t {
                Some(t) => t,
                None => continue,
            };
            if !self.at_war(me, t) {
                continue;
            }
            let sj = flen(&f.line) / f.divs.len().max(1) as f32;
            if sj > s0 * 1.6 && sj > CFG.sector_len && best.map(|b| sj > b.1).unwrap_or(true) {
                best = Some((fj, sj));
            }
        }
        let (fj, sj) = match best {
            Some(b) => b,
            None => return,
        };
        let m = (if sj > s0 * 3.0 { 3 } else { 2 }).min(n0 - 3);
        let tl = self.g.fronts[fj].line.clone();
        let mut cand: Vec<(f32, u32)> = self
            .plan_divs(&self.g.fronts[fi])
            .into_iter()
            .filter(|&d| !idle_only || self.g.divs[d].path.is_empty())
            .map(|d| {
                let dv = &self.g.divs[d];
                let bd = tl.iter().step_by(3).map(|q| (q[0] - dv.x).hypot(q[1] - dv.y)).fold(f32::MAX, f32::min);
                (bd, dv.id)
            })
            .collect();
        cand.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mv: Vec<u32> = cand.iter().take(m).map(|c| c.1).collect();
        if mv.is_empty() {
            return;
        }
        self.g.fronts[fi].divs.retain(|id| !mv.contains(id));
        self.g.fronts[fj].divs.extend_from_slice(&mv);
        for &id in &mv {
            if let Some(i) = self.div_index(id) {
                let d = &mut self.g.divs[i];
                d.cv = None;
                d.tk = None;
                d.ln = None;
                d.pf = 0;
            }
        }
        self.cover_front(fi, true);
        self.cover_front(fj, true);
        let t = self.g.fronts[fj].t.unwrap();
        if me == self.g.player {
            let s = format!("{} див. переброшены на фронт · {}", mv.len(), self.nm(t));
            self.add_log(s.clone());
            self.toast(s);
        }
    }
    // start the offensive of one front (its plan must be set): false if the plan area holds no enemy land.
    // All or nothing: everything is worked out first (area, strike group) and only then put in place; a start
    // that fails leaves the front exactly as it was
    pub fn exec_front(&mut self, fi: usize) -> bool {
        if self.g.fronts[fi].plan.is_none() || self.g.fronts[fi].exec {
            return false;
        }
        let ds = self.plan_divs(&self.g.fronts[fi]);
        if ds.is_empty() {
            self.say("На фронте с планом нет дивизий — добавьте их во фронт");
            return false;
        }
        let id = self.g.fronts[fi].id;
        let me = self.ao;
        // the area is judged against the line as it stands now (its side of the arrow)
        let line = self.g.fronts[fi].line.clone();
        let line0_was = self.g.fronts[fi].line0.replace(line);
        self.parea.remove(&id);
        self.build_area(fi);
        let left = self.parea.get(&id).map(|a| a.cells.iter().filter(|&&k| self.ctrl_of(k as usize) != me).count()).unwrap_or(0);
        if left == 0 {
            self.say("В области плана нет вражеской территории");
            self.parea.remove(&id);
            self.g.fronts[fi].line0 = line0_was;
            return false;
        }
        let atk = self.pick_attackers(fi);
        if atk.is_empty() {
            self.parea.remove(&id);
            self.g.fronts[fi].line0 = line0_was;
            self.g.fronts[fi].fol.clear();
            return false;
        }
        // commit
        let h = self.g.hour;
        {
            let f = &mut self.g.fronts[fi];
            f.exec = true;
            f.op_n = atk.len();
            f.atk = atk.clone();
            f.op_h0 = h;
            f.op_left0 = left;
            f.op_best = left;
            f.op_best_h = h;
            f.op_tgt_h = h;
        }
        let atk_idx = self.ids_to_idx(&atk);
        for &d in &atk_idx {
            let dv = &mut self.g.divs[d];
            dv.path.clear();
            dv.tk = None;
            dv.ln = None;
            dv.cv = None;
            dv.pf = 0;
        }
        self.plan_tick(fi);
        // holders re-spread over the rest of the front right away
        if fi < self.g.fronts.len() && self.g.fronts[fi].id == id {
            self.g.fronts[fi].cv_s = 0;
            self.cover_front(fi, true);
        }
        true
    }
    pub fn exec_plans(&mut self) {
        let mut n = 0;
        let mut tried = 0;
        for fi in 0..self.g.fronts.len() {
            if self.g.fronts[fi].o != self.ao || self.g.fronts[fi].plan.is_none() || self.g.fronts[fi].exec {
                continue;
            }
            tried += 1;
            if self.exec_front(fi) {
                n += 1;
            }
        }
        // a plan that could not start has already said why (no divisions, nothing of the enemy under it)
        let msg = if n > 0 {
            Some(format!("Наступление: {} {}", n, if n == 1 { "фронт" } else { "фронта" }))
        } else if tried > 0 {
            None
        } else if self.g.fronts.iter().any(|f| f.o == self.ao && f.exec) {
            Some("Наступление уже идёт".into())
        } else {
            Some("Нет плана: нажмите «План» и проведите линию по территории врага".into())
        };
        if let Some(m) = msg {
            self.toast(m);
        }
        if n > 0 && self.speed == 0 {
            self.speed = 1;
        }
        self.dirty_ui = true;
    }

    // ---------------- coverage ----------------
    fn cover_order(&mut self, di: usize, p: [f32; 3]) {
        let d = &self.g.divs[di];
        if let Some(cv) = d.cv {
            if (cv[0] - p[0]).hypot(cv[1] - p[1]) < 0.05 && (!d.path.is_empty() || (d.x - p[0]).hypot(d.y - p[1]) < CFG.arrive_dist) {
                return;
            }
        }
        let h = self.g.hour;
        // the post only shifted a little (the line was re-laid): the march goes on, its end moved to the new
        // spot — no new route (re-routing every holder at each re-lay was most of the simulation's time)
        {
            let d = &self.g.divs[di];
            if let (Some(cv), Some(l)) = (d.cv, d.path.last()) {
                let (dx, dy) = (cv[0] - p[0], cv[1] - p[1]);
                let near = dx.hypot(dy) < 1.2;
                // the last leg to the new spot must stay on land we may walk on
                let prev = if d.path.len() >= 2 { d.path[d.path.len() - 2] } else { [d.x, d.y, -1.0] };
                if near && (l[0] - cv[0]).hypot(l[1] - cv[1]) < 0.05 && self.los_free(prev[0], prev[1], p[0], p[1]) {
                    let d = &mut self.g.divs[di];
                    d.cv = Some([p[0], p[1]]);
                    d.cv_t = h;
                    d.hold = true;
                    d.pf = 0;
                    if let Some(l) = d.path.last_mut() {
                        *l = [p[0], p[1], p[2]];
                    }
                    return;
                }
            }
        }
        // a post this division found no way to a little while ago is not routed again (it would fail again,
        // every pass): it holds where it is until the line changes or a day has gone by
        if let Some(&(bp, bh)) = self.rq_bad.get(&self.g.divs[di].id) {
            if h - bh < 24 && (bp[0] - p[0]).hypot(bp[1] - p[1]) < 1.0 {
                let d = &mut self.g.divs[di];
                d.cv = Some([p[0], p[1]]);
                d.cv_t = h;
                d.hold = true;
                d.pf = 0;
                return;
            }
        }
        let d = &mut self.g.divs[di];
        d.cv = Some([p[0], p[1]]);
        d.cv_t = h;
        if (d.x - p[0]).hypot(d.y - p[1]) < 0.05 {
            d.path.clear();
            d.hold = true;
            d.pf = 0;
            return;
        }
        // the route itself is found a little later (route_queue), a few divisions per frame; meanwhile the
        // division keeps walking its old route (it never stalls on a bridge waiting for the new one)
        let d = &mut self.g.divs[di];
        d.hold = true;
        d.pf = 0;
        let id = d.id;
        if self.rq_t.insert(id, p).is_none() {
            self.rq.push_back(id);
        }
    }
    // work off queued marches to front posts for up to `budget` ms
    pub fn route_queue(&mut self, budget: f64, clock: &dyn Fn() -> f64) {
        if self.rq.is_empty() {
            return;
        }
        let t0 = clock();
        let ao0 = self.ao;
        if self.rq_bad.len() > 256 {
            let h = self.g.hour;
            self.rq_bad.retain(|_, v| h - v.1 < 24);
        }
        while let Some(id) = self.rq.pop_front() {
            let p = match self.rq_t.remove(&id) {
                Some(p) => p,
                None => continue,
            };
            let di = match self.div_index(id) {
                Some(i) => i,
                None => continue,
            };
            // the post changed or was dropped meanwhile (front disbanded, division given other orders)
            let d = &self.g.divs[di];
            if d.cv.map(|c| (c[0] - p[0]).hypot(c[1] - p[1]) > 0.05).unwrap_or(true) || !d.hold || d.pf != 0 {
                continue;
            }
            self.ao = d.o;
            let ta = clock();
            // the search is bounded by how far the post is: a post a few hundred km away that cannot be reached
            // must not make the search walk over the whole country (that cost ~50 ms per failed route, every
            // hour, and was most of the lag in big wars)
            let cap = astar_cap_for((d.x - p[0]).hypot(d.y - p[1]), 4.0, 10_000, 80_000);
            self.astar_cap = cap;
            self.route_own = true;
            let mut ok = self.order_div(di, p[0], p[1], p[2] as u32, true);
            self.route_own = false;
            if std::env::var("RQSTAT").is_ok() {
                RQ_STAT.with(|st| { let mut st = st.borrow_mut(); st.0 += 1; if !ok { st.1 += 1; } st.2 += clock() - ta; });
            }
            if !ok {
                // over friendly land too, but never through land the enemy holds (a holder that walked across
                // it would paint stray strips of reconquered land behind the enemy's line)
                self.route_safe = true;
                ok = self.order_div(di, p[0], p[1], p[2] as u32, true);
                self.route_safe = false;
            }
            self.astar_cap = 400_000;
            if std::env::var("RQSLOW").is_ok() && clock() - ta > 4.0 {
                let d = &self.g.divs[di];
                eprintln!("RQSLOW {:.0} ms {} {} ok {} dist {:.1} rq {}", clock() - ta, self.nm(d.o), d.n, ok, (d.x - p[0]).hypot(d.y - p[1]), self.rq.len());
            }
            if !ok {
                // no way there: the post is given up; the front hands out a reachable one on its next pass
                let h = self.g.hour;
                self.rq_bad.insert(id, ([p[0], p[1]], h));
                let d = &mut self.g.divs[di];
                d.cv = None;
                if let Some(fi) = self.g.fronts.iter().position(|f| f.divs.contains(&id)) {
                    self.g.fronts[fi].cv_s = 0;
                }
            }
            self.g.divs[di].hold = true;
            self.g.divs[di].pf = 0;
            if clock() - t0 >= budget {
                break;
            }
        }
        self.ao = ao0;
    }
    // holders following an offensive: a second line a little behind the strike group, re-laid every few
    // hours as it advances (and laid again when the next push starts)
    fn follow_attackers(&mut self, fi: usize, hold: &[usize]) {
        if hold.is_empty() {
            return;
        }
        let atk = self.atk_divs(&self.g.fronts[fi]);
        if atk.is_empty() {
            return;
        }
        let mut ap: Vec<(usize, [f32; 2])> = atk.iter().map(|&d| (self.g.divs[d].ln.unwrap_or(0), [self.g.divs[d].x, self.g.divs[d].y])).collect();
        ap.sort_by_key(|a| a.0);
        let mut line: Vec<[f32; 2]> = Vec::new();
        for (_, q) in ap {
            if let Some(l) = line.last() {
                // a straggler far from the rest does not stretch the second line across the map
                if (l[0] - q[0]).hypot(l[1] - q[1]) > 12.0 {
                    continue;
                }
            }
            line.push(q);
        }
        let n = hold.len();
        let c = pl_len(&line, 0.0);
        let mut hs: Vec<(f32, usize)> = hold.iter().map(|&d| (if line.len() > 1 { pl_proj(&line, &c, self.g.divs[d].x, self.g.divs[d].y) } else { 0.0 }, d)).collect();
        hs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (i, &(_, d)) in hs.iter().enumerate() {
            let q = if line.len() > 1 { pl_at(&line, &c, (i as f32 + 0.5) / n as f32) } else { line[0] };
            let jit = 1.1 + 0.4 * (((self.g.divs[d].id.wrapping_mul(2654435761) >> 8) & 0xff) as f32 / 255.0);
            if let Some(pp) = self.back_post(q, jit) {
                let far = self.g.divs[d].cv.map(|cv| (cv[0] - pp[0]).hypot(cv[1] - pp[1]) > 0.8).unwrap_or(true);
                if far {
                    self.cover_order(d, pp);
                }
            }
            self.g.divs[d].role = 2;
        }
    }
    pub fn cover_front(&mut self, fi: usize, _force: bool) {
        let f = &self.g.fronts[fi];
        let t = match f.t {
            Some(t) => t,
            None => return,
        };
        let exec = f.exec;
        let mut ds = self.hold_divs(f);
        if exec && !f.fol.is_empty() {
            let fol: HashSet<u32> = f.fol.iter().copied().collect();
            let (fw, rest): (Vec<usize>, Vec<usize>) = ds.iter().partition(|&&d| fol.contains(&self.g.divs[d].id));
            ds = rest;
            self.follow_attackers(fi, &fw);
        }
        let f = &self.g.fronts[fi];
        if ds.is_empty() {
            return;
        }
        let now = self.g.hour;
        let id = f.id;
        let _ = t;
        let (pts, seg) = match self.front_geom_f(fi) {
            Some(g) => g,
            None => {
                self.cover.remove(&id);
                self.g.fronts[fi].v = self.ctl_ver;
                // no border left with the enemy (all of it taken or being taken): the holders follow the
                // strike group instead of standing on a line that no longer exists
                if exec {
                    self.follow_attackers(fi, &ds);
                }
                return;
            }
        };
        self.g.fronts[fi].v = self.ctl_ver;
        self.fseg.insert(id, seg);
        if !exec {
            self.g.fronts[fi].line = pts.clone();
        }
        // 1) usable pieces of the front line: split where the line jumps, and (during an offensive) cut out
        //    the stretch the attack group is pushing through
        // during an offensive only the stretch right where the strike group is pushing is left to it; the rest
        // of the line, the flanks of the breach included, stays manned (no holes for the enemy to walk into)
        let atk_pos: Vec<[f32; 2]> = if exec { self.atk_divs(&self.g.fronts[fi]).iter().map(|&d| [self.g.divs[d].x, self.g.divs[d].y]).collect() } else { Vec::new() };
        let near_active = |q: [f32; 2]| -> bool {
            atk_pos.iter().any(|a| {
                let mut dx = (a[0] - q[0]).abs();
                if dx > MW / 2.0 {
                    dx = MW - dx;
                }
                dx.hypot(a[1] - q[1]) < 1.6
            })
        };
        let mut pieces: Vec<Vec<[f32; 2]>> = Vec::new();
        let mut cur: Vec<[f32; 2]> = Vec::new();
        for (i, &q) in pts.iter().enumerate() {
            let skip = near_active(q);
            let jump = i > 0 && (pts[i - 1][0] - q[0]).hypot(pts[i - 1][1] - q[1]) > 3.0;
            if (skip || jump) && !cur.is_empty() {
                pieces.push(std::mem::take(&mut cur));
            }
            if !skip {
                cur.push(q);
            }
        }
        if !cur.is_empty() {
            pieces.push(cur);
        }
        if pieces.is_empty() {
            self.cover.remove(&id);
            if exec {
                self.follow_attackers(fi, &ds);
            }
            return;
        }
        let plen: Vec<f32> = pieces.iter().map(|p| (1..p.len()).map(|i| (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1])).sum::<f32>().max(0.5)).collect();
        let total: f32 = plen.iter().sum();
        // during an offensive, holders the remaining line has no room for follow the strike group
        let ds = if exec && ds.len() > 2 {
            let room = ((total / CFG.min_spacing).ceil() as usize).max(2);
            if room < ds.len() {
                let mut by: Vec<(f32, usize)> = ds
                    .iter()
                    .map(|&d| {
                        let dv = &self.g.divs[d];
                        let bd = pieces.iter().flat_map(|p| p.iter().step_by(2)).map(|q| (q[0] - dv.x).hypot(q[1] - dv.y)).fold(f32::MAX, f32::min);
                        (bd, d)
                    })
                    .collect();
                by.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                let keep: Vec<usize> = by.iter().take(room).map(|x| x.1).collect();
                let fol: Vec<usize> = by.iter().skip(room).map(|x| x.1).collect();
                self.follow_attackers(fi, &fol);
                keep
            } else {
                ds
            }
        } else {
            ds
        };
        // 2) line parameter = distance along the pieces laid end to end (no padding between pieces)
        let n = ds.len();
        let spacing = total / n as f32;
        let mut offs: Vec<f32> = Vec::with_capacity(pieces.len());
        {
            let mut o = 0f32;
            for &l in &plen {
                offs.push(o);
                o += l;
            }
        }
        let line_t = |x: f32, y: f32| -> f32 {
            let (mut bt, mut bd) = (0f32, f32::MAX);
            for (pi, p) in pieces.iter().enumerate() {
                if p.len() == 1 {
                    let d = (p[0][0] - x).powi(2) + (p[0][1] - y).powi(2);
                    if d < bd {
                        bd = d;
                        bt = offs[pi] + plen[pi] * 0.5;
                    }
                    continue;
                }
                let mut acc = 0f32;
                for i in 1..p.len() {
                    let (ax, ay) = (p[i - 1][0], p[i - 1][1]);
                    let (dx, dy) = (p[i][0] - ax, p[i][1] - ay);
                    let l2 = (dx * dx + dy * dy).max(1e-9);
                    let u = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
                    let d = (ax + u * dx - x).powi(2) + (ay + u * dy - y).powi(2);
                    let sl = l2.sqrt();
                    if d < bd {
                        bd = d;
                        bt = offs[pi] + acc + u * sl;
                    }
                    acc += sl;
                }
            }
            bt
        };
        let point_at = |t: f32| -> [f32; 2] {
            let t = t.clamp(0.0, total);
            let mut pi = 0;
            while pi + 1 < pieces.len() && t > offs[pi] + plen[pi] {
                pi += 1;
            }
            let p = &pieces[pi];
            if p.len() == 1 {
                return p[0];
            }
            let c = pl_len(p, 0.0);
            let real = c[c.len() - 1].max(1e-6);
            pl_at(p, &c, ((t - offs[pi]) / plen[pi]).clamp(0.0, 1.0) * real / real)
        };
        // 3) holders in line order by their current post (or position when they have none)
        let mut hs: Vec<(f32, usize, bool)> = ds
            .iter()
            .map(|&d| {
                let dv = &self.g.divs[d];
                match dv.cv {
                    Some(c) => {
                        let on = pieces.iter().any(|p| p.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < 3.0));
                        (line_t(c[0], c[1]), d, !on)
                    }
                    None => (line_t(dv.x, dv.y), d, true),
                }
            })
            .collect();
        hs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(self.g.divs[a.1].id.cmp(&self.g.divs[b.1].id)));
        // 4) holes: places on the line farther than ~one spacing from every post
        let thr = spacing * 0.95 + 0.6 + CFG.hold_back * 1.15;
        let posts: Vec<[f32; 2]> = hs.iter().filter(|h| !h.2).map(|h| self.g.divs[h.1].cv.unwrap()).collect();
        let mut holes: Vec<f32> = Vec::new();
        for (pi, p) in pieces.iter().enumerate() {
            let c = if p.len() > 1 { pl_len(p, 0.0) } else { vec![0.0] };
            for (i, q) in p.iter().enumerate().step_by(2) {
                if !posts.iter().any(|c2| (q[0] - c2[0]).hypot(q[1] - c2[1]) < thr) {
                    holes.push(offs[pi] + c[i.min(c.len() - 1)]);
                }
            }
        }
        let must: usize = hs.iter().filter(|h| h.2).count();
        if holes.is_empty() && must == 0 {
            if let Some(c) = self.cover.get_mut(&id) {
                for s in c.iter_mut() {
                    if let Some(dv) = self.g.divs.iter().find(|d| d.id == s.d) {
                        s.state = if (dv.x - s.p[0]).hypot(dv.y - s.p[1]) < CFG.arrive_dist { 0 } else { 1 };
                    }
                }
            }
            return;
        }
        // 4b) divisions without a post (fresh reinforcements) are sorted in at the hole nearest to them, so they
        //     head for the gaps instead of squeezing in wherever they happen to stand
        if !holes.is_empty() && must > 0 {
            let mut free: Vec<f32> = holes.clone();
            let mut ord: Vec<usize> = (0..hs.len()).filter(|&i| hs[i].2).collect();
            ord.sort_by(|&a, &b| hs[a].0.partial_cmp(&hs[b].0).unwrap());
            for i in ord {
                if free.is_empty() {
                    break;
                }
                let t = hs[i].0;
                let (bj, _) = free.iter().enumerate().fold((0usize, f32::MAX), |b, (j, &h)| if (h - t).abs() < b.1 { (j, (h - t).abs()) } else { b });
                let th = free[bj];
                hs[i].0 = th;
                free.retain(|&h| (h - th).abs() > spacing * 0.9);
            }
            hs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(self.g.divs[a.1].id.cmp(&self.g.divs[b.1].id)));
        }
        // 5) local repair: mark divisions without a valid post plus the neighbours of every hole, then spread
        //    each run of marked divisions evenly between the unmarked divisions around it. Everyone else stays.
        //    Divisions already marching to a valid post keep going (they are never turned around halfway):
        //    they count as fixed points, and the newcomers fill in around them.
        let committed: Vec<bool> = hs.iter().map(|h| !h.2 && !self.g.divs[h.1].path.is_empty()).collect();
        let mut mark: Vec<bool> = hs.iter().map(|h| h.2).collect();
        let w = spacing * 1.5;
        for &th in &holes {
            let mut l: Option<usize> = None;
            let mut r: Option<usize> = None;
            for (i, h) in hs.iter().enumerate() {
                if committed[i] {
                    continue;
                }
                if h.0 <= th {
                    l = Some(i);
                } else if r.is_none() {
                    r = Some(i);
                }
                if (h.0 - th).abs() < w {
                    mark[i] = true;
                }
            }
            if let Some(i) = l {
                mark[i] = true;
            }
            if let Some(i) = r {
                mark[i] = true;
            }
        }
        if n <= 2 {
            for m in mark.iter_mut() {
                *m = true;
            }
        } else if (0..n).all(|i| mark[i] || committed[i]) {
            for i in 0..n {
                mark[i] = !committed[i];
            }
        }
        let mut target: Vec<Option<f32>> = vec![None; n];
        let mut i = 0;
        while i < n {
            if !mark[i] {
                i += 1;
                continue;
            }
            let s = i;
            while i < n && mark[i] {
                i += 1;
            }
            let e = i; // run [s, e)
            let k = (e - s) as f32;
            let lb = if s > 0 { Some(hs[s - 1].0) } else { None };
            let rb = if e < n { Some(hs[e].0) } else { None };
            for j in 0..(e - s) {
                let jf = j as f32;
                let t = match (lb, rb) {
                    (Some(a), Some(b)) => a + (b - a) * (jf + 1.0) / (k + 1.0),
                    (None, Some(b)) => b * (jf + 0.5) / (k + 0.5),
                    (Some(a), None) => a + (total - a) * (jf + 1.0) / (k + 0.5),
                    (None, None) => total * (jf + 0.5) / k,
                };
                target[s + j] = Some(t);
            }
        }
        let slack = CFG.hold_slack.max(0.35 * spacing);
        for (k, h) in hs.iter().enumerate() {
            let d = h.1;
            if let Some(t) = target[k] {
                let q = point_at(t);
                let jit = 0.75 + 0.4 * (((self.g.divs[d].id.wrapping_mul(2654435761) >> 8) & 0xff) as f32 / 255.0);
                if let Some(pp) = self.back_post(q, jit) {
                    let keep = !h.2 && self.g.divs[d].cv.map(|cv| (cv[0] - pp[0]).hypot(cv[1] - pp[1]) < slack).unwrap_or(false);
                    if !keep {
                        self.cover_order(d, pp);
                    }
                }
            }
            self.g.divs[d].role = 0;
        }
        let st: Vec<CoverSlot> = hs
            .iter()
            .filter_map(|h| {
                let dv = &self.g.divs[h.1];
                let at = dv.cv?;
                let state = if (dv.x - at[0]).hypot(dv.y - at[1]) < CFG.arrive_dist { 0 } else { 1 };
                Some(CoverSlot { p: at, pr: 1.0, res: false, ech: false, d: dv.id, state })
            })
            .collect();
        let _ = now;
        self.cover.insert(id, st);
    }
    // cancel a front's plan: the attack group goes back to holding the line
    pub fn cancel_plan(&mut self, fi: usize) {
        self.abort_op(fi, OP_CANCEL);
        self.say("План отменён");
    }
    // disband a front: its divisions stop where they are
    pub fn delete_front(&mut self, fi: usize) {
        if self.g.fronts[fi].exec {
            self.ai.os[OP_CANCEL] += 1;
        }
        self.op_reset(fi);
        let f = self.g.fronts.remove(fi);
        self.cover.remove(&f.id);
        self.fseg.remove(&f.id);
        self.parea.remove(&f.id);
        let ids: HashSet<u32> = f.divs.iter().copied().collect();
        for d in self.g.divs.iter_mut() {
            if ids.contains(&d.id) {
                d.cv = None;
                d.tk = None;
                d.ln = None;
                d.pf = 0;
                d.role = 0;
                d.path.clear();
                d.hold = true;
            }
        }
        self.say(format!("Фронт распущен: {} див. остановлены", ids.len()));
        self.dirty_ui = true;
    }
    // stop the selected divisions: they halt and leave their fronts (so nothing sends them on again)
    pub fn stop_selected(&mut self) {
        let ds = self.sel_divs();
        if ds.is_empty() {
            return;
        }
        let ids: HashSet<u32> = ds.iter().map(|&d| self.g.divs[d].id).collect();
        for &d in &ds {
            let dv = &mut self.g.divs[d];
            dv.path.clear();
            dv.cv = None;
            dv.tk = None;
            dv.ln = None;
            dv.pf = 0;
            dv.hold = true;
        }
        for f in self.g.fronts.iter_mut() {
            f.divs.retain(|id| !ids.contains(id));
            f.atk.retain(|id| !ids.contains(id));
            f.fol.retain(|id| !ids.contains(id));
        }
        let p = self.g.player;
        let dead: Vec<u32> = self.g.fronts.iter().filter(|f| f.divs.is_empty() && f.o == p).map(|f| f.id).collect();
        for id in dead {
            self.cover.remove(&id);
            self.fseg.remove(&id);
            self.parea.remove(&id);
        }
        self.g.fronts.retain(|f| !f.divs.is_empty() || f.o != p);
        self.toast(format!("Остановлено: {} див.", ids.len()));
        self.dirty_ui = true;
    }
    // fronts against a nation we just made peace with are disbanded (lines, plans and posts go away;
    // the divisions stay where they are). Defensive fronts against nations we never fought stay.
    pub fn drop_dead_fronts(&mut self, x: u16) {
        let ao = self.ao;
        let dead: Vec<usize> = (0..self.g.fronts.len()).filter(|&fi| self.g.fronts[fi].o == ao && self.g.fronts[fi].t == Some(x)).collect();
        if dead.is_empty() {
            return;
        }
        for &fi in dead.iter().rev() {
            // a front still at war with someone else it borders (e.g. a plan that runs on into the next enemy)
            // is kept and turned against that enemy
            let me = self.ao;
            let next = self.wars_of(me).into_iter().filter(|&w| w != x && self.at_war(me, w)).find(|&w| self.front_geom(w).is_some());
            if let Some(w) = next {
                if self.g.fronts[fi].exec || self.g.fronts[fi].plan.is_some() {
                    self.g.fronts[fi].t = Some(w);
                    self.g.fronts[fi].cv_s = 0;
                    continue;
                }
            }
            self.op_reset(fi);
            let f = self.g.fronts.remove(fi);
            self.cover.remove(&f.id);
            self.fseg.remove(&f.id);
            self.parea.remove(&f.id);
            let ids: HashSet<u32> = f.divs.iter().copied().collect();
            for d in self.g.divs.iter_mut() {
                if ids.contains(&d.id) {
                    // the war is over for this front: its divisions stop where they are instead of marching on
                    // to posts (or attack targets) that mean nothing any more
                    d.path.clear();
                    d.hold = false;
                    d.k = 0.0;
                    d.cv = None;
                    d.tk = None;
                    d.ln = None;
                    d.pf = 0;
                    d.role = 0;
                }
            }
        }
        self.dirty_ui = true;
    }
    // encirclements: enemy land along our fronts that is cut off from the rest of the enemy (only our land,
    // or a bit of coast, around it) surrenders, as a closing wave. Islands off the coast are not pockets.
    pub fn close_pockets(&mut self) {
        let me = self.ao;
        let wars: Vec<u16> = self.wars_of(me);
        if wars.is_empty() {
            return;
        }
        const LIMIT: usize = crate::world::area_cells(4000);
        self.cap_update();
        // the cell of a nation's capital (as long as the nation still holds it)
        let cap_cell = |s: &Sim, o: u16| -> Option<usize> {
            s.caps.iter().find(|c| c.cap && c.ctl == o as i32 && c.k >= 0).map(|c| c.k as usize)
        };
        let pending: HashSet<u32> = self.anq.iter().flat_map(|a| a.c[a.i..].iter().copied()).collect();
        let en = |s: &Sim, k: usize| -> bool {
            if s.w.reg[k] == 0 {
                return false;
            }
            let c = s.ctrl_of(k);
            c != me && s.at_war(me, c)
        };
        // 1 = walked (pocket or not), 2 = part of a big (open) area
        let mut st_map: HashMap<u32, u8> = HashMap::new();
        let mut found: Vec<Vec<u32>> = Vec::new();
        for &t in &wars {
            // seeds: enemy cells along the front, plus small enemy specks inside our land that are no part of
            // any front (leftovers an advance walked around): every enemy cell next to our land in our box
            let mut seeds: Vec<usize> = Vec::new();
            if let Some(g) = self.front_geom(t) {
                for q in g.0.iter().step_by(2) {
                    let k0 = self.cell_at(q[0], q[1]);
                    let (ci, cj) = ((k0 % GW) as i64, (k0 / GW) as i64);
                    for dj in -1i64..=1 {
                        for di in -1i64..=1 {
                            let j = cj + dj;
                            if j >= 1 && j < GH as i64 - 1 {
                                seeds.push(j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize);
                            }
                        }
                    }
                }
            }
            // the walk over the whole overlap of both countries (for specks off any front) once a day only: for
            // big neighbours it covers half a continent; the front-line seeds above are checked every time
            let boxes = if me == self.g.player && self.g.hour % 24 != 0 { None } else { self.nat_box(t).zip(self.nat_box(me)) };
            if let Some((bt, bm)) = boxes {
                let (x0, y0) = (bt[0].max(bm[0]).max(1), bt[1].max(bm[1]).max(1));
                let (x1, y1) = (bt[2].min(bm[2]).min(GW - 2), bt[3].min(bm[3]).min(GH - 2));
                if x1 >= x0 && y1 >= y0 && (x1 - x0 + 1) * (y1 - y0 + 1) <= 3_000_000 {
                    for j in (y0..=y1).step_by(2) {
                        for i in (x0..=x1).step_by(2) {
                            let k = j * GW + i;
                            if self.w.reg[k] != 0 && self.ctrl_of(k) == t && [k - 1, k + 1, k - GW, k + GW].iter().any(|&n| self.w.reg[n] != 0 && self.ctrl_of(n) == me) {
                                seeds.push(k);
                            }
                        }
                    }
                }
            }
            {
                {
                    for s0 in seeds {
                        if st_map.contains_key(&(s0 as u32)) || pending.contains(&(s0 as u32)) || !en(self, s0) {
                            continue;
                        }
                        let mut comp = vec![s0 as u32];
                        let mut stk = vec![s0];
                        st_map.insert(s0 as u32, 1);
                        let (mut big, mut mine_e, mut water_e, mut other_e) = (false, 0u32, 0u32, 0u32);
                        while let Some(k) = stk.pop() {
                            if comp.len() > LIMIT {
                                big = true;
                                break;
                            }
                            let x = k % GW;
                            for o in [-1i64, 1, -(GW as i64), GW as i64] {
                                let n = if x == 0 && o == -1 {
                                    k + GW - 1
                                } else if x == GW - 1 && o == 1 {
                                    k + 1 - GW
                                } else {
                                    (k as i64 + o) as usize
                                };
                                if n < GW || n >= GW * (GH - 1) {
                                    big = true;
                                    continue;
                                }
                                match st_map.get(&(n as u32)) {
                                    Some(2) => {
                                        big = true;
                                        continue;
                                    }
                                    Some(_) => continue,
                                    None => {}
                                }
                                if self.w.reg[n] == 0 {
                                    water_e += 1;
                                } else if en(self, n) {
                                    st_map.insert(n as u32, 1);
                                    stk.push(n);
                                    comp.push(n as u32);
                                } else if self.ctrl_of(n) == me {
                                    mine_e += 1;
                                } else if self.friendly(self.ctrl_of(n), t) {
                                    // the enemy's ally: a way out of the pocket
                                    other_e += 1;
                                } else {
                                    // a neutral's border closes the ring just like our land does
                                    mine_e += 1;
                                }
                            }
                            if big {
                                break;
                            }
                        }
                        if big {
                            for &c in &comp {
                                st_map.insert(c, 2);
                            }
                            for k in stk {
                                st_map.insert(k as u32, 2);
                            }
                            continue;
                        }
                        // closed in by our land (and the sea): a piece mostly ringed by us, or a thin strip left
                        // between our land and the coast (no more than a few cells deep along our side of it)
                        let strip = mine_e * 3 >= water_e && comp.len() <= mine_e as usize * 4;
                        if other_e == 0 && mine_e >= 3 && (mine_e >= water_e || strip) {
                            // a pocket is a cut-off piece: the enemy must still hold much more land elsewhere
                            // (a whole small country inside our land does not just surrender)
                            let mut cnt: HashMap<u16, usize> = HashMap::new();
                            for &c in &comp {
                                *cnt.entry(self.ctrl_of(c as usize)).or_insert(0) += 1;
                            }
                            let main = cnt.into_iter().max_by_key(|x| x.1).map(|x| x.0).unwrap_or(t);
                            let total: u64 = self.terr(main).iter().map(|&r| self.w.rc[r as usize] as u64).sum();
                            // and only troops close a pocket: a side with no division near it takes nothing
                            // (land is not won just because the enemy's advance left a piece behind)
                            let cells: Vec<usize> = comp.iter().map(|&c| c as usize).collect();
                            // ... or the piece is cut off from the enemy's capital (a small country cut in two:
                            // the part without its capital is a pocket even if it is the bigger one)
                            let cut_from_cap = cap_cell(self, main).map(|k| !comp.contains(&(k as u32))).unwrap_or(false);
                            if ((comp.len() as f64) < total as f64 * 0.4 || cut_from_cap) && self.divs_near_cells(&[me], &cells, 8.0) {
                                found.push(comp);
                            }
                        }
                    }
                }
            }
        }
        // only real encirclements are announced, not the small leftovers an advance leaves behind
        let n = found.iter().filter(|c| c.len() >= 150).count();
        for comp in found {
            self.queue_pocket(me, comp);
        }
        if n > 0 && me == self.g.player {
            self.toast(if n == 1 { "Котёл закрыт: окружённые войска сдаются".to_string() } else { format!("Котлы закрыты: {}", n) });
        }
    }
    // any division of these sides within m map units of the box around the cells
    pub fn divs_near_cells(&self, sides: &[u16], cells: &[usize], m: f32) -> bool {
        if sides.is_empty() || cells.is_empty() {
            return false;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &c in cells {
            let (x, y) = (((c % GW) as f32 + 0.5) * MW / GW as f32, ((c / GW) as f32 + 0.5) * MH / GH as f32);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        // a box across the antimeridian is checked as a whole band
        let wrap = x1 - x0 > MW / 2.0;
        self.g.divs.iter().any(|d| sides.contains(&d.o) && d.y >= y0 - m && d.y <= y1 + m && (wrap || (d.x >= x0 - m && d.x <= x1 + m)))
    }
    fn drop_lost_occ(&mut self, o: u16) {
        const LIMIT: usize = crate::world::area_cells(600);
        let cells = self.zone_cells(|z| z.k == 'o' && z.o == o);
        if cells.is_empty() {
            return;
        }
        let set: HashSet<usize> = cells.iter().copied().collect();
        // cells a pocket wave is still taking are left alone
        let pending: HashSet<u32> = self.anq.iter().flat_map(|a| a.c.iter().copied()).collect();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut drop: Vec<usize> = Vec::new();
        for &s0 in &cells {
            if seen.contains(&s0) {
                continue;
            }
            // the piece of land o controls around this cell (8-connected), until it reaches o's own land
            let mut comp = vec![s0];
            let mut st = vec![s0];
            seen.insert(s0);
            let mut tied = false;
            // what rings the scrap: the enemy's land, or anything else (water, a river, neutrals)
            let (mut foe_e, mut other_e) = (0u32, 0u32);
            let mut foes: Vec<u16> = Vec::new();
            while let Some(k) = st.pop() {
                let (x, y) = ((k % GW) as i64, (k / GW) as i64);
                for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    let yy = y + dy;
                    if yy < 1 || yy >= GH as i64 - 1 {
                        continue;
                    }
                    let n = yy as usize * GW + (x + dx).rem_euclid(GW as i64) as usize;
                    if self.w.reg[n] == 0 {
                        other_e += 1;
                        continue;
                    }
                    let c = self.ctrl_of(n);
                    if c != o {
                        if self.at_war(o, c) {
                            if !foes.contains(&c) {
                                foes.push(c);
                            }
                            foe_e += 1;
                        } else {
                            other_e += 1;
                        }
                        continue;
                    }
                    if !set.contains(&n) {
                        // o's own land (or an annexed piece): the scrap is connected, it stands
                        tied = true;
                        break;
                    }
                    if seen.insert(n) {
                        comp.push(n);
                        st.push(n);
                    }
                }
                if tied || comp.len() > LIMIT {
                    tied = true;
                    break;
                }
            }
            if tied {
                for &c in &comp {
                    seen.insert(c);
                }
                continue;
            }
            // any division of o on it or close by (a spearhead, troops in a pocket) keeps it
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for &c in &comp {
                let (x, y) = (((c % GW) as f32 + 0.5) * MW / GW as f32, ((c / GW) as f32 + 0.5) * MH / GH as f32);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
            let m = 2.0;
            let held = self.g.divs.iter().any(|d| d.o == o && d.x >= x0 - m && d.x <= x1 + m && d.y >= y0 - m && d.y <= y1 + m);
            // only a scrap ringed (almost) wholly by the enemy is lost: one across a river or on a coast from our
            // land is a real gain (a closed pocket), and one a pocket wave is still taking stays
            let ringed = foe_e > 0 && other_e * 10 <= foe_e;
            // and the enemy around it must have troops there to take it back: land nobody retakes stays occupied
            let retaken = self.divs_near_cells(&foes, &comp, 8.0);
            if !held && ringed && retaken && !comp.iter().any(|&c| pending.contains(&(c as u32))) {
                drop.extend(comp);
            }
        }
        if drop.is_empty() {
            return;
        }
        for k in drop {
            self.set_cell(k, 0);
        }
    }
    // an offensive in trouble (worn out or bled) gets two more divisions, the nearest holders of the front
    fn reinforce_attack(&mut self, fi: usize) {
        let atk = self.atk_divs(&self.g.fronts[fi]);
        if atk.is_empty() {
            return;
        }
        let org = atk.iter().map(|&d| self.g.divs[d].org).sum::<f32>() / atk.len() as f32;
        let st = atk.iter().map(|&d| self.g.divs[d].str_).sum::<f32>() / atk.len() as f32;
        // an attack that has taken no ground for two days needs more weight too, not only a worn-out one
        let stalled = self.g.hour - self.g.fronts[fi].op_best_h > 48;
        if org >= 0.45 && st >= 6500.0 && !stalled {
            return;
        }
        let set: HashSet<u32> = self.g.fronts[fi].atk.iter().chain(self.g.fronts[fi].fol.iter()).copied().collect();
        let (cx, cy) = atk.iter().fold((0f32, 0f32), |a, &d| (a.0 + self.g.divs[d].x, a.1 + self.g.divs[d].y));
        let (cx, cy) = (cx / atk.len() as f32, cy / atk.len() as f32);
        let mut cand: Vec<(f32, u32)> = self
            .plan_divs(&self.g.fronts[fi])
            .into_iter()
            .filter(|&d| !set.contains(&self.g.divs[d].id) && self.g.divs[d].org > 0.6 && !self.g.divs[d].enc)
            .map(|d| ((self.g.divs[d].x - cx).hypot(self.g.divs[d].y - cy), self.g.divs[d].id))
            .collect();
        // never strip the line bare: at least half of the holders stay, and never fewer than the line needs
        let holders = self.plan_divs(&self.g.fronts[fi]).iter().filter(|&&d| !set.contains(&self.g.divs[d].id)).count();
        let spare = holders.saturating_sub(self.min_holders(fi));
        let can = (cand.len() - cand.len() / 2).min(spare).min(2);
        if can == 0 {
            return;
        }
        cand.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let add: Vec<u32> = cand.iter().take(can).map(|c| c.1).collect();
        for &id in &add {
            if let Some(i) = self.div_index(id) {
                let d = &mut self.g.divs[i];
                d.cv = None;
                d.tk = None;
                d.ln = None;
            }
        }
        if add.is_empty() {
            return;
        }
        let n = add.len();
        self.g.fronts[fi].atk.extend(add);
        self.g.fronts[fi].op_n = self.g.fronts[fi].atk.len();
        if let Some(a) = self.parea.get_mut(&self.g.fronts[fi].id) {
            a.nd = 0;
            a.tot_n = 0;
        }
        self.g.fronts[fi].cv_s = 0;
        self.say(format!("Наступление буксует: в бой введены ещё {} див.", n));
    }
    pub fn cover_tick(&mut self) {
        self.socc_clean();
        let ao0 = self.ao;
        let mut owners: Vec<u16> = self.g.fronts.iter().filter(|f| f.t.is_some()).map(|f| f.o).collect();
        owners.sort();
        owners.dedup();
        for &o in &owners {
            // the player every 6 hours (leftover specks are painted over soon), computer nations once a day each,
            // spread over the hours of the day (never all in the same hour: no spikes)
            let due = if o == self.g.player { self.g.hour % 6 == 0 } else { (self.g.hour + o as i64 * 7) % 24 == 0 };
            if due {
                self.ao = o;
                self.close_pockets();
            }
        }
        // once a day the densest front of each nation gives its surplus to a much thinner one
        if self.g.hour % 24 == 7 {
            for &o in &owners {
                let mut best: Option<(usize, f32)> = None;
                for fi in 0..self.g.fronts.len() {
                    let f = &self.g.fronts[fi];
                    if f.o != o || f.exec || f.t.is_none() || f.divs.len() < 5 || f.line.len() < 2 {
                        continue;
                    }
                    let mut l = 0.0;
                    for i in 1..f.line.len() {
                        let d = (f.line[i][0] - f.line[i - 1][0]).hypot(f.line[i][1] - f.line[i - 1][1]);
                        if d < 3.0 {
                            l += d;
                        }
                    }
                    let sp = l / f.divs.len() as f32;
                    if best.map(|b| sp < b.1).unwrap_or(true) {
                        best = Some((fi, sp));
                    }
                }
                if let Some((fi, _)) = best {
                    self.ao = o;
                    self.rebalance_from(fi, true);
                }
            }
        }
        // scraps of our occupation cut off deep in enemy land with none of our troops near them (left by a
        // division that fell, or by a raid that turned back) are not held by anybody: the land goes back
        for &o in &owners {
            // the player every 6 hours, computer nations once a day (spread over the day)
            let due = if o == self.g.player { (self.g.hour + o as i64) % 6 == 2 } else { (self.g.hour + o as i64 * 5) % 24 == 2 };
            if due {
                self.drop_lost_occ(o);
            }
        }
        // tiny enemy provinces (municipalities with hardly any map cells) closed in by our land are taken
        if self.g.hour % 12 == 6 {
            for &o in &owners {
                self.ao = o;
                for t in self.wars_of(o) {
                    let sl: Vec<u32> = self.terr(t).iter().copied().filter(|&r| self.w.rc[r as usize] < 4 && self.g.socc.get(&r) != Some(&o)).collect();
                    for r in sl {
                        if self.w.nb[r as usize].iter().all(|&n| { let c = self.g.owner[n as usize]; c == o || (c == t && self.g.socc.get(&n) == Some(&o)) }) || self.sliver_surrounded(o, r) {
                            self.occupy_sliver(o, r);
                        }
                    }
                }
            }
        }
        if self.g.hour % 24 == 13 {
            for fi in 0..self.g.fronts.len() {
                if self.g.fronts[fi].exec {
                    self.ao = self.g.fronts[fi].o;
                    self.reinforce_attack(fi);
                }
            }
        }
        // divisions standing far from their post with no route (a march that failed, a blocked road): every 6
        // hours they are sent again; whoever still cannot get there is given a new post the front can reach
        if self.g.hour % 6 == 5 {
            for fi in 0..self.g.fronts.len() {
                if self.g.fronts[fi].t.is_none() {
                    continue;
                }
                self.ao = self.g.fronts[fi].o;
                let mut lost = false;
                for d in self.hold_divs(&self.g.fronts[fi]) {
                    let dv = &self.g.divs[d];
                    let c = match dv.cv {
                        Some(c) => c,
                        None => continue,
                    };
                    let bad = self.rq_bad.get(&dv.id).map(|&(bp, bh)| self.g.hour - bh < 24 && (bp[0] - c[0]).hypot(bp[1] - c[1]) < 1.0).unwrap_or(false);
                    if !dv.path.is_empty() || dv.enc || bad || self.rq_t.contains_key(&dv.id) || (dv.x - c[0]).hypot(dv.y - c[1]) < CFG.arrive_dist * 2.0 {
                        continue;
                    }
                    // routed through the march queue (a few per hour), not all at once in this hour; the queue
                    // gives up an unreachable post itself
                    let r = self.region_at(c[0], c[1]);
                    self.g.divs[d].hold = true;
                    self.g.divs[d].pf = 0;
                    if r >= 0 {
                        let id = self.g.divs[d].id;
                        if self.rq_t.insert(id, [c[0], c[1], r as f32]).is_none() {
                            self.rq.push_back(id);
                        }
                    } else {
                        self.g.divs[d].cv = None;
                        lost = true;
                    }
                }
                if lost {
                    self.g.fronts[fi].cv_s = 0;
                }
            }
        }
        self.ao = ao0;
        let now = self.g.hour;
        for fi in 0..self.g.fronts.len() {
            if self.g.fronts[fi].t.is_none() {
                continue;
            }
            self.ao = self.g.fronts[fi].o;
            let ds = self.hold_divs(&self.g.fronts[fi]);
            let mut sig: i64 = ds.len() as i64;
            for &d in &ds {
                sig = sig.wrapping_mul(31).wrapping_add(self.g.divs[d].id as i64);
            }
            let f = &self.g.fronts[fi];
            // computer nations re-lay their lines less often than the player's (same rules, half the cost)
            let (ch, cs) = if f.o == self.g.player { (CFG.cover_h, CFG.cover_safety_h) } else { (CFG.cover_h * 3, CFG.cover_safety_h * 3) };
            if f.cv_v != self.ctl_ver || f.cv_s != sig || now - f.cv_t > cs {
                if now - f.cv_t < ch && (f.cv_s == sig || f.o != self.g.player) {
                    continue;
                }
                let cv = self.ctl_ver;
                let f = &mut self.g.fronts[fi];
                f.cv_t = now;
                f.cv_v = cv;
                f.cv_s = sig;
                self.cover_front(fi, false);
            } else if (now + fi as i64) % 2 == 0 {
                // post states (for the gap markers) every other hour per front
                let id = f.id;
                let pos: HashMap<u32, (f32, f32)> = ds.iter().map(|&d| (self.g.divs[d].id, (self.g.divs[d].x, self.g.divs[d].y))).collect();
                if let Some(c) = self.cover.get_mut(&id) {
                    for s in c.iter_mut() {
                        if s.d == 0 {
                            continue;
                        }
                        if let Some(&(x, y)) = pos.get(&s.d) {
                            s.state = if (x - s.p[0]).hypot(y - s.p[1]) < CFG.arrive_dist { 0 } else { 1 };
                        }
                    }
                }
            }
        }
        self.ao = ao0;
    }
}

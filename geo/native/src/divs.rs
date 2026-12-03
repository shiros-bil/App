// Divisions: free movement, grid A* with allocation-free buffers, hourly movement, capture trail.
use crate::sim::{Div, Sim};
use crate::topo::{MH, MW};
use crate::world::{GH, GW, KMU};

pub const CGS: usize = 6;
pub const CGW: usize = GW / CGS;
pub const CGH: usize = GH / CGS;
pub const BASE_KMH: f32 = 4.0;
// march speed on roads (index = World::road class): none, secondary, primary/trunk, motorway, railway
pub const ROAD_MULT: [f32; 5] = [1.0, 1.1, 1.2, 1.3, 1.45];
// extra cost of a road cell per other division already routed over it (so columns spread over parallel roads)
const CROWD_COST: f32 = 0.05;
// weight of the A* heuristic (see grid_route_in)
const ASTAR_W: f64 = 2.0;

pub fn km_dist(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let c = ((90.0 - (ay + by) / 2.0 / MH * 180.0) * std::f32::consts::PI / 180.0).cos();
    ((bx - ax) * c).hypot(by - ay) * KMU
}

#[derive(Default)]
pub struct AStar {
    g: Vec<f32>,
    pr: Vec<i32>,
    pi: Vec<i32>,
    st: Vec<u32>,
    cl: Vec<u32>,
    gen: u32,
    hf: Vec<f64>,
    hk: Vec<i32>,
    ce_c: Vec<u8>,
    ce_st: Vec<u32>,
    ce_gen: u32,
    // road load from each nation's routes, rebuilt at most once a game hour per nation (not per route)
    crowd_c: std::collections::HashMap<u16, Crowd>,
    crowd_cur: Option<u16>,
}

#[derive(Default)]
struct Crowd {
    h: i64,
    v: Vec<u16>,
    ks: Vec<u32>,
}

impl Sim {
    #[inline]
    pub fn road_c(&self, k: usize) -> u8 {
        self.w.road.get(k).copied().unwrap_or(0).min(4)
    }
    pub fn road_at(&self, x: f32, y: f32) -> u8 {
        let x = ((x % MW) + MW) % MW;
        let i = ((x * CGW as f32 / MW) as i32).clamp(0, CGW as i32 - 1) as usize;
        let j = ((y * CGH as f32 / MH) as i32).clamp(0, CGH as i32 - 1) as usize;
        self.road_c(j * CGW + i)
    }
    // time cost of crossing one coarse cell (1 = open country)
    #[inline]
    fn cell_cost(&self, a: &AStar, k: usize) -> f32 {
        let c = self.road_c(k);
        // the terrain in the middle of the coarse cell: routes go round mountains and marshes unless a road
        // leads through
        let fk = ((k / CGW) * CGS + CGS / 2) * GW + (k % CGW) * CGS + CGS / 2;
        let ts = crate::terrain::FX[self.w.ter(fk) as usize].spd;
        let ts = if c > 0 { ts.max(crate::terrain::ROAD_FLOOR) } else { ts };
        let mut v = 1.0 / (ROAD_MULT[c as usize] * ts);
        if c > 0 {
            if let Some(o) = a.crowd_cur {
                if let Some(cr) = a.crowd_c.get(&o) {
                    v += CROWD_COST * cr.v[k].min(6) as f32;
                }
            }
        }
        v
    }
    fn coarse_k(x: f32, y: f32) -> usize {
        let x = ((x % MW) + MW) % MW;
        let i = ((x * CGW as f32 / MW) as i32).clamp(0, CGW as i32 - 1) as usize;
        let j = ((y * CGH as f32 / MH) as i32).clamp(0, CGH as i32 - 1) as usize;
        j * CGW + i
    }
    // travel cost of a straight line (sampled every half coarse cell)
    fn line_cost(&self, a: &AStar, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
        let (dx, dy) = ((x1 - x0) * CGW as f32 / MW, (y1 - y0) * CGH as f32 / MH);
        let l = dx.hypot(dy);
        let n = (l * 2.0).ceil().max(1.0) as i32;
        let mut c = 0.0;
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            c += self.cell_cost(a, Sim::coarse_k(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t));
        }
        c * l / n as f32
    }
    // other divisions' routes load the road cells they use (see CROWD_COST)
    // the road load of nation o's routes (cached for the game hour)
    fn crowd_ready(&self, a: &mut AStar, o: u16) {
        let h = self.g.hour;
        let cr = a.crowd_c.entry(o).or_default();
        if cr.v.len() == CGW * CGH && cr.h == h {
            return;
        }
        if cr.v.len() != CGW * CGH {
            cr.v = vec![0; CGW * CGH];
            cr.ks.clear();
        }
        for &k in &cr.ks {
            cr.v[k as usize] = 0;
        }
        cr.ks.clear();
        cr.h = h;
        for d in self.g.divs.iter() {
            if d.o != o {
                continue;
            }
            let mut last = usize::MAX;
            for q in &d.path {
                let k = Sim::coarse_k(q[0], q[1]);
                if k != last && self.road_c(k) > 0 {
                    if cr.v[k] == 0 {
                        cr.ks.push(k as u32);
                    }
                    cr.v[k] = cr.v[k].saturating_add(1);
                }
                last = k;
            }
        }
    }
    // the road cells of one division's own route (taken out of the load while it is routed)
    fn own_road_cells(&self, di: usize) -> Vec<usize> {
        let mut v = Vec::new();
        let mut last = usize::MAX;
        if let Some(d) = self.g.divs.get(di) {
            for q in &d.path {
                let k = Sim::coarse_k(q[0], q[1]);
                if k != last && self.road_c(k) > 0 {
                    v.push(k);
                }
                last = k;
            }
        }
        v
    }
    pub fn reg_spd(&self, r: u32) -> f32 {
        let a = self.w.rkm[r as usize].max(1.0) / 1000.0;
        (1.25 - 0.12 * a.log10()).clamp(0.55, 1.25)
    }
    pub fn div_spd(&self, d: &Div) -> f32 {
        let base = if d.kmh > 0.0 { d.kmh } else { BASE_KMH };
        let plan = if d.k > 0.0 { d.k } else { 1.0 };
        // crossing a major river: much slower while on the river cell (and next to it)
        let c = self.cell_at(d.x, d.y);
        let ford = if self.w.riv[c] != 0 || self.w.riv[c.saturating_sub(1)] != 0 || self.w.riv[(c + 1).min(GW * GH - 1)] != 0 { 0.3 } else { 1.0 };
        // terrain: forests, hills, mountains, marshes... slow the march (a road through them much less)
        let road = self.road_at(d.x, d.y);
        let ts = crate::terrain::FX[self.w.ter(c) as usize].spd;
        let ts = if road > 0 { ts.max(crate::terrain::ROAD_FLOOR) } else { ts };
        base * self.reg_spd(d.r) * plan * ford * ts * ROAD_MULT[road as usize]
    }
    pub fn path_km(d: &Div) -> f32 {
        let (mut x, mut y, mut l) = (d.x, d.y, 0.0);
        for q in &d.path {
            l += km_dist(x, y, q[0], q[1]);
            x = q[0];
            y = q[1];
        }
        l
    }
    pub fn div_eta(&self, d: &Div) -> f32 {
        let tot = if d.p_tot > 0.0 { d.p_tot } else { Sim::path_km(d) };
        (tot - d.p_done).max(0.0) / self.div_spd(d).max(0.01)
    }

    fn ce_ok(&self, a: &mut AStar, r: u32) -> bool {
        let r = r as usize;
        if a.ce_st[r] != a.ce_gen {
            a.ce_st[r] = a.ce_gen;
            a.ce_c[r] = self.can_enter_owner(r as u32) as u8;
        }
        a.ce_c[r] == 1
    }
    fn pass_k(&self, a: &mut AStar, k: usize) -> bool {
        let r = self.w.reg[k];
        if r == 0 {
            return false;
        }
        if self.route_own && self.ctrl_of(k) != self.ao {
            return false;
        }
        if self.route_safe {
            let c = self.ctrl_of(k);
            if c != self.ao && self.at_war(self.ao, c) {
                return false;
            }
        }
        // demilitarised buffer zones: no troops (a division withdrawing home after the peace may cross it)
        if self.is_buf(k) && self.pass_nat.is_none() {
            return false;
        }
        // by who holds the cell: our own land always (also a part of a province annexed by treaty), someone
        // else's piece inside a province (annexed from us after a peace, occupied) by that holder
        let c = self.ctrl_of(k);
        if c == self.ao {
            return true;
        }
        if c != self.g.owner[r as usize - 1] {
            return self.can_enter_nat(c);
        }
        self.ce_ok(a, r as u32 - 1)
    }
    // a bridge (or causeway): a coarse cell over water that a major road or railway crosses (Crimean bridge,
    // dams, causeways) — troops may march along it
    #[inline]
    pub fn bridge_c(&self, ck: usize) -> bool {
        self.road_c(ck) >= 2
    }
    // a bridge this side may use: a major road over water whose coarse cell holds no land it may not enter
    // (a road or railway across a foreign country is not a bridge)
    fn bridge_ok(&self, a: &mut AStar, ck: usize) -> bool {
        if !self.bridge_c(ck) {
            return false;
        }
        let (ci, cj) = (ck % CGW, ck / CGW);
        let mut wet = false;
        for fj in 0..CGS {
            for fi in 0..CGS {
                let k = (cj * CGS + fj) * GW + ci * CGS + fi;
                if self.w.reg[k] == 0 {
                    wet = true;
                } else if !self.pass_k(a, k) {
                    return false;
                }
            }
        }
        wet
    }
    // coarse cell has water (or impassable land) among its fine cells
    fn coarse_wet(&self, a: &mut AStar, ci: usize, cj: usize) -> bool {
        for fj in 0..CGS {
            for fi in 0..CGS {
                let k = (cj * CGS + fj) * GW + ci * CGS + fi;
                // water, a buffer zone or land of a country this side may not enter (so steps along a border
                // never cut across a corner of it)
                if !self.pass_k(a, k) {
                    return true;
                }
            }
        }
        false
    }
    // passable fine cell nearest to the coarse cell centre
    fn coarse_rep(&self, a: &mut AStar, ci: usize, cj: usize) -> Option<[f32; 2]> {
        let mut best = None;
        let mut bd = i32::MAX;
        for fj in 0..CGS {
            for fi in 0..CGS {
                let fk = (cj * CGS + fj) * GW + ci * CGS + fi;
                if self.pass_k(a, fk) {
                    let d = (2 * fi as i32 - CGS as i32 + 1).pow(2) + (2 * fj as i32 - CGS as i32 + 1).pow(2);
                    if d < bd {
                        bd = d;
                        best = Some([((ci * CGS + fi) as f32 + 0.5) * MW / GW as f32, ((cj * CGS + fj) as f32 + 0.5) * MH / GH as f32]);
                    }
                }
            }
        }
        best
    }
    fn los_ok(&self, a: &mut AStar, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        let (fa, fb, fc, fe) = (x0 * GW as f32 / MW, y0 * GH as f32 / MH, x1 * GW as f32 / MW, y1 * GH as f32 / MH);
        let n = ((fc - fa).hypot(fe - fb) * 2.0).ceil() as i32 + 1;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let x = ((fa + (fc - fa) * t).floor() as i32).rem_euclid(GW as i32) as usize;
            let y = ((fb + (fe - fb) * t).floor() as i32).clamp(0, GH as i32 - 1) as usize;
            if !self.pass_k(a, y * GW + x) {
                return false;
            }
        }
        true
    }
    pub fn los_free(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        let mut a = std::mem::take(&mut self.astar);
        self.prep_ce(&mut a);
        let ok = self.los_ok(&mut a, x0, y0, x1, y1);
        self.astar = a;
        ok
    }
    fn prep_ce(&self, a: &mut AStar) {
        let nr = self.w.nreg();
        if a.ce_c.len() != nr {
            a.ce_c = vec![0; nr];
            a.ce_st = vec![0; nr];
        }
        a.ce_gen = a.ce_gen.wrapping_add(1);
        if a.ce_gen == 0 {
            a.ce_st.iter_mut().for_each(|v| *v = 0);
            a.ce_gen = 1;
        }
    }
    pub fn grid_route(&mut self, sx: f32, sy: f32, tx: f32, ty: f32) -> Option<Vec<[f32; 2]>> {
        let mut a = std::mem::take(&mut self.astar);
        let r = self.grid_route_in(&mut a, sx, sy, tx, ty);
        self.astar = a;
        r
    }
    // route for division `di`: roads of other divisions' routes count as busier
    pub fn grid_route_div(&mut self, di: usize, sx: f32, sy: f32, tx: f32, ty: f32) -> Option<Vec<[f32; 2]>> {
        let mut a = std::mem::take(&mut self.astar);
        // a short free hop needs no road search (and no road load)
        self.prep_ce(&mut a);
        let short = ((tx - sx) * CGW as f32 / MW).hypot((ty - sy) * CGH as f32 / MH) < 1.5;
        if (self.w.road.is_empty() || short) && self.los_ok(&mut a, sx, sy, tx, ty) {
            self.astar = a;
            return Some(vec![[tx, ty]]);
        }
        let o = self.g.divs.get(di).map(|d| d.o).unwrap_or(self.ao);
        let own = if self.w.road.is_empty() { Vec::new() } else { self.own_road_cells(di) };
        if !self.w.road.is_empty() {
            self.crowd_ready(&mut a, o);
            if let Some(cr) = a.crowd_c.get_mut(&o) {
                for &k in &own {
                    cr.v[k] = cr.v[k].saturating_sub(1);
                }
            }
            a.crowd_cur = Some(o);
        }
        let r = self.grid_route_in(&mut a, sx, sy, tx, ty);
        a.crowd_cur = None;
        if let Some(cr) = a.crowd_c.get_mut(&o) {
            for &k in &own {
                cr.v[k] = cr.v[k].saturating_add(1);
            }
        }
        self.astar = a;
        r
    }
    fn grid_route_in(&self, a: &mut AStar, sx: f32, sy: f32, tx: f32, ty: f32) -> Option<Vec<[f32; 2]>> {
        self.prep_ce(a);
        let direct = self.los_ok(a, sx, sy, tx, ty);
        // without road data, or for short hops, a free straight line is the route
        let short = ((tx - sx) * CGW as f32 / MW).hypot((ty - sy) * CGH as f32 / MH) < 1.5;
        if direct && (self.w.road.is_empty() || short) {
            return Some(vec![[tx, ty]]);
        }
        let r = self.grid_astar(a, sx, sy, tx, ty);
        if r.is_none() && direct {
            return Some(vec![[tx, ty]]);
        }
        r
    }
    fn grid_astar(&self, a: &mut AStar, sx: f32, sy: f32, tx: f32, ty: f32) -> Option<Vec<[f32; 2]>> {
        let n = CGW * CGH;
        if a.g.len() != n {
            a.g = vec![0.0; n];
            a.pr = vec![0; n];
            a.pi = vec![0; n];
            a.st = vec![0; n];
            a.cl = vec![0; n];
        }
        a.gen = a.gen.wrapping_add(1);
        if a.gen == 0 {
            a.st.iter_mut().for_each(|v| *v = 0);
            a.cl.iter_mut().for_each(|v| *v = 0);
            a.gen = 1;
        }
        let gen = a.gen;
        // the probe points of a coarse cell: its centre and four points a quarter in from its corners
        let (c, lo, hi) = (CGS / 2, CGS / 4, CGS - 1 - CGS / 4);
        let off = [c, c, lo, lo, hi, hi, lo, hi, hi, lo];
        let cgw = CGW as i32;
        let si = (sx * CGW as f32 / MW).floor() as i32;
        let sj = (sy * CGH as f32 / MH).floor() as i32;
        let mut ti = (tx * CGW as f32 / MW).floor() as i32;
        let tj = (ty * CGH as f32 / MH).floor() as i32;
        while ti - si > cgw / 2 {
            ti -= cgw;
        }
        while ti - si < -cgw / 2 {
            ti += cgw;
        }
        let key = |i: i32, j: i32| (j * cgw + i.rem_euclid(cgw)) as usize;
        let mut hn = 0usize;
        a.hf.clear();
        a.hk.clear();
        macro_rules! push {
            ($f:expr, $k:expr) => {{
                if hn == a.hf.len() {
                    a.hf.push(0.0);
                    a.hk.push(0);
                }
                a.hf[hn] = $f;
                a.hk[hn] = $k as i32;
                let mut i = hn;
                hn += 1;
                while i > 0 {
                    let q = (i - 1) >> 1;
                    if a.hf[q] <= a.hf[i] {
                        break;
                    }
                    a.hf.swap(q, i);
                    a.hk.swap(q, i);
                    i = q;
                }
            }};
        }
        if sj < 0 || sj >= CGH as i32 || tj < 0 || tj >= CGH as i32 {
            return None;
        }
        let s0 = key(si, sj);
        let t0 = key(ti, tj);
        a.st[s0] = gen;
        a.g[s0] = 0.0;
        a.pr[s0] = -1;
        a.pi[s0] = si;
        // cheapest possible cell (railway) keeps the heuristic admissible; weighted a little (terrain makes most
        // cells dearer, so a pure lower bound let the search spread far too wide): routes stay within a few
        // percent of the best and are found several times faster
        let hmin = (1.0 / ROAD_MULT[4]) as f64 * ASTAR_W;
        push!(((ti - si) as f64).hypot((tj - sj) as f64) * hmin, s0);
        let mut it = 0;
        let mut found = false;
        while hn > 0 && it < self.astar_cap {
            it += 1;
            // pop
            let k = a.hk[0] as usize;
            hn -= 1;
            if hn > 0 {
                a.hf[0] = a.hf[hn];
                a.hk[0] = a.hk[hn];
                let mut i = 0;
                loop {
                    let l = 2 * i + 1;
                    let r = l + 1;
                    let mut m = i;
                    if l < hn && a.hf[l] < a.hf[m] {
                        m = l;
                    }
                    if r < hn && a.hf[r] < a.hf[m] {
                        m = r;
                    }
                    if m == i {
                        break;
                    }
                    a.hf.swap(m, i);
                    a.hk.swap(m, i);
                    i = m;
                }
            }
            if a.cl[k] == gen {
                continue;
            }
            a.cl[k] = gen;
            if k == t0 {
                found = true;
                break;
            }
            let ui = a.pi[k];
            let uj = (k / CGW) as i32;
            let g = a.g[k];
            for dj in -1..=1 {
                for di in -1..=1 {
                    if di == 0 && dj == 0 {
                        continue;
                    }
                    let vi = ui + di;
                    let vj = uj + dj;
                    if vj < 0 || vj >= CGH as i32 {
                        continue;
                    }
                    let v = key(vi, vj);
                    if a.cl[v] == gen {
                        continue;
                    }
                    if v != t0 {
                        let x = vi.rem_euclid(cgw) as usize;
                        let mut p = false;
                        let mut q = 0;
                        while q < 10 {
                            if self.pass_k(a, (vj as usize * CGS + off[q + 1]) * GW + x * CGS + off[q]) {
                                p = true;
                                break;
                            }
                            q += 2;
                        }
                        // a road over the water (bridge): passable when its own coarse cell carries a major road
                        if !p && !self.bridge_ok(a, v) {
                            continue;
                        }
                    }
                    let x = vi.rem_euclid(cgw) as usize;
                    // next to water (lake/sea) the coarse step must also be a dry straight line between the land
                    // points of both cells, otherwise routes hop across narrow lakes
                    if v != t0 {
                        let (ux, uy) = (ui.rem_euclid(cgw) as usize, uj as usize);
                        // along a bridge (both cells on a major road) the step needs no dry line
                        let on_bridge = self.bridge_ok(a, k) && self.bridge_ok(a, v);
                        if !on_bridge && (self.coarse_wet(a, ux, uy) || self.coarse_wet(a, x, vj as usize)) {
                            match (self.coarse_rep(a, ux, uy), self.coarse_rep(a, x, vj as usize)) {
                                (Some(p0), Some(p1)) => {
                                    let mut p1 = p1;
                                    while p1[0] - p0[0] > MW / 2.0 {
                                        p1[0] -= MW;
                                    }
                                    while p1[0] - p0[0] < -MW / 2.0 {
                                        p1[0] += MW;
                                    }
                                    if !self.los_ok(a, p0[0], p0[1], p1[0], p1[1]) {
                                        continue;
                                    }
                                }
                                _ => continue,
                            }
                        }
                    }
                    // fording a major river costs extra, so routes prefer fewer crossings
                    let ford = if self.w.riv[(vj as usize * CGS + CGS / 2) * GW + x * CGS + CGS / 2] != 0 { 2.5 } else { 0.0 };
                    let step = if di != 0 && dj != 0 { 1.4142 } else { 1.0 };
                    let ng = g + step * 0.5 * (self.cell_cost(a, k) + self.cell_cost(a, v)) + ford;
                    let gv = if a.st[v] == gen { a.g[v] } else { 1e30 };
                    if ng < gv {
                        a.st[v] = gen;
                        a.g[v] = ng;
                        a.pr[v] = k as i32;
                        a.pi[v] = vi;
                        push!(ng as f64 + ((ti - vi) as f64).hypot((tj - vj) as f64) * hmin, v);
                    }
                }
            }
        }
        if !found {
            return None;
        }
        let mut cells = Vec::new();
        let mut k = t0 as i32;
        while k >= 0 && k as usize != s0 {
            let ku = k as usize;
            // centre of the coarse cell, moved onto the nearest passable fine cell inside it (never into a lake)
            let (ci, cj) = (a.pi[ku].rem_euclid(cgw) as usize, ku / CGW);
            let mut best = [(a.pi[ku] as f32 + 0.5) * MW / CGW as f32, (cj as f32 + 0.5) * MH / CGH as f32];
            let mut bd = i32::MAX;
            for fj in 0..CGS {
                for fi in 0..CGS {
                    let fk = (cj * CGS + fj) * GW + ci * CGS + fi;
                    if self.pass_k(a, fk) {
                        let d = (2 * fi as i32 - CGS as i32 + 1).pow(2) + (2 * fj as i32 - CGS as i32 + 1).pow(2);
                        if d < bd {
                            bd = d;
                            best = [((a.pi[ku] * CGS as i32 + fi as i32) as f32 + 0.5) * MW / GW as f32, ((cj * CGS + fj) as f32 + 0.5) * MH / GH as f32];
                        }
                    }
                }
            }
            // on a road cell the waypoint is the road itself (if that spot may be entered)
            let ck = cj * CGW + ci;
            if self.road_c(ck) > 0 {
                let rp = self.w.road_pt[ck];
                let q = [(a.pi[ku] as f32 + (rp[0] as f32 + 0.5) / 256.0) * MW / CGW as f32, (cj as f32 + (rp[1] as f32 + 0.5) / 256.0) * MH / CGH as f32];
                let fx = ((q[0] * GW as f32 / MW).floor() as i32).rem_euclid(GW as i32) as usize;
                let fy = ((q[1] * GH as f32 / MH) as usize).min(GH - 1);
                if self.pass_k(a, fy * GW + fx) || (bd == i32::MAX && self.bridge_ok(a, ck)) {
                    best = q;
                }
            }
            cells.push(best);
            k = a.pr[ku];
        }
        cells.reverse();
        if let Some(l) = cells.last_mut() {
            *l = [tx, ty];
        } else {
            cells.push([tx, ty]);
        }
        // straighten: skip waypoints only where the straight line is free and not slower (roads stay roads)
        let mut cum = vec![0f32; cells.len() + 1];
        let (mut px, mut py) = (sx, sy);
        for (m, c) in cells.iter().enumerate() {
            cum[m + 1] = cum[m] + self.line_cost(a, px, py, c[0], c[1]);
            px = c[0];
            py = c[1];
        }
        let mut out = Vec::new();
        let (mut cx, mut cy) = (sx, sy);
        let mut ci0 = 0usize;
        let mut i = 0;
        while i < cells.len() {
            // waypoints on major roads (primary and up, railways) are never cut: the column follows the road
            let mut lim = cells.len() - 1;
            for m in i..cells.len() - 1 {
                if self.road_at(cells[m][0], cells[m][1]) >= 2 {
                    lim = m;
                    break;
                }
            }
            let mut j = lim;
            while j > i && !(self.los_ok(a, cx, cy, cells[j][0], cells[j][1]) && self.line_cost(a, cx, cy, cells[j][0], cells[j][1]) <= (cum[j + 1] - cum[ci0]) * 1.001 + 1e-4) {
                j -= 1;
            }
            ci0 = j + 1;
            out.push(cells[j]);
            cx = cells[j][0];
            cy = cells[j][1];
            i = j + 1;
        }
        Some(out)
    }

    fn find_route(&self, a: u32, b: u32) -> Option<Vec<u32>> {
        if a == b {
            return Some(vec![a]);
        }
        let n = self.w.nreg();
        let mut dist = vec![f64::MAX; n];
        let mut prev = vec![-1i64; n];
        dist[a as usize] = 0.0;
        let mut h = std::collections::BinaryHeap::new();
        #[derive(PartialEq)]
        struct E(f64, u32);
        impl Eq for E {}
        impl PartialOrd for E {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for E {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.partial_cmp(&self.0).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
        h.push(E(0.0, a));
        while let Some(E(d, u)) = h.pop() {
            if u == b {
                break;
            }
            if d > dist[u as usize] {
                continue;
            }
            for &v in &self.w.nb[u as usize] {
                if !self.can_enter(v) {
                    continue;
                }
                let (pu, pv) = (self.w.lp(u as usize), self.w.lp(v as usize));
                let w = km_dist(pu[0], pu[1], pv[0], pv[1]) as f64 * (1.0 / self.reg_spd(u) as f64 + 1.0 / self.reg_spd(v) as f64) / 2.0;
                let nd = d + w;
                if nd < dist[v as usize] {
                    dist[v as usize] = nd;
                    prev[v as usize] = u as i64;
                    h.push(E(nd, v));
                }
            }
        }
        if prev[b as usize] < 0 {
            return None;
        }
        let mut out = vec![b];
        let mut u = b;
        while u != a {
            u = prev[u as usize] as u32;
            out.push(u);
        }
        out.reverse();
        Some(out)
    }

    // order a division to the exact point; returns false (with toast unless quiet) if impossible
    // divisions marching to the same place don't walk in single file: each keeps its own lane, shifted
    // sideways from the common route (fading in after the start and out before the target), where the
    // shifted point is still land it may enter
    fn spread_path(&mut self, di: usize, p: &mut Vec<[f32; 2]>) {
        if p.len() < 3 {
            return;
        }
        let mut cum = vec![0f32; p.len()];
        for i in 1..p.len() {
            cum[i] = cum[i - 1] + (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
        }
        let tot = cum[p.len() - 1];
        if tot < 3.0 {
            return;
        }
        let id = self.g.divs[di].id;
        let h = ((id.wrapping_mul(2654435761) >> 8) & 0xffff) as f32 / 65535.0;
        let lane = (h - 0.5) * 2.0 * 1.1;
        let ramp = 2.5f32.min(tot / 3.0);
        let src = p.clone();
        for i in 1..p.len() - 1 {
            let f = (cum[i].min(tot - cum[i]) / ramp).min(1.0);
            // on roads the column keeps to the road (parallel roads spread them instead, see CROWD_COST)
            if f <= 0.0 || self.road_at(src[i][0], src[i][1]) > 0 {
                continue;
            }
            let (a, b) = (src[i - 1], src[i + 1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy);
            if l < 1e-6 {
                continue;
            }
            let q = [src[i][0] - dy / l * lane * f, src[i][1] + dx / l * lane * f];
            let r = self.region_at(q[0], q[1]);
            // the shifted point must be on land (not a lake) and reachable in a straight line both ways
            if r >= 0 && self.can_enter(r as u32) && self.w.reg[self.cell_at(q[0], q[1])] != 0 && self.los_free(p[i - 1][0], p[i - 1][1], q[0], q[1]) && self.los_free(q[0], q[1], src[i + 1][0], src[i + 1][1]) {
                p[i] = q;
            }
        }
    }
    pub fn order_div(&mut self, di: usize, tx: f32, ty: f32, tr: u32, quiet: bool) -> bool {
        let had = self.g.divs[di].path.last().copied();
        // a division withdrawing home may be routed over the former enemy's land
        let pn = self.pass_nat;
        if self.g.divs[di].ret.is_some() {
            self.pass_nat = self.g.divs[di].ret;
        }
        let ok = self.order_div0(di, tx, ty, tr, quiet);
        self.pass_nat = pn;
        if ok {
            let d = &mut self.g.divs[di];
            let same = had.map(|h| (h[0] - tx).hypot(h[1] - ty) < 0.3).unwrap_or(false);
            if same {
                let done = d.p_done;
                d.p_tot = Sim::path_km(d) + done;
            } else {
                d.p_tot = Sim::path_km(d);
                d.p_done = 0.0;
            }
        }
        ok
    }
    fn order_div0(&mut self, di: usize, mut tx: f32, ty: f32, tr: u32, quiet: bool) -> bool {
        {
            let d = &mut self.g.divs[di];
            d.hold = false;
            d.pf = 0;
        }
        let (dx, dy) = (self.g.divs[di].x, self.g.divs[di].y);
        while tx - dx > MW / 2.0 {
            tx -= MW;
        }
        while tx - dx < -MW / 2.0 {
            tx += MW;
        }
        // the target cell itself: our land in a province that is still the old owner's is fine, the rest of it not
        let tk = self.cell_at(tx, ty);
        let ok = if self.w.reg[tk] != 0 { self.can_enter_k(tk) } else { self.can_enter(tr) };
        if !ok {
            if !quiet {
                let holder = if self.w.reg[tk] != 0 { self.ctrl_of(tk) } else { self.g.owner[tr as usize] };
                let s = format!("Нельзя: нет войны ({})", self.nm(holder));
                self.toast(s);
            }
            return false;
        }
        let mut gp = self.grid_route_div(di, dx, dy, tx, ty);
        if let Some(g) = &gp {
            if g.is_empty() {
                gp = Some(vec![[tx, ty]]);
            }
        }
        if gp.is_none() && (self.route_own || self.route_safe) {
            return false;
        }
        if let Some(gp) = gp {
            let mut p: Vec<[f32; 2]> = vec![[dx, dy]];
            p.extend(gp);
            if p.len() > 2 {
                let saved = self.route_own;
                self.route_own = false;
                for _ in 0..2 {
                    let mut q = vec![p[0]];
                    for i in 1..p.len() - 1 {
                        let (a, b, c) = (p[i - 1], p[i], p[i + 1]);
                        let p1 = [b[0] * 0.75 + a[0] * 0.25, b[1] * 0.75 + a[1] * 0.25];
                        let p2 = [b[0] * 0.75 + c[0] * 0.25, b[1] * 0.75 + c[1] * 0.25];
                        if self.los_free(p1[0], p1[1], p2[0], p2[1]) {
                            q.push(p1);
                            q.push(p2);
                        } else {
                            q.push(b);
                        }
                    }
                    q.push(*p.last().unwrap());
                    p = q;
                }
                self.route_own = saved;
            }
            self.spread_path(di, &mut p);
            let d = &mut self.g.divs[di];
            d.path = p[1..].iter().map(|q| [q[0], q[1], -1.0]).collect();
            if let Some(l) = d.path.last_mut() {
                l[2] = tr as f32;
            }
            return true;
        }
        // fallback: region graph route through shared border points
        let dr = self.g.divs[di].r;
        let rt = match self.find_route(dr, tr) {
            Some(r) => r,
            None => {
                if !quiet {
                    self.toast("Нет сухопутного пути");
                }
                return false;
            }
        };
        let mut p: Vec<[f32; 3]> = vec![[dx, dy, dr as f32]];
        for i in 1..rt.len() {
            let (a, b) = (rt[i - 1], rt[i]);
            let k = if a < b { a as u64 * 100000 + b as u64 } else { b as u64 * 100000 + a as u64 };
            match self.w.bp.get(&k) {
                Some(q) => p.push([q[0], q[1], b as f32]),
                None => {
                    let l = self.w.lp(b as usize);
                    p.push([l[0], l[1], b as f32])
                }
            }
        }
        p.push([tx, ty, tr as f32]);
        for i in 1..p.len() {
            while p[i][0] - p[i - 1][0] > MW / 2.0 {
                p[i][0] -= MW;
            }
            while p[i][0] - p[i - 1][0] < -MW / 2.0 {
                p[i][0] += MW;
            }
        }
        for _ in 0..3 {
            let mut q = vec![p[0]];
            for i in 0..p.len() - 1 {
                let (a, b) = (p[i], p[i + 1]);
                q.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25, b[2]]);
                q.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75, b[2]]);
            }
            q.push(*p.last().unwrap());
            p = q;
        }
        self.g.divs[di].path = p[1..].to_vec();
        true
    }

    pub fn new_div(&mut self, r: u32, px: Option<f32>, py: Option<f32>, free: bool) -> usize {
        let p = self.g.player;
        self.new_div_for(p, r, px, py, free)
    }
    // a division of nation `o` (the player's toast / selection only for the player)
    pub fn new_div_for(&mut self, o: u16, r: u32, px: Option<f32>, py: Option<f32>, free: bool) -> usize {
        if !free {
            let c = self.div_cost_of(o);
            let n = &mut self.g.nat[o as usize];
            n.army -= 10000.0;
            n.money -= c;
        }
        self.g.div_n += 1;
        let lp = self.w.lp(r as usize);
        // numbered per nation, so each army has its own 1st, 2nd... divisions
        let num = self.g.divs.iter().filter(|d| d.o == o).count() + 1 + self.ai.lost_n.get(&o).copied().unwrap_or(0) as usize;
        let (mut x, mut y, mut r) = (px.unwrap_or(lp[0]), py.unwrap_or(lp[1]), r);
        // never formed on a lake or on land somebody else holds (a region's label point can lie on water)
        let k = self.cell_at(x, y);
        if self.w.reg[k] == 0 || self.ctrl_of(k) != o {
            if let Some(q) = self.free_mine(o, x, y, 40) {
                x = q[0];
                y = q[1];
                r = q[2] as u32;
            }
        }
        let d = Div { id: self.g.div_n, o, n: format!("{}-я пехотная", num), x, y, r, str_: 10000.0, org: 1.0, ..Default::default() };
        self.g.divs.push(d);
        let i = self.g.divs.len() - 1;
        if !free && o == self.g.player {
            let id = self.g.divs[i].id;
            self.sel_div = Some(id);
            self.sels = vec![id];
            let s = format!("{} дивизия сформирована · нажмите куда идти", self.g.divs[i].n);
            self.toast(s);
        }
        self.dirty_ui = true;
        i
    }
    pub fn zone_pt(&self, r: u32, z: u16) -> [f32; 2] {
        let [x0, y0, x1, y1] = self.cell_box(r as usize);
        let (mut sx, mut sy, mut n) = (0f64, 0f64, 0u64);
        let mut best: Option<(usize, usize)> = None;
        for j in y0..=y1 {
            for i in x0..=x1 {
                let k = j * GW + i;
                if self.w.reg[k] as u32 == r + 1 && (if z != 0 { self.ctl[k] == z } else { self.ctrl_of(k) == self.ao }) {
                    sx += i as f64;
                    sy += j as f64;
                    n += 1;
                    if best.is_none() {
                        best = Some((i, j));
                    }
                }
            }
        }
        if n == 0 {
            return self.w.lp(r as usize);
        }
        let (mut cx, mut cy) = (sx / n as f64, sy / n as f64);
        let k = cy as usize * GW + cx as usize;
        if !(self.w.reg[k] as u32 == r + 1 && (z == 0 || self.ctl[k] == z)) {
            let b = best.unwrap();
            cx = b.0 as f64;
            cy = b.1 as f64;
        }
        [((cx + 0.5) * MW as f64 / GW as f64) as f32, ((cy + 0.5) * MH as f64 / GH as f64) as f32]
    }
    pub fn new_div_z(&mut self, r: u32, z: u16) {
        let p = self.zone_pt(r, z);
        self.new_div(r, Some(p[0]), Some(p[1]), false);
    }
    pub fn test_divs(&mut self, r: u32, z: u16) {
        let p = self.zone_pt(r, z);
        for _ in 0..10 {
            let (a, b) = (self.rand(), self.rand());
            self.new_div(r, Some(p[0] + (a as f32 - 0.5) * 1.5), Some(p[1] + (b as f32 - 0.5)), true);
        }
        self.toast("+10 дивизий (тест)");
    }

    pub fn move_divs(&mut self, hrs: f32) -> bool {
        let mut mv = false;
        let ao0 = self.ao;
        for di in 0..self.g.divs.len() {
            let me = self.g.divs[di].o;
            self.ao = me;
            // withdrawing home: the former enemy's land is open to it (unless the war is back on)
            if let Some(x) = self.g.divs[di].ret {
                if self.at_war(me, x) || self.g.divs[di].path.is_empty() {
                    self.g.divs[di].ret = None;
                }
            }
            let ret = self.g.divs[di].ret.is_some();
            self.pass_nat = self.g.divs[di].ret;
            let mut left = hrs;
            // a division locked in battle does not advance into enemy land this hour
            // engaged, or encircled (it can only get out through a corridor its own side opens)
            // ... except a breakout: a cut-off division sent out by hand (not holding a post) that still has the
            // organisation for it fights its way out, battle or not
            let d0 = &self.g.divs[di];
            let breakout = d0.enc && !d0.hold && d0.pf == 0 && d0.org >= crate::ai::BREAKOUT_ORG;
            if !breakout && (d0.eng > 0 || d0.enc) {
                if let Some(q) = self.g.divs[di].path.first() {
                    let k = self.cell_at(q[0], q[1]);
                    if self.w.reg[k] == 0 || self.ctrl_of(k) != me {
                        continue;
                    }
                }
            }
            if self.g.divs[di].wait > 0.0 {
                let w = self.g.divs[di].wait.min(left);
                self.g.divs[di].wait -= w;
                left -= w;
            }
            while left > 0.0 && !self.g.divs[di].path.is_empty() {
                let q = self.g.divs[di].path[0];
                let dr = self.g.divs[di].r;
                if q[2] >= 0.0 && q[2] as u32 != dr && !self.can_enter_k(self.cell_at(q[0], q[1])) && (self.w.reg[self.cell_at(q[0], q[1])] != 0 || !self.can_enter_owner(q[2] as u32)) {
                    self.g.divs[di].path.clear();
                    if me == self.g.player {
                        let s = format!("{}: граница закрыта", self.g.divs[di].n);
                        self.toast(s);
                    }
                    break;
                }
                let spd = self.div_spd(&self.g.divs[di]);
                let (sx, sy) = (self.g.divs[di].x, self.g.divs[di].y);
                let kmf = km_dist(sx, sy, q[0], q[1]);
                let km = kmf.min(15.0);
                let t = km / spd;
                mv = true;
                {
                    let d = &mut self.g.divs[di];
                    if t <= left {
                        left -= t;
                        if km >= kmf {
                            d.x = q[0];
                            d.y = q[1];
                            d.path.remove(0);
                        } else {
                            let f = km / kmf;
                            d.x += (q[0] - d.x) * f;
                            d.y += (q[1] - d.y) * f;
                        }
                    } else {
                        let f = left / t * km / kmf.max(1e-6);
                        d.x += (q[0] - d.x) * f;
                        d.y += (q[1] - d.y) * f;
                        left = 0.0;
                    }
                }
                let (nx, ny) = (self.g.divs[di].x, self.g.divs[di].y);
                // a holder marching to its post never steps from our land onto land the enemy took meanwhile (its
                // route was laid before): it stops and gets a new route around it
                if self.g.divs[di].hold && self.g.divs[di].pf == 0 {
                    let (k0, k1) = (self.cell_at(sx, sy), self.cell_at(nx, ny));
                    if self.w.reg[k0] != 0 && self.w.reg[k1] != 0 && self.ctrl_of(k0) == me {
                        let c = self.ctrl_of(k1);
                        // clipping a corner of a border cell is fine (our land touches it); walking into the
                        // enemy's land beyond the border is not
                        let deep = || {
                            let (x, y) = ((k1 % GW) as i64, (k1 / GW) as i64);
                            ![(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)].iter().any(|&(dx, dy)| {
                                let yy = y + dy;
                                if yy < 0 || yy >= GH as i64 {
                                    return false;
                                }
                                let n = yy as usize * GW + (x + dx).rem_euclid(GW as i64) as usize;
                                self.w.reg[n] != 0 && self.ctrl_of(n) == me
                            })
                        };
                        if c != me && self.at_war(me, c) && deep() {
                            let (id, cv) = {
                                let d = &mut self.g.divs[di];
                                d.x = sx;
                                d.y = sy;
                                d.path.clear();
                                (d.id, d.cv)
                            };
                            if let Some(cv) = cv {
                                let kc = self.cell_at(cv[0], cv[1]);
                                let lost = self.w.reg[kc] == 0 || {
                                    let c = self.ctrl_of(kc);
                                    c != me && self.at_war(me, c)
                                };
                                if lost {
                                    // the post itself is in the enemy's hands now: the front hands out a new one
                                    self.g.divs[di].cv = None;
                                    if let Some(fi) = self.g.fronts.iter().position(|f| f.divs.contains(&id)) {
                                        self.g.fronts[fi].cv_s = 0;
                                    }
                                } else {
                                    let r = self.region_at(cv[0], cv[1]);
                                    if r >= 0 && self.rq_t.insert(id, [cv[0], cv[1], r as f32]).is_none() {
                                        self.rq.push_back(id);
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
                // every step, not only at a province border: land held by a nation we may not enter (a piece of
                // our own province annexed by it after a peace) stops the march (a division already standing on
                // such land may still walk off it)
                {
                    let (k0, k1) = (self.cell_at(sx, sy), self.cell_at(nx, ny));
                    if self.w.reg[k1] != 0 && !self.can_enter_k(k1) && (self.w.reg[k0] == 0 || self.can_enter_k(k0)) {
                        let d = &mut self.g.divs[di];
                        d.x = sx;
                        d.y = sy;
                        d.path.clear();
                        if me == self.g.player {
                            let s = format!("{}: граница закрыта", self.g.divs[di].n);
                            self.toast(s);
                        }
                        break;
                    }
                }
                // a demilitarised buffer zone stops any march (also routes found over the region graph), except a
                // withdrawal home
                if !ret && self.is_buf(self.cell_at(nx, ny)) {
                    let d = &mut self.g.divs[di];
                    d.x = sx;
                    d.y = sy;
                    d.path.clear();
                    if me == self.g.player {
                        let s = format!("{}: буферная зона, проход запрещён", self.g.divs[di].n);
                        self.toast(s);
                    }
                    break;
                }
                let mut nr = self.region_at(nx, ny);
                if nr < 0 && q[2] >= 0.0 && self.g.divs[di].path.is_empty() {
                    nr = q[2] as i64;
                }
                if nr >= 0 && nr as u32 != self.g.divs[di].r {
                    let nr = nr as u32;
                    let nk = self.cell_at(nx, ny);
                    if if self.w.reg[nk] != 0 { !self.can_enter_k(nk) } else { !self.can_enter_owner(nr) } {
                        // never a step onto land of a nation we may not enter, even to cut a corner on the way to
                        // somewhere we may go: the division stays on this side and is routed again
                        let (id, cv, hold) = {
                            let d = &mut self.g.divs[di];
                            d.x = sx;
                            d.y = sy;
                            d.path.clear();
                            (d.id, d.cv, d.hold)
                        };
                        if hold {
                            if let Some(cv) = cv {
                                let r = self.region_at(cv[0], cv[1]);
                                if r >= 0 && self.rq_t.insert(id, [cv[0], cv[1], r as f32]).is_none() {
                                    self.rq.push_back(id);
                                }
                            }
                        } else if me == self.g.player {
                            let s = format!("{}: граница закрыта", self.g.divs[di].n);
                            self.toast(s);
                        }
                        break;
                    } else {
                        self.g.divs[di].r = nr;
                        let o = self.g.owner[nr as usize];
                        // a sliver province (too small for the cell grid) changes hands only once the land
                        // around it is already ours, never just because a division walked across it
                        if o != me && self.at_war(me, o) && self.w.rc[nr as usize] < 4 && self.sliver_surrounded(me, nr) {
                            self.occupy_sliver(me, nr);
                        }
                    }
                }
                self.g.divs[di].p_done += km_dist(sx, sy, nx, ny);
                // a withdrawal takes nothing on its way
                if ret {
                    continue;
                }
                if self.g.divs[di].pf != 0 {
                    self.plan_bubble(di);
                } else if !self.g.divs[di].hold {
                    self.occ_trail(me, sx, sy, nx, ny, Some(di));
                }
                // a holder cut off on land the enemy took walks out to its own side without painting a strip of
                // 'reconquered' land behind the enemy's line (that strip was not held by anyone and flickered
                // between the two sides)
            }
            let d = &mut self.g.divs[di];
            if d.path.is_empty() && d.k != 0.0 {
                d.k = 0.0;
            }
            // home: the withdrawal is over
            if d.path.is_empty() {
                d.ret = None;
            }
            if d.x < 0.0 || d.x >= MW {
                let sh = if d.x < 0.0 { MW } else { -MW };
                d.x += sh;
                for q in d.path.iter_mut() {
                    q[0] += sh;
                }
            }
        }
        self.ao = ao0;
        self.pass_nat = None;
        mv
    }

    // all land cells in a small ring around the sliver's label point are held by `me`
    pub fn sliver_surrounded(&self, me: u16, r: u32) -> bool {
        let p = self.w.lp(r as usize);
        let c = self.cell_at(p[0], p[1]);
        let (ci, cj) = ((c % GW) as i64, (c / GW) as i64);
        let mut land = 0;
        for dj in -3i64..=3 {
            for di in -3i64..=3 {
                let j = cj + dj;
                if j < 0 || j >= GH as i64 {
                    continue;
                }
                let k = j as usize * GW + (ci + di).rem_euclid(GW as i64) as usize;
                if self.w.reg[k] == 0 || self.w.reg[k] as u32 == r + 1 {
                    continue;
                }
                land += 1;
                if self.ctrl_of(k) != me {
                    return false;
                }
            }
        }
        land > 0
    }
    // divisions are kept in ascending id order (new ones are pushed with growing ids, removal keeps the order,
    // loading sorts them), so a binary search finds one
    pub fn div_index(&self, id: u32) -> Option<usize> {
        self.g.divs.binary_search_by_key(&id, |d| d.id).ok()
    }
}

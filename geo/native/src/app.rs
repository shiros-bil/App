// Application: camera, input, selection, UI JSON, simulation stepping and frame rendering.
use glow::HasContext;
use crate::batch::{rgba, Atlas, Batch, Col};
use crate::colors::nat_color;
use crate::labels::Labels;
use crate::render::{Renderer, View, TW};
use crate::peace::PCOL;
use crate::sim::{fmt, fmt_n, Sim, SPEEDS};

// minimum sim time per frame (ms) at each game speed
const TICK_FLOOR: [f64; 5] = [0.0, 6.0, 10.0, 18.0, 30.0];
use crate::topo::{MH, MW};
use crate::world::{point_in_rings, World, GH, GW};
use crate::zones::ZoneTex;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Cam {
    pub x: f32,
    pub y: f32,
    pub k: f32,
}

#[derive(Clone, Copy)]
pub struct SelZ {
    pub r: u32,
    pub z: u16,
    pub g: u32,
}

pub struct App {
    pub w: Arc<World>,
    pub s: Sim,
    pub zt: ZoneTex,
    pub r: Option<Renderer>,
    pub at: Atlas,
    pub lbl: Labels,
    pub batch: Batch,
    pub cam: Cam,
    pub sw: f32,
    pub sh: f32,
    pub dpr: f32,
    pub started: bool,
    pub paused: bool,
    pub sel: i64,
    pub sel_z: Option<SelZ>,
    pub sel_w: Option<(bool, usize)>,
    pub sel_sea: i64,
    pub draw: Option<String>,
    pub drawp: Vec<[f32; 2]>,
    pub draw_dn: [f32; 2],
    // selected front (its ends get drag handles) and an end being dragged: (front id, end 0/1, line at drag start)
    pub sel_front: Option<u32>,
    pub hdrag: Option<(u32, usize, Vec<[f32; 2]>)>,
    pub own_seen: u64,
    pub z_flush_t: f64,
    pub cut_t: f64,
    pub fl_t: f64,
    pub pk_t: f64,
    pub lbl_t: f64,
    pub debug: bool,
    pub anim: Option<(Cam, Cam, f64, f64)>,
    pub last_ms: f64,
    pub ui_ver: u64,
    pub atlas_gen: u64,
    pub sel_cache: Option<(u64, u64, Vec<[f32; 4]>)>,
    pub pc_rect: [f32; 4],
    pub prof: Vec<(String, f64)>,
    pub pf_acc: std::collections::HashMap<&'static str, f64>,
    pub pf_frames: u32,
    pub pf_ticks: u32,
    // simulation time allowed per frame (ms): shrinks when frames run long, grows back when there is room,
    // so the picture keeps 60 fps and the game speed gives way for a moment instead
    pub tick_budget: f64,
    pub pf_t0: f64,
    pub clock: fn() -> f64,
    pub anx_seen: u64,
    // close-zoom OSM layer (roads, railways, settlements, generated houses)
    pub det: crate::detail::Detail,
    pub det_busy: bool,
    pub city_boxes: Vec<[f32; 4]>,
    // main menu is open: the turning globe is drawn instead of the map
    pub globe_on: bool,
    // globe turned by hand: extra rotation (rad), tilt, spin speed, last touch time, last frame time
    pub g_rot: f64,
    pub g_tilt: f32,
    pub g_vel: f64,
    pub g_touch: f64,
    pub g_last: f64,
    // downloaded extra content
    pub bld: crate::content_gl::BldState,
    // shaded relief, already in the map's projection: (width, height, bytes)
    pub relief: Option<(usize, usize, Vec<u8>)>,
    pub relief_up: bool,
    pub relief_ver: u32,
    // far-zoom map cache: zoom of the last frame (a change means the zoom is moving), largest texture side
    pub mc_last_kd: f32,
    pub mc_max: i32,
    pub mc_off: bool,
    // map mode (mapmode.rs): political, terrain, GDP, population, UN
    pub map_mode: u8,
    // proven reserves of every region (mapmode.rs), worked out on first use
    pub res: std::sync::OnceLock<Vec<[f64; crate::mapmode::NRES]>>,
    // named deposits and their regions (mapmode.rs)
    pub deps: std::sync::OnceLock<Vec<(usize, crate::mapmode::Deposit)>>,
    // post-process: FXAA, colour-blind mode (0 off, 1 protanopia, 2 deuteranopia, 3 tritanopia)
    pub post_fx: bool,
    pub post_cb: u8,
}

// strongest zoom: about 15 km across a phone screen (OSM roads are simplified to ~50 m)
pub const MAX_K: f32 = 3000.0;

fn now_ms() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

impl App {
    pub fn new(w: Arc<World>, fonts: Vec<Vec<u8>>) -> App {
        let mut s = Sim::new(w.clone());
        s.seed((now_ms() as u64).wrapping_mul(6364136223846793005));
        let mut at = Atlas::new(fonts);
        at.put_flags(w.flags.0, w.flags.1, &w.flags.2);
        App {
            w,
            s,
            zt: ZoneTex::default(),
            r: None,
            at,
            lbl: Labels::new(),
            batch: Batch::new(),
            cam: Cam { x: 0.0, y: 0.0, k: 1.0 },
            det: crate::detail::Detail::empty(),
            det_busy: false,
            map_mode: 0,
            res: std::sync::OnceLock::new(),
            deps: std::sync::OnceLock::new(),
            city_boxes: Vec::new(),
            globe_on: false,
            g_rot: 0.0,
            g_tilt: 0.42,
            g_vel: 0.0,
            g_touch: -1e9,
            g_last: 0.0,
            bld: Default::default(),
            relief: None,
            relief_up: false,
            relief_ver: 0,
            mc_last_kd: 0.0,
            mc_max: 4096,
            mc_off: false,
            post_fx: false,
            post_cb: 0,
            sw: 1000.0,
            sh: 500.0,
            dpr: 2.0,
            started: false,
            paused: false,
            sel: -1,
            sel_z: None,
            sel_w: None,
            sel_sea: -1,
            draw: None,
            drawp: vec![],
            draw_dn: [0.0, 0.0],
            sel_front: None,
            hdrag: None,
            own_seen: 0,
            z_flush_t: 0.0,
            cut_t: 0.0,
            fl_t: 0.0,
            pk_t: 0.0,
            lbl_t: 0.0,
            debug: false,
            anim: None,
            last_ms: 0.0,
            ui_ver: 1,
            atlas_gen: u64::MAX,
            sel_cache: None,
            pc_rect: [0.0, 0.0, 0.0, 0.0],
            prof: vec![],
            pf_acc: Default::default(),
            tick_budget: 8.0,
            pf_frames: 0,
            pf_ticks: 0,
            pf_t0: 0.0,
            clock: now_ms,
            anx_seen: u64::MAX,
        }
    }
    // ---------------- camera ----------------
    pub fn s0(&self) -> f32 {
        self.sh / MH
    }
    pub fn kk(&self) -> f32 {
        self.s0() * self.cam.k
    }
    pub fn constrain(&self, mut c: Cam) -> Cam {
        c.k = c.k.clamp(1.0, self.max_k());
        let ww = MW * self.s0() * c.k;
        let hh = self.sh * c.k;
        let mut x = c.x % ww;
        if x > 0.0 {
            x -= ww;
        }
        c.x = x;
        c.y = c.y.max(self.sh - hh).min(0.0);
        c
    }
    pub fn resize(&mut self, w: f32, h: f32, dpr: f32) {
        self.sw = w.max(1.0);
        self.sh = h.max(1.0);
        self.dpr = dpr.max(0.5);
        self.cam = self.constrain(self.cam);
    }
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.anim = None;
        if let Some(pc) = self.s.pc.as_mut() {
            pc.cam[0] += dx;
            pc.cam[1] += dy;
            return;
        }
        self.cam.x += dx;
        self.cam.y += dy;
        self.cam = self.constrain(self.cam);
    }
    pub fn zoom(&mut self, f: f32, fx: f32, fy: f32) {
        self.anim = None;
        if let Some(pc) = self.s.pc.as_mut() {
            let nk = (pc.cam[2] * f).clamp(0.2, 2000.0);
            let f2 = nk / pc.cam[2];
            pc.cam[0] = fx - (fx - pc.cam[0]) * f2;
            pc.cam[1] = fy - (fy - pc.cam[1]) * f2;
            pc.cam[2] = nk;
            return;
        }
        let nk = (self.cam.k * f).clamp(1.0, self.max_k());
        let f2 = nk / self.cam.k;
        self.cam.x = fx - (fx - self.cam.x) * f2;
        self.cam.y = fy - (fy - self.cam.y) * f2;
        self.cam.k = nk;
        self.cam = self.constrain(self.cam);
    }
    // autotest helper: a free screen point (no water/division under it, outside the side panel) that is
    // controlled by nation `n` (mode 0) or is land of `n` occupied by the player (mode 1). "x,y" or "".
    pub fn scr_point(&self, n: u16, mode: i64) -> String {
        let st = 14.0 * self.dpr;
        let (x0, x1) = (40.0 * self.dpr, self.sw - 380.0 * self.dpr);
        let (y0, y1) = (80.0 * self.dpr, self.sh - 90.0 * self.dpr);
        let (nx, ny) = (((x1 - x0) / st).max(1.0) as usize, ((y1 - y0) / st).max(1.0) as usize);
        let me = self.s.g.player;
        let mut ok = vec![false; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (x0 + i as f32 * st, y0 + j as f32 * st);
                if self.hit(x, y) < 0 || self.hit_water(x, y).is_some() || self.hit_div(x, y).is_some() {
                    continue;
                }
                let [mx, my] = self.to_map(x, y);
                let ci = self.s.cell_at(mx, my);
                let rg = self.w.reg[ci];
                if rg == 0 {
                    continue;
                }
                let c = self.s.ctrl_of(ci);
                ok[j * nx + i] = if mode == 0 { c == n } else { c == me && self.w.regions[rg as usize - 1].nat == n };
            }
        }
        let mut best = (0, 0usize);
        for j in 0..ny {
            for i in 0..nx {
                if !ok[j * nx + i] {
                    continue;
                }
                let mut sc = 0;
                for dj in -3i64..=3 {
                    for di in -3i64..=3 {
                        let (a, b) = (i as i64 + di, j as i64 + dj);
                        if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny && ok[b as usize * nx + a as usize] {
                            sc += 1;
                        }
                    }
                }
                if sc > best.0 {
                    best = (sc, j * nx + i);
                }
            }
        }
        if best.0 == 0 {
            return String::new();
        }
        let (i, j) = (best.1 % nx, best.1 / nx);
        format!("{},{}", x0 + i as f32 * st, y0 + j as f32 * st)
    }
    pub fn to_map(&self, x: f32, y: f32) -> [f32; 2] {
        let k = self.kk();
        let mx = ((x - self.cam.x) / k).rem_euclid(MW);
        [mx, (y - self.cam.y) / k]
    }
    pub fn zoom_to_box(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let s = self.s0();
        let (w, h) = (x1 - x0, y1 - y0);
        let k = (0.6 / (w * s / self.sw).max(h * s / self.sh)).clamp(1.0, 60.0);
        let (cx, cy) = ((x0 + x1) / 2.0 * s, (y0 + y1) / 2.0 * s);
        let to = self.constrain(Cam { x: self.sw / 2.0 - cx * k, y: self.sh / 2.0 - cy * k, k });
        // keep x continuous for the animation
        let mut from = self.cam;
        from.x = self.cam.x;
        self.anim = Some((from, to, self.last_ms, 700.0));
    }
    pub fn zoom_to_nat(&mut self, n: u16) {
        let rs: Vec<u32> = if self.started { self.s.terr(n).clone() } else { (0..self.w.nreg() as u32).filter(|&r| self.w.regions[r as usize].nat == n).collect() };
        if rs.is_empty() {
            return;
        }
        let mut big = rs[0];
        for &r in &rs {
            if self.w.area(r as usize) > self.w.area(big as usize) {
                big = r;
            }
        }
        let c = self.w.lp(big as usize);
        let (mut x0, mut y0, mut x1, mut y1) = (1e9f32, 1e9f32, -1e9f32, -1e9f32);
        for &r in &rs {
            if (self.w.lp(r as usize)[0] - c[0]).abs() > 300.0 {
                continue;
            }
            let b = self.w.bb(r as usize);
            x0 = x0.min(b[0]);
            y0 = y0.min(b[1]);
            x1 = x1.max(b[2]);
            y1 = y1.max(b[3]);
        }
        self.zoom_to_box(x0, y0, x1, y1);
    }
    pub fn zoom_to_reg(&mut self, r: usize) {
        let b = self.w.bb(r);
        self.zoom_to_box(b[0], b[1], b[2], b[3]);
    }
    fn lod_for(&self, k: f32) -> usize {
        if k > 9.0 {
            2
        } else if k > 2.2 {
            1
        } else {
            0
        }
    }
    // region rings (mid LOD) for hit testing
    fn region_rings(&self, r: usize, li: usize) -> Vec<Vec<[f32; 2]>> {
        let l = &self.w.lods[li];
        let mut out = Vec::new();
        for poly in &l.shapes[r] {
            for ring in poly {
                let mut pts = Vec::new();
                for (n, &ai) in ring.iter().enumerate() {
                    let rev = ai < 0;
                    let a = crate::topo::arc_index(ai);
                    let f = &l.arcs[a];
                    let m = f.len();
                    for k in 0..m {
                        if k == 0 && n > 0 {
                            continue;
                        }
                        pts.push(f[if rev { m - 1 - k } else { k }]);
                    }
                }
                out.push(pts);
            }
        }
        out
    }
    pub fn hit(&self, x: f32, y: f32) -> i64 {
        let [mx, my] = self.to_map(x, y);
        let li = self.lod_for(self.cam.k).max(1);
        let m = self.w.meta();
        let mut b = -1i64;
        let mut ba = f32::MAX;
        for r in 0..self.w.nreg() {
            let bb = m.bb[r];
            if mx < bb[0] || mx > bb[2] || my < bb[1] || my > bb[3] {
                continue;
            }
            if m.area[r] < ba && point_in_rings(&self.region_rings(r, li), mx, my) {
                ba = m.area[r];
                b = r as i64;
            }
        }
        b
    }
    fn hit_water(&self, x: f32, y: f32) -> Option<(bool, usize)> {
        let [mx, my] = self.to_map(x, y);
        let mr = crate::render::w_rank(self.cam.k);
        let k = self.kk();
        let mut best = None;
        let mut ba = f32::MAX;
        for (i, l) in self.w.lakes.iter().enumerate() {
            if l.rank > mr {
                continue;
            }
            let b = l.bb;
            if mx < b[0] || mx > b[2] || my < b[1] || my > b[3] {
                continue;
            }
            if point_in_rings(&l.rings, mx, my) {
                let a = (b[2] - b[0]) * (b[3] - b[1]);
                if a < ba {
                    ba = a;
                    best = Some((true, i));
                }
            }
        }
        if best.is_some() {
            return best;
        }
        let tol = 10.0 * self.dpr / k;
        let mut bd = tol * tol;
        for (i, v) in self.w.rivers.iter().enumerate() {
            if v.rank > mr {
                continue;
            }
            let b = v.bb;
            if mx < b[0] - tol || mx > b[2] + tol || my < b[1] - tol || my > b[3] + tol {
                continue;
            }
            for l in &v.lines {
                for j in 1..l.len() {
                    let (ax, ay, bx, by) = (l[j - 1][0], l[j - 1][1], l[j][0], l[j][1]);
                    let (dx, dy) = (bx - ax, by - ay);
                    let l2 = dx * dx + dy * dy;
                    let u = if l2 > 0.0 { (((mx - ax) * dx + (my - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                    let (ex, ey) = (ax + u * dx - mx, ay + u * dy - my);
                    let d = ex * ex + ey * ey;
                    if d < bd {
                        bd = d;
                        best = Some((false, i));
                    }
                }
            }
        }
        best
    }
    fn hit_sea(&self, x: f32, y: f32) -> i64 {
        let [mx, my] = self.to_map(x, y);
        let mut b = -1i64;
        let mut ba = f32::MAX;
        for (i, s) in self.w.seas.iter().enumerate() {
            if mx < s.bb[0] || mx > s.bb[2] || my < s.bb[1] || my > s.bb[3] {
                continue;
            }
            if s.area < ba && point_in_rings(&s.rings, mx, my) {
                ba = s.area;
                b = i as i64;
            }
        }
        if b < 0 {
            let mut bd = f32::MAX;
            for (i, s) in self.w.seas.iter().enumerate() {
                if !s.ocean {
                    continue;
                }
                let d = (s.c[0] - mx).powi(2) + (s.c[1] - my).powi(2);
                if d < bd {
                    bd = d;
                    b = i as i64;
                }
            }
        }
        b
    }
    fn hit_div(&self, cx: f32, cy: f32) -> Option<u32> {
        if !self.started || self.cam.k < 1.8 {
            return None;
        }
        let k = self.kk();
        let ww = MW * k;
        let mut b = None;
        let mut bd = 14.0 * self.dpr;
        let p = self.s.g.player;
        for d in &self.s.g.divs {
            if d.o != p {
                continue;
            }
            let mut c = -1;
            while (c as f32) <= (self.sw / ww).ceil() + 1.0 {
                let x = d.x * k + self.cam.x + c as f32 * ww;
                let y = d.y * k + self.cam.y;
                let dd = (cx - x).hypot(cy - y);
                if dd < bd {
                    bd = dd;
                    b = Some(d.id);
                }
                c += 1;
            }
        }
        b
    }

    pub fn close_panel(&mut self) {
        self.sel_w = None;
        self.sel_z = None;
        self.sel = -1;
        self.sel_sea = -1;
        self.ui_ver += 1;
    }

    // screen position of a map point, the wrap copy nearest to (x, y)
    fn scr_near(&self, q: [f32; 2], x: f32) -> [f32; 2] {
        let k = self.kk();
        let ww = MW * k;
        let mut sx = q[0] * k + self.cam.x;
        while sx - x > ww / 2.0 {
            sx -= ww;
        }
        while sx - x < -ww / 2.0 {
            sx += ww;
        }
        [sx, q[1] * k + self.cam.y]
    }
    fn front_idx(&self, id: u32) -> Option<usize> {
        self.s.g.fronts.iter().position(|f| f.id == id)
    }
    // front whose line passes within a finger's reach of a screen point
    fn hit_front(&self, x: f32, y: f32) -> Option<u32> {
        let mut best: Option<(u32, f32)> = None;
        let lim = 14.0 * self.dpr;
        for f in &self.s.g.fronts {
            if f.o != self.s.g.player {
                continue;
            }
            let l = &f.line;
            for i in 1..l.len() {
                let (a, b) = (self.scr_near(l[i - 1], x), self.scr_near(l[i], x));
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = (dx * dx + dy * dy).max(1e-6);
                if l2 > (200.0 * self.dpr).powi(2) {
                    continue; // a jump between separate pieces
                }
                let u = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let d = (a[0] + u * dx - x).hypot(a[1] + u * dy - y);
                if d < lim && best.map(|b| d < b.1).unwrap_or(true) {
                    best = Some((f.id, d));
                }
            }
        }
        best.map(|b| b.0)
    }
    // tap on the map: returns JSON action for the UI layer
    pub fn tap(&mut self, x: f32, y: f32) -> String {
        if self.s.pc.is_some() {
            return "{}".into();
        }
        self.ui_ver += 1;
        let r = self.hit(x, y);
        if self.started {
            if let Some(id) = self.hit_div(x, y) {
                self.s.sel_div = if self.s.sel_div == Some(id) { None } else { Some(id) };
                self.s.sels = if self.s.sel_div.is_some() { vec![id] } else { vec![] };
                // a division of a front also selects that front (its ends become draggable)
                self.sel_front = if self.s.sel_div.is_some() { self.s.g.fronts.iter().find(|f| f.divs.contains(&id)).map(|f| f.id) } else { None };
                if self.s.sel_div.is_some() {
                    if let Some(i) = self.s.div_index(id) {
                        let d = &self.s.g.divs[i];
                        let enc = if d.enc {
                            let left = crate::ai::SUPPLY_GRACE - d.enc_h;
                            if left > 0.0 { format!(" · В КОТЛЕ: снабжение ещё {} ч", left.ceil()) } else { " · В КОТЛЕ: без снабжения".to_string() }
                        } else {
                            String::new()
                        };
                        // the ground it stands on
                        let enc = format!("{} · {}", enc, crate::terrain::NAMES[self.w.ter(self.s.cell_at(d.x, d.y)) as usize]);
                        let msg = if !d.path.is_empty() {
                            let pr = (100.0 * d.p_done / d.p_tot.max(1.0)).round();
                            format!("{} дивизия · {} · орг. {}%{} · {}% · прибытие через {}", d.n, fmt_n(d.str_ as f64), (d.org * 100.0).round(), enc, pr, fmt_eta(self.s.div_eta(d)))
                        } else if d.enc {
                            format!("{} дивизия · {} · орг. {}%{} · нажмите куда прорываться", d.n, fmt_n(d.str_ as f64), (d.org * 100.0).round(), enc)
                        } else {
                            format!("{} дивизия · {} · орг. {}%{} · нажмите куда идти", d.n, fmt_n(d.str_ as f64), (d.org * 100.0).round(), enc)
                        };
                        self.s.toast(msg);
                    }
                }
                self.close_panel();
                return "{}".into();
            }
            // tap on a front line selects the front (tap it again, or elsewhere, to let go)
            if self.s.sels.is_empty() && self.s.sel_div.is_none() {
                if let Some(fid) = self.hit_front(x, y) {
                    self.sel_front = if self.sel_front == Some(fid) { None } else { Some(fid) };
                    self.close_panel();
                    return "{}".into();
                }
            }
            if self.sel_front.take().is_some() && self.s.sels.is_empty() && self.s.sel_div.is_none() {
                return "{}".into();
            }
            if self.s.sels.len() > 1 && r >= 0 {
                let [mx, my] = self.to_map(x, y);
                let ds = self.s.sel_divs();
                for di in ds {
                    let mut xx = mx;
                    let dx = self.s.g.divs[di].x;
                    while xx - dx > MW / 2.0 {
                        xx -= MW;
                    }
                    while xx - dx < -MW / 2.0 {
                        xx += MW;
                    }
                    let (a, b) = (self.s.rand() as f32, self.s.rand() as f32);
                    self.s.order_div(di, xx + (a - 0.5) * 0.8, my + (b - 0.5) * 0.5, r as u32, false);
                }
                return "{}".into();
            }
            if let Some(id) = self.s.sel_div {
                if r >= 0 {
                    if let Some(di) = self.s.div_index(id) {
                        let [mx, my] = self.to_map(x, y);
                        let mut xx = mx;
                        let dx = self.s.g.divs[di].x;
                        while xx - dx > MW / 2.0 {
                            xx -= MW;
                        }
                        while xx - dx < -MW / 2.0 {
                            xx += MW;
                        }
                        self.s.order_div(di, xx, my, r as u32, false);
                        return "{}".into();
                    }
                }
            }
            if self.s.sel_div.is_some() || !self.s.sels.is_empty() {
                self.s.sel_div = None;
                self.s.sels.clear();
            }
            if let Some(wt) = self.hit_water(x, y) {
                self.sel_w = Some(wt);
                self.sel_sea = -1;
                self.sel = -1;
                self.sel_z = None;
                return "{}".into();
            }
        }
        self.sel_w = None;
        if r < 0 {
            let si = self.hit_sea(x, y);
            if si >= 0 && self.started {
                self.sel_sea = si;
                self.sel = -1;
                self.sel_z = None;
                return "{}".into();
            }
            self.close_panel();
            return "{}".into();
        }
        self.sel_sea = -1;
        self.sel_z = None;
        let mut r = r;
        if self.started {
            let [mx, my] = self.to_map(x, y);
            let ci = self.s.cell_at(mx, my);
            let rg = self.w.reg[ci];
            let rr = if rg != 0 { rg as i64 - 1 } else { r };
            if self.s.region_zoned(rr as u32) || self.s.g.rg.contains_key(&(rr as u32)) {
                r = rr;
                let z = self.s.ctl[ci];
                let zz = if z != 0 && self.s.g.zones[z as usize - 1].r == r as u32 { z } else { 0 };
                self.sel_z = Some(SelZ { r: r as u32, z: zz, g: 0 });
            }
        }
        self.sel = r;
        if !self.started {
            let n = self.w.regions[r as usize].nat;
            return json!({"pick": n}).to_string();
        }
        self.resolve_group();
        "{}".into()
    }
    fn resolve_group(&mut self) {
        let i = self.sel;
        if i < 0 {
            return;
        }
        let i = i as u32;
        let mut g = 0;
        if let Some(sz) = self.sel_z {
            if sz.r == i && sz.z != 0 {
                g = self.s.g.zones[sz.z as usize - 1].g;
            }
        }
        if g == 0 {
            if let Some(&gg) = self.s.g.rg.get(&i) {
                if self.s.g.owner[i as usize] == self.s.g.player {
                    g = gg;
                }
            }
        }
        if g != 0 {
            let z = self.sel_z.filter(|s| s.r == i).map(|s| s.z).unwrap_or(0);
            self.sel_z = Some(SelZ { r: i, z, g });
            return;
        }
        if let Some(sz) = self.sel_z {
            if sz.r != i {
                self.sel_z = Some(SelZ { r: i, z: 0, g: 0 });
            }
            if !self.s.region_zoned(i) {
                self.sel_z = None;
            }
        }
    }

    // ---------------- UI JSON ----------------
    fn flag(&self, n: u16) -> String {
        self.w.nations[n as usize].f.clone()
    }
    fn btn(label: &str, sub: &str, cls: &str, en: bool, cmd: &str, a: i64, b: i64, icon: &str) -> Value {
        json!({"label":label,"sub":sub,"cls":cls,"en":en,"cmd":cmd,"a":a,"b":b,"icon":icon})
    }
    fn own_buttons(&self, i: u32, z: u16, divcmd: &str) -> Vec<Value> {
        let s = &self.s;
        let m = &s.g.nat[s.g.player as usize];
        vec![
            App::btn("Мобилизация", &format!("${}", fmt(s.rec_cost())), "p", m.money >= s.rec_cost(), "act", 0, 0, "users"),
            App::btn("В регион", &format!("${}", fmt(s.inv_cost(i as usize))), "", m.money >= s.inv_cost(i as usize), "inv", i as i64, 0, "factory"),
            App::btn("Пехотная дивизия", &format!("${} · 10 тыс", fmt(s.div_cost())), "", m.money >= s.div_cost() && m.army >= 12000.0, divcmd, i as i64, z as i64, "shield"),
            App::btn("Наука", &format!("${}", fmt(s.tech_cost())), "", m.money >= s.tech_cost(), "tech", 0, 0, "flask-conical"),
            App::btn("Тест: +10 дивизий", "", "", true, "test", i as i64, z as i64, "plus"),
        ]
    }
    pub fn panel_json(&self) -> Value {
        let mut v = self.panel_json_base();
        // resources mode: the region's proven reserves under its usual rows
        if self.mode_now() == crate::mapmode::RESOURCES && self.sel >= 0 && self.sel_w.is_none() && self.sel_sea < 0 {
            if let Some(o) = v.as_object_mut() {
                if o.get("type").and_then(|t| t.as_str()) == Some("region") {
                    // only the resources: no population, GDP rows or action buttons in this mode
                    o.retain(|k, _| matches!(k.as_str(), "type" | "title" | "flag" | "tag"));
                    o.insert("res".into(), self.reserves_json(self.sel as usize));
                    o.insert("resreg".into(), json!(self.w.regions[self.sel as usize].name));
                }
            }
        }
        v
    }
    fn panel_json_base(&self) -> Value {
        if let Some((lake, i)) = self.sel_w {
            let (n, t, img) = if lake {
                let l = &self.w.lakes[i];
                (l.name.clone(), l.kind.clone(), "lake")
            } else {
                let v = &self.w.rivers[i];
                (v.name.clone(), v.kind.clone(), if v.canal { "strait" } else { "riverv" })
            };
            return json!({"type":"sea","title":n,"tag":t,"img":img});
        }
        if self.sel_sea >= 0 {
            let s = &self.w.seas[self.sel_sea as usize];
            let img = match s.kind.as_str() {
                "Океан" => "ocean",
                "Море" => "sea",
                "Залив" => "bay",
                "Пролив" => "strait",
                "Лагуна" => "lagoon",
                "Фьорд" => "fjord",
                "Риф" => "reef",
                "Эстуарий" => "river",
                _ => "generic",
            };
            return json!({"type":"sea","title":s.name,"tag":s.kind,"img":img});
        }
        if self.sel < 0 || !self.started {
            return Value::Null;
        }
        let i = self.sel as u32;
        let s = &self.s;
        let me = s.g.player;
        let iu = i as usize;
        if let Some(sz) = self.sel_z {
            if sz.g != 0 {
                // group panel
                let (mut p, mut gd, mut n, mut o) = (0f64, 0f64, String::new(), me);
                for z in &s.g.zones {
                    if z.g == sz.g && z.c > 0 && self.w.rc[z.r as usize] > 0 {
                        let sh = (z.c as f64 / self.w.rc[z.r as usize] as f64).min(1.0);
                        p += s.g.pop[z.r as usize] * sh;
                        gd += s.g.gdp[z.r as usize] * sh;
                        n = z.n.clone();
                        o = z.o;
                    }
                }
                for (&r, &g) in &s.g.rg {
                    if g == sz.g && s.g.owner[r as usize] == me {
                        p += s.g.pop[r as usize];
                        gd += s.g.gdp[r as usize];
                        if n.is_empty() {
                            n = s.rn[r as usize].clone();
                        }
                    }
                }
                let mut bt = if o == me { self.own_buttons(i, sz.z, "divz") } else { vec![] };
                bt.push(App::btn("Регион", "", "", true, "zoomreg", i as i64, 0, "zoom-in"));
                bt.push(App::btn("Страна", "", "", true, "zoomnat", o as i64, 0, "map"));
                return json!({"type":"region","title":s.nm(o),"flag":self.flag(o),"tag":n,
                  "rows":[["Население региона",fmt_n(p)],["ВВП региона",format!("${}",fmt(gd))],["ВВП державы",format!("${}",fmt(s.income(o)))],["Население державы",fmt_n(s.pop_of(o))]],
                  "buttons":bt});
            }
            if s.region_zoned(i) {
                let z = sz.z;
                let zz = if z != 0 { Some(&s.g.zones[z as usize - 1]) } else { None };
                let own = s.g.owner[iu];
                let ctl = zz.map(|z| z.o).unwrap_or(own);
                let rc = self.w.rc[iu];
                let cells = match zz {
                    Some(z) => z.c,
                    None => rc.saturating_sub(s.zone_sum(i)),
                };
                let sh = if rc > 0 { cells as f64 / rc as f64 } else { 0.0 };
                let tag = match zz {
                    Some(z) if z.k == 'o' => format!("Оккупационная зона: {} в «{}»", s.nm(z.o), s.rn[iu]),
                    Some(z) if z.k == 'b' => format!("Буферная зона: демилитаризована, проход войск запрещён («{}»)", s.rn[iu]),
                    Some(z) => format!("{} · {}", z.n, s.nm(z.o)),
                    None => format!("Под контролем: {} · {}", s.nm(own), s.rn[iu]),
                };
                let mut bt = if ctl == me { self.own_buttons(i, z, "divz") } else { vec![] };
                let foe = if own != me { Some(own) } else if ctl != me { Some(ctl) } else { None };
                if let Some(f) = foe {
                    if s.g.war.contains(&f) {
                        bt.push(App::btn("Мирная конференция", "", "", true, "peace", f as i64, 0, "bird"));
                    }
                }
                bt.push(App::btn("Регион", "", "", true, "zoomreg", i as i64, 0, "zoom-in"));
                bt.push(App::btn("Страна", "", "", true, "zoomnat", own as i64, 0, "map"));
                return json!({"type":"region","title":s.nm(ctl),"flag":self.flag(ctl),"tag":tag,
                  "rows":[["Доля региона",format!("{:.1}%",sh*100.0)],["Население зоны",fmt_n(s.g.pop[iu]*sh)],["ВВП зоны",format!("${}",fmt(s.g.gdp[iu]*sh))],["Регион",s.rn[iu].clone()],["Законный владелец",s.nm(own)]],
                  "buttons":bt});
            }
        }
        let o = s.g.owner[iu];
        let n = &s.g.nat[o as usize];
        let orig = self.w.regions[iu].nat;
        let mut rows = vec![
            json!(["ВВП региона", format!("${}", fmt(s.g.gdp[iu]))]),
            json!(["Население региона", fmt_n(s.g.pop[iu])]),
            json!(["ВВП державы", format!("${}", fmt(s.income(o)))]),
            json!(["Население державы", fmt_n(s.pop_of(o))]),
            json!(["Армия", fmt_n(n.army)]),
            json!(["Технологии", format!("ур. {:.1}", n.tech)]),
            json!(["Регионов", s.terr(o).len().to_string()]),
        ];
        if o != me {
            rows.push(json!(["Отношения", s.rel_str(o)]));
        }
        let mut bt = Vec::new();
        if o == me {
            bt = self.own_buttons(i, 0, "div");
        } else {
            let war = s.g.war.contains(&o);
            let ally = s.g.allies.contains(&o);
            let m = &s.g.nat[me as usize];
            if s.is_pup_of(o, me) {
                // our puppet: no war, sanctions or coups; it can be annexed or released
                let c = s.pup_annex_cost(o);
                rows.push(json!(["Статус", "Марионетка"]));
                rows.push(json!(["Сюзерен", s.nm(me)]));
                rows.push(json!(["Дань в месяц", format!("${}", fmt(s.gross_daily(o) * 30.0 * crate::sim::PUP_TRIBUTE))]));
                bt.push(App::btn("Аннексировать", &format!("${}", fmt(c)), "r", m.money >= c, "pupannex", o as i64, 0, "crown"));
                bt.push(App::btn("Освободить", "", "", true, "pupfree", o as i64, 0, "handshake"));
                bt.push(App::btn("Страна", "", "", true, "zoomnat", o as i64, 0, "map"));
                return json!({"type":"region","title":s.nm(o),"flag":self.flag(o),"tag":format!("{} · марионетка", s.rn[iu]),"rows":rows,"buttons":bt});
            }
            if let Some(&ov) = s.g.pup.get(&o) {
                rows.push(json!(["Сюзерен", s.nm(ov)]));
            }
            rows.push(json!(["Статус", s.kind_name(o)]));
            rows.push(json!(["Репутация", format!("{} ({:.0})", s.rep_name(o), s.rep(o))]));
            if war {
                bt.push(App::btn("Мирная конференция", "", "", true, "peace", o as i64, 0, "bird"));
            } else {
                bt.push(App::btn("Объявить войну", "", "r", !ally, "war", o as i64, 0, "swords"));
                bt.push(App::btn("Союз", "", "g", !ally, "ally", o as i64, 0, "handshake"));
            }
            bt.push(App::btn("Торговля", "", "", !war, "trade", o as i64, 0, "package"));
            bt.push(App::btn("Санкции", "", "", true, "sanc", o as i64, 0, "ban"));
            bt.push(App::btn("Переворот", &format!("${}", fmt(s.spy_cost())), "", m.money >= s.spy_cost(), "spy", o as i64, 0, "venetian-mask"));
        }
        bt.push(App::btn("Регион", "", "", true, "zoomreg", i as i64, 0, "zoom-in"));
        bt.push(App::btn("Страна", "", "", true, "zoomnat", o as i64, 0, "map"));
        let mut v = json!({"type":"region","title":s.nm(o),"flag":self.flag(o),"tag":s.rn[iu],"rows":rows,"buttons":bt});
        if o != orig {
            v["hist"] = json!({"flag": self.flag(orig), "name": s.nm(orig)});
        }
        v
    }
    pub fn hud_json(&self) -> Value {
        if !self.started {
            return Value::Null;
        }
        let s = &self.s;
        let p = s.g.player;
        let n = &s.g.nat[p as usize];
        json!({"name":s.nm(p),"flag":self.flag(p),"money":format!("${}",fmt(n.money)),"inc":format!(" +{}/мес",fmt(s.daily_inc(p)*30.0)),
          "army":fmt_n(n.army),"pop":fmt_n(s.pop_of(p)),"date":s.date_str(),"clock":self.clock_str(),"speed":s.speed,"war":s.coalitions().len(),
          "vp":self.view_frac()})
    }
    // the part of the world on screen, as fractions of the map: [x0, y0, x1, y1] (x0 may be negative or x1
    // above 1 where the view crosses the date line; the minimap wraps it)
    pub fn view_frac(&self) -> [f32; 4] {
        let kk = self.kk();
        let (w, h) = (MW * kk, MH * kk);
        let x0 = -self.cam.x / w;
        let y0 = -self.cam.y / h;
        [x0, y0, x0 + self.sw / w, y0 + self.sh / h]
    }
    // centre the camera on a point of the map given as fractions (from a tap on the minimap)
    pub fn center_frac(&mut self, fx: f32, fy: f32) {
        self.anim = None;
        let kk = self.kk();
        self.cam.x = self.sw / 2.0 - fx * MW * kk;
        self.cam.y = self.sh / 2.0 - fy * MH * kk;
        self.cam = self.constrain(self.cam);
    }
    // the player's conflicts for the conflict window: a title, the two sides (attackers red, defenders blue)
    // as tables of members (participation, divisions, army) with each member's progress toward capitulation,
    // and the balance of the conflict
    pub fn wars_json(&self) -> String {
        let s = &self.s;
        let me = s.g.player;
        let adj = |n: u16| crate::peace::ADJ.iter().find(|a| a.0 == self.w.nations[n as usize].iso).map(|a| a.1);
        let mut v: Vec<Value> = Vec::new();
        // one conflict per coalition: the enemy leader with every nation fighting on its side, and the player
        // with the military allies that fight the same enemy
        for (x, foes) in s.coalitions() {
            let mine = s.coalition_share(&foes);
            let agg_me = foes.iter().any(|f| s.g.war_me.contains(f));
            let red_share = if agg_me { mine } else { 1.0 - mine };
            let cap = |occ: f64| ((occ / (1.0 - crate::sim::CAPIT_SHARE)) * 100.0).clamp(0.0, 100.0);
            let tot_pot = |l: &[u16]| l.iter().map(|&m| s.war_pot(m).max(1.0)).sum::<f64>().max(1.0);
            let member = |n: u16, part: f64| {
                let occ = if n == me { s.lost_share(x) } else if s.g.capit.contains(&n) { 1.0 } else { 1.0 - s.held_share(n) };
                json!({"name":s.nm(n),"flag":self.flag(n),"part":format!("{:.0}%", part * 100.0),
                  "divs": s.g.divs.iter().filter(|d| d.o == n).count().to_string(),
                  "army":fmt_n(s.g.nat[n as usize].army),"cap":cap(occ),"capit": n != me && s.g.capit.contains(&n)})
            };
            let mut ours: Vec<u16> = vec![me];
            for o in s.nations() {
                if o != me && !foes.contains(&o) && (s.same_union(o, me, crate::unions::MIL) || s.is_pup_of(o, me)) && foes.iter().any(|&f| s.at_war(o, f)) {
                    ours.push(o);
                }
            }
            let (tf, to) = (tot_pot(&foes), tot_pot(&ours));
            let foe_m: Vec<Value> = foes.iter().map(|&n| member(n, s.war_pot(n).max(1.0) / tf)).collect();
            let our_m: Vec<Value> = ours.iter().map(|&n| member(n, s.war_pot(n).max(1.0) / to)).collect();
            let army = |l: &[u16]| fmt_n(l.iter().map(|&n| s.g.nat[n as usize].army).sum::<f64>());
            let foe_side = json!({"leader":if foes.len() > 1 { s.coalition_name(&foes) } else { s.nm(x).to_string() },"flag":self.flag(x),"army":army(&foes),"members":foe_m});
            let our_side = json!({"leader":if ours.len() > 1 { format!("{} и союзники", s.nm(me)) } else { s.nm(me).to_string() },"flag":self.flag(me),"army":army(&ours),"members":our_m});
            let (ra, ba) = if agg_me { (me, x) } else { (x, me) };
            let title = if foes.len() > 1 {
                format!("Война с коалицией: {}", s.coalition_name(&foes))
            } else {
                match (adj(ra), adj(ba)) {
                    (Some(a), Some(b)) => format!("{}о-{}ий конфликт", a, b.to_lowercase()),
                    _ => format!("{} — {}", s.nm(ra), s.nm(ba)),
                }
            };
            let since = foes.iter().filter_map(|f| s.g.war_t.get(f)).min().map(|&d| format!("с {} · {} дн.", s.day_str(d), s.g.day - d)).unwrap_or_default();
            let (red, blue) = if agg_me { (our_side, foe_side) } else { (foe_side, our_side) };
            v.push(json!({"x":x,"title":title,"since":since,"red":red,"blue":blue,"red_share":red_share,"me_red":agg_me,"members":foes.len()}));
        }
        json!({"wars":v}).to_string()
    }
    // income breakdown for the player: own economy, army upkeep, payments to / from others
    pub fn inc_json(&self) -> String {
        let s = &self.s;
        let p = s.g.player;
        let n = &s.g.nat[p as usize];
        let mut rows: Vec<Value> = Vec::new();
        if let Some(b) = s.bud(p) {
            // the state budget a month: taxes in, every spending line and the interest out
            let m = |v: f64| v / 12.0;
            rows.push(json!(["Налоги и сборы", format!("+${}", fmt(m(s.revenue(b, p)))), 1]));
            for k in 0..crate::econ::NSPEND {
                rows.push(json!([crate::econ::LINES[k].name, format!("−${}", fmt(m(s.budget_line_cost(b, p, k)))), -1]));
            }
            rows.push(json!(["Проценты по госдолгу", format!("−${}", fmt(m(s.interest_total(b, p)))), -1]));
        } else {
            let gross = s.gross_daily(p) * 30.0;
            let upkeep = n.army * 0.000015 * 30.0;
            let nd = s.div_count(p);
            rows.push(json!(["Экономика", format!("+${}", fmt(gross)), 1]));
            rows.push(json!(["Содержание армии", format!("−${}", fmt(upkeep)), -1]));
            if nd > 0 {
                rows.push(json!([format!("Дивизии: {} × ${}", nd, fmt(crate::sim::DIV_UPKEEP)), format!("−${}", fmt(s.div_upkeep(p))), -1]));
            }
        }
        for (l, v) in s.transfers(p) {
            rows.push(json!([l, if v >= 0.0 { format!("+${}", fmt(v)) } else { format!("−${}", fmt(-v)) }, if v >= 0.0 { 1 } else { -1 }]));
        }
        let tot = s.daily_inc(p) * 30.0;
        json!({"rows":rows,"total":if tot >= 0.0 { format!("+${}/мес", fmt(tot)) } else { format!("−${}/мес", fmt(-tot)) },"neg":tot < 0.0}).to_string()
    }
    // the player's state screen (a tap on the big flag): economy, research, internal politics, diplomacy, war.
    // Each tab: "rows" [label, value], "lists" [{title, items: [[flag, name, note]]}], optional "note"
    pub fn state_json(&self) -> String {
        let s = &self.s;
        let p = s.g.player;
        let n = &s.g.nat[p as usize];
        let pop = s.pop_of(p);
        let regs = s.terr(p).len();
        let item = |o: u16, note: String| json!([self.flag(o), s.nm(o), note]);
        // economy: the macro picture, taxes and spending the player sets, the growth forecast and the debt
        let economy = self.economy_json();
        let research = self.research_json();
        let population = self.population_json();
        let stab = n.stab.round();
        let mood = if stab >= 75.0 { "спокойно" } else if stab >= 50.0 { "напряжённо" } else if stab >= 30.0 { "волнения" } else { "на грани бунта" };
        let internal = json!({"rows":[["Стабильность",format!("{}% · {}",stab,mood)],["Население",fmt_n(pop)],["Регионов",regs.to_string()],
            ["Армия",fmt_n(n.army)],["Дивизий",s.div_count(p).to_string()]],
            "note":"Стабильность влияет на доход: чем она выше, тем больше приносит экономика"});
        // diplomacy: allies, puppets, the warmest and the coldest relations
        let allies: Vec<Value> = s.g.allies.iter().map(|&o| item(o, "союзник".into())).collect();
        let pups: Vec<Value> = s.nations().into_iter().filter(|&o| o != p && s.is_pup_of(o, p)).map(|o| item(o, "марионетка".into())).collect();
        let mut rel: Vec<(u16, f64)> = s.g.rel.iter().filter(|(&o, _)| o != p && !s.terr(o).is_empty()).map(|(&o, &v)| (o, v)).collect();
        rel.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        // the relation as a fourth value: the cards draw it as a bar from the middle
        let good: Vec<Value> = rel.iter().filter(|x| x.1 > 0.0).take(8).map(|&(o, v)| json!([self.flag(o), s.nm(o), format!("{} · {:+.0}", s.rel_str(o), v), v])).collect();
        let bad: Vec<Value> = rel.iter().rev().filter(|x| x.1 < 0.0).take(8).map(|&(o, v)| json!([self.flag(o), s.nm(o), format!("{} · {:+.0}", s.rel_str(o), v), v])).collect();
        let diplomacy = json!({"rows":[["Союзников",allies.len().to_string()],["Марионеток",pups.len().to_string()],["В состоянии войны",s.g.war.len().to_string()]],
            "lists":[{"title":"Союзники","items":allies},{"title":"Марионетки","items":pups},{"title":"Лучшие отношения","items":good,"div":true},{"title":"Худшие отношения","items":bad,"div":true}]});
        // war: the wars, who started them, how they go
        // one entry per coalition (a war with NATO is one war of many nations)
        let coal = s.coalitions();
        let wars: Vec<Value> = coal.iter().map(|(o, foes)| {
            let sh = s.coalition_share(foes);
            let who = if foes.len() > 1 { format!("{} стран: {}", foes.len(), foes.iter().take(4).map(|&f| s.nm(f).to_string()).collect::<Vec<_>>().join(", ")) } else { String::new() };
            let note = format!("{} · перевес {}%{}", if foes.iter().any(|f| s.g.war_me.contains(f)) { "мы напали" } else { "напали на нас" }, (sh * 100.0).round(),
                if who.is_empty() { String::new() } else { format!(" · {}", who) });
            // our share of the war as a bar from the middle: right — winning
            json!([self.flag(*o), if foes.len() > 1 { s.coalition_name(foes) } else { s.nm(*o).to_string() }, note, (sh - 0.5) * 200.0])
        }).collect();
        // allies under attack ask for help: [ally, aggressor, flags, names]
        let calls: Vec<Value> = s.g.calls.iter().filter(|c| !s.at_war(p, c[1] as u16) && s.at_war(c[0] as u16, c[1] as u16)).map(|c| {
            let (v, a) = (c[0] as u16, c[1] as u16);
            json!({"ally":v,"aggr":a,"allyFlag":self.flag(v),"aggrFlag":self.flag(a),"text":format!("{} атакован: {}", s.nm(v), s.nm(a)),"since":s.day_str(c[2])})
        }).collect();
        let fronts = s.g.fronts.iter().filter(|f| f.o == p).count();
        let war = json!({"calls":calls,"rows":[["Войн",coal.len().to_string()],["Стран против нас",s.g.war.len().to_string()],["Армия",fmt_n(n.army)],["Дивизий",s.div_count(p).to_string()],["Фронтов",fronts.to_string()]],
            "lists":[{"title":"Войны","items":wars,"div":true}]});
        json!({"name":s.nm(p),"flag":self.flag(p),"date":s.date_str(),
          "tabs":[{"id":"overview","name":"Обзор","icon":"globe","body":self.overview_json()},{"id":"economy","name":"Экономика","icon":"coins","body":economy},{"id":"research","name":"Исследования","icon":"flask_conical","body":research},
                  {"id":"population","name":"Население","icon":"users","body":population},
                  {"id":"internal","name":"Внутренняя политика","icon":"crown","body":internal},{"id":"diplomacy","name":"Дипломатия","icon":"handshake","body":diplomacy},
                  {"id":"unions","name":"Союзы","icon":"link","body":self.unions_json()},
                  {"id":"war","name":"Война","icon":"swords","body":war}]}).to_string()
    }
    // the research screen: the year's science money and what the running projects take of it, the projects with
    // their progress, every branch with its directions (each technology, whether it runs, can start, is
    // discounted) for the tree
    pub fn research_json(&self) -> Value {
        use crate::research::*;
        let s = &self.s;
        let p = s.g.player;
        let Some(r) = s.g.res.get(p as usize).filter(|r| r.lv.len() == NB && r.sp.len() == NB) else { return json!({"branches":[]}) };
        let pct = |v: f64| format!("{:.1}%", v).replace('.', ",");
        let eta_str = |m: f64| if m > 600.0 { "больше 50 лет".to_string() } else if m >= 24.0 { format!("≈ {:.0} лет", m / 12.0) } else { format!("≈ {:.0} мес.", m.max(1.0)) };
        let edu = s.edu_mult(p);
        let money = s.rd_month(p) * edu;
        let (year, used) = s.sci_capacity();
        // each project's share of the money is its price over the sum of prices
        let prices: Vec<f64> = r.proj.iter().map(|x| s.tech_price(p, x[0] as usize, x[1] as usize).unwrap_or(0.0)).collect();
        let total: f64 = prices.iter().sum();
        let mut projects = Vec::new();
        for (i, x) in r.proj.iter().enumerate() {
            let (b, sb) = (x[0] as usize, x[1] as usize);
            let Some(t) = s.next_tech(p, b, sb) else { continue };
            let pr = prices[i];
            let per_m = if total > 0.0 { money * pr / total } else { 0.0 };
            let done = r.sp[b][sb];
            projects.push(json!({"b":b,"s":sb,"branch":BRANCHES[b].name,"icon":BRANCHES[b].icon,"sub":BRANCHES[b].subs[sb].name,"name":t.name,"year":t.year,
                "prog":if pr > 0.0 { (done / pr).clamp(0.0, 1.0) } else { 0.0 },"eta":if per_m > 0.0 { eta_str(((pr - done).max(0.0) / per_m).ceil()) } else { String::new() },
                "cost":format!("${}", fmt(pr)),"disc":(s.discount(p, b, sb) * 100.0).round()}));
        }
        let mut branches = Vec::new();
        for b in 0..NB {
            let br = &BRANCHES[b];
            let subs: Vec<Value> = br.subs.iter().enumerate().map(|(si, sb)| {
                let k = r.lv[b][si] as usize;
                let k0 = r.lv0[b][si] as usize;
                let techs: Vec<Value> = sb.techs.iter().enumerate().map(|(i, t)| {
                    // another branch: three quarters of its technologies up to a year
                    let (req, ok, rb) = match t.req {
                        Some((rb, y)) => { let nd = need(rb, y); (format!("{}: {} технологий (есть {})", BRANCHES[rb].name, nd, r.tot(rb)), r.tot(rb) >= nd, rb as i64) }
                        None => (String::new(), true, -1),
                    };
                    // technologies of other directions of this branch: drawn as lines in the tree
                    let ln: Vec<Value> = links()[b][si][i].iter().map(|&(s2, i2)| json!([s2, i2, (r.lv[b][s2] as usize) > i2, BRANCHES[b].subs[s2].techs[i2].name])).collect();
                    json!({"name":t.name,"year":t.year,"desc":t.desc,"done":i < k,"start":i < k0,"future":t.year > 2026,"req":req,"reqok":ok,"rb":rb,"links":ln})
                }).collect();
                let price = s.tech_price(p, b, si).unwrap_or(0.0);
                let active = r.proj.iter().any(|x| x[0] as usize == b && x[1] as usize == si);
                let blocked = s.tech_blocked(p, b, si).is_some();
                let can = s.can_start(b, si);
                // the time it would take alone at the whole year's money, or its share when running
                let eta = if active {
                    let per_m = if total > 0.0 { money * price / total } else { 0.0 };
                    if per_m > 0.0 { eta_str(((price - r.sp[b][si]).max(0.0) / per_m).ceil()) } else { String::new() }
                } else if money > 0.0 && price > 0.0 { format!("одна — {}", eta_str(((price - r.sp[b][si]).max(0.0) / money).ceil())) } else { String::new() };
                let why = if active { "исследуется".to_string() } else if blocked { "ждёт другую ветку".to_string() } else if !can && price > 0.0 {
                    format!("не хватает бюджета: нужно ${}, свободно ${} в год", fmt(price), fmt((year - used).max(0.0)))
                } else { String::new() };
                json!({"name":sb.name,"lvl":k,"max":sb.techs.len(),"techs":techs,"cost":format!("${}", fmt(price)),"eta":eta,
                    "target":active,"blocked":blocked,"can":can,"why":why,"prog":if price > 0.0 { (r.sp[b][si] / price).clamp(0.0, 1.0) } else { 0.0 },
                    "disc":(s.discount(p, b, si) * 100.0).round()})
            }).collect();
            branches.push(json!({"k":b,"name":br.name,"icon":br.icon,"eff":br.eff,"lvl":r.tot(b),"max":bcount(b),"now":bnow(b),"subs":subs,
                "active":r.proj.iter().filter(|x| x[0] as usize == b).count()}));
        }
        let sci = s.bud(p).map(|b| b.spend[crate::econ::L_SCI]).unwrap_or(0.0);
        json!({"branches":branches,"projects":projects,
            "sci":{"pct":pct(sci),"money":format!("${}/мес", fmt(s.rd_month(p))),"year":format!("${}", fmt(year)),"used":format!("${}", fmt(used)),
                "free":format!("${}", fmt((year - used).max(0.0))),"load":if year > 0.0 { used / year } else { 1.0 },
                "edu":format!("{}{:.0}%", if edu >= 1.0 { "+" } else { "−" }, ((edu - 1.0) * 100.0).abs())}})
    }
    // one technology's card: what it is, what it gives, what it needs, its state, price and time
    pub fn research_info(&self, b: usize, si: usize, ti: usize) -> String {
        use crate::research::*;
        let s = &self.s;
        let p = s.g.player;
        let Some(r) = s.g.res.get(p as usize).filter(|r| r.lv.len() == NB && r.sp.len() == NB) else { return "{}".into() };
        let Some(t) = BRANCHES.get(b).and_then(|x| x.subs.get(si)).and_then(|x| x.techs.get(ti)) else { return "{}".into() };
        let k = r.lv[b][si] as usize;
        let mut need: Vec<Value> = links()[b][si][ti].iter().map(|&(s2, i2)| json!([BRANCHES[b].subs[s2].techs[i2].name, (r.lv[b][s2] as usize) > i2])).collect();
        if let Some((rb, y)) = t.req {
            let nd = crate::research::need(rb, y);
            need.push(json!([format!("{}: {} технологий (есть {})", BRANCHES[rb].name, nd, r.tot(rb)), r.tot(rb) >= nd]));
        }
        if ti > k {
            need.insert(0, json!([format!("Сначала: {}{}", BRANCHES[b].subs[si].techs[k].name, if ti - k > 1 { format!(" и ещё {}", ti - k - 1) } else { String::new() }), false]));
        }
        let active = r.proj.iter().any(|x| x[0] as usize == b && x[1] as usize == si);
        let (year, used) = s.sci_capacity();
        let price = if ti == k { s.tech_price(p, b, si).unwrap_or(0.0) } else { 0.0 };
        let money = s.rd_month(p) * s.edu_mult(p);
        let eta = |m: f64| if m > 600.0 { "больше 50 лет".to_string() } else if m >= 24.0 { format!("≈ {:.0} лет", m / 12.0) } else { format!("≈ {:.0} мес.", m.max(1.0)) };
        let state = if ti < r.lv0[b][si] as usize { "Было у страны к началу игры".to_string() } else if ti < k { "Изучено".to_string() } else if active {
            let prices: Vec<f64> = r.proj.iter().map(|x| s.tech_price(p, x[0] as usize, x[1] as usize).unwrap_or(0.0)).collect();
            let total: f64 = prices.iter().sum();
            let per_m = if total > 0.0 { money * price / total } else { 0.0 };
            format!("Изучается · {:.0}% · {}", (r.sp[b][si] / price.max(1.0) * 100.0).min(100.0), if per_m > 0.0 { eta(((price - r.sp[b][si]).max(0.0) / per_m).ceil()) } else { String::new() })
        } else if ti == k { format!("Цена ${}{} · одна изучится {}", fmt(price), if s.discount(p, b, si) > 0.0 { format!(" (скидка {:.0}%)", s.discount(p, b, si) * 100.0) } else { String::new() },
            if money > 0.0 { eta(((price - r.sp[b][si]).max(0.0) / money).ceil()) } else { "никогда: нет денег на науку".to_string() }) } else { "Пока закрыто".to_string() };
        let can = ti == k && s.can_start(b, si);
        let why = if ti == k && !active && !can && s.tech_blocked(p, b, si).is_none() && price > 0.0 { format!("Не хватает бюджета науки: нужно ${} в год, свободно ${}", fmt(price), fmt((year - used).max(0.0))) } else { String::new() };
        json!({"name":t.name,"sub":BRANCHES[b].subs[si].name,"branch":BRANCHES[b].name,"icon":BRANCHES[b].icon,"future":t.year > 2026,
            "about":about(t.name),"gives":gives(b, si, ti),"need":need,"state":state,"done":ti < k,"next":ti == k,"active":active,"can":can,"why":why}).to_string()
    }
    // the economy tab: summary rows, taxes and spending lines (with their steps), growth factors, debt actions
    pub fn economy_json(&self) -> Value {
        let s = &self.s;
        let p = s.g.player;
        let n = &s.g.nat[p as usize];
        let gdp = s.income(p).max(1.0);
        let b = match s.bud(p).cloned() {
            Some(b) => b,
            None => crate::econ::Budget::default(),
        };
        let pct = |v: f64| format!("{:.1}%", v).replace('.', ",");
        let sgn = |v: f64| format!("{}{:.1}", if v >= 0.0 { "+" } else { "−" }, v.abs()).replace('.', ",");
        let rev = s.revenue(&b, p);
        let exp = s.spending(&b, p);
        let interest = s.interest_total(&b, p);
        let bal = rev - exp - interest;
        let pc = s.gdp_pc(p);
        let nd = &s.w.nations[p as usize];
        let ppp = if b.pppk > 0.0 { format!("${}", fmt_n(pc * b.pppk)) } else { "нет данных".into() };
        let opt = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map(f).unwrap_or_else(|| "нет данных".into());
        let rows = json!([
            ["ВВП", format!("${}", fmt(gdp))],
            ["ВВП на душу населения", format!("${}", fmt_n(pc))],
            ["ВВП на душу по ППС", ppp],
            ["Рост ВВП (год)", format!("{} %", sgn(b.growth))],
            ["Инфляция", format!("{} %", sgn(b.infl))],
            ["Безработица", pct(b.unemp)],
            ["Налоговая нагрузка", format!("{} ВВП", pct(s.tax_burden(&b, p)))],
            ["Доходы бюджета", format!("${} · {} ВВП", fmt(rev), pct(rev / gdp * 100.0))],
            ["Расходы бюджета (с процентами)", format!("${} · {} ВВП", fmt(exp + interest), pct((exp + interest) / gdp * 100.0))],
            ["Госдолг", format!("${} · {} ВВП", fmt(b.debt), pct(b.debt / gdp * 100.0))],
            ["Ставка по госдолгу", format!("{} годовых", pct(s.interest_rate(&b, p)))],
            ["Баланс бюджета (год)", format!("{}${} · {} ВВП", if bal >= 0.0 { "+" } else { "−" }, fmt(bal.abs()), sgn(bal / gdp * 100.0))],
            ["Казна", format!("${}", fmt(n.money))],
            ["Частные инвестиции", format!("{} ВВП", pct(b.inv))],
            ["Загрузка экономики (разрыв выпуска)", format!("{} %", sgn(b.gap))],
            ["Добыча сырья (в год)", format!("${} · {} ВВП", fmt(b.resva), pct(b.resva / gdp * 100.0))],
            ["Сырьевая рента в бюджет", format!("${}", fmt(s.res_rent(p)))],
            ["Импорт сырья дороже обычного", format!("{} ВВП", pct(b.tot.max(0.0)))],
            ["Счёт текущих операций (2025)", opt(nd.ca, &|v| format!("{} ВВП", sgn(v)))],
            ["Валютные резервы (2025)", opt(nd.res, &|v| format!("${}", fmt(v)))],
            ["Неравенство, Джини (последние данные)", opt(nd.gini, &|v| format!("{:.1}", v).replace('.', ","))]
        ]);
        // world commodity prices against the start
        let m = &s.g.market;
        let market: Vec<Value> = (0..crate::econ::NCOM)
            .map(|g| {
                let pr = if m.price[g] > 0.0 { m.price[g] } else { 1.0 };
                json!(["", crate::econ::COM_NAMES[g], format!("{}% к началу", if pr >= 1.0 { format!("+{:.0}", (pr - 1.0) * 100.0) } else { format!("−{:.0}", (1.0 - pr) * 100.0) })])
            })
            .collect();
        let trev = s.tax_revenue(&b, p);
        // what each tax brings once people and firms have adjusted to its rate (the base shrinks over ~2 years)
        let tlr = s.tax_revenue_lr(&b, p);
        let taxes: Vec<Value> = (0..crate::econ::NTAX)
            .map(|k| json!({"k":k,"name":crate::econ::TAXES[k].name,"v":format!("{} %", b.tax[k]).replace('.', ","),"amt":format!("+${}", fmt(trev[k]))}))
            .collect();
        let spend: Vec<Value> = (0..crate::econ::NSPEND)
            .map(|k| {
                let c = s.budget_line_cost(&b, p, k);
                let note = if k == 0 && c > gdp * b.spend[0] / 100.0 + 0.5 { " (мин. на армию)" } else { "" };
                // a line paid per person shows the amount per head too
                let pp = crate::econ::PP_LINES.iter().position(|x| x.0 == k).map(|i| format!(" · ${} {}", fmt_n(b.pp[i]), crate::econ::PP_LINES[i].2)).unwrap_or_default();
                json!({"k":k,"name":crate::econ::LINES[k].name,"v":format!("{} ВВП", pct(b.spend[k])),"amt":format!("−${}{}", fmt(c), note),"ppx":pp})
            })
            .collect();
        let factors: Vec<Value> = s.growth_factors(&b, p).iter().map(|(l, v)| json!([l, format!("{} п.п.", sgn(*v)), v])).collect();
        let dg = b.debt / gdp * 100.0;
        // tiles: value, a line under it, and a tone (1 good, -1 bad, 0 plain)
        let tone = |good: bool, bad: bool| if good { 1 } else if bad { -1 } else { 0 };
        let kpi = json!([
            ["ВВП", format!("${}", fmt(gdp)), format!("рост {} % · прогноз {} %", sgn(b.growth), sgn(s.growth_factors(&b, p).iter().map(|x| x.1).sum::<f64>())), tone(b.growth >= 2.0, b.growth < 0.0)],
            ["Инфляция", format!("{} %", sgn(b.infl)), "норма 2–4 %", tone(b.infl >= 1.0 && b.infl <= 4.5, b.infl > 8.0 || b.infl < 0.0)],
            ["Безработица", pct(b.unemp), "", tone(b.unemp < 5.0, b.unemp > 9.0)],
            ["Госдолг", format!("{} ВВП", pct(dg)), format!("${}", fmt(b.debt)), tone(dg < 60.0, dg > 100.0)],
            ["Баланс бюджета", format!("{}${}/мес", if bal >= 0.0 { "+" } else { "−" }, fmt(bal.abs() / 12.0)), format!("{} % ВВП · {}${} в год", sgn(bal / gdp * 100.0), if bal >= 0.0 { "+" } else { "−" }, fmt(bal.abs())), tone(bal >= 0.0, bal / gdp < -0.05)],
            ["Казна", format!("${}", fmt(n.money)), "", 0]
        ]);
        let col = |i: usize| -> Vec<f64> { b.hist.iter().map(|h| h[i] as f64).collect() };
        let hist = json!({"gdp":col(0),"infl":col(3),"unemp":col(4),"debt":col(2)});
        let market: Vec<Value> = market.into_iter().enumerate().map(|(g, mut v)| { v.as_array_mut().unwrap().push(json!(if m.price[g] > 0.0 { m.price[g] } else { 1.0 })); v }).collect();
        let norm = s.default_spend(p, &b);
        let taxes: Vec<Value> = taxes.into_iter().enumerate().map(|(k, mut v)| {
            let t = &crate::econ::TAXES[k];
            // groups for the headings of the taxes card
            let grp = match k { 0..=2 => "Налоги на доходы людей", 3..=5 => "Налог на прибыль по размеру бизнеса", 6..=9 => "Налоги на потребление и торговлю",
                10..=13 => "Имущество, сырьё и капитал", _ => "Особые налоги" };
            v["grp"] = json!(grp);
            v["num"] = json!(b.tax[k]); v["max"] = json!(t.max); v["val"] = json!(trev[k]); v["hint"] = json!(if (tlr[k] - trev[k]).abs() > trev[k].abs() * 0.03 + 0.5 { format!("{} · когда люди и фирмы приспособятся: ${} в год", t.hint, fmt(tlr[k])) } else { t.hint.to_string() }); v["norm"] = json!(t.def); v["step"] = json!(if t.max <= 5.0 { 0.1 } else { 0.5 });
            v
        }).collect();
        let spend: Vec<Value> = spend.into_iter().enumerate().map(|(k, mut v)| {
            v["num"] = json!(b.spend[k]); v["max"] = json!(crate::econ::LINES[k].max); v["val"] = json!(s.budget_line_cost(&b, p, k));
            v["hint"] = json!(crate::econ::LINES[k].hint); v["norm"] = json!(norm[k]); v["step"] = json!(0.1);
            v["grp"] = json!(match k { 0..=3 => "Безопасность и управление", 4 | 5 | 13 | 14 => "Образование и наука", 6..=9 => "Здоровье и соцзащита",
                10..=12 => "Инфраструктура", _ => "Экономика и прочее" });
            // a line paid per person: the amount per head for its card
            if let Some(i) = crate::econ::PP_LINES.iter().position(|x| x.0 == k) {
                v["pp"] = json!(format!("${} {}", fmt_n(b.pp[i].round()), crate::econ::PP_LINES[i].2));
            }
            v
        }).collect();
        // the interest groups: satisfaction, where it heads, what angers them most, what they do when angry
        let deeds = ["уводит капитал и прячет доходы", "бастует", "уезжает", "протестует", "готовит переворот"];
        let groups: Vec<Value> = (0..crate::groups::NG).map(|g| {
            let (t, d) = s.group_target(&b, p, g);
            let why: Vec<String> = d.iter().filter(|x| x.1 < -0.5).take(2).map(|x| x.0.to_string()).collect();
            let good: Vec<String> = d.iter().rev().filter(|x| x.1 > 0.5).take(1).map(|x| x.0.to_string()).collect();
            let sat = b.grp[g];
            let limit = if g == crate::groups::G_SEC { 25.0 } else if g == crate::groups::G_WORK || g == crate::groups::G_PENS { 35.0 } else { 40.0 };
            json!({"name":crate::groups::GROUP_NAMES[g],"sat":sat,"target":t,"why":why,"good":good,"angry":sat < limit,"deed":deeds[g],"limit":limit})
        }).collect();
        let events: Vec<Value> = s.g.events.iter().enumerate().map(|(i, e)| {
            let d = &crate::groups::EVENTS[e.kind as usize];
            json!({"i":i,"title":d.0,"text":d.1,"a1":d.2,"e1":d.3,"a2":d.4,"e2":d.5,"days":(e.until - s.g.day).max(0)})
        }).collect();
        // social policy per person: [id, name, what it does, value, min, max, step, usual, unit, the line under it]
        let aw = s.avg_wage(&b, p).max(1.0);
        let usual = |i: usize| -> f64 {
            // what a country this rich usually pays (share of the average wage, or of GDP per head)
            match i {
                0 => aw * 0.45,
                1 => aw * 0.35,
                2 => s.gdp_pc(p) * 0.22,
                _ => s.gdp_pc(p) * 0.07,
            }
        };
        let mut social: Vec<Value> = Vec::new();
        let names = ["Пенсия", "Социальные пособия: на получателя", "Школы: на одного ученика", "Здравоохранение: на одного жителя"];
        let hints = ["держит стабильность; урезание — протесты, стареющее население дорожает",
            "безработные, бедные семьи, инвалиды: стабильность; очень щедрое пособие удлиняет поиск работы",
            "человеческий капитал: рост через годы", "смертность, стабильность, человеческий капитал"];
        for i in 0..4 {
            let (line, per, unit) = crate::econ::PP_LINES[i];
            let n = s.recipients(&b, p, i);
            let cost = b.pp[i] * per * n / 1e6;
            let cap = crate::econ::LINES[line].max / 100.0 * gdp * 1e6 / (per * n.max(1.0));
            let mx = (usual(i) * 3.0).max(b.pp[i] * 1.5).min(cap).max(10.0);
            let sub = match i {
                0 => format!("{} пенсионеров · ${} в год · {} ВВП · {:.0}% средней зарплаты", fmt_n(n), fmt(cost), pct(cost / gdp * 100.0), b.pp[0] / aw * 100.0),
                1 => format!("{} получателей, из них {} безработных · ${} в год · {:.0}% средней зарплаты", fmt_n(n), fmt_n(s.unemployed(&b, p)), fmt(cost), b.pp[1] / aw * 100.0),
                2 => format!("{} школьников · ${} в год · {} ВВП", fmt_n(n), fmt(cost), pct(cost / gdp * 100.0)),
                _ => format!("${} в год · {} ВВП", fmt(cost), pct(cost / gdp * 100.0)),
            };
            // compact facts for the cards: [label, value], the amount over the average wage (0: not shown)
            let who = ["пенсионеров", "получателей", "школьников", "жителей"][i];
            let stats = json!([[who, fmt_n(n)], ["в год", format!("${}", fmt(cost))], ["доля ВВП", pct(cost / gdp * 100.0)]]);
            let ratio = if i < 2 { b.pp[i] / aw } else { 0.0 };
            social.push(json!({"k":i,"name":names[i],"hint":hints[i],"num":b.pp[i].round(),"max":mx.round(),"norm":usual(i).round(),"step":if mx > 2000.0 { 10.0 } else { 1.0 },"unit":format!("$ {}", unit),"short":unit,"sub":sub,"stats":stats,"ratio":ratio}));
        }
        let ra = b.ra;
        social.push(json!({"k":4,"name":"Пенсионный возраст","hint":"выше — меньше пенсионеров и больше работников, но каждый год повышения бьёт по стабильности",
            "num":ra,"max":75.0,"min":50.0,"norm":65.0,"step":1.0,"unit":"лет","short":"лет","stats":[["пенсионеров", fmt_n(s.pensioners(&b, p))], ["работающих", fmt_n(s.workforce(&b, p) * (1.0 - b.unemp / 100.0))]],"sub":format!("{} пенсионеров · {:.1}% населения", fmt_n(s.pensioners(&b, p)), s.pensioners(&b, p) / s.pop_of(p).max(1.0) * 100.0).replace('.', ",")}));
        let kz = s.kaitz(&b, p);
        social.push(json!({"k":5,"name":"Минимальная зарплата (МРОТ)","hint":"выше — беднее меньше людей и спокойнее, но выше 50–60% от медианной зарплаты бизнес не нанимает неквалифицированных",
            "num":b.mw.round(),"max":(aw * 1.2).round(),"norm":(aw * 0.8 * 0.45).round(),"step":5.0,"unit":"$ в месяц","short":"в месяц","ratio":kz,
            "stats":[["к медианной зарплате", format!("{:.0}%", kz * 100.0)], ["средняя зарплата", format!("${}", fmt_n(aw.round()))]],
            "sub":format!("{:.0}% медианной зарплаты · средняя зарплата ${} в месяц", kz * 100.0, fmt_n(aw.round()))}));
        let soc_rows = json!([
            ["Средняя зарплата", format!("${} в месяц", fmt_n(aw.round()))],
            ["Пенсия к зарплате", format!("{:.0}%", b.pp[0] / aw * 100.0)],
            ["МРОТ к медианной зарплате", format!("{:.0}%", kz * 100.0)],
            ["Пенсионеров", fmt_n(s.pensioners(&b, p))],
            ["Безработных", fmt_n(s.unemployed(&b, p))],
            ["Работающих", fmt_n(s.workforce(&b, p) * (1.0 - b.unemp / 100.0))]
        ]);
        // debt: every loan, and what can be borrowed where
        let loans: Vec<Value> = b.loans.iter().enumerate().map(|(i, l)| {
            let who = if l.lender >= 0 { s.nm(l.lender as u16).to_string() } else if l.kind == 3 { "МВФ".into() } else if l.kind == 1 { "мировой рынок".into() } else { "население и банки".into() };
            let flag = if l.lender >= 0 { self.flag(l.lender as u16) } else { String::new() };
            let pledge = if l.region >= 0 { format!(" · залог: рента «{}»", s.rn[l.region as usize]) } else { String::new() };
            json!({"i":i,"kind":crate::econ::LOAN_KINDS[l.kind as usize],"who":who,"flag":flag,"amount":format!("${}", fmt(l.amount)),"amountv":l.amount,
                   "rate":format!("{:.1}%", l.rate).replace('.', ","),"left":format!("{} мес.{}", l.months, pledge),"broke":l.broke})
        }).collect();
        let market_rate = s.interest_rate(&b, p);
        let mut big: Vec<u16> = s.nations();
        big.sort_by(|a, c| s.income(*c).partial_cmp(&s.income(*a)).unwrap_or(std::cmp::Ordering::Equal));
        let lenders: Vec<Value> = big.iter().filter(|&&o| o != p).map(|&o| {
            match s.lender_rate(o, p) {
                Ok(r) => json!({"o":o,"name":s.nm(o),"flag":self.flag(o),"rate":format!("{:.1}%", r).replace('.', ","),"ratev":r,"ok":true,"cash":format!("${}", fmt(s.g.nat[o as usize].money.max(0.0))),"cashv":s.g.nat[o as usize].money.max(0.0)}),
                Err(why) => json!({"o":o,"name":s.nm(o),"flag":self.flag(o),"rate":why,"ok":false,"cash":""}),
            }
        }).collect();
        // every own region can be pledged: what it brings the creditor a year, the most it can raise, and how
        // rich it is against the others (for the map's colour)
        let regs: Vec<u32> = s.terr(p).iter().copied().filter(|&r| s.g.owner.get(r as usize) == Some(&p)).collect();
        let top = regs.iter().map(|&r| s.pledge_limit(r as usize)).fold(0.0f64, f64::max).max(1e-9);
        let mut pl: Vec<(u32, f64)> = regs.iter().map(|&r| (r, s.pledge_limit(r as usize))).collect();
        pl.sort_by(|a, c| c.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let pledges: Vec<Value> = pl.iter().map(|&(r, lim)| {
            let busy = b.loans.iter().any(|l| l.region == r as i64) || s.g.conc.iter().any(|c| c[0] == r as i64);
            json!({"r":r,"name":s.rn[r as usize],"rent":format!("${} в год", fmt(s.pledge_income(r as usize))),"loan":format!("${}", fmt(lim)),"limv":lim,"val":lim / top,"busy":busy})
        }).collect();
        let creditors = {
            let mut m: Vec<(String, f64)> = vec![("Старый рыночный долг".into(), b.market_debt())];
            for l in &b.loans {
                let name = if l.lender >= 0 { s.nm(l.lender as u16).to_string() } else { crate::econ::LOAN_KINDS[l.kind as usize].to_string() };
                if let Some(x) = m.iter_mut().find(|x| x.0 == name) { x.1 += l.amount } else { m.push((name, l.amount)) }
            }
            m.into_iter().filter(|x| x.1 > 0.0).map(|(n, v)| json!([n, v])).collect::<Vec<Value>>()
        };
        let debt_info = json!({"loans":loans,"lenders":lenders,"pledges":pledges,"creditors":creditors,
            "dom":format!("{:.1}%", market_rate).replace('.', ","),
            "euro":if b.sanc > 0.3 || b.default_until > s.g.day { "закрыты".to_string() } else { format!("{:.1}%", (market_rate - 0.5 + b.sanc * 10.0 + if s.gdp_pc(p) < 10000.0 { 1.5 } else { 0.0 }).max(0.8)).replace('.', ",") },
            "imf":"2,5%","domv":market_rate,"eurov":if b.sanc > 0.3 || b.default_until > s.g.day { -1.0 } else { (market_rate - 0.5 + b.sanc * 10.0 + if s.gdp_pc(p) < 10000.0 { 1.5 } else { 0.0 }).max(0.8) },"gdpv":gdp,"defaulted":b.default_until > s.g.day,"total":format!("${}", fmt(b.debt))});
        let presets = json!(["Сбалансированный", "Социальное государство", "Военная экономика", "Рост и инвестиции", "Жёсткая экономия"]);
        json!({"rows":rows,"kpi":kpi,"hist":hist,"market":market,"debtinfo":debt_info,"social":social,"socrows":soc_rows,"groups":groups,"events":events,"shadow":b.shadow * 100.0,"budget":{"taxes":taxes,"spend":spend,"factors":factors,"presets":presets,
          "revv":rev,"expv":exp,"intv":interest,"balv":bal,"debtpct":dg,"burden":s.tax_burden(&b, p),
          "rev":format!("+${}", fmt(rev + 0.0)),"exp":format!("−${}", fmt(exp)),"interest":format!("−${}", fmt(interest)),
          "bal":format!("{}${}", if bal >= 0.0 { "+" } else { "−" }, fmt(bal.abs())),"neg":bal < 0.0,
          "debt":[["Госдолг",format!("${}", fmt(b.debt))],["Долг к ВВП",pct(b.debt / gdp * 100.0)],["Ставка",format!("{} годовых", pct(s.interest_rate(&b, p)))],
                  ["Проценты в год",format!("${}", fmt(interest))],["Казна",format!("${}", fmt(n.money))]]}})
    }
    // the population tab: size, growth, ages, births and deaths, work, pensions, the biggest regions
    pub fn population_json(&self) -> Value {
        let s = &self.s;
        let p = s.g.player;
        let b = s.bud(p).cloned().unwrap_or_default();
        let pop = s.pop_of(p);
        let pct = |v: f64| format!("{:.1}%", v).replace('.', ",");
        let natural = (b.birth - b.death) / 10.0;
        let lf = pop * b.age[1] * 0.68;
        let rows = json!([
            ["Население", fmt_n(pop)],
            ["Естественный прирост (год)", format!("{}{}", if natural >= 0.0 { "+" } else { "−" }, pct(natural.abs()))],
            ["Рождаемость", format!("{:.1} на 1000", b.birth).replace('.', ",")],
            ["Смертность", format!("{:.1} на 1000", b.death).replace('.', ",")],
            ["Дети 0–14", pct(b.age[0] * 100.0)],
            ["Трудоспособные 15–64", pct(b.age[1] * 100.0)],
            ["Пожилые 65+", pct(b.age[2] * 100.0)],
            ["Рабочая сила", fmt_n(lf)],
            ["Безработица", pct(b.unemp)],
            ["Под ружьём (от рабочей силы)", pct(b.mob)],
            ["Нужно на пенсии и пособия", format!("{} ВВП", pct(s.social_need(&b)))],
            ["Тратится на соцзащиту", format!("{} ВВП", pct(b.g(3)))],
            ["Стабильность", format!("{:.0}%", s.g.nat[p as usize].stab)]
        ]);
        let mut regs: Vec<u32> = s.terr(p).clone();
        regs.sort_by(|a, c| s.g.pop[*c as usize].partial_cmp(&s.g.pop[*a as usize]).unwrap_or(std::cmp::Ordering::Equal));
        let top: Vec<Value> = regs.iter().take(10).map(|&r| json!(["", s.rn[r as usize], fmt_n(s.g.pop[r as usize]), s.g.pop[r as usize]])).collect();
        let kpi = json!([
            ["Население", fmt_n(pop), format!("{}{} в год", if natural >= 0.0 { "+" } else { "−" }, pct(natural.abs())), if natural >= 0.0 { 1 } else { -1 }],
            ["Рождаемость", format!("{:.1}‰", b.birth).replace('.', ","), "на 1000 человек", 0],
            ["Смертность", format!("{:.1}‰", b.death).replace('.', ","), "на 1000 человек", 0],
            ["Пожилые 65+", pct(b.age[2] * 100.0), "", if b.age[2] > 0.2 { -1 } else { 0 }],
            ["Безработица", pct(b.unemp), "", if b.unemp > 9.0 { -1 } else if b.unemp < 5.0 { 1 } else { 0 }],
            ["Рабочая сила", fmt_n(lf), "", 0]
        ]);
        let histp: Vec<f64> = b.hist.iter().map(|h| h[1] as f64).collect();
        let note = if b.age[2] > 0.2 {
            "Население стареет: пенсий нужно всё больше, а рабочих рук всё меньше"
        } else if b.birth > 25.0 {
            "Молодое население растёт быстро: рабочей силы будет больше, если хватит рабочих мест"
        } else {
            "Рождаемость падает по мере роста доходов, смертность растёт со старением и падает с расходами на медицину"
        };
        json!({"rows":rows,"kpi":kpi,"ages":[b.age[0], b.age[1], b.age[2]],"hist":{"pop":histp},"social":[s.social_need(&b), b.g(3)],"note":note,"lists":[{"title":"Крупнейшие регионы","items":top}]})
    }
    // the overview tab: what the country is, its basic figures, its standing and how the great powers see it
    // the colours of a union map: [short name, full name, "#rrggbb", members]
    pub fn union_legend(&self, kind: u8) -> String {
        let s = &self.s;
        let v: Vec<Value> = (0..s.g.unions.len())
            .filter(|&u| s.udef(u).kind == kind && !s.g.unions[u].members.is_empty())
            .map(|u| {
                let d = s.udef(u);
                json!([d.short, d.name, format!("#{:02x}{:02x}{:02x}", d.col[0], d.col[1], d.col[2]), s.g.unions[u].members.len()])
            })
            .collect();
        json!(v).to_string()
    }
    // the unions tab: every economic and military union, what it gives (or would give) the player, the
    // conditions to join, and the button to join or leave
    pub fn unions_json(&self) -> Value {
        let s = &self.s;
        let p = s.g.player;
        let pct = |v: f64| format!("{:.1}%", v).replace('.', ",");
        let world: f64 = s.nations().iter().map(|&x| s.income(x)).sum::<f64>().max(1.0);
        let b = s.bud(p).cloned().unwrap_or_default();
        let gdp = s.income(p).max(1.0);
        let my_def = b.spend[0] + b.spend[1];
        let item = |u: usize| -> Value {
            let d = s.udef(u);
            let x = &s.g.unions[u];
            let member = x.members.contains(&p);
            let ms: Vec<u16> = x.members.iter().copied().filter(|&m| !s.terr(m).is_empty()).collect();
            let ug = s.union_gdp(u);
            let mut ord = ms.clone();
            ord.sort_by(|a, c| s.income(*c).partial_cmp(&s.income(*a)).unwrap_or(std::cmp::Ordering::Equal));
            let flags: Vec<Value> = ord.iter().take(18).map(|&m| json!([self.flag(m), s.nm(m)])).collect();
            let mut eff: Vec<Value> = Vec::new();
            if d.kind == crate::unions::ECON {
                let partners = (ug - if member { gdp } else { 0.0 }).max(0.0) / world;
                let level = 0.10 * partners.sqrt() * 100.0;
                if member {
                    eff.push(json!(["Рынок партнёров", format!("+{} к производительности", pct(level)), format!("набрано {}", pct(b.ul.max(0.0) * 100.0)), 1]));
                } else {
                    eff.push(json!(["Рынок партнёров", format!("+{} к производительности", pct(level)), "набирается за ~5 лет после вступления", 1]));
                }
                let relief = if d.customs { (partners * 3.5).min(0.6) } else { (partners * 1.5).min(0.3) };
                eff.push(json!([if d.customs { "Таможенный союз" } else { "Свободная торговля" }, format!("−{} вреда от ваших пошлин", format!("{:.0}%", relief * 100.0)), "торговля с партнёрами без пошлин", 1]));
                if d.budget {
                    let t = if member { s.union_transfer(p) } else {
                        let pop: f64 = ms.iter().map(|&m| s.pop_of(m)).sum::<f64>() + s.pop_of(p);
                        let avg = (ug + gdp) * 1e6 / pop.max(1.0);
                        (2.2 * (1.0 - s.gdp_pc(p) / avg.max(1.0))).clamp(-0.5, 3.0)
                    };
                    if t >= 0.0 {
                        eff.push(json!(["Общий бюджет", format!("+{} ВВП фондов", pct(t)), format!("${} в год, идут в инвестиции", fmt(gdp * t / 100.0)), 1]));
                    } else {
                        eff.push(json!(["Общий бюджет", format!("взнос {} ВВП", pct(-t)), format!("${} в год", fmt(gdp * -t / 100.0)), -1]));
                    }
                }
                eff.push(json!(["Санкции партнёров", "невозможны", "единый рынок остаётся открытым", 1]));
                eff.push(json!(["Деловой цикл", "общий с партнёрами", format!("треть их подъёма или спада передаётся вам (сейчас {:+.1}%)", if member { s.union_gap(p) } else { 0.0 }).replace('.', ","), 0]));
            } else {
                let cover: f64 = ms.iter().filter(|&&m| m != p).map(|&m| s.war_pot(m)).sum();
                let own = s.war_pot(p).max(1.0);
                eff.push(json!(["Коллективная оборона", format!("сила союзников ×{:.1} от вашей", cover / own).replace('.', ","), "при нападении на вас союзники объявят войну агрессору", 1]));
                eff.push(json!(["Сдерживание", "+половина силы союзников", "соседи реже решаются напасть", 1]));
                eff.push(json!(["Инвесторы и кредиторы", if cover > own { "риск войны вдвое ниже" } else { "союзники слабее вас" }, "меньше бегства инвестиций и ниже ставка в войну", if cover > own { 1 } else { 0 }]));
                let target = if member { s.defence_target(p) } else if d.id == "nato" { (2.0 + 0.15 * (s.g.day as f64 / 365.0 + 1.0)).min(3.5) } else { d.defence };
                if target > 0.0 {
                    eff.push(json!(["Цель по обороне", format!("{} ВВП", pct(target)), format!("у вас {}; ниже цели союзники охладевают", pct(my_def)), if my_def >= target { 1 } else { -1 }]));
                }
                eff.push(json!(["Обязательства", "защищать союзников", "нападение на члена союза — исключение из него", 0]));
            }
            let cond: Vec<Value> = if member { Vec::new() } else { s.join_conditions(u).into_iter().map(|(t, ok)| json!([t, ok])).collect() };
            let can = !member && cond.iter().all(|c| c[1].as_bool().unwrap_or(false));
            json!({"i":u,"name":d.name,"short":d.short,"col":format!("#{:02x}{:02x}{:02x}", d.col[0], d.col[1], d.col[2]),"about":d.about,"member":member,
                   "members":ms.len(),"gdp":format!("${}", fmt(ug)),"share":format!("{} мировой экономики", pct(ug / world * 100.0)),"flags":flags,"effects":eff,"cond":cond,"can":can})
        };
        let mut econ: Vec<(bool, f64, Value)> = Vec::new();
        let mut mil: Vec<(bool, f64, Value)> = Vec::new();
        for u in 0..s.g.unions.len() {
            let v = (s.g.unions[u].members.contains(&p), s.union_gdp(u), item(u));
            if s.udef(u).kind == crate::unions::ECON { econ.push(v) } else { mil.push(v) }
        }
        // the player's own unions first, then the biggest
        for l in [&mut econ, &mut mil] {
            l.sort_by(|a, c| c.0.cmp(&a.0).then(c.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)));
        }
        let names = |k: u8| -> String {
            let v: Vec<&str> = s.unions_of(p, k).iter().map(|&u| s.udef(u).short).collect();
            if v.is_empty() { "нет".into() } else { v.join(", ") }
        };
        let tr = s.union_transfer(p);
        let kpi = json!([
            ["Экономические союзы", names(crate::unions::ECON), "", if s.unions_of(p, crate::unions::ECON).is_empty() { 0 } else { 1 }],
            ["Военные союзы", names(crate::unions::MIL), "", if s.unions_of(p, crate::unions::MIL).is_empty() { 0 } else { 1 }],
            ["Бюджет союза", if tr > 0.0 { format!("+{} ВВП", pct(tr)) } else if tr < 0.0 { format!("−{} ВВП", pct(-tr)) } else { "—".into() }, if tr > 0.0 { "фонды" } else if tr < 0.0 { "взнос" } else { "" }, if tr > 0.0 { 1 } else if tr < 0.0 { -1 } else { 0 }]
        ]);
        json!({"kpi":kpi,"econ":econ.into_iter().map(|x| x.2).collect::<Vec<_>>(),"mil":mil.into_iter().map(|x| x.2).collect::<Vec<_>>(),
               "note":"Союзы видны на карте: режимы «Экономические союзы» и «Военные союзы» под мини-картой. Выход из союза злит его членов, а выгоды рынка уходят за несколько лет"})
    }
    pub fn overview_json(&self) -> Value {
        let s = &self.s;
        let p = s.g.player;
        let n = &s.g.nat[p as usize];
        let gdp = s.income(p);
        let area: f64 = s.terr(p).iter().map(|&r| self.w.rkm[r as usize] as f64).sum();
        let un = crate::mapmode::UN_MEMBERS.split_whitespace().any(|c| c == self.w.nations[p as usize].iso);
        // the world's ranking by GDP
        let mut all: Vec<u16> = s.nations();
        all.sort_by(|a, b| s.income(*b).partial_cmp(&s.income(*a)).unwrap_or(std::cmp::Ordering::Equal));
        let rank = all.iter().position(|&o| o == p).map(|i| i + 1).unwrap_or(0);
        let mut tags: Vec<&str> = vec![s.kind_name(p), s.rep_name(p)];
        if rank > 0 && rank <= 5 && s.kind(p) == crate::standing::Kind::State {
            tags.push("Великая держава");
        } else if rank > 0 && rank <= 20 {
            tags.push("Региональная держава");
        }
        if s.nuclear(p) {
            tags.push("Ядерная держава");
        }
        if un {
            tags.push("Член ООН");
        }
        if !s.g.war_me.is_empty() && !s.g.war.is_empty() {
            tags.push("Агрессор");
        }
        let sanc = s.sanctions(p);
        if sanc >= 0.33 {
            tags.push("Под жёсткими санкциями");
        } else if sanc >= 0.05 {
            tags.push("Под санкциями");
        }
        tags.push(s.bloc_name(p));
        for u in s.unions_of(p, crate::unions::ECON).into_iter().chain(s.unions_of(p, crate::unions::MIL)) {
            tags.push(s.udef(u).short);
        }
        let rows = json!([
            ["Название", s.nm(p)],
            ["Статус", s.kind_name(p)],
            ["Столица", s.capital(p).unwrap_or_else(|| if matches!(s.kind(p), crate::standing::Kind::Rebels | crate::standing::Kind::Terrorist) { "нет".into() } else { "потеряна".into() })],
            ["Население", fmt_n(s.pop_of(p))],
            ["Площадь", format!("{} км²", fmt_n(area))],
            ["Регионов", s.terr(p).len().to_string()],
            ["ВВП", format!("${} · {}-е место в мире", fmt(gdp), rank)],
            ["ВВП на душу населения", format!("${}", fmt_n(s.gdp_pc(p)))],
            ["Госдолг", s.bud(p).map(|b| format!("{:.1}% ВВП", b.debt / gdp.max(1.0) * 100.0).replace('.', ",")).unwrap_or_else(|| "нет данных".into())],
            ["Армия", fmt_n(n.army)],
            ["Стабильность", format!("{:.0}%", n.stab)],
            ["Репутация в мире", format!("{} · {:.0} из 100", s.rep_name(p), s.rep(p))],
            ["Союзников / войн", format!("{} / {}", s.g.allies.len(), s.g.war.len())],
            ["Блок", s.bloc_name(p).to_string()],
            ["Санкции против вас", if sanc < 0.01 { "нет".to_string() } else { format!("{:.0}% мировой экономики", sanc * 100.0) }]
        ]);
        // how the biggest economies see us
        let views: Vec<Value> = all.iter().filter(|&&o| o != p).take(10).map(|&o| {
            let (v, w) = s.view_of(o, p);
            json!([self.flag(o), s.nm(o), format!("{} ({:+.0})", w, v), v])
        }).collect();
        let note = match s.kind(p) {
            crate::standing::Kind::Terrorist => "Вас считают террористами: государства не торгуют и не заключают с вами союзов, экономика под санкциями",
            _ if s.outcast(p) => "Против вас санкции большой части мира: часть партнёров отказывается от сделок, но те, кому вы выгодны или кто враждует с вашими врагами, продолжат торговать",
            _ => "Каждая страна смотрит на вас через свои интересы: блок, вес вашей экономики, общих врагов. Войну осудят жертва, её союзники и ваши соседи; ваш блок закроет глаза, противники жертвы одобрят. Память о войне тускнеет за пару лет",
        };
        // the year's budget for the rings: where the money comes from and where it goes (millions a year)
        let b = s.bud(p).cloned().unwrap_or_default();
        let trev = s.tax_revenue(&b, p);
        let mut rev: Vec<Value> = (0..crate::econ::NTAX).map(|k| json!([crate::econ::TAXES[k].name, trev[k]])).collect();
        rev.push(json!(["Сырьевая рента", s.res_rent(p)]));
        rev.push(json!(["Прочие доходы", gdp * 0.025]));
        rev.push(json!(["Фонды союза", s.union_funds(p)]));
        let mut exp: Vec<Value> = (0..crate::econ::NSPEND).map(|k| json!([crate::econ::LINES[k].name, s.budget_line_cost(&b, p, k)])).collect();
        exp.push(json!(["Проценты по долгу", s.interest_total(&b, p)]));
        exp.push(json!(["Резервный фонд (казна)", s.reserve_fund(p)]));
        exp.push(json!(["Взнос в бюджет союза", s.union_fee(p)]));
        let rsum: f64 = rev.iter().map(|x| x[1].as_f64().unwrap_or(0.0)).sum();
        let esum: f64 = exp.iter().map(|x| x[1].as_f64().unwrap_or(0.0)).sum();
        // monthly history for the charts
        let col = |i: usize| -> Vec<f64> { b.hist.iter().map(|h| h[i] as f64).collect() };
        let hist = json!({"gdp":col(0),"pop":col(1),"debt":col(2),"stab":col(5),"infl":col(3),"unemp":col(4)});
        json!({"rows":rows,"tags":tags,"note":note,"lists":[{"title":"Как вас видят крупнейшие державы","items":views}],
          "kpi":[["Население", fmt_n(s.pop_of(p)), format!("{} регионов", s.terr(p).len()), 0],
                 ["ВВП", format!("${}", fmt(gdp)), format!("{}-е место в мире", rank), if rank <= 10 { 1 } else { 0 }],
                 ["Армия", fmt_n(n.army), format!("{} дивизий", s.div_count(p)), 0],
                 ["Стабильность", format!("{:.0}%", n.stab), "", if n.stab >= 60.0 { 1 } else if n.stab < 35.0 { -1 } else { 0 }],
                 ["Репутация", format!("{:.0}/100", s.rep(p)), s.rep_name(p), if s.rep(p) >= 62.0 { 1 } else if s.rep(p) < 38.0 { -1 } else { 0 }],
                 ["Санкции", if sanc < 0.01 { "нет".to_string() } else { format!("{:.0}%", sanc * 100.0) }, "мировой экономики", if sanc >= 0.05 { -1 } else { 1 }]],
          "ring":{"rev":rev,"exp":exp,"rsum":format!("${}", fmt(rsum)),"esum":format!("${}", fmt(esum))},"hist":hist,"map":true})
    }
    pub fn clock_str(&self) -> String {
        let h = (self.s.g.hour % 24) as f64 + self.s.h_acc.min(0.999);
        let m = (h * 60.0) as i64;
        let (hh, mm) = (m / 60, m % 60);
        format!("{:02}:{:02}", hh, if self.s.speed >= 3 { 0 } else { mm - mm % 10 })
    }
    pub fn ftb_json(&self) -> Value {
        let p = self.s.g.player;
        if !self.started || !self.s.g.divs.iter().any(|d| d.o == p) {
            return Value::Null;
        }
        let n = if !self.s.sels.is_empty() { self.s.sels.len() } else if self.s.sel_div.is_some() { 1 } else { 0 };
        let ready = self.s.g.fronts.iter().any(|f| f.o == p && f.plan.is_some() && !f.exec);
        let moving = self.s.sel_divs().iter().filter(|&&d| !self.s.g.divs[d].path.is_empty() || self.s.g.fronts.iter().any(|f| f.divs.contains(&self.s.g.divs[d].id))).count();
        let front = self.sel_front.and_then(|id| self.s.g.fronts.iter().find(|f| f.id == id)).map(|f| {
            let name = match f.t { Some(t) => format!("Фронт · {}", self.s.nm(t)), None => "Фронт".to_string() };
            json!({"name":name,"divs":f.divs.len(),"plan":f.plan.is_some(),"exec":f.exec})
        });
        json!({"n":n,"sel":!self.s.sels.is_empty(),"draw":self.draw.clone().unwrap_or_default(),"ready":ready,"debug":self.debug,"front":front,"stop":moving})
    }
    pub fn ui_json(&mut self) -> String {
        let toasts = std::mem::take(&mut self.s.toasts);
        let over = self.s.game_over.take();
        json!({"hud":self.hud_json(),"panel":self.panel_json(),"ftb":self.ftb_json(),"toasts":toasts,"over":over,
          "pc": if self.s.pc.is_some() { serde_json::from_str::<Value>(&self.s.pc_state_json()).unwrap_or(Value::Null) } else { Value::Null },
          "started":self.started})
        .to_string()
    }
    pub fn nations_json(&self) -> String {
        let mut order: Vec<usize> = (0..self.w.nations.len()).filter(|&i| self.w.nations[i].pop > 0.0 && self.w.regions.iter().any(|r| r.nat as usize == i)).collect();
        order.sort_by(|&a, &b| self.w.nations[b].gdp.partial_cmp(&self.w.nations[a].gdp).unwrap());
        let v: Vec<Value> = order
            .iter()
            .map(|&i| {
                let n = &self.w.nations[i];
                let c = nat_color(i, &n.iso, &n.e);
                json!({"i":i,"n":n.n,"e":n.e,"f":n.f,"gdp":format!("${}",fmt(n.gdp)),"pop":fmt_n(n.pop),"col":format!("#{:02x}{:02x}{:02x}",c[0],c[1],c[2])})
            })
            .collect();
        json!(v).to_string()
    }
    pub fn nation_info(&self, i: usize) -> String {
        let n = &self.w.nations[i];
        json!({"i":i,"n":n.n,"f":n.f,"pop":fmt_n(n.pop),"gdp":format!("${}",fmt(n.gdp))}).to_string()
    }

    // ---------------- commands ----------------
    pub fn cmd(&mut self, c: &str, a: i64, b: i64, sarg: &str) -> String {
        self.ui_ver += 1;
        // every command from the screen is the player's own (never left acting as some other nation)
        self.s.ao = self.s.g.player;
        match c {
            "new" => {
                self.s.new_game(a as u16);
                self.after_start();
                self.zoom_to_nat(a as u16);
            }
            "load" => {
                if self.s.load_json(sarg) {
                    self.after_start();
                    let p = self.s.g.player;
                    self.zoom_to_nat(p);
                    return "ok".into();
                }
                return "fail".into();
            }
            "save" => return self.s.save_json(),
            "globe" => self.globe_on = a != 0,
            // globe turned by a finger: drag (a, b = dx, dy in 1/100 px) and release (a = speed, 1/100 px/s)
            "gdrag" => {
                let rad = (self.sh * 0.43).min(self.sw * 0.31).max(1.0);
                self.g_rot -= a as f64 / 100.0 / rad as f64;
                self.g_tilt = (self.g_tilt + b as f32 / 100.0 / rad).clamp(-1.2, 1.3);
                self.g_vel = 0.0;
                self.g_touch = self.last_ms;
            }
            "gfling" => {
                let rad = (self.sh * 0.43).min(self.sw * 0.31).max(1.0);
                self.g_vel = (-(a as f64) / 100.0 / rad as f64).clamp(-8.0, 8.0);
                self.g_touch = self.last_ms;
            }
            "places" => return self.det.set_places(sarg).to_string(),
            "bld" => return self.set_buildings(sarg).to_string(),
            "relief" => return self.set_relief(sarg).to_string(),
            "post" => {
                self.post_fx = a != 0;
                self.post_cb = b.clamp(0, 3) as u8;
            }
            // save-file label: player's country, flag, game date and y,m,d (autosave periods)
            "meta" => {
                if !self.started {
                    return "{}".into();
                }
                let p = self.s.g.player as usize;
                let (y, m, d) = self.s.ymd(self.s.g.day);
                let nd = &self.w.nations[p];
                return json!({"n": nd.n, "f": nd.f, "date": self.s.date_str(), "y": y, "m": m, "d": d, "day": self.s.g.day}).to_string();
            }
            "restart" => {
                self.started = false;
                self.s.g = Default::default();
                self.s.pc = None;
                self.draw = None;
                self.drawp.clear();
                self.s.sels.clear();
                self.s.sel_div = None;
                self.close_panel();
                self.zt = ZoneTex::default();
                self.s.ctl.iter_mut().for_each(|c| *c = 0);
                self.s.ctl_ver += 1;
                self.own_seen = 0;
                self.s.lbl_dirty = true;
                if let Some(r) = self.r.as_mut() {
                    r.zon = false;
                    r.z_alloc = false;
                }
            }
            "speed" => self.s.speed = a.clamp(0, 4) as usize,
            "pause" => self.paused = a != 0,
            "act" => self.s.act("rec", 0),
            "inv" | "tech" | "war" | "ally" | "trade" | "sanc" | "spy" | "pupannex" | "pupfree" => {
                self.s.act(c, a);
                if c == "war" || c == "pupannex" {
                    self.own_seen = 0;
                }
            }
            "div" => {
                self.s.new_div(a as u32, None, None, false);
                self.close_panel();
            }
            "divz" => {
                self.s.new_div_z(a as u32, b as u16);
                self.close_panel();
            }
            "test" => self.s.test_divs(a as u32, b as u16),
            "peace" => {
                self.close_panel();
                self.s.open_peace(a as u16);
            }
            "zoomreg" => self.zoom_to_reg(a as usize),
            "zoomnat" => self.zoom_to_nat(a as u16),
            "mynat" => {
                let p = self.s.g.player;
                self.zoom_to_nat(p);
            }
            "close" => self.close_panel(),
            "mapmode" => self.set_map_mode(a as u8),
            // an economic event answered: "evans" event, answer (0 / 1)
            "evans" => self.s.event_answer(a as usize, b as u8),
            // a call for help answered: the player declares war on the aggressor `a` beside the ally `b`
            "joinwar" => {
                let (x, ally) = (a as u16, b as u16);
                if !self.s.at_war(self.s.g.player, x) {
                    self.s.act("war", x as i64);
                    let s = format!("Вы вступили в войну на стороне союзника: {} против {}.", self.s.nm(ally), self.s.nm(x));
                    self.s.add_log(s.clone());
                    self.s.toast(s);
                }
                self.s.g.calls.retain(|c| !(c[0] == ally as i64 && c[1] == x as i64));
                self.own_seen = u64::MAX;
            }
            // unions: "union" u 1 joins, u 0 leaves; "unionlegend" kind: the colours of the union maps
            "union" => {
                self.s.union_cmd(a as usize, b != 0);
                self.own_seen = u64::MAX;
            }
            "unionlegend" => return self.union_legend(a as u8),
            "mmgo" => self.center_frac(a as f32 / 10000.0, b as f32 / 10000.0),
            "scr" => return self.scr_point(a as u16, b),
            // box selection (long press and drag): the player's divisions inside the screen rectangle "x0,y0,x1,y1"
            "selbox" => {
                let v: Vec<f32> = sarg.split(',').filter_map(|t| t.trim().parse().ok()).collect();
                if v.len() == 4 && self.started {
                    let (x0, x1) = (v[0].min(v[2]), v[0].max(v[2]));
                    let (y0, y1) = (v[1].min(v[3]), v[1].max(v[3]));
                    let k = self.kk();
                    let ww = MW * k;
                    let p = self.s.g.player;
                    let mut ids: Vec<u32> = Vec::new();
                    for d in &self.s.g.divs {
                        if d.o != p {
                            continue;
                        }
                        let mut c = -1;
                        while (c as f32) <= (self.sw / ww).ceil() + 1.0 {
                            let x = d.x * k + self.cam.x + c as f32 * ww;
                            let y = d.y * k + self.cam.y;
                            if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                                ids.push(d.id);
                                break;
                            }
                            c += 1;
                        }
                    }
                    let n = ids.len();
                    self.sel_front = None;
                    self.close_panel();
                    if n == 0 {
                        self.s.sels.clear();
                        self.s.sel_div = None;
                        self.s.toast("В рамке нет ваших дивизий");
                    } else {
                        self.s.sel_div = if n == 1 { Some(ids[0]) } else { None };
                        self.s.sels = ids;
                        let w = if n % 10 == 1 && n % 100 != 11 { "дивизия" } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) { "дивизии" } else { "дивизий" };
                        self.s.toast(format!("Выделено: {} {} — нажмите куда идти", n, w));
                    }
                    self.ui_ver += 1;
                    self.s.dirty_ui = true;
                }
            }
            "selall" => {
                let p = self.s.g.player;
                let mine: Vec<u32> = self.s.g.divs.iter().filter(|d| d.o == p).map(|d| d.id).collect();
                if self.s.sels.len() == mine.len() && !self.s.sels.is_empty() {
                    self.s.sels.clear();
                    self.s.sel_div = None;
                } else {
                    self.s.sels = mine;
                }
            }
            "draw" if sarg != "spear" => {
                let m = sarg.to_string();
                self.draw = if self.draw.as_deref() == Some(&m) { None } else { Some(m) };
                self.drawp.clear();
                if let Some(d) = &self.draw {
                    self.s.toast(match d.as_str() {
                        "front" => "Нажмите на страну или проведите линию фронта",
                        _ => "Проведите линию плана наступления",
                    });
                }
            }
            "exec" => self.s.exec_plans(),
            "debug" => self.debug = !self.debug,
            "pctool" => {
                if let Some(pc) = self.s.pc.as_mut() {
                    pc.tool = sarg.to_string();
                }
            }
            "pcbr" => {
                // the slider's steps are in the cells of the old grid: the same size on the map on the finer one
                if let Some(pc) = self.s.pc.as_mut() {
                    pc.br = a as f32 * crate::world::LIN_K as f32 / 2.0;
                }
            }
            "pcall" => self.s.pc_all(a != 0),
            "pcitem" => self.s.pc_item(match a { 0 => "new", 2 => "buf", _ => "add" }, sarg, b),
            "pcdel" => {
                if a == -1 {
                    self.s.pc_puppet(false);
                } else if a == -2 {
                    self.s.pc_rep(0, 6);
                } else if a >= 0 {
                    self.s.pc_del(a as usize);
                }
            }
            "pcpup" => self.s.pc_puppet(a != 0),
            // the turn-based conference: end the turn, propose white peace
            "pcturn" => self.s.pc_turn(),
            // a demand turned down (the enemy's) or withdrawn (the player's own), by its id
            "pcreject" => self.s.pc_reject(a as u32),
            "pcwithdraw" => self.s.pc_withdraw(a as u32),
            "pcwhite" => {
                self.s.pc_white();
                self.own_seen = 0;
            }
            "pcrep" => self.s.pc_rep(a, b),
            "incinfo" => return self.inc_json(),
            "state" => return self.state_json(),
            // budget: "btax" k ±1 (half a point), "bspend" k ±1 (a tenth of a point), "bborrow", "brepay"
            // research: "rpri" branch ±1 (priority 0..3)
            "rpri" => self.s.research_cmd(a as usize, b),
            // "rfocus" branch direction (0 automatic)
            "rfocus" => self.s.research_focus(a as usize, b),
            // "rstart" / "rstop" branch direction: a research project
            "rstart" => self.s.research_start(a as usize, b as usize),
            "rstop" => self.s.research_stop(a as usize, b as usize),
            // the card of one technology: "rinfo" branch, direction*1000+step
            "rinfo" => return self.research_info(a as usize, (b / 1000) as usize, (b % 1000) as usize),
            "btax" => self.s.budget_cmd("tax", a, b),
            "bspend" => self.s.budget_cmd("spend", a, b),
            "bborrow" => self.s.budget_cmd("borrow", 0, 0),
            "brepay" => self.s.budget_cmd("repay", 0, 0),
            "bpreset" => self.s.budget_cmd("preset", a, 0),
            "btaxset" => self.s.budget_cmd("taxset", a, b),
            "bspendset" => self.s.budget_cmd("spendset", a, b),
            // social policy: "bsoc" k value×10 (econ.rs "soc")
            "bsoc" => self.s.budget_cmd("soc", a, b),
            // debt: amount in tenths of a % of GDP, term in years; a third value comes in the string
            "bdom" => self.s.budget_cmd3("dom", 0, a, b),
            "beuro" => self.s.budget_cmd3("euro", 0, a, b),
            "bimf" => self.s.budget_cmd3("imf", 0, a, b),
            "bcountry" => self.s.budget_cmd3("country", a, b, sarg.parse().unwrap_or(10)),
            "bcoll" => self.s.budget_cmd3("coll", a, b, sarg.parse().unwrap_or(0)),
            // a loan against a region: "bpledge" region, term, "lender,amount (tenths of a % of GDP)"
            "bpledge" => {
                let mut it = sarg.split(',').map(|x| x.trim().parse::<i64>().unwrap_or(0));
                let (l, v) = (it.next().unwrap_or(-1), it.next().unwrap_or(0));
                if l >= 0 {
                    self.s.pledge_loan(a as usize, l as u16, v, b);
                }
            }
            // what a region holds, for the pledge map: "pledgeinfo" region
            "pledgeinfo" => {
                let r = a as usize;
                let s = &self.s;
                if r >= s.g.owner.len() {
                    return "{}".into();
                }
                let busy = s.bud(s.g.player).map_or(false, |b| b.loans.iter().any(|l| l.region == r as i64)) || s.g.conc.iter().any(|c| c[0] == r as i64);
                return json!({"name":s.rn[r],"pop":fmt_n(s.g.pop[r]),"gdp":format!("${}", fmt(s.g.gdp[r])),"rent":format!("${}", fmt(s.g.rva.get(r).copied().unwrap_or(0.0) * 0.5)),
                    "income":format!("${} в год", fmt(s.pledge_income(r))),"limit":format!("${}", fmt(s.pledge_limit(r))),"limv":s.pledge_limit(r),"busy":busy,
                    "res":self.reserves_json(r),"deps":self.deposits_json(r)}).to_string();
            }
            "brepayloan" => self.s.budget_cmd("repayloan", a, 0),
            "bdefault" => self.s.budget_cmd("default", a, 0),
            "pcsign" => {
                self.s.pc_sign();
                self.own_seen = 0;
            }
            "pcclose" => self.s.pc_close(),
            "wars" => return self.wars_json(),
            // automatic test of the computer nations: optionally start a war "a,b" (iso codes), run `a` game
            // hours, report what the AI armies did
            "aitest" => {
                if !sarg.is_empty() {
                    let i: Vec<u16> = sarg.split(',').filter_map(|x| self.w.nations.iter().position(|n| n.iso == x).map(|i| i as u16)).collect();
                    if i.len() == 2 && !self.s.at_war(i[0], i[1]) {
                        self.s.declare_ai_war(i[0], i[1]);
                    }
                }
                for _ in 0..a.max(0) {
                    self.hour_tick();
                }
                let s = &self.s;
                let p = s.g.player;
                let ai_divs = s.g.divs.iter().filter(|d| d.o != p).count();
                let nats: std::collections::HashSet<u16> = s.g.divs.iter().filter(|d| d.o != p).map(|d| d.o).collect();
                let ai_fronts = s.g.fronts.iter().filter(|f| f.o != p).count();
                let execs = s.g.fronts.iter().filter(|f| f.o != p && f.exec).count();
                let lines = s.g.fronts.iter().filter(|f| f.o != p && f.t.is_none()).count();
                let st = s.ai.st;
                let peace = s.g.log.iter().filter(|l| l.contains("Мир:") || l.contains("Белый мир") || l.contains("присоединяет:")).count();
                let wars = s.g.ai_war.len();
                return json!({"divs":ai_divs,"nations":nats.len(),"fronts":ai_fronts,"exec":execs,"lines":lines,"wars":wars,"peace_log":peace,
                  "offensives":st[0],"pincers":st[1],"called_off":st[2],"killed":st[3],"pocketed":st[4],"pulled_back":st[5],"counter":st[6],"spear":st[7],"fallback":st[8],
                  "date":s.date_str(),"log":s.g.log.iter().take(12).cloned().collect::<Vec<_>>()}).to_string();
            }
            "fdel" | "fplan" => {
                if let Some(fi) = self.sel_front.and_then(|id| self.front_idx(id)) {
                    if c == "fdel" {
                        self.s.delete_front(fi);
                        self.sel_front = None;
                    } else {
                        self.s.cancel_plan(fi);
                    }
                }
            }
            "fsel" => self.sel_front = None,
            // select the first front (used by the automatic UI test)
            "fpick" => {
                let p = self.s.g.player;
                self.sel_front = self.s.g.fronts.iter().find(|f| f.o == p).map(|f| f.id)
            }
            "stop" => {
                self.s.stop_selected();
                self.sel_front = None;
            }
            _ => {}
        }
        "{}".into()
    }
    pub fn g_plan(&mut self, fi: usize, p: Vec<[f32; 2]>) {
        self.s.g.fronts[fi].plan = Some(p);
        self.s.g.fronts[fi].exec = false;
    }
    // dragging an end of the selected front: shortens or lengthens it
    fn handle_touch(&mut self, phase: i32, x: f32, y: f32) -> bool {
        let q = self.to_map(x, y);
        match phase {
            0 => {
                let fid = match self.sel_front {
                    Some(f) => f,
                    None => return false,
                };
                let fi = match self.front_idx(fid) {
                    Some(i) => i,
                    None => return false,
                };
                let f = &self.s.g.fronts[fi];
                if f.exec || f.line.len() < 2 {
                    return false;
                }
                let ends = [f.line[0], f.line[f.line.len() - 1]];
                let lim = 26.0 * self.dpr;
                let mut hit = None;
                for (e, p) in ends.iter().enumerate() {
                    let sp = self.scr_near(*p, x);
                    if (sp[0] - x).hypot(sp[1] - y) < lim {
                        hit = Some(e);
                    }
                }
                match hit {
                    Some(e) => {
                        let line = self.s.g.fronts[fi].line.clone();
                        self.hdrag = Some((fid, e, line));
                        true
                    }
                    None => false,
                }
            }
            1 | 2 => {
                let (fid, e, orig) = match self.hdrag.clone() {
                    Some(h) => h,
                    None => return false,
                };
                let fi = match self.front_idx(fid) {
                    Some(i) => i,
                    None => {
                        self.hdrag = None;
                        return true;
                    }
                };
                if let Some(t) = self.s.g.fronts[fi].t {
                    // border front: the end snaps to the nearest point of the whole border with the enemy
                    if let Some((pts, _)) = self.s.front_geom(t) {
                        let mut b = (pts[0], f32::MAX);
                        for p in &pts {
                            let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
                            if d < b.1 {
                                b = (*p, d);
                            }
                        }
                        let mut ends = self.s.g.fronts[fi].ends.unwrap_or([orig[0], orig[orig.len() - 1]]);
                        ends[e] = b.0;
                        self.s.g.fronts[fi].ends = Some(ends);
                        self.s.front_upd(fi);
                    }
                } else {
                    // drawn front: cut back along the line, or extend it to the finger
                    let mut b = (0usize, f32::MAX);
                    for (i, p) in orig.iter().enumerate() {
                        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
                        if d < b.1 {
                            b = (i, d);
                        }
                    }
                    let mut l = if b.1 < 1.5 {
                        if e == 0 { orig[b.0..].to_vec() } else { orig[..=b.0].to_vec() }
                    } else if e == 0 {
                        let mut v = vec![q];
                        v.extend_from_slice(&orig);
                        v
                    } else {
                        let mut v = orig.clone();
                        v.push(q);
                        v
                    };
                    if l.len() < 2 {
                        l = if e == 0 { vec![q, orig[orig.len() - 1]] } else { vec![orig[0], q] };
                    }
                    self.s.g.fronts[fi].line = l;
                }
                if phase == 2 {
                    self.hdrag = None;
                    let ds = self.s.plan_divs(&self.s.g.fronts[fi]);
                    if self.s.g.fronts[fi].t.is_some() {
                        for &d in &ds {
                            self.s.g.divs[d].cv = None;
                        }
                        self.s.g.fronts[fi].cv_s = 0;
                        self.s.cover_front(fi, true);
                    } else {
                        let l = self.s.g.fronts[fi].line.clone();
                        self.s.send_along(&ds, &l);
                    }
                    self.ui_ver += 1;
                }
                true
            }
            _ => false,
        }
    }
    fn after_start(&mut self) {
        self.started = true;
        self.zt = ZoneTex::default();
        self.s.zone_full = true;
        self.own_seen = 0;
        self.s.lbl_dirty = true;
        self.close_panel();
        self.draw = None;
        self.drawp.clear();
        self.s.sels.clear();
        self.s.sel_div = None;
    }

    // drawing mode (front/plan/spear) touch stream; returns true if consumed
    pub fn draw_touch(&mut self, phase: i32, x: f32, y: f32) -> bool {
        if self.draw.is_none() {
            return self.handle_touch(phase, x, y);
        }
        let q = self.to_map(x, y);
        match phase {
            0 => {
                self.draw_dn = [x, y];
                self.drawp = vec![q];
            }
            1 => {
                if let Some(l) = self.drawp.last().copied() {
                    let mut xx = q[0];
                    while xx - l[0] > MW / 2.0 {
                        xx -= MW;
                    }
                    while xx - l[0] < -MW / 2.0 {
                        xx += MW;
                    }
                    if (xx - l[0]).hypot(q[1] - l[1]) * self.kk() > 8.0 * self.dpr {
                        self.drawp.push([xx, q[1]]);
                    }
                }
            }
            _ => {
                let p = std::mem::take(&mut self.drawp);
                let m = self.draw.take().unwrap();
                self.ui_ver += 1;
                if m == "front" && (x - self.draw_dn[0]).hypot(y - self.draw_dn[1]) < 12.0 * self.dpr {
                    self.s.front_on_nation(q[0], q[1]);
                    return true;
                }
                if p.len() < 2 {
                    return true;
                }
                match m.as_str() {
                    "front" => self.s.make_front(p, None),
                    _ => self.s.make_plan(p),
                }
            }
        }
        true
    }
    // peace conference touch (brush); returns true if consumed
    pub fn pc_touch(&mut self, phase: i32, x: f32, y: f32) -> bool {
        let pc = match self.s.pc.as_ref() {
            Some(p) => p,
            None => return false,
        };
        if pc.tool == "pan" || pc.inc.is_some() {
            return false;
        }
        let k = pc.cam[2];
        let mx = (x - pc.cam[0]) / k;
        let my = (y - pc.cam[1]) / k;
        self.s.pc_stroke(phase, mx * GW as f32 / MW, my * GH as f32 / MH);
        if phase == 2 {
            self.ui_ver += 1;
        }
        true
    }
    pub fn pc_set_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.pc_rect = [x, y, w, h];
        if let Some(pc) = self.s.pc.as_mut() {
            if !pc.cam_init && w > 10.0 {
                let b = pc.bbox;
                let pad = 0.15 * (b[2] - b[0]).max((b[3] - b[1]) * 2.0);
                let k = (w / (b[2] - b[0] + 2.0 * pad)).min(h / (b[3] - b[1] + 2.0 * pad));
                pc.cam = [x + w / 2.0 - k * (b[0] + b[2]) / 2.0, y + h / 2.0 - k * (b[1] + b[3]) / 2.0, k];
                pc.cam_init = true;
            }
        }
    }

    // ---------------- simulation ----------------
    fn pf(&mut self, k: &'static str, dt: f64) {
        *self.pf_acc.entry(k).or_insert(0.0) += dt;
    }
    pub fn hour_tick(&mut self) -> bool {
        let clock = self.clock;
        for d in self.s.g.divs.iter_mut() {
            d.ox = d.x;
            d.oy = d.y;
        }
        let t0 = clock();
        let mv = self.s.hour_step(&mut |k, dt| *self.pf_acc.entry(k).or_insert(0.0) += dt, &clock);
        self.pf_ticks += 1;
        self.pf("всего", clock() - t0);
        mv
    }
    pub fn step(&mut self, now: f64) {
        let clock = self.clock;
        let dt = if self.last_ms > 0.0 { ((now - self.last_ms) / 1000.0).min(1.0).max(0.0) } else { 0.0 };
        self.last_ms = now;
        self.s.now_ms = now;
        // camera animation
        if let Some((a, b, t0, dur)) = self.anim {
            let t = ((now - t0) / dur).clamp(0.0, 1.0) as f32;
            let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
            // interpolate in log-zoom around screen centre
            let (cx, cy) = (self.sw / 2.0, self.sh / 2.0);
            let ma = [(cx - a.x) / a.k, (cy - a.y) / a.k];
            let mb = [(cx - b.x) / b.k, (cy - b.y) / b.k];
            let mut dmx = mb[0] - ma[0];
            let period = MW * self.s0();
            while dmx > period / 2.0 {
                dmx -= period;
            }
            while dmx < -period / 2.0 {
                dmx += period;
            }
            let k = (a.k.ln() + (b.k.ln() - a.k.ln()) * e).exp();
            let m = [ma[0] + dmx * e, ma[1] + (mb[1] - ma[1]) * e];
            self.cam = self.constrain(Cam { x: cx - m[0] * k, y: cy - m[1] * k, k });
            if t >= 1.0 {
                self.anim = None;
            }
        }
        if !self.started {
            return;
        }
        if self.s.pc.is_none() && !self.paused && self.s.speed > 0 {
            // backlog kept for at most half a second of game time (more would only make the clock jump)
            let want = dt * SPEEDS[self.s.speed] * 24.0;
            self.s.h_acc = (self.s.h_acc + want).min((SPEEDS[self.s.speed] * 12.0).max(2.0));
            let tb0 = clock();
            let mut n = 0;
            let fms = dt * 1000.0;
            if fms > 18.0 {
                self.tick_budget = (self.tick_budget * 0.8).max(2.0);
            } else if fms < 16.0 {
                self.tick_budget = (self.tick_budget + 0.25).min(9.0);
            }
            // the adaptive budget only trims what the picture needs; each speed keeps a floor of sim time per
            // frame, so a slow phone runs at fewer fps instead of the game clock crawling
            let budget = self.tick_budget.max(TICK_FLOOR[self.s.speed]);
            while self.s.h_acc >= 1.0 && n < 480 && (n < 1 || clock() - tb0 < budget) {
                self.s.h_acc -= 1.0;
                n += 1;
                self.hour_tick();
            }
            if self.s.hmv && now - self.s.sm_t > 250.0 {
                self.s.sm_t = now;
                self.s.hmv = false;
                let b = std::mem::take(&mut self.s.dbl);
                self.s.osq.extend(b);
            }
            if !self.s.osq.is_empty() {
                let t0 = clock();
                while !self.s.osq.is_empty() && clock() - t0 < 3.0 {
                    let (b, o) = self.s.osq.remove(0);
                    self.s.occ_smooth_box(o, b);
                }
                self.pf("сглаживание", clock() - t0);
            }
            self.s.divf = self.s.h_acc.min(1.0) as f32;
        }
        // queued marches to front posts: while the clock runs every game hour works some off (sim time comes
        // first on a slow phone); on pause they are routed here, a few per frame, so a front laid out on pause
        // starts moving at once when the clock runs
        let running = !self.paused && self.s.speed > 0;
        if self.started && self.s.pc.is_none() && !running && !self.s.rq.is_empty() {
            let t0 = clock();
            self.s.route_queue(5.0, &clock);
            self.pf("маршруты", clock() - t0);
        }
        // smooth on-screen motion: ease each division's drawn position toward its interpolated sim position,
        // so uneven numbers of hour ticks per frame never show as jerks
        {
            let divf = self.s.divf;
            let a = 1.0 - (-(dt as f32) * 14.0).exp();
            for d in self.s.g.divs.iter_mut() {
                let t = if d.ox != 0.0 && (d.x - d.ox).abs() < MW / 2.0 { [d.ox + (d.x - d.ox) * divf, d.oy + (d.y - d.oy) * divf] } else { [d.x, d.y] };
                if (d.vx == 0.0 && d.vy == 0.0) || (t[0] - d.vx).abs() > 6.0 || (t[1] - d.vy).abs() > 6.0 {
                    d.vx = t[0];
                    d.vy = t[1];
                } else {
                    d.vx += (t[0] - d.vx) * a;
                    d.vy += (t[1] - d.vy) * a;
                }
            }
        }
        if !self.s.anq.is_empty() && now - self.pk_t > 16.0 {
            self.pk_t = now;
            self.s.step_pockets();
        }
        if self.s.zone_full {
            self.s.zone_full = false;
            let mut zt = std::mem::take(&mut self.zt);
            self.s.zone_flush(&mut zt, true, 0.0, &clock);
            self.s.anx_lines(&mut zt);
            zt.anx_t = now;
            self.zt = zt;
            self.z_flush_t = now;
        } else if !self.s.chr.is_empty() && now - self.z_flush_t > 15.0 {
            // captured land shows up every frame in small portions (smooth, no jumps)
            self.z_flush_t = now;
            let t0 = clock();
            let mut zt = std::mem::take(&mut self.zt);
            self.s.zone_flush(&mut zt, false, 2.5, &clock);
            if now - zt.anx_t > 6000.0 {
                zt.anx_t = now;
                self.s.anx_lines(&mut zt);
            }
            self.zt = zt;
            self.pf("карта", clock() - t0);
        }
        // front lines follow captures in real time (not only on the 6-hour cover pass)
        if now - self.fl_t > 350.0 {
            self.fl_t = now;
            let t0 = clock();
            let p = self.s.g.player;
            for fi in 0..self.s.g.fronts.len() {
                if self.s.g.fronts[fi].o == p && self.s.g.fronts[fi].t.is_some() && self.s.g.fronts[fi].v != self.s.ctl_ver {
                    self.s.front_upd(fi);
                    break; // one front per pass keeps the cost per frame small
                }
            }
            self.pf("линия фронта", clock() - t0);
        }
        // zone border lines (against land held by others), refreshed a few times a second
        if !self.zt.cutq.is_empty() && now - self.cut_t > 300.0 {
            self.cut_t = now;
            let t0 = clock();
            let mut zt = std::mem::take(&mut self.zt);
            self.s.cut_flush(&mut zt, 3.0, &clock);
            self.zt = zt;
            self.pf("границы зон", clock() - t0);
        }
        if self.s.dirty_ui {
            self.s.dirty_ui = false;
            self.ui_ver += 1;
        }
    }

    // ---------------- rendering ----------------
    pub fn upload(&mut self) {
        if self.r.is_none() {
            return;
        }
        let pcx = self.s.pc.as_ref().map(|p| p.x);
        let mode = self.mode_now();
        let key = self.s.own_ver.wrapping_add(if pcx.is_some() { 7919 } else { 0 }).wrapping_add(mode as u64 * 104729);
        // GDP, population and UN modes: a colour per province, no occupation hatching
        let rcol = if self.own_seen != key { self.region_mode_cols() } else { None };
        if mode == crate::mapmode::TERRAIN {
            self.ensure_mode_ter();
        }
        let r = self.r.as_mut().unwrap();
        r.mode = mode as i32;
        if self.own_seen != key {
            self.own_seen = key;
            let n = self.w.nreg();
            let mut col = vec![0u8; TW * r.th * 4];
            let mut own = vec![0u32; TW * r.th * 4];
            let started = self.started;
            let me = self.s.g.player;
            // colours and war flags once per nation (not per province)
            let ncol: Vec<[u8; 3]> = self.w.nations.iter().enumerate().map(|(o, nd)| nat_color(o, &nd.iso, &nd.e)).collect();
            let nwar: Vec<bool> = (0..self.w.nations.len()).map(|o| started && self.s.g.war.contains(&(o as u16))).collect();
            for i in 0..n {
                let mut o = if started { self.s.g.owner[i] } else { self.w.regions[i].nat };
                // occupied sliver: drawn in the occupier's colour, hatched (alpha flag 200)
                let socc = if started { self.s.g.socc.get(&(i as u32)).copied() } else { None };
                if let Some(oc) = socc {
                    o = oc;
                }
                let c = ncol[o as usize];
                let a = match pcx {
                    Some(x) => {
                        if o == me || o == x {
                            // an occupied sliver is still only occupied: hatched, not drawn as our land
                            if socc.is_some() {
                                200
                            } else {
                                255
                            }
                        } else {
                            0
                        }
                    }
                    None => {
                        if socc.is_some() {
                            200
                        } else {
                            255
                        }
                    }
                };
                let (c, a) = match &rcol {
                    Some(rc) => (rc[i], 255),
                    None => (c, a),
                };
                col[4 * i..4 * i + 4].copy_from_slice(&[c[0], c[1], c[2], a]);
                own[4 * i] = o as u32;
                own[4 * i + 1] = nwar[o as usize] as u32;
                own[4 * i + 2] = if started { self.s.g.rg.get(&(i as u32)).copied().unwrap_or(0) } else { 0 };
            }
            unsafe { r.upload_regions(&col, &own) };
        }
        if !self.zt.dirty.is_empty() || self.zt.full {
            let zh = (self.s.g.zones.len() + 1 + TW - 1) / TW;
            let zh = zh.max(1);
            let mut inf = vec![0u32; TW * zh * 4];
            for (i, z) in self.s.g.zones.iter().enumerate() {
                let nd = &self.w.nations[z.o as usize];
                let c = if z.k == 'b' { [196u8, 202, 214] } else { nat_color(z.o as usize, &nd.iso, &nd.e) };
                let q = 4 * (i + 1);
                inf[q] = z.r;
                inf[q + 1] = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
                inf[q + 2] = z.o as u32;
                inf[q + 3] = z.g | if z.k == 'o' || z.k == 'b' { 0x80000000 } else { 0 };
            }
            unsafe { r.upload_zones(&self.zt.zid, &self.zt.ff, &self.zt.dirty, self.zt.full, &inf, zh) };
            r.zon = self.s.g.zones.iter().any(|z| z.c > 0);
            self.zt.dirty.clear();
            self.zt.full = false;
        }
        if self.anx_seen != self.zt.anx_ver {
            unsafe { r.set_anx(&self.zt.anx_segs) };
            self.anx_seen = self.zt.anx_ver;
        }
    }

    pub fn frame(&mut self, now: f64) {
        let clock = self.clock;
        self.pf_frames += 1;
        if now - self.pf_t0 >= 1000.0 {
            let el = (now - self.pf_t0) / 1000.0;
            let mut out = vec![("fps".to_string(), self.pf_frames as f64 / el), ("tps".to_string(), self.pf_ticks as f64 / el)];
            let mut keys: Vec<_> = self.pf_acc.iter().map(|(k, v)| (k.to_string(), *v / self.pf_frames.max(1) as f64)).collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            out.extend(keys);
            self.prof = out;
            self.pf_acc.clear();
            self.pf_frames = 0;
            self.pf_ticks = 0;
            self.pf_t0 = now;
        }
        self.step(now);
        if self.r.is_none() {
            return;
        }
        if self.s.lbl_dirty && now - self.lbl_t > 300.0 {
            self.lbl_t = now;
            self.s.lbl_dirty = false;
            let owners: Vec<u16> = if self.started { self.s.g.owner.clone() } else { self.w.regions.iter().map(|r| r.nat).collect() };
            let tl = clock();
            self.lbl.compute(&self.s, &self.at, &owners);
            self.pf("подписи", clock() - tl);
        }
        let tu = clock();
        self.upload();
        self.pf("загрузка", clock() - tu);
        let t0 = clock();
        let post = self.post_begin();
        if self.globe_on {
            self.render_globe(now);
        } else if self.s.pc.is_some() {
            self.render_pc();
        } else {
            self.render_main();
        }
        if post {
            self.post_end();
        }
        self.pf("рендер", clock() - t0);
    }

    fn view(&self, ox: f32, oy: f32, kd: f32) -> View {
        View { res: [self.sw, self.sh], kd, off: [ox, oy], vx0: -ox / kd, vx1: (self.sw - ox) / kd, vy0: -oy / kd, vy1: (self.sh - oy) / kd }
    }
    fn render_main(&mut self) {
        let k = self.cam.k;
        let kd = self.kk();
        let ww = MW * kd;
        let li = self.lod_for(k);
        let conq = self.started && (0..self.w.nreg()).any(|r| self.s.g.owner[r] != self.w.regions[r].nat);
        self.det_update();
        self.bld_update();
        {
            let r = self.r.as_ref().unwrap();
            let gl = &r.gl;
            unsafe {
                gl.viewport(0, 0, self.sw as i32, self.sh as i32);
                gl.clear_color(0.05, 0.2, 0.35, 1.0);
                gl.clear_stencil(0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            }
        }
        let cached = self.map_cached(k, kd, li, conq);
        if !cached {
            let r = self.r.as_ref().unwrap();
            let mut c = 0;
            while self.cam.x + c as f32 * ww < self.sw {
                let ox = self.cam.x + c as f32 * ww;
                c += 1;
                if ox + ww < 0.0 {
                    continue;
                }
                let v = self.view(ox, self.cam.y, kd);
                unsafe {
                    r.gl.clear(glow::STENCIL_BUFFER_BIT);
                    r.draw_map(&v, k, self.dpr, li, conq, false, 0.88);
                }
            }
        }
        let mut c = 0;
        while self.cam.x + c as f32 * ww < self.sw {
            let ox = self.cam.x + c as f32 * ww;
            c += 1;
            if ox + ww < 0.0 {
                continue;
            }
            let v = self.view(ox, self.cam.y, kd);
            if !cached {
                self.draw_relief(&v, k);
            }
        }
        // terrain right on the countries (under the buildings and the roads)
        if self.mode_now() <= crate::mapmode::TERRAIN {
            self.draw_terrain(k, kd);
        }
        let mut c = 0;
        while self.cam.x + c as f32 * ww < self.sw {
            let ox = self.cam.x + c as f32 * ww;
            c += 1;
            if ox + ww < 0.0 {
                continue;
            }
            self.draw_buildings(ox, kd);
            self.draw_detail(ox, kd);
        }
        self.batch.clear();
        let mut c = 0;
        while self.cam.x + c as f32 * ww < self.sw {
            let ox = self.cam.x + c as f32 * ww;
            c += 1;
            if ox + ww < 0.0 {
                continue;
            }
            self.overlay(ox, kd);
        }
        self.overlay_screen();
        self.flush_batch();
    }
    fn flush_batch(&mut self) {
        let r = self.r.as_ref().unwrap();
        if self.at.full || self.atlas_gen != self.at.gen {
            unsafe { r.upload_atlas(crate::batch::AW, crate::batch::AH, &self.at.px, true, [0, 0, 0, 0]) };
            self.at.full = false;
            self.at.dirty = None;
            self.atlas_gen = self.at.gen;
        } else if let Some(d) = self.at.dirty.take() {
            unsafe { r.upload_atlas(crate::batch::AW, crate::batch::AH, &self.at.px, false, d) };
        }
        unsafe { r.draw_overlay([self.sw, self.sh], &self.batch.v) };
    }

    fn m2s(&self, p: [f32; 2], ox: f32, kd: f32) -> [f32; 2] {
        [(p[0] as f64 * kd as f64 + ox as f64) as f32, (p[1] as f64 * kd as f64 + self.cam.y as f64) as f32]
    }
    fn outline_region(&mut self, r: usize, ox: f32, kd: f32, w: f32, c: Col) {
        let li = self.lod_for(self.cam.k);
        let shapes = self.w.lods[li].shapes[r].clone();
        for poly in &shapes {
            for ring in poly {
                for &ai in ring {
                    let a = crate::topo::arc_index(ai);
                    let f = &self.w.lods[li].arcs[a];
                    let pts: Vec<[f32; 2]> = f.iter().map(|p| [(p[0] as f64 * kd as f64 + ox as f64) as f32, (p[1] as f64 * kd as f64 + self.cam.y as f64) as f32]).collect();
                    for j in 1..pts.len() {
                        if crate::world::World::edge_like(f[j - 1], f[j]) {
                            continue;
                        }
                        self.batch.line(pts[j - 1], pts[j], w, c);
                    }
                }
            }
        }
    }
    fn overlay(&mut self, ox: f32, kd: f32) {
        let dpr = self.dpr;
        let k = self.cam.k;
        // water selection
        if let Some((lake, i)) = self.sel_w {
            if lake {
                let name = self.w.lakes[i].name.clone();
                for l in self.w.lakes.iter().filter(|l| l.name == name) {
                    for ring in &l.rings {
                        let p: Vec<[f32; 2]> = ring.iter().map(|q| [(q[0] as f64 * kd as f64 + ox as f64) as f32, (q[1] as f64 * kd as f64 + self.cam.y as f64) as f32]).collect();
                        self.batch.dashed(&p, 2.5 * dpr, rgba(127, 208, 255, 1.0), 6.0 * dpr, 4.0 * dpr);
                    }
                }
            } else {
                let name = self.w.rivers[i].name.clone();
                let lines: Vec<Vec<[f32; 2]>> = self.w.rivers.iter().filter(|v| v.name == name).flat_map(|v| v.lines.clone()).collect();
                for l in lines {
                    let p: Vec<[f32; 2]> = l.iter().map(|q| [(q[0] as f64 * kd as f64 + ox as f64) as f32, (q[1] as f64 * kd as f64 + self.cam.y as f64) as f32]).collect();
                    self.batch.polyline(&p, 4.0 * dpr, rgba(127, 208, 255, 0.9));
                }
            }
        }
        if self.sel_sea >= 0 {
            let oi = self.w.seas[self.sel_sea as usize].outline;
            let segs = self.w.sea_ol[oi].clone();
            for s in segs {
                let a = [(s[0] as f64 * kd as f64 + ox as f64) as f32, (s[1] as f64 * kd as f64 + self.cam.y as f64) as f32];
                let b = [(s[2] as f64 * kd as f64 + ox as f64) as f32, (s[3] as f64 * kd as f64 + self.cam.y as f64) as f32];
                self.batch.line(a, b, 2.0 * dpr, rgba(127, 208, 255, 1.0));
            }
        }

        if self.started {

        }
        self.city_boxes.clear();
        self.draw_cities(ox, kd);
        self.draw_places(ox, kd);
        if k >= 1.6 {
            let canals: Vec<Vec<[f32; 2]>> = self.w.rivers.iter().filter(|v| v.canal).map(|v| v.lines[0].clone()).collect();
            for l in canals {
                let p: Vec<[f32; 2]> = l.iter().map(|q| self.m2s(*q, ox, kd)).collect();
                self.batch.polyline(&p, 3.2 * dpr, rgba(0, 0, 0, 0.6));
                self.batch.polyline(&p, 1.8 * dpr, rgba(61, 143, 214, 1.0));
            }
        }
        if self.started {
            // borders of occupied/annexed zones against land held by others
            let (vx0, vx1, vy0, vy1) = (-ox / kd, (self.sw - ox) / kd, -self.cam.y / kd, (self.sh - self.cam.y) / kd);
            let cuts: Vec<Vec<f32>> = self.zt.cut.values().map(|v| v.1.clone()).collect();
            for segs in cuts {
                for c in segs.chunks(4) {
                    if (c[0] < vx0 && c[2] < vx0) || (c[0] > vx1 && c[2] > vx1) || (c[1] < vy0 && c[3] < vy0) || (c[1] > vy1 && c[3] > vy1) {
                        continue;
                    }
                    self.batch.line(self.m2s([c[0], c[1]], ox, kd), self.m2s([c[2], c[3]], ox, kd), 1.4 * dpr, rgba(0, 0, 0, 0.85));
                }
            }
            self.draw_fronts(ox, kd);
            // selection on top of front lines, so every edge of the selected area is visible
            if let Some(sz) = self.sel_z {
                self.draw_sel(sz, ox, kd);
            }
        }
        if self.sel >= 0 && self.sel_z.is_none() {
            self.outline_region(self.sel as usize, ox, kd, 2.5 * dpr, rgba(255, 216, 74, 1.0));
        }
        if self.started {
            if self.debug {
                self.draw_plan_dbg(ox, kd);
                self.draw_cover_dbg(ox, kd);
            }
            self.draw_kessels(ox, kd, false);
            self.draw_divs(ox, kd);
            self.draw_kessels(ox, kd, true);
        }
        self.draw_labels(ox, kd);
    }
    fn overlay_screen(&mut self) {
        if !self.debug || !self.started {
            return;
        }
        let dpr = self.dpr;
        let mut y = 150.0 * dpr;
        let prof = self.prof.clone();
        self.batch.rect(6.0 * dpr, y - 12.0 * dpr, 230.0 * dpr, 14.0 * dpr * (prof.len() as f32 + 1.0), rgba(0, 0, 0, 0.55));
        for (k, v) in prof {
            let s = if k == "fps" || k == "tps" { format!("{}: {:.0}", k, v) } else { format!("{}: {:.2} мс/кадр", k, v) };
            self.batch.text(&mut self.at, 0, &s, 10.0 * dpr, y - 4.0 * dpr, 11.0 * dpr, rgba(150, 255, 150, 1.0), None, 0);
            y += 14.0 * dpr;
        }
        let h = self.s.g.hour;
        let s = format!("тик {} ({} д {} ч)", h, h / 24, h % 24);
        self.batch.text(&mut self.at, 0, &s, 10.0 * dpr, 76.0 * dpr, 11.0 * dpr, rgba(255, 255, 255, 1.0), Some(rgba(0, 0, 0, 0.6)), 0);
    }
    fn draw_sel(&mut self, sz: SelZ, ox: f32, kd: f32) {
        let key = (self.s.ctl_ver, (sz.r as u64) << 32 | (sz.z as u64) << 16 | sz.g as u64);
        let segs = match &self.sel_cache {
            Some((v, kk, s)) if *v == key.0 && *kk == key.1 => s.clone(),
            _ => {
                let mut out: Vec<[f32; 4]> = Vec::new();
                let mut add = |s: &Sim, r: u32, test: &dyn Fn(usize) -> bool| {
                    let reg = &s.w.reg;
                    let r1 = (r + 1) as u16;
                    let l = s.mask_lines(r, &|k| reg[k] == r1 && test(k));
                    for c in l.chunks(4) {
                        out.push([c[0], c[1], c[2], c[3]]);
                    }
                };
                let s = &self.s;
                if sz.g != 0 {
                    for (id, z) in s.g.zones.iter().enumerate() {
                        if z.g == sz.g && z.c > 0 {
                            let idd = (id + 1) as u16;
                            add(s, z.r, &|k| s.ctl[k] == idd);
                        }
                    }
                    for (&r, &g) in &s.g.rg {
                        if g == sz.g && s.g.owner[r as usize] == s.g.player {
                            // only the part the owner really controls (no foreign zone on it)
                            add(s, r, &|k| s.ctl[k] == 0);
                        }
                    }
                } else if sz.z != 0 {
                    add(s, sz.r, &|k| s.ctl[k] == sz.z);
                } else {
                    add(s, sz.r, &|k| s.ctl[k] == 0);
                }
                self.sel_cache = Some((key.0, key.1, out.clone()));
                out
            }
        };
        let dpr = self.dpr;
        for s in segs {
            self.batch.line(self.m2s([s[0], s[1]], ox, kd), self.m2s([s[2], s[3]], ox, kd), 4.0 * dpr, rgba(255, 216, 74, 1.0));
        }
    }
    fn draw_cities(&mut self, ox: f32, kd: f32) {
        let k = self.cam.k;
        if k < 2.5 {
            return;
        }
        let dpr = self.dpr;
        let all = k >= 5.0;
        let (vx0, vx1, vy0, vy1) = (-ox / kd - 5.0, (self.sw - ox) / kd + 5.0, -self.cam.y / kd - 5.0, (self.sh - self.cam.y) / kd + 5.0);
        if self.started {
            self.s.cap_update();
        }
        let mut taken: Vec<[f32; 4]> = Vec::new();
        let n = self.w.cities.len();
        let w = self.w.clone();
        for i in 0..n {
            let c = &w.cities[i];
            let (cp, hidden) = if self.started && i < self.s.caps.len() {
                let st = &self.s.caps[i];
                (st.cap, !st.cap && c.cap && st.ctl == -2)
            } else {
                (c.cap, false)
            };
            if hidden || (!cp && !all) {
                continue;
            }
            if c.x < vx0 || c.x > vx1 || c.y < vy0 || c.y > vy1 {
                continue;
            }
            let x = (c.x as f64 * kd as f64 + ox as f64) as f32;
            let y = (c.y as f64 * kd as f64 + self.cam.y as f64) as f32;
            let tw = (c.name.chars().count() as f32 * 5.6 + 10.0) * dpr;
            let bx = [x - 6.0 * dpr, y - 7.0 * dpr, x + tw, y + 7.0 * dpr];
            if taken.iter().any(|b| bx[0] < b[2] && bx[2] > b[0] && bx[1] < b[3] && bx[3] > b[1]) {
                continue;
            }
            taken.push(bx);
            self.city_boxes.push(bx);
            if cp {
                self.batch.star([x, y], 6.5 * dpr, rgba(0, 0, 0, 0.6));
                self.batch.star([x, y], 5.5 * dpr, rgba(242, 193, 78, 1.0));
            } else {
                self.batch.circle([x, y], 3.0 * dpr, rgba(0, 0, 0, 0.6), 8);
                self.batch.circle([x, y], 2.2 * dpr, rgba(255, 255, 255, 0.85), 8);
            }
            self.batch.text(&mut self.at, 0, &c.name, x + 6.0 * dpr, y, 10.0 * dpr, rgba(255, 255, 255, 0.78), Some(rgba(0, 0, 0, 0.35)), 0);
        }
    }
    fn draw_labels(&mut self, ox: f32, kd: f32) {
        let k = self.cam.k;
        let fade = if k < 5.0 { 1.0 } else if k > 8.0 { 0.0 } else { 1.0 - (k - 5.0) / 3.0 };
        if fade <= 0.0 {
            return;
        }
        let (vx0, vx1, vy0, vy1) = (-ox / kd, (self.sw - ox) / kd, -self.cam.y / kd, (self.sh - self.cam.y) / kd);
        let list = std::mem::take(&mut self.lbl.list);
        for l in &list {
            let px = l.fs * kd;
            if px < 8.0 * self.dpr {
                continue;
            }
            let (c0, c1) = (l.c[0], l.c[l.c.len() - 1]);
            if c0.1.max(c1.1) + l.fs < vx0 || c0.1.min(c1.1) - l.fs > vx1 || c0.2.max(c1.2) + l.fs < vy0 || c0.2.min(c1.2) - l.fs > vy1 {
                continue;
            }
            let size = (px.min(160.0)).round().max(8.0) as u16;
            let sc = px / size as f32;
            let ow = (px * 0.06).max(1.2);
            for &(ch, x, y, a, _w) in &l.c {
                if let Some(g) = self.at.glyph(1, ch, size) {
                    let (sx, sy) = ((x as f64 * kd as f64 + ox as f64) as f32, (y as f64 * kd as f64 + self.cam.y as f64) as f32);
                    // centre glyph horizontally at (sx,sy), baseline offset by 0.35*px
                    let hx = g.adv * sc / 2.0;
                    let (cs, sn) = (a.cos(), a.sin());
                    let pen = [sx - hx * cs - 0.35 * px * sn, sy - hx * sn + 0.35 * px * cs];
                    for (dx, dy) in [(-ow, 0.0), (ow, 0.0), (0.0, -ow), (0.0, ow)] {
                        self.batch.glyph(&g, pen[0] + dx, pen[1] + dy, sc, a, [0.0, 0.0, 0.0, 0.5 * fade]);
                    }
                    self.batch.glyph(&g, pen[0], pen[1], sc, a, [1.0, 1.0, 1.0, 0.92 * fade]);
                }
            }
        }
        self.lbl.list = list;
    }
    fn draw_fronts(&mut self, ox: f32, kd: f32) {
        let dpr = self.dpr;
        let me = self.s.g.player;
        let fronts: Vec<crate::sim::Front> = self.s.g.fronts.iter().filter(|f| f.o == me || self.debug).cloned().collect();
        for f in &fronts {
            if f.o != me {
                // a computer nation's front and plan (debug view): thin, in its colour
                let nd = &self.w.nations[f.o as usize];
                let c = nat_color(f.o as usize, &nd.iso, &nd.e);
                let p: Vec<[f32; 2]> = f.line.iter().map(|q| self.m2s(*q, ox, kd)).collect();
                self.batch.polyline(&p, 2.0 * dpr, rgba(c[0], c[1], c[2], 0.9));
                if let Some(pl) = &f.plan {
                    let p: Vec<[f32; 2]> = pl.iter().map(|q| self.m2s(*q, ox, kd)).collect();
                    let cc = if f.exec { rgba(255, 140, 40, 1.0) } else { rgba(255, 220, 120, 1.0) };
                    self.batch.polyline(&p, 5.0 * dpr, rgba(0, 0, 0, 0.6));
                    self.batch.dashed(&p, 2.5 * dpr, cc, 8.0 * dpr, 5.0 * dpr);
                    if p.len() >= 2 {
                        self.batch.arrow(p[p.len() - 2], p[p.len() - 1], 10.0 * dpr, cc);
                    }
                }
                continue;
            }
            if let (Some(sg), Some(_)) = (self.s.fseg.get(&f.id).cloned(), f.t) {
                for pass in 0..2 {
                    let (w, c) = if pass == 0 { (7.0, rgba(0, 0, 0, 0.6)) } else { (3.5, rgba(232, 67, 58, 1.0)) };
                    for s in sg.chunks(4) {
                        self.batch.line(self.m2s([s[0], s[1]], ox, kd), self.m2s([s[2], s[3]], ox, kd), w * dpr, c);
                    }
                }
            } else {
                let p: Vec<[f32; 2]> = f.line.iter().map(|q| self.m2s(*q, ox, kd)).collect();
                self.batch.polyline(&p, 7.0 * dpr, rgba(0, 0, 0, 0.6));
                self.batch.polyline(&p, 3.5 * dpr, rgba(232, 67, 58, 1.0));
            }
            if self.sel_front == Some(f.id) && f.line.len() >= 2 {
                // selected: a light glow over the line and round handles on both ends
                let p: Vec<[f32; 2]> = f.line.iter().map(|q| self.m2s(*q, ox, kd)).collect();
                if f.t.is_none() {
                    self.batch.polyline(&p, 11.0 * dpr, rgba(255, 255, 255, 0.22));
                    self.batch.polyline(&p, 3.5 * dpr, rgba(232, 67, 58, 1.0));
                } else if let Some(sg) = self.s.fseg.get(&f.id).cloned() {
                    for s in sg.chunks(4) {
                        self.batch.line(self.m2s([s[0], s[1]], ox, kd), self.m2s([s[2], s[3]], ox, kd), 11.0 * dpr, rgba(255, 255, 255, 0.22));
                    }
                    for s in sg.chunks(4) {
                        self.batch.line(self.m2s([s[0], s[1]], ox, kd), self.m2s([s[2], s[3]], ox, kd), 3.5 * dpr, rgba(232, 67, 58, 1.0));
                    }
                }
                if !f.exec {
                    for e in [p[0], p[p.len() - 1]] {
                        self.batch.circle(e, 11.0 * dpr, rgba(0, 0, 0, 0.55), 20);
                        self.batch.circle(e, 8.0 * dpr, rgba(255, 255, 255, 0.95), 20);
                        self.batch.circle(e, 4.5 * dpr, rgba(232, 67, 58, 1.0), 16);
                    }
                }
            }
            if let Some(pl) = &f.plan {
                let p: Vec<[f32; 2]> = pl.iter().map(|q| self.m2s(*q, ox, kd)).collect();
                let c = if f.exec { rgba(255, 216, 74, 1.0) } else { rgba(156, 255, 122, 1.0) };
                self.batch.polyline(&p, 7.0 * dpr, rgba(0, 0, 0, 0.6));
                self.batch.dashed(&p, 3.5 * dpr, c, 10.0 * dpr, 6.0 * dpr);
                if p.len() >= 2 {
                    self.batch.arrow(p[p.len() - 2], p[p.len() - 1], 12.0 * dpr, c);
                }
            }
        }
        let now = self.last_ms;
        self.s.spears.retain(|s| now - s.1 < 4000.0);
        let spears = self.s.spears.clone();
        for (sp, _) in spears {
            let p: Vec<[f32; 2]> = sp.iter().map(|q| self.m2s(*q, ox, kd)).collect();
            self.batch.polyline(&p, 7.0 * dpr, rgba(0, 0, 0, 0.6));
            self.batch.polyline(&p, 3.5 * dpr, rgba(255, 157, 46, 1.0));
            if p.len() >= 2 {
                self.batch.arrow(p[p.len() - 2], p[p.len() - 1], 12.0 * dpr, rgba(255, 157, 46, 1.0));
            }
        }
        if self.drawp.len() > 1 {
            let p: Vec<[f32; 2]> = self.drawp.iter().map(|q| self.m2s(*q, ox, kd)).collect();
            let c = match self.draw.as_deref() {
                Some("front") => rgba(232, 67, 58, 1.0),
                Some("spear") => rgba(255, 157, 46, 1.0),
                _ => rgba(156, 255, 122, 1.0),
            };
            self.batch.polyline(&p, 6.0 * dpr, rgba(0, 0, 0, 0.6));
            self.batch.polyline(&p, 3.0 * dpr, c);
        }
    }
    // pockets (HOI4-like): the land still held inside the ring is tinted and outlined, pulsing red for our
    // own troops cut off and amber for an enemy we have encircled, with a label: divisions and supply left
    // labels = false: the tinted, outlined area (under the divisions); true: the labels (over everything,
    // above the pocket's topmost division counter so they never cover the counters)
    fn draw_kessels(&mut self, ox: f32, kd: f32, labels: bool) {
        if self.s.ai.kessels.is_empty() {
            return;
        }
        let dpr = self.dpr;
        let me = self.s.g.player;
        let (cw, ch) = (MW / GW as f32 * kd, MH / GH as f32 * kd);
        let pulse = 0.5 + 0.5 * ((self.last_ms / 380.0).sin() as f32);
        let ks = std::mem::take(&mut self.s.ai.kessels);
        let mut lbls: Vec<(f32, f32, bool, usize, f32, Col, Col)> = Vec::new();
        for kz in &ks {
            let mine = kz.o == me;
            if !mine && !self.s.at_war(me, kz.o) {
                continue;
            }
            let (fill, edge, txt) = if mine {
                (rgba(255, 30, 30, 0.10 + 0.12 * pulse), rgba(255, 40, 40, 0.65 + 0.35 * pulse), rgba(255, 90, 90, 1.0))
            } else {
                (rgba(255, 190, 40, 0.10 + 0.08 * pulse), rgba(255, 200, 40, 0.6 + 0.3 * pulse), rgba(255, 215, 90, 1.0))
            };
            if labels {
                if let Some(l) = self.kessel_label_pos(kz, ox, kd) {
                    // pockets whose labels would overlap share one label (divisions summed, the worst supply)
                    match lbls.iter_mut().find(|q| q.2 == mine && (q.0 - l.0).abs() < 150.0 * dpr && (q.1 - l.1).abs() < 34.0 * dpr) {
                        Some(q) => {
                            let n = q.3 + l.2;
                            q.0 = (q.0 * q.3 as f32 + l.0 * l.2 as f32) / n as f32;
                            q.1 = q.1.min(l.1);
                            q.3 = n;
                            q.4 = q.4.max(l.3);
                        }
                        None => lbls.push((l.0, l.1, mine, l.2, l.3, edge, txt)),
                    }
                }
                continue;
            }
            // only cells the pocket's side still holds
            let set: std::collections::HashSet<u32> = kz.cells.iter().copied().filter(|&c| self.s.w.reg[c as usize] != 0 && self.s.ctrl_of(c as usize) == kz.o).collect();
            let sx = |i: usize| -> f32 {
                // the copy of the map closest to the label keeps the pocket in one piece over the date line
                let mut x = i as f32 * MW / GW as f32;
                while x - kz.x > MW / 2.0 {
                    x -= MW;
                }
                while x - kz.x < -MW / 2.0 {
                    x += MW;
                }
                x * kd + ox
            };
            for &c in &set {
                let (i, j) = (c as usize % GW, c as usize / GW);
                let (x, y) = (sx(i), j as f32 * ch + self.cam.y);
                if x < -cw || x > self.sw + cw || y < -ch || y > self.sh + ch {
                    continue;
                }
                self.batch.rect(x, y, cw + 0.3, ch + 0.3, fill);
                let lw = 1.6 * dpr;
                let has = |di: i64, dj: i64| {
                    let jj = j as i64 + dj;
                    if jj < 0 || jj >= GH as i64 {
                        return false;
                    }
                    set.contains(&((jj as usize * GW + (i as i64 + di).rem_euclid(GW as i64) as usize) as u32))
                };
                if !has(-1, 0) {
                    self.batch.line([x, y], [x, y + ch], lw, edge);
                }
                if !has(1, 0) {
                    self.batch.line([x + cw, y], [x + cw, y + ch], lw, edge);
                }
                if !has(0, -1) {
                    self.batch.line([x, y], [x + cw, y], lw, edge);
                }
                if !has(0, 1) {
                    self.batch.line([x, y + ch], [x + cw, y + ch], lw, edge);
                }
            }
        }
        for (lx, ly, mine, n, h, edge, txt) in lbls {
            self.kessel_label(lx, ly, mine, n, h, edge, txt, pulse);
        }
        self.s.ai.kessels = ks;
    }
    // where a pocket's label goes (above its topmost division counter), with its division count and the longest
    // time its divisions have been cut off
    fn kessel_label_pos(&self, kz: &crate::ai::Kessel, ox: f32, kd: f32) -> Option<(f32, f32, usize, f32)> {
        let dpr = self.dpr;
        let ds: Vec<&crate::sim::Div> = kz.divs.iter().filter_map(|id| self.s.div_index(*id).map(|i| &self.s.g.divs[i])).collect();
        if ds.is_empty() {
            return None;
        }
        let x0 = -ox / kd;
        let mut x = kz.x;
        while x < x0 {
            x += MW;
        }
        while x > x0 + MW {
            x -= MW;
        }
        let pos = |d: &crate::sim::Div| if d.vx != 0.0 || d.vy != 0.0 { [d.vx, d.vy] } else { [d.x, d.y] };
        let lx = x * kd + ox;
        let top = ds.iter().map(|d| pos(d)[1]).fold(f32::MAX, f32::min);
        let ly = top * kd + self.cam.y - 30.0 * dpr;
        if lx < -200.0 * dpr || lx > self.sw + 200.0 * dpr || ly < -40.0 * dpr || ly > self.sh + 40.0 * dpr {
            return None;
        }
        // supply runs out first for the division cut off longest (it counts down from the earliest one)
        let h = ds.iter().map(|d| d.enc_h).fold(0f32, f32::max);
        Some((lx, ly, ds.len(), h))
    }
    #[allow(clippy::too_many_arguments)]
    fn kessel_label(&mut self, lx: f32, ly: f32, mine: bool, n: usize, h_max: f32, edge: Col, txt: Col, pulse: f32) {
        let dpr = self.dpr;
        let left = crate::ai::SUPPLY_GRACE - h_max;
        let sup = if left > 0.0 {
            let h = left.ceil() as i64;
            if h >= 24 { format!("снабжение {} д {} ч", h / 24, h % 24) } else { format!("снабжение {} ч", h) }
        } else {
            "без снабжения".to_string()
        };
        let t1 = if mine { format!("КОТЁЛ · {} див.", n) } else { format!("КОТЁЛ ПРОТИВНИКА · {} див.", n) };
        let px = 11.0 * dpr;
        let w1 = self.at.measure(0, &t1, px);
        let w2 = self.at.measure(0, &sup, px * 0.85);
        let w = w1.max(w2) + 12.0 * dpr;
        self.batch.rect(lx - w / 2.0, ly - 9.0 * dpr, w, 26.0 * dpr, rgba(10, 10, 10, 0.82));
        self.batch.rect_line(lx - w / 2.0, ly - 9.0 * dpr, w, 26.0 * dpr, 1.2 * dpr, edge);
        // a little pointer down to the pocket
        self.batch.line([lx, ly + 17.0 * dpr], [lx, ly + 24.0 * dpr], 1.5 * dpr, edge);
        self.batch.text(&mut self.at, 0, &t1, lx, ly - 1.0 * dpr, px, txt, None, 1);
        let sc = if left > 0.0 { rgba(230, 230, 230, 1.0) } else { rgba(255, 70, 70, 0.6 + 0.4 * pulse) };
        self.batch.text(&mut self.at, 0, &sup, lx, ly + 10.0 * dpr, px * 0.85, sc, None, 1);
    }
    fn draw_divs(&mut self, ox: f32, kd: f32) {
        let k = self.cam.k;
        if self.s.g.divs.is_empty() || k < 1.8 {
            return;
        }
        let dpr = self.dpr;
        let me = self.s.g.player;
        let mut cols: std::collections::HashMap<u16, Col> = std::collections::HashMap::new();
        for d in &self.s.g.divs {
            cols.entry(d.o).or_insert_with(|| {
                let nd = &self.w.nations[d.o as usize];
                let c = nat_color(d.o as usize, &nd.iso, &nd.e);
                rgba(c[0], c[1], c[2], 1.0)
            });
        }
        let foe: std::collections::HashSet<u16> = self.s.g.war.iter().copied().collect();
        let (vx0, vx1, vy0, vy1) = (-ox / kd - 2.0, (self.sw - ox) / kd + 2.0, -self.cam.y / kd - 2.0, (self.sh - self.cam.y) / kd + 2.0);
        let divf = self.s.divf;
        let ipos = |d: &crate::sim::Div| -> [f32; 2] {
            if d.vx != 0.0 || d.vy != 0.0 {
                [d.vx, d.vy]
            } else if d.ox != 0.0 && (d.x - d.ox).abs() < MW / 2.0 {
                [d.ox + (d.x - d.ox) * divf, d.oy + (d.y - d.oy) * divf]
            } else {
                [d.x, d.y]
            }
        };
        let sel = self.s.sel_div;
        let sels: std::collections::HashSet<u32> = self.s.sels.iter().copied().collect();
        let divs = &self.s.g.divs;
        let mut paths: Vec<(Vec<[f32; 2]>, bool)> = Vec::new();
        for d in divs {
            if d.path.is_empty() {
                continue;
            }
            // only the division picked by a direct tap shows its route
            let is_s = sel == Some(d.id);
            if !is_s {
                continue;
            }
            let (mut a, mut b, mut c, mut e) = (d.x, d.y, d.x, d.y);
            for q in &d.path {
                a = a.min(q[0]);
                c = c.max(q[0]);
                b = b.min(q[1]);
                e = e.max(q[1]);
            }
            if c < vx0 || a > vx1 || e < vy0 || b > vy1 {
                continue;
            }
            let ip = ipos(d);
            let mut p = vec![[(ip[0] as f64 * kd as f64 + ox as f64) as f32, (ip[1] as f64 * kd as f64 + self.cam.y as f64) as f32]];
            let st = ((d.path.len() as f32 / (8f32).max((c - a + e - b) * kd / (4.0 * dpr))).floor() as usize).max(1);
            let mut i = st - 1;
            while i < d.path.len() {
                p.push([(d.path[i][0] as f64 * kd as f64 + ox as f64) as f32, (d.path[i][1] as f64 * kd as f64 + self.cam.y as f64) as f32]);
                i += st;
            }
            let l = d.path[d.path.len() - 1];
            p.push([(l[0] as f64 * kd as f64 + ox as f64) as f32, (l[1] as f64 * kd as f64 + self.cam.y as f64) as f32]);
            paths.push((p, is_s));
        }
        for (p, is_s) in &paths {
            self.batch.polyline(p, 4.0 * dpr, rgba(0, 0, 0, 0.55));
            let c = if *is_s { rgba(255, 225, 74, 1.0) } else { rgba(140, 255, 140, 0.95) };
            self.batch.polyline(p, 2.0 * dpr, c);
            if p.len() >= 2 {
                self.batch.arrow(p[p.len() - 2], p[p.len() - 1], 9.0 * dpr, c);
            }
        }
        // stacks: divisions whose icons would overlap are drawn as one icon with a count, at any zoom.
        // Cells live in map space with a power-of-two size so they don't shift while panning/zooming,
        // and each stack is drawn at its members' mean position (highlighted if any member is selected).
        let cm = (15.0 * dpr / kd).log2().ceil().exp2();
        let mut cells: std::collections::HashMap<(i32, i32), usize> = std::collections::HashMap::new();
        let mut sprites: Vec<([f32; 2], bool, f32, u32, u16, bool)> = Vec::new();
        for d in divs {
            let ip = ipos(d);
            let (x, y) = ((ip[0] as f64 * kd as f64 + ox as f64) as f32, (ip[1] as f64 * kd as f64 + self.cam.y as f64) as f32);
            if x < -40.0 * dpr || x > self.sw + 40.0 * dpr || y < -40.0 * dpr || y > self.sh + 40.0 * dpr {
                continue;
            }
            let is_s = sel == Some(d.id) || sels.contains(&d.id);
            let solo = sel == Some(d.id);
            if !solo {
                let key = ((ip[0] / cm).floor() as i32 * 4096 + d.o as i32, (ip[1] / cm).floor() as i32);
                if let Some(&si) = cells.get(&key) {
                    let s = &mut sprites[si];
                    s.0[0] += x;
                    s.0[1] += y;
                    s.1 |= is_s;
                    s.2 = s.2.min(d.str_);
                    s.3 += 1;
                    s.5 |= d.enc;
                    continue;
                }
                cells.insert(key, sprites.len());
            }
            sprites.push(([x, y], is_s, d.str_, 1, d.o, d.enc));
        }
        let sprites: Vec<([f32; 2], bool, f32, u32, u16, bool)> = sprites.into_iter().map(|(p, s, st, n, o, e)| ([p[0] / n as f32, p[1] / n as f32], s, st, n, o, e)).collect();
        let blink = 0.5 + 0.5 * ((self.last_ms / 220.0).sin() as f32);
        for &(p, is_s, st, _, o, enc) in &sprites {
            let (w, h) = (15.0 * dpr, 10.0 * dpr);
            let (x0, y0) = (p[0] - w / 2.0, p[1] - h / 2.0);
            // cut off in a pocket: a blinking red frame around the counter (as in HOI4)
            if enc {
                self.batch.rect(x0 - 3.5 * dpr, y0 - 3.5 * dpr, w + 7.0 * dpr, h + 7.0 * dpr, rgba(255, 30, 30, 0.35 + 0.65 * blink));
            }
            // our divisions: white frame; enemies at war with us: red frame; other nations: dark frame
            let fr = if o == me { rgba(0, 0, 0, 0.6) } else if foe.contains(&o) { rgba(200, 20, 20, 0.95) } else { rgba(20, 20, 20, 0.8) };
            self.batch.rect(x0 - 1.5 * dpr, y0 - 1.5 * dpr, w + 3.0 * dpr, h + 3.0 * dpr, fr);
            // the nation's flag (its plain colour with the infantry cross where it has none)
            match self.at.flags.get(o as usize).copied().flatten() {
                Some(uv) => self.batch.img(x0, y0, w, h, uv, rgba(255, 255, 255, 1.0)),
                None => {
                    self.batch.rect(x0, y0, w, h, cols[&o]);
                    self.batch.line([x0 + 2.0 * dpr, y0 + 1.5 * dpr], [x0 + w - 2.0 * dpr, y0 + h - 1.5 * dpr], dpr, rgba(0, 0, 0, 0.85));
                    self.batch.line([x0 + w - 2.0 * dpr, y0 + 1.5 * dpr], [x0 + 2.0 * dpr, y0 + h - 1.5 * dpr], dpr, rgba(0, 0, 0, 0.85));
                }
            }
            let oc = if is_s { rgba(255, 225, 74, 1.0) } else if o == me { rgba(255, 255, 255, 1.0) } else { rgba(0, 0, 0, 0.9) };
            self.batch.rect_line(x0, y0, w, h, if is_s { 1.6 * dpr } else { 1.0 * dpr }, oc);
            if st < 10000.0 {
                self.batch.rect(p[0] - 7.0 * dpr, p[1] + 6.0 * dpr, 14.0 * dpr, 2.0 * dpr, rgba(0, 0, 0, 0.66));
                self.batch.rect(p[0] - 7.0 * dpr, p[1] + 6.0 * dpr, 14.0 * dpr * st / 10000.0, 2.0 * dpr, rgba(125, 255, 125, 1.0));
            }
        }
        for &([x, y], _, _, n, _, _) in &sprites {
            if n > 1 {
                let t = n.to_string();
                let w = (t.len() as f32 * 6.0 + 5.0) * dpr;
                self.batch.rect(x + 6.0 * dpr, y - 11.0 * dpr, w, 10.0 * dpr, rgba(0, 0, 0, 0.8));
                self.batch.text(&mut self.at, 0, &t, x + 8.5 * dpr, y - 6.0 * dpr, 9.0 * dpr, rgba(255, 255, 255, 1.0), None, 0);
            }
        }
    }
    fn draw_plan_dbg(&mut self, ox: f32, kd: f32) {
        let me = self.s.g.player;
        let (cw, ch) = (MW / GW as f32 * kd, MH / GH as f32 * kd);
        let fronts = self.s.g.fronts.clone();
        for f in &fronts {
            if !f.exec {
                continue;
            }
            let a = match self.s.parea.get(&f.id) {
                Some(a) => a,
                None => continue,
            };
            let n = a.nd.max(1);
            let mut rects = Vec::new();
            for (i, &k) in a.cells.iter().enumerate() {
                if self.s.ctrl_of(k as usize) == me {
                    continue;
                }
                let l = ((a.t[i] * n as f32).floor() as usize).min(n - 1);
                let x = (k as usize % GW) as f32 * cw + ox;
                let y = (k as usize / GW) as f32 * ch + self.cam.y;
                if x < -cw || x > self.sw || y < -ch || y > self.sh {
                    continue;
                }
                rects.push((x, y, l));
            }
            let left = a.left;
            for (x, y, l) in rects {
                let h = ((l * 67) % 360) as f32;
                let c = hsl_col(h, 0.9, 0.55, 0.55);
                self.batch.rect(x, y, cw + 0.5, ch + 0.5, c);
            }
            for di in self.s.plan_divs(f) {
                let d = &self.s.g.divs[di];
                if let Some(tk) = d.tk {
                    let a = [(d.x as f64 * kd as f64 + ox as f64) as f32, (d.y as f64 * kd as f64 + self.cam.y as f64) as f32];
                    let b = [((tk as usize % GW) as f32 + 0.5) * cw + ox, ((tk as usize / GW) as f32 + 0.5) * ch + self.cam.y];
                    self.batch.line(a, b, 1.5 * self.dpr, rgba(255, 255, 255, 1.0));
                }
            }
            let s = format!("осталось клеток: {}", left);
            let dpr = self.dpr;
            self.batch.text(&mut self.at, 0, &s, 10.0 * dpr, 90.0 * dpr, 11.0 * dpr, rgba(255, 255, 255, 1.0), Some(rgba(0, 0, 0, 0.6)), 0);
        }
    }
    fn draw_cover_dbg(&mut self, ox: f32, kd: f32) {
        let dpr = self.dpr;
        let fronts = self.s.g.fronts.clone();
        for f in &fronts {
            let c = match self.s.cover.get(&f.id) {
                Some(c) => c.clone(),
                None => continue,
            };
            let mut gaps = 0;
            for s in &c {
                let p = [(s.p[0] as f64 * kd as f64 + ox as f64) as f32, (s.p[1] as f64 * kd as f64 + self.cam.y as f64) as f32];
                let col = match s.state {
                    0 => rgba(47, 220, 90, 1.0),
                    1 => rgba(255, 216, 74, 1.0),
                    3 => rgba(255, 138, 138, 1.0),
                    _ => rgba(255, 42, 42, 1.0),
                };
                if s.state >= 2 {
                    gaps += 1;
                }
                let r = if s.ech || s.res { 3.5 } else { 5.0 } * dpr;
                self.batch.circle(p, r + dpr, rgba(0, 0, 0, 1.0), 10);
                self.batch.circle(p, r, if s.res { rgba(88, 166, 255, 1.0) } else { col }, 10);
                if self.cam.k > 4.0 {
                    let t = format!("{}", s.pr);
                    self.batch.text(&mut self.at, 0, &t, p[0] + 6.0 * dpr, p[1] - 4.0 * dpr, 10.0 * dpr, rgba(255, 255, 255, 1.0), None, 0);
                }
            }
            let t = format!("фронт #{}: брешей {}", f.id, gaps);
            self.batch.text(&mut self.at, 0, &t, 10.0 * dpr, (104.0 + f.id as f32 * 13.0) * dpr, 11.0 * dpr, rgba(255, 255, 255, 1.0), Some(rgba(0, 0, 0, 0.6)), 0);
        }
    }

    fn render_pc(&mut self) {
        // selection cells go to the map fill shader every frame they change (only the changed rectangle)
        let full = {
            let pc = self.s.pc.as_ref().unwrap();
            let bx = [pc.x0 as i32, pc.y0 as i32, (pc.x1 - pc.x0 + 1) as i32, (pc.y1 - pc.y0 + 1) as i32];
            pc.hi_ver == 0 || self.r.as_ref().unwrap().ps_box != bx
        };
        let has = !self.s.pc.as_ref().unwrap().av.is_empty();
        // the enemy's terms: the whole provinces it takes, coloured by province polygon
        let inc = self.s.pc.as_ref().unwrap().inc.is_some();
        if inc && !self.s.pc.as_ref().unwrap().pr_up {
            let th = self.r.as_ref().unwrap().th;
            let mut d = vec![0u8; TW * th];
            for &r in &self.s.pc.as_ref().unwrap().inc.as_ref().unwrap().plan.whole {
                if (r as usize) < d.len() {
                    d[r as usize] = 3;
                }
            }
            unsafe { self.r.as_mut().unwrap().upload_pr(&d) };
            self.s.pc.as_mut().unwrap().pr_up = true;
        }
        if let Some((bx, f, sub, d)) = self.s.pc_cells(full) {
            unsafe { self.r.as_mut().unwrap().upload_ps(bx, f, sub, &d) };
        }
        let cols = {
            let pc = self.s.pc.as_mut().unwrap();
            pc.hi_ver = 1;
            let mut c = [0f32; 48];
            c[0..3].copy_from_slice(&[1.0, 0.882, 0.29]);
            for k in 1..16 {
                let it = pc.items.get(k - 1);
                // the last colour: land the enemy takes at a turn-based conference
                let rgb = if inc && k == 1 { [255u8, 145, 30] } else if k == 15 { [235u8, 60, 55] } else if k == 14 && !inc { [70u8, 140, 255] } else if it.map(|i| i.k == "buf").unwrap_or(false) { [200u8, 205, 216] } else { PCOL[(k - 1) % PCOL.len()] };
                for q in 0..3 {
                    c[k * 3 + q] = rgb[q] as f32 / 255.0;
                }
            }
            c
        };
        let cam = self.s.pc.as_ref().unwrap().cam;
        let px = [self.s.g.player as i32, self.s.pc.as_ref().map(|p| p.x as i32).unwrap_or(-1)];
        {
            let r = self.r.as_mut().unwrap();
            r.pc_px = px;
            r.pc_on = has;
            r.pr_on = inc;
            r.pc_cols = cols;
        }
        let r = self.r.as_ref().unwrap();
        let gl = &r.gl;
        let [rx, ry, rw, rh] = self.pc_rect;
        unsafe {
            gl.viewport(0, 0, self.sw as i32, self.sh as i32);
            gl.clear_color(0.043, 0.07, 0.125, 1.0);
            gl.clear_stencil(0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(rx as i32, (self.sh - ry - rh) as i32, rw as i32, rh as i32);
            gl.clear_color(0.05, 0.1, 0.17, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            let kd = cam[2];
            let v = self.view(cam[0], cam[1], kd);
            let k = kd / self.s0();
            r.draw_map(&v, k.max(12.0), self.dpr, 1, true, true, 1.0);
            gl.disable(glow::SCISSOR_TEST);
        }
        self.r.as_mut().unwrap().pc_on = false;
        self.r.as_mut().unwrap().pr_on = false;
    }
}

pub fn fmt_eta(h: f32) -> String {
    let h = h.round() as i64;
    if h < 24 {
        format!("{} ч", h)
    } else {
        format!("{} д {} ч", h / 24, h % 24)
    }
}

fn hsl_col(h: f32, s: f32, l: f32, a: f32) -> Col {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m, a]
}

impl World {
    pub fn edge_like(a: [f32; 2], b: [f32; 2]) -> bool {
        let e = 0.6;
        (a[0] < e && b[0] < e) || (a[0] > MW - e && b[0] > MW - e) || (a[1] > MH - e && b[1] > MH - e) || (a[1] < e && b[1] < e)
    }
}

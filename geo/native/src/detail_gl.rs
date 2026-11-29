// GPU side of the close-zoom layer: roads and railways as instanced segment quads. Everything is stored relative to its tile origin and placed with a per-tile offset
// computed in f64, so the geometry stays steady at the strongest zoom.
use crate::app::App;
use crate::batch::rgba;
use crate::detail::{self, Detail, NCLS};
use crate::render::{f32s, prog, Prog};
use glow::HasContext;
use std::collections::HashMap;

pub struct GSeg {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    rng: [(u32, u32); NCLS],
}
pub struct DetGl {
    road: Prog,
    roads: HashMap<u32, GSeg>,
}

unsafe fn mk_seg(gl: &glow::Context, quad: glow::Buffer, segs: &[[f32; 5]], rng: [(u32, u32); NCLS]) -> GSeg {
    let vao = gl.create_vertex_array().unwrap();
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad));
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
    let vbo = gl.create_buffer().unwrap();
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    let flat: &[f32] = std::slice::from_raw_parts(segs.as_ptr() as *const f32, segs.len() * 5);
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, f32s(flat), glow::STATIC_DRAW);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 20, 0);
    gl.vertex_attrib_divisor(1, 1);
    gl.bind_vertex_array(None);
    GSeg { vao, vbo, rng }
}

// all roads share one colour (width still grows with class); railways are dashed
const ROAD: [u8; 3] = [246, 214, 130];
const CASE: [u8; 3] = [110, 86, 40];
// style per class: fill colour, casing colour, real width (m), minimum width (px at dpr 1)
fn style(c: usize) -> ([u8; 3], [u8; 3], f32, f32) {
    match c {
        1 => (ROAD, CASE, 24.0, 1.5),
        2 => (ROAD, CASE, 18.0, 1.3),
        3 => (ROAD, CASE, 14.0, 1.1),
        4 => (ROAD, CASE, 10.0, 0.8),
        6 => ([250, 250, 250], [70, 70, 70], 7.0, 0.9),
        _ => ([236, 233, 226], [150, 146, 140], 6.0, 0.7),
    }
}
fn thr(c: usize) -> f32 {
    match c {
        1 | 2 | 6 => detail::K_MAJOR,
        3 => detail::K_PRIMARY,
        _ => detail::K_SECONDARY,
    }
}
// fades in over the last quarter below the threshold: fully shown at t
fn fade(k: f32, t: f32) -> f32 {
    ((k - t * 0.75) / (t * 0.25)).clamp(0.0, 1.0)
}

impl DetGl {
    unsafe fn new(gl: &glow::Context) -> Result<DetGl, String> {
        let road = prog(
            gl,
            "#version 300 es\nprecision highp float;uniform vec2 uRes;uniform float uK;uniform vec2 uOff;uniform float uHW;\nlayout(location=0) in vec2 aT;layout(location=1) in vec4 aS;out float vL;\nvoid main(){vec2 a=aS.xy*uK+uOff,b=aS.zw*uK+uOff;vec2 d=b-a;float L=length(d);d=L>0.?d/L:vec2(1.,0.);vec2 n=vec2(-d.y,d.x);\n  vec2 p=mix(a,b,aT.x)+d*(aT.x*2.-1.)*uHW+n*aT.y*uHW;vL=aT.x*L;vec2 c=p/uRes*2.0-1.0;gl_Position=vec4(c.x,-c.y,0.,1.);}",
            "#version 300 es\nprecision highp float;uniform vec4 uC;uniform float uDash;in float vL;out vec4 o;void main(){if(uDash>0.&&mod(vL,uDash*2.)<uDash)discard;o=uC;}",
        )?;
        Ok(DetGl { road, roads: HashMap::new() })
    }
}

impl App {
    fn det_view(&self, ox: f32, kd: f32) -> (f32, f32, f32, f32) {
        (-ox / kd, -self.cam.y / kd, (self.sw - ox) / kd, (self.sh - self.cam.y) / kd)
    }
    // decode visible tiles (call once per frame, before drawing)
    pub fn det_update(&mut self) {
        let k = self.cam.k;
        if !self.det.available() || k < detail::K_LOAD || self.r.is_none() {
            return;
        }
        let kd = self.kk();
        let (x0, y0, x1, y1) = self.det_view(self.cam.x, kd);
        let pad = 0.15 * (x1 - x0);
        let want = Detail::tiles_in(x0 - pad, y0 - pad, x1 + pad, y1 + pad);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        if !self.det.ensure(&want, cx, cy, 10.0) {
            self.det_busy = true;
        } else {
            self.det_busy = false;
        }
        let ev = std::mem::take(&mut self.det.evicted);
        let r = self.r.as_mut().unwrap();
        if let Some(g) = r.det.as_mut() {
            unsafe {
                for t in ev {
                    if let Some(s) = g.roads.remove(&t) {
                        r.gl.delete_vertex_array(s.vao);
                        r.gl.delete_buffer(s.vbo);
                    }
                }
            }
        }
    }

    // roads and railways for one world copy (GL, under the overlay batch)
    pub fn draw_detail(&mut self, ox: f32, kd: f32) {
        let k = self.cam.k;
        if !self.det.available() || k < detail::K_MAJOR * 0.75 {
            return;
        }
        let dpr = self.dpr;
        let (x0, y0, x1, y1) = self.det_view(ox, kd);
        let tiles = Detail::tiles_in(x0, y0, x1, y1);
        let r = match self.r.as_mut() {
            Some(r) => r,
            None => return,
        };
        if r.det.is_none() {
            match unsafe { DetGl::new(&r.gl) } {
                Ok(g) => r.det = Some(g),
                Err(_) => return,
            }
        }
        let quad = r.seg;
        let gl = &r.gl;
        let g = r.det.as_mut().unwrap();
        // upload what is decoded but not yet on the GPU
        let mut vis: Vec<(u32, [f32; 2])> = Vec::new();
        for &(t, shift) in &tiles {
            let d = match self.det.tiles.get(&(t as u32)) {
                Some(d) => d,
                None => continue,
            };
            let off = [((d.org[0] + shift as f64) * kd as f64 + ox as f64) as f32, (d.org[1] * kd as f64 + self.cam.y as f64) as f32];
            if let Some(rt) = &d.roads {
                if !g.roads.contains_key(&(t as u32)) && !rt.segs.is_empty() {
                    let s = unsafe { mk_seg(gl, quad, &rt.segs, rt.rng) };
                    g.roads.insert(t as u32, s);
                }
                vis.push((t as u32, off));
            }
        }
        let ppm = kd / (crate::world::KMU * 1000.0);
        let grow = (1.0 + 0.3 * (k / detail::K_MAJOR).log2()).clamp(1.0, 2.2);
        unsafe {
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            let p = &g.road;
            gl.use_program(Some(p.p));
            gl.uniform_2_f32(p.u("uRes"), self.sw, self.sh);
            gl.uniform_1_f32(p.u("uK"), kd);
            let draw_cls = |c: usize, list: &mut dyn Iterator<Item = (&GSeg, [f32; 2])>| {
                let a = fade(k, thr(c));
                if a <= 0.0 {
                    return;
                }
                let (fc, cc, wm, minpx) = style(c);
                let hw = (wm * ppm).max(minpx * dpr * grow) * 0.5;
                let items: Vec<(&GSeg, [f32; 2])> = list.filter(|(s, _)| s.rng[c].1 > 0).collect();
                for pass in 0..2 {
                    let (col, w, dash) = if pass == 0 {
                        (cc, hw + 0.7 * dpr, 0.0)
                    } else if c == 6 {
                        (fc, hw * 0.55, (9.0 * ppm).max(5.0 * dpr))
                    } else {
                        (fc, hw, 0.0)
                    };
                    gl.uniform_1_f32(p.u("uHW"), w);
                    gl.uniform_4_f32(p.u("uC"), col[0] as f32 / 255.0, col[1] as f32 / 255.0, col[2] as f32 / 255.0, a * if pass == 0 { 0.9 } else { 1.0 });
                    gl.uniform_1_f32(p.u("uDash"), dash);
                    for (s, off) in &items {
                        gl.uniform_2_f32(p.u("uOff"), off[0], off[1]);
                        gl.bind_vertex_array(Some(s.vao));
                        gl.bind_buffer(glow::ARRAY_BUFFER, Some(s.vbo));
                        gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 20, (s.rng[c].0 * 20) as i32);
                        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, s.rng[c].1 as i32);
                    }
                }
            };
            for c in [4usize, 3, 2, 1, 6] {
                let mut it = vis.iter().filter_map(|(t, off)| g.roads.get(t).map(|s| (s, *off)));
                draw_cls(c, &mut it);
            }
            gl.bind_vertex_array(None);
        }
    }

    // settlement dots and names (overlay batch), decluttered against each other and the big cities
    pub fn draw_places(&mut self, ox: f32, kd: f32) {
        let k = self.cam.k;
        if !self.det.has_places() || k < detail::K_TOWN {
            return;
        }
        let dpr = self.dpr;
        let (x0, y0, x1, y1) = self.det_view(ox, kd);
        let cs = 16.0 * dpr;
        let gw = (self.sw / cs).ceil() as i32 + 1;
        let gh = (self.sh / cs).ceil() as i32 + 1;
        let mut occ = vec![false; (gw * gh) as usize];
        let mark = |occ: &mut Vec<bool>, b: [f32; 4], test: bool| -> bool {
            let (i0, i1) = (((b[0] / cs).floor() as i32).max(0), ((b[2] / cs).floor() as i32).min(gw - 1));
            let (j0, j1) = (((b[1] / cs).floor() as i32).max(0), ((b[3] / cs).floor() as i32).min(gh - 1));
            if i0 > i1 || j0 > j1 {
                return false;
            }
            if test {
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        if occ[(j * gw + i) as usize] {
                            return false;
                        }
                    }
                }
            }
            for j in j0..=j1 {
                for i in i0..=i1 {
                    occ[(j * gw + i) as usize] = true;
                }
            }
            true
        };
        for b in &self.city_boxes {
            mark(&mut occ, *b, false);
        }
        // candidates: most important first
        let mut cand: Vec<(u8, u32, f32, f32, usize, usize)> = Vec::new();
        let tiles = Detail::tiles_in(x0, y0, x1, y1);
        for (ti, &(t, shift)) in tiles.iter().enumerate() {
            let d = match self.det.tiles.get(&(t as u32)) {
                Some(d) => d,
                None => continue,
            };
            for (pi, p) in d.places.iter().enumerate() {
                let need = match p.kind {
                    0 | 1 => detail::K_TOWN,
                    _ => detail::K_VILLAGE,
                };
                if k < need {
                    continue;
                }
                let x = ((d.org[0] + shift as f64 + p.x as f64) * kd as f64 + ox as f64) as f32;
                let y = ((d.org[1] + p.y as f64) * kd as f64 + self.cam.y as f64) as f32;
                if x < -50.0 || y < -20.0 || x > self.sw + 20.0 || y > self.sh + 20.0 {
                    continue;
                }
                cand.push((p.kind, u32::MAX - p.pop, x, y, ti, pi));
            }
        }
        cand.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        let mut drawn = 0;
        for (kind, _, x, y, ti, pi) in cand {
            if drawn > 260 {
                break;
            }
            let name = match self.det.tiles.get(&(tiles[ti].0 as u32)) {
                Some(d) => d.places[pi].name.clone(),
                None => continue,
            };
            let px = match kind {
                0 => 13.0,
                1 => 11.5,
                2 => 10.5,
                _ => 9.5,
            } * dpr;
            let tw = self.at_width(&name, px);
            let b = [x - 4.0 * dpr, y - px * 0.6, x + 6.0 * dpr + tw, y + px * 0.6];
            if !mark(&mut occ, b, true) {
                continue;
            }
            drawn += 1;
            let rr = match kind {
                0 => 3.6,
                1 => 3.0,
                2 => 2.3,
                _ => 1.8,
            } * dpr;
            self.batch.circle([x, y], rr + 0.9 * dpr, rgba(0, 0, 0, 0.65), 8);
            self.batch.circle([x, y], rr, rgba(255, 255, 255, 0.92), 8);
            let col = if kind <= 1 { rgba(255, 255, 255, 0.95) } else { rgba(245, 245, 235, 0.88) };
            self.batch.text(&mut self.at, 0, &name, x + 5.0 * dpr, y, px, col, Some(rgba(0, 0, 0, 0.55)), 0);
        }
    }
    fn at_width(&self, s: &str, px: f32) -> f32 {
        s.chars().map(|c| self.at.advance(0, c, px)).sum()
    }
}

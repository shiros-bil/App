// Drawing of the downloaded extra content (buildings, relief) and the screen post-process pass
// (FXAA smoothing, colour-blind correction).
use crate::app::App;
use crate::content::{self, BldTile};
use crate::render::{f32s, prog, Prog, View};
use crate::topo::{MH, MW};
use glow::HasContext;
use std::collections::{HashMap, HashSet};

pub const K_BLD_LOAD: f32 = 1800.0;
pub const K_BLD: f32 = 2400.0;
pub const MAX_K_BLD: f32 = 15000.0;

// building quadkeys found on disk, decoded ones (map-unit instances), LRU stamp
#[derive(Default)]
pub struct BldState {
    pub dir: String,
    pub keys: HashSet<String>,
    pub tiles: HashMap<String, (BldInst, u64)>,
    pub frame: u64,
    pub dropped: Vec<String>,
}
pub struct BldInst {
    // origin (map units) and per-instance cx, cy (map units from origin), w, d (m), angle, height
    pub org: [f64; 2],
    pub m: [f32; 2],
    pub inst: Vec<f32>,
}

pub struct GBld {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    n: i32,
}
pub struct ContentGl {
    bld: Prog,
    relief: Prog,
    post: Prog,
    gbld: HashMap<String, GBld>,
    relief_t: Option<glow::Texture>,
    fbo: Option<(glow::Framebuffer, glow::Texture, glow::Renderbuffer, i32, i32)>,
}

fn inst_of(t: &BldTile) -> BldInst {
    let org = [(t.b[0] + 180.0) / 360.0 * MW as f64, (90.0 - t.b[3]) / 180.0 * MH as f64];
    let latc = ((t.b[1] + t.b[3]) / 2.0).to_radians();
    // map units per metre east / north (map y grows southwards)
    let my = MH as f64 / 180.0 / 111_320.0;
    let mx = MW as f64 / 360.0 / (111_320.0 * latc.cos().max(0.05));
    let mut inst = Vec::with_capacity(t.rs.len() * 6);
    for r in &t.rs {
        inst.push(((r.lon + 180.0) / 360.0 * MW as f64 - org[0]) as f32);
        inst.push(((90.0 - r.lat) / 180.0 * MH as f64 - org[1]) as f32);
        inst.push(r.w.max(2.0));
        inst.push(r.d.max(2.0));
        inst.push(r.ang);
        inst.push(r.h);
    }
    BldInst { org, m: [mx as f32, -my as f32], inst }
}

// z9 quadkey of a tile x/y
fn quadkey(x: u32, y: u32, z: u32) -> String {
    let mut s = String::with_capacity(z as usize);
    for i in (0..z).rev() {
        let d = ((x >> i) & 1) + (((y >> i) & 1) << 1);
        s.push(char::from(b'0' + d as u8));
    }
    s
}

const POST_FS: &str = "#version 300 es\nprecision highp float;uniform sampler2D uT;uniform vec2 uPx;uniform int uFx,uCb;out vec4 o;\n\
vec3 tx(vec2 p){return texture(uT,p).rgb;}\n\
float lu(vec3 c){return dot(c,vec3(.299,.587,.114));}\n\
void main(){vec2 uv=gl_FragCoord.xy*uPx;vec3 c=tx(uv);\n\
 if(uFx==1){vec3 nw=tx(uv+vec2(-1,-1)*uPx),ne=tx(uv+vec2(1,-1)*uPx),sw=tx(uv+vec2(-1,1)*uPx),se=tx(uv+vec2(1,1)*uPx);\n\
  float lnw=lu(nw),lne=lu(ne),lsw=lu(sw),lse=lu(se),lm=lu(c);float mn=min(lm,min(min(lnw,lne),min(lsw,lse))),mx=max(lm,max(max(lnw,lne),max(lsw,lse)));\n\
  vec2 d=vec2(-((lnw+lne)-(lsw+lse)),((lnw+lsw)-(lne+lse)));float rd=max((lnw+lne+lsw+lse)*.03125,.0078125);\n\
  float rm=1./(min(abs(d.x),abs(d.y))+rd);d=clamp(d*rm,vec2(-8.),vec2(8.))*uPx;\n\
  vec3 a=.5*(tx(uv+d*(1./3.-.5))+tx(uv+d*(2./3.-.5)));vec3 b=a*.5+.25*(tx(uv+d*-.5)+tx(uv+d*.5));float lb=lu(b);\n\
  c=(lb<mn||lb>mx)?a:b;}\n\
 if(uCb>0){mat3 s=uCb==1?mat3(.567,.558,0.,.433,.442,.242,0.,0.,.758):uCb==2?mat3(.625,.7,0.,.375,.3,.3,0.,0.,.7):mat3(.95,0.,0.,.05,.433,.475,0.,.567,.525);\n\
  vec3 e=c-s*c;c=clamp(c+vec3(0.,.7*e.r+e.g,.7*e.r+e.b),0.,1.);}\n\
 o=vec4(c,1.);}";

impl ContentGl {
    unsafe fn new(gl: &glow::Context) -> Result<ContentGl, String> {
        let bld = prog(
            gl,
            "#version 300 es\nprecision highp float;uniform vec2 uRes;uniform float uK;uniform vec2 uOff;uniform vec2 uM;\n\
layout(location=0) in vec2 aT;layout(location=1) in vec4 aB;layout(location=2) in vec2 aA;out float vH;out vec2 vT;\n\
void main(){vec2 c=(aT-.5)*aB.zw;float s=sin(aA.x),k=cos(aA.x);vec2 m=vec2(c.x*k-c.y*s,c.x*s+c.y*k);vec2 p=(aB.xy+m*uM)*uK+uOff;\n\
 vec2 q=p/uRes*2.-1.;gl_Position=vec4(q.x,-q.y,0.,1.);vH=aA.y;vT=aT;}",
            "#version 300 es\nprecision mediump float;uniform float uA;in float vH;in vec2 vT;out vec4 o;\n\
void main(){float t=clamp(vH/40.,0.,1.);vec3 c=mix(vec3(.72,.42,.33),vec3(.62,.64,.68),t);\n\
 float e=min(min(vT.x,1.-vT.x),min(vT.y,1.-vT.y));c*=e<.08?.7:1.;o=vec4(c,uA);}",
        )?;
        let relief = prog(
            gl,
            "#version 300 es\nprecision highp float;uniform vec2 uRes;uniform float uK;uniform vec2 uOff;layout(location=0) in vec2 aP;out vec2 vM;\n\
void main(){vM=aP*vec2(2000.,1000.);vec2 q=(vM*uK+uOff)/uRes*2.-1.;gl_Position=vec4(q.x,-q.y,0.,1.);}",
            "#version 300 es\nprecision highp float;uniform sampler2D uR;uniform float uS;in vec2 vM;out vec4 o;\n\
void main(){float lat=radians(90.-vM.y*.18);float v=.5;if(abs(lat)<1.4844){float y=(1.-log(tan(lat)+1./cos(lat))/3.1415927)*.5;v=texture(uR,vec2(vM.x/2000.,y)).r;}\n\
 o=vec4(vec3(mix(.5,v,uS)),1.);}",
        )?;
        let post = prog(gl, "#version 300 es\nlayout(location=0) in vec2 aP;void main(){gl_Position=vec4(aP*2.-1.,0.,1.);}", POST_FS)?;
        Ok(ContentGl { bld, relief, post, gbld: HashMap::new(), relief_t: None, fbo: None })
    }
}

impl App {
    fn cgl(&mut self) -> bool {
        let r = match self.r.as_mut() {
            Some(r) => r,
            None => return false,
        };
        if r.content.is_none() {
            match unsafe { ContentGl::new(&r.gl) } {
                Ok(c) => r.content = Some(c),
                Err(_) => return false,
            }
        }
        true
    }
    // the folder with downloaded building files (<quadkey>.bld); "" switches buildings off
    pub fn set_buildings(&mut self, dir: &str) -> usize {
        let mut st = BldState { dir: dir.to_string(), ..Default::default() };
        if !dir.is_empty() {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if let Some(k) = n.strip_suffix(".bld") {
                        st.keys.insert(k.to_string());
                    }
                }
            }
        }
        st.dropped = self.bld.tiles.keys().cloned().collect();
        let n = st.keys.len();
        self.bld = st;
        n
    }
    pub fn max_k(&self) -> f32 {
        if self.bld.keys.is_empty() {
            crate::app::MAX_K
        } else {
            MAX_K_BLD
        }
    }
    pub fn set_relief(&mut self, path: &str) -> bool {
        self.relief = if path.is_empty() { None } else { content::load_relief(path) };
        self.relief_up = false;
        self.relief.is_some()
    }

    // per frame: decode building tiles in view (one per frame), free old ones
    pub fn bld_update(&mut self) {
        let k = self.cam.k;
        self.bld.frame += 1;
        if self.bld.keys.is_empty() || k < K_BLD_LOAD || self.r.is_none() {
            self.bld_free();
            return;
        }
        let kd = self.kk();
        let (x0, y0, x1, y1) = (-self.cam.x / kd, -self.cam.y / kd, (self.sw - self.cam.x) / kd, (self.sh - self.cam.y) / kd);
        let lon = |x: f32| ((x / MW).rem_euclid(1.0) * 360.0 - 180.0) as f64;
        let lat = |y: f32| (90.0 - y / MH * 180.0).clamp(-85.0, 85.0) as f64;
        let z = 9u32;
        let n = (1u32 << z) as f64;
        let tx = |lo: f64| ((lo + 180.0) / 360.0 * n).floor().clamp(0.0, n - 1.0) as u32;
        let ty = |la: f64| {
            let r = la.to_radians();
            ((1.0 - (r.tan() + 1.0 / r.cos()).ln() / std::f64::consts::PI) / 2.0 * n).floor().clamp(0.0, n - 1.0) as u32
        };
        let (ax, bx) = (tx(lon(x0)), tx(lon(x1)));
        let (ay, by) = (ty(lat(y0)), ty(lat(y1)));
        let mut loaded = false;
        let f = self.bld.frame;
        let xs: Vec<u32> = if ax <= bx { (ax..=bx).collect() } else { (ax..n as u32).chain(0..=bx).collect() };
        for &x in xs.iter().take(6) {
            for y in ay..=by.min(ay + 5) {
                let q = quadkey(x, y, z);
                if !self.bld.keys.contains(&q) {
                    continue;
                }
                if let Some(t) = self.bld.tiles.get_mut(&q) {
                    t.1 = f;
                    continue;
                }
                if loaded {
                    self.det_busy = true;
                    continue;
                }
                loaded = true;
                if let Some(t) = content::load_buildings(&format!("{}/{}.bld", self.bld.dir, q)) {
                    self.bld.tiles.insert(q, (inst_of(&t), f));
                }
            }
        }
        if self.bld.tiles.len() > 12 {
            let mut old: Vec<(u64, String)> = self.bld.tiles.iter().filter(|(_, v)| v.1 + 2 < f).map(|(k, v)| (v.1, k.clone())).collect();
            old.sort();
            let extra = self.bld.tiles.len() - 12;
            for (_, k) in old.into_iter().take(extra) {
                self.bld.tiles.remove(&k);
                self.bld.dropped.push(k);
            }
        }
        self.bld_free();
    }
    fn bld_free(&mut self) {
        if self.bld.dropped.is_empty() {
            return;
        }
        let d = std::mem::take(&mut self.bld.dropped);
        if let Some(r) = self.r.as_mut() {
            if let Some(c) = r.content.as_mut() {
                for k in d {
                    if let Some(g) = c.gbld.remove(&k) {
                        unsafe {
                            r.gl.delete_vertex_array(g.vao);
                            r.gl.delete_buffer(g.vbo);
                        }
                    }
                }
            }
        }
    }

    pub fn draw_buildings(&mut self, ox: f32, kd: f32) {
        let k = self.cam.k;
        let a = ((k - K_BLD * 0.75) / (K_BLD * 0.25)).clamp(0.0, 1.0);
        if self.bld.tiles.is_empty() || a <= 0.0 || !self.cgl() {
            return;
        }
        let (sw, sh, cy) = (self.sw, self.sh, self.cam.y);
        let r = self.r.as_mut().unwrap();
        let quad = r.quad;
        let gl = &r.gl;
        let c = r.content.as_mut().unwrap();
        unsafe {
            for (key, (t, _)) in &self.bld.tiles {
                if !c.gbld.contains_key(key) && !t.inst.is_empty() {
                    let vao = gl.create_vertex_array().unwrap();
                    gl.bind_vertex_array(Some(vao));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad));
                    gl.enable_vertex_attrib_array(0);
                    gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
                    let vbo = gl.create_buffer().unwrap();
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, f32s(&t.inst), glow::STATIC_DRAW);
                    gl.enable_vertex_attrib_array(1);
                    gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 24, 0);
                    gl.vertex_attrib_divisor(1, 1);
                    gl.enable_vertex_attrib_array(2);
                    gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, 24, 16);
                    gl.vertex_attrib_divisor(2, 1);
                    gl.bind_vertex_array(None);
                    c.gbld.insert(key.clone(), GBld { vao, vbo, n: (t.inst.len() / 6) as i32 });
                }
            }
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            let p = &c.bld;
            gl.use_program(Some(p.p));
            gl.uniform_2_f32(p.u("uRes"), sw, sh);
            gl.uniform_1_f32(p.u("uK"), kd);
            gl.uniform_1_f32(p.u("uA"), a);
            for (key, (t, _)) in &self.bld.tiles {
                if let Some(g) = c.gbld.get(key) {
                    let off = [(t.org[0] * kd as f64 + ox as f64) as f32, (t.org[1] * kd as f64 + cy as f64) as f32];
                    gl.uniform_2_f32(p.u("uOff"), off[0], off[1]);
                    gl.uniform_2_f32(p.u("uM"), t.m[0], t.m[1]);
                    gl.bind_vertex_array(Some(g.vao));
                    gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, g.n);
                }
            }
            gl.bind_vertex_array(None);
        }
    }

    // shaded relief over the map (multiply-like blend, 0.5 = no change)
    pub fn draw_relief(&mut self, v: &View, k: f32) {
        if self.relief.is_none() || !self.cgl() {
            return;
        }
        let up = !self.relief_up;
        self.relief_up = true;
        let r = self.r.as_mut().unwrap();
        let gl = &r.gl;
        let c = r.content.as_mut().unwrap();
        unsafe {
            if up || c.relief_t.is_none() {
                if let Some((size, px)) = &self.relief {
                    let max = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as usize;
                    let (sz, data) = if *size > max {
                        // halve until it fits
                        let mut s = *size;
                        let mut d = px.clone();
                        while s > max {
                            let h = s / 2;
                            let mut nd = vec![0u8; h * h];
                            for y in 0..h {
                                for x in 0..h {
                                    nd[y * h + x] = ((d[2 * y * s + 2 * x] as u32 + d[2 * y * s + 2 * x + 1] as u32 + d[(2 * y + 1) * s + 2 * x] as u32 + d[(2 * y + 1) * s + 2 * x + 1] as u32) / 4) as u8;
                                }
                            }
                            d = nd;
                            s = h;
                        }
                        (s, d)
                    } else {
                        (*size, px.clone())
                    };
                    let t = c.relief_t.unwrap_or_else(|| gl.create_texture().unwrap());
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, sz as i32, sz as i32, 0, glow::RED, glow::UNSIGNED_BYTE, Some(&data));
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                    c.relief_t = Some(t);
                }
            }
            let t = match c.relief_t {
                Some(t) => t,
                None => return,
            };
            gl.enable(glow::BLEND);
            gl.blend_func(glow::DST_COLOR, glow::SRC_COLOR);
            let p = &c.relief;
            gl.use_program(Some(p.p));
            gl.uniform_2_f32(p.u("uRes"), v.res[0], v.res[1]);
            gl.uniform_1_f32(p.u("uK"), v.kd);
            gl.uniform_2_f32(p.u("uOff"), v.off[0], v.off[1]);
            // strongest on the world view, fading when zoomed in (the texture is ~10 km per pixel)
            let s = (0.9 - 0.25 * (k.max(1.0).log10() - 1.0).max(0.0)).clamp(0.3, 0.9);
            gl.uniform_1_f32(p.u("uS"), s);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.uniform_1_i32(p.u("uR"), 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.quad));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
    }

    pub fn post_on(&self) -> bool {
        self.post_fx || self.post_cb > 0
    }
    // render the frame into an offscreen target (post-process pass follows)
    pub fn post_begin(&mut self) -> bool {
        if !self.post_on() || !self.cgl() {
            return false;
        }
        let (w, h) = (self.sw as i32, self.sh as i32);
        let r = self.r.as_mut().unwrap();
        let gl = &r.gl;
        let c = r.content.as_mut().unwrap();
        unsafe {
            if let Some((f, t, rb, fw, fh)) = c.fbo {
                if fw != w || fh != h {
                    gl.delete_framebuffer(f);
                    gl.delete_texture(t);
                    gl.delete_renderbuffer(rb);
                    c.fbo = None;
                }
            }
            if c.fbo.is_none() {
                let t = gl.create_texture().unwrap();
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, None);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                let rb = gl.create_renderbuffer().unwrap();
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
                gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH24_STENCIL8, w, h);
                let f = gl.create_framebuffer().unwrap();
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_STENCIL_ATTACHMENT, glow::RENDERBUFFER, Some(rb));
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    return false;
                }
                c.fbo = Some((f, t, rb, w, h));
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(c.fbo.unwrap().0));
        }
        true
    }
    pub fn post_end(&mut self) {
        let (w, h, fx, cb) = (self.sw, self.sh, self.post_fx, self.post_cb);
        let r = self.r.as_mut().unwrap();
        let gl = &r.gl;
        let c = r.content.as_mut().unwrap();
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let t = match c.fbo {
                Some(f) => f.1,
                None => return,
            };
            gl.viewport(0, 0, w as i32, h as i32);
            gl.disable(glow::BLEND);
            let p = &c.post;
            gl.use_program(Some(p.p));
            gl.uniform_2_f32(p.u("uPx"), 1.0 / w, 1.0 / h);
            gl.uniform_1_i32(p.u("uFx"), fx as i32);
            gl.uniform_1_i32(p.u("uCb"), cb as i32);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.uniform_1_i32(p.u("uT"), 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.quad));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.enable(glow::BLEND);
        }
    }
}

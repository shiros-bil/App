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
    ter: Prog,
    gbld: HashMap<String, GBld>,
    relief_t: Option<glow::Texture>,
    ter_t: Option<glow::Texture>,
    // terrain drawn at a fraction of the screen resolution into its own texture: (framebuffer, texture, w, h,
    // key of the view it was drawn for) - redrawn only when the camera moves
    ter_fb: Option<(glow::Framebuffer, glow::Texture, i32, i32, u64)>,
    ter_cp: Prog,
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

// Terrain drawn right on the countries: the class map (one texel per map cell) is read through a noise warp
// (so areas have ragged, natural edges, never squares) and every class is shaded with its own procedural
// noise (crowns of forest, ridges of mountains, streaks of marsh, ripples of dunes, blocks of towns...).
// Multiplied onto the map (0.5 = no change). The noise is drawn at two power-of-two scales blended by zoom,
// so it keeps a steady grain on screen without swimming.
const TER_FS: &str = "#version 300 es\nprecision highp float;precision highp int;uniform sampler2D uT;uniform float uS,uK;in vec2 vT;out vec4 o;\n\
float h(vec2 p){uvec2 q=uvec2(ivec2(floor(p))+ivec2(262144));uint x=q.x*1664525u+q.y*1013904223u;x^=x>>16;x*=0x7feb352du;x^=x>>15;x*=0x846ca68bu;x^=x>>16;return float(x>>8u)*(1./16777215.);}\n\
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1.,0.)),f.x),mix(h(i+vec2(0.,1.)),h(i+vec2(1.,1.)),f.x),f.y);}\n\
float pat(int t,vec2 p){\n\
 if(t==1)return smoothstep(.35,.75,n(p))*.75+.25*n(p*2.3);\n\
 if(t==2)return smoothstep(.25,.6,n(p*1.4))*.7+.3*n(p*3.1);\n\
 if(t==3){float r=1.-abs(2.*(n(p*.2)*.67+n(p*.43)*.33)-1.);return .35+.65*r*r;}\n\
 if(t==4){float r=0.,a=.6;vec2 q=p*.22;for(int i=0;i<3;i++){float z=1.-abs(2.*n(q)-1.);r+=a*z*z;q=q*2.1+vec2(3.3,1.7);a*=.5;}return clamp(r*1.05-.12,0.,1.);}\n\
 if(t==5){float s=n(vec2(p.x*.25,p.y*1.8));return smoothstep(.45,.65,s)*.8+.2*n(p*2.);}\n\
 if(t==6)return .5+.5*sin(p.x*.55+p.y*.2+4.*n(p*.15));\n\
 if(t==7)return smoothstep(.3,.7,n(p*.9))*.6+.4*n(p*2.7);\n\
 return n(p*.7);}\n\
vec3 col(int t,float v){\n\
 if(t==1)return mix(vec3(.46,.52,.44),vec3(.31,.41,.31),v);\n\
 if(t==2)return mix(vec3(.40,.49,.38),vec3(.23,.36,.25),v);\n\
 if(t==3)return mix(vec3(.45,.44,.39),vec3(.57,.55,.47),v);\n\
 if(t==4)return mix(vec3(.38,.35,.32),vec3(.64,.63,.62),v);\n\
 if(t==5)return mix(vec3(.47,.51,.49),vec3(.35,.44,.56),v);\n\
 if(t==6)return mix(vec3(.53,.50,.41),vec3(.65,.60,.47),v);\n\
 if(t==7)return mix(vec3(.38,.38,.40),vec3(.52,.52,.55),v);\n\
 return mix(vec3(.62,.63,.66),vec3(.71,.72,.75),v);}\n\
void main(){vec2 m=vT*vec2(2000.,1000.);\n\
 vec2 w=vec2(n(m*1.6)+.5*n(m*4.1),n(m*1.6+vec2(17.3,5.9))+.5*n(m*4.1+vec2(9.2,2.1)))*(1./1.5)-.5;vec2 q=m+w*1.5;\n\
 ivec2 ts=textureSize(uT,0);ivec2 c=ivec2(floor(q*vec2(ts)/vec2(2000.,1000.)));c.x=((c.x%ts.x)+ts.x)%ts.x;c.y=clamp(c.y,0,ts.y-1);\n\
 int t=int(texelFetch(uT,c,0).r*255.+.5);if(t==0)discard;\n\
 float L=log2(max(uK,1e-3)/7.);float f0=exp2(floor(L));float a=fract(L);\n\
 float v=mix(pat(t,m*f0),pat(t,m*f0*2.),a);\n\
 o=vec4(mix(vec3(.5),col(t,v),uS),1.);}";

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
            "#version 300 es\nprecision highp float;uniform vec2 uRes;uniform float uK;uniform vec2 uOff;layout(location=0) in vec2 aP;out vec2 vT;\n\
void main(){vT=aP;vec2 q=(aP*vec2(2000.,1000.)*uK+uOff)/uRes*2.-1.;gl_Position=vec4(q.x,-q.y,0.,1.);}",
            "#version 300 es\nprecision mediump float;uniform sampler2D uR;uniform float uS;in vec2 vT;out vec4 o;\n\
void main(){o=vec4(vec3(mix(.5,texture(uR,vT).r,uS)),1.);}",
        )?;
        let post = prog(gl, "#version 300 es\nlayout(location=0) in vec2 aP;void main(){gl_Position=vec4(aP*2.-1.,0.,1.);}", POST_FS)?;
        let ter = prog(
            gl,
            "#version 300 es\nprecision highp float;uniform vec2 uRes;uniform float uK;uniform vec2 uOff;layout(location=0) in vec2 aP;out vec2 vT;\n\
void main(){vT=aP;vec2 q=(aP*vec2(2000.,1000.)*uK+uOff)/uRes*2.-1.;gl_Position=vec4(q.x,-q.y,0.,1.);}",
            TER_FS,
        )?;
        let ter_cp = prog(
            gl,
            "#version 300 es\nlayout(location=0) in vec2 aP;out vec2 vU;void main(){vU=aP;gl_Position=vec4(aP*2.-1.,0.,1.);}",
            "#version 300 es\nprecision mediump float;in vec2 vU;uniform sampler2D uT;out vec4 o;void main(){o=vec4(texture(uT,vU).rgb,1.);}",
        )?;
        Ok(ContentGl { bld, relief, post, ter, gbld: HashMap::new(), relief_t: None, ter_t: None, ter_fb: None, ter_cp, fbo: None })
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
        self.relief = if path.is_empty() { None } else { content::load_relief(path).map(|(size, d)| content::relief_equirect(size, &d)) };
        self.relief_up = false;
        self.relief_ver = self.relief_ver.wrapping_add(1);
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
                if let Some((w, h, px)) = &self.relief {
                    let max = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(2048) as usize;
                    let (tw, th, data) = if *w > max || *h > max { content::halve_to(*w, *h, px.clone(), max) } else { (*w, *h, px.clone()) };
                    let t = c.relief_t.unwrap_or_else(|| gl.create_texture().unwrap());
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, tw as i32, th as i32, 0, glow::RED, glow::UNSIGNED_BYTE, Some(&data));
                    // mipmaps: on the world view the 4096-wide texture is read shrunk many times; without them
                    // every pixel jumps across memory and the GPU stalls
                    gl.generate_mipmap(glow::TEXTURE_2D);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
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

    // terrain on the map (see TER_FS); fades in as the map is zoomed in
    pub fn draw_terrain(&mut self, k: f32, kd: f32) {
        if self.w.terrain.is_empty() || k < 3.0 || !self.cgl() {
            return;
        }
        // faint on the continent view, full once a country fills the screen
        let s = ((k.log2() - 1.3) / 2.0).clamp(0.0, 1.0) * 0.95;
        if s < 0.03 {
            return;
        }
        let (sw, sh, camx, camy, dpr) = (self.sw, self.sh, self.cam.x, self.cam.y, self.dpr);
        let r = self.r.as_mut().unwrap();
        let gl = &r.gl;
        let c = r.content.as_mut().unwrap();
        unsafe {
            if c.ter_t.is_none() {
                // one byte per cell: 0 = nothing to draw (plains, water), else class (see terrain.rs); halved by
                // picking cells (never averaged: classes do not mix) where the GPU cannot take 4096 wide
                let (gw, gh) = (crate::world::GW, crate::world::GH);
                let mut d: Vec<u8> = (0..gw * gh).map(|k| if self.w.reg[k] == 0 { 0 } else { self.w.ter(k) }).collect();
                let (mut tw, mut th) = (gw, gh);
                let max = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(2048) as usize;
                while tw > max {
                    let (nw, nh) = (tw / 2, th / 2);
                    let mut nd = vec![0u8; nw * nh];
                    for j in 0..nh {
                        for i in 0..nw {
                            let q = [d[(2 * j) * tw + 2 * i], d[(2 * j) * tw + 2 * i + 1], d[(2 * j + 1) * tw + 2 * i], d[(2 * j + 1) * tw + 2 * i + 1]];
                            nd[j * nw + i] = *q.iter().max_by_key(|&&x| q.iter().filter(|&&y| y == x).count() * 16 + x as usize).unwrap();
                        }
                    }
                    d = nd;
                    tw = nw;
                    th = nh;
                }
                let t = gl.create_texture().unwrap();
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, tw as i32, th as i32, 0, glow::RED, glow::UNSIGNED_BYTE, Some(&d));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                c.ter_t = Some(t);
            }
            let t = c.ter_t.unwrap();
            // the noise is worked out at a fraction of the screen resolution (about one texel per css pixel:
            // a quarter to a ninth of the pixels on a phone) and stretched smoothly: soft noise loses nothing,
            // and a still camera costs only the copy
            let fs: f32 = dpr.clamp(2.0, 3.0);
            let (lw, lh) = (((sw / fs).ceil() as i32).max(1), ((sh / fs).ceil() as i32).max(1));
            if c.ter_fb.as_ref().map_or(false, |f| f.2 != lw || f.3 != lh) {
                let f = c.ter_fb.take().unwrap();
                gl.delete_framebuffer(f.0);
                gl.delete_texture(f.1);
            }
            if c.ter_fb.is_none() {
                let tx = gl.create_texture().unwrap();
                gl.bind_texture(glow::TEXTURE_2D, Some(tx));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, lw, lh, 0, glow::RGBA, glow::UNSIGNED_BYTE, None);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                let fb = gl.create_framebuffer().unwrap();
                let prev = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) as u32;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tx), 0);
                let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
                gl.bind_framebuffer(glow::FRAMEBUFFER, std::num::NonZeroU32::new(prev).map(glow::NativeFramebuffer));
                if !ok {
                    gl.delete_framebuffer(fb);
                    gl.delete_texture(tx);
                    return;
                }
                c.ter_fb = Some((fb, tx, lw, lh, 0));
            }
            let mut key = 0xcbf29ce484222325u64;
            for v in [camx.to_bits(), camy.to_bits(), kd.to_bits(), s.to_bits(), sw.to_bits(), sh.to_bits()] {
                key = (key ^ v as u64).wrapping_mul(0x100000001b3);
            }
            let (fb, tx, _, _, fk) = c.ter_fb.unwrap();
            if fk != key {
                let prev = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) as u32;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
                gl.viewport(0, 0, lw, lh);
                gl.clear_color(0.5, 0.5, 0.5, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
                gl.disable(glow::BLEND);
                let p = &c.ter;
                gl.use_program(Some(p.p));
                gl.uniform_2_f32(p.u("uRes"), lw as f32, lh as f32);
                gl.uniform_1_f32(p.u("uK"), kd / fs);
                gl.uniform_1_f32(p.u("uS"), s);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.uniform_1_i32(p.u("uT"), 0);
                gl.bind_vertex_array(None);
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.quad));
                gl.enable_vertex_attrib_array(0);
                gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
                // every copy of the world on screen
                let ww = MW * kd;
                let mut i = 0;
                while camx + i as f32 * ww < sw {
                    let ox = camx + i as f32 * ww;
                    i += 1;
                    if ox + ww < 0.0 {
                        continue;
                    }
                    gl.uniform_2_f32(p.u("uOff"), ox / fs, camy / fs);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                }
                gl.bind_framebuffer(glow::FRAMEBUFFER, std::num::NonZeroU32::new(prev).map(glow::NativeFramebuffer));
                gl.viewport(0, 0, sw as i32, sh as i32);
                c.ter_fb.as_mut().unwrap().4 = key;
            }
            // multiplied onto the map (0.5 grey = no change)
            gl.enable(glow::BLEND);
            gl.blend_func(glow::DST_COLOR, glow::SRC_COLOR);
            let p = &c.ter_cp;
            gl.use_program(Some(p.p));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tx));
            gl.uniform_1_i32(p.u("uT"), 0);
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

// Main-menu background: the political map (exactly as in the game, from the loaded save) rendered into an
// equirectangular texture and wrapped on a slowly turning globe, seen a little from above, in starry space.
use crate::app::App;
use crate::render::{prog, Prog, View};
use crate::topo::{MH, MW};
use glow::HasContext;

pub struct GlobeGl {
    prog: Prog,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    rb: glow::Renderbuffer,
    w: i32,
    h: i32,
    key: u64,
    frames: u32,
}

const FS: &str = "#version 300 es\nprecision highp float;\n\
uniform vec2 uRes,uCen;uniform float uRad,uRot,uTilt,uTime;uniform sampler2D uMap;out vec4 o;\n\
float h(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}\n\
float nz(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}\n\
vec3 space(vec2 f){\n\
  vec2 q=f/uRes.y;vec3 c=mix(vec3(.004,.006,.018),vec3(.012,.018,.045),q.y);\n\
  float n=nz(q*3.)*.6+nz(q*7.)*.3+nz(q*15.)*.1;c+=vec3(.06,.03,.10)*smoothstep(.55,.95,n)+vec3(.02,.05,.10)*smoothstep(.6,1.,nz(q*4.+9.));\n\
  for(int l=0;l<3;l++){float s=float(3+l*4);vec2 g=floor(f/s);float r=h(g+float(l)*17.);\n\
    if(r>.992-float(l)*.004){vec2 sp=(g+vec2(h(g+1.3),h(g+7.1)))*s;float d=length(f-sp);\n\
      float tw=.65+.35*sin(uTime*(1.+r*3.)+r*60.);c+=vec3(.9,.95,1.)*smoothstep(1.4+float(2-l)*.5,0.,d)*tw*(.5+r*.5);}}\n\
  return c;}\n\
void main(){vec2 f=gl_FragCoord.xy;vec2 q=vec2(f.x,uRes.y-f.y);vec2 p=(q-uCen)/uRad;float r=length(p);\n\
  vec3 bg=space(f);vec3 atm=vec3(.30,.60,1.);\n\
  if(r>=1.){float g=exp(-(r-1.)*7.);o=vec4(bg+atm*g*.6,1.);return;}\n\
  vec3 n=vec3(p.x,-p.y,sqrt(max(0.,1.-r*r)));\n\
  float ct=cos(uTilt),st=sin(uTilt);vec3 w=vec3(n.x,n.y*ct+n.z*st,-n.y*st+n.z*ct);\n\
  float lat=asin(clamp(w.y,-1.,1.));float lon=atan(w.x,w.z)+uRot;\n\
  vec2 uv=vec2(fract(lon/6.2831853+.5),.5+lat/3.1415927);\n\
  vec3 m=texture(uMap,uv).rgb;\n\
  vec3 L=normalize(vec3(-.55,.45,.70));float d=max(dot(n,L),0.);\n\
  vec3 c=m*(.16+1.0*d)+vec3(1.)*pow(max(dot(reflect(-L,n),vec3(0,0,1)),0.),28.)*.18;\n\
  float rim=pow(1.-n.z,2.5);c=mix(c,atm*(.4+.8*d),rim*.55);\n\
  float aa=smoothstep(1.,1.-1.5/uRad,r);o=vec4(mix(bg+atm*.6,c,aa),1.);}";

impl GlobeGl {
    unsafe fn new(gl: &glow::Context) -> Result<GlobeGl, String> {
        let prog = prog(gl, "#version 300 es\nlayout(location=0) in vec2 aP;void main(){gl_Position=vec4(aP*2.-1.,0.,1.);}", FS)?;
        let max = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE);
        let w = if max >= 4096 { 4096 } else { 2048 };
        let h = w / 2;
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, None);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        let rb = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH24_STENCIL8, w, h);
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_STENCIL_ATTACHMENT, glow::RENDERBUFFER, Some(rb));
        let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if !ok {
            return Err("globe fbo".into());
        }
        Ok(GlobeGl { prog, fbo, tex, rb, w, h, key: u64::MAX, frames: 0 })
    }
}

impl App {
    pub fn render_globe(&mut self, now: f64) {
        let started = self.started;
        let conq = started && (0..self.w.nreg()).any(|r| self.s.g.owner[r] != self.w.regions[r].nat);
        let key = self.s.own_ver.wrapping_mul(31).wrapping_add(self.s.ctl_ver).wrapping_mul(31).wrapping_add(started as u64);
        let (sw, sh) = (self.sw, self.sh);
        // spin: west to east on its own, by hand while touched; a flick keeps turning and slows down
        let dt = if self.g_last > 0.0 { ((now - self.g_last) / 1000.0).clamp(0.0, 0.1) } else { 0.0 };
        self.g_last = now;
        if self.g_vel.abs() > 1e-4 {
            self.g_rot += self.g_vel * dt;
            self.g_vel *= (-dt * 1.6).exp();
        } else if now - self.g_touch > 1500.0 {
            self.g_rot -= 0.05 * dt;
        }
        // the tilt eases back to the usual view from above after a while
        if now - self.g_touch > 3000.0 {
            self.g_tilt += (0.42 - self.g_tilt) * (dt as f32 * 0.8).min(1.0);
        }
        let rot = (self.g_rot % std::f64::consts::TAU) as f32;
        let tilt = self.g_tilt;
        let r = match self.r.as_mut() {
            Some(r) => r,
            None => return,
        };
        if r.globe.is_none() {
            match unsafe { GlobeGl::new(&r.gl) } {
                Ok(g) => r.globe = Some(g),
                Err(_) => return,
            }
        }
        let mut g = r.globe.take().unwrap();
        unsafe {
            let gl = &r.gl;
            // the map texture: redrawn when owners/zones change, and now and then early on (background
            // imagery arrives a little after start)
            g.frames += 1;
            if g.key != key || (g.frames < 400 && g.frames % 60 == 1) {
                g.key = key;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(g.fbo));
                gl.viewport(0, 0, g.w, g.h);
                gl.clear_color(0.05, 0.2, 0.35, 1.0);
                gl.clear_stencil(0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                let kd = g.w as f32 / MW;
                let v = View { res: [g.w as f32, g.h as f32], kd, off: [0.0, 0.0], vx0: 0.0, vx1: MW, vy0: 0.0, vy1: MH };
                r.draw_map(&v, 2.0, 1.6, 1, conq, false, 0.9);
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
            gl.viewport(0, 0, sw as i32, sh as i32);
            gl.disable(glow::BLEND);
            let p = &g.prog;
            gl.use_program(Some(p.p));
            gl.uniform_2_f32(p.u("uRes"), sw, sh);
            // globe on the right: the menu sits on the left
            let rad = (sh * 0.43).min(sw * 0.31);
            gl.uniform_2_f32(p.u("uCen"), sw * 0.63, sh * 0.5);
            gl.uniform_1_f32(p.u("uRad"), rad);
            gl.uniform_1_f32(p.u("uRot"), rot);
            gl.uniform_1_f32(p.u("uTilt"), tilt);
            gl.uniform_1_f32(p.u("uTime"), ((now / 1000.0) % 10000.0) as f32);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(g.tex));
            gl.uniform_1_i32(p.u("uMap"), 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.quad));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.enable(glow::BLEND);
        }
        let _ = (g.rb, g.h);
        r.globe = Some(g);
    }
}

// Far-zoom map cache. Zoomed out, the whole world is on screen and the full map pass (background, fills,
// borders, rivers, lakes, relief) is several screen-sized passes over every region of the world, each
// frame. Here it is drawn once into a texture as large as one world copy at the current zoom and then
// only copied to the screen; it is redrawn when owners, zones, the background, the relief or the zoom
// change. While the zoom is moving (pinch, fly-to) the map is drawn directly as before.
use crate::app::App;
use crate::render::{prog, Prog, View};
use crate::topo::{MH, MW};
use glow::HasContext;

pub struct MapCache {
    prog: Prog,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    w: i32,
    h: i32,
    key: u64,
}

impl MapCache {
    unsafe fn new(gl: &glow::Context, w: i32, h: i32) -> Result<MapCache, String> {
        let prog = prog(
            gl,
            "#version 300 es\nlayout(location=0) in vec2 aP;uniform vec2 uRes;uniform vec4 uRect;out vec2 vU;\n\
void main(){vU=vec2(aP.x,1.-aP.y);vec2 q=(uRect.xy+aP*uRect.zw)/uRes*2.-1.;gl_Position=vec4(q.x,-q.y,0.,1.);}",
            "#version 300 es\nprecision mediump float;in vec2 vU;uniform sampler2D uT;out vec4 o;void main(){o=vec4(texture(uT,vU).rgb,1.);}",
        )?;
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, None);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if !ok {
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            gl.delete_program(prog.p);
            return Err("map cache fbo".into());
        }
        Ok(MapCache { prog, fbo, tex, w, h, key: u64::MAX })
    }
    pub unsafe fn free(self, gl: &glow::Context) {
        gl.delete_framebuffer(self.fbo);
        gl.delete_texture(self.tex);
        gl.delete_program(self.prog.p);
    }
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x100000001b3)
}

impl App {
    // draws the map (and the relief) of every world copy on screen from the cache; false: not used now
    // (zooming, too close, or no room on the GPU) and the caller draws the map directly
    pub fn map_cached(&mut self, k: f32, kd: f32, li: usize, conq: bool) -> bool {
        let moving = (kd - self.mc_last_kd).abs() > 1e-6;
        self.mc_last_kd = kd;
        let (w, h) = ((MW * kd).ceil() as i32, (MH * kd).ceil() as i32);
        let max = self.mc_max;
        if moving || self.mc_off {
            return false;
        }
        if li != 0 || w < 2 || h < 2 || w > max || h > max || self.s.pc.is_some() {
            // zoomed in: give the memory back
            if let Some(r) = self.r.as_mut() {
                if let Some(c) = r.mcache.take() {
                    unsafe { c.free(&r.gl) };
                }
            }
            return false;
        }
        let relief_on = self.relief.is_some();
        let (sw, sh, dpr) = (self.sw, self.sh, self.dpr);
        let r = match self.r.as_mut() {
            Some(r) => r,
            None => return false,
        };
        let mut key = 0xcbf29ce484222325u64;
        for v in [kd.to_bits() as u64, k.to_bits() as u64, dpr.to_bits() as u64, conq as u64, r.zon as u64, r.ver.get(), relief_on as u64, self.relief_ver as u64] {
            key = mix(key, v);
        }
        unsafe {
            let gl = &r.gl;
            if r.mcache.as_ref().map_or(false, |c| c.w != w || c.h != h) {
                r.mcache.take().unwrap().free(gl);
            }
            if r.mcache.is_none() {
                let gmax = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE);
                if w > gmax || h > gmax {
                    self.mc_max = gmax;
                    return false;
                }
                match MapCache::new(gl, w, h) {
                    Ok(c) => r.mcache = Some(c),
                    Err(_) => {
                        // never try this size again (the GPU refused it)
                        self.mc_max = w.max(h) - 1;
                        return false;
                    }
                }
            }
        }
        let stale = r.mcache.as_ref().unwrap().key != key;
        if stale {
            unsafe {
                let gl = &r.gl;
                // the post-process pass may have its own framebuffer bound: come back to it afterwards
                let prev = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) as u32;
                let c = r.mcache.as_ref().unwrap();
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(c.fbo));
                gl.viewport(0, 0, w, h);
                gl.clear_color(0.05, 0.2, 0.35, 1.0);
                gl.clear_stencil(0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                let v = View { res: [w as f32, h as f32], kd, off: [0.0, 0.0], vx0: 0.0, vx1: MW, vy0: 0.0, vy1: MH };
                r.draw_map(&v, k, dpr, li, conq, false, 0.88);
                let _ = r;
                self.draw_relief(&v, k);
                let r = self.r.as_mut().unwrap();
                let gl = &r.gl;
                gl.bind_framebuffer(glow::FRAMEBUFFER, std::num::NonZeroU32::new(prev).map(glow::NativeFramebuffer));
                gl.viewport(0, 0, sw as i32, sh as i32);
                r.mcache.as_mut().unwrap().key = key;
            }
        }
        let r = self.r.as_ref().unwrap();
        let c = r.mcache.as_ref().unwrap();
        let ww = MW * kd;
        unsafe {
            let gl = &r.gl;
            gl.disable(glow::BLEND);
            gl.use_program(Some(c.prog.p));
            gl.uniform_2_f32(c.prog.u("uRes"), sw, sh);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(c.tex));
            gl.uniform_1_i32(c.prog.u("uT"), 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(r.quad));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            let mut i = 0;
            while self.cam.x + i as f32 * ww < sw {
                let ox = self.cam.x + i as f32 * ww;
                i += 1;
                if ox + ww < 0.0 {
                    continue;
                }
                // whole pixels: the copy is 1:1, no resampling blur
                gl.uniform_4_f32(c.prog.u("uRect"), ox.round(), self.cam.y.round(), c.w as f32, c.h as f32);
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
        true
    }
}

// Desktop harness: loads assets, renders frames offscreen with ANGLE (from Chromium) and writes PNGs.
// usage: shot <assets_dir> <out_prefix> [script]
use geopolit::app::App;
use geopolit::world;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).cloned().unwrap_or("../src/main/assets".into());
    let out = args.get(2).cloned().unwrap_or("/tmp/shot".into());
    let script = args.get(3).cloned().unwrap_or_default();
    let rd = |n: &str| std::fs::read(format!("{}/{}", dir, n)).expect(n);
    let t0 = std::time::Instant::now();
    let (n, l, m, h, w, mr, c) = (rd("nations.json"), rd("world_lo.json"), rd("world_mid.json"), rd("world.json"), rd("water.json"), rd("marine.json"), rd("cities.json"));
    let rg = std::fs::read(format!("{}/roadgrid.bin", dir)).unwrap_or_default();
    let tr = std::fs::read(format!("{}/terrain.bin", dir)).unwrap_or_default();
    let fl = std::fs::read(format!("{}/flags.bin", dir)).unwrap_or_default();
    let a = world::Assets { nations: &n, world_lo: &l, world_mid: &m, world_hi: &h, water: &w, marine: &mr, cities: &c, roadgrid: &rg, terrain: &tr, flags: &fl };
    let wd = Arc::new(world::load(&a, &|s| eprintln!("{}", s)));
    eprintln!("load {:?}", t0.elapsed());
    let fonts = vec![std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").unwrap(), std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf").unwrap()];
    let mut app = App::new(wd, fonts);
    app.det = geopolit::detail::Detail::open(&format!("{}/roads.bin", dir), 0);
    eprintln!("detail {}", app.det.available());
    let (sw, sh) = (1600i32, 800i32);
    app.resize(sw as f32, sh as f32, 2.0);

    // EGL via ANGLE
    let lib = unsafe { libloading::Library::new("libEGL.so.1").expect("libEGL") };
    let egl = unsafe { khronos_egl::DynamicInstance::<khronos_egl::EGL1_4>::load_required_from(lib).expect("egl") };
    let disp = unsafe { egl.get_display(khronos_egl::DEFAULT_DISPLAY) }.expect("display");
    egl.initialize(disp).expect("init");
    let attrs = [
        khronos_egl::RED_SIZE, 8, khronos_egl::GREEN_SIZE, 8, khronos_egl::BLUE_SIZE, 8, khronos_egl::ALPHA_SIZE, 8, khronos_egl::STENCIL_SIZE, 8,
        khronos_egl::SURFACE_TYPE, khronos_egl::PBUFFER_BIT, khronos_egl::RENDERABLE_TYPE, 0x40, khronos_egl::NONE,
    ];
    let cfg = egl.choose_first_config(disp, &attrs).expect("cfg").expect("no cfg");
    let surf = egl.create_pbuffer_surface(disp, cfg, &[khronos_egl::WIDTH, sw, khronos_egl::HEIGHT, sh, khronos_egl::NONE]).expect("pbuf");
    egl.bind_api(khronos_egl::OPENGL_ES_API).unwrap();
    let ctx = egl.create_context(disp, cfg, None, &[0x3098, 3, khronos_egl::NONE]).expect("ctx");
    egl.make_current(disp, Some(surf), Some(surf), Some(ctx)).unwrap();
    let gl = unsafe { glow::Context::from_loader_function(|s| egl.get_proc_address(s).map(|p| p as *const _).unwrap_or(std::ptr::null())) };
    let r = unsafe { geopolit::render::Renderer::new(gl, &app.w) }.unwrap_or_else(|e| panic!("{}", e));
    app.r = Some(r);
    // background image
    if let Ok(f) = std::fs::File::open(format!("{}/bg.png", "/tmp")) {
        let dec = png::Decoder::new(f);
        if let Ok(mut rd) = dec.read_info() {
            let mut buf = vec![0; rd.output_buffer_size()];
            if let Ok(info) = rd.next_frame(&mut buf) {
                unsafe { app.r.as_mut().unwrap().image(-1, info.width as i32, info.height as i32, &buf) };
            }
        }
    }
    let mut now = 1000.0;
    let mut shot_n = 0;
    let mut shoot = |app: &mut App, now: &mut f64| {
        for _ in 0..3 {
            *now += 16.0;
            app.frame(*now);
        }
        use glow::HasContext;
        let gl = &app.r.as_ref().unwrap().gl;
        let mut px = vec![0u8; (sw * sh * 4) as usize];
        unsafe { gl.read_pixels(0, 0, sw, sh, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(&mut px)) };
        let mut flip = vec![0u8; px.len()];
        for y in 0..sh as usize {
            let s = (sh as usize - 1 - y) * sw as usize * 4;
            flip[y * sw as usize * 4..(y + 1) * sw as usize * 4].copy_from_slice(&px[s..s + sw as usize * 4]);
        }
        let path = format!("{}{}.png", out, shot_n);
        shot_n += 1;
        let f = std::fs::File::create(&path).unwrap();
        let mut e = png::Encoder::new(f, sw as u32, sh as u32);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&flip).unwrap();
        eprintln!("wrote {}", path);
    };
    for cmd in script.split(';').filter(|s| !s.trim().is_empty()) {
        let p: Vec<&str> = cmd.trim().split_whitespace().collect();
        match p[0] {
            "shot" => shoot(&mut app, &mut now),
            "mcoff" => app.mc_off = p[1] == "1",
            "stats" => {
                let r = app.r.as_ref().unwrap();
                for (i, l) in r.lods.iter().enumerate() {
                    let f: u32 = l.fill.fr.iter().map(|x| x[1]).sum();
                    let ln: u32 = l.line.rg.iter().map(|x| x[1]).sum();
                    let l2: u32 = l.line2.rg.iter().map(|x| x[1]).sum();
                    eprintln!("lod{} fill idx {} line segs {} line2 {}", i, f, ln, l2);
                }
                for (g, rv) in r.rivers.iter().enumerate() {
                    let a: u32 = rv.rg.iter().map(|x| x[1]).sum();
                    let b: u32 = r.lakes[g].fr.iter().map(|x| x[1]).sum();
                    let c: u32 = r.lake_ol[g].rg.iter().map(|x| x[1]).sum();
                    eprintln!("water g{} rank<={} rivers {} lakes idx {} lake_ol {}", g, r.water_rg[g], a, b, c);
                }
            }
            // relief <path>: switch the relief pack on (or off with "-")
            "relief" => {
                let ok = app.set_relief(if p[1] == "-" { "" } else { p[1] });
                eprintln!("relief {}", ok);
            }
            // cam <k>: world view at zoom k
            "cam" => {
                app.cam.k = p[1].parse().unwrap();
                app.cam.x = p.get(2).map_or(0.0, |v| v.parse().unwrap());
                app.cam.y = p.get(3).map_or(0.0, |v| v.parse().unwrap());
                app.cam = app.constrain(app.cam);
                eprintln!("cam {:?}", app.cam);
            }
            // time <n>: average time of n frames (GPU finished)
            "time" => {
                use glow::HasContext;
                let nn: usize = p[1].parse().unwrap();
                for _ in 0..3 { now += 16.0; app.frame(now); }
                unsafe { app.r.as_ref().unwrap().gl.finish() };
                let t = std::time::Instant::now();
                for _ in 0..nn {
                    now += 16.0;
                    app.frame(now);
                    unsafe { app.r.as_ref().unwrap().gl.finish() };
                }
                eprintln!("frame {:.2} ms", t.elapsed().as_secs_f64() * 1e3 / nn as f64);
            }
            "new" => {
                let iso = p[1];
                let i = app.w.nations.iter().position(|n| n.iso == iso).unwrap();
                app.cmd("new", i as i64, 0, "");
                now += 2000.0;
                app.frame(now);
            }
            "zoomnat" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                app.zoom_to_nat(i as u16);
                eprintln!("anim {:?}", app.anim.map(|a| (a.0, a.1)));
                now += 2000.0;
                app.frame(now);
                now += 800.0;
                app.frame(now);
                eprintln!("cam {:?}", app.cam);
            }
            "aiwar" => {
                let a = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let b = app.w.nations.iter().position(|n| n.iso == p[2]).unwrap() as u16;
                app.s.declare_ai_war(a, b);
            }
            "aipeace" => {
                let a = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let b = app.w.nations.iter().position(|n| n.iso == p[2]).unwrap() as u16;
                app.s.ai.force_buf = true;
                app.s.sign_peace(a, b, p.get(3) == Some(&"total"));
                app.s.ai.force_buf = false;
            }
            "log" => {
                for l in app.s.g.log.iter().take(p.get(1).and_then(|v| v.parse().ok()).unwrap_or(8)) {
                    eprintln!("log: {}", l);
                }
            }
            "war" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                app.cmd("war", i as i64, 0, "");
            }
            "tap" => {
                let r = app.tap(p[1].parse().unwrap(), p[2].parse().unwrap());
                eprintln!("tap -> {} | {}", r, app.ui_json());
            }
            // orderall <lon> <lat>: every division of the player is sent there by hand
            "orderall" => {
                let (lon, lat): (f32, f32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
                let (x, y) = ((lon + 180.0) / 360.0 * 2000.0, (90.0 - lat) / 180.0 * 1000.0);
                let r = app.s.region_at(x, y);
                let me = app.s.g.player;
                let idx: Vec<usize> = (0..app.s.g.divs.len()).filter(|&i| app.s.g.divs[i].o == me).collect();
                for i in idx {
                    let ok = app.s.order_div(i, x, y, r as u32, false);
                    eprintln!("order {} -> {}", app.s.g.divs[i].n, ok);
                }
                for t in app.s.toasts.drain(..) { eprintln!("toast: {}", t); }
            }
            "kinfo" => {
                for k in &app.s.ai.kessels {
                    eprintln!("kessel {} cells {} divs {} at {:.1},{:.1}", app.s.nm(k.o), k.cells.len(), k.divs.len(), k.x, k.y);
                }
                let me = app.s.g.player;
                eprintln!("wars {:?}", app.s.g.war.iter().map(|&w| app.s.nm(w).to_string()).collect::<Vec<_>>());
                for d in app.s.g.divs.iter().filter(|d| d.o == me) {
                    let k = app.s.cell_at(d.x, d.y);
                    eprintln!("  cell reg {} ctrl {}", app.s.w.reg[k], if app.s.w.reg[k] != 0 { app.s.nm(app.s.ctrl_of(k)).to_string() } else { "-".into() });
                    eprintln!("div {} at {:.1},{:.1} enc {} enc_h {} org {:.2} str {:.0} path {} hold {}", d.n, d.x, d.y, d.enc, d.enc_h, d.org, d.str_, d.path.len(), d.hold);
                }
            }
            // divat <lon> <lat> <n>: n divisions of the player at a point (e.g. an enclave)
            "divat" => {
                let (lon, lat): (f32, f32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
                let (x, y) = ((lon + 180.0) / 360.0 * 2000.0, (90.0 - lat) / 180.0 * 1000.0);
                let r = app.s.region_at(x, y);
                let nn: usize = p[3].parse().unwrap();
                for i in 0..nn {
                    app.s.new_div(r as u32, Some(x + (i % 3) as f32 * 0.3), Some(y + (i / 3) as f32 * 0.3), true);
                }
            }
            // testdivsnear <iso> <n>: n x 10 divisions of the player in its provinces nearest to that nation
            "testdivsnear" => {
                let me = app.s.g.player;
                let t = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let nn: usize = p[2].parse().unwrap();
                let tr = app.s.terr(t).clone();
                let mut rs: Vec<(f32, u32)> = app.s.terr(me).iter().map(|&r| { let a = app.w.lp(r as usize); let d = tr.iter().map(|&q| { let b = app.w.lp(q as usize); (a[0]-b[0]).hypot(a[1]-b[1]) }).fold(f32::MAX, f32::min); (d, r) }).collect();
                rs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                for i in 0..nn { app.s.test_divs(rs[i % rs.len().min(12)].1, 0); }
            }
            "testdivs" => {
                let me = app.s.g.player;
                let rs = app.s.terr(me).clone();
                let nn: usize = p[1].parse().unwrap();
                for i in 0..nn {
                    app.s.test_divs(rs[i % rs.len()], 0);
                }
            }
            "front" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                let r = app.s.terr(i as u16)[0];
                let lp = app.w.lp(r as usize);
                app.s.sels.clear();
                app.s.front_on_nation(lp[0], lp[1]);
            }
            "ticks" => {
                let nn: usize = p[1].parse().unwrap();
                let t = std::time::Instant::now();
                let mut hs: Vec<(f64, i64)> = Vec::new();
                for _ in 0..nn {
                    let th = std::time::Instant::now();
                    app.hour_tick();
                    hs.push((th.elapsed().as_secs_f64() * 1e3, app.s.g.hour % 24));
                    now += 1.0;
                    app.s.now_ms = now;
                    app.s.step_pockets();
                    let b = std::mem::take(&mut app.s.dbl);
                    for (bx, o) in b {
                        app.s.occ_smooth_box(o, bx);
                    }
                }
                eprintln!("{} ticks {:?}", nn, t.elapsed());
            }
            "plan" => {
                // plan across the enemy through its centroid (horizontal)
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let rs = app.s.terr(i).clone();
                let (mut cx, mut cy, mut x0, mut x1) = (0f32, 0f32, 1e9f32, -1e9f32);
                for &r in &rs {
                    let lp = app.w.lp(r as usize);
                    cx += lp[0];
                    cy += lp[1];
                    x0 = x0.min(lp[0]);
                    x1 = x1.max(lp[0]);
                }
                cx /= rs.len() as f32;
                cy /= rs.len() as f32;
                let mut pl = vec![];
                let (f0, f1): (f32, f32) = if p.len() > 3 { (p[2].parse().unwrap(), p[3].parse().unwrap()) } else { (0.0, 1.0) };
                let (x0, x1) = (x0 + (x1 - x0) * f0, x0 + (x1 - x0) * f1);
                let mut x = x0 - 3.0;
                while x <= x1 + 3.0 {
                    pl.push([x, cy]);
                    x += 2.0;
                }
                let _ = cx;
                app.s.make_plan(pl);
                app.s.exec_plans();
                for f in app.s.g.fronts.iter() { if f.o == app.s.g.player && f.exec { eprintln!("plan area cells {}", app.s.parea.get(&f.id).map(|a| a.cells.len()).unwrap_or(0)); } }
            }
            "bench" => {
                // simulation benchmark: divisions on 5 fronts, offensive plans, 300 hourly ticks
                let nn: usize = p[1].parse().unwrap();
                let me = app.w.nations.iter().position(|n| n.iso == "ru").unwrap();
                app.cmd("new", me as i64, 0, "");
                let tg: Vec<u16> = ["ua", "kz", "mn", "by", "ge"].iter().map(|i| app.w.nations.iter().position(|n| &n.iso == i).unwrap() as u16).collect();
                for &t in &tg { app.cmd("war", t as i64, 0, ""); }
                let per = (nn + 49) / 50;
                for &t in &tg {
                    let before: std::collections::HashSet<u32> = app.s.g.divs.iter().map(|d| d.id).collect();
                    let q = app.s.terr(t)[0] as usize;
                    let qp = app.w.lp(q);
                    let mut near = app.s.terr(me as u16).clone();
                    near.sort_by(|a, b| { let (pa, pb) = (app.w.lp(*a as usize), app.w.lp(*b as usize)); (pa[0]-qp[0]).hypot(pa[1]-qp[1]).partial_cmp(&(pb[0]-qp[0]).hypot(pb[1]-qp[1])).unwrap() });
                    for i in 0..per { app.s.test_divs(near[i % 5], 0); }
                    app.s.sels = app.s.g.divs.iter().filter(|d| !before.contains(&d.id)).map(|d| d.id).collect();
                    app.s.sel_div = None;
                    app.s.front_on_nation(qp[0], qp[1]);
                }
                let clk = || std::time::Instant::now();
                let mut tm = std::collections::BTreeMap::<&str, (f64, u32)>::new();
                let run = |app: &mut App, n: usize, tm: &mut std::collections::BTreeMap<&str, (f64, u32)>| {
                    let me = app.s.g.player;
                    for i in 0..n {
                        let t = clk(); app.hour_tick(); let e = tm.entry("hourTick").or_default(); e.0 += t.elapsed().as_secs_f64()*1e3; e.1 += 1;
                        if i % 3 == 0 { let t = clk(); app.s.occ_smooth(me); let e = tm.entry("occSmooth").or_default(); e.0 += t.elapsed().as_secs_f64()*1e3; e.1 += 1; }
                        if i % 4 == 0 { let t = clk(); let mut zt = std::mem::take(&mut app.zt); app.s.zone_flush(&mut zt, false, 0.0, &|| 0.0); app.zt = zt; let e = tm.entry("zoneFlush").or_default(); e.0 += t.elapsed().as_secs_f64()*1e3; e.1 += 1; }
                        if i % 12 == 0 { let t = clk(); let mut zt = std::mem::take(&mut app.zt); app.s.cut_flush(&mut zt, 0.0, &|| 0.0); app.zt = zt; let e = tm.entry("cutFlush").or_default(); e.0 += t.elapsed().as_secs_f64()*1e3; e.1 += 1; }
                    }
                };
                run(&mut app, 120, &mut tm);
                for fi in 0..app.s.g.fronts.len() {
                    let t = match app.s.g.fronts[fi].t { Some(t) => t, None => continue };
                    let rs = app.s.terr(t).clone(); if rs.is_empty() { continue; }
                    let (mut cx, mut cy) = (0f32, 0f32);
                    for &r in &rs { let l = app.w.lp(r as usize); cx += l[0]; cy += l[1]; }
                    cx /= rs.len() as f32; cy /= rs.len() as f32;
                    let mut pl = vec![]; let mut a = -1.0f32; while a <= 1.001 { pl.push([cx + a * 8.0, cy + (a * 3.0).sin()]); a += 0.1; }
                    app.g_plan(fi, pl);
                }
                tm.clear();
                let t0 = clk(); app.s.exec_plans(); let ex = t0.elapsed().as_secs_f64()*1e3;
                let t1 = clk(); run(&mut app, 300, &mut tm); let tot = t1.elapsed().as_secs_f64()*1e3 + ex;
                let mut out = format!("{{\"divs\":{},\"totalMs\":{:.0},\"msPerTick\":{:.2},\"execMs\":{:.1}", app.s.g.divs.len(), tot, tot/300.0, ex);
                for (k, (ms, c)) in &tm { out += &format!(",\"{}\":{{\"ms\":{:.0},\"calls\":{},\"perCall\":{:.3}}}", k, ms, c, ms / *c as f64); }
                out += "}";
                println!("{}", out);
            }
            "speed" => { app.cmd("speed", p[1].parse().unwrap(), 0, ""); }
            "frames" => {
                let nn: usize = p[1].parse().unwrap();
                for _ in 0..nn {
                    now += 50.0;
                    app.frame(now);
                }
            }
            "route" => {
                // route <lon0> <lat0> <lon1> <lat1> <n>: n new divisions at the start ordered to the target
                let f: Vec<f32> = p[1..5].iter().map(|v| v.parse().unwrap()).collect();
                let nn: usize = p[5].parse().unwrap();
                let m = |lon: f32, lat: f32| ((lon + 180.0) / 360.0 * 2000.0, (90.0 - lat) / 180.0 * 1000.0);
                let (sx, sy) = m(f[0], f[1]);
                let (tx, ty) = m(f[2], f[3]);
                let sr = app.s.region_at(sx, sy);
                let tr = app.s.region_at(tx, ty);
                eprintln!("regions {} -> {}  road grid {}", sr, tr, app.w.road.len());
                let mut cells = std::collections::HashMap::new();
                for _ in 0..nn {
                    let di = app.s.new_div(sr as u32, Some(sx), Some(sy), true);
                    let ok = app.s.order_div(di, tx, ty, tr as u32, true);
                    let d = app.s.g.divs[di].clone();
                    let (mut on, mut tot, mut px, mut py) = (0.0f32, 0.0f32, sx, sy);
                    let mut used = std::collections::HashSet::new();
                    for q in &d.path {
                        let n = 8;
                        for i in 0..n {
                            let t = (i as f32 + 0.5) / n as f32;
                            let (x, y) = (px + (q[0] - px) * t, py + (q[1] - py) * t);
                            let l = geopolit::divs::km_dist(px, py, q[0], q[1]) / n as f32;
                            tot += l;
                            let rc = app.s.road_at(x, y);
                            if rc > 0 { on += l; used.insert(((x * 512.0 / 1000.0) as i32, (y * 512.0 / 1000.0) as i32)); }
                        }
                        px = q[0];
                        py = q[1];
                    }
                    for c in &used { *cells.entry(*c).or_insert(0) += 1; }
                    let straight = geopolit::divs::km_dist(sx, sy, tx, ty);
                    eprintln!("div {} ok {} pts {} km {:.0} (straight {:.0}) on roads {:.0}% eta {:.1} h", d.id, ok, d.path.len(), tot, straight, on / tot.max(1.0) * 100.0, app.s.div_eta(&d));
                }
                let shared = cells.values().filter(|&&v| v > 1).count();
                eprintln!("road cells used {} shared by >1 division {}", cells.len(), shared);
                app.started = true;
            }
            "detbench" => {
                // decode every tile, report the slowest; then the slowest house sub-tile of the densest tile
                use geopolit::detail::{Detail, TX, TY};
                let mut worst = (0.0f64, 0usize, 0usize);
                let mut tot = 0.0;
                for t in 0..TX * TY {
                    let mut d = Detail::open(&format!("{}/roads.bin", dir), 0);
                    let t0 = std::time::Instant::now();
                    d.ensure(&[(t, 0.0)], 0.0, 0.0, 1e9);
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    tot += ms;
                    let n = d.tiles.get(&(t as u32)).and_then(|x| x.roads.as_ref()).map(|r| r.segs.len()).unwrap_or(0);
                    if ms > worst.0 { worst = (ms, t, n); }
                }
                eprintln!("decode all {:.0} ms, worst tile {} {:.1} ms ({} segs)", tot, worst.1, worst.0, worst.2);
            }
            "give" => {
                // give <from iso> <to iso>: every region of one country to another, then save + reload
                let a = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let b = app.w.nations.iter().position(|n| n.iso == p[2]).unwrap() as u16;
                for r in 0..app.w.nreg() { if app.s.g.owner[r] == a { app.s.g.owner[r] = b; } }
                let js = app.s.save_json();
                app.cmd("restart", 0, 0, "");
                eprintln!("reload {}", app.cmd("load", 0, 0, &js));
            }
            "cvt" => {
                let t0 = std::time::Instant::now();
                let r = match p[1] {
                    "places" => geopolit::content::cvt_places(p[2], p[3]),
                    "bld" => geopolit::content::cvt_buildings(p[2], p[3], p[4]),
                    _ => geopolit::content::cvt_relief(p[2], p[3]),
                };
                eprintln!("cvt {} -> {:?} in {:?}", p[1], r, t0.elapsed());
            }
            "c" => {
                // c <cmd> <a> <b> [s]: any core command
                let r = app.cmd(p[1], p[2].parse().unwrap(), p[3].parse().unwrap(), p.get(4).copied().unwrap_or(""));
                eprintln!("cmd {} -> {}", p[1], r);
            }
            "globe" => { app.cmd("globe", p[1].parse().unwrap(), 0, ""); }
            // pantime <n>: average time of n frames while the camera pans (GPU finished)
            "pantime" => {
                use glow::HasContext;
                let nn: usize = p[1].parse().unwrap();
                let t = std::time::Instant::now();
                for _ in 0..nn {
                    now += 16.0;
                    app.pan(3.0, 1.0);
                    app.frame(now);
                    unsafe { app.r.as_ref().unwrap().gl.finish() };
                }
                eprintln!("pan frame {:.2} ms", t.elapsed().as_secs_f64() * 1e3 / nn as f64);
            }
            "wait" => { let n: usize = p[1].parse().unwrap(); for _ in 0..n { now += 16.0; app.frame(now); } }
            "look" => {
                // look <lon> <lat> <k>: centre the camera there (and load the close-zoom tiles)
                let (lon, lat, k): (f32, f32, f32) = (p[1].parse().unwrap(), p[2].parse().unwrap(), p[3].parse().unwrap());
                let (x, y) = ((lon + 180.0) / 360.0 * 2000.0, (90.0 - lat) / 180.0 * 1000.0);
                app.cam.k = k;
                let kd = app.kk();
                app.cam.x = sw as f32 / 2.0 - x * kd;
                app.cam.y = sh as f32 / 2.0 - y * kd;
                for _ in 0..400 {
                    now += 16.0;
                    app.frame(now);
                    if !app.det_busy { break; }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
            "zoom" => {
                app.zoom(p[1].parse().unwrap(), sw as f32 / 2.0, sh as f32 / 2.0);
            }
            "peace" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                app.cmd("peace", i as i64, 0, "");
                app.pc_set_rect(0.0, 0.0, sw as f32 * 0.7, sh as f32);
                eprintln!("{}", app.s.pc_state_json());
            }
            "pcall" => { app.cmd("pcall", 1, 0, ""); }
            // occ <x iso> <n> <r>: the player occupies discs of radius r (map units) around n of x's provinces
            "occ" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let n: usize = p[2].parse().unwrap();
                let rr: f32 = p[3].parse().unwrap();
                let me = p.get(4).map(|iso| app.w.nations.iter().position(|n| n.iso == *iso).unwrap() as u16).unwrap_or(app.s.g.player);
                let regs: Vec<u32> = app.s.terr(i).iter().take(n).cloned().collect();
                for r in regs {
                    let lp = app.w.lp(r as usize);
                    let mut t = 0.0f32;
                    while t < 6.28 { app.s.occ_paint(me, lp[0] + rr * 0.6 * t.cos(), lp[1] + rr * 0.6 * t.sin(), rr); t += 0.5; }
                    app.s.occ_paint(me, lp[0], lp[1], rr);
                }
                let b = std::mem::take(&mut app.s.dbl);
                for (bx, o) in b { app.s.occ_smooth_box(o, bx); }
                app.s.zone_full = true;
            }
            // offer <iso> <total 0/1>: that enemy names its terms to the player
            "offer" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                app.s.offer_peace(i, p[2] == "1");
                app.pc_set_rect(0.0, 0.0, sw as f32 * 0.7, sh as f32);
                eprintln!("{}", app.s.pc_state_json());
            }
            // gozone: the player's nearest division is sent into land annexed by treaty (a zone inside a foreign province)
            "gozone" => {
                let me = app.s.g.player;
                let zi = app.s.g.zones.iter().position(|z| z.k == 'a' && z.o == me && z.c > 0 && app.s.g.owner[z.r as usize] != me).expect("no annexed part");
                let k = (0..app.s.ctl.len()).find(|&k| app.s.ctl[k] as usize == zi + 1).unwrap();
                let gw = geopolit::world::GW;
                let (tx, ty) = (((k % gw) as f32 + 0.5) * 2000.0 / gw as f32, ((k / gw) as f32 + 0.5) * 1000.0 / 2048.0);
                let r = app.s.g.zones[zi].r;
                let di = (0..app.s.g.divs.len()).filter(|&i| app.s.g.divs[i].o == me).min_by(|&a, &b| {
                    let (da, db) = (&app.s.g.divs[a], &app.s.g.divs[b]);
                    ((da.x - tx).powi(2) + (da.y - ty).powi(2)).partial_cmp(&((db.x - tx).powi(2) + (db.y - ty).powi(2))).unwrap()
                }).unwrap();
                app.s.ao = me;
                let ok = app.s.order_div(di, tx, ty, r, false);
                eprintln!("gozone reg {} owner {} -> order {} path {} toasts {:?}", r, app.s.g.owner[r as usize], ok, app.s.g.divs[di].path.len(), app.s.toasts);
                for _ in 0..600 { app.hour_tick(); }
                let d = &app.s.g.divs[di];
                eprintln!("after: at {:.2},{:.2} target {:.2},{:.2} path left {} toasts {:?}", d.x, d.y, tx, ty, d.path.len(), app.s.toasts);
            }
            // revwatch <enemy iso> <hours>: the player has no divisions; counts cells of the player's land the enemy
            // held that came back to the player with no troops of its own
            "revwatch" => {
                let x = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let hrs: usize = p[2].parse().unwrap();
                let me = app.s.g.player;
                let idx: Vec<usize> = (0..app.s.g.divs.len()).filter(|&i| app.s.g.divs[i].o == me).collect();
                app.s.remove_divs(idx);
                let n = app.s.ctl.len();
                let mut held = vec![false; n];
                let (mut back, mut maxh) = (0usize, 0usize);
                for h in 0..hrs {
                    app.hour_tick();
                    now += 60000.0;
                    app.s.now_ms = now;
                    app.s.step_pockets();
                    let b = std::mem::take(&mut app.s.dbl);
                    for (bx, o) in b { app.s.occ_smooth_box(o, bx); }
                    let mut cnt = 0;
                    for k in 0..n {
                        let rg = app.w.reg[k];
                        if rg == 0 || app.s.g.owner[rg as usize - 1] != me { held[k] = false; continue; }
                        let c = app.s.ctrl_of(k);
                        if c == x { held[k] = true; cnt += 1; } else if held[k] && c == me { back += 1; held[k] = false; }
                    }
                    maxh = maxh.max(cnt);
                    if h % 48 == 0 { eprintln!("h{} enemy holds {} cells of ours, came back so far {}", h, cnt, back); }
                }
                eprintln!("revwatch: max held {} came back {} war {:?}", maxh, back, app.s.g.war);
            }
            // held <land iso> <by iso>: cells of the land's original provinces that `by` controls
            "heldby" => {
                let a = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let b = app.w.nations.iter().position(|n| n.iso == p[2]).unwrap() as u16;
                let mut c = 0;
                for k in 0..app.s.ctl.len() {
                    let rg = app.w.reg[k];
                    if rg != 0 && app.w.regions[rg as usize - 1].nat == a && app.s.ctrl_of(k) == b { c += 1; }
                }
                eprintln!("heldby {} {}: {} cells", p[1], p[2], c);
            }
            // goann <iso>: the player's nearest division is sent into a piece of the player's province annexed by <iso>
            "goann" => {
                let x = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let me = app.s.g.player;
                let zi = match app.s.g.zones.iter().position(|z| z.k == 'a' && z.o == x && z.c > 0 && app.s.g.owner[z.r as usize] == me) { Some(z) => z, None => { eprintln!("goann: no annexed piece"); continue; } };
                let k = (0..app.s.ctl.len()).find(|&k| app.s.ctl[k] as usize == zi + 1).unwrap();
                let gw = geopolit::world::GW;
                let (tx, ty) = (((k % gw) as f32 + 0.5) * 2000.0 / gw as f32, ((k / gw) as f32 + 0.5) * 1000.0 / 2048.0);
                let r = app.s.g.zones[zi].r;
                let di = (0..app.s.g.divs.len()).filter(|&i| app.s.g.divs[i].o == me).min_by(|&a, &b| {
                    let (da, db) = (&app.s.g.divs[a], &app.s.g.divs[b]);
                    ((da.x - tx).powi(2) + (da.y - ty).powi(2)).partial_cmp(&((db.x - tx).powi(2) + (db.y - ty).powi(2))).unwrap()
                }).unwrap();
                app.s.ao = me;
                app.s.toasts.clear();
                let before = app.s.g.zones[zi].c;
                let ok = app.s.order_div(di, tx, ty, r, false);
                for _ in 0..300 { app.hour_tick(); }
                eprintln!("goann: order {} toasts {:?} zone cells {} -> {}", ok, app.s.toasts, before, app.s.g.zones[zi].c);
            }
            "killdivs" => {
                let x = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let idx: Vec<usize> = (0..app.s.g.divs.len()).filter(|&i| app.s.g.divs[i].o == x).collect();
                app.s.remove_divs(idx);
            }
            "divcount" => {
                for iso in &p[1..] {
                    let x = app.w.nations.iter().position(|n| n.iso == *iso).unwrap() as u16;
                    let ops = app.s.g.fronts.iter().filter(|f| f.o == x && f.exec).count();
                    eprintln!("divcount {}: money {:.0} inc/day {:.0} divcost {:.0} | {} divs, army reserve {:.0}k, fronts attacking {}, held {:.1}%", iso, app.s.g.nat[x as usize].money, app.s.income(x), app.s.div_cost_of(x), app.s.g.divs.iter().filter(|d| d.o == x).count(), app.s.g.nat[x as usize].army / 1000.0, ops, app.s.held_frac(x) * 100.0);
                }
            }
            // prof <hours>: simulation profile (hour_tick parts) over that many hours, plus divisions on the map
            "prof" => {
                let nn: usize = p[1].parse().unwrap();
                app.pf_acc.clear();
                app.pf_ticks = 0;
                geopolit::front::RQ_STAT.with(|st| *st.borrow_mut() = (0, 0, 0.0));
                let t = std::time::Instant::now();
                let mut hs: Vec<(f64, i64)> = Vec::new();
                for _ in 0..nn {
                    let th = std::time::Instant::now();
                    app.hour_tick();
                    hs.push((th.elapsed().as_secs_f64() * 1e3, app.s.g.hour % 24));
                    now += 1.0;
                    app.s.now_ms = now;
                    app.s.step_pockets();
                    let b = std::mem::take(&mut app.s.dbl);
                    for (bx, o) in b { app.s.occ_smooth_box(o, bx); }
                }
                let el = t.elapsed().as_secs_f64() * 1e3;
                let mut v: Vec<(&str, f64)> = app.pf_acc.iter().map(|(k, v)| (*k, *v)).collect();
                v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
                eprintln!("prof: {} divs, {:.2} ms/hour", app.s.g.divs.len(), el / nn as f64);
                let mut hs2 = hs.clone(); hs2.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
                eprintln!("  slowest hours: {:?}", hs2.iter().take(8).map(|x| format!("{:.1}ms@h{}", x.0, x.1)).collect::<Vec<_>>());
                let mut byh = [0f64; 24]; for x in &hs { byh[x.1 as usize] += x.0; }
                eprintln!("  by hour of day: {:?}", byh.iter().map(|v| (v / (nn as f64 / 24.0)).round() as i64).collect::<Vec<_>>());
                geopolit::front::RQ_STAT.with(|st| { let st = st.borrow(); if st.0 > 0 { eprintln!("  RQ routes {} own-fail {} ms {:.0} ({:.2} ms each), queue left {}", st.0, st.1, st.2, st.2 / st.0 as f64, app.s.rq.len()); } });
                for (k, ms) in v.iter().take(25) { eprintln!("  {:<28} {:8.3} ms/hour", k, ms / nn as f64); }
            }
            // rt <frames> <speed>: real game loop (16 ms frames) at that speed; CPU per frame by system
            "rt" => {
                use glow::HasContext;
                let nn: usize = p[1].parse().unwrap();
                app.cmd("speed", p[2].parse().unwrap(), 0, "");
                app.paused = false;
                for _ in 0..5 { now += 16.0; app.frame(now); }
                unsafe { app.r.as_ref().unwrap().gl.finish() };
                app.pf_acc.clear();
                app.pf_ticks = 0;
                app.pf_t0 = 1e15;
                let h0 = app.s.g.hour;
                let t = std::time::Instant::now();
                let mut worst = 0f64;
                for _ in 0..nn {
                    let tf = std::time::Instant::now();
                    now += 16.0;
                    app.frame(now);
                    unsafe { app.r.as_ref().unwrap().gl.finish() };
                    worst = worst.max(tf.elapsed().as_secs_f64() * 1e3);
                }
                let el = t.elapsed().as_secs_f64() * 1e3;
                let mut v: Vec<(&str, f64)> = app.pf_acc.iter().map(|(k, v)| (*k, *v)).collect();
                v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
                eprintln!("rt: {} divs, {:.1} ms/frame (worst {:.0}), game hours {} in {} frames", app.s.g.divs.len(), el / nn as f64, worst, app.s.g.hour - h0, nn);
                for (k, ms) in v.iter().take(20) { eprintln!("  {:<24} {:8.3} ms/frame", k, ms / nn as f64); }
            }
            // bigplan <iso>: a wide arrow across the whole enemy (west to east through its middle) for every front
            "bigplan" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let rs = app.s.terr(i).clone();
                let (mut x0, mut x1, mut y0, mut y1) = (1e9f32, -1e9f32, 1e9f32, -1e9f32);
                for &r in &rs { let lp = app.w.lp(r as usize); x0 = x0.min(lp[0]); x1 = x1.max(lp[0]); y0 = y0.min(lp[1]); y1 = y1.max(lp[1]); }
                let mut pl = vec![];
                let mut t = 0.0f32;
                while t <= 1.0 { pl.push([x0 + (x1 - x0) * t, y0 + (y1 - y0) * (0.5 + 0.3 * (t * 3.0).sin())]); t += 0.05; }
                app.s.make_plan(pl);
                app.s.exec_plans();

            }
            // atkfar: distances of the player's attackers from the start of their front's arrow
            "atkfar" => {
                let me = app.s.g.player;
                for f in app.s.g.fronts.iter().filter(|f| f.o == me && f.exec) {
                    let p0 = f.plan.as_ref().and_then(|p| p.first().copied()).unwrap_or([0.0, 0.0]);
                    let mut v: Vec<f32> = f.atk.iter().filter_map(|&id| app.s.div_index(id)).map(|i| { let d = &app.s.g.divs[i]; (d.x - p0[0]).hypot(d.y - p0[1]) }).collect();
                    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    eprintln!("atkfar: front divs {} attackers {} dist from arrow start {:?}", f.divs.len(), v.len(), v.iter().map(|x| x.round() as i32).collect::<Vec<_>>());
                }
            }
            // planll lon0 lat0 lon1 lat1: an arrow between two points (degrees), then the offensive starts
            "planll" => {
                let v: Vec<f32> = p[1..5].iter().map(|x| x.parse().unwrap()).collect();
                let to = |lon: f32, lat: f32| [(lon + 180.0) / 360.0 * 2000.0, (90.0 - lat) / 180.0 * 1000.0];
                let (a, b) = (to(v[0], v[1]), to(v[2], v[3]));
                let pl: Vec<[f32; 2]> = (0..=20).map(|i| { let t = i as f32 / 20.0; [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] }).collect();
                app.s.make_plan(pl);
                app.s.exec_plans();
                for f in app.s.g.fronts.iter() { if f.o == app.s.g.player && (f.exec || f.plan.is_some()) { eprintln!("plan exec {} area cells {}", f.exec, app.s.parea.get(&f.id).map(|a| a.cells.len()).unwrap_or(0)); } }
            }
            // pcdraw x0 y0 x1 y1: one brush stroke on screen (down, a single move, up)
            "pcdraw" => {
                let v: Vec<f32> = p[1..5].iter().map(|x| x.parse().unwrap()).collect();
                app.pc_touch(0, v[0], v[1]);
                app.pc_touch(1, v[2], v[3]);
                app.pc_touch(2, v[2], v[3]);
            }
            "pcsign" => { app.cmd("pcsign", 0, 0, ""); }
            "debug" => { app.cmd("debug", 0, 0, ""); }
            "ui" => eprintln!("{}", app.ui_json()),
            "uidraw" => {
                // UI path: toolbar mode + touch drag in screen coords + toasts
                app.cmd("draw", 0, 0, p[1]);
                let v: Vec<f32> = p[2..6].iter().map(|x| x.parse().unwrap()).collect();
                app.draw_touch(0, v[0], v[1]);
                for i in 1..=20 { let t = i as f32 / 20.0; app.draw_touch(1, v[0] + (v[2] - v[0]) * t, v[1] + (v[3] - v[1]) * t); }
                app.draw_touch(2, v[2], v[3]);
                eprintln!("after draw: {}", app.ui_json());
            }
            "uitap" => {
                app.cmd("draw", 0, 0, p[1]);
                let (x, y): (f32, f32) = (p[2].parse().unwrap(), p[3].parse().unwrap());
                app.draw_touch(0, x, y);
                app.draw_touch(2, x, y);
                eprintln!("after tap: {}", app.ui_json());
            }
            "exec" => { app.cmd("exec", 0, 0, ""); eprintln!("after exec: {}", app.ui_json()); }
            "cov" => {
                // coverage: front sample points without any of our divisions within 1.6 units (by real position and by assigned post)
                for fi in 0..app.s.g.fronts.len() {
                    let t = match app.s.g.fronts[fi].t { Some(t) => t, None => continue };
                    let pts = match app.s.front_geom(t) { Some(g) => g.0, None => continue };
                    let ds = app.s.plan_divs(&app.s.g.fronts[fi]);
                    let (mut gp, mut gc, mut n) = (0, 0, 0);
                    let ll: f32 = (1..pts.len()).map(|i| (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1])).filter(|&d| d <= 3.0).sum();
                    let thr = ll / ds.len().max(1) as f32 * 0.75 + 0.5;
                    for q in pts.iter().step_by(2) {
                        n += 1;
                        let near = |f: &dyn Fn(usize) -> Option<(f32, f32)>| ds.iter().filter_map(|&d| f(d)).any(|(x, y)| (x - q[0]).hypot(y - q[1]) < thr);
                        if !near(&|d| Some((app.s.g.divs[d].x, app.s.g.divs[d].y))) { gp += 1; }
                        if !near(&|d| app.s.g.divs[d].cv.map(|c| (c[0], c[1]))) { gc += 1; }
                    }
                    eprintln!("front {} len {:.0} thr {:.2} pts {} gaps(pos) {} gaps(post) {} divs {}", fi, ll, thr, n, gp, gc, ds.len());
                }
            }
            "jump" => {
                // run N hours and count post reassignments (cv moved > 0.3) of divisions that had a post
                let nn: usize = p[1].parse().unwrap();
                let (mut jumps, mut moved) = (0, 0f32);
                for _ in 0..nn {
                    let before: Vec<(u32, Option<[f32; 2]>, f32, f32)> = app.s.g.divs.iter().map(|d| (d.id, d.cv, d.x, d.y)).collect();
                    app.hour_tick();
                    now += 1.0;
                    app.s.now_ms = now;
                    app.s.step_pockets();
                    let b = std::mem::take(&mut app.s.dbl);
                    for (bx, o) in b {
                        app.s.occ_smooth_box(o, bx);
                    }
                    for (d, b) in app.s.g.divs.iter().zip(before.iter()) {
                        if d.id != b.0 { continue; }
                        if let (Some(a), Some(c)) = (b.1, d.cv) { if (a[0] - c[0]).hypot(a[1] - c[1]) > 0.3 { jumps += 1; } }
                        moved += (d.x - b.2).hypot(d.y - b.3);
                    }
                }
                eprintln!("{} h: reassignments {} total move {:.1}", nn, jumps, moved);
            }
            "zcheck" => {
                let clock = app.clock;
                let mut zt = std::mem::take(&mut app.zt);
                app.s.zone_flush(&mut zt, false, 0.0, &clock);
                let (a, b) = (zt.zid.clone(), zt.ff.clone());
                app.s.zone_flush(&mut zt, true, 0.0, &clock);
                let re = |v: u16| if v < 32768 { v } else { 0 }; let dz = a.iter().zip(zt.zid.iter()).filter(|(x, y)| re(**x) != re(**y)).count();
                let dr: usize = (0..a.len()).filter(|&k| zt.zid[k] != 0 && zt.zid[k] < 32768 && (b[k] as i32 - zt.ff[k] as i32).abs() > 1).count();
                eprintln!("real-id diffs {} ff diffs on zone cells {}", dz, dr);
                let df = b.iter().zip(zt.ff.iter()).filter(|(x, y)| (**x as i32 - **y as i32).abs() > 1).count();
                let nz = zt.zid.iter().filter(|v| **v != 0).count();
                eprintln!("zcheck: zone cells {} zid diffs {} ff diffs {}", nz, dz, df);
                app.zt = zt;
            }
            "fgt" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let t = std::time::Instant::now();
                for _ in 0..10 { let _ = app.s.front_geom(i); }
                eprintln!("front_geom {} x10 {:?}", p[1], t.elapsed());
            }
            "desel" => { app.s.sels.clear(); app.s.sel_div = None; }
            "tapnat" => {
                // tap a free point controlled by nation (mode 0) or its land occupied by us (mode 1)
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                let r = app.cmd("scr", i as i64, p[2].parse().unwrap(), "");
                eprintln!("scr {}", r);
                if let Some((x, y)) = r.split_once(',') { let t = app.tap(x.parse().unwrap(), y.parse().unwrap()); eprintln!("tap -> {} | panel {}", t, app.ui_json().split("\"panel\"").nth(1).unwrap_or("").chars().take(300).collect::<String>()); }
            }
            "strays" => {
                // connected components of cells we hold inside the given nation's original land
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let me = app.s.g.player;
                let (gw, gh) = (geopolit::world::GW, geopolit::world::GH);
                let mut seen = vec![false; gw * gh];
                let mut comps: Vec<(usize, usize, usize)> = vec![];
                for k in 0..gw * gh {
                    let rg = app.w.reg[k];
                    if seen[k] || rg == 0 || app.w.regions[rg as usize - 1].nat != i || app.s.ctrl_of(k) != me { continue; }
                    let mut st = vec![k]; seen[k] = true; let mut n = 0;
                    while let Some(c) = st.pop() {
                        n += 1;
                        for q in [c.wrapping_sub(1), c + 1, c.wrapping_sub(gw), c + gw] {
                            if q >= gw * gh || seen[q] { continue; }
                            let r2 = app.w.reg[q];
                            if r2 == 0 || app.w.regions[r2 as usize - 1].nat != i || app.s.ctrl_of(q) != me { continue; }
                            seen[q] = true; st.push(q);
                        }
                    }
                    comps.push((n, k % gw, k / gw));
                }
                comps.sort();
                eprintln!("components {}: {:?}", comps.len(), comps.iter().take(15).collect::<Vec<_>>());
            }
            "cell" => {
                let (x, y): (usize, usize) = (p[1].parse().unwrap(), p[2].parse().unwrap());
                let k = y * geopolit::world::GW + x;
                let rg = app.w.reg[k];
                let r = rg as usize - 1;
                eprintln!("cell reg {} name {} nat {} owner {} rc {} ctl {} ctrl_of {}", rg, app.s.rn[r], app.w.regions[r].nat, app.s.g.owner[r], app.w.rc[r], app.s.ctl[k], app.s.ctrl_of(k));
                if app.s.ctl[k] != 0 { let z = &app.s.g.zones[app.s.ctl[k] as usize - 1]; eprintln!("zone r {} o {} k {} c {}", z.r, z.o, z.k, z.c); }
            }
            "lakeroute" => {
                // order division 0 across the biggest lake near (x0,y0)->(x1,y1) and count path samples inside lakes
                let v: Vec<f32> = p[1..5].iter().map(|x| x.parse().unwrap()).collect();
                let d0 = 0usize;
                app.s.g.divs[d0].x = v[0]; app.s.g.divs[d0].y = v[1];
                let r = app.s.region_at(v[2], v[3]); if r < 0 { eprintln!("route target in water"); continue; }
                let ok = app.s.order_div(d0, v[2], v[3], r as u32, false);
                let path = app.s.g.divs[d0].path.clone();
                let (mut x, mut y, mut inl, mut n) = (v[0], v[1], 0, 0);
                for q in &path {
                    for t in 0..20 { let f = t as f32 / 20.0; let (px, py) = (x + (q[0]-x)*f, y + (q[1]-y)*f); n += 1;
                        if app.w.lakes.iter().any(|l| px >= l.bb[0] && px <= l.bb[2] && py >= l.bb[1] && py <= l.bb[3] && geopolit::world::point_in_rings(&l.rings, px, py)) { inl += 1; } }
                    x = q[0]; y = q[1];
                }
                let zero = app.w.reg[app.s.cell_at(1600.0, 203.0)] as usize; eprintln!("path {:?}", path.iter().map(|q| (q[0] as i32, q[1] as i32, q[2] as i32)).collect::<Vec<_>>());
                { let (mut x, mut y) = (v[0], v[1]); for q in &path { let mut bad = 0; for t in 0..40 { let f = t as f32/40.0; let k = app.s.cell_at(x+(q[0]-x)*f, y+(q[1]-y)*f); if app.w.reg[k]==0 { bad+=1; } } eprintln!("seg -> ({:.1},{:.1}) water samples {}", q[0], q[1], bad); x=q[0]; y=q[1]; } }
                eprintln!("route ok {} points {} samples {} in lakes {} | water cells {}", ok, path.len(), n, inl, zero);
            }
            "atk" => {
                for f in &app.s.g.fronts { if f.o == app.s.g.player || f.t == Some(app.s.g.player) { eprintln!("front o {} t {:?} divs {} atk {} exec {}", f.o, f.t, f.divs.len(), f.atk.len(), f.exec); } }
                let c: usize = app.s.cover.values().map(|v| v.iter().filter(|s| s.d != 0).count()).sum();
                let g: usize = app.s.cover.values().map(|v| v.iter().filter(|s| s.d == 0).count()).sum();
                eprintln!("cover slots filled {} empty {}", c, g);
            }
            "scr" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                eprintln!("scr {}", app.cmd("scr", i as i64, p[2].parse().unwrap(), ""));
            }
            "own" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                for r in 0..app.w.nreg() { if app.w.regions[r].nat == i { let zs: Vec<_> = app.s.g.zones.iter().filter(|z| z.r as usize == r).map(|z| (z.o, z.k, z.c)).collect(); eprintln!("r{} owner {} zones {:?}", r, app.s.g.owner[r], zs); } }
            }
            "sel" => {
                // select divisions by index range [a, b)
                let (a, b): (usize, usize) = (p[1].parse().unwrap(), p[2].parse().unwrap());
                app.s.sels = app.s.g.divs.iter().skip(a).take(b - a).map(|d| d.id).collect();
            }
            "frontsel" => {
                // front against a nation for the current selection (keeps the selection)
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                let r = app.s.terr(i as u16)[0];
                let lp = app.w.lp(r as usize);
                app.s.front_on_nation(lp[0], lp[1]);
            }
            "fstat" => {
                for f in app.s.g.fronts.clone() {
                    let ds = app.s.plan_divs(&f);
                    let (mut mv, mut at, mut idle, mut nocv) = (0, 0, 0, 0);
                    for &d in &ds {
                        let dv = &app.s.g.divs[d];
                        match dv.cv {
                            None => nocv += 1,
                            Some(c) => {
                                if !dv.path.is_empty() { mv += 1; } else if (dv.x - c[0]).hypot(dv.y - c[1]) < 0.35 { at += 1; } else { idle += 1; }
                            }
                        }
                    }
                    let still = ds.iter().filter(|&&d| app.s.g.divs[d].path.is_empty()).count();
                    eprintln!("front {} t {:?} exec {} divs {} moving {} at_post {} idle_away {} no_post {} (no path {})", f.id, f.t, f.exec, ds.len(), mv, at, idle, nocv, still);
                }
            }
            "ord" => {
                let id: u32 = p[1].parse().unwrap();
                let di = app.s.div_index(id).unwrap();
                let c = app.s.g.divs[di].cv.unwrap();
                let r = app.s.region_at(c[0], c[1]);
                let dr = app.s.g.divs[di].r;
                let ok = app.s.order_div(di, c[0], c[1], r as u32, false);
                eprintln!("order {} -> {} path {} toasts {:?} | from reg {} nb {:?}", id, ok, app.s.g.divs[di].path.len(), app.s.toasts, dr, app.w.nb[dr as usize]);
            }
            "saveload" => {
                let j = app.cmd("save", 0, 0, "");
                let r = app.cmd("load", 0, 0, &j);
                eprintln!("saveload {} bytes -> {}", j.len(), r);
            }
            "idle" => {
                let me = app.s.g.player;
                let n = app.s.g.divs.len();
                let mut shown = 0;
                for d in 0..n {
                    let dv = app.s.g.divs[d].clone();
                    if let Some(c) = dv.cv { if dv.path.is_empty() && (dv.x - c[0]).hypot(dv.y - c[1]) >= 0.35 && shown < 6 {
                        shown += 1;
                        let k = app.s.cell_at(c[0], c[1]); let kd = app.s.cell_at(dv.x, dv.y);
                        let r = app.s.region_at(c[0], c[1]);
                        app.s.route_own = true; let g1 = app.s.grid_route(dv.x, dv.y, c[0], c[1]).map(|g| g.len()); app.s.route_own = false;
                        let g2 = app.s.grid_route(dv.x, dv.y, c[0], c[1]).map(|g| g.len());
                        eprintln!("div {} o {} enc {} eng {} at ({:.2},{:.2}) reg {} cellreg {} ctrl {} | post ({:.2},{:.2}) reg {} cellreg {} ctrl {} can {} | own {:?} any {:?} hold {} pf {} wait {}", dv.id, dv.o, dv.enc, dv.eng, dv.x, dv.y, dv.r, app.w.reg[kd], app.s.ctrl_of(kd), c[0], c[1], r, app.w.reg[k], app.s.ctrl_of(k), r >= 0 && app.s.can_enter(r as u32), g1, g2, dv.hold, dv.pf, dv.wait);
                        let _ = me;
                    }}
                }
            }
            "atkst" => {
                for f in app.s.g.fronts.clone() {
                    if !f.exec { continue; }
                    let left = app.s.parea.get(&f.id).map(|a| (a.left, a.cells.len()));
                    eprintln!("front {} atk {:?} area left {:?}", f.id, f.atk.len(), left);
                    for d in app.s.atk_divs(&f) {
                        let dv = &app.s.g.divs[d];
                        eprintln!("  atk div {} ({:.2},{:.2}) path {} tk {:?} ln {:?} pf {} hold {}", dv.id, dv.x, dv.y, dv.path.len(), dv.tk, dv.ln, dv.pf, dv.hold);
                    }
                }
            }
            "drawfront" => {
                // line along the border with a nation, pushed `off` map units into its land (as a player would draw it)
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let off: f32 = p[2].parse().unwrap();
                let (pts, _) = app.s.front_geom(i).unwrap();
                let rs = app.s.terr(i).clone();
                let (mut cx, mut cy) = (0f32, 0f32);
                for &r in &rs { let lp = app.w.lp(r as usize); cx += lp[0]; cy += lp[1]; }
                cx /= rs.len() as f32; cy /= rs.len() as f32;
                let step = (pts.len() / 30).max(1);
                let line: Vec<[f32; 2]> = pts.iter().step_by(step).map(|q| { let (dx, dy) = (cx - q[0], cy - q[1]); let l = dx.hypot(dy).max(1e-6); [q[0] + dx / l * off, q[1] + dy / l * off] }).collect();
                app.s.make_front(line, None);
            }
            "fdivs" => {
                let fid: u32 = p[1].parse().unwrap();
                if let Some(f) = app.s.g.fronts.iter().find(|f| f.id == fid).cloned() {
                    for d in app.s.plan_divs(&f).into_iter().take(6) {
                        let dv = &app.s.g.divs[d];
                        eprintln!("  div {} ({:.2},{:.2}) r {} path {} next {:?} last {:?} cv {:?} hold {} pf {} tk {:?} wait {}", dv.id, dv.x, dv.y, dv.r, dv.path.len(), dv.path.first(), dv.path.last(), dv.cv, dv.hold, dv.pf, dv.tk, dv.wait);
                    }
                }
            }
            "planonly" => {
                // plan arrow through a nation's centroid, between fractions f0..f1 of its width; no execution
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let rs = app.s.terr(i).clone();
                let (mut cy, mut x0, mut x1) = (0f32, 1e9f32, -1e9f32);
                for &r in &rs { let lp = app.w.lp(r as usize); cy += lp[1]; x0 = x0.min(lp[0]); x1 = x1.max(lp[0]); }
                cy /= rs.len() as f32;
                let (f0, f1): (f32, f32) = (p[2].parse().unwrap(), p[3].parse().unwrap());
                let (a, b) = (x0 + (x1 - x0) * f0, x0 + (x1 - x0) * f1);
                let mut pl = vec![]; let mut x = a; while x <= b { pl.push([x, cy]); x += 2.0; }
                app.s.make_plan(pl);
                for f in &app.s.g.fronts { eprintln!("front {} plan {}", f.id, f.plan.is_some()); }
            }
            "toasts" => {
                let mut last = String::new();
                for t in app.s.toasts.drain(..) { if t != last { eprintln!("toast: {}", t); last = t; } }
            }
            "ring" => {
                // occupy a ring of a nation's land around its centroid: the land inside is encircled
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let (r1, r2): (f32, f32) = (p[2].parse().unwrap(), p[3].parse().unwrap());
                let me = app.s.g.player;
                let gw = geopolit::world::GW;
                let cells: Vec<usize> = (0..app.s.ctl.len()).filter(|&k| app.w.reg[k] != 0 && app.s.g.owner[app.w.reg[k] as usize - 1] == i).collect();
                let cx = cells.iter().map(|&k| (k % gw) as f32).sum::<f32>() / cells.len() as f32;
                let cy = cells.iter().map(|&k| (k / gw) as f32).sum::<f32>() / cells.len() as f32;
                let mut inner = 0;
                for &k in &cells {
                    let d = ((k % gw) as f32 - cx).hypot((k / gw) as f32 - cy);
                    if d >= r1 && d <= r2 { let z = app.s.zone_for(app.w.reg[k] as u32 - 1, me); app.s.set_cell(k, z); } else if d < r1 { inner += 1; }
                }
                let _ = me;
                eprintln!("ring: inner enemy cells {}", inner);
            }
            "held" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let me = app.s.g.player;
                let n = (0..app.s.ctl.len()).filter(|&k| app.w.reg[k] != 0 && app.s.g.owner[app.w.reg[k] as usize - 1] == i && app.s.ctrl_of(k) == me).count();
                eprintln!("held cells of {}: {} (pending pockets {})", p[1], n, app.s.anq.len());
            }
            "addfront" => {
                // add divisions [a, b) (by index) to an existing front, as freshly freed reinforcements
                let fid: u32 = p[1].parse().unwrap();
                let (a, b): (usize, usize) = (p[2].parse().unwrap(), p[3].parse().unwrap());
                let ids: Vec<u32> = app.s.g.divs.iter().skip(a).take(b - a).map(|d| d.id).collect();
                for f in app.s.g.fronts.iter_mut() { f.divs.retain(|id| !ids.contains(id)); }
                if let Some(f) = app.s.g.fronts.iter_mut().find(|f| f.id == fid) { f.divs.extend_from_slice(&ids); }
                for d in app.s.g.divs.iter_mut() { if ids.contains(&d.id) { d.cv = None; } }
            }
            "turns" => {
                // run N hours; count divisions whose post moved (> 1 unit) while they were already marching to it
                let nn: usize = p[1].parse().unwrap();
                let mut turned: std::collections::HashSet<u32> = Default::default();
                let mut jumps = 0;
                for _ in 0..nn {
                    let before: Vec<(u32, Option<[f32; 2]>, bool)> = app.s.g.divs.iter().map(|d| (d.id, d.cv, !d.path.is_empty())).collect();
                    app.hour_tick();
                    now += 1.0; app.s.now_ms = now; app.s.step_pockets();
                    let me = app.s.g.player; app.s.occ_smooth(me);
                    for (i, (id, cv, mv)) in before.into_iter().enumerate() {
                        let d = &app.s.g.divs[i];
                        if let (Some(a), Some(b), true) = (cv, d.cv, mv) { if (a[0] - b[0]).hypot(a[1] - b[1]) > 1.0 { turned.insert(id); jumps += 1; } }
                    }
                }
                eprintln!("turns: {} divisions re-targeted while marching ({} times)", turned.len(), jumps);
            }
            "holdst" => {
                for f in app.s.g.fronts.clone() {
                    if f.t.is_none() { continue; }
                    for d in app.s.hold_divs(&f) {
                        let dv = &app.s.g.divs[d];
                        let dist = dv.cv.map(|c| (dv.x - c[0]).hypot(dv.y - c[1]));
                        let ld = f.line.iter().map(|q| (q[0] - dv.x).hypot(q[1] - dv.y)).fold(f32::MAX, f32::min);
                        let cvl = dv.cv.map(|c| f.line.iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(f32::MAX, f32::min));
                        eprintln!("front {} hold div {} ({:.1},{:.1}) path {} to_post {:?} from_line {:.1} post_from_line {:?}", f.id, dv.id, dv.x, dv.y, dv.path.len(), dist, ld, cvl);
                    }
                }
            }
            "gap" => {
                // average / max distance from holders to the nearest attacker (fronts executing a plan)
                for f in app.s.g.fronts.clone() {
                    if !f.exec { continue; }
                    let at: Vec<[f32; 2]> = app.s.atk_divs(&f).iter().map(|&d| [app.s.g.divs[d].x, app.s.g.divs[d].y]).collect();
                    let fol: Vec<f32> = app.s.hold_divs(&f).iter().filter(|&&d| f.fol.contains(&app.s.g.divs[d].id)).map(|&d| { let dv = &app.s.g.divs[d]; at.iter().map(|a| (a[0] - dv.x).hypot(a[1] - dv.y)).fold(f32::MAX, f32::min) }).collect();
                    if !fol.is_empty() { eprintln!("gap front {}: followers {} avg {:.1} max {:.1}", f.id, fol.len(), fol.iter().sum::<f32>() / fol.len() as f32, fol.iter().cloned().fold(0f32, f32::max)); }
                    let ds: Vec<f32> = app.s.hold_divs(&f).iter().map(|&d| { let dv = &app.s.g.divs[d]; at.iter().map(|a| (a[0] - dv.x).hypot(a[1] - dv.y)).fold(f32::MAX, f32::min) }).collect();
                    if ds.is_empty() { continue; }
                    let avg = ds.iter().sum::<f32>() / ds.len() as f32;
                    let mx = ds.iter().cloned().fold(0f32, f32::max);
                    eprintln!("gap front {}: holders {} attackers {} avg {:.1} max {:.1} geom {}", f.id, ds.len(), at.len(), avg, mx, app.s.front_geom(f.t.unwrap()).is_some());
                }
            }
            "planthru" => {
                // arrow from our border with nation a to the centroid of nation b (through whatever lies between)
                let ia = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let ib = app.w.nations.iter().position(|n| n.iso == p[2]).unwrap() as u16;
                let (pts, _) = app.s.front_geom(ia).unwrap();
                let (sx, sy) = (pts.iter().map(|q| q[0]).sum::<f32>() / pts.len() as f32, pts.iter().map(|q| q[1]).sum::<f32>() / pts.len() as f32);
                let rs = app.s.terr(ib).clone();
                let (mut ex, mut ey) = (0f32, 0f32);
                for &r in &rs { let lp = app.w.lp(r as usize); ex += lp[0]; ey += lp[1]; }
                ex /= rs.len() as f32; ey /= rs.len() as f32;
                let pl: Vec<[f32; 2]> = (0..=20).map(|i| { let f = i as f32 / 20.0; [sx + (ex - sx) * f, sy + (ey - sy) * f] }).collect();
                app.s.make_plan(pl);
                for f in &app.s.g.fronts { eprintln!("front {} t {:?} plan {}", f.id, f.t, f.plan.is_some()); }
                app.s.exec_plans();
            }
            "share" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                eprintln!("{} holds {:.1}% of its land, capit {:?}, peace open {}", p[1], app.s.held_share(i) * 100.0, app.s.g.capit, app.s.pc.is_some());
            }
            "occpct" => {
                // occupy the western `f` share of a nation's cells
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let f: f32 = p[2].parse().unwrap();
                let me = app.s.g.player;
                let gw = geopolit::world::GW;
                let mut cells: Vec<usize> = (0..app.s.ctl.len()).filter(|&k| app.w.reg[k] != 0 && app.s.g.owner[app.w.reg[k] as usize - 1] == i).collect();
                cells.sort_by_key(|&k| k % gw);
                let n = (cells.len() as f32 * f) as usize;
                for &k in cells.iter().take(n) { let z = app.s.zone_for(app.w.reg[k] as u32 - 1, me); app.s.set_cell(k, z); }
            }
            "lookfront" => {
                // frame the box around a front's line (plus margin `m` map units)
                let fid: u32 = p[1].parse().unwrap();
                let m: f32 = p[2].parse().unwrap();
                if let Some(f) = app.s.g.fronts.iter().find(|f| f.id == fid) {
                    let (x0, y0, x1, y1) = f.line.iter().fold((1e9f32, 1e9f32, -1e9f32, -1e9f32), |b, q| (b.0.min(q[0]), b.1.min(q[1]), b.2.max(q[0]), b.3.max(q[1])));
                    app.zoom_to_box(x0 - m, y0 - m, x1 + m, y1 + m);
                    now += 2000.0; app.frame(now); now += 800.0; app.frame(now);
                }
            }
            "regpos" => {
                for r in 0..app.w.nreg() { if app.s.rn[r].contains(p[1]) { let lp = app.w.lp(r); eprintln!("reg {} '{}' lp ({:.1},{:.1}) owner {}", r, app.s.rn[r], lp[0], lp[1], app.s.g.owner[r]); } }
            }
            "planpts" => {
                // plan through explicit map points "x,y x,y ..." and execute it; report the area
                let pl: Vec<[f32; 2]> = p[1..].iter().map(|t| { let v: Vec<f32> = t.split(',').map(|x| x.parse().unwrap()).collect(); [v[0], v[1]] }).collect();
                app.s.make_plan(pl);
                app.s.exec_plans();
                for f in app.s.g.fronts.clone() {
                    if let Some(a) = app.s.parea.get(&f.id) {
                        let gw = geopolit::world::GW;
                        let (x0, y0, x1, y1) = a.cells.iter().fold((usize::MAX, usize::MAX, 0, 0), |b, &k| { let (x, y) = (k as usize % gw, k as usize / gw); (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y)) });
                        let sc = 2000.0 / gw as f32;
                        eprintln!("area front {}: {} cells, map box ({:.0},{:.0})-({:.0},{:.0}), attackers {}", f.id, a.cells.len(), x0 as f32 * sc, y0 as f32 * sc, x1 as f32 * sc, y1 as f32 * sc, f.atk.len());
                    }
                }
            }
            "lookbox" => {
                let v: Vec<f32> = p[1..5].iter().map(|x| x.parse().unwrap()).collect();
                app.zoom_to_box(v[0], v[1], v[2], v[3]);
                now += 2000.0; app.frame(now); now += 800.0; app.frame(now);
            }
            "wars" => eprintln!("{}", app.cmd("wars", 0, 0, "")),
            "pccmd" => {
                // any conference command: pccmd <cmd> <a> <b> [s]
                let r = app.cmd(p[1], p[2].parse().unwrap(), p[3].parse().unwrap(), p.get(4).copied().unwrap_or(""));
                if r != "{}" { eprintln!("{}", r); }
            }
            "pcstate" => {
                let v: serde_json::Value = serde_json::from_str(&app.s.pc_state_json()).unwrap();
                eprintln!("items {} | rep {} | puppet {}", v["items"], v["rep_text"], v["puppet"]);
            }
            "treaty" => {
                let me = app.s.g.player;
                let bufc: usize = (0..app.s.ctl.len()).filter(|&k| app.s.is_buf(k)).count();
                eprintln!("pup {:?} allies {:?} reps {:?} buffer cells {} war {:?}", app.s.g.pup, app.s.g.allies, app.s.g.reps.iter().map(|r| (r.from, r.to, r.m as i64, r.n)).collect::<Vec<_>>(), bufc, app.s.g.war);
                eprintln!("transfers me {:?}", app.s.transfers(me));
                eprintln!("inc {}", app.cmd("incinfo", 0, 0, ""));
            }
            "bufroute" => {
                // try to route a division from our land into the middle of a buffer zone and across it
                let k = (0..app.s.ctl.len()).find(|&k| app.s.is_buf(k)).unwrap();
                let gw = geopolit::world::GW;
                let (bx, by) = (((k % gw) as f32 + 0.5) * 2000.0 / gw as f32, ((k / gw) as f32 + 0.5) * 1000.0 / 2048.0);
                let r = app.s.g.player; let rr = app.s.terr(r)[0];
                let lp = app.w.lp(rr as usize);
                let into = app.s.grid_route(lp[0], lp[1], bx, by);
                eprintln!("route into buffer cell: {:?}", into.map(|v| v.len()));
            }
            "dragend" => {
                // select front `fid`, drag its end `e` to the point at fraction `t` along its current line
                let fid: u32 = p[1].parse().unwrap(); let e: usize = p[2].parse().unwrap(); let t: f32 = p[3].parse().unwrap();
                let fi = app.s.g.fronts.iter().position(|f| f.id == fid).unwrap();
                let line = app.s.g.fronts[fi].line.clone();
                let k = app.kk();
                let scr = |q: [f32; 2]| (q[0] * k + app.cam.x, q[1] * k + app.cam.y);
                app.sel_front = Some(fid);
                let a = scr(line[if e == 0 { 0 } else { line.len() - 1 }]);
                let b = scr(line[((line.len() - 1) as f32 * t) as usize]);
                eprintln!("down consumed {}", app.draw_touch(0, a.0, a.1));
                app.draw_touch(1, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                app.draw_touch(2, b.0, b.1);
                let f = &app.s.g.fronts[fi];
                eprintln!("front {} line pts {} -> {} ends {:?}", fid, line.len(), f.line.len(), f.ends.is_some());
            }
            "fcmd" => { app.sel_front = Some(p[2].parse().unwrap()); app.cmd(p[1], 0, 0, ""); eprintln!("fronts {}", app.s.g.fronts.len()); }
            "stopsel" => { app.cmd("stop", 0, 0, ""); eprintln!("fronts {:?}", app.s.g.fronts.iter().map(|f| f.divs.len()).collect::<Vec<_>>()); }
            "reload" => {
                let sum = |a: &App| a.s.g.zones.iter().filter(|z| z.k == 'o').map(|z| z.c).sum::<u32>();
                let before = sum(&app);
                let js = app.s.save_json();
                app.s.load_json(&js);
                eprintln!("occupied cells before reload {} after {}", before, sum(&app));
            }
            "islandocc" => {
                // occupy small islands of a nation (land components bounded by water only)
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let me = app.s.g.player;
                let gw = geopolit::world::GW;
                let n = app.s.ctl.len();
                let mut seen = vec![false; n];
                let mut got = 0;
                for k in gw..n - gw {
                    let rg = app.w.reg[k];
                    if seen[k] || rg == 0 || app.s.g.owner[rg as usize - 1] != i { continue; }
                    let mut comp = vec![k]; let mut st = vec![k]; seen[k] = true;
                    while let Some(c) = st.pop() {
                        for q in [c - 1, c + 1, c - gw, c + gw] {
                            if q < gw || q >= n - gw || seen[q] || app.w.reg[q] == 0 { continue; }
                            seen[q] = true; st.push(q); comp.push(q);
                        }
                    }
                    if comp.len() >= 3 && comp.len() <= 80 && got < 20 && comp.iter().all(|&c| app.s.g.owner[app.w.reg[c] as usize - 1] == i) {
                        got += 1;
                        for c in comp { let z = app.s.zone_for(app.w.reg[c] as u32 - 1, me); app.s.set_cell(c, z); }
                    }
                }
                eprintln!("islands occupied {}", got);
            }
            "fakeanx" => {
                // annex the western half of each region of a nation (as a partial treaty would)
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap() as u16;
                let me = app.s.g.player;
                for r in 0..app.w.nreg() {
                    if app.s.g.owner[r] != i { continue; }
                    let cells: Vec<usize> = (0..app.s.ctl.len()).filter(|&k| app.w.reg[k] as usize == r + 1).collect();
                    if cells.is_empty() { continue; }
                    let mx = cells.iter().map(|&k| k % geopolit::world::GW).sum::<usize>() / cells.len();
                    app.s.g.zones.push(geopolit::sim::Zone { r: r as u32, o: me, k: 'a', c: 0, n: "t".into(), m: -1, g: 0 });
                    let z = app.s.g.zones.len() as u16;
                    for k in cells { if k % geopolit::world::GW < mx { app.s.set_cell(k, z); } }
                }
                app.s.zone_full = true;
                app.s.own_ver += 1;
            }
            // cmd <name> [a] [b]: an interface command (e.g. "cmd mapmode 2")
            "cmd" => {
                let a = p.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
                let b = p.get(3).and_then(|v| v.parse().ok()).unwrap_or(0);
                eprintln!("{}", app.cmd(p[1], a, b, ""));
            }
            // res <region name...>: proven reserves of the regions with that name
            "res" => {
                let name = p[1..].join(" ");
                for r in 0..app.w.nreg() {
                    if app.w.regions[r].name == name {
                        eprintln!("{} [{}]: {}\n  deps {}", name, app.w.nations[app.w.regions[r].nat as usize].n, app.reserves_json(r), app.deposits_json(r));
                    }
                }
            }
            // deps: every named deposit and its region
            "deps" => {
                for (r, d) in app.deposits() {
                    eprintln!("dep {} -> {} [{}]", d.name, app.w.regions[*r].name, app.w.nations[app.w.regions[*r].nat as usize].n);
                }
            }
            // econ <days>: run the simulation day by day, printing the player's economy every year
            "econ" => {
                let nd: i64 = p[1].parse().unwrap();
                let watch: Vec<u16> = p[2..].iter().filter_map(|iso| app.w.nations.iter().position(|n| n.iso == *iso).map(|i| i as u16)).collect();
                for d in 1..=nd {
                    app.s.day_tick();
                    if d % 360 == 0 || d == nd {
                        let m = &app.s.g.market;
                        eprintln!("y{:>2} prices oil {:.2} gas {:.2} coal {:.2} metals {:.2} cap {:.2}", d / 360, m.price[0], m.price[1], m.price[2], m.price[3], m.cap[0]);
                    }
                    if d % 1800 == 0 || d == nd {
                        for &o in &watch {
                            let gdp = app.s.income(o);
                            let b = app.s.bud(o).cloned().unwrap_or_default();
                            let n = &app.s.g.nat[o as usize];
                            eprintln!("y{:>2} {:>3} gdp {:>9.0} g {:>5.2} infl {:>5.2} u {:>5.2} debt {:>5.1}% r {:>5.2} rev {:>4.1} exp {:>4.1} inv {:>4.1} gap {:>5.2} pop {:>7.1}m 65+ {:>4.1} b {:>4.1} d {:>4.1} stab {:>4.1} army {:>7.0}",
                                d / 360, app.w.nations[o as usize].iso, gdp, b.growth, b.infl, b.unemp, b.debt / gdp * 100.0, b.rate, b.rev / gdp * 100.0, (b.exp + b.interest) / gdp * 100.0,
                                b.inv, b.gap, app.s.pop_of(o) / 1e6, b.age[2] * 100.0, b.birth, b.death, n.stab, n.army);
                            eprintln!("      resva {:.1}% tot {:.2}% mob {:.2}% rent {:.0}", b.resva / gdp * 100.0, b.tot, b.mob, app.s.res_rent(o));
                        }
                    }
                }
            }
            // pwar <iso>: the player declares war on a nation
            "pwar" => {
                let i = app.w.nations.iter().position(|n| n.iso == p[1]).unwrap();
                app.cmd("war", i as i64, 0, "");
            }
            // views: how the biggest economies see the player, its standing and sanctions
            "views" => {
                let pl = app.s.g.player;
                let mut big = app.s.nations();
                big.sort_by(|a, b| app.s.income(*b).partial_cmp(&app.s.income(*a)).unwrap());
                for &o in big.iter().filter(|&&o| o != pl).take(14) {
                    let (v, w) = app.s.view_of(o, pl);
                    eprintln!("view {:>14} {:>6.1} {}", app.s.nm(o), v, w);
                }
                eprintln!("rep {:.1} {} sanctions {:.0}%", app.s.rep(pl), app.s.rep_name(pl), app.s.sanctions(pl) * 100.0);
            }
            // days <n>: run the simulation n days
            "days" => {
                let nd: i64 = p[1].parse().unwrap();
                for _ in 0..nd {
                    app.s.day_tick();
                }
            }
            // bcmd <what> <k> <d> <e>: a budget command of the player (econ.rs budget_cmd3); "iso:xx" as k or e names a nation
            "bcmd" => {
                let num = |t: &str| -> i64 {
                    if let Some(iso) = t.strip_prefix("iso:") { app.w.nations.iter().position(|n| n.iso == iso).unwrap() as i64 } else { t.parse().unwrap() }
                };
                app.s.budget_cmd3(p[1], num(p[2]), num(p[3]), num(p[4]));
                for t in std::mem::take(&mut app.s.toasts) { eprintln!("toast: {}", t); }
            }
            "loans" => {
                let pl = app.s.g.player;
                let b = app.s.bud(pl).cloned().unwrap_or_default();
                let gdp = app.s.income(pl);
                for l in &b.loans {
                    eprintln!("loan kind {} lender {} region {} amount {:.0} rate {:.2} months {}", l.kind, l.lender, l.region, l.amount, l.rate, l.months);
                }
                eprintln!("debt {:.0} ({:.1}% gdp) market {:.0} interest {:.0} money {:.0} rate {:.2}", b.debt, b.debt / gdp * 100.0, b.market_debt(), app.s.interest_total(&b, pl), app.s.g.nat[pl as usize].money, b.rate);
            }
            // restot: world totals of every resource
            "restot" => {
                let rv = app.reserves();
                for (k, r) in geopolit::mapmode::RES.iter().enumerate() {
                    let t: f64 = rv.iter().map(|x| x[k]).sum();
                    eprintln!("{}: {}", r.name, geopolit::mapmode::fmt_amount(t, r.unit));
                }
            }
            // natmap <path>: the player's country silhouette (400 x 240)
            "natmap" => {
                let px = app.natmap(400, 240);
                let f = std::fs::File::create(p[1]).unwrap();
                let mut e = png::Encoder::new(std::io::BufWriter::new(f), 400, 240);
                e.set_color(png::ColorType::Rgba);
                e.write_header().unwrap().write_image_data(&px).unwrap();
            }
            // mm <path>: the minimap (400 x 200) as a PNG
            "mm" => {
                let px = app.minimap(400, 200);
                let f = std::fs::File::create(p[1]).unwrap();
                let mut e = png::Encoder::new(std::io::BufWriter::new(f), 400, 200);
                e.set_color(png::ColorType::Rgba);
                e.write_header().unwrap().write_image_data(&px).unwrap();
            }
            _ => eprintln!("? {}", cmd),
        }
    }
}

// Headless check of the computer nations: runs the world for a number of days without graphics and prints
// the wars, armies, battles and peace treaties. usage: aisim <assets_dir> <player iso> <days> [seed]
use geopolit::sim::Sim;
use geopolit::world;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).cloned().unwrap_or("../src/main/assets".into());
    let iso = args.get(2).cloned().unwrap_or("is".into());
    let days: i64 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(365);
    let seed: u64 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(7);
    let rd = |n: &str| std::fs::read(format!("{}/{}", dir, n)).expect(n);
    let (n, l, m, h, w, mr, c) = (rd("nations.json"), rd("world_lo.json"), rd("world_mid.json"), rd("world.json"), rd("water.json"), rd("marine.json"), rd("cities.json"));
    let rg = std::fs::read(format!("{}/roadgrid.bin", dir)).unwrap_or_default();
    let a = world::Assets { nations: &n, world_lo: &l, world_mid: &m, world_hi: &h, water: &w, marine: &mr, cities: &c, roadgrid: &rg };
    let wd = Arc::new(world::load(&a, &|_| {}));
    let p = wd.nations.iter().position(|x| x.iso == iso).unwrap_or(0) as u16;
    let mut s = Sim::new(wd);
    s.seed(seed);
    s.new_game(p);
    // AISIM_WAR=de,dk: that war starts on day one
    if let Ok(v) = std::env::var("AISIM_WAR") {
        let i: Vec<u16> = v.split(',').filter_map(|x| s.w.nations.iter().position(|n| n.iso == x).map(|i| i as u16)).collect();
        if i.len() == 2 {
            eprintln!("forced war {} -> {}: mil {:.0} vs {:.0}", s.nm(i[0]), s.nm(i[1]), s.mil(i[0]), s.mil(i[1]));
            s.declare_ai_war(i[0], i[1]);
        }
    }
    if let Ok(v) = std::env::var("AISIM_PWAR") {
        let t = s.w.nations.iter().position(|n| n.iso == v).unwrap() as u16;
        let me = s.g.player;
        s.act("war", t as i64);
        let q = s.terr(t)[0] as usize;
        let qp = s.w.lp(q);
        let mut near = s.terr(me).clone();
        let w2 = s.w.clone();
        near.sort_by(|a, b| { let (pa, pb) = (w2.lp(*a as usize), w2.lp(*b as usize)); (pa[0]-qp[0]).hypot(pa[1]-qp[1]).partial_cmp(&(pb[0]-qp[0]).hypot(pb[1]-qp[1])).unwrap() });
        let nd: usize = std::env::var("AISIM_PDIVS").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
        for i in 0..nd { s.test_divs(near[i % 10], 0); }
        s.sels = s.g.divs.iter().filter(|d| d.o == me).map(|d| d.id).collect();
        let tt = std::time::Instant::now();
        s.front_on_nation(qp[0], qp[1]);
        eprintln!("front_on_nation {} divs {:?}", s.sels.len(), tt.elapsed());
        let tt = std::time::Instant::now();
        for fi in 0..s.g.fronts.len() { if s.g.fronts[fi].o == me { s.front_upd(fi); } }
        eprintln!("front_upd all {:?}", tt.elapsed());
        s.sels.clear();
    }
    let t0 = std::time::Instant::now();
    let mut acc: std::collections::HashMap<&'static str, f64> = Default::default();
    let clock = || t0.elapsed().as_secs_f64() * 1000.0;
    let mut top: Option<String> = s.g.log.first().cloned();
    let mut worst = 0.0f64;
    for hr in 0..days * 24 {
        let a0 = clock();
        let mut hp: Vec<(&'static str, f64)> = Vec::new();
        s.hour_step(&mut |k, dt| { *acc.entry(k).or_insert(0.0) += dt; hp.push((k, dt)); }, &clock);
        let he = clock() - a0;
        if std::env::var("AISIM_SPIKE").is_ok() && he > 40.0 {
            eprintln!("SPIKE {} h{} {:.0} ms {:?}", s.date_str(), hr % 24, he, hp.iter().filter(|x| x.1 > 3.0).map(|x| format!("{} {:.0}", x.0, x.1)).collect::<Vec<_>>());
        }
        s.now_ms += 1e6;
        if s.ao != s.g.player { eprintln!("AO LEAK {} hour {}", s.nm(s.ao), hr); s.ao = s.g.player; }
        s.step_pockets();
        let b = std::mem::take(&mut s.dbl);
        for (bx, o) in b {
            s.occ_smooth_box(o, bx);
        }
        worst = worst.max(clock() - a0);
        // the log is kept newest first
        if s.g.log.first() != top.as_ref() {
            let k = s.g.log.iter().position(|e| Some(e) == top.as_ref()).unwrap_or(s.g.log.len());
            for e in s.g.log.iter().take(k).rev() {
                println!("{}", e);
            }
            top = s.g.log.first().cloned();
        }
        if let Ok(v) = std::env::var("AISIM_WATCH") {
            if hr % 24 == 0 {
                let mut out = vec![s.date_str()];
                for x in v.split(',') {
                    if let Some(i) = s.w.nations.iter().position(|n| n.iso == x) {
                        let i = i as u16;
                        let ds: Vec<&geopolit::sim::Div> = s.g.divs.iter().filter(|d| d.o == i).collect();
                        let st: f32 = ds.iter().map(|d| d.str_).sum();
                        let org: f32 = ds.iter().map(|d| d.org).sum::<f32>() / ds.len().max(1) as f32;
                        let fr = s.g.fronts.iter().filter(|f| f.o == i).count();
                        let ex = s.g.fronts.iter().filter(|f| f.o == i && f.exec).count();
                        out.push(format!("{} divs {} str {:.0}k org {:.2} fronts {}/{} army {:.0}k occ {:.3}", x, ds.len(), st / 1000.0, org, ex, fr, s.g.nat[i as usize].army / 1000.0, 1.0 - s.held_frac(i)));
                    }
                }
                eprintln!("{}", out.join(" | "));
            }
        }
        if hr % 24 == 5 {
            // audit: a division marked as cut off whose side's land around it reaches far (>20000 cells) is a
            // false encirclement
            for d in s.g.divs.iter().filter(|d| d.enc) {
                let k0 = s.cell_at(d.x, d.y);
                if s.w.reg[k0] == 0 || s.ctrl_of(k0) != d.o {
                    continue;
                }
                let mut seen = std::collections::HashSet::new();
                let mut st = vec![k0];
                seen.insert(k0);
                while let Some(k) = st.pop() {
                    if seen.len() > 20000 { break; }
                    let gw = geopolit::world::GW;
                    for n in [k - 1, k + 1, k - gw, k + gw, k - gw - 1, k - gw + 1, k + gw - 1, k + gw + 1] {
                        if n < gw || n >= gw * (geopolit::world::GH - 1) { continue; }
                        if s.w.reg[n] != 0 && s.ctrl_of(n) == d.o && seen.insert(n) { st.push(n); }
                    }
                }
                if seen.len() > 20000 {
                    eprintln!("FALSE ENC {} {} ({}) at {:.1},{:.1}", s.date_str(), d.n, s.nm(d.o), d.x, d.y);
                }
            }
        }
        if std::env::var("AISIM_KESSEL").is_ok() && hr % 24 == 0 {
            for k in &s.ai.kessels {
                let ds: Vec<&geopolit::sim::Div> = s.g.divs.iter().filter(|d| k.divs.contains(&d.id)).collect();
                eprintln!("{} kessel {} cells {} divs {} enc_h {:?} org {:?}", s.date_str(), s.nm(k.o), k.cells.len(), ds.len(), ds.iter().map(|d| d.enc_h as i32).collect::<Vec<_>>(), ds.iter().map(|d| (d.org * 100.0) as i32).collect::<Vec<_>>());
            }
        }
        if hr % (24 * 30) == 0 {
            let mut per: std::collections::BTreeMap<u16, usize> = Default::default();
            for d in &s.g.divs {
                *per.entry(d.o).or_insert(0) += 1;
            }
            let top: Vec<String> = per.iter().map(|(o, n)| format!("{}:{}", s.nm(*o), n)).collect();
            eprintln!(
                "== {} wars ai {} player {} prep {} fronts {} divs {} [{}] {:.0} ms",
                s.date_str(),
                s.g.ai_war.len(),
                s.g.war.len(),
                s.g.prep.len(),
                s.g.fronts.len(),
                s.g.divs.len(),
                top.join(" "),
                clock()
            );
        }
        s.toasts.clear();
    }
    eprintln!("offensives {} pincers {} called off {} killed in battle {} in pockets {} pulled back {} counter-attacks {} breakthroughs {} fallback lines {} bulges cut {}", s.ai.st[0], s.ai.st[1], s.ai.st[2], s.ai.st[3], s.ai.st[4], s.ai.st[5], s.ai.st[6], s.ai.st[7], s.ai.st[8], s.ai.st[9]);
    let t = s.ai.pt;
    eprintln!("treaties: whole provinces {} parts along the front {} full annexations {} buffer zones {} puppets {} reparations {} white peace {}", t[0], t[1], t[2], t[3], t[4], t[5], t[6]);
    let mut v: Vec<_> = acc.into_iter().collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    eprintln!("time per part (ms): {:?}  worst hour {:.0} ms  total {:.1}s", v.iter().map(|x| format!("{} {:.0}", x.0, x.1)).collect::<Vec<_>>(), worst, clock() / 1000.0);
}

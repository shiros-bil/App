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
    let tr = std::fs::read(format!("{}/terrain.bin", dir)).unwrap_or_default();
    let fl = std::fs::read(format!("{}/flags.bin", dir)).unwrap_or_default();
    let a = world::Assets { nations: &n, world_lo: &l, world_mid: &m, world_hi: &h, water: &w, marine: &mr, cities: &c, roadgrid: &rg, terrain: &tr, flags: &fl };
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
    let mut audit_seen: std::collections::HashMap<String, u32> = Default::default();
    if let Ok(v) = std::env::var("DBG_CELL") { let _ = geopolit::sim::DBG_CELL.set(v.parse().unwrap()); }
    let flip = std::env::var("FLIP").ok().map(|v| s.w.nations.iter().position(|n| n.iso == v).unwrap() as u16);
    let mut prev: Vec<u16> = Vec::new();
    let mut flips: std::collections::HashMap<usize, u32> = Default::default();
    // AISIM_ECON=us,jp,…: the economies of these nations at the start and every year
    let econ: Vec<u16> = std::env::var("AISIM_ECON").ok().map(|v| v.split(',').filter_map(|x| s.w.nations.iter().position(|n| n.iso == x).map(|i| i as u16)).collect()).unwrap_or_default();
    if !econ.is_empty() {
        s.econ_init_all();
        econ_table(&s, &econ);
    }
    // AISIM_SOCCMD=k:value: a social policy command of the player on day one (econ.rs "soc"), printed before and after
    if let Ok(v) = std::env::var("AISIM_SOCCMD") {
        s.econ_init_all();
        let p = s.g.player;
        for part in v.split(';') {
            let kv: Vec<f64> = part.split(':').filter_map(|x| x.parse().ok()).collect();
            if kv.len() == 2 {
                let before = s.bud(p).map(|b| (b.pp, b.ra, b.mw, b.spend[7], s.g.nat[p as usize].stab)).unwrap();
                s.budget_cmd("soc", kv[0] as i64, (kv[1] * 10.0) as i64);
                let b = s.bud(p).unwrap();
                eprintln!("SOCCMD {:?}: before pp {:?} ra {} mw {} pens.line {:.2}% stab {:.0} -> pp {:?} ra {} mw {} pens.line {:.2}% stab {:.0} toasts {:?}", kv, before.0, before.1, before.2, before.3, before.4, b.pp, b.ra, b.mw, b.spend[7], s.g.nat[p as usize].stab, s.toasts);
            }
        }
    }
    // AISIM_TAXUP=points: the player raises its main taxes by that much on day one; every month the budget, the
    // shadow economy and the groups are printed
    let taxup: f64 = std::env::var("AISIM_TAXUP").ok().and_then(|v| v.parse().ok()).unwrap_or(-1.0);
    if taxup >= 0.0 {
        s.econ_init_all();
        let p = s.g.player;
        let t: Vec<f64> = s.bud(p).unwrap().tax.clone();
        for k in 0..8 {
            s.budget_cmd("taxset", k as i64, ((t[k] + taxup) * 10.0) as i64);
        }
    }
    // AISIM_JOIN=eu: the player asks to join that union on day one (the conditions and the answer are printed)
    if let Ok(id) = std::env::var("AISIM_JOIN") {
        s.econ_init_all();
        if let Some(u) = s.g.unions.iter().position(|x| x.id == id) {
            for (c, ok) in s.join_conditions(u) {
                eprintln!("JOIN {} {}", if ok { "+" } else { "-" }, c);
            }
            s.union_cmd(u, true);
            eprintln!("JOIN member: {} · level {:.3} · transfer {:.2}% · toasts {:?}", s.g.unions[u].members.contains(&s.g.player), s.union_level(s.g.player), s.union_transfer(s.g.player), s.toasts);
        }
    }
    // AISIM_CONF=day: on that day the player opens the conference with its first coalition, ends turns until the
    // bargaining is over and signs; everything is printed
    let conf_day: i64 = std::env::var("AISIM_CONF").ok().and_then(|v| v.parse().ok()).unwrap_or(-1);
    // AISIM_RES=us,cn,af: research levels, money and army quality of these nations at the start and every year
    let resn: Vec<u16> = std::env::var("AISIM_RES").ok().map(|v| v.split(',').filter_map(|x| s.w.nations.iter().position(|n| n.iso == x).map(|i| i as u16)).collect()).unwrap_or_default();
    let print_res = |s: &Sim| {
        for &o in &resn {
            if let Some(r) = s.g.res.get(o as usize) {
                eprintln!("RES {} {:<4} lvl {:?} subs {:?} pts {:?} rd ${:.0}m/mo tech {:.2} gdp {:.0}bn sci {:.2}%", s.date_str(), s.w.nations[o as usize].iso, r.tots(), r.lv, r.pts.iter().map(|x| x.round() as i64).collect::<Vec<_>>(), s.rd_month(o), s.g.nat[o as usize].tech, s.income(o) / 1000.0, s.bud(o).map(|b| b.spend[13]).unwrap_or(0.0));
            }
        }
    };
    s.research_init();
    print_res(&s);
    // AISIM_RESP: the player's research projects, money and discounts every quarter
    let resp = std::env::var("AISIM_RESP").is_ok();
    for hr in 0..days * 24 {
        if resp && hr % (90 * 24) == 1 {
            let p = s.g.player;
            let r = &s.g.res[p as usize];
            let (y, u) = s.sci_capacity();
            eprintln!("RESP {} year ${:.0}m used ${:.0}m edu {:.2} proj {:?} disc {:?} tots {:?}", s.date_str(), y, u, s.edu_mult(p), r.proj, r.disc, r.tots());
        }
        if !resn.is_empty() && hr > 0 && hr % (365 * 24) == 0 {
            print_res(&s);
        }
        if conf_day >= 0 && hr == conf_day * 24 {
            for (l, m) in s.coalitions() {
                eprintln!("CONF coalition {} : {:?} share {:.2}", s.nm(l), m.iter().map(|&x| s.nm(x).to_string()).collect::<Vec<_>>(), s.coalition_share(&m));
            }
            eprintln!("CONF access of player: {:?}", s.access.get(s.g.player as usize).map(|v| v.iter().map(|&x| s.nm(x).to_string()).collect::<Vec<_>>()));
            if let Some((l, _)) = s.coalitions().first().cloned() {
                s.open_peace(l);
                s.pc_all(true);
                for _ in 0..12 {
                    let j: serde_json::Value = serde_json::from_str(&s.pc_state_json()).unwrap();
                    let c = &j["conf"];
                    eprintln!("CONF round {} cost {:.1}/{} enemy total {} done {} last: {}", c["round"], c["cost"].as_f64().unwrap_or(0.0), c["pts"][0], c["pts"][1], c["done"], c["log"].as_array().and_then(|a| a.last()).cloned().unwrap_or_default());
                    eprintln!("CONF   tension {}/{} parties {}", c["tension"], c["tension_max"], c["parties"].as_array().map(|a| a.iter().map(|p| format!("{} {}/{}", p["name"], p["spent"], p["pts"])).collect::<Vec<_>>().join(", ")).unwrap_or_default());
                    for cl in c["claims"].as_array().cloned().unwrap_or_default() {
                        eprintln!("CONF   claim #{} side {} {} — {} ({}) cost {:.1} st {}", cl["id"], cl["side"], cl["by"], cl["title"], cl["sub"], cl["cost"].as_f64().unwrap_or(0.0), cl["st"]);
                    }
                    // AISIM_REJECT: turn the first enemy demand on the table down each round
                    if std::env::var("AISIM_REJECT").is_ok() {
                        if let Some(cl) = c["claims"].as_array().and_then(|a| a.iter().find(|cl| cl["reject"].as_bool().unwrap_or(false)).cloned()) {
                            s.pc_reject(cl["id"].as_u64().unwrap_or(0) as u32);
                            if s.pc.is_none() {
                                eprintln!("CONF deadlock: {:?}", s.toasts.last());
                                break;
                            }
                        }
                    }
                    if c["done"].as_bool().unwrap_or(false) {
                        break;
                    }
                    if c["over"].as_bool().unwrap_or(false) {
                        s.pc_all(false);
                    }
                    s.pc_turn();
                    if s.pc.is_none() {
                        eprintln!("CONF deadlock: {:?}", s.toasts.last());
                        break;
                    }
                }
                if s.pc.is_some() {
                    s.pc_sign();
                }
                eprintln!("CONF after: wars {:?} toasts {:?}", s.g.war.iter().map(|&x| s.nm(x).to_string()).collect::<Vec<_>>(), s.toasts.iter().rev().take(3).collect::<Vec<_>>());
            }
        }
        if taxup >= 0.0 && hr % (30 * 24) == 13 {
            let p = s.g.player;
            if let Some(b) = s.bud(p) {
                let g = s.income(p).max(1.0);
                eprintln!("TAX {} burden {:.1} (gross {:.1}) rev {:.1}% shadow {:.1}% groups {:?} stab {:.0} growth {:+.1} inv {:.1} money {:.0} events {}", s.date_str(), s.tax_burden(b, p), s.tax_burden_gross(b, p), s.revenue(b, p) / g * 100.0, b.shadow * 100.0,
                    b.grp.iter().map(|x| x.round() as i64).collect::<Vec<_>>(), s.g.nat[p as usize].stab, b.growth, b.inv, s.g.nat[p as usize].money / 1000.0, s.g.events.len());
            }
        }
        // AISIM_GROWTH: every month, the growth shown against the forecast of the factors
        if !econ.is_empty() && hr > 0 && hr % (30 * 24) == 12 && std::env::var("AISIM_GROWTH").is_ok() {
            for &o in &econ {
                if let Some(b) = s.bud(o) {
                    let f: f64 = s.growth_factors(b, o).iter().map(|x| x.1).sum();
                    eprintln!("GROWTH {} {:<10} shown {:+.1} forecast {:+.1} gdp {:.0} gap {:.2} wars {}", s.date_str(), s.w.nations[o as usize].iso, b.growth, f, s.income(o) / 1000.0, b.gap, s.at_war_any_pub(o));
                }
            }
        }
        if !econ.is_empty() && hr > 0 && hr % (365 * 24) == 0 {
            econ_table(&s, &econ);
        }
        if let Ok(v) = std::env::var("AISIM_PPEACE") {
            let mut it = v.split(',');
            let day: i64 = it.next().unwrap().parse().unwrap();
            let pup = it.next() == Some("pup");
            if hr == day * 24 {
                if let Some(&t) = s.g.war.first() {
                    s.open_peace(t);
                    s.pc_all(true);
                    if pup { s.pc_puppet(true); }
                    s.pc_sign();
                    for t in s.toasts.drain(..) { eprintln!("toast: {}", t); }
                    eprintln!("PEACE signed with {} wars now {:?}", s.nm(t), s.g.war);
                    audit(&s, &mut audit_seen);
                }
            }
        }
        if hr == 150 {
            // AISIM_PARROW=kp: an arrow from the middle of our front against it toward its biggest region
            if let Ok(v) = std::env::var("AISIM_PARROW") {
                let t = s.w.nations.iter().position(|n| n.iso == v).unwrap() as u16;
                let me = s.g.player;
                if let Some(f) = s.g.fronts.iter().find(|f| f.o == me && f.t == Some(t)) {
                    let c = geopolit::front::pl_len(&f.line, 3.0);
                    let a = geopolit::front::pl_at(&f.line, &c, 0.5);
                    let r = s.terr(t).iter().copied().max_by_key(|&r| s.w.rc[r as usize]).unwrap();
                    let b = s.w.lp(r as usize);
                    let pl: Vec<[f32; 2]> = (0..=10).map(|i| { let u = i as f32 / 10.0; [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u] }).collect();
                    s.make_plan(pl);
                    s.exec_plans();
                    for t in s.toasts.drain(..) { eprintln!("toast: {}", t); }
                }
            }
            if let Ok(v) = std::env::var("AISIM_PPLAN") {
                let t = s.w.nations.iter().position(|n| n.iso == v).unwrap() as u16;
                let rs = s.terr(t).clone();
                let (mut cy, mut x0, mut x1) = (0f32, 1e9f32, -1e9f32);
                for &r in &rs { let lp = s.w.lp(r as usize); cy += lp[1]; x0 = x0.min(lp[0]); x1 = x1.max(lp[0]); }
                cy /= rs.len() as f32;
                let mut pl = vec![]; let mut x = x0 - 3.0; while x <= x1 + 3.0 { pl.push([x, cy]); x += 2.0; }
                s.make_plan(pl);
                s.exec_plans();
                for t in s.toasts.drain(..) { eprintln!("toast: {}", t); }
            }
        }
        let a0 = clock();
        let mut hp: Vec<(&'static str, f64)> = Vec::new();
        s.hour_step(&mut |k, dt| { *acc.entry(k).or_insert(0.0) += dt; hp.push((k, dt)); }, &clock);
        let he = clock() - a0;
        if std::env::var("AISIM_SPIKE").is_ok() && he > std::env::var("AISIM_SPIKE").unwrap().parse::<f64>().unwrap_or(40.0) {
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
            let every = std::env::var("AISIM_WATCH_H").ok().and_then(|x| x.parse::<i64>().ok()).unwrap_or(24);
            if hr % every == 0 {
                let mut out = vec![format!("{} h{}", s.date_str(), hr % 24)];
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
        if let Some(fo) = flip {
            if hr % 3 == 0 {
                let cur: Vec<u16> = (0..s.ctl.len()).map(|k| if s.w.reg[k] != 0 && s.g.owner[s.w.reg[k] as usize - 1] == fo { s.ctrl_of(k) } else { u16::MAX }).collect();
                if !prev.is_empty() {
                    for k in 0..cur.len() {
                        if cur[k] != prev[k] && cur[k] == fo { *flips.entry(k).or_insert(0) += 1; }
                    }
                }
                prev = cur;
            }
        }
        if let Ok(v) = std::env::var("DBG_DIV") {
            let (o, n) = v.split_once(':').unwrap();
            if let Some(d) = s.g.divs.iter().find(|d| s.w.nations[d.o as usize].iso == o && d.n.starts_with(&format!("{}-", n))) {
                let k = s.cell_at(d.x, d.y);
                eprintln!("DIV h{} at {:.2},{:.2} water {} path {} hold {} pf {} cv {:?} eng {} enc {} inq {} wait {:.1}", hr, d.x, d.y, s.w.reg[k] == 0, d.path.len(), d.hold, d.pf, d.cv.map(|c| [(c[0] * 100.0).round() / 100.0, (c[1] * 100.0).round() / 100.0]), d.eng, d.enc, s.rq_t.contains_key(&d.id), d.wait);
            }
        }
        if std::env::var("DIAG").is_ok() && hr % 24 == 6 {
            let me = s.g.player;
            let ds: Vec<&geopolit::sim::Div> = s.g.divs.iter().filter(|d| d.o == me).collect();
            let infr: std::collections::HashSet<u32> = s.g.fronts.iter().filter(|f| f.o == me).flat_map(|f| f.divs.iter().copied()).collect();
            let nocv = ds.iter().filter(|d| d.cv.is_none()).count();
            let moving = ds.iter().filter(|d| !d.path.is_empty()).count();
            let far = ds.iter().filter(|d| d.cv.map(|c| (c[0] - d.x).hypot(c[1] - d.y) > 1.0).unwrap_or(false) && d.path.is_empty()).count();
            let arrived = ds.iter().filter(|d| d.cv.map(|c| (c[0] - d.x).hypot(c[1] - d.y) <= 1.0).unwrap_or(false)).count();
            if let Some(f) = s.g.fronts.iter().find(|f| f.o == me && f.exec) {
                let ad = s.atk_divs(f);
                let left = s.parea.get(&f.id).map(|a| a.left).unwrap_or(0);
                eprintln!("PLAN atk {} hold {} area-left {} atk-org {:.2} atk-moving {} atk-eng {}", ad.len(), f.divs.len() - ad.len(), left, ad.iter().map(|&d| s.g.divs[d].org).sum::<f32>() / ad.len().max(1) as f32, ad.iter().filter(|&&d| !s.g.divs[d].path.is_empty()).count(), ad.iter().filter(|&&d| s.g.divs[d].eng > 0).count());
            }
            if std::env::var("DIAG2").is_ok() && hr / 24 == 60 {
                for d in ds.iter().filter(|d| s.rq_t.contains_key(&d.id) || d.cv.map(|c| (c[0]-d.x).hypot(c[1]-d.y) > 1.0).unwrap_or(false) && d.path.is_empty()).take(8) {
                    let c = d.cv.unwrap_or([0.0, 0.0]);
                    let kc = s.cell_at(c[0], c[1]);
                    eprintln!("  IDLE {} at {:.2},{:.2} cv {:.2},{:.2} cv-own {} dist {:.2} inq {} bad {:?} los {}", d.n, d.x, d.y, c[0], c[1], s.w.reg[kc] != 0 && s.ctrl_of(kc) == me, (c[0]-d.x).hypot(c[1]-d.y), s.rq_t.contains_key(&d.id), s.rq_bad.get(&d.id).map(|b| s.g.hour - b.1), 0);
                }
                for d in ds.iter().filter(|d| !d.path.is_empty()).take(12) {
                    let q = d.path[0];
                    let k = s.cell_at(q[0], q[1]);
                    let kc = s.cell_at(d.x, d.y);
                    eprintln!("  MOV {} at {:.2},{:.2} eng {} enc {} hold {} pf {} wait {:.1} path {} next {:.2},{:.2} next-own {} here-own {} dist-cv {:.2} spd {:.2}", d.n, d.x, d.y, d.eng, d.enc, d.hold, d.pf, d.wait, d.path.len(), q[0], q[1], s.w.reg[k] != 0 && s.ctrl_of(k) == me, s.w.reg[kc] != 0 && s.ctrl_of(kc) == me, d.cv.map(|c| (c[0]-d.x).hypot(c[1]-d.y)).unwrap_or(-1.0), s.div_spd(d));
                }
            }
            eprintln!("DIAG {} divs {} in-front {} no-post {} moving {} far-idle {} at-post {} rq {} fronts {:?}", s.date_str(), ds.len(), ds.iter().filter(|d| infr.contains(&d.id)).count(), nocv, moving, far, arrived, s.rq.len(), s.g.fronts.iter().filter(|f| f.o == me).map(|f| (f.divs.len(), f.line.len(), f.exec)).collect::<Vec<_>>());
        }
        if std::env::var("OPDBG").is_ok() && hr % 6 == 0 {
            let me = s.g.player;
            for f in s.g.fronts.iter().filter(|f| f.o == me && f.exec) {
                let c = geopolit::front::pl_len(&f.line, 0.0);
                let mut pa: Vec<f32> = s.atk_divs(f).iter().map(|&d| geopolit::front::pl_proj(&f.line, &c, s.g.divs[d].x, s.g.divs[d].y)).collect();
                pa.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let gaps = s.cover.get(&f.id).map(|v| v.iter().filter(|x| x.state >= 2).count()).unwrap_or(0);
                let tgt: std::collections::HashSet<u32> = s.atk_divs(f).iter().filter_map(|&d| s.g.divs[d].tk).map(|t| t / 4096 / 6 * 4096 + t % 4096 / 6).collect();
                eprintln!("OP {} h{} atk {} hold {} along {:.2}..{:.2} quartiles {:?} distinct-targets {} gaps {} left {}", s.date_str(), hr % 24, pa.len(), f.divs.len() - pa.len(), pa.first().unwrap_or(&0.0), pa.last().unwrap_or(&0.0), [pa.len() / 4, pa.len() / 2, pa.len() * 3 / 4].iter().map(|&i| (pa.get(i).copied().unwrap_or(0.0) * 100.0).round() / 100.0).collect::<Vec<_>>(), tgt.len(), gaps, s.parea.get(&f.id).map(|a| a.left).unwrap_or(0));
            }
        }
        if std::env::var("RETDBG").is_ok() && hr % 12 == 0 {
            let me = s.g.player;
            let ds: Vec<&geopolit::sim::Div> = s.g.divs.iter().filter(|d| d.o == me).collect();
            let abroad = ds.iter().filter(|d| { let k = s.cell_at(d.x, d.y); s.w.reg[k] != 0 && s.ctrl_of(k) != me }).count();
            let ret = ds.iter().filter(|d| d.ret.is_some()).count();
            let occ: usize = s.g.zones.iter().filter(|z| z.o == me && z.k == 'o').map(|z| z.c as usize).sum();
            eprintln!("RET {} h{} divs {} abroad {} withdrawing {} moving {} occupied-cells {}", s.date_str(), hr % 24, ds.len(), abroad, ret, ds.iter().filter(|d| !d.path.is_empty()).count(), occ);
        }
        if std::env::var("AUDIT").is_ok() && hr % 24 == 12 {
            audit(&s, &mut audit_seen);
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
    let o = s.ai.os;
    eprintln!("op outcomes: done {} (avg {:.1} days) bled {} broken {} stalled {} too long {} exhausted {} no start {} pincer rolled back {} cancelled {} no attackers {}", o[0], s.ai.op_hours as f64 / 24.0 / o[0].max(1) as f64, o[1], o[2], o[3], o[4], o[5], o[6], o[7], o[8], o[9]);
    let t = s.ai.pt;
    eprintln!("treaties: whole provinces {} parts along the front {} full annexations {} buffer zones {} puppets {} reparations {} white peace {}", t[0], t[1], t[2], t[3], t[4], t[5], t[6]);
    if flip.is_some() {
        let mut f: Vec<_> = flips.iter().collect();
        f.sort_by(|a, b| b.1.cmp(a.1));
        eprintln!("FLIPS back to owner: cells {} top {:?}", f.len(), f.iter().take(8).map(|(k, n)| (**k, **n, (**k % geopolit::world::GW) as f32 * 2000.0 / geopolit::world::GW as f32 * 0.18 - 180.0, 90.0 - (**k / geopolit::world::GW) as f32 * 180.0 / geopolit::world::GH as f32)).collect::<Vec<_>>());
    }
    geopolit::front::RQ_STAT.with(|st| { let st = st.borrow(); if st.0 > 0 { eprintln!("RQ routes {} own-fail {} ms {:.0} ({:.2} ms each)", st.0, st.1, st.2, st.2 / st.0 as f64); } });
    if std::env::var("AUDIT").is_ok() {
        let mut v: Vec<_> = audit_seen.iter().collect();
        v.sort();
        for (k, n) in v {
            eprintln!("AUDIT {} x{}", k, n);
        }
    }
    let mut v: Vec<_> = acc.into_iter().collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    eprintln!("time per part (ms): {:?}  worst hour {:.0} ms  total {:.1}s", v.iter().map(|x| format!("{} {:.0}", x.0, x.1)).collect::<Vec<_>>(), worst, clock() / 1000.0);
}

// war-system invariants, checked once a day: each broken rule is printed the first time and counted
fn audit(s: &Sim, seen: &mut std::collections::HashMap<String, u32>) {
    use geopolit::world::GW;
    let mut bad: Vec<(String, String)> = Vec::new();
    for d in &s.g.divs {
        let k = s.cell_at(d.x, d.y);
        let wars = s.wars_of(d.o);
        if s.w.reg[k] == 0 && d.path.is_empty() {
            bad.push(("div idle on water".into(), format!("{} {} at {:.1},{:.1} hold {} cv {:?} enc {} r {} owner {}", s.nm(d.o), d.n, d.x, d.y, d.hold, d.cv, d.enc, d.r, s.nm(s.g.owner[d.r as usize]))));
        }
        if s.w.reg[k] != 0 {
            let c = s.ctrl_of(k);
            if c != d.o && !wars.contains(&c) && !s.friendly(d.o, c) && d.path.is_empty() {
                bad.push(("div idle on land of a nation not at war".into(), format!("{} {} on {} ret {:?} hold {} cv {:?} at {:.1},{:.1} wars {:?}", s.nm(d.o), d.n, s.nm(c), d.ret, d.hold, d.cv, d.x, d.y, wars)));
            }
        }
        if wars.is_empty() && d.enc {
            bad.push(("div encircled at peace".into(), format!("{} {}", s.nm(d.o), d.n)));
        }
        if d.str_ <= 0.0 || !d.str_.is_finite() || !d.x.is_finite() || !d.y.is_finite() {
            bad.push(("div bad numbers".into(), format!("{} {} str {} at {},{}", s.nm(d.o), d.n, d.str_, d.x, d.y)));
        }
        if d.org < 0.0 || d.org > 1.0001 {
            bad.push(("div org out of range".into(), format!("{}", d.org)));
        }
    }
    for f in &s.g.fronts {
        if let Some(t) = f.t {
            if !s.at_war(f.o, t) && !s.g.prep.iter().any(|p| (p[0] as u16 == f.o && p[1] as u16 == t) || (p[1] as u16 == f.o && p[0] as u16 == t)) {
                bad.push(("front vs nation not at war".into(), format!("{} -> {}", s.nm(f.o), s.nm(t))));
            }
        }
        for id in &f.divs {
            match s.g.divs.iter().find(|d| d.id == *id) {
                None => bad.push(("front holds dead division id".into(), format!("{}", id))),
                Some(d) if d.o != f.o => bad.push(("front holds foreign division".into(), format!("{} in front of {}", s.nm(d.o), s.nm(f.o)))),
                _ => {}
            }
        }
        if f.exec && f.plan.is_none() {
            bad.push(("front exec without plan".into(), s.nm(f.o).to_string()));
        }
        // offensive state is one piece: attack and follow groups belong to the front, never overlap, exist
        // only while the offensive runs
        let ids: std::collections::HashSet<u32> = f.divs.iter().copied().collect();
        if f.atk.iter().any(|i| !ids.contains(i)) || f.fol.iter().any(|i| !ids.contains(i)) {
            bad.push(("op group outside its front".into(), s.nm(f.o).to_string()));
        }
        if f.atk.iter().any(|i| f.fol.contains(i)) {
            bad.push(("op division both attacking and following".into(), s.nm(f.o).to_string()));
        }
        if !f.exec && (!f.atk.is_empty() || !f.fol.is_empty() || f.line0.is_some()) {
            bad.push(("op leftovers on an idle front".into(), format!("{} atk {} fol {} line0 {}", s.nm(f.o), f.atk.len(), f.fol.len(), f.line0.is_some())));
        }
        if f.exec && f.atk.iter().all(|i| !ids.contains(i)) {
            bad.push(("op running without attackers".into(), s.nm(f.o).to_string()));
        }
    }
    for d in &s.g.divs {
        if d.pf != 0 || d.tk.is_some() {
            let ok = s.g.fronts.iter().any(|f| f.exec && (d.pf == 0 || f.id == d.pf) && f.atk.contains(&d.id));
            if !ok {
                bad.push(("division with a stale offensive target".into(), format!("{} {} pf {} tk {:?}", s.nm(d.o), d.n, d.pf, d.tk.is_some())));
            }
        }
    }
    // divisions in two fronts
    let mut fd: std::collections::HashMap<u32, u32> = Default::default();
    for f in &s.g.fronts {
        for id in &f.divs {
            *fd.entry(*id).or_insert(0) += 1;
        }
    }
    if fd.values().any(|&n| n > 1) {
        bad.push(("division in two fronts".into(), format!("{}", fd.values().filter(|&&n| n > 1).count())));
    }
    for (zi, z) in s.g.zones.iter().enumerate() {
        if z.c == 0 {
            continue;
        }
        let own = s.g.owner[z.r as usize];
        if z.k == 'o' && z.o == own {
            bad.push(("occupation of own land".into(), format!("{} zone {}", s.nm(z.o), zi)));
        }
        if z.k == 'o' && !s.at_war(z.o, own) {
            bad.push(("occupation without war".into(), format!("{} holds land of {}", s.nm(z.o), s.nm(own))));
        }
        if z.k == 'a' && z.o == own {
            bad.push(("annexed zone of own land".into(), s.nm(z.o).to_string()));
        }
    }
    // zone cell counts match the map
    let mut cnt = vec![0u32; s.g.zones.len()];
    for &z in s.ctl.iter() {
        if z != 0 {
            cnt[z as usize - 1] += 1;
        }
    }
    for (zi, z) in s.g.zones.iter().enumerate() {
        if cnt[zi] != z.c {
            bad.push(("zone cell count drift".into(), format!("zone {} c {} real {}", zi, z.c, cnt[zi])));
            break;
        }
    }
    for (&r, &o) in &s.g.socc {
        if !s.at_war(o, s.g.owner[r as usize]) {
            bad.push(("sliver occupied without war".into(), format!("{} on {} r {} day {} hour {}", s.nm(o), s.nm(s.g.owner[r as usize]), r, s.g.day, s.g.hour)));
        }
    }
    for w in &s.g.ai_war {
        if s.terr(w[0]).is_empty() || s.terr(w[1]).is_empty() {
            bad.push(("war with a nation that has no land".into(), format!("{} - {}", s.nm(w[0]), s.nm(w[1]))));
        }
    }
    for &x in &s.g.war {
        if s.terr(x).is_empty() {
            bad.push(("player war with a nation that has no land".into(), s.nm(x).to_string()));
        }
    }
    for (&p, &ov) in &s.g.pup {
        if s.g.ai_war.iter().any(|w| (w[0] == p && w[1] == ov) || (w[1] == p && w[0] == ov)) {
            bad.push(("puppet at war with its overlord".into(), format!("{} / {}", s.nm(p), s.nm(ov))));
        }
    }
    let _ = GW;
    for (k, v) in bad {
        let e = seen.entry(k.clone()).or_insert(0);
        if *e == 0 || (std::env::var("AUDIT_ALL").is_ok() && *e < 30) {
            eprintln!("AUDIT-FIRST {} {}: {}", s.date_str(), k, v);
        }
        *e += 1;
    }
}

fn econ_table(s: &Sim, l: &[u16]) {
    eprintln!("ECON {}  {:<14} {:>9} {:>8} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}", s.date_str(), "nation", "GDP $bn", "pc $", "growth", "infl", "unemp", "debt%", "rev%", "exp%", "bal%", "rate");
    for &o in l {
        if let Some(b) = s.bud(o) {
            let g = s.income(o).max(1.0);
            let it = s.interest_total(b, o);
            if std::env::var("AISIM_FACT").is_ok() {
                let f: Vec<String> = s.growth_factors(b, o).iter().map(|(l, v)| format!("{}:{:+.2}", l.chars().take(12).collect::<String>(), v)).collect();
                eprintln!("FACT  {} gap {:.2} inv {:.1} human {:.3} | {}", s.w.nations[o as usize].iso, b.gap, b.inv, b.human, f.join(" "));
            }
            if std::env::var("AISIM_SOC").is_ok() {
                eprintln!("SOC   {:<14} teff {:.2} wage {:>6.0} pension {:>6.0} ({:.0}%) benefit {:>5.0} school {:>6.0} health {:>6.0} retire {:.0} minwage {:>5.0} ({:.0}%) pens.line {:.1}% GDP",
                    s.w.nations[o as usize].e.chars().take(14).collect::<String>(), b.teff, s.avg_wage(b, o), b.pp[0], s.pension_ratio(b, o) * 100.0, b.pp[1], b.pp[2], b.pp[3], b.ra, b.mw, s.kaitz(b, o) * 100.0, b.spend[7]);
            }
            eprintln!("ECON  {:<14} {:>9.0} {:>8.0} {:>6.1} {:>6.1} {:>6.1} {:>6.1} {:>6.1} {:>6.1} {:>6.1} {:>6.2}", s.w.nations[o as usize].e.chars().take(14).collect::<String>(), g / 1000.0, s.gdp_pc(o), b.growth, b.infl, b.unemp, b.debt / g * 100.0, s.revenue(b, o) / g * 100.0, (s.spending(b, o) + it) / g * 100.0, (s.revenue(b, o) - s.spending(b, o) - it) / g * 100.0, b.rate);
        }
    }
}

// Map modes: political (nations), terrain, economy (GDP of each region), population density of each
// region, the United Nations (member states) and disputed land (unrecognised states and contested provinces, and
// apart from them armed groups and rebels) and natural resources (proven reserves of each region, see
// data/resources.json). The main map and the minimap are coloured the same way.
use crate::app::App;
use crate::colors::nat_color;
use crate::world::{GH, GW};

pub const POLITICAL: u8 = 0;
pub const TERRAIN: u8 = 1;
pub const GDP: u8 = 2;
pub const POP: u8 = 3;
pub const UN: u8 = 4;
pub const DISPUTED: u8 = 5;
pub const RESOURCES: u8 = 6;
pub const N: u8 = 7;

// natural resources: id in data/resources.json, name, unit, how many base units the file's figures are in, and
// an indicative price per base unit (USD) to weigh them against each other on the map
pub struct Res {
    pub id: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub scale: f64,
    pub usd: f64,
}
pub const RES: [Res; 11] = [
    Res { id: "oil", name: "Нефть", unit: "барр.", scale: 1e9, usd: 75.0 },
    Res { id: "gas", name: "Природный газ", unit: "м³", scale: 1e12, usd: 0.28 },
    Res { id: "coal", name: "Уголь", unit: "т", scale: 1e9, usd: 100.0 },
    Res { id: "iron", name: "Железная руда", unit: "т", scale: 1e9, usd: 60.0 },
    Res { id: "copper", name: "Медь", unit: "т", scale: 1e6, usd: 8500.0 },
    Res { id: "gold", name: "Золото", unit: "т", scale: 1.0, usd: 6.5e7 },
    Res { id: "uranium", name: "Уран", unit: "т", scale: 1e3, usd: 130000.0 },
    Res { id: "lithium", name: "Литий", unit: "т", scale: 1e6, usd: 80000.0 },
    Res { id: "bauxite", name: "Бокситы", unit: "т", scale: 1e9, usd: 40.0 },
    Res { id: "nickel", name: "Никель", unit: "т", scale: 1e6, usd: 17000.0 },
    Res { id: "ree", name: "Редкоземельные металлы", unit: "т", scale: 1e6, usd: 10000.0 },
];
pub const NRES: usize = 11;
// proven reserves by country (BP/EI Statistical Review: oil, gas, coal; USGS Mineral Commodity Summaries 2024:
// metals; OECD-NEA/IAEA Red Book 2022: uranium) with the share of each region that holds the fields, basins
// and mines; a country without shares has them spread over its land by area
const RES_JSON: &str = include_str!("../data/resources.json");
const RES_LO: [f32; 3] = [234.0, 222.0, 242.0];
const RES_MID: [f32; 3] = [176.0, 104.0, 206.0];
const RES_HI: [f32; 3] = [86.0, 18.0, 118.0];
const RES_NONE: [u8; 3] = [70, 74, 84];

// "1,2 млрд барр.", "350 тыс. т", "12 т"
pub fn fmt_amount(v: f64, unit: &str) -> String {
    let (x, w) = if v >= 1e12 {
        (v / 1e12, " трлн")
    } else if v >= 1e9 {
        (v / 1e9, " млрд")
    } else if v >= 1e6 {
        (v / 1e6, " млн")
    } else if v >= 1e3 {
        (v / 1e3, " тыс.")
    } else {
        (v, "")
    };
    let t = if x >= 100.0 { format!("{:.0}", x) } else if x >= 10.0 { format!("{:.1}", x) } else { format!("{:.2}", x) };
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
    format!("{}{} {}", t.replace('.', ","), w, unit)
}

// the reserves of every region (base units: barrels, m³, tonnes)
pub fn build_reserves(w: &crate::world::World) -> Vec<[f64; NRES]> {
    let n = w.nreg();
    let mut out = vec![[0f64; NRES]; n];
    let data: serde_json::Value = serde_json::from_str(RES_JSON).unwrap_or_default();
    // the regions of a country: its own and those of the rebels inside it
    let country_of = |r: usize| -> &str {
        let nd = &w.nations[w.regions[r].nat as usize];
        match nd.par {
            Some(p) if (p as usize) < w.nations.len() => &w.nations[p as usize].iso,
            _ => &nd.iso,
        }
    };
    for (k, rs) in RES.iter().enumerate() {
        let Some(cs) = data.get(rs.id).and_then(|v| v.as_object()) else { continue };
        for (iso, e) in cs {
            let total = e.get(0).and_then(|v| v.as_f64()).unwrap_or(0.0) * rs.scale;
            let regs: Vec<usize> = (0..n).filter(|&r| country_of(r) == iso).collect();
            if regs.is_empty() || total <= 0.0 {
                continue;
            }
            let wts = e.get(1).and_then(|v| v.as_object());
            let mut share: Vec<(usize, f64)> = Vec::new();
            if let Some(wts) = wts.filter(|m| !m.is_empty()) {
                for (name, wv) in wts {
                    let wv = wv.as_f64().unwrap_or(0.0);
                    let hit: Vec<usize> = regs.iter().copied().filter(|&r| &w.regions[r].name == name).collect();
                    // a name that occurs twice in a country: shared by area
                    let a: f64 = hit.iter().map(|&r| w.rkm[r] as f64).sum::<f64>().max(1e-9);
                    for &r in &hit {
                        share.push((r, wv * w.rkm[r] as f64 / a));
                    }
                }
            }
            if share.is_empty() {
                share = regs.iter().map(|&r| (r, w.rkm[r] as f64)).collect();
            }
            let sum: f64 = share.iter().map(|x| x.1).sum();
            if sum <= 0.0 {
                continue;
            }
            for (r, s) in share {
                out[r][k] += total * s / sum;
            }
        }
    }
    out
}

// disputed land: unrecognised or partly recognised states and contested pieces (by iso or, without one, by name),
// and provinces claimed by two states (by name)
const DISP_NAT: &[&str] = &["dnr", "lnr", "abh", "sos", "pmr", "art", "xk", "tw", "eh", "ps", "fk", "gi", "Сомалиленд", "Северный Кипр",
    "Сиачен", "Бир-Тавиль", "Ледник Патагонии", "Скарборо-Шол", "Бахо-Нуэво", "Серранилья-Банк", "Буферная зона ООН", "Гуантанамо"];
const DISP_REG: &[&str] = &["Автономная Республика Крым", "Севастополь", "Джамму и Кашмир", "Ладакх", "Азад Кашмир", "Гилгит-Балтистан",
    "Аруначал-Прадеш", "Кашмир", "Иерусалимский округ"];
pub const DISP_COL: [u8; 3] = [226, 64, 52];
pub const REBEL_COL: [u8; 3] = [246, 168, 36];
const CALM_COL: [u8; 3] = [92, 98, 110];

// terrain colours by class (terrain.rs order): plains, forest, jungle, hills, mountains, marsh, desert, urban, arctic
pub const TER_COL: [[u8; 3]; crate::terrain::N] = [
    [176, 196, 120],
    [58, 122, 62],
    [22, 88, 46],
    [170, 148, 96],
    [128, 104, 86],
    [92, 132, 120],
    [226, 202, 140],
    [150, 150, 156],
    [236, 242, 248],
];

// the 193 member states of the United Nations (ISO 3166 alpha-2, as in nations.json)
pub const UN_MEMBERS: &str = "af al dz ad ao ag ar am au at az bs bh bd bb by be bz bj bt bo ba bw br bn bg bf bi cv kh cm ca \
cf td cl cn co km cg cd cr ci hr cu cy cz dk dj dm do ec eg sv gq er ee sz et fj fi fr ga gm ge de gh gr gd gt gn gw gy ht hn \
hu is in id ir iq ie il it jm jp jo kz ke ki kp kr kw kg la lv lb ls lr ly li lt lu mg mw my mv ml mt mh mr mu mx fm md mc mn \
me ma mz mm na nr np nl nz ni ne ng mk no om pk pw pa pg py pe ph pl pt qa ro ru rw kn lc vc ws sm st sa sn rs sc sl sg sk si \
sb so za ss es lk sd sr se ch sy tj tz th tl tg to tt tn tr tm tv ug ua ae gb us uy uz vu ve vn ye zm zw";

const UN_IN: [u8; 3] = [74, 140, 222];
const UN_OUT: [u8; 3] = [150, 154, 162];
const NO_DATA: [u8; 3] = [120, 124, 132];
// economy: pale yellow (small GDP) to brownish crimson (large); population: pale green to dark green
const GDP_LO: [f32; 3] = [252.0, 244.0, 186.0];
const GDP_MID: [f32; 3] = [230.0, 120.0, 60.0];
const GDP_HI: [f32; 3] = [112.0, 18.0, 30.0];
const POP_LO: [f32; 3] = [222.0, 244.0, 206.0];
const POP_MID: [f32; 3] = [104.0, 186.0, 100.0];
const POP_HI: [f32; 3] = [10.0, 72.0, 34.0];

fn ramp(t: f32, lo: [f32; 3], mid: [f32; 3], hi: [f32; 3]) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let (a, b, u) = if t < 0.5 { (lo, mid, t * 2.0) } else { (mid, hi, t * 2.0 - 1.0) };
    [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * u).round() as u8)
}

// each value's place among all positive ones (0 smallest .. 1 largest): spreads the colours evenly over the
// map whatever the shape of the distribution; 0 or unknown values get None
fn ranks(v: &[f64]) -> Vec<Option<f32>> {
    let mut idx: Vec<usize> = (0..v.len()).filter(|&i| v[i] > 0.0 && v[i].is_finite()).collect();
    idx.sort_by(|&a, &b| v[a].partial_cmp(&v[b]).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![None; v.len()];
    let n = idx.len().max(2) - 1;
    for (k, &i) in idx.iter().enumerate() {
        out[i] = Some(k as f32 / n as f32);
    }
    out
}

impl App {
    pub fn reserves(&self) -> &Vec<[f64; NRES]> {
        self.res.get_or_init(|| build_reserves(&self.w))
    }
    // the region panel in the resources mode: its proven reserves, richest first
    pub fn reserves_json(&self, r: usize) -> serde_json::Value {
        let Some(x) = self.reserves().get(r) else { return serde_json::Value::Null };
        let mut v: Vec<usize> = (0..NRES).filter(|&k| x[k] > 0.0).collect();
        v.sort_by(|&a, &b| (x[b] * RES[b].usd).partial_cmp(&(x[a] * RES[a].usd)).unwrap_or(std::cmp::Ordering::Equal));
        serde_json::Value::Array(v.iter().map(|&k| serde_json::json!([RES[k].name, fmt_amount(x[k], RES[k].unit)])).collect())
    }
    // terrain class of every map cell as a texture for the terrain mode (halved where the GPU cannot take
    // 4096 wide; picking cells, never averaging: classes do not mix)
    pub fn ensure_mode_ter(&mut self) {
        let w = self.w.clone();
        let r = match self.r.as_mut() {
            Some(r) => r,
            None => return,
        };
        if r.mter_t.is_some() || w.terrain.is_empty() {
            return;
        }
        use glow::HasContext;
        unsafe {
            let gl = &r.gl;
            let max = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(2048) as usize;
            let st = if GW > max { 2 } else { 1 };
            let (tw, th) = (GW / st, GH / st);
            let mut d = vec![0u8; tw * th];
            for j in 0..th {
                for i in 0..tw {
                    d[j * tw + i] = w.ter(j * st * GW + i * st);
                }
            }
            let t = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, tw as i32, th as i32, 0, glow::RED, glow::UNSIGNED_BYTE, Some(&d));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            r.mter_t = Some(t);
            r.bump();
        }
    }
    pub fn set_map_mode(&mut self, m: u8) {
        let m = if m < N { m } else { POLITICAL };
        if m != self.map_mode {
            self.map_mode = m;
            self.own_seen = u64::MAX;
            if let Some(r) = self.r.as_ref() {
                r.bump();
            }
        }
    }
    // the mode actually drawn: the peace conference always shows the political map
    pub fn mode_now(&self) -> u8 {
        if self.s.pc.is_some() || !self.started {
            POLITICAL
        } else {
            self.map_mode
        }
    }
    fn region_owner(&self, r: usize) -> u16 {
        if self.started {
            self.s.g.owner[r]
        } else {
            self.w.regions[r].nat
        }
    }
    // colour of every province in the GDP, population and UN modes (None in the other modes)
    pub fn region_mode_cols(&self) -> Option<Vec<[u8; 3]>> {
        let n = self.w.nreg();
        let m = self.mode_now();
        match m {
            GDP | POP => {
                // the GDP of each region; for population, people per km² (a big empty province is not crowded)
                let (gdp, pop): (Vec<f64>, Vec<f64>) = if self.started {
                    (self.s.g.gdp.clone(), self.s.g.pop.clone())
                } else {
                    (self.w.regions.iter().map(|r| r.gdp).collect(), self.w.regions.iter().map(|r| r.pop).collect())
                };
                let v: Vec<f64> = (0..n)
                    .map(|r| {
                        if m == GDP {
                            gdp[r]
                        } else {
                            let km = self.w.rkm.get(r).copied().unwrap_or(0.0) as f64;
                            if km > 0.0 { pop[r] / km } else { 0.0 }
                        }
                    })
                    .collect();
                let rk = ranks(&v);
                Some(
                    rk.iter()
                        .map(|t| match t {
                            Some(t) if m == GDP => ramp(*t, GDP_LO, GDP_MID, GDP_HI),
                            Some(t) => ramp(*t, POP_LO, POP_MID, POP_HI),
                            None => NO_DATA,
                        })
                        .collect(),
                )
            }
            UN => {
                let un: Vec<bool> = self.w.nations.iter().map(|nd| !nd.iso.is_empty() && UN_MEMBERS.split_whitespace().any(|c| c == nd.iso)).collect();
                Some((0..n).map(|r| if un.get(self.region_owner(r) as usize).copied().unwrap_or(false) { UN_IN } else { UN_OUT }).collect())
            }
            RESOURCES => {
                let rv = self.reserves();
                let v: Vec<f64> = rv.iter().map(|x| (0..NRES).map(|k| x[k] * RES[k].usd).sum()).collect();
                let rk = ranks(&v);
                Some(rk.iter().map(|t| match t {
                    Some(t) => ramp(*t, RES_LO, RES_MID, RES_HI),
                    None => RES_NONE,
                }).collect())
            }
            DISPUTED => {
                let nn = &self.w.nations;
                let disp: Vec<bool> = nn.iter().map(|nd| DISP_NAT.iter().any(|&k| (!nd.iso.is_empty() && nd.iso == k) || nd.n == k)).collect();
                Some(
                    (0..n)
                        .map(|r| {
                            let o = self.region_owner(r) as usize;
                            let orig = self.w.regions[r].nat as usize;
                            if nn.get(o).map_or(false, |nd| nd.par.is_some()) {
                                REBEL_COL
                            } else if disp.get(o).copied().unwrap_or(false) || disp.get(orig).copied().unwrap_or(false) || DISP_REG.contains(&self.w.regions[r].name.as_str()) {
                                DISP_COL
                            } else {
                                CALM_COL
                            }
                        })
                        .collect(),
                )
            }
            _ => None,
        }
    }

    // minimap: the world as w x h RGBA in the current map mode, borders between nations a little darker
    pub fn minimap(&self, w: usize, h: usize) -> Vec<u8> {
        let (w, h) = (w.clamp(16, 1024), h.clamp(8, 512));
        let mode = self.mode_now();
        let ncol: Vec<[u8; 3]> = self.w.nations.iter().enumerate().map(|(o, nd)| nat_color(o, &nd.iso, &nd.e)).collect();
        let rcol = self.region_mode_cols();
        let mut own = vec![u16::MAX; w * h];
        let mut col = vec![[18u8, 52, 88]; w * h];
        for j in 0..h {
            let gy = (((j as f32 + 0.5) / h as f32 * GH as f32) as usize).min(GH - 1);
            for i in 0..w {
                let gx = (((i as f32 + 0.5) / w as f32 * GW as f32) as usize).min(GW - 1);
                let ci = gy * GW + gx;
                let rg = self.w.reg[ci];
                if rg == 0 {
                    continue;
                }
                let o = if self.started { self.s.ctrl_of(ci) } else { self.w.regions[rg as usize - 1].nat };
                own[j * w + i] = o;
                col[j * w + i] = match (&rcol, mode) {
                    (Some(rc), _) => rc[rg as usize - 1],
                    (None, TERRAIN) => TER_COL[self.w.ter(ci) as usize],
                    _ => ncol.get(o as usize).copied().unwrap_or(NO_DATA),
                };
            }
        }
        let mut px = vec![0u8; w * h * 4];
        for j in 0..h {
            for i in 0..w {
                let o = own[j * w + i];
                let mut c = col[j * w + i];
                if o != u16::MAX {
                    let edge = [(1usize, 0usize), (0, 1)].iter().any(|&(dx, dy)| {
                        let (x, y) = ((i + dx) % w, (j + dy).min(h - 1));
                        let n = own[y * w + x];
                        n != o && n != u16::MAX
                    });
                    if edge {
                        c = [c[0] / 2 + 10, c[1] / 2 + 10, c[2] / 2 + 10];
                    }
                }
                let k = (j * w + i) * 4;
                px[k..k + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        px
    }
}

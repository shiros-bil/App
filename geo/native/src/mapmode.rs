// Map modes: political (nations), terrain, economy (GDP of each region), population density of each
// region, the United Nations (member states) and disputed land (unrecognised states and contested provinces, and
// apart from them armed groups and rebels) and natural resources (proven reserves of each region, see
// data/resources.json), economic unions and military unions (unions.rs: each union in its colour). The main map
// and the minimap are coloured the same way.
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
pub const ECON_UNIONS: u8 = 7;
pub const MIL_UNIONS: u8 = 8;
pub const N: u8 = 9;
// a nation in no union of the kind shown
const NO_UNION: [u8; 3] = [86, 92, 104];

// natural resources: id (in data/resources.json for the mined ones), name, unit, how many base units the
// file's figures are in, an indicative price per base unit (USD) to weigh them against each other, and whether
// they are valuable (sand, gravel, stone and clay are almost everywhere: they weigh little in the map colour
// and are listed apart)
pub struct Res {
    pub id: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub scale: f64,
    pub usd: f64,
    pub map: bool,
}
const fn r(id: &'static str, name: &'static str, unit: &'static str, scale: f64, usd: f64, map: bool) -> Res {
    Res { id, name, unit, scale, usd, map }
}
pub const RES: [Res; NRES] = [
    r("oil", "Нефть", "барр.", 1e9, 75.0, true),
    r("gas", "Природный газ", "м³", 1e12, 0.28, true),
    r("coal", "Уголь", "т", 1e9, 100.0, true),
    r("iron", "Железная руда", "т", 1e9, 60.0, true),
    r("copper", "Медь", "т", 1e6, 8500.0, true),
    r("gold", "Золото", "т", 1.0, 6.5e7, true),
    r("silver", "Серебро", "т", 1.0, 7.5e5, true),
    r("platinum", "Платиноиды", "т", 1.0, 3.0e7, true),
    r("uranium", "Уран", "т", 1e3, 130000.0, true),
    r("lithium", "Литий", "т", 1e6, 80000.0, true),
    r("bauxite", "Бокситы", "т", 1e9, 40.0, true),
    r("nickel", "Никель", "т", 1e6, 17000.0, true),
    r("cobalt", "Кобальт", "т", 1e3, 33000.0, true),
    r("zinc", "Цинк", "т", 1e6, 2600.0, true),
    r("lead", "Свинец", "т", 1e6, 2100.0, true),
    r("tin", "Олово", "т", 1e3, 25000.0, true),
    r("tungsten", "Вольфрам", "т", 1e3, 35000.0, true),
    r("manganese", "Марганец", "т", 1e6, 1700.0, true),
    r("chromium", "Хромовая руда", "т", 1e6, 300.0, true),
    r("ree", "Редкоземельные металлы", "т", 1e6, 10000.0, true),
    r("diamond", "Алмазы", "кар.", 1e6, 80.0, true),
    r("phosphate", "Фосфориты", "т", 1e9, 100.0, true),
    r("potash", "Калийные соли", "т", 1e6, 300.0, true),
    // worked out from the land itself (terrain of every map cell, major rivers), see terrain_reserves
    r("wood", "Древесина", "м³", 1.0, 50.0, true),
    r("peat", "Торф", "т", 1.0, 30.0, true),
    r("sand", "Песок", "т", 1.0, 10.0, false),
    r("gravel", "Гравий", "т", 1.0, 12.0, false),
    r("stone", "Строительный камень", "т", 1.0, 15.0, false),
    r("clay", "Глина", "т", 1.0, 8.0, false),
];
pub const NRES: usize = 29;
const FIRST_LAND: usize = 23;
// per km² of each terrain class (plains, forest, jungle, hills, mountains, marsh, desert, urban, arctic):
// timber growing stock (scaled to FAO FRA 2020: ~560 bn m³ in the world), peat (a peatland ~1.5 m deep,
// a thin layer in the tundra), and workable sand, gravel, building stone and clay; a major river adds alluvial sand
// and gravel along its cells
const LAND_KM2: [[f64; 9]; 6] = [
    [600.0, 10500.0, 19000.0, 3000.0, 1900.0, 3800.0, 0.0, 400.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 300_000.0, 0.0, 0.0, 8_000.0],
    [400_000.0, 200_000.0, 200_000.0, 100_000.0, 100_000.0, 150_000.0, 3_000_000.0, 100_000.0, 200_000.0],
    [250_000.0, 150_000.0, 150_000.0, 1_000_000.0, 600_000.0, 100_000.0, 300_000.0, 100_000.0, 500_000.0],
    [1_500_000.0, 2_000_000.0, 1_000_000.0, 12_000_000.0, 25_000_000.0, 500_000.0, 3_000_000.0, 1_000_000.0, 5_000_000.0],
    [2_000_000.0, 1_200_000.0, 1_500_000.0, 800_000.0, 300_000.0, 2_500_000.0, 300_000.0, 1_000_000.0, 200_000.0],
];
const RIVER_SAND: f64 = 3_000_000.0;
const RIVER_GRAVEL: f64 = 2_500_000.0;

// timber, peat, sand, gravel, stone and clay of every region, from the terrain of its cells
fn terrain_reserves(w: &crate::world::World, out: &mut [[f64; NRES]]) {
    // a cell's area shrinks toward the poles (the map is equirectangular)
    let cell_h = 20004.0 / GH as f64;
    for j in 0..GH {
        let lat = (90.0 - (j as f64 + 0.5) * 180.0 / GH as f64).to_radians();
        let km2 = 40075.0 * lat.cos() / GW as f64 * cell_h;
        for i in 0..GW {
            let ci = j * GW + i;
            let rg = w.reg[ci];
            if rg == 0 {
                continue;
            }
            let t = (w.ter(ci) as usize).min(8);
            let o = &mut out[rg as usize - 1];
            for k in 0..6 {
                o[FIRST_LAND + k] += LAND_KM2[k][t] * km2;
            }
            if w.riv.get(ci).copied().unwrap_or(0) != 0 {
                o[FIRST_LAND + 2] += RIVER_SAND * km2;
                o[FIRST_LAND + 3] += RIVER_GRAVEL * km2;
            }
        }
    }
}
// proven reserves by country (BP/EI Statistical Review: oil, gas, coal; USGS Mineral Commodity Summaries 2024:
// metals; OECD-NEA/IAEA Red Book 2022: uranium) with the share of each region that holds the fields, basins
// and mines; a country without shares has them spread over its land by area
const RES_JSON: &str = include_str!("../data/resources.json");
// named deposits (data/deposits.json, made by build_deposits.py): name, resource id, lat, lon, reserves in the
// units of resources.json (or null)
const DEP_JSON: &str = include_str!("../data/deposits.json");

pub struct Deposit {
    pub name: String,
    pub res: usize,
    // reserves in base units (0: no figure)
    pub amount: f64,
}

// every named deposit with the region it lies in (an offshore field: the nearest land)
pub fn build_deposits(w: &crate::world::World) -> Vec<(usize, Deposit)> {
    let data: Vec<serde_json::Value> = serde_json::from_str(DEP_JSON).unwrap_or_default();
    let mut out = Vec::new();
    for d in data {
        let (Some(name), Some(id), Some(lat), Some(lon)) = (d.get(0).and_then(|v| v.as_str()), d.get(1).and_then(|v| v.as_str()), d.get(2).and_then(|v| v.as_f64()), d.get(3).and_then(|v| v.as_f64())) else { continue };
        let Some(k) = RES.iter().position(|r| r.id == id) else { continue };
        let gx = (((lon + 180.0) / 360.0 * GW as f64) as i64).rem_euclid(GW as i64);
        let gy = (((90.0 - lat) / 180.0 * GH as f64) as i64).clamp(0, GH as i64 - 1);
        // the cell itself, else the nearest land in growing rings (about 1000 km at most)
        let mut reg = 0u16;
        'search: for rad in 0i64..90 {
            for dy in -rad..=rad {
                for dx in -rad..=rad {
                    if dx.abs().max(dy.abs()) != rad {
                        continue;
                    }
                    let y = gy + dy;
                    if y < 0 || y >= GH as i64 {
                        continue;
                    }
                    let x = (gx + dx).rem_euclid(GW as i64);
                    let r = w.reg[y as usize * GW + x as usize];
                    if r != 0 {
                        reg = r;
                        break 'search;
                    }
                }
            }
        }
        if reg == 0 {
            continue;
        }
        let amount = d.get(4).and_then(|v| v.as_f64()).unwrap_or(0.0) * RES[k].scale;
        out.push((reg as usize - 1, Deposit { name: name.to_string(), res: k, amount }));
    }
    out
}
// unrecognised states and the country whose land (and reserves) they sit on
const ON_LAND_OF: &[(&str, &str)] = &[("dnr", "ua"), ("lnr", "ua"), ("abh", "ge"), ("sos", "ge"), ("pmr", "md"), ("art", "az"),
    ("xk", "rs"), ("eh", "ma"), ("Сомалиленд", "so"), ("Северный Кипр", "cy")];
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
    // the regions of a country: its own, those of the rebels inside it and those of the unrecognised states
    // on its land (the Donbas coal lies largely in the DNR and LNR, Bou Craa phosphate in Western Sahara...)
    let country_of = |r: usize| -> &str {
        let nd = &w.nations[w.regions[r].nat as usize];
        if let Some(&(_, st)) = ON_LAND_OF.iter().find(|(k, _)| (!nd.iso.is_empty() && nd.iso == *k) || nd.n == *k) {
            return st;
        }
        match nd.par {
            Some(p) if (p as usize) < w.nations.len() => &w.nations[p as usize].iso,
            _ => &nd.iso,
        }
    };
    terrain_reserves(w, &mut out);
    for (k, rs) in RES.iter().enumerate().take(FIRST_LAND) {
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
    // a region holds at least what its named deposits hold
    let mut dep = vec![[0f64; NRES]; n];
    for (r, d) in build_deposits(w) {
        dep[r][d.res] += d.amount;
    }
    for r in 0..n {
        for k in 0..NRES {
            out[r][k] = out[r][k].max(dep[r][k]);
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
    pub fn deposits(&self) -> &Vec<(usize, Deposit)> {
        self.deps.get_or_init(|| build_deposits(&self.w))
    }
    // the named deposits of a region, biggest first: [name, resource, reserves or ""]
    pub fn deposits_json(&self, r: usize) -> serde_json::Value {
        let mut v: Vec<&Deposit> = self.deposits().iter().filter(|(g, _)| *g == r).map(|(_, d)| d).collect();
        v.sort_by(|a, b| (b.amount * RES[b.res].usd).partial_cmp(&(a.amount * RES[a.res].usd)).unwrap_or(std::cmp::Ordering::Equal));
        serde_json::Value::Array(
            v.iter()
                .map(|d| serde_json::json!([d.name, RES[d.res].name, if d.amount > 0.0 { fmt_amount(d.amount, RES[d.res].unit) } else { String::new() }]))
                .collect(),
        )
    }
    // the region panel in the resources mode: its proven reserves, richest first
    pub fn reserves_json(&self, r: usize) -> serde_json::Value {
        let Some(x) = self.reserves().get(r) else { return serde_json::Value::Null };
        // the valuable ones first (most valuable on top), then the building materials in a fixed order
        let mut v: Vec<usize> = (0..NRES).filter(|&k| RES[k].map && x[k] >= 1.0).collect();
        v.sort_by(|&a, &b| (x[b] * RES[b].usd).partial_cmp(&(x[a] * RES[a].usd)).unwrap_or(std::cmp::Ordering::Equal));
        v.extend((0..NRES).filter(|&k| !RES[k].map && x[k] >= 1.0));
        // third item: 1 for building materials (the panel puts them under their own heading)
        serde_json::Value::Array(v.iter().map(|&k| serde_json::json!([RES[k].name, fmt_amount(x[k], RES[k].unit), if RES[k].map { 0 } else { 1 }])).collect())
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
                // shade by the valuable reserves per km²; a region with only sand, stone and the like (any land
                // has them) gets the palest shade, never "nothing"
                let rv = self.reserves();
                // per km²: how rich the land is, not how big the region is
                let v: Vec<f64> = rv
                    .iter()
                    .enumerate()
                    .map(|(r, x)| (0..NRES).filter(|&k| RES[k].map).map(|k| x[k] * RES[k].usd).sum::<f64>() / (self.w.rkm[r] as f64).max(1.0))
                    .collect();
                let rk = ranks(&v);
                Some(
                    rk.iter()
                        .zip(rv.iter())
                        .map(|(t, x)| match t {
                            Some(t) => ramp(0.08 + 0.92 * *t, RES_LO, RES_MID, RES_HI),
                            None if (0..NRES).any(|k| x[k] >= 1.0) => ramp(0.0, RES_LO, RES_MID, RES_HI),
                            None => RES_NONE,
                        })
                        .collect(),
                )
            }
            ECON_UNIONS | MIL_UNIONS => {
                let kind = if m == ECON_UNIONS { crate::unions::ECON } else { crate::unions::MIL };
                // each nation's colour: its first union of that kind (in the order of unions.rs)
                let mut col = vec![NO_UNION; self.w.nations.len()];
                for (u, x) in self.s.g.unions.iter().enumerate().rev() {
                    let d = self.s.udef(u);
                    if d.kind != kind {
                        continue;
                    }
                    for &o in &x.members {
                        if let Some(c) = col.get_mut(o as usize) {
                            *c = d.col;
                        }
                    }
                }
                Some((0..n).map(|r| col.get(self.region_owner(r) as usize).copied().unwrap_or(NO_UNION)).collect())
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

    // the player's country alone, for the overview: its land in its colour, neighbours dim, water clear; the
    // frame is the country's extent with a margin (a country across the date line is taken from the side where
    // it is compact)
    fn nat_frame(&self, w: usize, h: usize) -> Option<(f32, f32, f32, f32)> {
        let p = if self.started { self.s.g.player } else { 0 };
        let regs: Vec<u32> = self.s.terr(p).clone();
        if regs.is_empty() {
            return None;
        }
        let mw = crate::topo::MW;
        // the main body: land-connected own regions around the most populous one (overseas lands and
        // exclaves are drawn when they fall inside the frame, but do not stretch it)
        let start = *regs.iter().max_by(|a, b| self.s.g.pop[**a as usize].partial_cmp(&self.s.g.pop[**b as usize]).unwrap_or(std::cmp::Ordering::Equal)).unwrap();
        let mut body = vec![start];
        let mut seen: std::collections::HashSet<u32> = [start].into_iter().collect();
        let mut i = 0;
        while i < body.len() {
            let r = body[i];
            i += 1;
            for &q in &self.w.nb[r as usize] {
                if self.s.g.owner[q as usize] == p && seen.insert(q) {
                    body.push(q);
                }
            }
        }
        // a region whose box spans half the world crosses the date line: it can not place the frame
        let mut bbs: Vec<[f32; 4]> = body.iter().map(|&r| self.w.bb(r as usize)).filter(|b| b[2] - b[0] < mw / 2.0).collect();
        if bbs.is_empty() {
            bbs = body.iter().map(|&r| self.w.bb(r as usize)).collect();
        }
        let span = |shift: bool| {
            let (mut x0, mut x1) = (f32::MAX, f32::MIN);
            for b in &bbs {
                let (a, c) = if shift && b[0] < mw / 2.0 { (b[0] + mw, b[2] + mw) } else { (b[0], b[2]) };
                x0 = x0.min(a);
                x1 = x1.max(c);
            }
            (x0, x1)
        };
        let (a0, a1) = span(false);
        let (b0, b1) = span(true);
        let (x0, x1) = if b1 - b0 < a1 - a0 { (b0, b1) } else { (a0, a1) };
        let y0 = bbs.iter().map(|b| b[1]).fold(f32::MAX, f32::min);
        let y1 = bbs.iter().map(|b| b[3]).fold(f32::MIN, f32::max);
        // keep the map's proportions inside the w x h frame
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let mut sx = (x1 - x0) * 1.15;
        let mut sy = (y1 - y0) * 1.15;
        let aspect = w as f32 / h as f32;
        if sx / sy < aspect {
            sx = sy * aspect;
        } else {
            sy = sx / aspect;
        }
        Some((cx, cy, sx, sy))
    }

    pub fn natmap(&self, w: usize, h: usize) -> Vec<u8> {
        let (w, h) = (w.clamp(16, 1024), h.clamp(16, 1024));
        let p = if self.started { self.s.g.player } else { 0 };
        let mut px = vec![0u8; w * h * 4];
        let Some((cx, cy, sx, sy)) = self.nat_frame(w, h) else { return px };
        let nd = &self.w.nations[p as usize];
        let c = nat_color(p as usize, &nd.iso, &nd.e);
        let mut own = vec![0u8; w * h];
        for j in 0..h {
            let my = cy - sy / 2.0 + (j as f32 + 0.5) / h as f32 * sy;
            for i in 0..w {
                let mx = cx - sx / 2.0 + (i as f32 + 0.5) / w as f32 * sx;
                if my < 0.0 || my >= crate::topo::MH {
                    continue;
                }
                let ci = self.s.cell_at(mx, my);
                let rg = self.w.reg[ci];
                if rg == 0 {
                    continue;
                }
                let o = if self.started { self.s.ctrl_of(ci) } else { self.w.regions[rg as usize - 1].nat };
                own[j * w + i] = if o == p { 2 } else { 1 };
            }
        }
        for j in 0..h {
            for i in 0..w {
                let v = own[j * w + i];
                let k = (j * w + i) * 4;
                let col = match v {
                    2 => {
                        // the land border: an own pixel next to another country's land
                        let edge = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                            let (x, y) = (i as i32 + dx, j as i32 + dy);
                            x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && own[y as usize * w + x as usize] == 1
                        });
                        if edge { [255, 255, 255, 255] } else { [c[0], c[1], c[2], 255] }
                    }
                    1 => [70, 78, 96, 255],
                    _ => [0, 0, 0, 0],
                };
                px[k..k + 4].copy_from_slice(&col);
            }
        }
        px
    }
    // the player's country as a grid of regions for the pledge map: per pixel a little-endian i32, the region
    // (own land), -2 another country's land, -1 water; framed like natmap
    pub fn natregs(&self, w: usize, h: usize) -> Vec<u8> {
        let (w, h) = (w.clamp(16, 1024), h.clamp(16, 1024));
        let p = if self.started { self.s.g.player } else { 0 };
        let mut out = vec![0u8; w * h * 4];
        let fr = self.nat_frame(w, h);
        for j in 0..h {
            for i in 0..w {
                let mut v: i32 = -1;
                if let Some((cx, cy, sx, sy)) = fr {
                    let my = cy - sy / 2.0 + (j as f32 + 0.5) / h as f32 * sy;
                    let mx = cx - sx / 2.0 + (i as f32 + 0.5) / w as f32 * sx;
                    if my >= 0.0 && my < crate::topo::MH {
                        let ci = self.s.cell_at(mx, my);
                        let rg = self.w.reg[ci];
                        if rg != 0 {
                            let r = rg as usize - 1;
                            v = if self.started && self.s.g.owner.get(r) == Some(&p) { r as i32 } else { -2 };
                        }
                    }
                }
                out[(j * w + i) * 4..(j * w + i) * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        out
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

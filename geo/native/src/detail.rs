// Detailed map layer for close zoom: OSM roads and railways, read tile by tile from a packed file
// inside the APK, never from the network.
use crate::topo::{MH, MW};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

pub const TX: usize = 180;
pub const TY: usize = 90;
// road classes as stored: 1 motorway, 2 trunk, 3 primary, 4 secondary, 6 railway
pub const NCLS: usize = 7;

// zoom thresholds (camera k)
pub const K_LOAD: f32 = 44.0;
pub const K_TOWN: f32 = 60.0;
pub const K_VILLAGE: f32 = 170.0;
pub const K_MAJOR: f32 = 60.0;
pub const K_PRIMARY: f32 = 100.0;
pub const K_SECONDARY: f32 = 170.0;

pub fn tile_origin_q(t: usize, q: i64) -> (i64, i64) {
    let (w, h) = (MW as i64 * q, MH as i64 * q);
    ((t % TX) as i64 * w / TX as i64, (t / TX) as i64 * h / TY as i64)
}
pub fn tile_origin(t: usize, q: i64) -> [f64; 2] {
    let (x, y) = tile_origin_q(t, q);
    [x as f64 / q as f64, y as f64 / q as f64]
}
pub fn tile_w() -> f32 {
    MW / TX as f32
}
pub fn tile_h() -> f32 {
    MH / TY as f32
}

// a packed file: 'XXXX' u16 tx u16 ty u32 q, (u32 off, u32 len) per tile, raw-deflate blobs
pub struct Pack {
    file: std::fs::File,
    base: u64,
    pub q: i64,
    idx: Vec<(u32, u32)>,
}
impl Pack {
    pub fn open(path: &str, base: u64, magic: &[u8; 4]) -> Option<Pack> {
        let mut file = std::fs::File::open(path).ok()?;
        file.seek(SeekFrom::Start(base)).ok()?;
        let mut h = [0u8; 12];
        file.read_exact(&mut h).ok()?;
        if &h[0..4] != magic || u16::from_le_bytes([h[4], h[5]]) as usize != TX || u16::from_le_bytes([h[6], h[7]]) as usize != TY {
            return None;
        }
        let q = u32::from_le_bytes([h[8], h[9], h[10], h[11]]) as i64;
        let mut ib = vec![0u8; TX * TY * 8];
        file.read_exact(&mut ib).ok()?;
        let idx = ib.chunks(8).map(|c| (u32::from_le_bytes([c[0], c[1], c[2], c[3]]), u32::from_le_bytes([c[4], c[5], c[6], c[7]]))).collect();
        Some(Pack { file, base, q, idx })
    }
    pub fn has(&self, t: usize) -> bool {
        self.idx.get(t).map(|e| e.1 > 0).unwrap_or(false)
    }
    pub fn tile(&mut self, t: usize) -> Option<Vec<u8>> {
        let (o, l) = *self.idx.get(t)?;
        if l == 0 {
            return None;
        }
        self.file.seek(SeekFrom::Start(self.base + o as u64)).ok()?;
        let mut b = vec![0u8; l as usize];
        self.file.read_exact(&mut b).ok()?;
        miniz_oxide::inflate::decompress_to_vec(&b).ok()
    }
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> Rd<'a> {
    fn v(&mut self) -> u64 {
        let mut r = 0u64;
        let mut s = 0;
        while self.p < self.b.len() {
            let c = self.b[self.p];
            self.p += 1;
            r |= ((c & 0x7f) as u64) << s;
            if c & 0x80 == 0 {
                break;
            }
            s += 7;
        }
        r
    }
    fn z(&mut self) -> i64 {
        let v = self.v();
        ((v >> 1) as i64) ^ -((v & 1) as i64)
    }
    fn u8(&mut self) -> u8 {
        let c = self.b.get(self.p).copied().unwrap_or(0);
        self.p += 1;
        c
    }
}

pub struct RoadTile {
    // tile-local segments x0,y0,x1,y1,class (map units relative to the tile origin)
    pub segs: Vec<[f32; 5]>,
    // per class: range in segs
    pub rng: [(u32, u32); NCLS],
}

// settlement from the downloaded GeoNames pack (tile-local position)
#[derive(Clone)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    // 0 city, 1 town, 2 village
    pub kind: u8,
    pub pop: u32,
    pub name: String,
}

pub struct DTile {
    pub org: [f64; 2],
    pub roads: Option<RoadTile>,
    pub places: Vec<Place>,
    pub used: u64,
}

pub struct Detail {
    roads: Option<Pack>,
    places: Option<Pack>,
    pub q: i64,
    pub tiles: HashMap<u32, DTile>,
    pub frame: u64,
    // tiles dropped since the renderer last looked (their GPU buffers must go too)
    pub evicted: Vec<u32>,
}

fn decode_places(b: &[u8], q: i64) -> Vec<Place> {
    let mut r = Rd { b, p: 0 };
    let n = r.v();
    let inv = 1.0 / q as f64;
    let mut out = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let x = r.v() as f64 * inv;
        let y = r.v() as f64 * inv;
        let kind = r.u8();
        let pl = r.u8();
        let pop = if pl == 0 { 0 } else { (2f64.powf(pl as f64 / 8.0)) as u32 };
        let nl = r.u8() as usize;
        let e = (r.p + nl).min(b.len());
        let name = String::from_utf8_lossy(&b[r.p..e]).into_owned();
        r.p = e;
        out.push(Place { x: x as f32, y: y as f32, kind, pop, name });
    }
    out
}

fn decode_roads(b: &[u8], org_q: (i64, i64), q: i64) -> RoadTile {
    let mut r = Rd { b, p: 0 };
    let mut segs = Vec::new();
    let mut rng = [(0u32, 0u32); NCLS];
    let inv = 1.0 / q as f64;
    for c in [4usize, 3, 2, 1, 6] {
        let st = segs.len() as u32;
        let nl = r.v();
        // each line starts as a delta from where the previous one (same class) ended
        let (mut x, mut y) = (org_q.0, org_q.1);
        for _ in 0..nl {
            let np = r.v();
            let mut pts: Vec<[f32; 2]> = Vec::with_capacity(np as usize);
            for _ in 0..np {
                x += r.z();
                y += r.z();
                pts.push([((x - org_q.0) as f64 * inv) as f32, ((y - org_q.1) as f64 * inv) as f32]);
            }
            // stubs of a couple of km (sidings, yard tracks, cut-off road ends) are dropped: on the map they
            // are only loose dashes
            let len: f32 = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
            let min = if c == 6 { 0.14 } else { 0.06 };
            if len < min {
                continue;
            }
            for w in pts.windows(2) {
                segs.push([w[0][0], w[0][1], w[1][0], w[1][1], c as f32]);
            }
        }
        rng[c] = (st, segs.len() as u32 - st);
    }
    RoadTile { segs, rng }
}

impl Detail {
    pub fn open(rpath: &str, roads_off: u64) -> Detail {
        let roads = if rpath.is_empty() { None } else { Pack::open(rpath, roads_off, b"RDS1") };
        let q = roads.as_ref().map(|p| p.q).unwrap_or(2048);
        Detail { roads, places: None, q, tiles: HashMap::new(), frame: 0, evicted: vec![] }
    }
    pub fn empty() -> Detail {
        Detail { roads: None, places: None, q: 2048, tiles: HashMap::new(), frame: 0, evicted: vec![] }
    }
    // downloaded settlements pack (or none)
    pub fn set_places(&mut self, path: &str) -> bool {
        self.places = if path.is_empty() { None } else { Pack::open(path, 0, b"PLC1") };
        self.evicted.extend(self.tiles.keys().copied());
        self.tiles.clear();
        self.places.is_some()
    }
    pub fn has_places(&self) -> bool {
        self.places.is_some()
    }
    pub fn available(&self) -> bool {
        self.roads.is_some() || self.places.is_some()
    }
    // tiles covering a map rectangle (x may run past the date line; returned with their x shift)
    pub fn tiles_in(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(usize, f32)> {
        let (tw, th) = (tile_w(), tile_h());
        let mut out = Vec::new();
        let j0 = ((y0 / th).floor() as i32).clamp(0, TY as i32 - 1);
        let j1 = ((y1 / th).floor() as i32).clamp(0, TY as i32 - 1);
        let i0 = (x0 / tw).floor() as i32;
        let i1 = (x1 / tw).floor() as i32;
        if i1 - i0 > TX as i32 {
            return out;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                let ii = i.rem_euclid(TX as i32);
                let shift = (i - ii) as f32 / TX as f32 * MW;
                out.push((j as usize * TX + ii as usize, shift));
            }
        }
        out
    }
    // make sure the tiles are decoded; spends at most `budget_ms` on new ones (nearest first). True if all ready.
    pub fn ensure(&mut self, want: &[(usize, f32)], cx: f32, cy: f32, budget_ms: f64) -> bool {
        self.frame += 1;
        let t0 = std::time::Instant::now();
        let mut todo: Vec<(f32, usize)> = Vec::new();
        for &(t, sh) in want {
            if let Some(d) = self.tiles.get_mut(&(t as u32)) {
                d.used = self.frame;
                continue;
            }
            let has = self.roads.as_ref().map(|p| p.has(t)).unwrap_or(false) || self.places.as_ref().map(|p| p.has(t)).unwrap_or(false);
            if !has {
                continue;
            }
            let o = tile_origin(t, self.q);
            let d = ((o[0] as f32 + sh + tile_w() / 2.0 - cx).powi(2) + (o[1] as f32 + tile_h() / 2.0 - cy).powi(2)).sqrt();
            todo.push((d, t));
        }
        todo.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut all = true;
        let rq = p_q(&self.roads);
        for (n, &(_, t)) in todo.iter().enumerate() {
            if n > 0 && t0.elapsed().as_secs_f64() * 1000.0 > budget_ms {
                all = false;
                break;
            }
            let roads = self.roads.as_mut().and_then(|p| p.tile(t)).map(|b| decode_roads(&b, tile_origin_q(t, rq), rq));
            let pq = p_q(&self.places);
            let places = self.places.as_mut().and_then(|p| p.tile(t)).map(|b| decode_places(&b, pq)).unwrap_or_default();
            self.tiles.insert(t as u32, DTile { org: tile_origin(t, self.q), roads, places, used: self.frame });
        }
        // forget least recently seen tiles once the cache is big (count, or decoded segments ~20 bytes each)
        let segs: usize = self.tiles.values().map(|d| d.roads.as_ref().map(|r| r.segs.len()).unwrap_or(0)).sum();
        if self.tiles.len() > 120 || segs > 3_000_000 {
            let f = self.frame;
            let mut old: Vec<(u64, u32, usize)> = self.tiles.iter().filter(|(_, d)| d.used + 2 < f).map(|(k, d)| (d.used, *k, d.roads.as_ref().map(|r| r.segs.len()).unwrap_or(0))).collect();
            old.sort();
            let (mut n, mut sg) = (self.tiles.len(), segs);
            for (_, k, c) in old {
                if n <= 90 && sg <= 2_200_000 {
                    break;
                }
                self.tiles.remove(&k);
                self.evicted.push(k);
                n -= 1;
                sg -= c;
            }
        }
        all
    }
}
fn p_q(p: &Option<Pack>) -> i64 {
    p.as_ref().map(|p| p.q).unwrap_or(2048)
}


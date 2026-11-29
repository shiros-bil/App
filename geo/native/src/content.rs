// Extra content downloaded by the app from official sources and converted on the device:
// - settlements: GeoNames cities500.txt -> places pack (same tiled format as detail::Pack, magic PLC1)
// - buildings: Microsoft Global ML Building Footprints (GeoJSON lines, gzip) -> one file per quadkey with
//   every footprint as an oriented rectangle (BLD1)
// - relief: AWS Terrain Tiles (terrarium PNG, zoom 5) -> one shaded-relief texture in Web Mercator (RLF2)
use crate::detail::{TX, TY};
use crate::topo::{MH, MW};
use std::io::Write;

fn vb(mut v: u64, o: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            o.push(b | 0x80);
        } else {
            o.push(b);
            return;
        }
    }
}

fn write_atomic(path: &str, data: &[u8]) -> Result<(), String> {
    let tmp = format!("{}.tmp", path);
    std::fs::File::create(&tmp).and_then(|mut f| f.write_all(data)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

// ---------------- settlements ----------------
fn cyr(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}
fn translit(s: &str) -> String {
    let mut o = String::new();
    for c in s.to_lowercase().chars() {
        let t = match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'е' | 'э' => "e", 'ё' => "yo", 'ж' => "zh", 'з' => "z",
            'и' => "i", 'й' | 'ы' => "y", 'к' => "k", 'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r",
            'с' => "s", 'т' => "t", 'у' => "u", 'ф' => "f", 'х' => "kh", 'ц' => "ts", 'ч' => "ch", 'ш' => "sh", 'щ' => "shch",
            'ю' => "yu", 'я' => "ya", 'ь' | 'ъ' => "", '-' | ' ' => "",
            _ => "",
        };
        if t.is_empty() && c.is_ascii_alphanumeric() {
            o.push(c);
        } else {
            o.push_str(t);
        }
    }
    o
}
fn lev(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + (a[i - 1] != b[j - 1]) as usize);
        }
        prev = cur;
    }
    prev[b.len()]
}
// the Russian name among the alternates: Cyrillic, no letters of other Cyrillic alphabets, and closest
// (by Russian transliteration) to the ASCII name
fn ru_name<'a>(alts: &'a str, ascii: &str) -> Option<&'a str> {
    let target: String = ascii.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    alts.split(',')
        .filter(|a| cyr(a) && !a.chars().any(|c| "іїєґўјљњћђѓќѕІЇЄҐЎЈЉЊЋЂЃЌЅ".contains(c)) && a.chars().count() < 40)
        .min_by_key(|a| lev(&translit(a), &target))
}

pub fn cvt_places(txt: &str, out: &str) -> Result<usize, String> {
    let data = std::fs::read(txt).map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&data);
    let q: i64 = 2048;
    let (wq, hq) = (MW as i64 * q, MH as i64 * q);
    let mut tiles: Vec<Vec<(u8, u32, u64, u64, Vec<u8>)>> = vec![Vec::new(); TX * TY];
    let mut n = 0;
    for line in s.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 15 || f[6] != "P" {
            continue;
        }
        let (lat, lon): (f64, f64) = match (f[4].parse(), f[5].parse()) {
            (Ok(a), Ok(b)) => (a, b),
            _ => continue,
        };
        let pop: u32 = f[14].parse().unwrap_or(0);
        let kind = if f[7] == "PPLC" || pop >= 500_000 { 0 } else if pop >= 20_000 || f[7].starts_with("PPLA") { 1 } else { 2 };
        let name = ru_name(f[3], f[2]).unwrap_or(f[1]).trim();
        if name.is_empty() {
            continue;
        }
        let x = (((lon + 180.0) / 360.0 * wq as f64).round() as i64).clamp(0, wq - 1);
        let y = (((90.0 - lat) / 180.0 * hq as f64).round() as i64).clamp(0, hq - 1);
        let (tx, ty) = ((x * TX as i64 / wq) as usize, (y * TY as i64 / hq) as usize);
        let t = ty.min(TY - 1) * TX + tx.min(TX - 1);
        let (ox, oy) = (tx as i64 * wq / TX as i64, ty as i64 * hq / TY as i64);
        let mut nb = name.as_bytes().to_vec();
        nb.truncate(120);
        while std::str::from_utf8(&nb).is_err() {
            nb.pop();
        }
        tiles[t].push((kind, u32::MAX - pop, (x - ox).max(0) as u64, (y - oy).max(0) as u64, nb));
        n += 1;
    }
    let hdr = 12 + TX * TY * 8;
    let mut idx = Vec::with_capacity(TX * TY * 8);
    let mut body = Vec::new();
    for t in tiles.iter_mut() {
        if t.is_empty() {
            idx.extend_from_slice(&[0u8; 8]);
            continue;
        }
        t.sort();
        let mut b = Vec::new();
        vb(t.len() as u64, &mut b);
        for (k, ip, dx, dy, nm) in t.iter() {
            vb(*dx, &mut b);
            vb(*dy, &mut b);
            b.push(*k);
            let pop = u32::MAX - ip;
            b.push(if pop <= 1 { 0 } else { ((pop as f64).log2() * 8.0).round().clamp(1.0, 255.0) as u8 });
            b.push(nm.len() as u8);
            b.extend_from_slice(nm);
        }
        let z = miniz_oxide::deflate::compress_to_vec(&b, 7);
        idx.extend_from_slice(&((hdr + body.len()) as u32).to_le_bytes());
        idx.extend_from_slice(&(z.len() as u32).to_le_bytes());
        body.extend_from_slice(&z);
    }
    let mut out_b = b"PLC1".to_vec();
    out_b.extend_from_slice(&(TX as u16).to_le_bytes());
    out_b.extend_from_slice(&(TY as u16).to_le_bytes());
    out_b.extend_from_slice(&(q as u32).to_le_bytes());
    out_b.extend_from_slice(&idx);
    out_b.extend_from_slice(&body);
    write_atomic(out, &out_b)?;
    Ok(n)
}

// ---------------- buildings ----------------
pub fn gunzip(b: &[u8]) -> Result<Vec<u8>, String> {
    // concatenated gzip members are joined
    let mut out = Vec::new();
    let mut p = 0;
    while p + 18 <= b.len() && b[p] == 0x1f && b[p + 1] == 0x8b {
        let flg = b[p + 3];
        let mut q = p + 10;
        if flg & 4 != 0 {
            let xl = u16::from_le_bytes([b[q], b[q + 1]]) as usize;
            q += 2 + xl;
        }
        for bit in [8u8, 16] {
            if flg & bit != 0 {
                while q < b.len() && b[q] != 0 {
                    q += 1;
                }
                q += 1;
            }
        }
        if flg & 2 != 0 {
            q += 2;
        }
        if q >= b.len() {
            break;
        }
        let mut st = miniz_oxide::inflate::stream::InflateState::new(miniz_oxide::DataFormat::Raw);
        let mut buf = vec![0u8; 1 << 16];
        let mut inp = &b[q..];
        let mut used = 0usize;
        loop {
            let r = miniz_oxide::inflate::stream::inflate(&mut st, inp, &mut buf, miniz_oxide::MZFlush::None);
            inp = &inp[r.bytes_consumed..];
            used += r.bytes_consumed;
            out.extend_from_slice(&buf[..r.bytes_written]);
            match r.status {
                Ok(miniz_oxide::MZStatus::StreamEnd) => break,
                Ok(_) => {
                    if r.bytes_consumed == 0 && r.bytes_written == 0 {
                        return Err("gzip: truncated".into());
                    }
                }
                Err(e) => return Err(format!("gzip: {:?}", e)),
            }
        }
        p = q + used + 8;
    }
    if out.is_empty() {
        return Err("gzip: no data".into());
    }
    Ok(out)
}

// bounds of a Web Mercator quadkey tile: lon0, lat0 (south), lon1, lat1 (north)
pub fn quadkey_bounds(qk: &str) -> Option<[f64; 4]> {
    let (mut x, mut y) = (0u32, 0u32);
    for c in qk.chars() {
        let d = c.to_digit(10)?;
        if d > 3 {
            return None;
        }
        x = x * 2 + (d & 1);
        y = y * 2 + (d >> 1);
    }
    let z = qk.len() as i32;
    let n = (1u64 << z) as f64;
    let lon = |x: f64| x / n * 360.0 - 180.0;
    let lat = |y: f64| (std::f64::consts::PI * (1.0 - 2.0 * y / n)).sinh().atan().to_degrees();
    Some([lon(x as f64), lat(y as f64 + 1.0), lon(x as f64 + 1.0), lat(y as f64)])
}

fn num(b: &[u8], p: &mut usize) -> Option<f64> {
    while *p < b.len() && !(b[*p] == b'-' || b[*p].is_ascii_digit()) {
        if b[*p] == b']' {
            return None;
        }
        *p += 1;
    }
    let s = *p;
    while *p < b.len() && (b[*p] == b'-' || b[*p] == b'.' || b[*p] == b'e' || b[*p] == b'E' || b[*p] == b'+' || b[*p].is_ascii_digit()) {
        *p += 1;
    }
    std::str::from_utf8(&b[s..*p]).ok()?.parse().ok()
}

// one building as an oriented rectangle: centre lon/lat, width/depth (m), angle (rad), height (m)
pub struct Rect {
    pub lon: f64,
    pub lat: f64,
    pub w: f32,
    pub d: f32,
    pub ang: f32,
    pub h: f32,
}

fn rect_of(ring: &[[f64; 2]], h: f32) -> Option<Rect> {
    if ring.len() < 3 {
        return None;
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for p in ring {
        cx += p[0];
        cy += p[1];
    }
    cx /= ring.len() as f64;
    cy /= ring.len() as f64;
    let ky = 111_320.0;
    let kx = ky * cy.to_radians().cos();
    let pts: Vec<[f64; 2]> = ring.iter().map(|p| [(p[0] - cx) * kx, (p[1] - cy) * ky]).collect();
    // orientation of the longest edge
    let mut best = (0.0, 0.0f64);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l > best.0 {
            best = (l, (b[1] - a[1]).atan2(b[0] - a[0]));
        }
    }
    let (c, s) = (best.1.cos(), best.1.sin());
    let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in &pts {
        let u = p[0] * c + p[1] * s;
        let v = -p[0] * s + p[1] * c;
        u0 = u0.min(u);
        u1 = u1.max(u);
        v0 = v0.min(v);
        v1 = v1.max(v);
    }
    let (um, vm) = ((u0 + u1) / 2.0, (v0 + v1) / 2.0);
    let (mx, my) = (um * c - vm * s, um * s + vm * c);
    let mut ang = best.1;
    if ang < 0.0 {
        ang += std::f64::consts::PI;
    }
    if ang >= std::f64::consts::PI {
        ang -= std::f64::consts::PI;
    }
    Some(Rect { lon: cx + mx / kx, lat: cy + my / ky, w: (u1 - u0) as f32, d: (v1 - v0) as f32, ang: ang as f32, h })
}

pub fn parse_buildings(text: &[u8]) -> Vec<Rect> {
    let mut out = Vec::new();
    for line in text.split(|&c| c == b'\n') {
        let find = |pat: &[u8]| line.windows(pat.len()).position(|w| w == pat);
        let h = find(b"\"height\"").and_then(|i| {
            let mut p = i + 8;
            num(line, &mut p)
        });
        let h = h.map(|v| v as f32).filter(|v| *v > 0.0).unwrap_or(0.0);
        let mut p = match find(b"\"coordinates\"") {
            Some(i) => i + 13,
            None => continue,
        };
        // first ring only (outer boundary)
        let mut depth = 0;
        while p < line.len() {
            if line[p] == b'[' {
                depth += 1;
                if depth == 3 {
                    break;
                }
            }
            p += 1;
        }
        let mut ring: Vec<[f64; 2]> = Vec::new();
        loop {
            while p < line.len() && line[p] != b'[' && line[p] != b']' {
                p += 1;
            }
            if p >= line.len() || line[p] == b']' {
                break;
            }
            p += 1;
            let x = match num(line, &mut p) {
                Some(v) => v,
                None => break,
            };
            let y = match num(line, &mut p) {
                Some(v) => v,
                None => break,
            };
            ring.push([x, y]);
            while p < line.len() && line[p] != b']' {
                p += 1;
            }
            p += 1;
        }
        if ring.len() > 3 && ring[0] == ring[ring.len() - 1] {
            ring.pop();
        }
        if let Some(r) = rect_of(&ring, h) {
            out.push(r);
        }
    }
    out
}

// BLD1: lon0,lat0,lon1,lat1 (f64), count (u32), then per building: x,y (u16 inside the bounds), width and
// depth (u16, dm), angle (u8, 0..pi), height (u8, m); everything after the magic is raw deflate
pub fn cvt_buildings(gz: &str, out: &str, quadkey: &str) -> Result<usize, String> {
    let b = quadkey_bounds(quadkey).ok_or("bad quadkey")?;
    let raw = gunzip(&std::fs::read(gz).map_err(|e| e.to_string())?)?;
    let rs = parse_buildings(&raw);
    let mut d = Vec::with_capacity(36 + rs.len() * 10);
    for v in b {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(&(rs.len() as u32).to_le_bytes());
    for r in &rs {
        let x = ((r.lon - b[0]) / (b[2] - b[0]) * 65535.0).round().clamp(0.0, 65535.0) as u16;
        let y = ((r.lat - b[1]) / (b[3] - b[1]) * 65535.0).round().clamp(0.0, 65535.0) as u16;
        d.extend_from_slice(&x.to_le_bytes());
        d.extend_from_slice(&y.to_le_bytes());
        d.extend_from_slice(&((r.w * 10.0).round().clamp(1.0, 65535.0) as u16).to_le_bytes());
        d.extend_from_slice(&((r.d * 10.0).round().clamp(1.0, 65535.0) as u16).to_le_bytes());
        d.push((r.ang / std::f32::consts::PI * 255.0).round().clamp(0.0, 255.0) as u8);
        d.push(r.h.round().clamp(0.0, 255.0) as u8);
    }
    let mut o = b"BLD1".to_vec();
    o.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&d, 6));
    write_atomic(out, &o)?;
    Ok(rs.len())
}

pub struct BldTile {
    pub b: [f64; 4],
    pub rs: Vec<Rect>,
}
pub fn load_buildings(path: &str) -> Option<BldTile> {
    let f = std::fs::read(path).ok()?;
    if f.len() < 4 || &f[0..4] != b"BLD1" {
        return None;
    }
    let d = miniz_oxide::inflate::decompress_to_vec(&f[4..]).ok()?;
    if d.len() < 36 {
        return None;
    }
    let g = |i: usize| f64::from_le_bytes(d[i..i + 8].try_into().unwrap());
    let b = [g(0), g(8), g(16), g(24)];
    let n = u32::from_le_bytes(d[32..36].try_into().unwrap()) as usize;
    let mut rs = Vec::with_capacity(n);
    for i in 0..n {
        let o = 36 + i * 10;
        if o + 10 > d.len() {
            break;
        }
        let u = |k: usize| u16::from_le_bytes([d[o + k], d[o + k + 1]]) as f64;
        rs.push(Rect {
            lon: b[0] + u(0) / 65535.0 * (b[2] - b[0]),
            lat: b[1] + u(2) / 65535.0 * (b[3] - b[1]),
            w: u(4) as f32 / 10.0,
            d: u(6) as f32 / 10.0,
            ang: d[o + 8] as f32 / 255.0 * std::f32::consts::PI,
            h: d[o + 9] as f32,
        });
    }
    Some(BldTile { b, rs })
}

// ---------------- relief ----------------
pub const RELIEF_Z: u32 = 5;
pub const RELIEF_PX: usize = 128;

fn terrarium(path: &str) -> Option<Vec<f32>> {
    let dec = png::Decoder::new(std::fs::File::open(path).ok()?);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return None,
    };
    if w != 256 || h != 256 {
        return None;
    }
    Some((0..w * h).map(|i| buf[i * ch] as f32 * 256.0 + buf[i * ch + 1] as f32 + buf[i * ch + 2] as f32 / 256.0 - 32768.0).collect())
}

// all z5 tiles "<dir>/<x>_<y>.png" -> RLF2: u16 size, raw deflate of size x size bytes (Web Mercator,
// 128 = flat; brighter = sunlit slope, darker = shade)
pub fn cvt_relief(dir: &str, out: &str) -> Result<usize, String> {
    let n = 1usize << RELIEF_Z;
    let size = n * RELIEF_PX;
    let mut img = vec![128u8; size * size];
    let mut ok = 0;
    let (az, alt) = (315f32.to_radians(), 45f32.to_radians());
    for ty in 0..n {
        for tx in 0..n {
            let e = match terrarium(&format!("{}/{}_{}.png", dir, tx, ty)) {
                Some(e) => e,
                None => continue,
            };
            ok += 1;
            let at = |x: i32, y: i32| e[(y.clamp(0, 255) * 256 + x.clamp(0, 255)) as usize].max(0.0);
            for py in 0..RELIEF_PX {
                // latitude of this row (Mercator)
                let gy = (ty * 256 + py * 2) as f64 / (n * 256) as f64;
                let lat = (std::f64::consts::PI * (1.0 - 2.0 * gy)).sinh().atan();
                let cell = (40_075_016.0 * lat.cos() / (n * 256) as f64) as f32 * 2.0;
                for px in 0..RELIEF_PX {
                    let (x, y) = (px as i32 * 2, py as i32 * 2);
                    if e[(y * 256 + x) as usize] <= 0.0 {
                        continue;
                    }
                    let dzdx = (at(x + 2, y) - at(x - 2, y)) / (2.0 * cell);
                    let dzdy = (at(x, y - 2) - at(x, y + 2)) / (2.0 * cell);
                    let slope = (3.0 * dzdx.hypot(dzdy)).atan();
                    let asp = dzdy.atan2(-dzdx);
                    let hs = alt.sin() * slope.cos() + alt.cos() * slope.sin() * (az - std::f32::consts::FRAC_PI_2 - asp).cos();
                    let v = 128.0 + (hs - alt.sin()) * 200.0;
                    img[(ty * RELIEF_PX + py) * size + tx * RELIEF_PX + px] = v.clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    if ok == 0 {
        return Err("no tiles".into());
    }
    let mut o = b"RLF2".to_vec();
    o.extend_from_slice(&(size as u16).to_le_bytes());
    o.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&img, 6));
    write_atomic(out, &o)?;
    Ok(ok)
}

pub fn load_relief(path: &str) -> Option<(usize, Vec<u8>)> {
    let f = std::fs::read(path).ok()?;
    if f.len() < 6 || &f[0..4] != b"RLF2" {
        return None;
    }
    let size = u16::from_le_bytes([f[4], f[5]]) as usize;
    let d = miniz_oxide::inflate::decompress_to_vec(&f[6..]).ok()?;
    if d.len() != size * size {
        return None;
    }
    Some((size, d))
}

// Mercator relief (size x size) -> the map's equirectangular grid (size x size/2), done once at load so the
// shader is a plain texture lookup (no per-pixel trigonometry)
pub fn relief_equirect(size: usize, src: &[u8]) -> (usize, usize, Vec<u8>) {
    let (w, h) = (size, size / 2);
    let mut out = vec![128u8; w * h];
    let max_lat = 85.051_13f64.to_radians();
    for j in 0..h {
        let lat = (90.0 - (j as f64 + 0.5) * 180.0 / h as f64).to_radians();
        if lat.abs() >= max_lat {
            continue;
        }
        let my = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) * 0.5 * size as f64 - 0.5;
        let y0 = (my.floor() as isize).clamp(0, size as isize - 1) as usize;
        let y1 = (y0 + 1).min(size - 1);
        let t = (my - my.floor()).clamp(0.0, 1.0) as f32;
        let (r0, r1) = (&src[y0 * size..(y0 + 1) * size], &src[y1 * size..(y1 + 1) * size]);
        let row = &mut out[j * w..(j + 1) * w];
        for x in 0..w {
            row[x] = (r0[x] as f32 + (r1[x] as f32 - r0[x] as f32) * t + 0.5) as u8;
        }
    }
    (w, h, out)
}

// halve a single-channel image (2x2 average) until both sides fit `max`
pub fn halve_to(mut w: usize, mut h: usize, mut d: Vec<u8>, max: usize) -> (usize, usize, Vec<u8>) {
    while (w > max || h > max) && w >= 2 && h >= 2 {
        let (nw, nh) = (w / 2, h / 2);
        let mut nd = vec![0u8; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let a = d[2 * y * w + 2 * x] as u32 + d[2 * y * w + 2 * x + 1] as u32 + d[(2 * y + 1) * w + 2 * x] as u32 + d[(2 * y + 1) * w + 2 * x + 1] as u32;
                nd[y * nw + x] = (a / 4) as u8;
            }
        }
        d = nd;
        w = nw;
        h = nh;
    }
    (w, h, d)
}

#[cfg(test)]
mod relief_tests {
    #[test]
    fn equirect_keeps_equator_and_blanks_poles() {
        let size = 256;
        let mut src = vec![0u8; size * size];
        for y in 0..size {
            for x in 0..size {
                src[y * size + x] = y as u8;
            }
        }
        let (w, h, d) = super::relief_equirect(size, &src);
        assert_eq!((w, h), (256, 128));
        assert_eq!(d[0], 128);
        assert_eq!(d[(h - 1) * w], 128);
        // the equator is the middle row in both projections
        let mid = d[(h / 2) * w] as i32;
        assert!((mid - 128).abs() <= 2, "{}", mid);
        let (w2, h2, _) = super::halve_to(w, h, d, 100);
        assert_eq!((w2, h2), (64, 32));
    }
}

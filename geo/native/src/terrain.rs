// Terrain of every map cell (the same GW x GH grid as the provinces), baked from real data by
// geo/tools/terrain/build.py: relief from AWS Terrain Tiles, land cover from ESA WorldCover 2021.
// It slows marches, makes attacks harder (and defence easier) and wears out troops in rough country.
use crate::world::{GH, GW};

pub const PLAINS: u8 = 0;
pub const FOREST: u8 = 1;
pub const JUNGLE: u8 = 2;
pub const HILLS: u8 = 3;
pub const MOUNTAINS: u8 = 4;
pub const MARSH: u8 = 5;
pub const DESERT: u8 = 6;
pub const URBAN: u8 = 7;
pub const ARCTIC: u8 = 8;
pub const N: usize = 9;

pub const NAMES: [&str; N] = ["Равнина", "Лес", "Джунгли", "Холмы", "Горы", "Болото", "Пустыня", "Город", "Арктика"];

// what a terrain does to a division standing or moving in it
#[derive(Clone, Copy)]
pub struct Fx {
    // march speed off the roads (a road through it keeps at least ROAD_FLOOR)
    pub spd: f32,
    // losses (strength and organisation) of a division attacking into it, and of the one defending it
    pub atk: f32,
    pub def: f32,
    // men lost per hour by a division outside its own land here (supply, sickness, cold, heat)
    pub attr: f32,
}
pub const FX: [Fx; N] = [
    Fx { spd: 1.0, atk: 1.0, def: 1.0, attr: 0.0 },    // plains
    Fx { spd: 0.8, atk: 1.2, def: 0.85, attr: 0.0 },   // forest
    Fx { spd: 0.6, atk: 1.35, def: 0.8, attr: 3.0 },   // jungle
    Fx { spd: 0.75, atk: 1.3, def: 0.8, attr: 0.0 },   // hills
    Fx { spd: 0.5, atk: 1.6, def: 0.65, attr: 3.0 },   // mountains
    Fx { spd: 0.5, atk: 1.45, def: 0.85, attr: 3.0 },  // marsh
    Fx { spd: 0.9, atk: 1.05, def: 1.0, attr: 2.0 },   // desert
    Fx { spd: 0.85, atk: 1.4, def: 0.7, attr: 0.0 },   // urban
    Fx { spd: 0.6, atk: 1.2, def: 0.9, attr: 4.0 },    // arctic
];
// a road or railway through rough country: marching along it is never slower than this
pub const ROAD_FLOOR: f32 = 0.9;

// terrain.bin: 'TER1' u16 w u16 h, zlib(w*h class bytes); empty (all plains) if missing, resampled if of another size
pub fn parse(b: &[u8]) -> Vec<u8> {
    if b.len() < 8 || &b[0..4] != b"TER1" {
        return vec![];
    }
    let (sw, sh) = (u16::from_le_bytes([b[4], b[5]]) as usize, u16::from_le_bytes([b[6], b[7]]) as usize);
    match miniz_oxide::inflate::decompress_to_vec_zlib(&b[8..]) {
        Ok(d) if d.len() == sw * sh && sw > 0 && sh > 0 => {
            let d: Vec<u8> = d.into_iter().map(|c| if (c as usize) < N { c } else { 0 }).collect();
            // a file built for another grid: the nearest cell
            if (sw, sh) == (GW, GH) { d } else { crate::world::resample(&d, sw, sh, GW, GH) }
        }
        _ => vec![],
    }
}

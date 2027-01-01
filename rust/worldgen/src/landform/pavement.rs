//! The bare rock that shows in the ground (2026-12-27).
//!
//! The ground at the feet of the bear was one smooth sheet: a teddy bear of
//! 0.4 m had nothing to climb between two cliffs. On real worlds the soil is
//! thin, and the rock below it looks out in patches. What it looks like
//! depends on the rock:
//!
//! - **Beds** (sandstone, quartzite, ironstone, gypsum): low steps with flat
//!   tops, where one bed ends and the next one shows.
//! - **Pavement** (limestone): flat blocks with open cracks between them,
//!   which the rain made wide (clints and grykes).
//! - **Tumuli** (basalt): the crust of a lava flow, pushed up in low domes
//!   with a crack along the top.
//! - **Whalebacks** (granite, marble): long smooth humps, steep at one end.
//! - **Blocks** (granite, marble): flat stones between two sets of
//!   upright cracks, some higher than others, as a stair with gaps.
//! - **Plates** (salt, mudstone, ice): ground that dried or froze in
//!   polygons, with their edges pushed up.
//!
//! Between the patches the soil has low hummocks. All of it stays off the
//! water, and near water it only adds rock, so no lake runs out.

use super::tools::{crack, poly};
use crate::detmath::smoothstep;
use crate::geology::{Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::water::Water;
use rayon::prelude::*;

/// How far from water the rock starts to show, and where it does so fully.
const DRY_M: (f32, f32) = (5.0, 14.0);
/// Nearer to water than the second number, the ground gets no hollows.
const HOLLOW_M: (f32, f32) = (16.0, 30.0);
/// Steeper ground than this is a slope of the cliffs, with its own ledges.
const STEEP: (f32, f32) = (0.45, 0.85);

/// The height of the bare rock over the ground that was there, in metres.
fn bare(rock: Rock, geo: &Geology, h: f32, wx: f32, wz: f32, slope: [f32; 2]) -> f32 {
    let seed = geo.seed ^ 0x9A7E;
    let u = |s: i32| hash01(s, rock as i32, seed);
    let j = geo.joints;
    // Along the two directions of the cracks.
    let (a, b) = (wx * j[0][0] + wz * j[0][1], wx * j[1][0] + wz * j[1][1]);
    let bend = fbm(wx / 38.0, wz / 38.0, seed ^ 1, 3, 2.0, 0.5).value;
    match rock {
        Rock::Sandstone | Rock::Quartzite | Rock::Ironstone | Rock::Gypsum | Rock::Limestone => {
            let lime = rock == Rock::Limestone;
            let step = 0.85 + 0.9 * u(1);
            // The beds lean a little against the ground, and they wave.
            let lift = bend * 3.4 + geo.dip.min(0.12) * (wx * geo.dip_dir[0] + wz * geo.dip_dir[1]);
            // The edge of a bed breaks along the cracks: it runs in corners.
            let side = 3.5 + 4.0 * u(2);
            let wild =
                0.6 * (hash01((a / side).floor() as i32, (b / side).floor() as i32, seed) - 0.5);
            let f = (h + lift) / step + wild;
            let k = f.floor();
            let t = f - k;
            let top = (k + smoothstep(0.42, 0.55, t)) * step - wild * step;
            let mut out = top - (h + lift) + bend * 1.9;
            // The open cracks.
            let wide = if lime { 0.75 } else { 0.4 };
            let space = if lime { side } else { side * 1.9 };
            for (v, s) in [(a, 3), (b, 4)] {
                let w = crack(v + bend * 2.0, space, seed ^ s, |r| wide * (0.4 + 1.2 * r)).wall;
                out -= if lime { 0.95 } else { 0.5 } * (1.0 - smoothstep(0.0, 0.8, w));
            }
            out + 0.3
        }
        Rock::Basalt => {
            let size = 15.0 + 13.0 * u(5);
            let p = poly(
                (wx + bend * 9.0) / size,
                (wz + bend * 7.0) / (size * (0.6 + 0.4 * u(6))),
                0.9,
                seed ^ 5,
            );
            let own = hash01(p.id.0, p.id.1, seed ^ 6);
            let e = (p.edge * 2.4).clamp(0.0, 1.0);
            let high = 0.35 + 2.1 * own * own;
            // The top broke open when the lava below pushed it up.
            let split =
                1.0 - smoothstep(0.02, 0.2, (p.from[0] * j[0][0] + p.from[1] * j[0][1]).abs());
            let open = if own > 0.45 {
                0.6 * split * smoothstep(0.25, 0.7, e)
            } else {
                0.0
            };
            high * (e * (2.0 - e)).sqrt() - open - 0.35 * (1.0 - smoothstep(0.0, 0.14, p.edge))
        }
        // Two sets of upright cracks cut the rock into blocks. Some sank, and some
        // stand as a step, so the top is a stair of flat stones with gaps.
        Rock::Granite | Rock::Marble if u(10) > 0.35 => {
            let (long, wide) = (8.0 + 7.0 * u(7), 4.6 + 3.4 * u(8));
            let p = poly(
                (a + bend * 5.0) / long,
                (b + bend * 4.0) / wide,
                0.5,
                seed ^ 7,
            );
            let v = |s: u32| hash01(p.id.0, p.id.1, seed ^ s);
            let stand = (0.62 * v(8) + 0.38 * (0.5 + 1.4 * bend)).clamp(0.0, 0.999);
            let step = (stand * 4.0).floor() * (0.42 + 0.2 * u(11));
            let lean = (p.from[0] * (v(12) - 0.5) + p.from[1] * (v(13) - 0.5)) * 0.7;
            let gap = 0.55 * (1.0 - smoothstep(0.1, 0.9, p.edge * wide));
            step + lean - gap + 0.1
        }
        Rock::Granite | Rock::Marble => {
            let (long, wide) = (30.0 + 22.0 * u(7), 10.0 + 7.0 * u(8));
            let p = poly(
                (a + bend * 14.0) / long,
                (b + bend * 8.0) / wide,
                0.95,
                seed ^ 7,
            );
            let own = hash01(p.id.0, p.id.1, seed ^ 8);
            // The ice or the wind came along the first crack: the far end of
            // the hump is broken off.
            let e = (p.edge * 2.2).clamp(0.0, 1.0);
            let lee = 1.0 - smoothstep(0.16, 0.24, p.from[0]);
            let round = (e * (2.0 - e)).sqrt() * (0.25 + 0.75 * lee);
            // A sheet of the rock came off and left a step.
            let sheet = 0.45 * smoothstep(0.42, 0.5, e + 0.25 * bend);
            (0.3 + 2.3 * own * own) * round + sheet * own - 0.2
        }
        Rock::Salt | Rock::Mudstone | Rock::Ice => {
            // (The samples of the ground are 2 m apart: smaller plates became rows
            // of tents.)
            let size = 13.0 + 13.0 * u(9);
            let p = poly(
                wx / size + bend * 0.6,
                wz / size + bend * 0.5,
                0.75,
                seed ^ 9,
            );
            let own = hash01(p.id.0, p.id.1, seed ^ 10);
            let e = p.edge * size;
            // The edges are pushed up, with a crack in the middle of them.
            let rim = smoothstep(0.8, 3.2, e) * (1.0 - smoothstep(3.6, 8.5, e));
            // A plate leans, and one of them stands over the next.
            let lean = (p.from[0] * (own - 0.5) + p.from[1] * (0.5 - own)) * 1.4;
            0.85 * rim * (0.4 + own) + 0.6 * (own - 0.4) + lean
                - 0.5 * (1.0 - smoothstep(0.4, 2.4, e))
                - 0.3 * slope[0].hypot(slope[1])
        }
    }
}

/// Lets the rock look out of the ground, and gives the soil its hummocks.
/// Gives how much of it is bare rock, for each sample.
pub fn show(map: &mut HeightMap, water: &Water, geo: &Geology) -> Vec<u8> {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x9A7E;
    let wet = super::cliffs::to_water(water, n, m, HOLLOW_M.1 + 2.0);
    let old = map.data.clone();
    let r = (3.0 / m).round().max(1.0) as usize;
    // A young or dry land shows more of its rock.
    let more = 0.10 * (0.5 - geo.wet) + 0.06 * (0.5 - geo.age);
    let mut shows = vec![0u8; n * n];
    let rows = map.data.par_chunks_mut(n).zip(shows.par_chunks_mut(n));
    rows.enumerate().for_each(|(z, (row, shows))| {
        if z < r || z + r >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, out) in row.iter_mut().enumerate().take(n - r).skip(r) {
            let i = z * n + x;
            let dry = smoothstep(DRY_M.0, DRY_M.1, wet[i]);
            if dry <= 0.0 {
                continue;
            }
            let run = 2.0 * r as f32 * m;
            let slope = [
                (old[i + r] - old[i - r]) / run,
                (old[i + r * n] - old[i - r * n]) / run,
            ];
            let on = dry * (1.0 - smoothstep(STEEP.0, STEEP.1, slope[0].hypot(slope[1])));
            if on <= 0.0 {
                continue;
            }
            let wx = (x as f32 - half) * m;
            let rock = geo.rock_at(wx, wz);
            let patch = fbm(wx / 74.0, wz / 74.0, seed ^ 0x51, 3, 2.0, 0.5).value + more;
            let part = smoothstep(-0.12, 0.01, patch);
            let soil = 0.8 * fbm(wx / 11.0, wz / 11.0, seed ^ 0x52, 2, 2.0, 0.5).value;
            let mut add = soil * (1.0 - part);
            if part > 0.0 {
                add += part * bare(rock, geo, old[i], wx, wz, slope);
            }
            let add = (add * on).clamp(-1.6, 2.6);
            shows[x] = (255.0 * part * on) as u8;
            *out =
                old[i] + add.max(0.0) + add.min(0.0) * smoothstep(HOLLOW_M.0, HOLLOW_M.1, wet[i]);
        }
    });
    shows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rock_makes_its_own_ground() {
        let base = crate::recipe::Base::default();
        let zone = crate::recipe::ZoneRecipe::seeded(7, 0, 0, &base);
        let mut geo = zone.highlands.geology.expect("a seeded world has rock");
        geo.contact.1 = 5000.0;
        let mut all: Vec<Vec<f32>> = Vec::new();
        for rock in Rock::ALL {
            geo.rock = rock;
            let mut map = HeightMap::from_fn(256, 1.0, |x, _| x as f32 * 0.05);
            let flat = map.data.clone();
            show(&mut map, &Water::default(), &geo);
            let d: Vec<f32> = map.data.iter().zip(&flat).map(|(a, b)| a - b).collect();
            let most = d.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!((0.5..=2.7).contains(&most), "{rock:?}: {most}");
            // A step to climb, but no wall.
            let step = (0..256 * 255)
                .filter(|i| (d[i + 256] - d[*i]).abs() > 0.3)
                .count();
            assert!(step > 250, "{rock:?}: only {step} places with a step");
            all.push(d);
        }
        for i in 1..all.len() {
            assert!(all[i] != all[i - 1]);
        }
    }
}

//! A sea over a part of a land (2026-12-27).
//!
//! The same land under water is another land: a tower plain is a bay of
//! islands, an ice valley is a fjord, benches of lava are a coast of cliffs.
//! The planet says how much water there is, and the land how much of it can
//! go under. The sea is one still lake at one height. Its far shore is a low
//! rise behind the smoke at the border of the zone.

use super::{sheer, Kind};
use crate::detmath::{exp, smoothstep};
use crate::drainage::Basin;
use crate::geology::Geology;
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use rayon::prelude::*;

/// The share under water counts in this circle, in metres.
const ROOM_M: f32 = 640.0;
/// The sea ends in a rise this near to the border of the zone.
const FAR_M: f32 = 70.0;
/// The ground is flat for about this much over and under the water, in metres.
const BEACH_M: f32 = 2.6;
/// The waves smooth the ground this far over and under the water, in metres.
const WEAR_M: f32 = 2.4;
/// From here down the floor gets deeper more slowly, to about the double.
const DEEP_M: f32 = 26.0;
/// The mean depth is this much at least: water to swim and dive in.
const MEAN_M: f32 = 8.5;

/// The share of the land that is under a sea, 0 on most planets.
pub fn share(kind: Kind, geo: &Geology) -> f32 {
    let (least, most) = match kind {
        // Islands in a bay.
        Kind::Towers | Kind::Domes | Kind::Blades => (0.5, 0.72),
        // Fjords, with the high ground over them.
        Kind::Glacial | Kind::Horns => (0.24, 0.42),
        Kind::Cockpit | Kind::Yardangs | Kind::Chaos | Kind::Fins => (0.4, 0.6),
        Kind::Tables
        | Kind::LavaStairs
        | Kind::Hogbacks
        | Kind::Grabens
        | Kind::Badlands
        | Kind::Ridges
        | Kind::Inverted => (0.3, 0.5),
        // The bay that the ice ends in. It is always there.
        Kind::IceFront => return 0.3 + 0.06 * hash01(2, 0x5EA, geo.seed),
        // Its form is made round its sea (`coasts.rs`).
        Kind::Coast => return 0.45,
        // A fjord, or a valley with a river (`sheer.rs`).
        Kind::Sheer => return 0.45 * sheer::fjord(geo),
        // These have their own water, or a great river that needs its fall.
        _ => return 0.0,
    };
    let chance = (1.3 * (geo.wet - 0.38)).clamp(0.0, 0.62);
    let u = |k: i32| hash01(k, 0x5EA, geo.seed);
    if u(1) < chance {
        least + (most - least) * u(2)
    } else {
        0.0
    }
}

/// Puts a share of the land under one level, and shapes the shore. Gives the
/// level.
/// `at` is the level, for a land that is made round its sea.
pub fn flood(map: &mut HeightMap, share: f32, at: Option<f32>, geo: &Geology) -> f32 {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 * 0.5;
    let step = ((8.0 / m) as usize).max(1);
    let mut all = Vec::new();
    for z in (0..n).step_by(step) {
        for x in (0..n).step_by(step) {
            let (wx, wz) = ((x as f32 - half) * m, (z as f32 - half) * m);
            if wx.hypot(wz) < ROOM_M.min(half * m) {
                all.push(map.data[z * n + x]);
            }
        }
    }
    all.sort_by(f32::total_cmp);
    let cut = ((all.len() as f32 * share) as usize).clamp(1, all.len() - 1);
    let level = at.unwrap_or(all[cut]);
    let under = at.map_or(cut, |v| all.partition_point(|h| *h < v).max(1));
    let mean = all[..under].iter().map(|h| level - h).sum::<f32>() / under as f32;
    // A flat plain gets a deeper floor.
    let more = (MEAN_M / mean.max(0.3)).clamp(1.0, 5.0);
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate() {
            let wx = (x as f32 - half) * m;
            let mut d = *h - level;
            // The beach: gentle land stays longer near the water, and a cliff
            // goes through it.
            d *= 1.0 - 0.72 * exp(-(d / BEACH_M) * (d / BEACH_M));
            if d < 0.0 {
                let swell = fbm(wx / 90.0, wz / 90.0, geo.seed ^ 0x5EAF, 3, 2.0, 0.5).value;
                d *= 1.0 + (more - 1.0) * smoothstep(0.0, 1.6, -d);
                let deep = (-d - DEEP_M).max(0.0);
                d += deep - DEEP_M * deep / (deep + DEEP_M);
                // Banks and holes: a floor at one depth looks like a plate.
                d *= 1.0 + 0.45 * swell;
            }
            let edge = half * m - wx.abs().max(wz.abs());
            if edge < FAR_M {
                d = d
                    .max(1.2 + 0.05 * (FAR_M - edge) - 8.0 * smoothstep(FAR_M - 12.0, FAR_M, edge));
            }
            *h = level + d;
        }
    });
    wear_shore(map, level);
    level
}

/// Waves wear the shore: the teeth of the ground near the water go.
fn wear_shore(map: &mut HeightMap, level: f32) {
    let n = map.size;
    let r = (3.0 / map.spacing).round().max(1.0) as usize;
    let near = |h: f32| (h - level).abs() < WEAR_M * 2.2;
    for _ in 0..2 {
        let old = map.data.clone();
        map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            for (x, h) in row.iter_mut().enumerate() {
                if !near(*h) || x < r || z < r || x + r >= n || z + r >= n {
                    continue;
                }
                let (mut sum, mut k) = (0.0, 0.0);
                for j in z - r..=z + r {
                    for v in &old[j * n + x - r..=j * n + x + r] {
                        // A cliff over the shore does not run down into it.
                        sum += v.clamp(level - 2.0 * WEAR_M, level + 2.0 * WEAR_M);
                        k += 1.0;
                    }
                }
                let d = (*h - level) / WEAR_M;
                *h += (sum / k - *h) * exp(-d * d);
            }
        });
    }
}

/// How full each hollow under the level of the sea is, by its floor cell.
pub fn stands(level: f32, basins: &[Basin]) -> Vec<(u32, f32)> {
    basins
        .iter()
        .filter(|b| b.deep && b.floor < level - 0.4 && b.spill > level)
        .map(|b| (b.floor_cell, (level - b.floor) / (b.spill - b.floor)))
        .collect()
}

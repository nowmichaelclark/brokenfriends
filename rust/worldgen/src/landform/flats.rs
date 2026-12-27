//! The flat ground of a land (2026-12-27).
//!
//! A plain was a plate: the water ran over it in straight lines along the
//! grid. Real plains keep the beds of old streams, and long low swells. The
//! new water finds those beds, so a river on a plain bends.

use crate::detmath::smoothstep;
use crate::geology::Geology;
use crate::heightmap::HeightMap;
use crate::noise::fbm;
use rayon::prelude::*;

/// The slope is measured over this many metres to each side.
const REACH_M: f32 = 6.0;
/// Ground up to the first slope is a flat, from the second on it is not.
const FLAT: (f32, f32) = (0.045, 0.15);
/// The depth of the old beds, and the height of the swells, in metres.
const BED_M: f32 = 2.4;
const SWELL_M: f32 = 3.2;
/// The size of one bend of a bed, in metres.
const BEND_M: f32 = 150.0;

/// Gives the flat ground of a land its swells and its old stream beds.
pub fn roll(map: &mut HeightMap, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let r = (REACH_M / m).round().max(1.0) as usize;
    let old = map.data.clone();
    let seed = geo.seed;
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        if z < r || z + r >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate().take(n - r).skip(r) {
            let run = 2.0 * r as f32 * m;
            let i = z * n + x;
            let across = (old[i + r] - old[i - r]) / run;
            let along = (old[i + r * n] - old[i - r * n]) / run;
            let flat = 1.0 - smoothstep(FLAT.0, FLAT.1, across.hypot(along));
            if flat <= 0.0 {
                continue;
            }
            let wx = (x as f32 - half) * m;
            let turn = |s: u32| fbm(wx / 70.0, wz / 70.0, seed ^ s, 2, 2.0, 0.5).value * 26.0;
            let (u, v) = (wx + turn(0x0F1A), wz + turn(0x0F1B));
            // A bed lies where the noise goes through 0: such lines bend and
            // do not end.
            let line = fbm(u / BEND_M, v / BEND_M, seed ^ 0x0F1C, 2, 2.0, 0.4)
                .value
                .abs();
            let bed = smoothstep(0.02, 0.2, line) - 1.0;
            let swell = fbm(wx / 230.0, wz / 230.0, seed ^ 0x0F1D, 3, 2.0, 0.45).value;
            *h += flat * (BED_M * bed + SWELL_M * swell);
        }
    });
}

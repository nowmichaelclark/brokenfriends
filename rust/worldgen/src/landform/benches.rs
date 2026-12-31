//! Benches: steps of level ground on the sides of a valley (2026-12-31).
//!
//! A slope that is equally steep all the way up is dull to walk on, and layered
//! rock does not make one. A weak bed goes back fast, and the hard bed under it
//! stays as a shelf that is wide enough to walk on for a long way. The hard beds
//! end in cliffs. So here a slope turns into cliffs with level ground between
//! them. The shelves run along the side of the valley at one height, get narrow
//! and wide, and end; a gully cuts through them, and a river falls over them.
//!
//! Rock with no beds opens in sheets, far from each other, so it has a few
//! steps only, and not on each side.

use super::valleys::Rivers;
use crate::detmath::smoothstep;
use crate::geology::{Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::strata::Strata;
use rayon::prelude::*;

/// A step is at least and at most this high, in metres.
const STEP_M: (f32, f32) = (13.0, 46.0);
/// The slope is measured over this far to each side, in metres.
const REACH_M: f32 = 12.0;
/// From this slope on the ground gets benches (rise by run), and fully so.
const FROM: (f32, f32) = (0.3, 0.6);

/// How clear the benches of a rock are.
fn clear(rock: Rock) -> f32 {
    match rock {
        Rock::Sandstone => 1.0,
        Rock::Limestone | Rock::Basalt => 0.95,
        Rock::Quartzite | Rock::Ironstone => 0.9,
        Rock::Gypsum => 0.75,
        Rock::Mudstone | Rock::Salt => 0.5,
        Rock::Marble | Rock::Granite | Rock::Ice => 0.6,
    }
}

/// One step: a slope to walk on, and a cliff over it.
#[derive(Clone, Copy)]
struct Bench {
    low: f32,
    high: f32,
    /// The part of the step (by the distance) that is the level ground.
    wide: f32,
    /// The part of its height that the level ground takes.
    rise: f32,
}

/// The steps from low to high, with an end at each end of a layer.
fn steps(strata: Option<&Strata>, geo: &Geology, (low, high): (f32, f32)) -> Vec<Bench> {
    let u = |i: usize, s: i32| hash01(i as i32, 0xBE1C + s, geo.seed);
    let mut ends: Vec<f32> = match strata {
        Some(s) => s.ends().to_vec(),
        None => (0..120)
            .scan(low, |h, i| {
                *h += 24.0 + 40.0 * u(i, 0);
                Some(*h)
            })
            .collect(),
    };
    ends.retain(|h| *h > low + STEP_M.0 && *h < high);
    ends.push(high + 60.0);
    let mut at = vec![low - 1.0];
    for (i, end) in ends.into_iter().enumerate() {
        let last = at[at.len() - 1];
        // A thin layer goes with the next one, and a thick one has weak beds.
        if end - last < STEP_M.0 {
            continue;
        }
        let parts = ((end - last) / (STEP_M.0 + (STEP_M.1 - STEP_M.0) * u(i, 1))).ceil();
        for k in 1..=parts as usize {
            let off = if k as f32 == parts {
                0.0
            } else {
                u(i * 32 + k, 2) - 0.5
            };
            at.push(last + (end - last) * (k as f32 + 0.5 * off) / parts);
        }
    }
    at.windows(2)
        .enumerate()
        .map(|(i, w)| Bench {
            low: w[0],
            high: w[1],
            wide: 0.58 + 0.24 * u(i, 3),
            rise: 0.1 + 0.16 * u(i, 4),
        })
        .collect()
}

/// Turns the slopes of a land into cliffs with level ground between them.
///
/// A river keeps the bed that it cut, with its own steps (`fall_site.rs`).
pub fn cut(
    map: &mut HeightMap,
    strata: Option<&Strata>,
    geo: &Geology,
    rivers: Option<&Rivers>,
    part: f32,
) {
    if part <= 0.0 {
        return;
    }
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let lean = strata.map_or([0.0; 2], |s| s.lean());
    let seed = geo.seed ^ 0xBE1C;
    let all = steps(strata, geo, map.min_max());
    let part = part * clear(geo.rock);
    let bedded = strata.is_some();
    let old = map.data.clone();
    let r = (REACH_M / m).round().max(1.0) as usize;
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        let wz = (z as f32 - half) * m;
        let (za, zb) = (z.saturating_sub(r), (z + r).min(n - 1));
        for (x, h) in row.iter_mut().enumerate() {
            let (xa, xb) = (x.saturating_sub(r), (x + r).min(n - 1));
            let gx = (old[z * n + xb] - old[z * n + xa]) / ((xb - xa) as f32 * m);
            let gz = (old[zb * n + x] - old[za * n + x]) / ((zb - za) as f32 * m);
            let on = smoothstep(FROM.0, FROM.1, gx.hypot(gz));
            if on <= 0.0 {
                continue;
            }
            let wx = (x as f32 - half) * m;
            // A bench ends, and starts again. Without beds many never start.
            let long = fbm(wx / 130.0, wz / 130.0, seed, 2, 2.0, 0.5).value;
            let here = if bedded {
                0.35 + 0.65 * smoothstep(-0.3, 0.1, long)
            } else {
                smoothstep(-0.05, 0.25, long)
            };
            let bed = rivers.map_or(0.0, |r| r.near(wx, wz));
            let w = part * on * here * (1.0 - bed);
            let wave = 2.6 * fbm(wx / 46.0, wz / 46.0, seed ^ 1, 2, 2.0, 0.5).value;
            let v = *h - lean[0] * wx - lean[1] * wz + wave;
            let i = all.partition_point(|b| b.high <= v).min(all.len() - 1);
            let b = all[i];
            let t = ((v - b.low) / (b.high - b.low)).clamp(0.0, 1.0);
            let to = if t < b.wide {
                b.rise * t / b.wide
            } else {
                b.rise + (1.0 - b.rise) * (t - b.wide) / (1.0 - b.wide)
            };
            *h += w * (to - t) * (b.high - b.low);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slope_gets_level_ground_and_cliffs() {
        let base = crate::recipe::Base::default();
        let r = crate::recipe::ZoneRecipe::seeded(7, 0, 0, &base);
        let mut geo = r.highlands.geology.expect("a seeded world has rock");
        geo.rock = Rock::Sandstone;
        let mut map = HeightMap::new(256, 1.0);
        for (i, h) in map.data.iter_mut().enumerate() {
            *h = (i % 256) as f32 * 0.9;
        }
        cut(&mut map, None, &geo, None, 1.0);
        let slope = |i: usize| map.data[i + 1] - map.data[i];
        let row = 128 * 256;
        let flat = (row..row + 255).filter(|i| slope(*i) < 0.45).count();
        let wall = (row..row + 255).filter(|i| slope(*i) > 1.6).count();
        assert!(flat > 40, "{flat} m of level ground");
        assert!(wall > 15, "{wall} m of cliff");
        // No step goes down again.
        assert!((row..row + 255).all(|i| slope(i) > -0.4));
    }
}

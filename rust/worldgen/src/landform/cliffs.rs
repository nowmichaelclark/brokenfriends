//! Ledges on the cliffs and gullies on the slopes (2026-12-27).
//!
//! The bands of a cliff were only paint on a smooth wall. In real rock a hard
//! layer keeps a ledge on its top, because the soft layer over it went back.
//! So here the wall over some layers steps back, and the ledge has the same
//! height as the band. A long smooth slope gets runnels and low steps of rock.

use crate::detmath::{exp, smoothstep};
use crate::erosion_filter::{erosion_filter, ErosionParams};
use crate::geology::Geology;
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::strata::Strata;
use rayon::prelude::*;

/// The widest ledge, in metres.
const WIDE_M: f32 = 6.5;
/// A wall gets a ledge from this slope on (rise by run).
const STEEP: f32 = 1.5;
/// The wall goes on for this much over a ledge at least, in metres.
const OVER_M: f32 = 2.2;
/// A ledge rises this much toward the wall for each metre.
const RISE: f32 = 0.16;
/// Two ledges are this far from each other in height at least, in metres.
const APART_M: f32 = 6.5;

/// The heights of the ledges, from low to high, each with its number.
fn shelves(strata: Option<&Strata>, geo: &Geology, (low, high): (f32, f32)) -> Vec<(f32, i32)> {
    let u = |i: i32, s: i32| hash01(i, 0x1ED6 + s, geo.seed);
    let mut all: Vec<f32> = match strata {
        Some(s) => s.ends().to_vec(),
        // Rock with no layers opens in sheets, far from each other.
        None => (0..200)
            .scan(low, |h, i| {
                *h += 16.0 + 34.0 * u(i, 0);
                Some(*h)
            })
            .collect(),
    };
    all.retain(|h| *h > low && *h < high);
    // A thick layer has weak beds in it.
    let mut out: Vec<(f32, i32)> = Vec::new();
    let mut last = low;
    all.push(high);
    for (i, h) in all.into_iter().enumerate() {
        let i = i as i32;
        let parts = ((h - last) / (15.0 + 14.0 * u(i, 1))).floor().max(1.0);
        for k in 1..=parts as i32 {
            let at = last + (h - last) * (k as f32 - 0.3 * u(i * 16 + k, 2)) / parts;
            if out.last().is_none_or(|o| at - o.0 > APART_M) {
                out.push((at, i * 16 + k));
            }
        }
        last = h;
    }
    out
}

/// Cuts the ledges in the walls of a land.
pub fn ledges(map: &mut HeightMap, strata: Option<&Strata>, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let lean = strata.map_or([0.0; 2], |s| s.lean());
    let seed = geo.seed;
    let all = shelves(strata, geo, map.min_max());
    let r = (WIDE_M / m).ceil() as isize;
    let world = |i: usize| (i as f32 - half) * m;
    // From the lowest ledge up: the wall over a ledge goes back, and the next
    // ledge starts from there.
    for (base, number) in all {
        // How wide it is along the wall: it ends, and starts again.
        let own = 0.55 + 0.75 * hash01(number, 0x1ED0, seed);
        let wide = |x: f32, z: f32| {
            let long = fbm(x / 75.0, z / 75.0, seed ^ number as u32, 2, 2.0, 0.5).value;
            let short = fbm(x / 13.0, z / 13.0, seed ^ 0x1ED7, 2, 2.0, 0.5).value;
            (WIDE_M * (own * (0.45 + 1.5 * long) + 0.35 * short)).min(WIDE_M)
        };
        let old = &map.data;
        // The ground under the ledge that has a wall right beside it.
        let feet: Vec<(usize, f32)> = (1..n - 1)
            .into_par_iter()
            .flat_map_iter(|z| {
                let wz = world(z);
                (1..n - 1).filter_map(move |x| {
                    let i = z * n + x;
                    let wx = world(x);
                    let top = base + lean[0] * wx + lean[1] * wz;
                    let h = old[i];
                    if h > top || h < top - 14.0 {
                        return None;
                    }
                    let up = old[i - 1].max(old[i + 1]).max(old[i - n]).max(old[i + n]);
                    (up > top && up - h > STEEP * m).then_some((i, top))
                })
            })
            .map(|(i, top)| (i, top))
            .collect();
        if feet.is_empty() {
            continue;
        }
        // The lowest that each sample near them may be, by the distance.
        let mut to: std::collections::BTreeMap<usize, f32> = std::collections::BTreeMap::new();
        for &(i, top) in &feet {
            let (x, z) = ((i % n) as isize, (i / n) as isize);
            let w = wide(world(i % n), world(i / n));
            if w < 1.2 {
                continue;
            }
            for dz in -r..=r {
                for dx in -r..=r {
                    let d = ((dx * dx + dz * dz) as f32).sqrt() * m;
                    let (xx, zz) = (x + dx, z + dz);
                    if d > w || xx < 1 || zz < 1 || xx + 1 >= n as isize || zz + 1 >= n as isize {
                        continue;
                    }
                    let j = zz as usize * n + xx as usize;
                    let h = top + RISE * d;
                    if map.data[j] > h + 0.05 {
                        let e = to.entry(j).or_insert(f32::MAX);
                        *e = e.min(h);
                    }
                }
            }
        }
        // Only where the wall goes on over it: a low lip stays.
        let keep: Vec<(usize, f32)> = to
            .iter()
            .filter(|&(&j, &h)| {
                let (x, z) = (j % n, j / n);
                let k = 4usize;
                let far = |a: usize, b: usize| map.data[b.min(n - 1) * n + a.min(n - 1)];
                let most = far(x + k, z)
                    .max(far(x.saturating_sub(k), z))
                    .max(far(x, z + k))
                    .max(far(x, z.saturating_sub(k)));
                most > h + OVER_M
            })
            .map(|(&j, &h)| (j, h))
            .collect();
        for (j, h) in keep {
            map.data[j] = map.data[j].min(h);
        }
    }
}

/// Gives the long slopes runnels that go down with them, and low steps of rock
/// on gentle ground.
pub fn runnels(map: &mut HeightMap, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x2E11;
    let old = map.data.clone();
    let r = (5.0 / m).round().max(1.0) as usize;
    let params = ErosionParams {
        strength: 0.15,
        ..ErosionParams::default()
    };
    const LONG_M: f32 = 150.0;
    const STEP_M: f32 = 1.3;
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        if z < r || z + r >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate().take(n - r).skip(r) {
            let i = z * n + x;
            let run = 2.0 * r as f32 * m;
            let s = (
                (old[i + r] - old[i - r]) / run,
                (old[i + r * n] - old[i - r * n]) / run,
            );
            let slope = s.0.hypot(s.1);
            // Not on a flat, and not on a wall.
            let on = smoothstep(0.16, 0.4, slope) * (1.0 - smoothstep(1.3, 2.0, slope));
            let wx = (x as f32 - half) * m;
            if on > 0.0 {
                let e = erosion_filter((wx / LONG_M, wz / LONG_M), s, 0.0, &params, seed);
                *h += (e.height * LONG_M * on).clamp(-4.0, 3.0);
            }
            // Outcrops: the ground goes up in low steps where rock shows.
            let gentle = smoothstep(0.05, 0.12, slope) * (1.0 - smoothstep(0.45, 0.8, slope));
            if gentle > 0.0 {
                let bare = fbm(wx / 62.0, wz / 62.0, seed ^ 5, 3, 2.0, 0.5).value;
                let part = gentle * smoothstep(0.04, 0.16, bare);
                if part > 0.0 {
                    let wave = 0.8 * fbm(wx / 21.0, wz / 21.0, seed ^ 6, 2, 2.0, 0.5).value;
                    let v = *h / STEP_M + wave;
                    let t = v - v.floor();
                    let stair = smoothstep(0.62, 1.0, t);
                    *h += (stair - t) * STEP_M * part * (1.0 - 0.6 * exp(-slope * 9.0));
                }
            }
        }
    });
}

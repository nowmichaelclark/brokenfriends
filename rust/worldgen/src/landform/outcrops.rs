//! Outcrops: rock that stands out of open ground (2026-12-28).
//!
//! The big shapes of a land differ, but between them the ground round a bear of
//! 0.4 m was a smooth sheet. Where the soil wore off, real rock stands up in
//! groups 2 to 9 m high, cut apart along its own cracks. A bear walks in the
//! gaps, climbs from step to step and looks out from the top:
//!
//! - **Blocks** (limestone, gypsum): flat tops at the heights of the beds, with
//!   square corridors between them, as in a city of rock.
//! - **Shells** (sandstone, quartzite, ironstone): round domes with thin ledges.
//! - **Tors** (granite, marble): piles of round boulders.
//! - **Columns** (basalt): stairs of thick columns.
//! - **Cones** (mudstone): a crowd of earth pillars.
//! - **Teeth** (salt): sharp crusts, waist high to a man.
//! - **Seracs** (ice): slabs that lean, with deep gaps.
//!
//! They only add rock to dry and gentle ground, so all water keeps its bed.

use super::tools::poly;
use crate::detmath::smoothstep;
use crate::geology::{Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::water::Water;
use rayon::prelude::*;

/// How far from water they start, and where they have their full height.
const DRY_M: (f32, f32) = (6.0, 14.0);
/// The slope of the ground (over 12 m) where they get lower, and end.
const STEEP: (f32, f32) = (0.32, 0.6);
/// The height of a group, in metres.
const HIGH_M: (f32, f32) = (2.4, 8.5);
/// A sample stands at most this much over both of its neighbours, in metres.
const BLADE_M: f32 = 1.6;
/// The same for all other dry ground, in metres.
const FIN_M: f32 = 2.8;
/// The value of the slow noise where a group starts, and where it is full.
const GROUP: (f32, f32) = (0.07, 0.15);

/// Half of a round top: 0 at the edge, 1 from `wide` metres in.
fn round(edge_m: f32, wide: f32) -> f32 {
    let t = (edge_m / wide).clamp(0.0, 1.0);
    (t * (2.0 - t)).sqrt()
}

/// Flat treads with a steep riser: the height that the beds give to `h`.
fn beds(h: f32, step: f32) -> f32 {
    let k = (h / step).floor();
    (k + smoothstep(0.35, 0.75, h / step - k)) * step
}

/// The height of the rock over the ground, in metres. `high`: the height of
/// the tallest ones here.
fn form(rock: Rock, geo: &Geology, wx: f32, wz: f32, high: f32) -> f32 {
    let seed = geo.seed ^ 0x0C20;
    let u = |s: i32| hash01(s, rock as i32, seed);
    let j = geo.joints;
    let bend = fbm(wx / 31.0, wz / 31.0, seed ^ 1, 2, 2.0, 0.5).value * 7.0;
    // Along the two directions of the cracks.
    let a = wx * j[0][0] + wz * j[0][1] + bend;
    let b = wx * j[1][0] + wz * j[1][1] - bend;
    let cells = |long: f32, wide: f32, wild: f32, s: u32| {
        let p = poly(a / long, b / wide, wild, seed ^ s);
        let own = hash01(p.id.0, p.id.1, seed ^ s ^ 0x77);
        (p, own, p.edge * long.min(wide))
    };
    match rock {
        Rock::Limestone | Rock::Gypsum => {
            let (long, wide) = (9.0 + 6.0 * u(1), 7.0 + 4.0 * u(2));
            let (_, own, edge) = cells(long, wide, 0.55, 2);
            let gap = 0.4 + 0.5 * hash01((own * 997.0) as i32, 5, seed);
            let step = 0.8 + 0.6 * u(3);
            let top = beds(high * (0.25 + 0.75 * own), step);
            // One more bed keeps its middle.
            let more = if own > 0.4 {
                step * smoothstep(gap + 2.0, gap + 2.7, edge)
            } else {
                0.0
            };
            (top + more) * smoothstep(gap, gap + 1.1, edge)
        }
        Rock::Sandstone | Rock::Quartzite | Rock::Ironstone => {
            let (long, wide) = (16.0 + 9.0 * u(1), 10.0 + 6.0 * u(2));
            let (_, own, edge) = cells(long, wide, 0.8, 3);
            let h = high * (0.3 + 0.7 * own) * round(edge - 0.3, 0.42 * wide);
            // Thin ledges on the round flank.
            0.35 * h + 0.65 * beds(h, 0.7 + 0.5 * u(3))
        }
        Rock::Granite | Rock::Marble => {
            let (_, own, edge) = cells(9.0 + 4.0 * u(1), 8.0, 0.9, 4);
            let (_, own2, edge2) = cells(4.6, 4.2, 0.8, 5);
            let base = high * 0.62 * own * round(edge - 0.2, 3.2);
            base + (0.8 + 0.25 * high) * own2 * round(edge2, 1.7) * smoothstep(0.2, 1.2, edge)
        }
        Rock::Basalt => {
            let (_, own, edge) = cells(5.4, 5.0, 0.4, 6);
            let slow = fbm(wx / 17.0, wz / 17.0, seed ^ 7, 2, 2.0, 0.5).value;
            let mid = high * (0.42 + 1.1 * slow).clamp(0.06, 1.0);
            // The cooling broke each column at a joint: treads of 0.9 m.
            let top = ((mid + 2.2 * (own - 0.5)) / 0.9).round() * 0.9;
            top.max(0.0) - 0.25 * (1.0 - smoothstep(0.0, 0.6, edge))
        }
        Rock::Mudstone => {
            let (_, own, edge) = cells(7.5, 6.5 + 2.0 * u(2), 0.85, 8);
            let t = (edge / 3.0).clamp(0.0, 1.0);
            high * (0.25 + 0.75 * own) * t * (0.55 + 0.45 * t)
        }
        Rock::Salt => {
            let (_, own, edge) = cells(5.5, 5.0, 0.9, 9);
            let t = (edge / 2.0).clamp(0.0, 1.0);
            (0.6 + 0.3 * high * own) * t * t
        }
        Rock::Ice => {
            let (p, own, edge) = cells(12.0 + 5.0 * u(1), 7.5, 0.7, 10);
            let lean = p.from[1] * 2.6 * if own > 0.5 { 1.0 } else { -1.0 };
            (high * (0.3 + 0.6 * own) + lean).max(0.3) * smoothstep(0.4, 1.9, edge)
        }
    }
}

/// Puts the outcrops on the open ground.
pub fn stand(map: &mut HeightMap, water: &Water, geo: &Geology, bare: &mut [u8]) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x0C21;
    let wet = super::cliffs::to_water(water, n, m, DRY_M.1 + 2.0);
    let old = map.data.clone();
    let r = (6.0 / m).round().max(1.0) as usize;
    // Rain and time make soil.
    let more = 0.07 * (0.5 - geo.wet) + 0.05 * (0.5 - geo.age);
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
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
            let wx = (x as f32 - half) * m;
            let slow = fbm(wx / 105.0, wz / 105.0, seed, 3, 2.0, 0.5).value + more;
            let group = smoothstep(GROUP.0, GROUP.1, slow);
            if group <= 0.0 {
                continue;
            }
            let run = 2.0 * r as f32 * m;
            let slope =
                ((old[i + r] - old[i - r]) / run).hypot((old[i + r * n] - old[i - r * n]) / run);
            let on = group * dry * (1.0 - smoothstep(STEEP.0, STEEP.1, slope));
            if on <= 0.0 {
                continue;
            }
            let tall = fbm(wx / 330.0, wz / 330.0, seed ^ 2, 2, 2.0, 0.5).value;
            let high = HIGH_M.0 + (HIGH_M.1 - HIGH_M.0) * smoothstep(-0.25, 0.35, tall);
            *out = old[i] + (on * form(geo.rock_at(wx, wz), geo, wx, wz, high)).max(0.0);
        }
    });
    // A wall as thin as one sample is a blade that no bear can stand on.
    for _ in 0..3 {
        let now = map.data.clone();
        map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            if z < r || z + r >= n {
                return;
            }
            for (x, out) in row.iter_mut().enumerate().take(n - r).skip(r) {
                let i = z * n + x;
                let new = now[i] - old[i] > BLADE_M;
                if new || wet[i] > DRY_M.0 {
                    let over = if new { BLADE_M } else { FIN_M };
                    let most = [1, n, n + 1, n - 1]
                        .map(|d| now[i - d].max(now[i + d]) + over)
                        .into_iter()
                        .fold(f32::MAX, f32::min);
                    *out = now[i].min(most.max(if new { old[i] } else { f32::MIN }));
                }
            }
        });
    }
    // It is rock on all sides, the top too.
    for ((b, new), old) in bare.iter_mut().zip(&map.data).zip(&old) {
        let part = smoothstep(0.15, 0.7, new - old);
        *b = (*b).max((255.0 * part) as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rock_has_outcrops_to_climb_and_gaps_to_walk() {
        let base = crate::recipe::Base::default();
        let zone = crate::recipe::ZoneRecipe::seeded(7, 0, 0, &base);
        let mut geo = zone.highlands.geology.expect("a seeded world has rock");
        geo.contact.1 = 5000.0;
        for rock in Rock::ALL {
            geo.rock = rock;
            let mut map = HeightMap::from_fn(768, 1.0, |_, _| 0.0);
            stand(&mut map, &Water::default(), &geo, &mut []);
            let part = |from: f32| {
                let n = map.data.iter().filter(|h| **h > from).count();
                n as f32 / map.data.len() as f32
            };
            // It is a find, and not the whole ground.
            assert!(
                (0.03..=0.4).contains(&part(0.5)),
                "{rock:?}: {} of the ground",
                part(0.5)
            );
            let most = map.data.iter().fold(0.0f32, |a, b| a.max(*b));
            assert!((1.0..=11.0).contains(&most), "{rock:?}: {most} m");
            assert!(map.data.iter().all(|h| *h >= 0.0), "{rock:?} digs");
        }
    }
}

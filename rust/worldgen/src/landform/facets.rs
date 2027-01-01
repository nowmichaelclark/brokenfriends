//! Facets: the flat faces of a mountain of hard rock (2027-01-01).
//!
//! Rain alone makes round ribs and round gullies, and a mountain of them looks
//! like soft wax. Hard rock breaks along its cracks instead. Each face of a real
//! peak is a set of large flat slabs. Where two slabs meet there is a hard edge
//! or a step, and the steps are the way up. So here the land is cut into slabs
//! that are long in the direction of the cracks. Each one is flat, and it lies
//! as the ground under it lies. Large slabs come first, and small ones on them.

use super::valleys::Rivers;
use crate::detmath::smoothstep;
use crate::geology::{Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::hash01;
use rayon::prelude::*;

/// The slope of the ground where the slabs start, and where they are whole.
const FROM: (f32, f32) = (0.42, 0.7);
/// The slope is measured over this far to each side, in metres.
const REACH_M: f32 = 9.0;

/// How clear the slabs of a rock are. Beds make steps of their own.
fn clear(rock: Rock) -> f32 {
    match rock {
        Rock::Granite | Rock::Quartzite => 1.0,
        Rock::Marble | Rock::Ice => 0.85,
        Rock::Basalt | Rock::Ironstone => 0.4,
        _ => 0.0,
    }
}

/// One slab: its middle, the height there and how it leans.
#[derive(Clone, Copy, Default)]
struct Slab {
    at: [f32; 2],
    h: f32,
    g: [f32; 2],
}

/// Cuts the slopes into slabs that are `long` by `wide` metres.
fn slabs(
    map: &mut HeightMap,
    geo: &Geology,
    rivers: Option<&Rivers>,
    part: f32,
    (long, wide): (f32, f32),
    key: u32,
) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let old = map.data.clone();
    let at = |x: f32, z: f32| {
        let most = (n - 2) as f32;
        let (fx, fz) = (
            (x / m + half).clamp(0.0, most),
            (z / m + half).clamp(0.0, most),
        );
        let (ix, iz) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - ix as f32, fz - iz as f32);
        let i = iz * n + ix;
        let top = old[i] + (old[i + 1] - old[i]) * tx;
        let low = old[i + n] + (old[i + n + 1] - old[i + n]) * tx;
        top + (low - top) * tz
    };
    // The two directions of the cracks do not have to be square to each other.
    let j = geo.joints[0];
    let (ca, cb) = (j, [-j[1], j[0]]);
    let seed = geo.seed ^ key;
    let reach = half * m * 1.45;
    let (na, nb) = (
        (2.0 * reach / long).ceil() as i32 + 2,
        (2.0 * reach / wide).ceil() as i32 + 2,
    );
    let (ga, gb) = (0.36 * long, 0.36 * wide);
    let all: Vec<Slab> = (0..na * nb)
        .into_par_iter()
        .map(|i| {
            let (ia, ib) = (i % na, i / na);
            let u = |s: i32| hash01(i, s, seed);
            let a = (ia as f32 + 0.15 + 0.7 * u(0)) * long - reach;
            let b = (ib as f32 + 0.15 + 0.7 * u(1)) * wide - reach;
            let q = |a: f32, b: f32| at(ca[0] * a + cb[0] * b, ca[1] * a + cb[1] * b);
            let (a0, a1) = (q(a - ga, b), q(a + ga, b));
            let (b0, b1) = (q(a, b - gb), q(a, b + gb));
            Slab {
                at: [a, b],
                h: 0.2 * (q(a, b) + a0 + a1 + b0 + b1) + 0.09 * wide * (u(2) - 0.5),
                g: [(a1 - a0) / (2.0 * ga), (b1 - b0) / (2.0 * gb)],
            }
        })
        .collect();
    let r = (REACH_M / m).round().max(1.0) as usize;
    // A slab moves the ground at most this far.
    let most = 0.3 * wide;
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
            let on = on * part * (1.0 - rivers.map_or(0.0, |r| r.near(wx, wz)));
            let (a, b) = (wx * ca[0] + wz * ca[1], wx * cb[0] + wz * cb[1]);
            let (ia, ib) = (
                ((a + reach) / long).floor() as i32,
                ((b + reach) / wide).floor() as i32,
            );
            let mut best = (f32::INFINITY, 0.0);
            for kb in ib - 1..=ib + 1 {
                for ka in ia - 1..=ia + 1 {
                    if ka < 0 || kb < 0 || ka >= na || kb >= nb {
                        continue;
                    }
                    let s = &all[(kb * na + ka) as usize];
                    let (da, db) = (a - s.at[0], b - s.at[1]);
                    let d = (da / long).powi(2) + (db / wide).powi(2);
                    if d < best.0 {
                        best = (d, s.h + s.g[0] * da + s.g[1] * db);
                    }
                }
            }
            if best.0.is_finite() {
                *h += on * (best.1 - *h).clamp(-most, most);
            }
        }
    });
}

/// Breaks the slopes of hard rock into flat slabs with hard edges.
pub fn cut(map: &mut HeightMap, geo: &Geology, rivers: Option<&Rivers>) {
    let part = clear(geo.rock);
    if part <= 0.0 {
        return;
    }
    let u = |s: i32| hash01(s, 0xFACE, geo.seed);
    let wide = 17.0 + 15.0 * u(1);
    let long = wide * (1.5 + 0.9 * u(2));
    slabs(map, geo, rivers, part, (long, wide), 0xFACE1);
    slabs(map, geo, rivers, 0.9 * part, (9.0, 5.0), 0xFACE2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_slope_gets_flat_faces_and_edges() {
        let base = crate::recipe::Base::default();
        let r = crate::recipe::ZoneRecipe::seeded(7, 0, 0, &base);
        let mut geo = r.highlands.geology.expect("a seeded world has rock");
        geo.rock = Rock::Granite;
        let mut map = HeightMap::new(256, 1.0);
        for (i, h) in map.data.iter_mut().enumerate() {
            let (x, z) = ((i % 256) as f32 - 128.0, (i / 256) as f32 - 128.0);
            *h = 130.0 - (x * x + z * z).sqrt();
        }
        let old = map.clone();
        cut(&mut map, &geo, None);
        // How much the ground bends at a place.
        let bend = |m: &HeightMap, i: usize| (m.data[i - 1] + m.data[i + 1] - 2.0 * m.data[i]).abs();
        let inner: Vec<usize> = (40..216)
            .flat_map(|z| (40..100).map(move |x| z * 256 + x))
            .collect();
        let hard = inner.iter().filter(|i| bend(&map, **i) > 0.4).count();
        assert!(hard * 30 > inner.len(), "{hard} of {}", inner.len());
        // The mountain keeps its shape.
        let far = inner
            .iter()
            .map(|i| (map.data[*i] - old.data[*i]).abs())
            .fold(0.0, f32::max);
        assert!(far < 13.0, "{far}");
    }
}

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

/// Which slab is where: a net of their middles, along and across the cracks.
struct Net {
    along: [f32; 2],
    across: [f32; 2],
    long: f32,
    wide: f32,
    reach: f32,
    n: (i32, i32),
    at: Vec<[f32; 2]>,
}

impl Net {
    fn new(geo: &Geology, half_m: f32, (long, wide): (f32, f32), seed: u32) -> Self {
        // The two directions of the cracks do not have to be square to each other.
        let along = geo.joints[0];
        let reach = half_m * 1.45;
        let n = (
            (2.0 * reach / long).ceil() as i32 + 2,
            (2.0 * reach / wide).ceil() as i32 + 2,
        );
        let at = (0..n.0 * n.1)
            .map(|i| {
                let u = |s: i32| 0.15 + 0.7 * hash01(i, s, seed);
                [
                    ((i % n.0) as f32 + u(0)) * long - reach,
                    ((i / n.0) as f32 + u(1)) * wide - reach,
                ]
            })
            .collect();
        Self {
            along,
            across: [-along[1], along[0]],
            long,
            wide,
            reach,
            n,
            at,
        }
    }

    /// The place on the plan of a point that is so far along and across.
    fn place(&self, a: f32, b: f32) -> (f32, f32) {
        (
            self.along[0] * a + self.across[0] * b,
            self.along[1] * a + self.across[1] * b,
        )
    }

    /// The slab at a place, and how far the place is from its middle, along and
    /// across.
    fn slab(&self, x: f32, z: f32) -> Option<(usize, [f32; 2])> {
        let (a, b) = (
            x * self.along[0] + z * self.along[1],
            x * self.across[0] + z * self.across[1],
        );
        let (ia, ib) = (
            ((a + self.reach) / self.long).floor() as i32,
            ((b + self.reach) / self.wide).floor() as i32,
        );
        let mut best = (f32::INFINITY, None);
        for kb in (ib - 1).max(0)..=(ib + 1).min(self.n.1 - 1) {
            for ka in (ia - 1).max(0)..=(ia + 1).min(self.n.0 - 1) {
                let i = (kb * self.n.0 + ka) as usize;
                let (da, db) = (a - self.at[i][0], b - self.at[i][1]);
                let d = (da / self.long).powi(2) + (db / self.wide).powi(2);
                if d < best.0 {
                    best = (d, Some((i, [da, db])));
                }
            }
        }
        best.1
    }
}

/// Cuts the slopes into the slabs of a net.
fn slabs(map: &mut HeightMap, net: &Net, rivers: Option<&Rivers>, part: f32, seed: u32) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let old = map.data.clone();
    let at = |(x, z): (f32, f32)| {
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
    let (ga, gb) = (0.36 * net.long, 0.36 * net.wide);
    // The height of each slab in its middle, and how it leans along and across.
    let all: Vec<[f32; 3]> = net
        .at
        .par_iter()
        .enumerate()
        .map(|(i, &[a, b])| {
            let q = |a: f32, b: f32| at(net.place(a, b));
            let (a0, a1) = (q(a - ga, b), q(a + ga, b));
            let (b0, b1) = (q(a, b - gb), q(a, b + gb));
            let out = 0.09 * net.wide * (hash01(i as i32, 2, seed) - 0.5);
            [
                0.2 * (q(a, b) + a0 + a1 + b0 + b1) + out,
                (a1 - a0) / (2.0 * ga),
                (b1 - b0) / (2.0 * gb),
            ]
        })
        .collect();
    let r = (REACH_M / m).round().max(1.0) as usize;
    // A slab moves the ground at most this far.
    let most = 0.3 * net.wide;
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
            if let Some((i, [a, b])) = net.slab(wx, wz) {
                let [mid, along, across] = all[i];
                *h += on * (mid + along * a + across * b - *h).clamp(-most, most);
            }
        }
    });
}

/// The key of the large slabs and of the small ones.
const KEYS: (u32, u32) = (0xFACE1, 0xFACE2);

/// The net of the large slabs of a rock.
fn large(geo: &Geology, half_m: f32) -> Net {
    let u = |s: i32| hash01(s, 0xFACE, geo.seed);
    let wide = 17.0 + 15.0 * u(1);
    let long = wide * (1.5 + 0.9 * u(2));
    Net::new(geo, half_m, (long, wide), geo.seed ^ KEYS.0)
}

/// Breaks the slopes of hard rock into flat slabs with hard edges.
pub fn cut(map: &mut HeightMap, geo: &Geology, rivers: Option<&Rivers>) {
    let part = clear(geo.rock);
    if part <= 0.0 {
        return;
    }
    let half_m = map.size as f32 * 0.5 * map.spacing;
    slabs(map, &large(geo, half_m), rivers, part, geo.seed ^ KEYS.0);
    let small = Net::new(geo, half_m, (9.0, 5.0), geo.seed ^ KEYS.1);
    slabs(map, &small, rivers, 0.9 * part, geo.seed ^ KEYS.1);
}

/// How light or dark the face of each slab is, -1 to 1: some are fresh, and dust
/// and lichen lie on others. `None` for a rock with no slabs.
pub fn tones(geo: &Geology, half_m: f32) -> Option<impl Fn(f32, f32) -> f32 + Sync> {
    (clear(geo.rock) > 0.5).then(|| {
        let (net, seed) = (large(geo, half_m), geo.seed ^ 0x70E5);
        move |x: f32, z: f32| {
            net.slab(x, z)
                .map_or(0.0, |(i, _)| 2.0 * hash01(i as i32, 0, seed) - 1.0)
        }
    })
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
        let bend =
            |m: &HeightMap, i: usize| (m.data[i - 1] + m.data[i + 1] - 2.0 * m.data[i]).abs();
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

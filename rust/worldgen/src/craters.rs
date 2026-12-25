//! Impact craters (`plan/mineral-worlds.md`).
//!
//! A stone from space digs a round bowl many times its own size. The rock
//! from the bowl falls down round it: a raised rim that gets thin outward. A
//! small crater is a plain bowl, with a depth of about a fifth of its width
//! when it is new. Slopes slide and rain washes it, so an old one is flatter.
//! With no way out for the water, some craters hold a round lake.
//!
//! The craters are stamped into the base terrain, before the erosion and the
//! drainage. So gullies, streams, lakes and falls come from the same rules
//! as on all other ground.

use crate::heightmap::HeightMap;
use crate::noise::{gradient_noise, hash01};

/// The settings of the craters.
#[derive(Clone, Debug, PartialEq)]
pub struct CraterParams {
    /// The part of the zones with craters, 0 to 1.
    pub chance: f32,
    /// The most craters of a zone.
    pub most: usize,
    /// The radius from the middle to the rim, in metres: least and most.
    pub radius_m: (f32, f32),
}

impl Default for CraterParams {
    fn default() -> Self {
        Self {
            chance: 0.0,
            most: 3,
            radius_m: (75.0, 190.0),
        }
    }
}

/// From the floor to the rim, and the height of the rim over the ground
/// round it, as parts of the radius.
const DEEP: f32 = 0.31;
const RIM: f32 = 0.09;
/// How round the rim is, as a part of the radius.
const ROUND: f32 = 0.13;
/// The blanket of thrown rock ends this many radii from the middle.
const REACH: f32 = 2.2;
/// How far the rim goes in and out, as a part of the radius.
const WILD: f32 = 0.08;
/// The rim is at least this far from the middle of the zone, where the bear
/// starts, and from the outer part of the zone (a part of its half width).
const START_M: f32 = 90.0;
const OUTER: f32 = 0.72;
/// How many places are tried for one crater.
const TRIES: i32 = 40;

/// One crater.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crater {
    pub at: [f32; 2],
    pub radius_m: f32,
    /// The ground before the crater: a plane (height at the middle, and the
    /// slope along x and z).
    plane: [f32; 3],
    seed: u32,
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Crater {
    /// The height at a place, from the height `was` of the ground there.
    fn height(&self, x: f32, z: f32, was: f32) -> f32 {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let far = dx.hypot(dz);
        let r = self.radius_m;
        if far > r * REACH * (1.0 + WILD) {
            return was;
        }
        // The rim is no exact circle: a slow noise over the direction.
        let (ux, uz) = (dx / far.max(1.0), dz / far.max(1.0));
        let wild = gradient_noise(ux * 1.7 + 9.3, uz * 1.7 - 4.1, self.seed).value;
        let p = far / (r * (1.0 + WILD * wild));
        // The thrown rock, high at the rim and thin outward.
        let end = REACH.powi(-3);
        let blanket = ((p * p * p).recip().min(3.0) - end).max(0.0) / (1.0 - end) * RIM * r;
        // A bowl with a flat middle, where rock and dust came down.
        let q = ((p - 0.22) / 0.78).max(0.0);
        let bowl = RIM * r - DEEP * r * (1.0 - q * q * (0.8 + 0.2 * q));
        // The two meet in a round rim. Along a sharp one the erosion dug a
        // ditch with straight walls.
        let k = ROUND * r;
        let near = (1.0 - (blanket - bowl).abs() / k).max(0.0);
        let shape = blanket.min(bowl) - 0.25 * k * near * near;
        let flat = self.plane[0] + self.plane[1] * dx + self.plane[2] * dz;
        // The old ground shows at the rim and is gone at the floor.
        let old = smooth(0.35, 1.0, p);
        flat + (was - flat) * old + shape
    }
}

/// The craters of a zone, on its base terrain.
pub fn craters(base: &HeightMap, seed: u32, p: &CraterParams) -> Vec<Crater> {
    let seed = seed ^ 0xC8A7_0099;
    if p.most == 0 || hash01(1, 1, seed) >= p.chance {
        return Vec::new();
    }
    let half = base.world_size() * 0.5;
    let want = 1 + (hash01(2, 1, seed).powi(2) * p.most as f32) as usize;
    // The lowest ground goes under the lakes, and a crater there is not seen.
    let mut some: Vec<f32> = base.data.iter().step_by(61).copied().collect();
    some.sort_unstable_by(f32::total_cmp);
    let [low, mid] = [0.05, 0.4].map(|q| some[((some.len() - 1) as f32 * q) as usize]);
    let mut out: Vec<Crater> = Vec::new();
    for k in 0..want.min(p.most) as i32 {
        // Small ones are more common than large ones, but the first is large.
        let size = hash01(3, k, seed);
        let size = if k == 0 {
            0.45 + 0.55 * size
        } else {
            size * size * 0.6
        };
        let r = p.radius_m.0 + (p.radius_m.1 - p.radius_m.0) * size;
        let mut best: Option<(f32, Crater)> = None;
        for t in 0..TRIES {
            let u = |salt: u32| 2.0 * hash01(t, k, seed ^ salt) - 1.0;
            let at = [u(0x11) * half * OUTER, u(0x12) * half * OUTER];
            let far = at[0].hypot(at[1]);
            let clear =
                |c: &Crater| (c.at[0] - at[0]).hypot(c.at[1] - at[1]) > (c.radius_m + r) * 1.25;
            if far < r * 1.15 + START_M || far > half * OUTER || !out.iter().all(clear) {
                continue;
            }
            // The ground on two rings: its plane, and how rough it is.
            let mut ring = Vec::with_capacity(32);
            for i in 0..16 {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                let (s, c) = crate::detmath::sin_cos(a);
                for q in [0.6, 1.1] {
                    let (dx, dz) = (c * r * q, s * r * q);
                    ring.push((dx, dz, base.sample_world(at[0] + dx, at[1] + dz)));
                }
            }
            let n = ring.len() as f32;
            let mean = ring.iter().map(|q| q.2).sum::<f32>() / n;
            let along = |f: &dyn Fn(&(f32, f32, f32)) -> f32| {
                ring.iter().map(|q| f(q) * (q.2 - mean)).sum::<f32>()
                    / ring.iter().map(|q| f(q) * f(q)).sum::<f32>()
            };
            let (gx, gz) = (along(&|q| q.0), along(&|q| q.1));
            let rough = ring
                .iter()
                .map(|q| (q.2 - mean - gx * q.0 - gz * q.1).abs())
                .sum::<f32>()
                / n;
            // A bowl on a steep slope has no lower rim.
            let deep = 0.12 * (1.0 - smooth(low, mid + 0.01, mean));
            let score = rough / r + 1.5 * gx.hypot(gz) + deep;
            if best.as_ref().is_none_or(|b| score < b.0) {
                let own = seed ^ (k as u32 + 1).wrapping_mul(0x9E37_79B9);
                // The floor is more level than the slope.
                let plane = [mean, gx * 0.5, gz * 0.5];
                let c = Crater {
                    at,
                    radius_m: r,
                    plane,
                    seed: own,
                };
                best = Some((score, c));
            }
        }
        if let Some((score, c)) = best {
            if score < 0.45 {
                out.push(c);
            }
        }
    }
    out
}

/// Stamps the craters into the ground.
pub fn stamp(h: &mut HeightMap, craters: &[Crater]) {
    use rayon::prelude::*;
    let (n, spacing) = (h.size, h.spacing);
    let half = n as f32 * 0.5;
    for c in craters {
        let reach = c.radius_m * REACH * (1.0 + WILD);
        h.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            let wz = (z as f32 - half) * spacing;
            if (wz - c.at[1]).abs() > reach {
                return;
            }
            for (x, y) in row.iter_mut().enumerate() {
                let wx = (x as f32 - half) * spacing;
                if (wx - c.at[0]).abs() <= reach {
                    *y = c.height(wx, wz, *y);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> (HeightMap, Vec<Crater>) {
        let mut h = HeightMap::new(1024, 1.0);
        let p = CraterParams {
            chance: 1.0,
            ..CraterParams::default()
        };
        let c = craters(&h, 5, &p);
        stamp(&mut h, &c);
        (h, c)
    }

    #[test]
    fn a_crater_is_a_bowl_with_a_rim() {
        let (h, c) = plain();
        assert!(!c.is_empty());
        for c in &c {
            let r = c.radius_m;
            let floor = h.sample_world(c.at[0], c.at[1]);
            assert!((floor + (DEEP - RIM) * r).abs() < 0.05 * r, "{floor}");
            for k in 0..16 {
                let (s, q) = crate::detmath::sin_cos(k as f32 * 0.39);
                let at = |p: f32| h.sample_world(c.at[0] + q * r * p, c.at[1] + s * r * p);
                let rim = (17..=24)
                    .map(|p| at(p as f32 * 0.05))
                    .fold(f32::MIN, f32::max);
                assert!(rim > 0.55 * RIM * r && rim < RIM * r, "rim {rim}");
            }
        }
    }

    #[test]
    fn the_plain_world_has_no_crater() {
        let h = HeightMap::new(256, 1.0);
        assert!((0..50).all(|s| craters(&h, s, &CraterParams::default()).is_empty()));
    }
}

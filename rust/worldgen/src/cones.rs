//! Ash volcanoes (`plan/mineral-worlds.md`): steep round hills with ribs down
//! their sides and a bowl at the top, like Mount Batok in Java.
//!
//! A vent throws out ash and small stones. They fall round it and slide until
//! the slope is about 31 degrees, the steepest that loose stone keeps. So these
//! hills have nearly the same shape on Earth, on Mars and on the Moon: the
//! height is about 0.18 of the width, and the bowl is 0.4 of it. Rain then cuts
//! gullies from the rim to the foot, with ribs between them.
//!
//! The volcanoes go into the ground after the erosion and before the water, so
//! the rivers go round them and a bowl can hold a lake.

use crate::detmath::smoothstep as smooth;
use crate::heightmap::HeightMap;
use crate::noise::{gradient_noise, hash01};

/// The settings of the ash volcanoes.
#[derive(Clone, Debug, PartialEq)]
pub struct ConeParams {
    /// The most volcanoes of a zone. 0: none.
    pub most: usize,
    /// The height in metres, from and to.
    pub high_m: (f32, f32),
}

impl Default for ConeParams {
    fn default() -> Self {
        Self {
            most: 0,
            high_m: (48.0, 128.0),
        }
    }
}

/// One volcano.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub at: [f32; 2],
    pub high_m: f32,
    /// A lake of lava stands in the bowl, and no water.
    pub hot: bool,
    /// The way to the low side of the rim. The wind takes the ash away from it.
    low: [f32; 2],
    /// The ground before the volcano: a plane (height at the middle, and the
    /// slope along x and z).
    plane: [f32; 3],
    seed: u32,
}

/// The height and the width of the bowl, as parts of the width of the foot.
const HIGH: f32 = 0.18;
const BOWL: f32 = 0.4;
/// The bowl goes down to this part of the height, from the rim.
const DEEP: f32 = 0.42;
/// How deep the gullies are, as a part of the height.
const GULLY: f32 = 0.15;
/// Loose stones lie round the foot to this many radii.
const REACH: f32 = 1.4;
/// Free ground round the middle of the zone, where the bear starts.
const START_M: f32 = 70.0;
/// The part of the half width of the zone where a volcano can stand.
const OUTER: f32 = 0.52;
const TRIES: i32 = 60;

/// The part of the worlds with this ground that has ash volcanoes.
fn chance_of(ground_name: &str) -> f32 {
    match ground_name {
        "grey basalt" | "ash plain" => 0.7,
        "sulphur" => 0.6,
        "red canyon" | "olivine" => 0.45,
        _ => 0.2,
    }
}

/// Gives a seeded world its volcanoes. A world with dunes, round holes or fields
/// of towers has none.
pub fn with_ground(
    all: &mut crate::highlands::HighlandsParams,
    ground_name: &str,
    draw: &crate::recipe::Draw,
) {
    let taken = all.dunes.height_m > 0.0 || all.holes.most > 0 || all.karst.fields > 0;
    if taken || draw.unit("cones.k44203") >= chance_of(ground_name) {
        return;
    }
    all.cones.most = 1 + (3.0 * draw.unit("cones.most")) as usize;
    all.craters.chance = 0.0;
}

impl Cone {
    /// The radius of the foot.
    pub fn radius_m(&self) -> f32 {
        0.5 * self.high_m / HIGH
    }

    /// The bowl: its middle and its radius.
    pub fn bowl(&self) -> ([f32; 2], f32) {
        (self.at, self.radius_m() * BOWL)
    }

    /// The height at a place, from the height `was` of the ground there.
    fn height(&self, x: f32, z: f32, was: f32) -> f32 {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let far = dx.hypot(dz);
        let foot = self.radius_m();
        if far > foot * REACH {
            return was;
        }
        let h = self.high_m;
        let (ux, uz) = (dx / far.max(1.0), dz / far.max(1.0));
        let around =
            |f: f32, salt: u32| gradient_noise(ux * f + 7.3, uz * f - 3.7, self.seed ^ salt).value;
        let rim = foot * BOWL * (1.0 + 0.16 * around(1.3, 1));
        let side = (ux * self.low[0] + uz * self.low[1]).max(0.0);
        let top = h * (1.0 + 0.09 * around(2.1, 2) - 0.2 * side * side);
        // The side, straight from the rim to the foot.
        let steep = top / (foot - rim);
        let p = (far - rim) / (foot - rim);
        // Gullies: a sharp line down the slope where the noise is 0, and a round
        // rib between two. More of them start lower down.
        let bend = 0.09 * gradient_noise(x / 140.0, z / 140.0, self.seed ^ 5).value;
        let rib = |f: f32, salt: u32| {
            let g = gradient_noise(
                (ux + bend) * f - 1.9,
                (uz - bend) * f + 6.1,
                self.seed ^ salt,
            );
            let g = (g.value * g.value + 0.0009).sqrt();
            1.0 - (g / 0.42).min(1.0)
        };
        let here = smooth(0.0, 0.4, p) * (1.0 - smooth(0.6, 1.12, p));
        let low = smooth(0.35, 0.7, p) * (1.0 - smooth(0.6, 1.12, p));
        let gullies = GULLY * h * (here * rib(3.6, 3) + 0.45 * low * rib(7.9, 4));
        let out = top - steep * (far - rim) - gullies;
        // The bowl: loose stone too, down to a level floor.
        let floor = h * (1.0 - DEEP);
        let wall = top + 0.62 * (far - rim) - 0.03 * h * rib(4.4, 6);
        let k = 0.10 * h;
        let bowl = wall.max(floor) + 0.25 * k * (1.0 - (wall - floor).abs() / k).max(0.0).powi(2);
        // The two meet in a round rim.
        let k = 0.07 * h;
        let near = (1.0 - (out - bowl).abs() / k).max(0.0);
        let hill = out.min(bowl) - 0.25 * k * near * near;
        // The loose stones at the foot.
        let s = 1.0 - smooth(0.8, REACH, far / foot);
        let hill = hill.max(0.0).max(0.1 * h * s * s);
        let flat = self.plane[0] + self.plane[1] * dx + self.plane[2] * dz;
        let old = smooth(0.55, 1.15, far / foot);
        flat + (was - flat) * old + hill
    }
}

/// The volcanoes of a zone, the largest first. They stand on even ground. In a
/// zone with lava the first one is hot.
pub fn cones(base: &HeightMap, seed: u32, p: &ConeParams, lava: bool) -> Vec<Cone> {
    let seed = seed ^ 0xC09E_5A17;
    let half = base.world_size() * 0.5;
    let mut out: Vec<Cone> = Vec::new();
    for k in 0..p.most as i32 {
        let size = hash01(3, k, seed);
        let size = if k == 0 {
            0.5 + 0.5 * size
        } else {
            0.55 * size
        };
        let high_m = p.high_m.0 + (p.high_m.1 - p.high_m.0) * size;
        let foot = 0.5 * high_m / HIGH;
        let mut best: Option<(f32, Cone)> = None;
        for t in 0..TRIES {
            let u = |salt: i32| 2.0 * hash01(t, 10 * k + salt, seed) - 1.0;
            let at = [u(4) * half * OUTER, u(5) * half * OUTER];
            // Two can grow into one another at the foot.
            let clear =
                |c: &Cone| (c.at[0] - at[0]).hypot(c.at[1] - at[1]) > 0.85 * (c.radius_m() + foot);
            if at[0].hypot(at[1]) < foot * 1.1 + START_M || !out.iter().all(clear) {
                continue;
            }
            let mut ring = Vec::with_capacity(48);
            for i in 0..16 {
                let (s, c) = crate::detmath::sin_cos(i as f32 * std::f32::consts::TAU / 16.0);
                for q in [0.4, 0.8, 1.1] {
                    let (dx, dz) = (c * foot * q, s * foot * q);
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
            let off = |q: &(f32, f32, f32)| (q.2 - mean - gx * q.0 - gz * q.1).abs();
            let rough = ring.iter().map(off).sum::<f32>() / n;
            let score = rough / high_m + 0.8 * gx.hypot(gz);
            if best.as_ref().is_none_or(|b| score < b.0) {
                let own = seed ^ (k as u32 + 1).wrapping_mul(0x9E37_79B9);
                let (s, c) = crate::detmath::sin_cos(hash01(6, k, seed) * std::f32::consts::TAU);
                let cone = Cone {
                    at,
                    high_m,
                    hot: lava && k == 0,
                    low: [c, s],
                    plane: [mean, gx * 0.6, gz * 0.6],
                    seed: own,
                };
                best = Some((score, cone));
            }
        }
        if let Some((score, c)) = best {
            if score < 0.5 {
                out.push(c);
            }
        }
    }
    out
}

/// Puts the volcanoes on the ground.
pub fn stamp(h: &mut HeightMap, cones: &[Cone]) {
    use rayon::prelude::*;
    let (n, spacing) = (h.size, h.spacing);
    let half = n as f32 * 0.5;
    for c in cones {
        let reach = c.radius_m() * REACH;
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

    #[test]
    fn a_volcano_is_a_steep_hill_with_a_bowl() {
        let mut h = HeightMap::new(2048, 1.0);
        let p = ConeParams {
            most: 1,
            ..ConeParams::default()
        };
        let list = cones(&h, 5, &p, false);
        assert_eq!(list.len(), 1);
        stamp(&mut h, &list);
        let c = list[0];
        let (r, high) = (c.radius_m(), c.high_m);
        let floor = h.sample_world(c.at[0], c.at[1]);
        assert!((floor / high - (1.0 - DEEP)).abs() < 0.05, "{floor}");
        for k in 0..16 {
            let (s, q) = crate::detmath::sin_cos(k as f32 * 0.39);
            let at = |p: f32| h.sample_world(c.at[0] + q * r * p, c.at[1] + s * r * p);
            let rim = (6..=12).map(|p| at(p as f32 * 0.05)).fold(0.0, f32::max);
            assert!(rim > 0.68 * high && rim < 1.1 * high, "rim {rim}");
            assert!(at(REACH + 0.01).abs() < 0.01);
        }
        // Loose stone, no wall. The sides of the gullies are the steepest.
        let steep = (1..h.data.len())
            .map(|i| (h.data[i] - h.data[i - 1]).abs())
            .fold(0.0, f32::max);
        assert!((0.5..2.0).contains(&steep), "{steep}");
    }

    #[test]
    fn a_plain_world_has_no_volcano() {
        let h = HeightMap::new(256, 1.0);
        assert!(cones(&h, 7, &ConeParams::default(), false).is_empty());
    }
}

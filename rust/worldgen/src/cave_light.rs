//! The light of glowing water and of crystals on the rock around, baked
//! in the vertices of the cave meshes. No real light: the shader only
//! adds the vertex value.
//!
//! The glowing water is a set of small lamps, one for each patch of
//! about 5 m. A vertex adds the lamps within `REACH_M`, weaker with the
//! distance and with the angle. Rock between is not tested, so a lamp
//! reaches only a short way.
//!
//! The daylight on the floor under a hole in the roof is a big soft lamp
//! that reaches much further (`Skylight`). It knows how far it sees in
//! each direction, so a pillar throws a soft shadow.

use crate::cave_water::CaveWater;
use crate::caves::forms::Crystal;
use crate::caves::{Beam, Caves};
use crate::heightmap::HeightMap;
use rayon::prelude::*;
use std::collections::BTreeMap;

/// The baked light is stored divided by this.
pub const BAKED_LIGHT_MAX: f32 = 2.0;
/// A lamp lights rock within this distance.
const REACH_M: f32 = 18.0;
/// The side of a patch of water that makes one lamp.
const PATCH_M: f32 = 5.0;

/// One lamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub at: [f32; 3],
    /// The colour (linear) times the strength.
    pub light: [f32; 3],
}

/// The lamps of a zone, in a grid of cells of `REACH_M`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lamps {
    cells: BTreeMap<[i32; 3], Vec<Lamp>>,
    skylights: Vec<Skylight>,
    /// `CaveParams::beam_bounce`.
    bounce: f32,
}

/// The daylight of a hole reaches rock within this distance.
const SKY_REACH_M: f32 = 130.0;
/// The colour of the daylight from the smog (linear).
const SKY_COLOUR: [f32; 3] = [1.0, 0.74, 0.46];
/// The rays of a skylight: round the compass, and from down to up.
const RAYS_ROUND: usize = 48;
const RAYS_UP: usize = 24;

/// The bright floor under a hole in a cave roof.
#[derive(Clone, Debug, PartialEq)]
struct Skylight {
    /// A point over the bright floor.
    at: [f32; 3],
    /// The radius of the bright floor.
    radius_m: f32,
    /// How far the light goes in each direction, row by row from down to up.
    sees_m: Vec<f32>,
}

impl Skylight {
    fn new(caves: &Caves, ground: &HeightMap, b: &Beam) -> Option<Self> {
        let high = b.top[1] - b.floor_y;
        if high < 4.0 {
            return None;
        }
        let at = [b.top[0], b.floor_y + (high * 0.2).min(8.0), b.top[2]];
        let mut sees_m = Vec::with_capacity(RAYS_ROUND * RAYS_UP);
        for v in 0..RAYS_UP {
            let up = ((v as f32 + 0.5) / RAYS_UP as f32 - 0.5) * std::f32::consts::PI;
            for u in 0..RAYS_ROUND {
                let turn = u as f32 / RAYS_ROUND as f32 * std::f32::consts::TAU;
                let dir = [turn.cos() * up.cos(), up.sin(), turn.sin() * up.cos()];
                sees_m.push(
                    caves
                        .ray_hit(ground, at, dir, SKY_REACH_M)
                        .unwrap_or(SKY_REACH_M),
                );
            }
        }
        Some(Self {
            at,
            radius_m: b.radius_m + high * caves.params.beam_spread,
            sees_m,
        })
    }

    /// How much of the light gets to a point (0 to 1): `v` goes from the
    /// point to the lamp, `d` is its length.
    fn open(&self, v: [f32; 3], d: f32) -> f32 {
        use std::f32::consts::{PI, TAU};
        let row = ((-v[1] / d).clamp(-1.0, 1.0).asin() / PI + 0.5) * RAYS_UP as f32 - 0.5;
        let row = row.clamp(0.0, RAYS_UP as f32 - 1.0);
        let col = (-v[2]).atan2(-v[0]).rem_euclid(TAU) / TAU * RAYS_ROUND as f32;
        let (r0, c0) = (row.floor(), col.floor());
        let (fr, fc) = (row - r0, col - c0);
        let see = |r: f32, c: f32| {
            let r = (r as usize).min(RAYS_UP - 1);
            let far = self.sees_m[r * RAYS_ROUND + c as usize % RAYS_ROUND];
            // The wall itself is lit. Past it the light ends softly.
            1.0 - ((d - far * 1.08 - 1.5) / (3.0 + 0.1 * d)).clamp(0.0, 1.0)
        };
        let low = see(r0, c0) * (1.0 - fc) + see(r0, c0 + 1.0) * fc;
        let high = see(r0 + 1.0, c0) * (1.0 - fc) + see(r0 + 1.0, c0 + 1.0) * fc;
        low * (1.0 - fr) + high * fr
    }

    /// The light on a surface (1 on the floor under the hole).
    fn on(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        let v = [self.at[0] - p[0], self.at[1] - p[1], self.at[2] - p[2]];
        let d2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        if d2 >= SKY_REACH_M * SKY_REACH_M {
            return 0.0;
        }
        let d = d2.sqrt().max(0.2);
        let face = ((v[0] * n[0] + v[1] * n[1] + v[2] * n[2]) / d * 0.75 + 0.25).max(0.0);
        if face <= 0.0 {
            return 0.0;
        }
        let end = 1.0 - d2 / (SKY_REACH_M * SKY_REACH_M);
        let near = self.radius_m / (self.radius_m + d);
        face * end * near * near.sqrt() * self.open(v, d)
    }
}

fn cell(p: [f32; 3]) -> [i32; 3] {
    p.map(|v| (v / REACH_M).floor() as i32)
}

impl Lamps {
    /// Makes the lamps of the glowing water, of the crystals and of the
    /// holes in the roofs.
    pub fn new(caves: &Caves, ground: &HeightMap, water: &CaveWater) -> Self {
        let mut out = Self::default();
        if caves.params.beam_bounce > 0.0 {
            out.skylights = caves
                .beams
                .par_iter()
                .filter_map(|b| Skylight::new(caves, ground, b))
                .collect();
            out.bounce = caves.params.beam_bounce;
        }
        for b in water.bodies.iter().filter(|b| b.look.glows()) {
            let mut patches: BTreeMap<(i32, i32), ([f32; 3], f32)> = BTreeMap::new();
            for (c, w) in b.cells.iter().filter(|c| c.1.wet) {
                let (x, z) = (c.0 as f32 * water.cell_m, c.1 as f32 * water.cell_m);
                let k = ((x / PATCH_M).floor() as i32, (z / PATCH_M).floor() as i32);
                let e = patches.entry(k).or_insert(([0.0; 3], 0.0));
                // Deep water gives more light than a film.
                let a = water.cell_m * water.cell_m * (w.level - w.floor).clamp(0.1, 1.0);
                e.0[0] += x * a;
                e.0[1] += w.level * a;
                e.0[2] += z * a;
                e.1 += a;
            }
            let colour = crate::cave_water::srgb_to_linear(b.colour);
            for (sum, area) in patches.values() {
                out.push(Lamp {
                    at: [sum[0] / area, sum[1] / area + 0.3, sum[2] / area],
                    light: colour.map(|v| v * area * 0.16),
                });
            }
        }
        for lamp in crate::groves::lamps(&water.groves) {
            out.push(lamp);
        }
        for sys in &caves.systems {
            for c in &sys.extra.crystals {
                let glow = crystal_look(caves, sys.index, c).1;
                if glow > 0.0 {
                    let colour = crystal_look(caves, sys.index, c).0;
                    out.push(Lamp {
                        at: c.middle(),
                        light: colour.map(|v| v * glow * c.radius_m * c.len_m * 0.35),
                    });
                }
            }
        }
        out
    }

    fn push(&mut self, l: Lamp) {
        self.cells.entry(cell(l.at)).or_default().push(l);
    }

    /// The number of lamps.
    pub fn count(&self) -> usize {
        self.cells.values().map(|c| c.len()).sum()
    }

    /// The light on a surface at `p` with the normal `n` (linear).
    pub fn at(&self, p: [f32; 3], n: [f32; 3]) -> [f32; 3] {
        let day = self.skylights.iter().map(|s| s.on(p, n)).sum::<f32>() * self.bounce;
        let mut sum = SKY_COLOUR.map(|c| c * day);
        if self.cells.is_empty() && day <= 0.0 {
            return sum;
        }
        let c = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for l in list {
                        let v = [l.at[0] - p[0], l.at[1] - p[1], l.at[2] - p[2]];
                        let d2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
                        if d2 >= REACH_M * REACH_M {
                            continue;
                        }
                        let d = d2.sqrt().max(0.2);
                        // Wrapped: a face at a right angle gets a little.
                        let face =
                            ((v[0] * n[0] + v[1] * n[1] + v[2] * n[2]) / d * 0.7 + 0.3).max(0.0);
                        let end = 1.0 - d / REACH_M;
                        let k = face * end * end / (d2 + 3.0);
                        sum = [0, 1, 2].map(|i| sum[i] + l.light[i] * k);
                    }
                }
            }
        }
        // It never burns out: a soft limit.
        let top = sum[0].max(sum[1]).max(sum[2]);
        let k = 1.0 / (1.0 + top / BAKED_LIGHT_MAX);
        sum.map(|v| v * k)
    }
}

/// The colour (linear) of a crystal and how much it glows (0 to 1). The
/// crystals of one system have one kind: clear, amber, violet or green.
/// The strength of the tint and the glow follow `FormParams::crystal_glow`.
pub fn crystal_look(caves: &Caves, system: usize, c: &Crystal) -> ([f32; 3], f32) {
    let h = crate::noise::hash01(system as i32, 91, caves.seed);
    let tint: [f32; 3] = if h < 0.4 {
        [0.62, 0.70, 0.78]
    } else if h < 0.6 {
        [0.80, 0.52, 0.22]
    } else if h < 0.8 {
        [0.50, 0.30, 0.80]
    } else {
        [0.22, 0.72, 0.60]
    };
    let strange = caves.params.forms.crystal_glow.clamp(0.0, 1.0);
    if let Some(m) = caves.params.forms.mineral {
        // The next crystals of a group have nearly the same colour.
        let at = (c.foot[0] / 14.0, (c.foot[2] + c.foot[1]) / 14.0);
        let t = 0.5 + 0.9 * crate::noise::gradient_noise(at.0, at.1, caves.seed ^ 57).value;
        let own = crate::noise::hash01((c.turn * 1000.0) as i32, 17, caves.seed) - 0.5;
        let t = (t + 0.3 * own).clamp(0.0, 1.0);
        let [a, b] = m.colours;
        return (
            [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * t) * (1.0 + 0.16 * own)),
            0.25 + 0.75 * strange,
        );
    }
    let clear = [0.60, 0.61, 0.60];
    let own = crate::noise::hash01((c.turn * 1000.0) as i32, 17, caves.seed) * 0.16 + 0.9;
    let part = 0.25 + 0.75 * strange;
    (
        [0, 1, 2].map(|i| (clear[i] + (tint[i] - clear[i]) * part) * own),
        0.12 + 0.88 * strange,
    )
}

#[cfg(test)]
mod skylight_tests {
    use super::*;

    #[test]
    fn a_pillar_throws_a_shadow_from_the_light_of_a_hole() {
        // All round it sees 100 m, but to +X a pillar stands 10 m away.
        let near_x = |u: usize| u.min(RAYS_ROUND - u) <= 3;
        let s = Skylight {
            at: [0.0, 5.0, 0.0],
            radius_m: 12.0,
            sees_m: (0..RAYS_ROUND * RAYS_UP)
                .map(|i| if near_x(i % RAYS_ROUND) { 10.0 } else { 100.0 })
                .collect(),
        };
        // Walls that look at the light.
        let lit = s.on([-40.0, 5.0, 0.0], [1.0, 0.0, 0.0]);
        let shade = s.on([40.0, 5.0, 0.0], [-1.0, 0.0, 0.0]);
        let pillar = s.on([10.0, 5.0, 0.0], [-1.0, 0.0, 0.0]);
        assert!(lit > 0.05, "{lit}");
        assert_eq!(shade, 0.0);
        assert!(pillar > lit, "{pillar} {lit}");
        // It ends before its reach, with no step.
        assert!(s.on([0.0, 5.0, -(SKY_REACH_M - 0.5)], [0.0, 0.0, 1.0]) < 1e-3);
    }
}

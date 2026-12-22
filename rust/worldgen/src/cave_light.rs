//! The light of glowing water and of crystals on the rock around, baked
//! in the vertices of the cave meshes. No real light: the shader only
//! adds the vertex value.
//!
//! The glowing water is a set of small lamps, one for each patch of
//! about 5 m. A vertex adds the lamps within `REACH_M`, weaker with the
//! distance and with the angle. Rock between is not tested, so a lamp
//! reaches only a short way.

use crate::cave_water::CaveWater;
use crate::caves::forms::Crystal;
use crate::caves::Caves;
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
}

fn cell(p: [f32; 3]) -> [i32; 3] {
    p.map(|v| (v / REACH_M).floor() as i32)
}

impl Lamps {
    /// Makes the lamps of the glowing water and of the crystals.
    pub fn new(caves: &Caves, water: &CaveWater) -> Self {
        let mut out = Self::default();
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
        let mut sum = [0.0f32; 3];
        if self.cells.is_empty() {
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
                        for i in 0..3 {
                            sum[i] += l.light[i] * k;
                        }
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
    let clear = [0.60, 0.61, 0.60];
    let own = crate::noise::hash01((c.turn * 1000.0) as i32, 17, caves.seed) * 0.16 + 0.9;
    let part = 0.25 + 0.75 * strange;
    (
        [0, 1, 2].map(|i| (clear[i] + (tint[i] - clear[i]) * part) * own),
        0.12 + 0.88 * strange,
    )
}

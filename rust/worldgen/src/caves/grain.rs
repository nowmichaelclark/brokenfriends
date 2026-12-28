//! How the rock of a planet breaks: the shape of the walls, the roof and the
//! floor of its caves (`plan/bare-worlds.md`).
//!
//! Mikey (2026-12-26) wants caves that differ in structure. A wall of clay
//! bumps looks the same in all rocks. So each rock has a **grain**: hard beds
//! that stand out as shelves, blocks between cracks, columns, flutes, cups.
//! The cave shader draws the fine part of the same grain (thin beds, the lines
//! of the cracks) at the same places, so all numbers here go there too.

use super::noise3::{hash3, noise3};
use crate::detmath::{sin_cos, smoothstep};
use crate::geology::{Crust, Geology, Rock};

/// The shape of a rock surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grain {
    /// Soft bumps, ridges and layers (the plain worlds, salt, mud).
    #[default]
    Soft,
    /// Hard beds stand out with square edges, soft beds go back.
    Beds,
    /// Square beds that cracks cut into blocks: shelves and corners.
    Slabs,
    /// Large flat blocks at different depths.
    Blocks,
    /// Upright columns, broken off at different heights.
    Columns,
    /// The lining of a lava tube: round benches.
    Lining,
    /// Hollows that water made, with sharp edges between them.
    Cups,
    /// Upright flutes that lean, as in ice.
    Flutes,
    /// Lumps and roots that hang down.
    Knobs,
}

/// The number of beds before the row of beds comes again.
pub const BEDS: usize = 16;

/// The grain of one world.
#[derive(Clone, Debug, PartialEq)]
pub struct GrainWorld {
    pub geology: Geology,
    /// The thickness of a hard bed and its soft bed, in metres.
    pub bed_m: f32,
    /// How far the beds rise for each metre (x, z).
    pub dip: [f32; 2],
    /// The height of the folds and one over their length (radians for each
    /// metre).
    pub fold: [f32; 2],
    /// For each bed: the hard part of it (0 to 1), how far it stands out (0
    /// to 1), its tone (-1 to 1) and its colour (0 to 1).
    pub beds: [[f32; 4]; BEDS],
    /// The side of a block between two cracks, in metres.
    pub block_m: f32,
    /// How far a flute leans for each metre up.
    pub lean: [f32; 2],
}

/// The height from the lanes to the tops of what lies on a floor, in metres.
const BANK_M: f32 = 1.8;
/// The side of a column. A real one is half a metre: the voxels are 1 m.
const COLUMN_M: f32 = 2.7;
/// The size of a cup and of a flute.
const CUP_M: f32 = 3.4;
const FLUTE_M: f32 = 3.6;
/// The width of the edge of a bed or a block, in metres: one voxel.
const EDGE_M: f32 = 1.0;
/// The height of one step of a floor in a bedded rock.
const TREAD_M: f32 = 0.9;

/// 0 to 1 from a cell of a grid.
#[inline]
fn hash01(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    (hash3(x, y, z, seed) >> 8) as f32 / 16_777_216.0
}

/// Flat parts with a steep step between them: the weight of the next cell.
/// `w` is the part of a cell that the step takes.
#[inline]
fn step_of(f: f32, w: f32) -> f32 {
    let t = ((f - 0.5) / w + 0.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A value for each block of a grid (-0.5 to 0.5): flat faces, with a step of
/// about a metre between two blocks. `q` counts blocks, `w` is the part of a
/// block that the step takes.
#[inline]
fn blocks(q: [f32; 3], w: [f32; 3], seed: u32) -> f32 {
    let i = q.map(|v| v.floor());
    let t = [0, 1, 2].map(|k| step_of(q[k] - i[k], w[k]));
    let i = i.map(|v| v as i32);
    // Most points lie in the flat part of a block: one corner is enough.
    let mut sum = 0.0;
    for c in 0..8 {
        let mut part = 1.0;
        let mut at = i;
        for k in 0..3 {
            if c >> k & 1 == 1 {
                part *= t[k];
                at[k] += 1;
            } else {
                part *= 1.0 - t[k];
            }
        }
        if part > 0.0 {
            sum += part * hash01(at[0], at[1], at[2], seed);
        }
    }
    sum - 0.5
}

/// Round hollows with sharp edges between them, along one axis (0 to 1).
#[inline]
fn hollow(v: f32) -> f32 {
    let f = v - v.floor() - 0.5;
    4.0 * f * f
}

impl GrainWorld {
    pub fn new(g: &Geology) -> Self {
        let u = |i: i32, s: i32| hash01(i, s, 9, g.seed ^ 0x6A17);
        let beds = std::array::from_fn(|i| {
            let i = i as i32;
            [
                0.34 + 0.34 * u(i, 1),
                0.45 + 0.55 * u(i, 2),
                2.0 * u(i, 3) - 1.0,
                u(i, 4),
            ]
        });
        let dip = g.dip.min(0.55);
        let lean = 0.12 + 0.2 * u(0, 6);
        let (s, c) = sin_cos(u(0, 7) * std::f32::consts::TAU);
        let (height, long) = match g.crust {
            Crust::Pressed => (2.2 + 2.0 * u(0, 5), 46.0 + 30.0 * u(1, 5)),
            _ => (0.35, 60.0),
        };
        Self {
            geology: g.clone(),
            bed_m: 2.9 + 2.3 * ((g.bed_m - 4.0) / 22.0).clamp(0.0, 1.0),
            dip: g.dip_dir.map(|d| d * dip),
            fold: [height, std::f32::consts::TAU / long],
            beds,
            block_m: 3.0 + 1.6 * ((g.joint_m - 9.0) / 26.0).clamp(0.0, 1.0),
            lean: [c * lean, s * lean],
        }
    }

    /// The grain of a rock.
    pub fn of(rock: Rock) -> Grain {
        match rock {
            Rock::Limestone | Rock::Sandstone | Rock::Gypsum => Grain::Beds,
            Rock::Quartzite => Grain::Slabs,
            Rock::Granite => Grain::Blocks,
            Rock::Basalt => Grain::Columns,
            Rock::Marble => Grain::Cups,
            Rock::Ice => Grain::Flutes,
            Rock::Ironstone => Grain::Knobs,
            Rock::Salt | Rock::Mudstone => Grain::Soft,
        }
    }

    /// How far over the bed 0 the height 0 is at a place: the height over it
    /// counts the beds. The shader has the same line.
    #[inline]
    pub fn bed_base(&self, x: f32, z: f32) -> f32 {
        let d = self.geology.dip_dir;
        let along = (x * d[0] + z * d[1]) * self.fold[1];
        let wave = sin_cos(along).0;
        self.fold[0] * wave - x * self.dip[0] - z * self.dip[1]
    }

    /// The bed at a height over the bed 0: its number and the place in it.
    #[inline]
    pub fn bed_at(&self, h: f32) -> (i32, f32) {
        let u = h / self.bed_m;
        let k = u.floor();
        (k as i32, u - k)
    }

    /// The square profile of the beds (-0.5 to 0.5): the hard part is below.
    #[inline]
    fn shelf(&self, h: f32) -> f32 {
        let (k, f) = self.bed_at(h);
        let b = &self.beds[k.rem_euclid(BEDS as i32) as usize];
        let side = EDGE_M / self.bed_m;
        // The hard part ends in its own bed, or the wall jumps at the next one.
        let top = b[0].min(1.0 - 0.7 * side);
        let hard =
            smoothstep(0.0, side, f) * (1.0 - smoothstep(top - 0.3 * side, top + 0.7 * side, f));
        b[1] * hard - 0.5
    }

    /// The coordinates of a place along the two sets of cracks.
    #[inline]
    fn cracks(&self, p: [f32; 3]) -> [f32; 2] {
        self.geology
            .joints
            .map(|j| (p[0] * j[0] + p[2] * j[1]) / self.block_m)
    }

    /// The part of the bed `k` that is still there at a place (0 to 1). A bed
    /// breaks off block by block along the cracks: a ledge has gaps, and the
    /// steps of a round roof are no rings.
    fn kept(&self, p: [f32; 3], k: i32) -> f32 {
        // A block is this many cracks long, and its side is this soft.
        let q = self.cracks(p);
        let (q, w) = ([q[0] * 0.62, q[1] * 0.38], 0.55 / self.block_m);
        let c = q.map(|v| (v - 0.5).floor());
        let t = [0, 1].map(|i| smoothstep(0.5 - w, 0.5 + w, q[i] - 0.5 - c[i]));
        let own = |x: i32, z: i32| {
            let v = hash01(
                c[0] as i32 + x,
                k,
                c[1] as i32 + z,
                self.geology.seed ^ 0xB10C,
            );
            if v < 0.38 {
                0.7 * v
            } else {
                1.0
            }
        };
        let row = |z: i32| {
            if t[0] <= 0.0 {
                own(0, z)
            } else if t[0] >= 1.0 {
                own(1, z)
            } else {
                own(0, z) * (1.0 - t[0]) + own(1, z) * t[0]
            }
        };
        if t[1] <= 0.0 {
            row(0)
        } else if t[1] >= 1.0 {
            row(1)
        } else {
            row(0) * (1.0 - t[1]) + row(1) * t[1]
        }
    }

    /// How far the wall stands out here, -0.5 (back) to 0.5 (rock). `n` is
    /// the slow noise of the walls at `p`, `bed` is [`GrainWorld::bed_base`].
    pub fn wall(&self, grain: Grain, p: [f32; 3], n: f32, bed: f32) -> f32 {
        let seed = self.geology.seed;
        match grain {
            Grain::Soft => 0.0,
            Grain::Beds => {
                let h = p[1] + bed;
                let out = self.shelf(h) + 0.5;
                if out <= 0.0 {
                    return -0.5;
                }
                out * self.kept(p, self.bed_at(h).0) - 0.5
            }
            Grain::Slabs => {
                let h = p[1] + bed;
                let (k, f) = self.bed_at(h);
                let [a, b] = self.cracks(p);
                // The blocks of one bed lie across the cracks of the next.
                let shift = 0.5 * (k & 1) as f32;
                let q = [a * 0.8 + shift, k as f32 + 0.5, b * 0.8 + shift];
                let w = 0.8 * EDGE_M / self.block_m;
                // The blocks of two beds do not meet: a groove lies between them.
                let groove = smoothstep(0.0, 0.5 * EDGE_M / self.bed_m, f.min(1.0 - f));
                let out = (blocks(q, [w, 1.0, w], seed) + 0.5) * groove - 0.5;
                0.62 * self.shelf(h) + 0.38 * out
            }
            Grain::Blocks => {
                let [a, b] = self.cracks(p);
                let c = (p[1] + bed) / (self.block_m * 0.9);
                let w = EDGE_M / self.block_m;
                let big = blocks([a * 0.5, c * 0.5, b * 0.5], [w * 0.5; 3], seed ^ 3);
                0.45 * big + 0.55 * blocks([a, c, b], [w; 3], seed)
            }
            Grain::Columns => {
                let [a, b] = self.cracks(p).map(|v| v * self.block_m / COLUMN_M);
                // Round fronts with a groove between two columns, and each
                // column breaks at its own heights.
                let r = (hollow(a + 0.5) + hollow(b + 0.5)) * 0.5;
                let w = EDGE_M / COLUMN_M;
                let out = blocks([a, p[1] / 6.5 + 0.2 * (a + b), b], [w, 0.16, w], seed);
                0.62 * out + 0.38 * (0.5 - r)
            }
            Grain::Lining => {
                // Two or three benches where the lava stood.
                let f = p[1] / 4.2 + 0.8 * n;
                hollow(f) - 0.5
            }
            Grain::Cups => {
                let w = 1.4 * n;
                let q = [p[0] / CUP_M + w, p[1] / (CUP_M * 1.3) + w, p[2] / CUP_M - w];
                (hollow(q[0]) + hollow(q[1] + 0.37) + hollow(q[2])) / 3.0 - 0.5
            }
            Grain::Flutes => {
                let x = p[0] + self.lean[0] * p[1];
                let z = p[2] + self.lean[1] * p[1];
                let w = 0.9 * n;
                (hollow(x / FLUTE_M + w) + hollow(z / FLUTE_M - w)) * 0.5 - 0.5
            }
            Grain::Knobs => {
                let w = 1.2 * n;
                let q = [p[0] / 2.9 + w, p[1] / 3.4 - w, p[2] / 2.9 + w];
                0.5 - (hollow(q[0]) + hollow(q[1]) + hollow(q[2])) / 3.0
            }
        }
    }

    /// How far a floor at the height `y` is moved up here, in parts of its
    /// step height (-0.5 to 0.5).
    pub fn tread(&self, grain: Grain, p: [f32; 3], y: f32, bed: f32) -> f32 {
        let own = Self::own_tread_m(grain);
        (own * self.own_tread(grain, p, y, bed) + BANK_M * self.bank(grain, p)) / (own + BANK_M)
    }

    /// What lies on a floor. Each kind of rock leaves something else: blocks
    /// that fell from the roof, ridges in the crust of a lava flow, a channel
    /// that the last stream cut, or basins of lime with a rim.
    fn bank(&self, grain: Grain, p: [f32; 3]) -> f32 {
        let seed = self.geology.seed ^ 0xBA;
        let at = |m: f32, s: u32| noise3(p[0] / m, p[1] / 40.0, p[2] / m, seed ^ s);
        let big = at(11.0, 0);
        let v = match grain {
            Grain::Beds | Grain::Slabs | Grain::Blocks => {
                // Two layers of slabs that lie across each other, in piles.
                let pile = smoothstep(-0.12, 0.16, big);
                let mut top = 0.0f32;
                for (k, (sin, cos), side) in [(1, (0.48, 0.88), 5.4), (2, (0.93, 0.36), 3.3)] {
                    let q = [p[0] * cos - p[2] * sin, p[0] * sin + p[2] * cos * 1.4];
                    let q = q.map(|v| v / side);
                    let c = q.map(|v| v.floor() as i32);
                    let own = hash01(c[0], k, c[1], seed);
                    if own < 0.4 {
                        continue;
                    }
                    let f = [q[0] - c[0] as f32, q[1] - c[1] as f32];
                    let edge = f.map(|v| v.min(1.0 - v)).into_iter().fold(1.0, f32::min) * side;
                    // A slab leans on the one below it.
                    let lean = 0.3 * (f[0] - 0.5) * (own - 0.7);
                    top = top.max(smoothstep(0.1, 1.5, edge) * (0.35 + 0.65 * own + lean));
                }
                -0.42 + 0.12 * at(4.3, 1) + 0.9 * pile * top
            }
            Grain::Lining => {
                // The crust of the flow was pushed together in ridges.
                let ridge = 1.0 - smoothstep(0.0, 0.17, at(9.0, 2).abs());
                -0.36 + 0.2 * big + 0.8 * ridge * ridge
            }
            Grain::Cups | Grain::Flutes => {
                // The bed of the last stream winds through the floor.
                let bed = 1.0 - smoothstep(0.03, 0.26, at(17.0, 3).abs());
                0.2 + 0.36 * big + 0.1 * at(4.3, 1) - 0.64 * bed
            }
            Grain::Knobs => {
                // Basins in steps, each with a rim that holds its water.
                let f = 2.4 * at(17.0, 4);
                let t = f - f.floor();
                let rim = smoothstep(0.45, 0.75, t) * (1.0 - smoothstep(0.8, 1.0, t));
                (f.floor() + smoothstep(0.55, 0.95, t)) / 2.4 + 0.2 * rim
            }
            // (The broken columns of a floor are steps already.)
            Grain::Soft | Grain::Columns => {
                let v = ((1.7 * big + 0.5 * at(4.3, 1)) * 0.5).clamp(-0.5, 0.5) * 3.0;
                (v.floor() + step_of(v - v.floor(), 0.45)) / 3.0
            }
        };
        v.clamp(-0.5, 0.5)
    }

    fn own_tread(&self, grain: Grain, p: [f32; 3], y: f32, bed: f32) -> f32 {
        let seed = self.geology.seed ^ 0xF1;
        match grain {
            // The floor lies on the beds: a slope is a stair.
            Grain::Beds | Grain::Slabs => {
                let u = (y + bed) / TREAD_M;
                let f = u - u.floor();
                // From the last bed to the next one in a short step.
                step_of(f, 0.6) - f
            }
            Grain::Blocks => {
                let [a, b] = self.cracks(p);
                blocks([a * 0.8, 0.5, b * 0.8], [0.3, 1.0, 0.3], seed)
            }
            Grain::Columns => {
                let [a, b] = self.cracks(p).map(|v| v * self.block_m / COLUMN_M);
                let w = EDGE_M / COLUMN_M;
                blocks([a, 0.5, b], [w, 1.0, w], seed)
            }
            Grain::Knobs | Grain::Cups => 0.5 * self.wall(grain, [p[0], y, p[2]], 0.0, bed),
            _ => 0.0,
        }
    }

    /// How much a floor with this grain goes up and down, in metres.
    pub fn tread_m(grain: Grain) -> f32 {
        Self::own_tread_m(grain) + BANK_M
    }

    /// The height of one step of a floor with this grain, in metres.
    fn own_tread_m(grain: Grain) -> f32 {
        match grain {
            Grain::Beds | Grain::Slabs => TREAD_M,
            Grain::Blocks => 1.0,
            Grain::Columns => 0.8,
            Grain::Knobs | Grain::Cups => 0.6,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::{Dials, Draw};

    #[test]
    fn a_grain_stays_in_its_limits_and_is_not_flat() {
        let draw = Draw::new(7, 0);
        let g = Geology::seeded("chalk", &Dials::seeded(0, &draw), &draw);
        let w = GrainWorld::new(&g);
        for grain in [
            Grain::Beds,
            Grain::Slabs,
            Grain::Blocks,
            Grain::Columns,
            Grain::Lining,
            Grain::Cups,
            Grain::Flutes,
            Grain::Knobs,
        ] {
            let (mut lo, mut hi) = (1.0f32, -1.0f32);
            for i in 0..6000 {
                let u = |s: i32| hash01(i, s, 1, 5) * 90.0 - 45.0;
                let p = [u(1), u(2), u(3)];
                let n = u(4) / 45.0;
                let bed = w.bed_base(p[0], p[2]);
                let v = w.wall(grain, p, n, bed);
                let t = w.tread(grain, p, u(5), bed);
                assert!(v.abs() <= 0.501 && t.abs() <= 0.501, "{grain:?} {v} {t}");
                (lo, hi) = (lo.min(v), hi.max(v));
            }
            assert!(hi - lo > 0.6, "{grain:?}: {lo} to {hi}");
        }
    }
}

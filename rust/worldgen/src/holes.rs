//! Collapsed holes with a lake in them (`plan/mineral-worlds.md`): a cenote.
//!
//! Water dissolves limestone, gypsum and salt from below. A cave grows until
//! its roof falls in, and a round hole with steep walls stays, with the water
//! of the ground at its foot. Ours have a ledge that winds down the wall, from
//! the rim to the water, so a bear can walk down and up again.
//!
//! The holes go into the ground after the erosion and before the water, so the
//! lake at the foot and the falls over the rim come by themselves. The ledge
//! comes after the water, when its level is known.

use crate::dunes::{brims, LAKE_CELL_M};
use crate::heightmap::HeightMap;
use crate::noise::{gradient_noise, hash01};
use crate::water::Water;

/// The settings of the holes.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleParams {
    /// The most holes of a zone. 0: none.
    pub most: usize,
    /// The radius at the rim in metres, from and to.
    pub radius_m: (f32, f32),
    /// The depth as a part of the radius, from and to.
    pub deep: (f32, f32),
}

impl Default for HoleParams {
    fn default() -> Self {
        Self {
            most: 0,
            radius_m: (24.0, 46.0),
            deep: (0.75, 1.1),
        }
    }
}

/// One hole: its middle (x, z), its radius and its depth in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub at: [f32; 2],
    pub radius_m: f32,
    pub deep_m: f32,
    /// The height of the rim at the middle, and the lie of the ground (its
    /// slope along x and z).
    plane: [f32; 3],
    /// Where the way down starts at the rim (a part of a turn), and its way
    /// round.
    turn: f32,
    way: f32,
    seed: u32,
}

/// The walls fall this many metres for each metre in.
const STEEP: f32 = 3.2;
/// The way down: it goes this part of a turn, it goes this far into the wall
/// and this far out of it (metres), and it ends this high over the water.
const TURN: f32 = 0.8;
const INTO_M: f32 = 2.4;
const OUT_M: f32 = 1.2;
const OVER_M: f32 = 0.12;
/// The rim is not round: this part of the radius.
const WILD: f32 = 0.10;
/// The ground around the rim takes the lie of the plane, to this part of the
/// radius.
const REACH: f32 = 1.5;
const START_M: f32 = 70.0;
const OUTER: f32 = 0.62;
const TRIES: i32 = 90;

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The part of a turn of a way (x, z), 0 to 1. It is not the true angle, but it
/// goes round one time and needs no `atan2`.
fn turn_of(x: f32, z: f32) -> f32 {
    let p = x / (x.abs() + z.abs()).max(1e-6);
    0.25 * if z >= 0.0 { 1.0 - p } else { 3.0 + p }
}

/// The part of the worlds with this ground that has holes: rock that water
/// takes away.
fn chance_of(ground_name: &str) -> f32 {
    match ground_name {
        "chalk" => 0.7,
        "green moss" => 0.5,
        "salt pan" => 0.5,
        "teal salt" => 0.4,
        "rainbow strata" => 0.4,
        "dry grass" => 0.3,
        _ => 0.0,
    }
}

/// Gives a seeded world the holes of its ground. A world with dunes has none,
/// and a world with holes has no craters.
pub fn with_ground(
    all: &mut crate::highlands::HighlandsParams,
    ground_name: &str,
    draw: &crate::recipe::Draw,
) {
    if all.dunes.height_m > 0.0 || draw.unit("holes.h217") >= chance_of(ground_name) {
        return;
    }
    all.craters.chance = 0.0;
    all.holes.most = 1 + (2.6 * draw.unit("holes.most")) as usize;
}

impl Hole {
    /// How far round a direction is from the start of the way down, 0 to 1.
    fn turn_at(&self, ux: f32, uz: f32) -> f32 {
        ((turn_of(ux, uz) - self.turn) * self.way).rem_euclid(1.0)
    }

    /// The new height at a place that had the height `was`.
    fn height(&self, x: f32, z: f32, was: f32) -> f32 {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let far = dx.hypot(dz);
        let r = self.radius_m;
        if far > r * REACH {
            return was;
        }
        let (ux, uz) = (dx / far.max(0.5), dz / far.max(0.5));
        let wild = gradient_noise(ux * 1.6 + 3.1, uz * 1.6 + 8.7, self.seed).value;
        // How far in from the rim.
        let m = r * (1.0 + WILD * wild) - far;
        let flat = self.plane[0] + self.plane[1] * dx + self.plane[2] * dz;
        let ground = flat + (was - flat) * smooth(1.0, REACH, far / r);
        if m <= 0.0 {
            return ground;
        }
        let rough = 1.0 + 0.22 * gradient_noise(x / 6.0, z / 6.0, self.seed ^ 5).value;
        let down = (m * rough * STEEP).min(self.deep_m);
        // The floor is a bowl.
        let bowl = 0.12 * self.deep_m * smooth(0.6, 0.0, far / r);
        ground - down - bowl * (down >= self.deep_m) as u32 as f32
    }
}

/// The holes of a zone. They stand on even ground, away from the lowest parts,
/// where the rivers run.
pub fn holes(base: &HeightMap, seed: u32, p: &HoleParams) -> Vec<Hole> {
    let seed = seed ^ 0xCE40_7E00;
    if p.most == 0 {
        return Vec::new();
    }
    let half = base.world_size() * 0.5;
    let (brim, cells) = brims(base);
    let under_a_lake = |x: f32, z: f32| {
        let i = |w: f32| (((w + half) / LAKE_CELL_M).max(0.0) as usize).min(cells - 1);
        brim[i(z) * cells + i(x)] > base.sample_world(x, z) + 8.0
    };
    let mut out: Vec<Hole> = Vec::new();
    for k in 0..p.most as i32 {
        let part =
            |range: (f32, f32), salt: i32| range.0 + (range.1 - range.0) * hash01(k, salt, seed);
        let r = part(p.radius_m, 1);
        let mut best: Option<(f32, Hole)> = None;
        for t in 0..TRIES {
            let u = |salt: u32| 2.0 * hash01(t, k, seed ^ salt) - 1.0;
            let at = [u(0x21) * half * OUTER, u(0x22) * half * OUTER];
            let clear = |c: &Hole| (c.at[0] - at[0]).hypot(c.at[1] - at[1]) > 160.0;
            if at[0].hypot(at[1]) < r + START_M || !out.iter().all(clear) {
                continue;
            }
            let mut ring = Vec::with_capacity(32);
            for i in 0..16 {
                let (s, c) = crate::detmath::sin_cos(i as f32 * std::f32::consts::TAU / 16.0);
                for q in [0.8, 1.3] {
                    let (dx, dz) = (c * r * q, s * r * q);
                    ring.push((dx, dz, base.sample_world(at[0] + dx, at[1] + dz)));
                }
            }
            if ring.iter().any(|q| under_a_lake(at[0] + q.0, at[1] + q.1)) {
                continue;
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
            // A place that is lower than all around it takes a river.
            let around = (0..8)
                .map(|i| {
                    let (s, c) = crate::detmath::sin_cos(i as f32 * std::f32::consts::TAU / 8.0);
                    base.sample_world(at[0] + c * r * 3.0, at[1] + s * r * 3.0)
                })
                .fold(f32::MAX, f32::min);
            let low = ((around - mean) / r).max(-0.3);
            let score = rough / r * 2.0 + gx.hypot(gz) + low;
            if best.as_ref().is_none_or(|b| score < b.0) {
                let hole = Hole {
                    at,
                    radius_m: r,
                    deep_m: r * part(p.deep, 2),
                    plane: [mean, gx * 0.8, gz * 0.8],
                    turn: hash01(k, 3, seed),
                    way: if hash01(k, 4, seed) < 0.5 { 1.0 } else { -1.0 },
                    seed: seed ^ (k as u32 + 1).wrapping_mul(0x9E37_79B9),
                };
                best = Some((score, hole));
            }
        }
        if let Some((_, hole)) = best.filter(|b| b.0 < 0.3) {
            out.push(hole);
        }
    }
    out
}

/// The cells in the circles (middle and radius) on a grid of `n` cells of
/// `cell_m` metres, sorted.
pub fn cells(circles: &[([f32; 2], f32)], n: usize, cell_m: f32) -> Vec<u32> {
    let half = n as f32 * 0.5;
    let mut out = Vec::new();
    for &(mid, radius_m) in circles {
        for i in 0..n * n {
            let at = |i: usize| (i as f32 - half) * cell_m;
            if (at(i % n) - mid[0]).hypot(at(i / n) - mid[1]) < radius_m {
                out.push(i as u32);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Cuts the way down into the wall of each hole that has a lake. Call it once,
/// after the water.
pub fn cut_ways(h: &mut HeightMap, water: &Water, holes: &[Hole]) {
    let half = h.size as f32 * 0.5;
    for c in holes {
        let Some(level) = water.body_at(c.at[0], c.at[1]).map(|b| b.level) else {
            continue;
        };
        let old = h.clone();
        let reach = c.radius_m * 1.35;
        // The ground beside the rim where the way starts.
        let start = (0..64).map(|i| {
            let (s, q) = crate::detmath::sin_cos(i as f32 * std::f32::consts::TAU / 64.0);
            (c.turn_at(q, s), [q, s])
        });
        let Some((_, u)) = start.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let out = c.radius_m * 1.12;
        let top = old.sample_world(c.at[0] + u[0] * out, c.at[1] + u[1] * out);
        let (low, high) = (level + OVER_M, top + 0.3);
        let to_i = |w: f32| (w / h.spacing + half).max(0.0) as usize;
        for iz in to_i(c.at[1] - reach)..=to_i(c.at[1] + reach).min(h.size - 1) {
            for ix in to_i(c.at[0] - reach)..=to_i(c.at[0] + reach).min(h.size - 1) {
                let x = (ix as f32 - half) * h.spacing - c.at[0];
                let z = (iz as f32 - half) * h.spacing - c.at[1];
                let far = x.hypot(z);
                let i = iz * h.size + ix;
                let was = old.data[i];
                if far > reach || far < 1.0 || was < level - 0.3 {
                    continue;
                }
                if water.river_cell_at_sample(ix, iz).is_some() {
                    continue;
                }
                let u = [x / far, z / far];
                let t = c.turn_at(u[0], u[1]) / TURN;
                if t > 1.0 {
                    continue;
                }
                let way = high + (low - high) * t;
                // Where the wall has that height, from the outside in.
                let at = |r: f32| old.sample_world(c.at[0] + u[0] * r, c.at[1] + u[1] * r);
                let steps = (reach * 2.0) as i32;
                let Some(wall) = (0..steps)
                    .map(|k| reach - k as f32 * 0.5)
                    .find(|r| at(*r) < way)
                    .filter(|r| *r < reach)
                else {
                    continue;
                };
                let d = far - wall;
                h.data[i] = if d > INTO_M {
                    was.min(way + (d - INTO_M) * STEEP)
                } else if d > -OUT_M {
                    way
                } else {
                    was.max(way - (-OUT_M - d) * STEEP)
                };
            }
        }
    }
}

/// Cuts the holes into the ground.
pub fn cut(h: &mut HeightMap, holes: &[Hole]) {
    use rayon::prelude::*;
    let (n, spacing) = (h.size, h.spacing);
    let half = n as f32 * 0.5;
    for c in holes {
        let reach = c.radius_m * REACH;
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
    use crate::highlands::{generate, HighlandsParams};

    #[test]
    fn a_hole_has_a_low_lake_and_a_way_down() {
        let mut p = HighlandsParams::default();
        p.holes.most = 3;
        let mut found = 0;
        for seed in [3, 7, 21] {
            let zone = generate(seed, 1024, 2.0, &p);
            for c in &zone.holes {
                let at = |x: f32, z: f32| zone.heights.sample_world(c.at[0] + x, c.at[1] + z);
                let Some(lake) = zone.water.body_at(c.at[0], c.at[1]) else {
                    continue;
                };
                found += 1;
                let rim = (0..16)
                    .map(|i| crate::detmath::sin_cos(i as f32 * std::f32::consts::FRAC_PI_8))
                    .map(|(s, q)| at(q * c.radius_m * 1.2, s * c.radius_m * 1.2))
                    .sum::<f32>()
                    / 16.0;
                assert!(rim - lake.level > 0.35 * c.deep_m, "{rim} {}", lake.level);
                // A ledge 2 m wide is there at most angles of the way, and it
                // goes down.
                let (mut on, mut all, mut heights) = (0, 0, Vec::new());
                for i in 0..96 {
                    let (s, q) = crate::detmath::sin_cos(i as f32 * std::f32::consts::TAU / 96.0);
                    let t = c.turn_at(q, s) / TURN;
                    if !(0.15..0.6).contains(&t) {
                        continue;
                    }
                    all += 1;
                    let r0 = c.radius_m * 1.3;
                    let level = (0..(r0 as i32) * 2)
                        .map(|k| r0 - k as f32 * 0.5)
                        .map(|r| (at(q * r, s * r), at(q * (r - 2.0), s * (r - 2.0))))
                        .find(|h| h.0 < rim - 1.5 && h.1 > lake.level && (h.0 - h.1).abs() < 0.8);
                    if let Some(h) = level {
                        on += 1;
                        heights.push((t, h.0));
                    }
                }
                assert!(on * 10 >= all * 6, "seed {seed}: {on} of {all}");
                heights.sort_by(|a, b| a.0.total_cmp(&b.0));
                let n = heights.len() / 3;
                let mean = |h: &[(f32, f32)]| h.iter().map(|h| h.1).sum::<f32>() / n as f32;
                let (first, last) = (mean(&heights[..n]), mean(&heights[heights.len() - n..]));
                assert!(first > last + 2.0, "{first} {last}");
            }
        }
        assert!(found >= 3, "{found}");
    }

    #[test]
    fn a_turn_goes_round_one_time() {
        let mut last = 0.0;
        for i in 1..64 {
            let (s, c) = crate::detmath::sin_cos(i as f32 * std::f32::consts::TAU / 64.0);
            let t = turn_of(c, s);
            assert!(t > last && t < 1.0, "{t} after {last}");
            last = t;
        }
    }

    #[test]
    fn the_plain_world_has_no_hole() {
        let h = HeightMap::new(256, 1.0);
        assert!(holes(&h, 5, &HoleParams::default()).is_empty());
    }
}

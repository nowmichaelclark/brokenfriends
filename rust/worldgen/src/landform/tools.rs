//! The tools that the landforms are built with (`landform/forms.rs`).
//!
//! The smooth part of a landform lies on a coarse grid of 4 m, and only its
//! crisp part (walls, steps, cracks) is worked out for each sample. So a
//! landform costs less than the noise of the old ranges.

use crate::detmath::sin_cos;
use crate::noise::hash01;
use rayon::prelude::*;
use std::f32::consts::TAU;

/// The side of a cell of the coarse grids, in metres.
pub const CELL_M: f32 = 4.0;

/// A smooth map on the coarse grid.
#[derive(Clone, Debug)]
pub struct Grid {
    n: usize,
    /// The side of a cell, in metres.
    cell: f32,
    half: f32,
    pub data: Vec<f32>,
}

impl Grid {
    /// Works out a map for a zone with this half width, in metres.
    pub fn new(half: f32, f: impl Fn(f32, f32) -> f32 + Sync) -> Self {
        Self::with_cell(half, CELL_M, f)
    }

    /// The same with cells of another size.
    pub fn with_cell(half: f32, cell: f32, f: impl Fn(f32, f32) -> f32 + Sync) -> Self {
        let n = (2.0 * half / cell).ceil() as usize + 5;
        let half = (n - 1) as f32 * 0.5 * cell;
        let mut data = vec![0.0; n * n];
        data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = f(x as f32 * cell - half, z as f32 * cell - half);
            }
        });
        Self {
            n,
            cell,
            half,
            data,
        }
    }

    /// How far each place is from the line where this map is zero, in metres:
    /// over 0 where the map is. A map that is made of noise has a slope that
    /// changes from place to place, and a wall on it is sheer here and a hill
    /// there.
    pub fn to_line(&self) -> Self {
        let (n, cell) = (self.n, self.cell);
        let far = f32::MAX;
        // The nearest point of the line, in cells.
        let mut near = vec![[far; 2]; n * n];
        let off = |p: [f32; 2], x: usize, z: usize| {
            if p[0] == far {
                return far;
            }
            (p[0] - x as f32).hypot(p[1] - z as f32)
        };
        let take = |i: usize, p: [f32; 2], near: &mut Vec<[f32; 2]>| {
            let (x, z) = (i % n, i / n);
            if off(p, x, z) < off(near[i], x, z) {
                near[i] = p;
            }
        };
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                for (ok, j, way) in [
                    (x + 1 < n, i + 1, [1.0, 0.0]),
                    (z + 1 < n, i + n, [0.0, 1.0]),
                ] {
                    if !ok || (self.data[i] > 0.0) == (self.data[j] > 0.0) {
                        continue;
                    }
                    let t = self.data[i] / (self.data[i] - self.data[j]);
                    let p = [x as f32 + way[0] * t, z as f32 + way[1] * t];
                    take(i, p, &mut near);
                    take(j, p, &mut near);
                }
            }
        }
        // Each cell asks the cells beside it, once from each corner.
        for turn in 0..2 {
            let all: Vec<usize> = if turn == 0 {
                (0..n * n).collect()
            } else {
                (0..n * n).rev().collect()
            };
            for i in all {
                let (x, z) = ((i % n) as i32, (i / n) as i32);
                for (dx, dz) in [
                    (-1, 0),
                    (1, 0),
                    (0, -1),
                    (0, 1),
                    (-1, -1),
                    (1, -1),
                    (-1, 1),
                    (1, 1),
                ] {
                    let (a, b) = (x + dx, z + dz);
                    if a >= 0 && b >= 0 && a < n as i32 && b < n as i32 {
                        let p = near[b as usize * n + a as usize];
                        take(i, p, &mut near);
                    }
                }
            }
        }
        let data = (0..n * n)
            .map(|i| {
                let d = off(near[i], i % n, i / n).min(4.0 * n as f32) * cell;
                if self.data[i] > 0.0 {
                    d
                } else {
                    -d
                }
            })
            .collect();
        Self { data, ..*self }
    }

    /// Reads the map at a place, smooth between the cells.
    #[inline]
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let most = (self.n - 2) as f32;
        let fx = ((x + self.half) / self.cell).clamp(0.0, most + 0.999);
        let fz = ((z + self.half) / self.cell).clamp(0.0, most + 0.999);
        let (ix, iz) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - ix as f32, fz - iz as f32);
        let i = iz * self.n + ix;
        let d = &self.data;
        let top = d[i] + (d[i + 1] - d[i]) * tx;
        let low = d[i + self.n] + (d[i + self.n + 1] - d[i + self.n]) * tx;
        top + (low - top) * tz
    }
}

/// A line on the ground with a height at each point: a river, a valley, a
/// ridge.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub p: Vec<[f32; 2]>,
    /// The way from the start to each point, in metres.
    pub s: Vec<f32>,
    pub y: Vec<f32>,
}

/// The place on a line that is nearest to a point.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    /// How far away it is.
    pub d: f32,
    pub s: f32,
    pub y: f32,
}

impl Line {
    pub fn new(p: Vec<[f32; 2]>) -> Self {
        let mut s = vec![0.0; p.len()];
        for i in 1..p.len() {
            s[i] = s[i - 1] + (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
        }
        let y = vec![0.0; p.len()];
        Self { p, s, y }
    }

    pub fn long_m(&self) -> f32 {
        self.s.last().copied().unwrap_or(0.0)
    }

    /// The point at a way along the line, and the direction there.
    pub fn point(&self, s: f32) -> ([f32; 2], [f32; 2]) {
        let k = self
            .s
            .partition_point(|v| *v <= s)
            .clamp(1, self.s.len() - 1);
        let (a, b) = (self.p[k - 1], self.p[k]);
        let l = (self.s[k] - self.s[k - 1]).max(1e-3);
        let t = ((s - self.s[k - 1]) / l).clamp(0.0, 1.0);
        (
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l],
        )
    }

    /// Sets the heights: from the start down with a slope, with steps at these
    /// ways along the line (way, drop). The end has the height `end_y`.
    pub fn fall(&mut self, end_y: f32, slope: f32, steps: &[(f32, f32)]) {
        for (at, _) in steps {
            // A step is 3 m long: two points more.
            for s in [*at, *at + 3.0] {
                let k = self.s.partition_point(|v| *v <= s);
                if k > 0 && k < self.s.len() && self.s[k - 1] < s {
                    let q = self.point(s).0;
                    self.p.insert(k, q);
                    self.s.insert(k, s);
                    self.y.insert(k, 0.0);
                }
            }
        }
        let long = self.long_m();
        for i in 0..self.s.len() {
            let s = self.s[i];
            let below: f32 = steps.iter().filter(|q| s < q.0 + 1.5).map(|q| q.1).sum();
            self.y[i] = end_y + (long - s) * slope + below;
        }
    }

    #[inline]
    pub fn near(&self, x: f32, z: f32) -> Near {
        let mut best = (f32::MAX, 0usize, 0.0f32);
        for i in 1..self.p.len() {
            let (a, b) = (self.p[i - 1], self.p[i]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (dx * dx + dz * dz).max(1e-6);
            let t = (((x - a[0]) * dx + (z - a[1]) * dz) / l2).clamp(0.0, 1.0);
            let (qx, qz) = (x - a[0] - dx * t, z - a[1] - dz * t);
            let d2 = qx * qx + qz * qz;
            if d2 < best.0 {
                best = (d2, i, t);
            }
        }
        let (d2, i, t) = best;
        if i == 0 {
            return Near {
                d: f32::MAX,
                s: 0.0,
                y: 0.0,
            };
        }
        Near {
            d: d2.sqrt(),
            s: self.s[i - 1] + (self.s[i] - self.s[i - 1]) * t,
            y: self.y[i - 1] + (self.y[i] - self.y[i - 1]) * t,
        }
    }
}

/// How a river winds.
#[derive(Clone, Copy, Debug)]
pub struct Bends {
    /// How far the river turns from its way, in radians: 0.4 is a soft wave,
    /// 1.7 makes loops with thin necks.
    pub turn: f32,
    /// From one bend to the next but one, straight, in metres.
    pub wave_m: f32,
    /// The least room between two parts of the river, in metres.
    pub room_m: f32,
}

/// A river starts and ends this many half widths from the middle: past the
/// corners of the zone.
const ACROSS: f32 = 1.46;

/// A river right through the zone, with bends. The direction of a real river
/// goes like a sine along its way: that gives the round loops.
pub fn river(half: f32, way: [f32; 2], side_m: f32, b: Bends, seed: u32) -> Line {
    const STEP: f32 = 14.0;
    let mut turn = b.turn;
    for _ in 0..7 {
        // How much of the way goes forward.
        let forward = (0..32)
            .map(|k| sin_cos(turn * sin_cos(k as f32 / 32.0 * TAU).0).1)
            .sum::<f32>()
            / 32.0;
        let arc = b.wave_m / forward.max(0.12);
        let mut at = [-half * ACROSS, 0.0f32];
        let mut p = vec![at];
        let mut turns = hash01(0, 7, seed);
        while at[0] < half * ACROSS && p.len() < 1400 {
            let bend = (2.0 * turns).floor() as i32;
            let own = 0.8 + 0.28 * hash01(bend, 3, seed);
            let long = arc * (0.8 + 0.4 * hash01(bend, 4, seed));
            turns += STEP / long;
            let a = turn * own * sin_cos(turns * TAU).0 - (at[1] * 0.0012).clamp(-0.35, 0.35);
            let (s, c) = sin_cos(a);
            at = [at[0] + c * STEP, at[1] + s * STEP];
            p.push(at);
        }
        // No part of the river runs into another part.
        let gap = (b.room_m / STEP) as usize * 2 + 4;
        let meets = (0..p.len()).step_by(3).any(|i| {
            (i + gap..p.len())
                .step_by(3)
                .any(|j| (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]) < b.room_m)
        });
        if meets {
            turn *= 0.92;
            continue;
        }
        let q = p
            .iter()
            .map(|[f, l]| {
                let l = l + side_m;
                [f * way[0] - l * way[1], f * way[1] + l * way[0]]
            })
            .collect();
        return Line::new(q);
    }
    Line::new(vec![
        [-way[0] * half * ACROSS, -way[1] * half * ACROSS],
        [way[0] * half * ACROSS, way[1] * half * ACROSS],
    ])
}

/// The hard and soft beds of the rock. They turn a smooth slope into benches
/// with loose rock and cliffs, at the same heights everywhere in the zone.
#[derive(Clone, Debug)]
pub struct Beds {
    /// The foot of each bed.
    foot: Vec<f32>,
    /// For each bed: the part of its width that is a bench, and the part of its
    /// height that the bench takes.
    shape: Vec<[f32; 2]>,
    /// The way that the beds rise, as a slope along x and z.
    lean: [f32; 2],
}

impl Beds {
    /// `thick` is the mean height of a bed. `cliff` (0 to 1) is how much of its
    /// height is a cliff.
    pub fn new(thick: f32, cliff: f32, lean: [f32; 2], seed: u32) -> Self {
        let (mut foot, mut shape) = (Vec::new(), Vec::new());
        let mut y = -400.0;
        let mut i = 0;
        while y < 1100.0 {
            let u = |k: i32| hash01(i, k, seed ^ 0x0BED_0BED);
            foot.push(y);
            y += thick * (0.55 + 0.9 * u(1));
            let hard = (cliff + 0.35 * (u(2) - 0.5)).clamp(0.05, 0.9);
            shape.push([0.76 + 0.12 * hard, 1.0 - hard]);
            i += 1;
        }
        foot.push(y);
        Self { foot, shape, lean }
    }

    #[inline]
    pub fn cut(&self, h: f32, x: f32, z: f32) -> f32 {
        let lean = x * self.lean[0] + z * self.lean[1];
        let v = h - lean;
        let k = self
            .foot
            .partition_point(|f| *f <= v)
            .clamp(1, self.shape.len());
        let (a, b) = (self.foot[k - 1], self.foot[k]);
        let [wide, low] = self.shape[k - 1];
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        let t = if t < wide {
            t / wide * low
        } else {
            low + (t - wide) / (1.0 - wide) * (1.0 - low)
        };
        a + (b - a) * t + lean
    }
}

/// A height from a distance: straight lines between points.
#[inline]
pub fn profile(points: &[(f32, f32)], d: f32) -> f32 {
    let last = points.len() - 1;
    if d <= points[0].0 {
        return points[0].1;
    }
    for i in 1..=last {
        if d < points[i].0 {
            let (a, b) = (points[i - 1], points[i]);
            return a.1 + (b.1 - a.1) * (d - a.0) / (b.0 - a.0).max(1e-3);
        }
    }
    points[last].1
}

/// The nearest cracks of one set: lines across a coordinate with an uneven
/// space between them.
#[derive(Clone, Copy, Debug)]
pub struct Crack {
    /// The way to the wall of the nearest crack, in metres. Less than 0 is in
    /// the crack.
    pub wall: f32,
    /// The number of the block between two cracks.
    pub block: i32,
    /// The number of the nearest crack.
    pub line: i32,
}

/// `wide` gives the width of a crack from its random number.
#[inline]
pub fn crack(v: f32, space: f32, seed: u32, wide: impl Fn(f32) -> f32) -> Crack {
    let k = (v / space).floor() as i32;
    let at = |i: i32| (i as f32 + 0.5 + 0.62 * (hash01(i, 11, seed) - 0.5)) * space;
    let mut wall = f32::MAX;
    let mut block = k;
    let mut line = k;
    for i in k - 1..=k + 1 {
        let c = at(i);
        let own = (v - c).abs() - 0.5 * wide(hash01(i, 12, seed));
        if own < wall {
            wall = own;
            line = i;
        }
        if v >= c {
            block = i + 1;
        }
    }
    // The block after line i has the number i + 1.
    if v < at(k - 1) {
        block = k - 1;
    }
    Crack { wall, block, line }
}

/// The cell of a net of random polygons that a place is in.
#[derive(Clone, Copy, Debug)]
pub struct Poly {
    /// The number of the cell.
    pub id: (i32, i32),
    /// From the middle of the cell, in cells.
    pub from: [f32; 2],
    /// The way to the nearest edge, in cells.
    pub edge: f32,
}

#[inline]
fn middle(i: i32, j: i32, wild: f32, seed: u32) -> [f32; 2] {
    [
        i as f32 + 0.5 + wild * (hash01(i, j, seed) - 0.5),
        j as f32 + 0.5 + wild * (hash01(i, j, seed ^ 0x5A5A_1234) - 0.5),
    ]
}

/// The net of polygons at a place `(u, v)`, in cells.
#[inline]
pub fn poly(u: f32, v: f32, wild: f32, seed: u32) -> Poly {
    let (iu, iv) = (u.floor() as i32, v.floor() as i32);
    let mut m = [[0.0f32; 2]; 9];
    let mut best = (f32::MAX, 0);
    for (k, c) in m.iter_mut().enumerate() {
        let (i, j) = (iu + (k % 3) as i32 - 1, iv + (k / 3) as i32 - 1);
        *c = middle(i, j, wild, seed);
        let d = (c[0] - u) * (c[0] - u) + (c[1] - v) * (c[1] - v);
        if d < best.0 {
            best = (d, k);
        }
    }
    let k = best.1;
    let own = m[k];
    let mut edge = f32::MAX;
    for (o, c) in m.iter().enumerate() {
        if o != k {
            let (dx, dz) = (c[0] - own[0], c[1] - own[1]);
            let l = dx.hypot(dz).max(1e-4);
            let e = ((0.5 * (c[0] + own[0]) - u) * dx + (0.5 * (c[1] + own[1]) - v) * dz) / l;
            edge = edge.min(e);
        }
    }
    Poly {
        id: (iu + (k % 3) as i32 - 1, iv + (k / 3) as i32 - 1),
        from: [u - own[0], v - own[1]],
        edge,
    }
}

/// Round hills side by side: the highest of the hills at a place, 0 to 1. Three
/// hills meet in a low place that has no way out, and two of them at a pass.
#[inline]
pub fn eggs(u: f32, v: f32, wild: f32, seed: u32) -> (f32, f32) {
    let (iu, iv) = (u.floor() as i32, v.floor() as i32);
    let mut best = (-9.0, 0.0);
    for k in 0..9 {
        let (i, j) = (iu + k % 3 - 1, iv + k / 3 - 1);
        let c = middle(i, j, wild, seed);
        let own = hash01(i, j, seed ^ 0x0E66);
        let t2 = ((c[0] - u) * (c[0] - u) + (c[1] - v) * (c[1] - v)) / 0.68;
        // Steep sides and a round top.
        let h = (0.62 + 0.5 * own) * (1.0 - t2 * (0.55 + 0.45 * t2.min(1.0)));
        if h > best.0 {
            best = (h, own);
        }
    }
    best
}

/// Finds the few round things that are near a place.
#[derive(Clone, Debug)]
pub struct Finder {
    n: usize,
    half: f32,
    lists: Vec<Vec<u16>>,
}

impl Finder {
    const SIDE_M: f32 = 48.0;

    /// `things` gives the middle and the reach of each one.
    pub fn new(half: f32, things: impl Iterator<Item = ([f32; 2], f32)>) -> Self {
        let n = (2.0 * half / Self::SIDE_M).ceil() as usize + 1;
        let mut lists = vec![Vec::new(); n * n];
        for (i, (at, r)) in things.enumerate() {
            let cell = |v: f32| (((v + half) / Self::SIDE_M).max(0.0) as usize).min(n - 1);
            for z in cell(at[1] - r)..=cell(at[1] + r) {
                for x in cell(at[0] - r)..=cell(at[0] + r) {
                    lists[z * n + x].push(i as u16);
                }
            }
        }
        Self { n, half, lists }
    }

    #[inline]
    pub fn near(&self, x: f32, z: f32) -> &[u16] {
        let cell = |v: f32| (((v + self.half) / Self::SIDE_M).max(0.0) as usize).min(self.n - 1);
        &self.lists[cell(z) * self.n + cell(x)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beds_keep_the_order_of_heights() {
        let b = Beds::new(14.0, 0.6, [0.02, -0.01], 5);
        let mut last = f32::MIN;
        for i in 0..4000 {
            let h = b.cut(i as f32 * 0.1, 30.0, -80.0);
            assert!(h >= last - 1e-3 && (h - i as f32 * 0.1).abs() < 22.0);
            last = h;
        }
    }

    #[test]
    fn a_river_goes_through_and_does_not_cross_itself() {
        for seed in 0..40 {
            let b = Bends {
                turn: 1.75,
                wave_m: 480.0,
                room_m: 90.0,
            };
            let mut l = river(1024.0, [0.6, 0.8], 0.0, b, seed);
            l.fall(10.0, 0.01, &[(900.0, 12.0)]);
            assert!(l.y.windows(2).all(|w| w[1] < w[0]), "{seed}");
            let (a, b) = (l.p[0], l.p[l.p.len() - 1]);
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) > 2000.0);
        }
    }

    #[test]
    fn blocks_change_only_in_a_crack() {
        let mut last = crack(-500.0, 30.0, 9, |u| 2.0 + 6.0 * u);
        for i in 1..20_000 {
            let c = crack(-500.0 + i as f32 * 0.05, 30.0, 9, |u| 2.0 + 6.0 * u);
            if c.block != last.block {
                assert!(c.wall < 0.0, "{i}: {}", c.wall);
            }
            last = c;
        }
    }

    #[test]
    fn a_map_knows_how_far_its_line_is() {
        // A circle of 100 m, in a map whose slope is not even.
        let g = Grid::with_cell(300.0, 4.0, |x, z| {
            let r = x.hypot(z) - 100.0;
            r * (1.0 + 0.8 * (x / 50.0).sin())
        });
        let d = g.to_line();
        for (x, z) in [
            (0.0, 0.0),
            (40.0, 30.0),
            (150.0, 0.0),
            (-120.0, 160.0),
            (0.0, -260.0),
        ] {
            let want = f32::hypot(x, z) - 100.0;
            let off = (d.at(x, z) - want).abs();
            assert!(off < 3.0, "{x} {z}: {} for {want}", d.at(x, z));
        }
    }
}

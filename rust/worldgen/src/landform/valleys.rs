//! The net of valleys (2026-12-31).
//!
//! Seen from above, real land is one net: each valley has smaller ones beside
//! it, and each ridge is what two valleys left. The rain made it. Small shapes
//! that lie on a plain, each on its own, never look like that.
//!
//! So the rain works on the land of each landform here, before anything else
//! does. The rule is the usual one for rivers in rock (stream power): a river
//! cuts faster where more rain comes together and where it is steep. The land
//! rises slowly at the same time, so a plain becomes hills. A slope that is
//! steeper than its rock can stand falls down. In layered rock a hard layer
//! stands as a cliff and a soft one lies back as a bench, so tables, steps and
//! falls come from the same rule.
//!
//! The work goes from large to small: squares of 8 m, then 4 m, then 2 m. Only
//! the change goes back on the map, so the fine shape of the land stays.
//!
//! The solver goes up each river from its mouth (Braun and Willett 2013,
//! doi.org/10.1016/j.geomorph.2012.10.008), so a step can be large.

use crate::detmath::{pow, smoothstep};
use crate::drainage;
use crate::geology::{Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::strata::Strata;
use rayon::prelude::*;

/// How much the rain works on a land.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ValleyParams {
    /// How far the land rises while the rivers cut it, in metres. 0 and no
    /// `cut`: the land stays as it was.
    pub rise_m: f32,
    /// How long the rivers cut: 1 makes a clear net, 3 wears the land down.
    pub cut: f32,
    /// A river starts where this much rain comes together, in square metres:
    /// a small number gives many small valleys, a large one a few wide ones.
    pub start_m2: f32,
    /// How much more a large river cuts than a small one, as a power of the rain
    /// area. At 0.45 all of them cut, and the net is even. At 0.8 only the large
    /// ones do: the small ones hang over them, and end in falls.
    pub power: f32,
    /// How wide the flat floor of a valley is: 1 is 35 m to each side of a river
    /// that drains one square kilometre.
    pub floor: f32,
    /// How much the slopes turn into cliffs with level ground between them
    /// (`benches.rs`).
    pub bench: f32,
}

/// The squares of the levels, in samples of the map, and the steps on each.
const LEVELS: [(usize, usize); 3] = [(8, 26), (4, 8), (2, 5)];
/// How fast a river that drains one square kilometre cuts, in metres of its
/// course for each step, at `cut` 1.
const STEP_CUT: f32 = 80.0;
/// How far round a hill the land is compared with it, in squares of 8 m.
const WIDE_SQUARES: usize = 22;
/// A river makes a floor where at least this much rain comes together, in square
/// metres, and the floor rises this much for each metre to the side.
const FLOOR_FROM_M2: f32 = 9000.0;
const FLOOR_RISE: f32 = 0.06;
/// It does not cut a slope that is steeper than this.
const FLOOR_STEP: f32 = 0.9;
/// The creases of the slopes bend by up to about half of this, in metres.
const BEND_M: f32 = 30.0;
/// How far along the edge of the map the rivers look for the lowest one.
const EDGE_BASE_M: f32 = 400.0;
/// A hollow deeper than this keeps its lake, in metres. The rock this far round it
/// is hardly cut, in squares of 8 m.
const LAKE_DEEP_M: f32 = 2.5;
const LAKE_ROUND: usize = 4;

/// How steep the slopes of a rock stand (metres up for each metre), of a hard
/// layer and of a soft one, and how much slower a river cuts the hard one.
pub fn stands(rock: Rock) -> (f32, f32, f32) {
    match rock {
        Rock::Limestone => (3.6, 0.52, 0.35),
        Rock::Marble => (0.6, 0.6, 1.0),
        Rock::Gypsum => (1.4, 0.45, 0.5),
        Rock::Salt => (0.65, 0.65, 1.0),
        Rock::Sandstone => (4.2, 0.45, 0.28),
        Rock::Quartzite => (3.8, 0.55, 0.3),
        Rock::Mudstone => (1.0, 0.42, 0.6),
        Rock::Basalt => (3.4, 0.5, 0.35),
        Rock::Granite => (0.7, 0.7, 1.0),
        Rock::Ironstone => (3.0, 0.45, 0.3),
        Rock::Ice => (0.75, 0.75, 1.0),
    }
}

/// The rock at a height: how steep it stands, and how fast it is cut.
struct Hard<'a> {
    strata: Option<&'a Strata>,
    lean: [f32; 2],
    of: (f32, f32, f32),
    seed: u32,
}

impl Hard<'_> {
    fn at(&self, h: f32, x: f32, z: f32) -> (f32, f32) {
        let (steep, soft, slow) = self.of;
        let Some(s) = self.strata else {
            return (steep, 1.0);
        };
        let v = h - self.lean[0] * x - self.lean[1] * z;
        let i = s.ends().partition_point(|e| *e <= v) as i32;
        // Hard and soft take turns: a cliff, and a slope to walk on under it.
        match hash01(i, 0x5AF7, self.seed) {
            v if v < 0.18 => (0.35 * (steep + soft), 0.7),
            _ if i % 2 == 0 => (steep, slow),
            _ => (soft, 1.25),
        }
    }
}

/// One size of squares.
struct Level {
    n: usize,
    m: f32,
    /// The heights at the start.
    first: Vec<f32>,
    /// The way of the large river that comes in from outside, from there down,
    /// and how much land it drained before, in squares.
    great: (Vec<u32>, f32),
}

impl Level {
    /// Finds the way of the large river in the land at the start: later, small
    /// streams dam its flat floor with what they leave.
    fn lead(&mut self, inflow: Option<([f32; 2], f32)>) {
        let Some((at, area)) = inflow else {
            return;
        };
        let n = self.n;
        let cell = |v: f32| (v / self.m + n as f32 * 0.5).clamp(0.0, n as f32 - 1.0) as usize;
        let mut i = cell(at[1]) * n + cell(at[0]);
        let filled = drainage::fill_basins(&self.first, n, 4e-4 * self.m, None);
        let receiver = drainage::flow(&filled, n).receiver;
        let mut way = vec![i as u32];
        while receiver[i] as usize != i {
            i = receiver[i] as usize;
            way.push(i as u32);
        }
        self.great = (way, area / (self.m * self.m));
    }

    fn world(&self, i: usize) -> (f32, f32) {
        let half = self.n as f32 * 0.5;
        (
            ((i % self.n) as f32 - half) * self.m,
            ((i / self.n) as f32 - half) * self.m,
        )
    }

    /// One step of time.
    fn step(&self, h: &mut [f32], up: &[f32], cut: &[f32], p: &ValleyParams, hard: &Hard) {
        let (n, m) = (self.n, self.m);
        h.iter_mut().zip(up).for_each(|(h, up)| *h += up);
        // The rise is uneven, so a river on a flat floor bends.
        let bend = |i: usize| {
            let (x, z) = self.world(i);
            let v = fbm(x / 60.0, z / 60.0, hard.seed ^ 0xBE, 2, 2.0, 0.6).value;
            m * (4e-4 + 3e-3 * v * v)
        };
        // The large river keeps its way open.
        let (way, more) = &self.great;
        for w in way.windows(2) {
            let (a, b) = (w[0] as usize, w[1] as usize);
            h[b] = h[b].min(h[a] - 4e-4 * m);
        }
        let filled = drainage::fill_with(h, n, bend, None);
        let mut flow = drainage::flow(&filled, n);
        if let Some(&from) = way.first() {
            let mut i = from as usize;
            loop {
                flow.area[i] += more;
                let next = flow.receiver[i] as usize;
                if next == i {
                    break;
                }
                i = next;
            }
        }
        // The rivers, from the mouth up.
        let force: Vec<f32> = flow
            .area
            .par_iter()
            .zip(cut)
            .map(|(a, cut)| {
                let rain = a * m * m;
                // (The square: a slope with hardly any water has no rows of ditches.)
                // On the small squares only the large streams cut: water goes to one of
                // eight squares, so a small one there is a ruler line.
                let small = (8.0 / m).max(1.0);
                let part = rain / (rain + 0.6 * p.start_m2 * small * small);
                cut * pow(rain * 1e-6, p.power) * part * part
            })
            .collect();
        for &i in flow.order.iter().rev() {
            let (i, r) = (i as usize, flow.receiver[i as usize] as usize);
            // No river cuts the floor of a lake.
            if r == i || filled[i] > h[i] + 0.02 {
                continue;
            }
            let far = if i % n == r % n || i / n == r / n {
                m
            } else {
                m * std::f32::consts::SQRT_2
            };
            let (x, z) = self.world(i);
            let f = force[i] * hard.at(h[i], x, z).1 / far;
            let to = (h[i] + f * h[r]) / (1.0 + f);
            h[i] = h[i].min(to);
        }
        // The slopes over them, from low to high. A slope that was as steep at
        // the start may stay.
        // Beside a river the ground is flat: the river moved from side to side.
        let s = n as isize;
        let mut floor: Vec<f32> = flow
            .area
            .par_iter()
            .map(|a| {
                let rain = a * m * m;
                let wide = 0.035 * p.floor * rain.sqrt();
                wide * smoothstep(FLOOR_FROM_M2, 3.0 * FLOOR_FROM_M2, rain)
            })
            .collect();
        let river: Vec<bool> = floor.iter().map(|f| *f > 0.0).collect();
        for &i in flow.order.iter().rev() {
            let i = i as usize;
            let (cx, cz) = ((i % n) as isize, (i / n) as isize);
            if cx == 0 || cz == 0 || cx == s - 1 || cz == s - 1 {
                continue;
            }
            let (x, z) = self.world(i);
            let steep = hard.at(h[i], x, z).0;
            // The rock is not the same everywhere: (smooth, as squares of one
            // value gave rows of small steps on each hill).
            let own = fbm(x / 70.0, z / 70.0, hard.seed ^ 0x51DE, 2, 2.0, 0.5).value;
            let steep = steep * (1.0 + 0.9 * own).clamp(0.55, 1.45);
            let (mut most, mut wide) = (f32::INFINITY, floor[i]);
            for (dx, dz) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
                (-1, -1),
            ] {
                let j = ((cz + dz) * s + cx + dx) as usize;
                if h[j] < h[i] {
                    let far = if dx * dz == 0 {
                        m
                    } else {
                        m * std::f32::consts::SQRT_2
                    };
                    // (Not over a step of the river: that is a fall.)
                    if floor[j] > far && h[i] - h[j] < FLOOR_STEP * far && !river[i] {
                        wide = wide.max(floor[j] - far);
                        most = most.min(h[j] + FLOOR_RISE * far);
                    }
                    most = most.min(h[j] + (steep * far).max(self.first[i] - self.first[j]));
                }
            }
            floor[i] = wide;
            h[i] = h[i].min(most);
        }
        // A stream that goes from corner to corner is a row of holes: the lower one
        // of the two squares beside each step is a part of its bed.
        for &i in &flow.order {
            let (i, r) = (i as usize, flow.receiver[i as usize] as usize);
            let (dx, dz) = (
                (r % n) as isize - (i % n) as isize,
                (r / n) as isize - (i / n) as isize,
            );
            if dx * dz == 0 || flow.area[i] * m * m < 0.3 * p.start_m2 {
                continue;
            }
            let (a, b) = ((i as isize + dx) as usize, (i as isize + dz * s) as usize);
            let low = if h[a] < h[b] { a } else { b };
            h[low] = h[low].min(h[i].max(h[r]) + 0.1 * m);
        }
        // The squares at the edge of the map go down with those beside them,
        // but not under the lowest river near them: all water goes there.
        let near = (EDGE_BASE_M / m) as usize;
        for side in [
            |k: usize, _: usize| k,
            |k, n| n * (n - 1) + k,
            |k, n| k * n,
            |k, n| k * n + n - 1,
        ] {
            let first: Vec<f32> = (0..n).map(|k| self.first[side(k, n)]).collect();
            for k in 0..n {
                let edge = side(k, n);
                let (x, z) = (edge % n, edge / n);
                let inner = z.clamp(1, n - 2) * n + x.clamp(1, n - 2);
                let base = first[k.saturating_sub(near)..(k + near).min(n)]
                    .iter()
                    .fold(f32::MAX, |a, h| a.min(*h));
                let to = self.first[edge] + h[inner] - self.first[inner];
                h[edge] = h[edge].min(to.max(base));
            }
        }
    }
}

/// The mean of the squares round each square, `r` to each side.
fn mean_of(h: &[f32], n: usize, r: usize) -> Vec<f32> {
    let along = |h: &[f32]| -> Vec<f32> {
        // Each row turned to a column, so two calls do both ways.
        let rows: Vec<Vec<f32>> = h
            .par_chunks(n)
            .map(|row| {
                let mut sum: Vec<f64> = vec![0.0; n + 1];
                for (i, v) in row.iter().enumerate() {
                    sum[i + 1] = sum[i] + f64::from(*v);
                }
                (0..n)
                    .map(|i| {
                        let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
                        ((sum[b] - sum[a]) / (b - a) as f64) as f32
                    })
                    .collect()
            })
            .collect();
        (0..n * n).map(|i| rows[i % n][i / n]).collect()
    };
    along(&along(h))
}

/// The height of a place after the rain changed the land round it by `change`: the
/// small shape that the place had (`h`, against the mean `was`) wears away too.
fn worn(h: f32, was: f32, change: f32) -> f32 {
    /// Where the land went down this far, half of its small shape is left.
    const HALF_M: f32 = 5.0;
    let left = HALF_M * HALF_M / (HALF_M * HALF_M + change * change);
    was + (h - was) * left + change
}

/// A small stream that runs across the squares is a row of holes. On gentle ground
/// each square gets the mean with those beside it; a cliff stays as it is.
fn calmed(change: &[f32], h: &[f32], n: usize, m: f32) -> Vec<f32> {
    (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % n, i / n);
            const FAR: usize = 4;
            if x < FAR || z < FAR || x >= n - FAR || z >= n - FAR {
                return change[i];
            }
            // (Read across several squares: the walls of a hole are steep too.)
            let (a, b) = (h[i + FAR] - h[i - FAR], h[i + FAR * n] - h[i - FAR * n]);
            let slope = a.hypot(b) / (2.0 * FAR as f32 * m);
            let part = 1.0 - smoothstep(0.6, 1.0, slope);
            if part <= 0.0 {
                return change[i];
            }
            let row = |j: usize| change[j - 1] + 2.0 * change[j] + change[j + 1];
            let mean = (row(i - n) + 2.0 * row(i) + row(i + n)) / 16.0;
            change[i] + (mean - change[i]) * part
        })
        .collect()
}

/// The means of squares of 2 by 2.
fn half_of(h: &[f32], n: usize) -> Vec<f32> {
    let k = n / 2;
    (0..k * k)
        .into_par_iter()
        .map(|i| {
            let j = (i / k) * 2 * n + (i % k) * 2;
            0.25 * (h[j] + h[j + 1] + h[j + n] + h[j + n + 1])
        })
        .collect()
}

/// A field of `n` by `n` squares, read on a grid `by` times as fine: smooth
/// between the middles of the squares.
fn finer(d: &[f32], n: usize, by: usize) -> Vec<f32> {
    let big = n * by;
    (0..big * big)
        .into_par_iter()
        .map(|i| {
            let part = |c: usize| {
                let v = ((c as f32 + 0.5) / by as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
                let a = (v as usize).min(n - 2);
                (a, v - a as f32)
            };
            let ((x, tx), (z, tz)) = (part(i % big), part(i / big));
            let j = z * n + x;
            let up = d[j] + (d[j + 1] - d[j]) * tx;
            let down = d[j + n] + (d[j + n + 1] - d[j + n]) * tx;
            up + (down - up) * tz
        })
        .collect()
}

/// The large rivers that the rain made.
pub struct Rivers {
    n: usize,
    m: f32,
    /// The squares with a large river.
    at: Vec<(u16, u16)>,
    /// How near each square is to a river of any size: 1 in it, 0 far off.
    near: Vec<f32>,
    /// The way of the large river that comes in from outside (x, z).
    pub way: Vec<[f32; 2]>,
}

/// A river is large where this much rain comes together, in square metres, and
/// a stream from the second number on.
const LARGE_M2: f32 = 160_000.0;
const STREAM_M2: f32 = 18_000.0;

impl Rivers {
    /// How near a place is to a stream or a river: 1 in it, 0 from about 24 m on.
    pub fn near(&self, x: f32, z: f32) -> f32 {
        let part = |w: f32| {
            let v = (w / self.m + self.n as f32 * 0.5 - 0.5).clamp(0.0, self.n as f32 - 1.001);
            (v as usize, v - v.floor())
        };
        let ((x, tx), (z, tz)) = (part(x), part(z));
        let row = |z: usize| {
            let i = z * self.n + x;
            self.near[i] + (self.near[i + 1] - self.near[i]) * tx
        };
        let v = row(z) + (row(z + 1) - row(z)) * tz;
        smoothstep(0.02, 0.3, v)
    }

    /// True if no large river comes nearer than `r` metres to the place.
    pub fn far_from(&self, at: [f32; 2], r: f32) -> bool {
        let half = self.n as f32 * 0.5;
        self.at.iter().all(|&(x, z)| {
            let d = |i: u16, w: f32| (f32::from(i) - half) * self.m - w;
            d(x, at[0]).hypot(d(z, at[1])) > r
        })
    }
}

/// Opens the way of the large river that comes in from outside: one even bed
/// through the sills that the cuts left. Behind each of them it became a lake
/// that kept the water, and the canyon after it was dry.
pub fn open_way(map: &mut HeightMap, way: &[[f32; 2]], half_m: f32) {
    /// A lake deeper than this on the way stays one, in metres.
    const DEEP_M: f32 = 6.0;
    const DOWN: f32 = 6e-4;
    const SIDE: f32 = 0.2;
    /// The bed stops at a wall of rock that is higher than this.
    const WALL_M: f32 = 14.0;
    if way.len() < 9 {
        return;
    }
    // The squares make a zigzag: the bed is the mean of some of them.
    let way: Vec<[f32; 2]> = (0..way.len())
        .map(|k| {
            let r = 16.min(k).min(way.len() - 1 - k);
            let part = &way[k - r..=k + r];
            let sum = part
                .iter()
                .fold([0.0f32; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
            sum.map(|v| v / part.len() as f32)
        })
        .collect();
    let ground: Vec<f32> = way.iter().map(|p| map.sample_world(p[0], p[1])).collect();
    // The water stands this high behind what comes after.
    let mut full = ground.clone();
    for k in (0..full.len() - 1).rev() {
        full[k] = full[k].max(full[k + 1]);
    }
    let mut level = f32::MAX;
    let levels: Vec<f32> = (0..way.len())
        .map(|k| {
            let step = match k {
                0 => 0.0,
                _ => (way[k][0] - way[k - 1][0]).hypot(way[k][1] - way[k - 1][1]),
            };
            level = (level - DOWN * step).min(ground[k].max(full[k] - DEEP_M));
            level
        })
        .collect();
    let (size, m) = (map.size, map.spacing);
    let half = size as f32 * 0.5;
    let world = |v: usize| (v as f32 - half) * m;
    let reach = half_m + 60.0;
    let span = |v: f32| {
        let at = |v: f32| (v / m + half).clamp(0.0, size as f32 - 1.0) as usize;
        at(v - reach)..=at(v + reach)
    };
    for (c, level) in way.iter().zip(&levels).step_by(2) {
        for z in span(c[1]) {
            for x in span(c[0]) {
                let off = (world(x) - c[0]).hypot(world(z) - c[1]) - half_m;
                let to = level + SIDE * off.max(0.0);
                let h = &mut map.data[z * size + x];
                if off < 60.0 && *h < to + WALL_M {
                    *h = h.min(to);
                }
            }
        }
    }
    // Behind the place where it comes in, the bed goes up to the edge of the
    // map: the water does not turn round there.
    let (a, b) = (way[0], way[8]);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(0.1);
    let dir = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    for z in span(a[1]) {
        for x in span(a[0]) {
            let d = [world(x) - a[0], world(z) - a[1]];
            let behind = -(d[0] * dir[0] + d[1] * dir[1]);
            if behind > 0.0 {
                let h = &mut map.data[z * size + x];
                *h = h.max(levels[0] + 0.02 * behind);
            }
        }
    }
}

/// Cuts the net of valleys into a land.
///
/// `sea`: the level of its sea, if the land says it. `inflow`: where a large
/// river comes in, and how much land it drained before, in square metres.
pub fn cut(
    map: &mut HeightMap,
    p: &ValleyParams,
    strata: Option<&Strata>,
    sea: Option<f32>,
    inflow: Option<([f32; 2], f32)>,
    g: &Geology,
) -> Option<Rivers> {
    if p.rise_m <= 0.0 && p.cut <= 0.0 {
        return None;
    }
    let seed = g.seed ^ 0x7A11_E455;
    let hard = Hard {
        strata,
        lean: strata.map_or([0.0; 2], |s| s.lean()),
        of: stands(g.rock),
        seed,
    };
    // The land at each size, from fine to coarse.
    let mut all: Vec<Vec<f32>> = Vec::new();
    let (mut h, mut n, mut size) = (map.data.clone(), map.size, 1);
    while size < LEVELS[0].0 {
        (h, n, size) = (half_of(&h, n), n / 2, size * 2);
        all.push(h.clone());
    }
    // A hill that stands alone stands because its rock has few cracks: the rain
    // hardly cuts it. (Without this a dome became a hill like all others.)
    let big_n = n;
    let coarse = &all[all.len() - 1];
    let wide = mean_of(coarse, n, WIDE_SQUARES);
    // A lake keeps its hollow, and the sea its floor.
    let filled = drainage::fill_basins(coarse, n, 0.0, None);
    let lake: Vec<f32> = coarse
        .iter()
        .zip(&filled)
        .map(|(h, f)| f32::from(f - h > LAKE_DEEP_M || sea.is_some_and(|s| *h < s)))
        .collect();
    let free: Vec<f32> = mean_of(&lake, n, LAKE_ROUND)
        .into_iter()
        .map(|near| 1.0 - smoothstep(0.0, 0.3, near))
        .collect();
    // The low ground stays low, and flat: a wide valley is a good place too.
    let calm: Vec<f32> = (0..n * n)
        .map(|i| free[i] * smoothstep(-14.0, 6.0, coarse[i] - wide[i]))
        .collect();
    let soft: Vec<f32> = (0..n * n)
        .map(|i| {
            let alone = smoothstep(8.0, 45.0, coarse[i] - wide[i]);
            STEP_CUT * p.cut * (1.0 - 0.88 * alone) * (0.12 + 0.88 * free[i])
        })
        .collect();
    let mut change: Vec<f32> = Vec::new();
    let mut change_n = 0;
    let mut before: Vec<f32> = Vec::new();
    let mut way: Vec<[f32; 2]> = Vec::new();
    let total: usize = LEVELS.iter().map(|l| l.1).sum();
    for (size, steps) in LEVELS {
        let first = all.pop().expect("a level for each size");
        let n = map.size / size;
        let mut level = Level {
            n,
            m: map.spacing * size as f32,
            first,
            great: (Vec::new(), 0.0),
        };
        level.lead(inflow);
        way = level
            .great
            .0
            .iter()
            .map(|&i| level.world(i as usize).into())
            .collect();
        let mut h = level.first.clone();
        if change_n > 0 {
            let d = finer(&change, change_n, n / change_n);
            let was = finer(&before, change_n, n / change_n);
            h.par_iter_mut()
                .zip(d.par_iter().zip(&was))
                .for_each(|(h, (d, was))| *h = worn(*h, *was, *d));
        } else {
            // A plain gets the first hollows, so the rain has a way to go.
            h.par_iter_mut().enumerate().for_each(|(i, h)| {
                let (x, z) = level.world(i);
                *h += 3.0 * free[i] * fbm(x / 140.0, z / 140.0, seed, 4, 2.0, 0.6).value;
            });
        }
        // Some parts rise more than others, and some not at all.
        let still = finer(&calm, big_n, n / big_n);
        let up: Vec<f32> = (0..n * n)
            .into_par_iter()
            .map(|i| {
                let (x, z) = level.world(i);
                let v = fbm(x / 760.0, z / 760.0, seed ^ 0x51, 2, 2.0, 0.5).value;
                p.rise_m * smoothstep(-0.45, 0.45, v) * still[i] / total as f32
            })
            .collect();
        let own: Vec<f32> = finer(&soft, big_n, n / big_n);
        for _ in 0..steps {
            level.step(&mut h, &up, &own, p, &hard);
        }
        change = h.iter().zip(&level.first).map(|(a, b)| a - b).collect();
        change = calmed(&change, &h, n, level.m);
        change_n = n;
        before = level.first;
    }
    // Water goes to one of eight squares, so the creases of the slopes are ruler
    // lines. They bend here: the land comes from a place a little beside.
    let mut d = finer(&change, change_n, map.size / change_n);
    let was = finer(&before, change_n, map.size / change_n);
    d.par_iter_mut()
        .zip(map.data.par_iter().zip(&was))
        .for_each(|(d, (h, was))| *d = worn(*h, *was, *d));
    let (size, half) = (map.size, map.size as f32 * 0.5);
    let at = |x: f32, z: f32| {
        let part = |v: f32| {
            let v = v.clamp(0.0, size as f32 - 1.001);
            (v as usize, v - v.floor())
        };
        let ((x, tx), (z, tz)) = (part(x), part(z));
        let i = z * size + x;
        let up = d[i] + (d[i + 1] - d[i]) * tx;
        let down = d[i + size] + (d[i + size + 1] - d[i + size]) * tx;
        up + (down - up) * tz
    };
    let spacing = map.spacing;
    let bend = |x: f32, z: f32| {
        [0xB1, 0xB2].map(|s| BEND_M * fbm(x / 130.0, z / 130.0, seed ^ s, 2, 2.0, 0.4).value)
    };
    map.data.par_iter_mut().enumerate().for_each(|(i, h)| {
        let (x, z) = ((i % size) as f32, (i / size) as f32);
        let [bx, bz] = bend((x - half) * spacing, (z - half) * spacing);
        *h = at(x + bx / spacing, z + bz / spacing);
    });
    for p in &mut way {
        let [bx, bz] = bend(p[0], p[1]);
        *p = [p[0] - bx, p[1] - bz];
    }
    // Where the large rivers run now, in squares of 8 m.
    let (mut h, mut n) = (map.data.clone(), map.size);
    while n > big_n {
        (h, n) = (half_of(&h, n), n / 2);
    }
    let m = map.spacing * LEVELS[0].0 as f32;
    let flow = drainage::flow(&drainage::fill_basins(&h, n, 4e-4 * m, None), n);
    let streams: Vec<f32> = flow
        .area
        .iter()
        .map(|a| f32::from(a * m * m > STREAM_M2))
        .collect();
    let near = mean_of(&streams, n, 1);
    let at = (0..n * n)
        .filter(|&i| flow.area[i] * m * m > LARGE_M2)
        .map(|i| ((i % n) as u16, (i / n) as u16))
        .collect();
    Some(Rivers {
        n,
        m,
        at,
        near,
        way,
    })
}

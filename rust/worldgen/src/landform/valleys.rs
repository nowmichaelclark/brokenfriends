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
}

impl Level {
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
        let filled = drainage::fill_with(h, n, bend, None);
        let flow = drainage::flow(&filled, n);
        // The rivers, from the mouth up.
        let force: Vec<f32> = flow
            .area
            .par_iter()
            .zip(cut)
            .map(|(a, cut)| {
                let rain = a * m * m;
                cut * pow(rain * 1e-6, p.power) * rain / (rain + p.start_m2)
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
        // The squares at the edge of the map go down with those beside them.
        for k in 0..n {
            for (edge, inner) in [(k, n + k), (n * (n - 1) + k, n * (n - 2) + k)]
                .into_iter()
                .chain([(k * n, k * n + 1), (k * n + n - 1, k * n + n - 2)])
            {
                h[edge] = h[edge].min(self.first[edge] + h[inner] - self.first[inner]);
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

/// Cuts the net of valleys into a land.
///
/// `sea`: the level of its sea, if the land says it.
pub fn cut(
    map: &mut HeightMap,
    p: &ValleyParams,
    strata: Option<&Strata>,
    sea: Option<f32>,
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
    let total: usize = LEVELS.iter().map(|l| l.1).sum();
    for (size, steps) in LEVELS {
        let first = all.pop().expect("a level for each size");
        let n = map.size / size;
        let level = Level {
            n,
            m: map.spacing * size as f32,
            first,
        };
        let mut h = level.first.clone();
        if change_n > 0 {
            let d = finer(&change, change_n, n / change_n);
            h.iter_mut().zip(&d).for_each(|(h, d)| *h += d);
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
        change_n = n;
    }
    let d = finer(&change, change_n, map.size / change_n);
    map.data.par_iter_mut().zip(&d).for_each(|(h, d)| *h += d);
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
    Some(Rivers { n, m, at, near })
}

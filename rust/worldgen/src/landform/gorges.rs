//! Rock terraces beside the rivers (2027-01-02).
//!
//! A river makes a wide valley while the land stands still. Then the land comes up
//! (or the sea goes down), and the river cuts a narrow gorge in the floor of its
//! own valley. The old floor stays on both sides as a flat terrace of rock, high
//! over the water. Where that happened twice there are two of them.
//!
//! Here the water is made before this step, and it does not move. So the floor of
//! the valley comes up beside it, as far as the sides of the valley hold it: a
//! river on a plain gets no walls. In some parts of its way the gorge is open, and
//! the bear walks down to the water there.

use crate::detmath::smoothstep;
use crate::geology::Geology;
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::water::{Water, WaterKind};
use rayon::prelude::*;

/// A terrace is not wider than this on each side, in metres.
const REACH_M: f32 = 76.0;
/// The water keeps a bank of this width, in metres.
const BANK_M: f32 = 2.6;
/// No terrace this near to a lake, and a full one from the second number.
const CALM_M: (f32, f32) = (14.0, 44.0);
/// The same for a fall: a gorge starts at the foot of the fall that made it.
const FALL_M: (f32, f32) = (9.0, 24.0);

/// A wall over this height has a ledge in it, in metres.
const LEDGE_OVER_M: f32 = 7.0;

/// The nearest sample of a set for each sample, and how far it is in samples.
struct Near {
    from: Vec<u32>,
    far: Vec<f32>,
}

/// Looks for the nearest sample of a set, up to `most` samples away.
fn near(n: usize, set: impl Fn(usize) -> bool, most: f32) -> Near {
    let mut from: Vec<u32> = (0..n * n)
        .map(|i| if set(i) { i as u32 } else { u32::MAX })
        .collect();
    let off = |i: usize, s: u32| -> f32 {
        let s = s as usize;
        let (dx, dz) = (
            (i % n) as f32 - (s % n) as f32,
            (i / n) as f32 - (s / n) as f32,
        );
        dx.hypot(dz)
    };
    let mut far: Vec<f32> = from
        .iter()
        .map(|s| if *s == u32::MAX { f32::MAX } else { 0.0 })
        .collect();
    let n_i = n as isize;
    let mut look = |i: usize, steps: [(isize, isize); 4]| {
        let (x, z) = ((i % n) as isize, (i / n) as isize);
        for (dx, dz) in steps {
            let (a, b) = (x + dx, z + dz);
            if a < 0 || b < 0 || a >= n_i || b >= n_i {
                continue;
            }
            let s = from[(b * n_i + a) as usize];
            if s == u32::MAX {
                continue;
            }
            let d = off(i, s);
            if d < far[i] && d <= most {
                (far[i], from[i]) = (d, s);
            }
        }
    };
    for _ in 0..2 {
        for i in 0..n * n {
            look(i, [(-1, 0), (0, -1), (-1, -1), (1, -1)]);
        }
        for i in (0..n * n).rev() {
            look(i, [(1, 0), (0, 1), (1, 1), (-1, 1)]);
        }
    }
    Near { from, far }
}

/// Puts a terrace on both sides of the rivers of a zone. Gives how much of the
/// ground came up at the most, in metres.
pub fn terrace(map: &mut HeightMap, water: &Water, geo: &Geology, bare: &mut [u8]) -> f32 {
    let seed = geo.seed ^ 0x60F6;
    let u = |k: i32| hash01(k, 17, seed);
    let (n, m) = (map.size, map.spacing);
    if water.owner.len() != n * n || u(1) > 0.72 {
        return 0.0;
    }
    let half = n as f32 / 2.0;
    let river = |i: usize| {
        let o = water.owner[i];
        o != 0 && water.bodies[o as usize - 1].kind == WaterKind::River
    };
    let mut falls = vec![false; n * n];
    for q in water.falls.iter().flat_map(|f| &f.path) {
        let (x, z) = (q[0] / m + half, q[2] / m + half);
        if x >= 0.0 && z >= 0.0 && (x as usize) < n && (z as usize) < n {
            falls[z as usize * n + x as usize] = true;
        }
    }
    let lake = |i: usize| water.owner[i] != 0 && !river(i);
    let calm = near(n, lake, CALM_M.1 / m + 1.0);
    let fall = near(n, |i| falls[i], FALL_M.1 / m + 1.0);
    let rivers = near(n, river, REACH_M / m);
    // The shore is a stair of samples: the walls follow a smooth line beside it.
    let far = soft(n, &rivers.far, |i| rivers.from[i] != u32::MAX);
    // The heights of the two terraces over the water, and how far back the second
    // one stands. Where the land came up fast, the gorge is deep.
    let deep = if u(6) < 0.5 { 2.0 + 0.9 * u(7) } else { 1.0 };
    let first = (2.4 + 4.0 * u(2)) * deep;
    let second = (3.5 + 6.5 * u(3)) * deep;
    let two = u(4) < 0.6;
    if std::env::var("GG").is_ok() {
        eprintln!(
            "gorge: deep {deep:.1} first {first:.1} second {second:.1} two {two} back {back:.0}",
            back = 13.0 + 15.0 * u(5)
        );
    }
    let back = 13.0 + 15.0 * u(5);
    let old = &map.data;
    let at = |x: f32, z: f32| {
        let (a, b) = (x.round().max(0.0) as usize, z.round().max(0.0) as usize);
        old[b.min(n - 1) * n + a.min(n - 1)]
    };
    let rise: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % n, i / n);
            let s = rivers.from[i];
            if s == u32::MAX || water.owner[i] != 0 || rivers.far[i] * m < BANK_M {
                return 0.0;
            }
            let Some(level) = water.level_at_sample(s as usize % n, s as usize / n) else {
                return 0.0;
            };
            // Ground far under the water is at the foot of a fall, on another level.
            if old[i] < level - 1.0 {
                return 0.0;
            }
            let d = far[i] * m;
            let quiet = smoothstep(CALM_M.0, CALM_M.1, calm.far[i].min(1.0e4) * m)
                * smoothstep(FALL_M.0, FALL_M.1, fall.far[i].min(1.0e4) * m);
            let (wx, wz) = ((x as f32 - half) * m, (z as f32 - half) * m);
            let wave = |far: f32, k: u32| fbm(wx / far, wz / far, seed ^ k, 2, 2.0, 0.5).value;
            // The gorge opens here and there.
            let shut = quiet * smoothstep(-0.2, -0.02, wave(95.0, 3));
            if shut <= 0.0 {
                return 0.0;
            }
            let bend = wave(23.0, 5);
            // A cliff that is round at its top.
            let cliff = |from: f32, high: f32| {
                let t = ((d - from) / (2.6 * high).sqrt()).clamp(0.0, 1.0);
                high * t * (2.0 - t)
            };
            // A high one has a ledge in it, wide here and gone there: a way along
            // the gorge, and a place to rest on a climb.
            let wall = |from: f32, high: f32| {
                if high < LEDGE_OVER_M {
                    return cliff(from, high);
                }
                let low = high * (0.45 + 0.25 * wave(41.0, 11));
                let wide = (1.0 + 9.0 * wave(31.0, 13)).clamp(0.0, 5.0);
                cliff(from, low) + cliff(from + (2.6 * low).sqrt() + wide, high - low)
            };
            let mut high = wall(BANK_M + 2.5 * (0.4 + bend).max(0.0), first * shut);
            if two {
                high += wall(back * (1.0 + 0.8 * bend), second * shut);
            }
            // The sides of the valley hold it: the ground farther out.
            let (sx, sz) = ((s as usize % n) as f32, (s as usize / n) as f32);
            let l = (rivers.far[i] * m).max(1e-3);
            let (dx, dz) = ((x as f32 - sx) * m / l, (z as f32 - sz) * m / l);
            let out = |o: f32| at(x as f32 + dx * o / m, z as f32 + dz * o / m);
            let side = out(22.0).max(out(40.0)).max(out(60.0));
            // (A deep one also goes through a low back of rock that it lifted itself.)
            let held = if deep > 1.0 { side + 0.45 * high } else { side };
            let top = (level + high + 0.6 * wave(19.0, 7)).min(held);
            // It thins out at the end of its reach.
            (top - old[i]).max(0.0) * (1.0 - smoothstep(0.7 * REACH_M, REACH_M, d))
        })
        .collect();
    let dry = |i: usize| water.owner[i] == 0 && rivers.far[i] * m >= BANK_M;
    let rise = soft(n, &soft(n, &rise, dry), dry);
    let mut most = 0.0f32;
    for (i, up) in rise.iter().enumerate().filter(|(_, up)| **up > 0.05) {
        map.data[i] += up;
        most = most.max(*up);
        if let Some(b) = bare.get_mut(i) {
            *b = (*b).max((255.0 * smoothstep(0.3, 1.5, *up)) as u8);
        }
    }
    most
}

/// The mean of each sample with its neighbours, for the samples of a set.
fn soft(n: usize, v: &[f32], set: impl Fn(usize) -> bool + Sync) -> Vec<f32> {
    (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % n, i / n);
            if !set(i) || x == 0 || z == 0 || x + 1 == n || z + 1 == n {
                return v[i];
            }
            let side = [i - 1, i + 1, i - n, i + n];
            let corner = [i - n - 1, i - n + 1, i + n - 1, i + n + 1];
            if side.iter().chain(&corner).any(|&j| v[j] == f32::MAX) {
                return v[i];
            }
            let sum = |a: [usize; 4]| a.iter().map(|&j| v[j]).sum::<f32>();
            0.25 * v[i] + 0.125 * sum(side) + 0.0625 * sum(corner)
        })
        .collect()
}

/// Takes the points off the ground. A single sample that stands over all its
/// neighbours was a pyramid with four flat sides, and no rock looks like that.
pub fn blunt(map: &mut HeightMap, water: &Water) {
    /// A point may stand over the mean of its neighbours by this much, in metres.
    const TIP_M: f32 = 0.5;
    let n = map.size;
    if water.owner.len() != n * n {
        return;
    }
    for _ in 0..2 {
        let old = map.data.clone();
        map.data
            .par_chunks_mut(n)
            .enumerate()
            .filter(|(z, _)| *z > 0 && z + 1 < n)
            .for_each(|(z, row)| {
                for (x, h) in row.iter_mut().enumerate().take(n - 1).skip(1) {
                    let i = z * n + x;
                    let side = [i - 1, i + 1, i - n, i + n];
                    let mean = side.iter().map(|&j| old[j]).sum::<f32>() * 0.25;
                    if *h - mean <= TIP_M || water.owner[i] != 0 {
                        continue;
                    }
                    let corner = [i - n - 1, i - n + 1, i + n - 1, i + n + 1];
                    let most = side
                        .iter()
                        .chain(&corner)
                        .map(|&j| old[j])
                        .fold(f32::MIN, f32::max);
                    if *h > most {
                        *h = most.max(mean + TIP_M);
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blunt_takes_only_the_points() {
        let n = 16;
        let mut map = HeightMap {
            size: n,
            spacing: 2.0,
            data: (0..n * n).map(|i| (i % n) as f32).collect(),
        };
        let slope = map.data.clone();
        let water = Water {
            size: n,
            owner: vec![0; n * n],
            ..Water::default()
        };
        blunt(&mut map, &water);
        assert!(map.data == slope, "a slope has no points");
        map.data[7 * n + 7] += 9.0;
        blunt(&mut map, &water);
        let over = map.data[7 * n + 7] - slope[7 * n + 7];
        assert!(
            (0.0..=1.1).contains(&over),
            "the point stands {over} m over"
        );
    }
}

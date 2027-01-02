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
/// No terrace this near to a lake or a fall, and a full one from the second number.
const CALM_M: (f32, f32) = (14.0, 44.0);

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
    let calm = near(
        n,
        |i| falls[i] || water.owner[i] != 0 && !river(i),
        CALM_M.1 / m + 1.0,
    );
    let rivers = near(n, river, REACH_M / m);
    // The heights of the two terraces over the water, and how far back the second
    // one stands.
    let first = 2.6 + 4.4 * u(2);
    let second = first + 4.0 + 7.0 * u(3);
    let two = u(4) < 0.6;
    let back = 12.0 + 14.0 * u(5);
    let old = map.data.clone();
    let at = |x: f32, z: f32| {
        let (a, b) = (x.round().max(0.0) as usize, z.round().max(0.0) as usize);
        old[b.min(n - 1) * n + a.min(n - 1)]
    };
    let rows = map.data.par_chunks_mut(n).zip(bare.par_chunks_mut(n));
    rows.enumerate()
        .map(|(z, (row, bare))| {
            let mut most = 0.0f32;
            for (x, h) in row.iter_mut().enumerate() {
                let i = z * n + x;
                let s = rivers.from[i];
                if s == u32::MAX || water.owner[i] != 0 {
                    continue;
                }
                let d = rivers.far[i] * m;
                if d < BANK_M {
                    continue;
                }
                let Some(level) = water.level_at_sample(s as usize % n, s as usize / n) else {
                    continue;
                };
                let quiet = smoothstep(CALM_M.0, CALM_M.1, calm.far[i].min(1.0e4) * m);
                let (wx, wz) = ((x as f32 - half) * m, (z as f32 - half) * m);
                // The gorge opens here and there.
                let shut = fbm(wx / 95.0, wz / 95.0, seed ^ 3, 2, 2.0, 0.5).value;
                let shut = quiet * smoothstep(-0.2, -0.06, shut);
                if shut <= 0.0 {
                    continue;
                }
                // Its edge breaks along the joints of the rock.
                let block = |v: f32| (v / 5.5).floor() as i32;
                let (a, b) = (
                    wx * geo.joints[0][0] + wz * geo.joints[0][1],
                    wx * geo.joints[1][0] + wz * geo.joints[1][1],
                );
                let rough = hash01(block(a), block(b), seed ^ 5);
                let edge = BANK_M + 3.2 * rough * rough;
                if d < edge {
                    continue;
                }
                let high = if two && d > back + 9.0 * rough {
                    second
                } else {
                    first
                };
                // The sides of the valley hold it: the ground farther out.
                let (sx, sz) = ((s as usize % n) as f32, (s as usize / n) as f32);
                let (dx, dz) = ((x as f32 - sx) * m / d, (z as f32 - sz) * m / d);
                let out = |o: f32| at(x as f32 + dx * o / m, z as f32 + dz * o / m);
                let side = out(22.0).max(out(40.0)).max(out(60.0));
                let worn = 0.5 * fbm(wx / 19.0, wz / 19.0, seed ^ 7, 2, 2.0, 0.5).value;
                let top = (level + high * shut + worn).min(side);
                // It thins out at the end of its reach.
                let up = (top - *h) * (1.0 - smoothstep(0.75 * REACH_M, REACH_M, d));
                if up > 0.05 {
                    *h += up;
                    most = most.max(up);
                    bare[x] = bare[x].max((255.0 * smoothstep(0.3, 1.5, up)) as u8);
                }
            }
            most
        })
        .reduce(|| 0.0, f32::max)
}

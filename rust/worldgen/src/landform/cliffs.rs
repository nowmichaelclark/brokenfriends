//! Joints and ledges on the cliffs, and gullies on the slopes (2026-12-27).
//!
//! The bands of a cliff were only paint on a smooth wall. In real rock a hard
//! layer keeps a ledge on its top, because the soft layer over it went back.
//! So here the wall over some layers steps back, and the ledge has the same
//! height as the band. A long smooth slope gets runnels and low steps of rock.

use crate::detmath::{exp, smoothstep};
use crate::erosion_filter::{erosion_filter, ErosionParams};
use crate::geology::Geology;
use crate::heightmap::HeightMap;
use crate::noise::{fbm, hash01};
use crate::strata::Strata;
use crate::water::Water;
use rayon::prelude::*;

/// The widest ledge, in metres.
const WIDE_M: f32 = 6.5;
/// A wall gets a ledge from this slope on (rise by run).
const STEEP: f32 = 1.5;
/// The wall goes on for this much over a ledge at least, in metres.
const OVER_M: f32 = 2.2;
/// A ledge rises this much toward the wall for each metre.
const RISE: f32 = 0.16;
/// Two ledges are this far from each other in height at least, in metres.
const APART_M: f32 = 6.5;

/// The heights of the ledges, from low to high, each with its number.
fn shelves(strata: Option<&Strata>, geo: &Geology, (low, high): (f32, f32)) -> Vec<(f32, i32)> {
    let u = |i: i32, s: i32| hash01(i, 0x1ED6 + s, geo.seed);
    let mut all: Vec<f32> = match strata {
        Some(s) => s.ends().to_vec(),
        // Rock with no layers opens in sheets, far from each other.
        None => (0..200)
            .scan(low, |h, i| {
                *h += 30.0 + 50.0 * u(i, 0);
                Some(*h)
            })
            .collect(),
    };
    all.retain(|h| *h > low && *h < high);
    // A thick layer has weak beds in it.
    let mut out: Vec<(f32, i32)> = Vec::new();
    let mut last = low;
    all.push(high);
    for (i, h) in all.into_iter().enumerate() {
        let i = i as i32;
        let parts = match strata {
            Some(_) => ((h - last) / (15.0 + 14.0 * u(i, 1))).floor().max(1.0),
            None => 1.0,
        };
        for k in 1..=parts as i32 {
            let at = last + (h - last) * (k as f32 - 0.3 * u(i * 16 + k, 2)) / parts;
            if out.last().is_none_or(|o| at - o.0 > APART_M) {
                out.push((at, i * 16 + k));
            }
        }
        last = h;
    }
    out
}

/// Cuts the ledges in the walls of a land.
pub fn ledges(map: &mut HeightMap, strata: Option<&Strata>, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let lean = strata.map_or([0.0; 2], |s| s.lean());
    let seed = geo.seed;
    let all = shelves(strata, geo, map.min_max());
    let r = (WIDE_M / m).ceil() as isize;
    let world = |i: usize| (i as f32 - half) * m;
    // From the lowest ledge up: the wall over a ledge goes back, and the next
    // ledge starts from there.
    for (base, number) in all {
        // How wide it is along the wall: it ends, and starts again.
        let own = 0.55 + 0.75 * hash01(number, 0x1ED0, seed);
        let wide = |x: f32, z: f32| {
            let long = fbm(x / 75.0, z / 75.0, seed ^ number as u32, 2, 2.0, 0.5).value;
            let short = fbm(x / 13.0, z / 13.0, seed ^ 0x1ED7, 2, 2.0, 0.5).value;
            (WIDE_M * (own * (0.45 + 1.5 * long) + 0.35 * short)).min(WIDE_M)
        };
        let old = &map.data;
        // The ground under the ledge that has a wall right beside it.
        let feet: Vec<(usize, f32)> = (1..n - 1)
            .into_par_iter()
            .flat_map_iter(|z| {
                let wz = world(z);
                (1..n - 1).filter_map(move |x| {
                    let i = z * n + x;
                    let wx = world(x);
                    let top = base + lean[0] * wx + lean[1] * wz;
                    let h = old[i];
                    if h > top || h < top - 14.0 {
                        return None;
                    }
                    let up = old[i - 1].max(old[i + 1]).max(old[i - n]).max(old[i + n]);
                    (up > top && up - h > STEEP * m).then_some((i, top))
                })
            })
            .map(|(i, top)| (i, top))
            .collect();
        if feet.is_empty() {
            continue;
        }
        // The lowest that each sample near them may be, by the distance.
        let mut to: std::collections::BTreeMap<usize, f32> = std::collections::BTreeMap::new();
        for &(i, top) in &feet {
            let (x, z) = ((i % n) as isize, (i / n) as isize);
            let w = wide(world(i % n), world(i / n));
            if w < 1.2 {
                continue;
            }
            for dz in -r..=r {
                for dx in -r..=r {
                    let d = ((dx * dx + dz * dz) as f32).sqrt() * m;
                    let (xx, zz) = (x + dx, z + dz);
                    if d > w || xx < 1 || zz < 1 || xx + 1 >= n as isize || zz + 1 >= n as isize {
                        continue;
                    }
                    let j = zz as usize * n + xx as usize;
                    let h = top + RISE * d;
                    if map.data[j] > h + 0.05 {
                        let e = to.entry(j).or_insert(f32::MAX);
                        *e = e.min(h);
                    }
                }
            }
        }
        // Only where the wall goes on over it: a low lip stays.
        let keep: Vec<(usize, f32)> = to
            .iter()
            .filter(|&(&j, &h)| {
                let (x, z) = (j % n, j / n);
                let k = 4usize;
                let far = |a: usize, b: usize| map.data[b.min(n - 1) * n + a.min(n - 1)];
                let most = far(x + k, z)
                    .max(far(x.saturating_sub(k), z))
                    .max(far(x, z + k))
                    .max(far(x, z.saturating_sub(k)));
                most > h + OVER_M
            })
            .map(|(&j, &h)| (j, h))
            .collect();
        for (j, h) in keep {
            map.data[j] = map.data[j].min(h);
        }
    }
}

/// Breaks the walls along their upright joints: some blocks fell out, so the
/// wall has bays, chimneys and buttresses. A block only goes back, never out.
pub fn joints(map: &mut HeightMap, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x1019;
    let old = map.data.clone();
    let r = (3.0 / m).round().max(1.0) as usize;
    let edge = r + 10;
    // How far the bays and the chimneys go into the wall.
    let bay_m = 3.0 + 5.0 * hash01(1, 0x1019, seed);
    let chimney_m = 1.5 + 2.5 * hash01(2, 0x1019, seed);
    let (bay_long, chimney_long) = (
        34.0 + 40.0 * hash01(3, 0x1019, seed),
        9.0 + 7.0 * hash01(4, 0x1019, seed),
    );
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        if z < edge || z + edge >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate().take(n - edge).skip(edge) {
            let i = z * n + x;
            let run = 2.0 * r as f32 * m;
            let (gx, gz) = (
                (old[i + r] - old[i - r]) / run,
                (old[i + r * n] - old[i - r * n]) / run,
            );
            let slope = gx.hypot(gz);
            // Only on a real wall: on each hillside the bays hid its big shape.
            let on = smoothstep(1.3, 2.0, slope);
            if on <= 0.0 {
                continue;
            }
            let wx = (x as f32 - half) * m;
            let part = |long: f32, s: u32, low: f32, high: f32| {
                smoothstep(
                    low,
                    high,
                    fbm(wx / long, wz / long, seed ^ s, 2, 2.0, 0.5).value,
                )
            };
            let back = on
                * (bay_m * part(bay_long, 1, 0.0, 0.16)
                    + chimney_m * part(chimney_long, 2, 0.06, 0.26));
            let to = (
                x as f32 - gx / slope * back / m,
                z as f32 - gz / slope * back / m,
            );
            let (x0, z0) = (to.0.floor(), to.1.floor());
            let (fx, fz) = (to.0 - x0, to.1 - z0);
            let j = z0 as usize * n + x0 as usize;
            let v = (old[j] * (1.0 - fx) + old[j + 1] * fx) * (1.0 - fz)
                + (old[j + n] * (1.0 - fx) + old[j + n + 1] * fx) * fz;
            *h = h.min(v);
        }
    });
}

/// Gives the long slopes runnels that go down with them, and low steps of rock
/// on gentle ground.
pub fn runnels(map: &mut HeightMap, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x2E11;
    let old = map.data.clone();
    let r = (5.0 / m).round().max(1.0) as usize;
    let params = ErosionParams {
        strength: 0.08,
        ..ErosionParams::default()
    };
    const LONG_M: f32 = 150.0;
    const STEP_M: f32 = 1.3;
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        if z < r || z + r >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate().take(n - r).skip(r) {
            let i = z * n + x;
            let run = 2.0 * r as f32 * m;
            let s = (
                (old[i + r] - old[i - r]) / run,
                (old[i + r * n] - old[i - r * n]) / run,
            );
            let slope = s.0.hypot(s.1);
            // Not on a flat, and not on a wall.
            let on = smoothstep(0.16, 0.4, slope) * (1.0 - smoothstep(1.3, 2.0, slope));
            let wx = (x as f32 - half) * m;
            if on > 0.0 {
                let e = erosion_filter((wx / LONG_M, wz / LONG_M), s, 0.0, &params, seed);
                *h += (e.height * LONG_M * on).clamp(-4.0, 3.0);
            }
            // Outcrops: the ground goes up in low steps where rock shows.
            let gentle = smoothstep(0.05, 0.12, slope) * (1.0 - smoothstep(0.45, 0.8, slope));
            if gentle > 0.0 {
                let bare = fbm(wx / 62.0, wz / 62.0, seed ^ 5, 3, 2.0, 0.5).value;
                let part = gentle * smoothstep(0.04, 0.16, bare);
                if part > 0.0 {
                    let wave = 0.8 * fbm(wx / 21.0, wz / 21.0, seed ^ 6, 2, 2.0, 0.5).value;
                    let v = *h / STEP_M + wave;
                    let t = v - v.floor();
                    let stair = smoothstep(0.62, 1.0, t);
                    *h += (stair - t) * STEP_M * part * (1.0 - 0.6 * exp(-slope * 9.0));
                }
            }
        }
    });
}

/// How far from water the ground starts to change, and where it does so fully.
const DRY_M: (f32, f32) = (5.0, 13.0);

/// The most rock that comes on the ground, in metres.
const MOST_M: f32 = 7.0;

/// How far each sample is from water, in metres, up to `most`.
pub(super) fn to_water(water: &Water, n: usize, m: f32, most: f32) -> Vec<f32> {
    let mut d: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|i| match water.owner.get(i) {
            Some(o) if *o != 0 => 0.0,
            _ => most,
        })
        .collect();
    // The face of a fall has no wet samples, but its sheet lies there.
    let half = n as f32 / 2.0;
    for c in water.falls.iter().flat_map(|f| &f.course.pts) {
        let r = c.half + c.pool + 3.0;
        let at = |v: f32| (v / m + half).clamp(0.0, n as f32 - 1.0) as usize;
        for z in at(c.z - r)..=at(c.z + r) {
            for x in at(c.x - r)..=at(c.x + r) {
                let (dx, dz) = ((x as f32 - half) * m - c.x, (z as f32 - half) * m - c.z);
                if dx.hypot(dz) < r {
                    d[z * n + x] = 0.0;
                }
            }
        }
    }
    let (a, b) = (m, m * std::f32::consts::SQRT_2);
    for z in 1..n {
        for x in 1..n - 1 {
            let i = z * n + x;
            let near = (d[i - 1] + a)
                .min(d[i - n] + a)
                .min((d[i - n - 1] + b).min(d[i - n + 1] + b));
            d[i] = d[i].min(near);
        }
    }
    for z in (0..n - 1).rev() {
        for x in (1..n - 1).rev() {
            let i = z * n + x;
            let near = (d[i + 1] + a)
                .min(d[i + n] + a)
                .min((d[i + n - 1] + b).min(d[i + n + 1] + b));
            d[i] = d[i].min(near);
        }
    }
    d
}

/// The lowest value within `r` samples along the rows and the columns.
fn lowest(v: &[f32], n: usize, r: usize) -> Vec<f32> {
    let along = |v: &[f32]| -> Vec<f32> {
        let mut out = vec![0.0f32; n * n];
        out.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            let line = &v[z * n..(z + 1) * n];
            // The numbers of the samples that can still be the lowest.
            let mut best = std::collections::VecDeque::with_capacity(2 * r + 2);
            for x in 0..n + r {
                if x < n {
                    while best.back().is_some_and(|b: &usize| line[*b] >= line[x]) {
                        best.pop_back();
                    }
                    best.push_back(x);
                }
                if x >= r {
                    let at = x - r;
                    while best.front().is_some_and(|b| *b + r < at) {
                        best.pop_front();
                    }
                    row[at] = line[best[0]];
                }
            }
        });
        out
    };
    let turned = |v: &[f32]| -> Vec<f32> {
        (0..n * n)
            .into_par_iter()
            .map(|i| v[(i % n) * n + i / n])
            .collect()
    };
    turned(&along(&turned(&along(v))))
}

/// Where two blocks of new rock meet at a corner, there was a point: no new
/// sample is much higher than both neighbours across from each other. `old` is
/// the ground with no new rock.
fn no_points(map: &mut HeightMap, old: &[f32]) {
    let (n, m) = (map.size, map.spacing);
    let changed: Vec<usize> = (n + 1..n * n - n - 1)
        .into_par_iter()
        .filter(|i| map.data[*i] > old[*i])
        .collect();
    for _ in 0..4 {
        let y = &map.data;
        let lower: Vec<(usize, f32)> = changed
            .par_iter()
            .filter_map(|&i| {
                let over = |k: usize| y[i - k].max(y[i + k]);
                let most = over(1).min(over(n)).min(over(n + 1)).min(over(n - 1)) + 0.5 * m;
                (y[i] > most).then(|| (i, most.max(old[i])))
            })
            .collect();
        for (i, to) in lower {
            map.data[i] = to;
        }
    }
}

/// Rock falls from a wall and lies at its foot. Under the clefts of the wall it
/// makes cones that go up a part of the wall, with bare wall between them: ways
/// up to the first ledge. This only adds rock and stays off the water.
pub fn talus(map: &mut HeightMap, water: &Water, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x7A15;
    let u = |i: i32| hash01(i, 0x7A15, seed);
    /// The foot of a wall is this near, and a cone is this high at most, in
    /// metres.
    const NEAR_M: f32 = 14.0;
    const TALL_M: f32 = 19.0;
    /// Where the ground is this far under the foot of the wall, the cone ends.
    const EDGE_M: f32 = 4.0;
    let old = map.data.clone();
    let foot = lowest(&old, n, (NEAR_M / m).round().max(1.0) as usize);
    let wet = to_water(water, n, m, DRY_M.1 + 2.0);
    // A cone lies at the angle where loose blocks stop.
    let rest = 0.62 + 0.16 * u(1);
    // How far apart the clefts are, and how much rock came down.
    let (long, much) = (26.0 + 34.0 * u(2), -0.1 + 0.2 * u(3));
    let mut top: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % n, i / n);
            if x < 2 || z < 2 || x + 2 >= n || z + 2 >= n {
                return f32::MIN;
            }
            let run = 2.0 * m;
            let slope = ((old[i + 1] - old[i - 1]) / run).hypot((old[i + n] - old[i - n]) / run);
            let up = old[i] - foot[i];
            if slope < 1.6 || up < 5.0 {
                return f32::MIN;
            }
            let (wx, wz) = ((x as f32 - half) * m, (z as f32 - half) * m);
            let cleft = fbm(wx / long, wz / long, seed, 2, 2.0, 0.5).value + much;
            // Only the wall that the cone can reach holds it.
            let tall = TALL_M * smoothstep(-0.02, 0.4, cleft);
            if tall < 1.0 || up < tall {
                return f32::MIN;
            }
            foot[i] + tall
        })
        .collect();
    // A cone goes out from its wall until it meets the ground. It does not go on
    // over the edge of a bench: `base` is the foot of the wall that it comes from.
    let mut base = foot;
    let (a, b) = (rest * m, rest * m * std::f32::consts::SQRT_2);
    let mut take = |i: usize, from: [(usize, f32); 4]| {
        for (j, less) in from {
            let to = top[j] - less;
            if to > top[i] && old[i] > base[j] - EDGE_M && to > old[i] - TALL_M {
                top[i] = to;
                base[i] = base[j];
            }
        }
    };
    for z in 1..n - 1 {
        for x in 1..n - 1 {
            let i = z * n + x;
            take(i, [(i - 1, a), (i - n, a), (i - n - 1, b), (i - n + 1, b)]);
        }
    }
    for z in (1..n - 1).rev() {
        for x in (1..n - 1).rev() {
            let i = z * n + x;
            take(i, [(i + 1, a), (i + n, a), (i + n + 1, b), (i + n - 1, b)]);
        }
    }
    let mut more: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            let more = top[i] - old[i];
            if more <= 0.0 {
                return 0.0;
            }
            let (wx, wz) = (((i % n) as f32 - half) * m, ((i / n) as f32 - half) * m);
            let lumps = 0.9 * fbm(wx / 6.0, wz / 6.0, seed ^ 3, 2, 2.0, 0.5).value;
            let on = smoothstep(-EDGE_M, -0.5, old[i] - base[i]);
            (more + lumps * more.min(1.0)).max(0.0) * on
        })
        .collect();
    // The line where a cone meets a steep wall crosses the grid: with a hard
    // edge it was a comb.
    for _ in 0..3 {
        for step in [1, n] {
            let v = more.clone();
            more.par_iter_mut()
                .enumerate()
                .skip(n)
                .take(n * n - 2 * n)
                .for_each(|(i, h)| *h = 0.25 * v[i - step] + 0.5 * v[i] + 0.25 * v[i + step]);
        }
    }
    map.data.par_iter_mut().enumerate().for_each(|(i, h)| {
        *h += more[i] * smoothstep(DRY_M.0, DRY_M.1, wet[i]);
    });
    no_points(map, &old);
}

/// A steep slope of soil was one smooth sheet, on the hills and on the banks of
/// the valleys. In parts of it the rock under the soil comes out as a flight of
/// broken steps, and each block between the joints broke off at its own height.
/// This only adds rock and stays off the water, so no lake runs out.
pub fn flights(map: &mut HeightMap, water: &Water, geo: &Geology) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x57E9;
    let u = |i: i32| hash01(i, 0x57E9, seed);
    let wet = to_water(water, n, m, DRY_M.1 + 2.0);
    let old = map.data.clone();
    let r = (4.0 / m).round().max(1.0) as usize;
    // Hard rock breaks in tall steps, and thin beds in low ones.
    let tall = 2.4 + 3.6 * u(0);
    let (long, wide) = (9.0 + 14.0 * u(1), 6.0 + 9.0 * u(2));
    // The low side of this is the share of the slopes with no rock.
    let bare_from = 0.08 + 0.12 * u(3);
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        if z < r || z + r >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate().take(n - r).skip(r) {
            let i = z * n + x;
            let dry = smoothstep(DRY_M.0, DRY_M.1, wet[i]);
            if dry <= 0.0 {
                continue;
            }
            let run = 2.0 * r as f32 * m;
            let slope =
                ((old[i + r] - old[i - r]) / run).hypot((old[i + r * n] - old[i - r * n]) / run);
            let on = dry * smoothstep(0.38, 0.62, slope) * (1.0 - smoothstep(1.4, 2.1, slope));
            if on <= 0.0 {
                continue;
            }
            let wx = (x as f32 - half) * m;
            let bare = fbm(wx / 70.0, wz / 70.0, seed ^ 9, 3, 2.0, 0.5).value;
            let part = on * smoothstep(bare_from, bare_from + 0.1, bare);
            if part <= 0.0 {
                continue;
            }
            let warp = 2.5 * fbm(wx / 17.0, wz / 17.0, seed ^ 10, 2, 2.0, 0.5).value;
            let side = |a: [f32; 2], w: f32| ((wx * a[0] + wz * a[1] + warp) / w).floor() as i32;
            let block = hash01(side(geo.joints[0], wide), side(geo.joints[1], long), seed);
            let v = old[i] / tall + 0.9 * block + 0.6 * warp / tall;
            let t = v - v.floor();
            *h += (smoothstep(0.0, 0.4, t).max(t) - t) * tall * part;
        }
    });
    no_points(map, &old);
}

/// Gives the ground that water and the places cut its own rock: blocks that
/// stand out, ribs, and ledges at the layers. The valleys and the bowls were
/// smooth, with the same slope all along. `before` is the ground before the
/// cuts. This only adds rock and stays off the water, so no lake runs out.
pub fn weather(
    map: &mut HeightMap,
    before: &[f32],
    water: &Water,
    strata: Option<&Strata>,
    geo: &Geology,
) {
    let (n, m) = (map.size, map.spacing);
    let half = n as f32 / 2.0;
    let seed = geo.seed ^ 0x3EA7;
    let lean = strata.map_or([0.0; 2], |s| s.lean());
    let all: Vec<f32> = shelves(strata, geo, map.min_max())
        .into_iter()
        .map(|s| s.0)
        .collect();
    let wet = to_water(water, n, m, DRY_M.1 + 2.0);
    let old = map.data.clone();
    let r = (4.0 / m).round().max(1.0) as usize;
    let edge = r + 8;
    let bay_m = 2.5 + 3.0 * hash01(1, 0x3EA7, seed);
    let long = 11.0 + 14.0 * hash01(2, 0x3EA7, seed);
    let params = ErosionParams {
        strength: 0.08,
        ..ErosionParams::default()
    };
    const LONG_M: f32 = 120.0;
    map.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        if z < edge || z + edge >= n {
            return;
        }
        let wz = (z as f32 - half) * m;
        for (x, h) in row.iter_mut().enumerate().take(n - edge).skip(edge) {
            let i = z * n + x;
            // A cut is wide: a sample that only lost a spike is not one.
            let less = |j: usize| (old[j] - before[j]).abs();
            let round = [i, i - r, i + r, i - r * n, i + r * n];
            let cut = round.map(less).into_iter().fold(f32::MAX, f32::min);
            let cut = smoothstep(0.5, 1.8, cut);
            let on = cut * smoothstep(DRY_M.0, DRY_M.1, wet[i]);
            if on <= 0.0 {
                continue;
            }
            let run = 2.0 * r as f32 * m;
            let (gx, gz) = (
                (old[i + r] - old[i - r]) / run,
                (old[i + r * n] - old[i - r * n]) / run,
            );
            let slope = gx.hypot(gz);
            if slope < 0.16 {
                continue;
            }
            let wx = (x as f32 - half) * m;
            let mut new = old[i];
            // The blocks that stayed when the ones beside them fell.
            let steep = smoothstep(0.7, 1.4, slope);
            if steep > 0.0 {
                let block = fbm(wx / long, wz / long, seed ^ 1, 2, 2.0, 0.5).value;
                let out = steep * on * bay_m * smoothstep(-0.02, 0.14, block);
                let to = (
                    x as f32 + gx / slope * out / m,
                    z as f32 + gz / slope * out / m,
                );
                let (x0, z0) = (to.0.floor(), to.1.floor());
                let (fx, fz) = (to.0 - x0, to.1 - z0);
                let j = z0 as usize * n + x0 as usize;
                let v = (old[j] * (1.0 - fx) + old[j + 1] * fx) * (1.0 - fz)
                    + (old[j + n] * (1.0 - fx) + old[j + n + 1] * fx) * fz;
                new = new.max(v);
            }
            // The ribs between the gullies.
            let ribs = on * smoothstep(0.16, 0.4, slope) * (1.0 - smoothstep(1.3, 2.0, slope));
            if ribs > 0.0 {
                let e = erosion_filter((wx / LONG_M, wz / LONG_M), (gx, gz), 0.0, &params, seed);
                new += (e.height * LONG_M + 1.5).clamp(0.0, 4.0) * ribs;
            }
            // A layer that stands out: the ground gets up to its top soon and
            // goes on flat from there.
            let bed = new - lean[0] * wx - lean[1] * wz;
            let k = all.partition_point(|b| *b <= bed);
            if k > 0 && k < all.len() {
                let (low, high) = (all[k - 1], all[k]);
                let t = (bed - low) / (high - low);
                let part =
                    0.5 + 1.6 * fbm(wx / 48.0, wz / 48.0, seed ^ k as u32, 2, 2.0, 0.5).value;
                let to = smoothstep(0.0, 0.62, t).max(t);
                let part = part.clamp(0.0, 1.0) * on * smoothstep(0.35, 0.7, slope);
                new += ((to - t) * (high - low) * part).min(5.0);
            }
            *h = h.max(new);
        }
    });
    // The new rock ends softly: a block at the side of a wall was a spike.
    let mut more: Vec<f32> = map
        .data
        .par_iter()
        .zip(&old)
        .map(|(h, o)| (h - o).min(MOST_M))
        .collect();
    for _ in 0..2 {
        let last = more.clone();
        more.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            if z == 0 || z + 1 >= n {
                return;
            }
            for (x, v) in row.iter_mut().enumerate().take(n - 1).skip(1) {
                let i = z * n + x;
                let side = last[i - 1] + last[i + 1] + last[i - n] + last[i + n];
                *v = 0.36 * last[i] + 0.16 * side;
            }
        });
    }
    let all = map.data.par_iter_mut().zip(&old).zip(&more);
    all.for_each(|((h, o), v)| *h = o + v);
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 256;

    /// A plain, a wall of 60 m with a slope of 3, and a plateau.
    fn wall() -> HeightMap {
        HeightMap::from_fn(N, 1.0, |x, _| ((x as f32 - 100.0) * 3.0).clamp(0.0, 60.0))
    }

    fn geology() -> Geology {
        let base = crate::recipe::Base::default();
        let r = crate::recipe::ZoneRecipe::seeded(7, 0, 0, &base);
        r.highlands.geology.expect("a seeded world has rock")
    }

    /// The dry samples of the wall that are nearly flat.
    fn flats(h: &HeightMap) -> usize {
        (10..N - 10)
            .flat_map(|z| (102..118).map(move |x| z * N + x))
            .filter(|i| (h.data[i + 1] - h.data[i - 1]).abs() < 1.2)
            .count()
    }

    #[test]
    fn a_wall_gets_ledges_that_the_bear_can_stand_on() {
        let (mut h, g) = (wall(), geology());
        assert_eq!(flats(&h), 0);
        let before = h.clone();
        ledges(&mut h, None, &g);
        assert!(flats(&h) > 20, "{} flat samples", flats(&h));
        // They only take rock away, and the wall still goes up.
        assert!(h.data.iter().zip(&before.data).all(|(a, b)| a <= b));
        assert!(h.data[128 * N + 160] > 59.0);
        let mut again = before;
        ledges(&mut again, None, &g);
        assert_eq!(h.data, again.data, "the same seed gives the same ledges");
    }

    #[test]
    fn joints_only_take_blocks_out_of_a_wall() {
        let (mut h, g) = (wall(), geology());
        let before = h.clone();
        joints(&mut h, &g);
        assert!(h.data.iter().zip(&before.data).all(|(a, b)| a <= b));
        let cut = h
            .data
            .iter()
            .zip(&before.data)
            .filter(|(a, b)| *b - *a > 1.0);
        assert!(cut.count() > 300);
        // The flat ground stays.
        assert_eq!(h.data[128 * N + 60], before.data[128 * N + 60]);
        assert_eq!(h.data[128 * N + 200], before.data[128 * N + 200]);
    }

    #[test]
    fn the_rock_in_a_cut_only_adds_and_stays_off_the_water() {
        let (mut h, g) = (wall(), geology());
        let before = vec![90.0; N * N];
        let old = h.clone();
        // A lake along the middle of the wall.
        let mut water = Water {
            size: N,
            spacing: 1.0,
            ..Water::default()
        };
        water.owner = (0..N * N)
            .map(|i| u16::from((120..130).contains(&(i / N))))
            .collect();
        weather(&mut h, &before, &water, None, &g);
        let more = h.data.iter().zip(&old.data).filter(|(a, b)| *a - *b > 0.5);
        assert!(more.count() > 300);
        assert!(h.data.iter().zip(&old.data).all(|(a, b)| a >= b));
        for z in 118..132 {
            for x in 0..N {
                assert_eq!(h.data[z * N + x], old.data[z * N + x]);
            }
        }
    }
}

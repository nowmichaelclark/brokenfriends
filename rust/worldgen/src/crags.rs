//! The rock layers of the mountains: ledges on the steep dry slopes, and
//! the light and dark of the big shapes in the ground colours.
//!
//! The ledges come after the water and the caves of the zone and keep away
//! from both: no lake, river, stream, fall or cave moves. The obstacles, the
//! scatter and the rocks come later and follow the new ground.

use crate::caves::Caves;
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{fbm, gradient_noise, hash01};
use rayon::prelude::*;

/// The shape of the ledges.
#[derive(Clone, Debug, PartialEq)]
pub struct CragParams {
    /// How much a slope becomes steps (0: smooth slopes, 1: flat ledges).
    pub strength: f32,
    /// The height from one ledge to the next, in metres: it changes slowly
    /// over the zone between these two.
    pub step_min_m: f32,
    pub step_max_m: f32,
    /// Where the ledges start and where they are full (rise by run).
    pub slope_from: f32,
    pub slope_full: f32,
    /// The steepest face between two ledges (rise by run).
    pub face_slope: f32,
    /// No ledge is nearer to water or to a riverbed than this, in metres.
    pub water_gap_m: f32,
    /// No ledge is nearer to the mouth of a cave than this, in metres.
    pub mouth_gap_m: f32,
    /// No ledge is over a cave with less rock over it than this, in metres:
    /// a ledge can cut 10 m into the ground.
    pub roof_m: f32,
    /// No ledge is nearer to the start point than this, in metres.
    pub start_gap_m: f32,
    /// The ledges grow to their full size over this way, in metres.
    pub fade_m: f32,
    /// The share of the mountains with ledges (0 to 1).
    pub share: f32,
}

impl Default for CragParams {
    fn default() -> Self {
        Self {
            strength: 1.0,
            step_min_m: 10.0,
            step_max_m: 34.0,
            slope_from: 0.45,
            slope_full: 0.85,
            face_slope: 3.8,
            water_gap_m: 14.0,
            mouth_gap_m: 24.0,
            roof_m: 28.0,
            start_gap_m: 20.0,
            fade_m: 28.0,
            share: 0.75,
        }
    }
}

/// A ledge may stand over both its neighbours by this much at most, for
/// each metre between the samples.
const FIN_M: f32 = 1.2;

/// The side of a cell of the coarse maps, in samples.
pub(crate) const CELL: usize = 8;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One step of a stair from 0 to 1: a sloped ledge, then a steep face.
/// `sharp` 0 gives a straight slope.
fn stair(t: f32, sharp: f32) -> f32 {
    let face = smooth(0.5, 1.0, t);
    t + (face - t) * sharp
}

/// The distance of each coarse cell to the nearest cell of a set, in metres.
fn far_from(set: impl Fn(usize, usize) -> bool + Sync, n: usize, one: f32) -> Vec<f32> {
    let mut d: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|c| if set(c % n, c / n) { 0.0 } else { f32::MAX })
        .collect();
    let two = one * std::f32::consts::SQRT_2;
    let get = |d: &[f32], x: isize, z: isize| {
        if x < 0 || z < 0 || x >= n as isize || z >= n as isize {
            f32::MAX
        } else {
            d[z as usize * n + x as usize]
        }
    };
    for z in 0..n as isize {
        for x in 0..n as isize {
            let near = (get(&d, x - 1, z).min(get(&d, x, z - 1)) + one)
                .min(get(&d, x - 1, z - 1).min(get(&d, x + 1, z - 1)) + two);
            let i = z as usize * n + x as usize;
            d[i] = d[i].min(near);
        }
    }
    for z in (0..n as isize).rev() {
        for x in (0..n as isize).rev() {
            let near = (get(&d, x + 1, z).min(get(&d, x, z + 1)) + one)
                .min(get(&d, x + 1, z + 1).min(get(&d, x - 1, z + 1)) + two);
            let i = z as usize * n + x as usize;
            d[i] = d[i].min(near);
        }
    }
    d
}

/// The place of a sample in a coarse map: the cell before it, and how far it
/// is on the way to the next one.
fn place(n: usize, cell: usize, v: usize) -> (usize, f32) {
    let f = (v as f32 + 0.5) / cell as f32 - 0.5;
    let f = f.clamp(0.0, n as f32 - 1.0);
    let a = (f as usize).min(n.saturating_sub(2));
    (a, f - a as f32)
}

/// Reads a coarse map at a sample, smooth between the cells.
fn read(map: &[f32], n: usize, cell: usize, x: usize, z: usize) -> f32 {
    let ((x0, tx), (z0, tz)) = (place(n, cell, x), place(n, cell, z));
    let g = |x: usize, z: usize| map[z.min(n - 1) * n + x.min(n - 1)].min(1.0e6);
    let top = g(x0, z0) * (1.0 - tx) + g(x0 + 1, z0) * tx;
    let low = g(x0, z0 + 1) * (1.0 - tx) + g(x0 + 1, z0 + 1) * tx;
    top * (1.0 - tz) + low * tz
}

/// Reads one row of samples of a coarse map: the same as `read` for each
/// one, but much faster.
pub(crate) fn read_row(map: &[f32], n: usize, cell: usize, z: usize, size: usize) -> Vec<f32> {
    let (z0, tz) = place(n, cell, z);
    let line = |z: usize| &map[z.min(n - 1) * n..(z.min(n - 1) + 1) * n];
    let (top, low) = (line(z0), line(z0 + 1));
    let mix: Vec<f32> = top
        .iter()
        .zip(low)
        .map(|(a, b)| a * (1.0 - tz) + b * tz)
        .collect();
    (0..size)
        .map(|x| {
            let (a, t) = place(n, cell, x);
            mix[a] * (1.0 - t) + mix[(a + 1).min(n - 1)] * t
        })
        .collect()
}

/// How much room there is for ledges in each coarse cell (0 to 1): none
/// near water, near a mouth, near the start point and over a cave with a
/// thin roof. Only the
/// `steep` cells and the ones beside them look for a cave.
fn room(
    zone: &Zone,
    start: (f32, f32),
    caves: Option<&Caves>,
    p: &CragParams,
    steep: &[bool],
) -> Vec<f32> {
    let (size, spacing) = (zone.heights.size, zone.heights.spacing);
    let n = size.div_ceil(CELL);
    let one = CELL as f32 * spacing;
    let half = size as f32 * 0.5;
    let wet = |i: usize| zone.riverbed[i] > 0 || zone.water.owner.get(i).is_some_and(|&o| o != 0);
    let index = |w: f32| ((w / spacing + half).max(0.0) as usize / CELL).min(n - 1);
    let falls: std::collections::BTreeSet<(usize, usize)> = zone
        .water
        .falls
        .iter()
        .flat_map(|f| f.path.iter().map(|q| (index(q[0]), index(q[2]))))
        .collect();
    let water = far_from(
        |cx, cz| {
            let (x0, z0) = (cx * CELL, cz * CELL);
            falls.contains(&(cx, cz))
                || (z0..(z0 + CELL).min(size))
                    .any(|z| (x0..(x0 + CELL).min(size)).any(|x| wet(z * size + x)))
        },
        n,
        one,
    );
    // The middle of a coarse cell.
    let mid = |c: usize| (((c as f32 + 0.5) * CELL as f32) - half) * spacing;
    let cave = caves.map(|caves| {
        far_from(
            |cx, cz| {
                if !steep[cz * n + cx] {
                    return false;
                }
                let (x, z) = (mid(cx), mid(cz));
                let at_mouth = caves.mouths().any(|m| {
                    (m.pos[0] - x).hypot(m.pos[2] - z) < m.exempt_radius_m + p.mouth_gap_m
                });
                let h = zone.heights.sample_world(x, z);
                // The cave value reaches 6 m: these depths see all the rock
                // down to `roof_m`.
                at_mouth
                    || (0..)
                        .map(|k| 2.0 + 8.0 * k as f32)
                        .take_while(|d| *d < p.roof_m)
                        .any(|d| caves.cave_value([x, h - d, z]) < 5.5)
            },
            n,
            one,
        )
    });
    (0..n * n)
        .map(|c| {
            // The wet place can be at the near side of its cell.
            let w = smooth(p.water_gap_m, p.water_gap_m + p.fade_m, water[c] - one);
            let r = cave
                .as_ref()
                .map_or(1.0, |d| smooth(one, one + p.fade_m * 0.6, d[c]));
            let from_start = (mid(c % n) - start.0).hypot(mid(c / n) - start.1);
            // A volcano is loose ash, and it keeps its ribs.
            let ash = zone.cones.iter().map(|v| {
                let far = (mid(c % n) - v.at[0]).hypot(mid(c / n) - v.at[1]);
                smooth(0.95, 1.1, far / v.radius_m())
            });
            w * r
                * smooth(p.start_gap_m, p.start_gap_m + p.fade_m, from_start)
                * ash.fold(1.0, f32::min)
        })
        .collect()
}

/// How much room there is for dry ground in each coarse cell (0 to 1): none
/// near water, near the mouth of a cave and near the start point.
pub(crate) fn far_and_dry(zone: &Zone, caves: Option<&Caves>, p: &CragParams) -> Vec<f32> {
    let n = zone.heights.size.div_ceil(CELL);
    room(zone, zone.start_point(), caves, p, &vec![true; n * n])
}

/// Makes the edges of the ledges soft, at the `moved` samples only. A face is two or
/// three samples wide, so an edge that runs across the grid went from sample to
/// sample in steps: regular ribs down the whole face.
fn soften(now: &mut [f32], moved: &[usize], size: usize) {
    for _ in 0..2 {
        let next: Vec<f32> = moved
            .par_iter()
            .map(|&i| {
                let side = now[i - 1] + now[i + 1] + now[i - size] + now[i + size];
                let corner =
                    now[i - size - 1] + now[i - size + 1] + now[i + size - 1] + now[i + size + 1];
                now[i] * 0.25 + side * 0.125 + corner * 0.0625
            })
            .collect();
        for (&i, h) in moved.iter().zip(next) {
            now[i] = h;
        }
    }
}

/// Cuts ledges in the steep dry slopes of a zone. Call it once, after the
/// caves and their streams and before the obstacles.
pub fn cut_ledges(zone: &mut Zone, caves: Option<&Caves>, p: &CragParams) {
    let share = zone.land.map_or(p.share, |l| l.ledge_share(p.share));
    if p.strength <= 0.0 || share <= 0.0 {
        return;
    }
    let seed = zone.seed;
    let start = zone.start_point();
    let (size, spacing) = (zone.heights.size, zone.heights.spacing);
    let n = size.div_ceil(CELL);
    let heights = &zone.heights;
    // The slope of the big shape: small rubble makes no ledge.
    let coarse: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|c| {
            let (x, z) = ((c % n * CELL) as isize, (c / n * CELL) as isize);
            let h = CELL as isize / 2;
            let r = CELL as isize;
            let run = 2.0 * r as f32 * spacing;
            let a = (heights.get(x + h + r, z + h) - heights.get(x + h - r, z + h)) / run;
            let b = (heights.get(x + h, z + h + r) - heights.get(x + h, z + h - r)) / run;
            a.hypot(b)
        })
        .collect();
    // The cells beside a steep one count too: the maps are read between
    // the cells.
    let beside = |on: &(dyn Fn(usize) -> bool + Sync)| -> Vec<bool> {
        (0..n * n)
            .into_par_iter()
            .map(|c| {
                let (x, z) = (c % n, c / n);
                (z.saturating_sub(1)..=(z + 1).min(n - 1))
                    .any(|z| (x.saturating_sub(1)..=(x + 1).min(n - 1)).any(|x| on(z * n + x)))
            })
            .collect()
    };
    let steep_near = beside(&|c| coarse[c] > p.slope_from);
    // The slow noises, once for each cell.
    let half = size as f32 * 0.5;
    let world = |i: usize| (i as f32 - half) * spacing;
    let slow = |f: &(dyn Fn(f32, f32) -> f32 + Sync)| -> Vec<f32> {
        (0..n * n)
            .into_par_iter()
            .map(|c| {
                if !steep_near[c] {
                    return 0.0;
                }
                let at = |i: usize| world(i * CELL + CELL / 2);
                f(at(c % n), at(c / n))
            })
            .collect()
    };
    let steps = slow(&|x, z| {
        let v = gradient_noise(x / 420.0, z / 420.0, seed ^ 0x51ED_6E02).value;
        p.step_min_m + (p.step_max_m - p.step_min_m) * (v * 0.7 + 0.5).clamp(0.0, 1.0)
    });
    let waves = slow(&|x, z| fbm(x / 95.0, z / 95.0, seed ^ 0x51ED_6E03, 3, 2.0, 0.5).value);
    // Some mountains have ledges, and others stay smooth.
    let kinds = slow(&|x, z| {
        let v = gradient_noise(x / 310.0, z / 310.0, seed ^ 0x51ED_6E01).value;
        p.strength * smooth(-0.12, 0.12, v + (share - 0.5) * 0.9)
    });
    let room: Vec<f32> = room(zone, start, caves, p, &steep_near)
        .iter()
        .zip(&kinds)
        .map(|(a, b)| a * b)
        .collect();
    let room_near = beside(&|c| room[c] > 0.0);
    let active: Vec<bool> = (0..n * n).map(|c| steep_near[c] && room_near[c]).collect();
    let on = |x: usize, z: usize| active[z / CELL * n + x / CELL];
    let old = heights;
    let new: Vec<f32> = (0..size * size)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % size, i / size);
            let h = old.data[i];
            if !on(x, z) {
                return h;
            }
            let slope = read(&coarse, n, CELL, x, z);
            let steep = smooth(p.slope_from, p.slope_full, slope);
            if steep <= 0.0 {
                return h;
            }
            let dry = read(&room, n, CELL, x, z);
            if dry <= 0.0 {
                return h;
            }
            let k = steep * dry;
            // The layers tilt and wave a little.
            let step = read(&steps, n, CELL, x, z);
            let wave = read(&waves, n, CELL, x, z);
            // Thick and thin layers.
            let v = h / step + wave * 0.9;
            let v = v + 0.55 * gradient_noise(v * 0.61, 3.5, seed ^ 0x51ED_6E05).value;
            // Hard layers stand out as cliffs, and soft ones are only a bend.
            // A ledge also ends along the slope.
            let hard = hash01(v.floor() as i32, 7, seed ^ 0x51ED_6E06);
            let part = gradient_noise(
                world(x) / 46.0,
                world(z) / 46.0 + v.floor() * 1.7,
                seed ^ 0x51ED_6E07,
            )
            .value;
            let k = k * (0.2 + 1.5 * hard).min(1.0) * smooth(-0.5, 0.0, part);
            // A face is `1 + 2 k` times as steep as the slope was. A steeper
            // one is less than a sample wide, and shows as teeth.
            let k = k.min((p.face_slope / slope.max(0.1) - 1.0) * 0.5).max(0.0);
            let t = v - v.floor();
            h + (stair(t, k) - t) * step
        })
        .collect();
    // On a thin ridge the faces of both sides meet in a fin one sample
    // wide. Such a fin goes down to its neighbours.
    let mut now = new;
    let moved: Vec<usize> = (0..size * size)
        .into_par_iter()
        .filter(|&i| {
            let (x, z) = (i % size, i / size);
            now[i] != old.data[i] && x > 0 && z > 0 && x + 1 < size && z + 1 < size
        })
        .collect();
    for _ in 0..3 {
        let next: Vec<f32> = moved
            .par_iter()
            .map(|&i| {
                let h = now[i];
                let over = [1, size, size + 1, size - 1]
                    .into_iter()
                    .map(|k| h - now[i - k].max(now[i + k]))
                    .fold(f32::MIN, f32::max);
                h - (over - FIN_M * spacing).max(0.0)
            })
            .collect();
        for (&i, h) in moved.iter().zip(next) {
            now[i] = h;
        }
    }
    soften(&mut now, &moved, size);
    zone.heights.data = now;
    zone.start = Some(start);
}

/// The side of a cell of the maps of `shape_light`, in samples.
const LIGHT_CELL: usize = 4;

/// The mean of a map in a square of `2 r + 1` cells around each cell.
fn blur(d: &[f32], n: usize, r: usize) -> Vec<f32> {
    let w = 1.0 / (2 * r + 1) as f32;
    // Along the rows, and the result turned: twice gives both ways.
    let pass = |d: &[f32]| -> Vec<f32> {
        let mut out = vec![0.0f32; n * n];
        out.par_chunks_mut(n).enumerate().for_each(|(x, column)| {
            for (z, o) in column.iter_mut().enumerate() {
                let sum: f32 = (0..=2 * r)
                    .map(|k| d[z * n + (x + k).saturating_sub(r).min(n - 1)])
                    .sum();
                *o = sum * w;
            }
        });
        out
    };
    pass(&pass(d))
}

/// How much of the open light the big shape of the ground gets at each
/// sample of a row, from about 0.7 (a gully, the foot of a cliff) to 1.12 (an edge).
/// It is baked in the ground colours, so it costs nothing in the game.
pub fn shape_light(heights: &HeightMap) -> impl Fn(usize) -> Vec<f32> + Sync + '_ {
    let size = heights.size;
    let n = size.div_ceil(LIGHT_CELL);
    let small: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|c| {
            let (x, z) = (c % n * LIGHT_CELL, c / n * LIGHT_CELL);
            let sum: f32 = (0..LIGHT_CELL)
                .flat_map(|b| (0..LIGHT_CELL).map(move |a| (x + a, z + b)))
                .map(|(x, z)| heights.data[z.min(size - 1) * size + x.min(size - 1)])
                .sum();
            sum / (LIGHT_CELL * LIGHT_CELL) as f32
        })
        .collect();
    let one = LIGHT_CELL as f32 * heights.spacing;
    let r = ((7.0 / one).round() as usize).max(1);
    let near = blur(&small, n, r);
    let wide = blur(&near, n, r * 3);
    move |z| {
        let a = read_row(&near, n, LIGHT_CELL, z, size);
        let b = read_row(&wide, n, LIGHT_CELL, z, size);
        heights.data[z * size..(z + 1) * size]
            .iter()
            .zip(a.iter().zip(&b))
            .map(|(h, (a, b))| {
                let v = (h - a) / 7.0 * 1.1 + (a - b) / 24.0 * 0.9;
                (1.0 + v.clamp(-0.42, 0.16) * 0.75).clamp(0.68, 1.12)
            })
            .collect()
    }
}

/// The light on the small faces, edges and cracks of the rock, for each sample of
/// a row: 1 on level ground. Far away the ground is drawn with large triangles, and
/// each step and each edge is gone from them. In the colours they stay.
pub fn face_light(heights: &HeightMap) -> impl Fn(usize) -> Vec<f32> + Sync + '_ {
    /// One side of the sky is a little brighter. The height is that of level ground.
    const SKY: [f32; 3] = [-0.5, 0.62, -0.42];
    let (size, m) = (heights.size, heights.spacing);
    let r = (2.0 / m).round().max(1.0) as usize;
    move |z| {
        let d = &heights.data;
        let (za, zb) = (z.saturating_sub(r), (z + r).min(size - 1));
        (0..size)
            .map(|x| {
                let (xa, xb) = (x.saturating_sub(r), (x + r).min(size - 1));
                let (h, w, e) = (d[z * size + x], d[z * size + xa], d[z * size + xb]);
                let (n, s) = (d[za * size + x], d[zb * size + x]);
                let gx = (e - w) / ((xb - xa) as f32 * m);
                let gz = (s - n) / ((zb - za) as f32 * m);
                let long = (1.0 + gx * gx + gz * gz).sqrt();
                let sky = (SKY[1] - gx * SKY[0] - gz * SKY[2]) / long;
                let face = 0.3 * (sky / SKY[1] - 1.0).clamp(-1.0, 1.0);
                // How far the ground stands out of the plane round it.
                let out = (h - 0.25 * (w + e + n + s)) / (r as f32 * m * long);
                let edge = (out * 1.0).clamp(-0.34, 0.16);
                1.0 + face + edge
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caves::CaveParams;
    use crate::highlands::{generate, HighlandsParams};
    use crate::smoke::SmokeParams;

    #[test]
    fn a_step_starts_and_ends_on_the_slope_and_never_goes_down() {
        for k in [0.0, 0.4, 1.0] {
            assert_eq!(stair(0.0, k), 0.0);
            assert_eq!(stair(1.0, k), 1.0);
            let mut last = 0.0;
            for i in 1..=100 {
                let v = stair(i as f32 / 100.0, k);
                assert!(v >= last - 1e-6, "k {k}: down at {i}");
                last = v;
            }
        }
    }

    #[test]
    fn the_ledges_keep_away_from_water_and_caves() {
        let (size, spacing) = (512, 4.0);
        let before = generate(7, size, spacing, &HighlandsParams::default());
        let caves = Caves::generate(&before, &SmokeParams::default(), &CaveParams::default());
        let mut zone = before.clone();
        cut_ledges(&mut zone, Some(&caves), &CragParams::default());
        assert_eq!(zone.water, before.water);
        assert_eq!(zone.riverbed, before.riverbed);
        let wet = |i: usize| before.riverbed[i] > 0 || before.water.owner[i] != 0;
        let half = size as f32 * 0.5;
        let mut moved = 0;
        for i in 0..size * size {
            let (old, new) = (before.heights.data[i], zone.heights.data[i]);
            if old == new {
                continue;
            }
            moved += 1;
            let (x, z) = (i % size, i / size);
            let r = 3;
            for zz in z.saturating_sub(r)..=(z + r).min(size - 1) {
                for xx in x.saturating_sub(r)..=(x + r).min(size - 1) {
                    assert!(!wet(zz * size + xx), "a ledge beside water at ({x}, {z})");
                }
            }
            // The rock over a cave stays thick.
            let p = [
                (x as f32 - half) * spacing,
                new - 6.0,
                (z as f32 - half) * spacing,
            ];
            assert!(caves.cave_value(p) > 0.0, "a ledge cut to a cave at {p:?}");
        }
        assert!(moved > 2000, "only {moved} samples have ledges");
    }

    #[test]
    fn a_face_across_the_grid_has_no_ribs() {
        // A face of 10 m that runs across the grid, 1 m along for 3 m down.
        let n = 64;
        let across = |x: usize, z: usize| (x as f32 * 3.0 - z as f32) / 10.0_f32.sqrt();
        let mut h: Vec<f32> = (0..n * n)
            .map(|i| stair(((across(i % n, i / n) - 30.0) / 6.0).clamp(0.0, 1.0), 1.0) * 10.0)
            .collect();
        // Along the edge of the face, the slope across it is the same all the way.
        let ribs = |h: &[f32]| {
            let v: Vec<f32> = (12..52)
                .map(|z| {
                    let row = &h[z * n..(z + 1) * n];
                    row.windows(3)
                        .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
                        .fold(0.0, f32::max)
                })
                .collect();
            v.iter().copied().fold(0.0, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
        };
        let before = ribs(&h);
        let all: Vec<usize> = (0..n * n)
            .filter(|i| (1..n - 1).contains(&(i % n)) && (1..n - 1).contains(&(i / n)))
            .collect();
        soften(&mut h, &all, n);
        assert!(
            ribs(&h) < before * 0.6,
            "{before} m before, {} m now",
            ribs(&h)
        );
    }

    #[test]
    fn a_gully_is_dark_and_an_edge_is_light() {
        // A flat ground with a groove and a rib.
        let mut h = HeightMap::new(128, 1.0);
        for z in 0..128 {
            for x in 0..128 {
                h.data[z * 128 + x] = match x {
                    38..=42 => -6.0,
                    84..=88 => 6.0,
                    _ => 0.0,
                };
            }
        }
        let row = shape_light(&h)(64);
        let at = |x: usize| row[x];
        assert!(at(40) < 0.85, "{}", at(40));
        assert!(at(86) > 1.05, "{}", at(86));
        assert!((at(64) - 1.0).abs() < 0.05, "{}", at(64));
    }
}

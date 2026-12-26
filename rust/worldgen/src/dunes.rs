//! Sand dunes (`plan/mineral-worlds.md`).
//!
//! A wind that blows one way piles sand up in ridges across the wind. The
//! wind pushes the grains up a long, soft slope. They fall over the crest and
//! lie on the far side as steep as loose sand can: about 33 degrees. A low
//! part of a ridge has less sand to move and so goes faster: the crest bends
//! into horns that point down the wind.
//!
//! The sand needs flat ground, and the highlands have little of it. So a world
//! with dunes gets a plain first, before the erosion and the drainage.
//!
//! The dunes come after the water and the caves of the zone and keep away
//! from both: no lake, river, stream, fall or cave moves. They only add
//! ground. The obstacles and the scatter come later and follow it.

use crate::caves::Caves;
use crate::crags::{far_and_dry, read_row, CragParams, CELL};
use crate::detmath::sin_cos;
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};
use rayon::prelude::*;

/// The settings of the dunes.
#[derive(Clone, Debug, PartialEq)]
pub struct DuneParams {
    /// The height of the high dunes, in metres. 0: no dunes.
    pub height_m: f32,
    /// How much of the other flat dry ground has them (0 to 1).
    pub share: f32,
    /// The radius of the plain, in metres: least and most.
    pub plain_m: (f32, f32),
    /// The colour of the dust in the air over them.
    pub dust: [f32; 3],
}

impl Default for DuneParams {
    fn default() -> Self {
        Self {
            height_m: 0.0,
            share: 0.6,
            plain_m: (230.0, 340.0),
            dust: [0.72, 0.60, 0.46],
        }
    }
}

/// From one crest to the next, in heights of a dune.
const APART: f32 = 8.5;
/// The length of the slope into the wind, in heights of the dune.
const LONG: f32 = 4.9;
/// The slope behind the crest (rise by run): 32 degrees, a little less than
/// loose sand can hold, so that it never gets the colours of rock.
const FALL: f32 = 0.62;
/// How round the crest is: the sides start to bend where they are this far
/// apart in height, in metres.
const CREST_M: f32 = 1.3;
/// The dunes thin out where the ground below is steeper than this (rise by
/// run): from, to.
const FLAT: (f32, f32) = (0.16, 0.34);
/// The nearest dune to water and to the start point, in metres.
const WATER_M: f32 = 10.0;
const START_M: f32 = 14.0;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The dunes of a world, by the name of its ground colours: the part of these
/// worlds that has them, and the height of the high ones in metres. The sand
/// is the one that the rock of the world makes: quartz, black basalt, green
/// olivine, or the gypsum of a dry salt lake.
fn dunes_of(ground_name: &str) -> (f32, f32) {
    match ground_name {
        "ochre desert" => (0.6, 7.0),
        "salt pan" => (0.7, 6.0),
        "olivine" => (0.8, 7.0),
        "grey basalt" => (0.35, 5.5),
        "ash plain" => (0.5, 6.0),
        "red canyon" => (0.35, 6.0),
        _ => (0.0, 0.0),
    }
}

/// Gives a seeded world the dunes of its ground.
pub fn with_ground(
    all: &mut crate::highlands::HighlandsParams,
    ground_name: &str,
    draw: &crate::recipe::Draw,
) {
    let (chance, height) = dunes_of(ground_name);
    if draw.unit("dunes.chance") < chance {
        // One big shape for each world: no crater in the sand.
        all.craters.chance = 0.0;
        let p = &mut all.dunes;
        p.height_m = height * (1.0 + 0.3 * draw.signed("dunes.height"));
        p.share = 0.6 + 0.3 * draw.signed("dunes.share");
    }
}

/// The plain under the dunes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SandPlain {
    pub at: [f32; 2],
    pub radius_m: f32,
    /// The ground of the plain: the height at the middle, and the slope along
    /// x and z.
    plane: [f32; 3],
    seed: u32,
}

/// The middle of the plain is a little higher than its edge, so that streams
/// go round it and not through it: this many metres for each metre of radius.
const DOME: f32 = 0.03;
/// The hills round the plain start here, in radii from the middle.
const HILLS: f32 = 1.55;
/// How far the edge of the plain goes in and out, as a part of the radius.
const WILD: f32 = 0.35;
const TRIES: i32 = 60;

impl SandPlain {
    /// How far a place is from the middle, in radii of the plain (1 is the
    /// edge, which is no circle).
    fn far(&self, x: f32, z: f32) -> f32 {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let far = dx.hypot(dz);
        let (ux, uz) = (dx / far.max(1.0), dz / far.max(1.0));
        let wild = gradient_noise(ux * 1.4 + 3.3, uz * 1.4 - 7.1, self.seed).value;
        far / (self.radius_m * (1.0 + WILD * wild))
    }

    /// The height at a place, from the height `was` of the ground there.
    fn height(&self, x: f32, z: f32, was: f32) -> f32 {
        let p = self.far(x, z);
        if p >= HILLS {
            return was;
        }
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let dome = DOME * self.radius_m * (1.0 - p * p).max(-1.0);
        let flat = self.plane[0] + self.plane[1] * dx + self.plane[2] * dz + dome;
        flat + (was - flat) * smooth(0.75, HILLS, p)
    }
}

/// The cell of the coarse map of the lakes, in metres.
pub(crate) const LAKE_CELL_M: f32 = 32.0;
/// The plain lies at least this much over the water that would stand there, in
/// metres.
const DRY_M: f32 = 10.0;

/// How high water can stand in each coarse cell before it runs out of the zone
/// (the ground itself where none stands), and the number of cells of a side.
pub(crate) fn brims(base: &HeightMap) -> (Vec<f32>, usize) {
    use std::cmp::Reverse;
    let n = ((base.world_size() / LAKE_CELL_M) as usize).max(3);
    let half = base.world_size() * 0.5;
    let at = |i: usize| (i as f32 + 0.5) * LAKE_CELL_M - half;
    let mut level = vec![f32::MAX; n * n];
    let mut heap = std::collections::BinaryHeap::new();
    // Heights in millimetres have an order.
    let ground: Vec<i32> = (0..n * n)
        .map(|c| (base.sample_world(at(c % n), at(c / n)) * 1000.0) as i32)
        .collect();
    let mut done = vec![false; n * n];
    for c in 0..n * n {
        let (x, z) = (c % n, c / n);
        if x == 0 || z == 0 || x == n - 1 || z == n - 1 {
            heap.push(Reverse((ground[c], c)));
            done[c] = true;
        }
    }
    while let Some(Reverse((h, c))) = heap.pop() {
        level[c] = h as f32 / 1000.0;
        let (x, z) = (c % n, c / n);
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (a, b) = (x as isize + dx, z as isize + dz);
            if a < 0 || b < 0 || a >= n as isize || b >= n as isize {
                continue;
            }
            let i = b as usize * n + a as usize;
            if !done[i] {
                done[i] = true;
                heap.push(Reverse((h.max(ground[i]), i)));
            }
        }
    }
    (level, n)
}

/// Finds the place of the plain: the ground nearest to flat of some tries.
pub fn sand_plain(base: &HeightMap, seed: u32, p: &DuneParams) -> Option<SandPlain> {
    if p.height_m <= 0.0 {
        return None;
    }
    let seed = seed ^ 0xD0E5_0010;
    let half = base.world_size() * 0.5;
    let r = p.plain_m.0 + (p.plain_m.1 - p.plain_m.0) * hash01(1, 1, seed);
    let (brim, cells) = brims(base);
    let brim_at = |x: f32, z: f32| {
        let i = |w: f32| (((w + half) / LAKE_CELL_M).max(0.0) as usize).min(cells - 1);
        brim[i(z) * cells + i(x)]
    };
    let mut best: Option<(f32, SandPlain)> = None;
    for t in 0..TRIES {
        let u = |salt: u32| 2.0 * hash01(t, 2, seed ^ salt) - 1.0;
        let at = [u(0x11) * half * 0.6, u(0x12) * half * 0.6];
        let mut spots = Vec::with_capacity(48);
        for i in 0..16 {
            let (s, c) = sin_cos(i as f32 * std::f32::consts::TAU / 16.0);
            for q in [0.35, 0.7, 1.05] {
                let (dx, dz) = (c * r * q, s * r * q);
                spots.push((dx, dz, base.sample_world(at[0] + dx, at[1] + dz)));
            }
        }
        let n = spots.len() as f32;
        let mean = spots.iter().map(|q| q.2).sum::<f32>() / n;
        let rough = spots.iter().map(|q| (q.2 - mean).abs()).sum::<f32>() / n;
        // Not under a lake: the plain rises over the water. Water stands level,
        // so a dry slope has no say here.
        let lake = spots
            .iter()
            .filter(|q| brim_at(at[0] + q.0, at[1] + q.1) > q.2 + 1.0)
            .map(|q| brim_at(at[0] + q.0, at[1] + q.1))
            .fold(f32::MIN, f32::max);
        let up = (lake + DRY_M - mean).max(0.0);
        // Near the middle of the zone the bear finds it soon.
        let low = (lake > f32::MIN) as u8 as f32 * 0.08;
        let score = low + (rough + 0.7 * up) / r + 0.06 * at[0].hypot(at[1]) / half;
        if best.as_ref().is_none_or(|b| score < b.0) {
            let along = |f: &dyn Fn(&(f32, f32, f32)) -> f32| {
                let g = spots.iter().map(|q| f(q) * (q.2 - mean)).sum::<f32>()
                    / spots.iter().map(|q| f(q) * f(q)).sum::<f32>();
                (0.3 * g).clamp(-0.04, 0.04)
            };
            let plane = [mean + up, along(&|q| q.0), along(&|q| q.1)];
            let plain = SandPlain {
                at,
                radius_m: r,
                plane,
                seed,
            };
            best = Some((score, plain));
        }
    }
    best.map(|b| b.1)
}

/// Makes the plain in the ground.
pub fn stamp(h: &mut HeightMap, plain: &SandPlain) {
    let (n, spacing) = (h.size, h.spacing);
    let half = n as f32 * 0.5;
    h.data.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        let wz = (z as f32 - half) * spacing;
        for (x, y) in row.iter_mut().enumerate() {
            *y = plain.height((x as f32 - half) * spacing, wz, *y);
        }
    });
}

/// The shape of the ridges of one zone.
struct Ridges {
    seed: u32,
    height: f32,
    apart: f32,
    wind: (f32, f32),
}

impl Ridges {
    fn new(seed: u32, height: f32) -> Self {
        let (s, c) = sin_cos(std::f32::consts::TAU * hash01(3, 1, seed ^ 0xD0E5_0001));
        Self {
            seed,
            height,
            apart: height * APART,
            wind: (c, s),
        }
    }

    /// The crest of ridge `k` at `v` metres along it: how far down the wind it
    /// is, and how high a part of the full height.
    fn crest(&self, k: i32, v: f32) -> (f32, f32) {
        let l = self.apart;
        let at = k as f32;
        let high = gradient_noise(v / (1.5 * l), at * 7.31, self.seed ^ 0xD0E5_0002).value;
        let high = smooth(-0.55, 0.45, high);
        let bend = gradient_noise(v / (4.5 * l), at * 0.31, self.seed ^ 0xD0E5_0003).value;
        let step = 0.3 * (hash01(k, 5, self.seed ^ 0xD0E5_0004) - 0.5);
        // The low parts run ahead: horns.
        (
            (at + step + 1.2 * bend + 0.75 * (0.6 - high)) * l,
            0.25 + 0.75 * high,
        )
    }

    /// The height of the sand at a place, for `supply` 0 to 1. `lie` is the
    /// slope of the ground below along x and z.
    fn height_at(&self, x: f32, z: f32, supply: f32, lie: (f32, f32)) -> f32 {
        let (u, v) = (
            x * self.wind.0 + z * self.wind.1,
            z * self.wind.0 - x * self.wind.1,
        );
        // Where the ground goes down along the wind, the fall is less steep
        // over the ground: the slide of sand stays at its own angle.
        let fall = (FALL + (lie.0 * self.wind.0 + lie.1 * self.wind.1).min(0.0)).max(0.25);
        let k = (u / self.apart).round() as i32;
        let mut best = 0.0_f32;
        for k in k - 2..=k + 2 {
            let (at, part) = self.crest(k, v);
            let high = self.height * part * supply;
            let d = u - at;
            // A slope of the crest line makes the fall steeper than it is
            // along the wind.
            if d > high / fall * 1.6 || d < -LONG * high {
                continue;
            }
            let t = (1.0 + d / (LONG * high).max(0.1)).min(1.0);
            let up = high * (0.55 * t + 0.45 * t * t * (3.0 - 2.0 * t));
            let lean = self.crest(k, v + 1.0).0 - at;
            let down = high - d * fall / (1.0 + lean * lean).sqrt();
            // The two sides meet in a crest some samples wide: a sharper one
            // shows as teeth.
            let k = CREST_M.min(0.3 * high).max(1e-3);
            let near = (1.0 - (up - down).abs() / k).max(0.0);
            best = best.max(up.min(down) - 0.25 * k * near * near);
        }
        best
    }
}

/// Lays the dunes on the flat dry ground of a zone. Call it once, after the
/// ledges and before the obstacles.
pub fn lay_dunes(zone: &mut Zone, caves: Option<&Caves>, p: &DuneParams) {
    if p.height_m <= 0.0 || p.share <= 0.0 {
        return;
    }
    let (size, spacing, seed) = (zone.heights.size, zone.heights.spacing, zone.seed);
    let n = size.div_ceil(CELL);
    // The big shape of the ground: sand hides the small one.
    let mean: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|c| {
            let (x0, z0) = (c % n * CELL, c / n * CELL);
            let (x1, z1) = ((x0 + CELL).min(size), (z0 + CELL).min(size));
            let sum: f32 = (z0..z1)
                .map(|z| {
                    zone.heights.data[z * size + x0..z * size + x1]
                        .iter()
                        .sum::<f32>()
                })
                .sum();
            sum / ((x1 - x0) * (z1 - z0)) as f32
        })
        .collect();
    let get = |x: isize, z: isize| {
        let i = |a: isize| a.clamp(0, n as isize - 1) as usize;
        mean[i(z) * n + i(x)]
    };
    let ridges = Ridges::new(seed, p.height_m);
    let far = CragParams {
        water_gap_m: WATER_M,
        start_gap_m: START_M,
        mouth_gap_m: 12.0,
        roof_m: 0.0,
        fade_m: 24.0,
        ..CragParams::default()
    };
    let room = far_and_dry(zone, caves, &far);
    let half = size as f32 * 0.5;
    let world = |i: f32| (i - half) * spacing;
    // How much sand lies in each cell.
    let lie: Vec<(f32, f32)> = (0..n * n)
        .into_par_iter()
        .map(|c| {
            let (x, z) = ((c % n) as isize, (c / n) as isize);
            let run = 4.0 * CELL as f32 * spacing;
            (
                (get(x + 2, z) - get(x - 2, z)) / run,
                (get(x, z + 2) - get(x, z - 2)) / run,
            )
        })
        .collect();
    let plain = zone.sand_plain;
    let supply: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|c| {
            if room[c] <= 0.0 {
                return 0.0;
            }
            let flat = 1.0 - smooth(FLAT.0, FLAT.1, lie[c].0.hypot(lie[c].1));
            let at = |i: usize| world((i as f32 + 0.5) * CELL as f32);
            let field =
                gradient_noise(at(c % n) / 340.0, at(c / n) / 340.0, seed ^ 0xD0E5_0005).value;
            let field = smooth(-0.1, 0.25, field + (p.share - 0.5) * 0.9);
            let on = plain.map_or(0.0, |s| {
                1.0 - smooth(0.8, 1.25, s.far(at(c % n), at(c / n)))
            });
            room[c] * flat * field.max(on)
        })
        .collect();
    let old = &zone.heights.data;
    let rows: Vec<(Vec<f32>, Vec<u8>)> = (0..size)
        .into_par_iter()
        .map(|z| {
            let line = &old[z * size..(z + 1) * size];
            let sand = read_row(&supply, n, CELL, z, size);
            let mut new = line.to_vec();
            let mut deep = vec![0_u8; size];
            if sand.iter().all(|s| *s <= 0.0) {
                return (new, deep);
            }
            let base = read_row(&mean, n, CELL, z, size);
            for x in 0..size {
                let s = sand[x];
                if s <= 0.02 {
                    continue;
                }
                let dune = ridges.height_at(
                    world(x as f32),
                    world(z as f32),
                    s,
                    lie[z / CELL * n + x / CELL],
                );
                // Between the dunes the old ground shows, and so do its
                // highest lumps.
                let top = base[x] + dune - 0.5 - 4.0 * (1.0 - smooth(0.0, 0.3, s));
                let over = top - line[x];
                if over > 0.0 {
                    new[x] = top;
                    deep[x] = (over * 2.0 * 255.0).min(255.0) as u8;
                }
            }
            (new, deep)
        })
        .collect();
    zone.dunes = Vec::with_capacity(size * size);
    for (z, (new, deep)) in rows.into_iter().enumerate() {
        zone.heights.data[z * size..(z + 1) * size].copy_from_slice(&new);
        zone.dunes.extend_from_slice(&deep);
    }
    zone.water.devils = devils(zone);
    zone.water.dust = p.dust;
}

/// The most dust devils, and how far they are apart, in metres.
const DEVILS: usize = 4;
const DEVILS_APART_M: f32 = 110.0;

/// The places where the hot sand sends up a dust devil: `x`, `y`, `z` and its
/// height in metres.
fn devils(zone: &Zone) -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = Vec::new();
    let half = zone.heights.world_size() * 0.5;
    for i in 0..1500 {
        let r = |salt: i32| hash01(i, salt, zone.seed ^ 0xDE71);
        let [x, z] = [1, 2].map(|k| (r(k) * 2.0 - 1.0) * half * 0.6);
        let on = |dx: f32, dz: f32| zone.dune_at(x + dx, z + dz) > 0.4;
        let sand = [
            (0.0, 0.0),
            (20.0, 0.0),
            (-20.0, 0.0),
            (0.0, 20.0),
            (0.0, -20.0),
        ];
        let clear = |d: &[f32; 4]| (d[0] - x).hypot(d[2] - z) > DEVILS_APART_M;
        if sand.iter().filter(|q| on(q.0, q.1)).count() < 4 || !out.iter().all(clear) {
            continue;
        }
        let ground = |q: &(f32, f32)| zone.heights.sample_world(x + q.0, z + q.1);
        let y = sand.iter().map(ground).sum::<f32>() / sand.len() as f32;
        out.push([x, y, z, 22.0 + 30.0 * r(3)]);
        if out.len() == DEVILS {
            break;
        }
    }
    out
}

/// The ripples on the sand: the side of the tile in metres and in pixels, and
/// the ripples along it. The wind makes them just as it makes the dunes, but
/// a hop of the grains sets their size, so they are small.
pub const RIPPLE_TILE_M: f32 = 8.0;
pub const RIPPLE_TILE_PX: usize = 256;
const RIPPLES: f32 = 17.0;
const RIPPLE_HIGH_M: f32 = 0.035;

/// The way of the wind of a zone, as x and z.
pub fn wind(seed: u32) -> [f32; 2] {
    let r = Ridges::new(seed, 1.0);
    [r.wind.0, r.wind.1]
}

/// The tile of the ripples as RGBA bytes: red is the tone (the mean is near
/// 128), green and blue are the slope along and across the wind (128 is flat,
/// 255 is a slope of 1), alpha is full.
pub fn ripples() -> Vec<u8> {
    let n = RIPPLE_TILE_PX;
    let turn = std::f32::consts::TAU / RIPPLE_TILE_M;
    let wave = |a: f32, b: f32, at: f32, x: f32, z: f32| sin_cos(turn * (a * x + b * z) + at).0;
    // The ripples bend, end and join.
    let high = |x: f32, z: f32| {
        let bend = 0.9 * wave(1.0, 2.0, 0.3, x, z)
            + 0.7 * wave(-2.0, 3.0, 1.1, x, z)
            + 0.45 * wave(3.0, -5.0, 2.2, x, z);
        let at = turn * RIPPLES * x + bend;
        // Soft up the wind, steep down the wind.
        let ridge = sin_cos(at + 0.45 * sin_cos(at).1).0;
        ridge * (0.75 + 0.25 * wave(2.0, 4.0, 0.9, x, z))
    };
    let px = RIPPLE_TILE_M / n as f32;
    (0..n * n)
        .flat_map(|i| {
            let (x, z) = ((i % n) as f32 * px, (i / n) as f32 * px);
            let slope = |a: f32, b: f32| {
                let s = (b - a) * RIPPLE_HIGH_M * 0.5 / (2.0 * px);
                (128.0 + 127.0 * s.clamp(-1.0, 1.0)).round() as u8
            };
            [
                (128.0 + 9.0 * high(x, z)).round() as u8,
                slope(high(x - px, z), high(x + px, z)),
                slope(high(x, z - px), high(x, z + px)),
                255,
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sand is soft up the wind and as steep as loose sand down the wind,
    /// and never steeper.
    #[test]
    fn dust_devils_stand_on_the_sand() {
        let mut p = crate::highlands::HighlandsParams::default();
        p.dunes.height_m = 6.0;
        let mut zone = crate::highlands::generate(21, 1024, 2.0, &p);
        lay_dunes(&mut zone, None, &p.dunes);
        assert!(!zone.water.devils.is_empty());
        for d in &zone.water.devils {
            assert!((zone.heights.sample_world(d[0], d[2]) - d[1]).abs() < 9.0);
            assert!((22.0..=52.0).contains(&d[3]));
        }
        let first = zone.water.devils.clone();
        assert_eq!(first, devils(&zone));
    }

    #[test]
    fn a_dune_has_a_soft_and_a_steep_side() {
        for seed in [1, 2, 3] {
            let r = Ridges::new(seed, 7.0);
            let (mut most_up, mut most_down, mut top) = (0.0_f32, 0.0_f32, 0.0_f32);
            for i in 0..90_000 {
                let (x, z) = ((i % 300) as f32 * 1.7, (i / 300) as f32 * 1.7);
                let h = r.height_at(x, z, 1.0, (0.0, 0.0));
                let down = r.height_at(x + 0.1 * r.wind.0, z + 0.1 * r.wind.1, 1.0, (0.0, 0.0));
                let slope = (down - h) / 0.1;
                top = top.max(h);
                // Not over a crest or into the next dune.
                if h > 0.5 && down > 0.5 {
                    most_up = most_up.max(slope);
                    most_down = most_down.max(-slope);
                }
            }
            assert!(top > 6.0 && top <= 7.0, "{top}");
            assert!((0.5..0.63).contains(&most_down), "{most_down}");
            assert!(most_up < 0.7, "{most_up}");
        }
    }

    #[test]
    fn the_ripples_fit_to_themselves_and_keep_the_colour() {
        let t = ripples();
        let n = RIPPLE_TILE_PX;
        for c in 0..3 {
            let mean = t
                .iter()
                .skip(c)
                .step_by(4)
                .map(|&v| f32::from(v))
                .sum::<f32>()
                / (n * n) as f32;
            assert!((mean - 128.0).abs() < 1.5, "{mean} in {c}");
        }
        // The first column follows the last one as any column follows another.
        let jump = |a: usize, b: usize| {
            (0..n)
                .map(|z| (i32::from(t[(z * n + a) * 4]) - i32::from(t[(z * n + b) * 4])).abs())
                .max()
                .unwrap()
        };
        assert!(jump(n - 1, 0) <= (1..n).map(|x| jump(x - 1, x)).max().unwrap());
    }
}

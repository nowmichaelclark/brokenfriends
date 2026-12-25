//! Terraces of a hot spring (`plan/mineral-worlds.md`).
//!
//! Hot water that comes out of the ground is full of mineral. It cools and
//! loses gas as it runs, and the mineral falls out: most of it where the
//! water runs fast and thin, at the edge of a pool. So the edge grows, the
//! pool behind it gets level, and the slope turns into stairs of shallow
//! pools (Mammoth Hot Springs, Pamukkale). Some mineral worlds have one to
//! three such places on their gentle slopes.
//!
//! A terrace is a set of basins, laid along the slope like the scales of a
//! fish. Each basin is flat, on the height of the ground at its middle, with
//! a rim at its lower side. The pools are ponds of the zone (`water.rs`).

use crate::caves::Caves;
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::looks::Rgb;
use crate::noise::{gradient_noise, hash01};
use crate::water::{look_values, Look, Water, WaterBody, WaterKind};

/// The most terraces of a zone.
const MOST: usize = 3;
/// Two terraces are at least this far apart, in metres.
const APART_M: f32 = 160.0;
/// The distance between two places that are tried.
const GRID_M: f32 = 12.0;
/// The radius of a terrace: least and most.
const RADIUS_M: (f32, f32) = (19.0, 42.0);
/// The size of a basin along the slope and down it.
const BASIN_M: [f32; 2] = [13.5, 9.5];
/// The slope of the ground (rise over run): least, most.
const SLOPE: (f32, f32) = (0.07, 0.21);
/// The width of a rim, and its height over the water.
const RIM_M: (f32, f32) = (1.9, 0.08);
/// The face between two basins: how wide it is in the higher basin and in the
/// lower one. The samples of the ground are 1 m apart, so a face with no width
/// had teeth like a saw.
const FACE_M: (f32, f32) = (0.6, 1.5);
/// The depth of the pools: least and most. The bear is 0.4 m tall.
const DEPTH_M: (f32, f32) = (0.32, 0.75);
/// A terrace goes over into the slope over this width.
const SIDE_M: f32 = 6.0;
/// A pool has at least this many samples.
const POOL_MIN: usize = 7;
/// The temperature of its water (0 to 1). Other water is rarely so hot.
pub const HOT: f32 = 0.98;
/// A terrace is this far from other water, from cave mouths and from caves
/// under it.
const CLEAR_M: f32 = 14.0;

/// The water of the terraces of a world, by the name of its ground colours.
pub fn terrace_look(ground_name: &str) -> Option<Look> {
    match ground_name {
        "salt pan" => Some(Look::PinkBrine),
        "copper" => Some(Look::CopperBlue),
        "teal salt" | "olivine" | "sulphur" => Some(Look::CraterBlue),
        _ => None,
    }
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One basin: its middle (x, z) and its height.
type Basin = ([f32; 2], f32);

/// One terrace.
#[derive(Clone, Debug, PartialEq)]
pub struct Terrace {
    pub at: [f32; 2],
    pub radius_m: f32,
    /// The way down the slope (unit).
    pub down: [f32; 2],
    /// The basins, by their row and place in the pattern.
    basins: std::collections::BTreeMap<(i32, i32), Basin>,
    seed: u32,
}

/// The ground of a terrace at a place.
struct Stair {
    /// The height of the basin here.
    level: f32,
    /// The distance to the next basin, in metres.
    edge_m: f32,
    /// How much higher the next basin is.
    up_m: f32,
    /// How much of the ground the terrace takes, 0 to 1.
    part: f32,
    /// The basin.
    id: (i32, i32),
}

impl Terrace {
    fn new(h: &HeightMap, at: [f32; 2], radius_m: f32, down: [f32; 2], seed: u32) -> Self {
        let mut t = Self {
            at,
            radius_m,
            down,
            basins: Default::default(),
            seed,
        };
        let n = [0, 1].map(|k| (radius_m / BASIN_M[k]).ceil() as i32 + 2);
        for row in -n[1]..=n[1] {
            for i in -n[0]..=n[0] {
                let r = |salt: u32| hash01(row * 131 + i, salt as i32, seed) - 0.5;
                // Each row is moved by half a basin, as the scales of a fish.
                let shift = 0.5 * (row & 1) as f32;
                let a = (i as f32 + shift + 0.45 * r(1)) * BASIN_M[0];
                let b = (row as f32 + 0.5 * r(2)) * BASIN_M[1];
                let [x, z] = t.world(a, b);
                t.basins.insert((row, i), ([x, z], smooth_ground(h, x, z)));
            }
        }
        t
    }

    /// The place (x, z) that is `a` along the slope and `b` down it.
    fn world(&self, a: f32, b: f32) -> [f32; 2] {
        let d = self.down;
        [
            self.at[0] - d[1] * a + d[0] * b,
            self.at[1] + d[0] * a + d[1] * b,
        ]
    }

    fn stair(&self, x: f32, z: f32) -> Option<Stair> {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let far = dx.hypot(dz);
        let wild = 5.0 * gradient_noise(x / 15.0, z / 15.0, self.seed ^ 0x3A).value;
        let part = 1.0 - smooth(self.radius_m - SIDE_M, self.radius_m, far + wild);
        if part <= 0.0 {
            return None;
        }
        // The edges of the basins are bows.
        let warp = |salt: u32| 2.3 * gradient_noise(x / 6.0, z / 6.0, self.seed ^ salt).value;
        let (px, pz) = (dx + warp(0x11), dz + warp(0x12));
        let d = self.down;
        let (a, b) = (-d[1] * px + d[0] * pz, d[0] * px + d[1] * pz);
        let row = (b / BASIN_M[1]).round() as i32;
        let i = (a / BASIN_M[0]).round() as i32;
        // The two nearest basins, with a metric that is round in the pattern.
        let mut near = [(f32::MAX, (0, 0), 0.0f32); 2];
        for r in row - 2..=row + 2 {
            for k in i - 2..=i + 2 {
                let Some(([bx, bz], y)) = self.basins.get(&(r, k)) else {
                    continue;
                };
                let (ex, ez) = (self.at[0] + px - bx, self.at[1] + pz - bz);
                let (ea, eb) = (-d[1] * ex + d[0] * ez, d[0] * ex + d[1] * ez);
                let l = (ea * BASIN_M[1] / BASIN_M[0]).hypot(eb);
                if l < near[0].0 {
                    near[1] = near[0];
                    near[0] = (l, (r, k), *y);
                } else if l < near[1].0 {
                    near[1] = (l, (r, k), *y);
                }
            }
        }
        (near[1].0 < f32::MAX).then(|| Stair {
            level: near[0].2,
            edge_m: 0.5 * (near[1].0 - near[0].0),
            up_m: near[1].2 - near[0].2,
            part,
            id: near[0].1,
        })
    }

    /// The samples of the map in reach.
    fn samples(&self, h: &HeightMap) -> Vec<usize> {
        let (half, n) = (h.size as f32 * 0.5, h.size as isize);
        let r = ((self.radius_m + 5.0) / h.spacing).ceil() as isize;
        let c = self.at.map(|v| (v / h.spacing + half).round() as isize);
        let mut out = Vec::new();
        for z in (c[1] - r).max(1)..=(c[1] + r).min(n - 2) {
            for x in (c[0] - r).max(1)..=(c[0] + r).min(n - 2) {
                out.push((z * n + x) as usize);
            }
        }
        out
    }
}

fn place(h: &HeightMap, i: usize) -> (f32, f32) {
    let half = h.size as f32 * 0.5;
    (
        ((i % h.size) as f32 - half) * h.spacing,
        ((i / h.size) as f32 - half) * h.spacing,
    )
}

/// The mean height of the ground round a place.
fn smooth_ground(h: &HeightMap, x: f32, z: f32) -> f32 {
    let r = 2.5;
    let ring = [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)];
    let sum: f32 = ring.iter().map(|(a, b)| h.sample_world(x + a, z + b)).sum();
    (sum + 2.0 * h.sample_world(x, z)) / 6.0
}

/// The slope of the ground round a place, measured over `r` metres.
fn gradient(h: &HeightMap, x: f32, z: f32, r: f32) -> [f32; 2] {
    [
        (h.sample_world(x + r, z) - h.sample_world(x - r, z)) / (2.0 * r),
        (h.sample_world(x, z + r) - h.sample_world(x, z - r)) / (2.0 * r),
    ]
}

/// How good a place is for a terrace of radius `r`, or `None`.
fn score(zone: &Zone, caves: &Caves, x: f32, z: f32, r: f32) -> Option<(f32, [f32; 2])> {
    let h = &zone.heights;
    let g = gradient(h, x, z, r);
    let slope = g[0].hypot(g[1]);
    if !(SLOPE.0..SLOPE.1).contains(&slope) {
        return None;
    }
    let y = h.sample_world(x, z);
    // The ground is nearly one plane, and nothing else is there.
    let mut rough = 0.0f32;
    for k in 0..16 {
        let (s, c) = crate::detmath::sin_cos(k as f32 * std::f32::consts::TAU / 16.0);
        for part in [0.35, 0.7, 1.0] {
            let (a, b) = (c * r * part, s * r * part);
            let (px, pz) = (x + a, z + b);
            rough = rough.max((h.sample_world(px, pz) - y - g[0] * a - g[1] * b).abs());
            let water = &zone.water;
            let (qx, qz) = (x + c * (r * part + CLEAR_M), z + s * (r * part + CLEAR_M));
            for (wx, wz) in [(px, pz), (qx, qz)] {
                if water
                    .nearest_sample(wx, wz)
                    .is_none_or(|(i, j)| water.level_at_sample(i, j).is_some())
                {
                    return None;
                }
            }
            if caves.wall_value([px, h.sample_world(px, pz) - CLEAR_M * 0.5, pz]) < 2.0 {
                return None;
            }
        }
    }
    let mouths = caves.systems.iter().flat_map(|s| &s.mouths);
    let falls = zone.water.falls.iter().flat_map(|f| &f.path);
    let clear = r + CLEAR_M;
    if rough > 0.16 * r
        || mouths
            .into_iter()
            .any(|m| (m.pos[0] - x).hypot(m.pos[2] - z) < clear + m.radius_m)
        || falls
            .into_iter()
            .any(|q| (q[0] - x).hypot(q[2] - z) < clear + 6.0)
    {
        return None;
    }
    let l = slope.max(1e-4);
    let steep = 1.0 - (slope - 0.13).abs() / 0.08;
    Some((
        steep + 2.0 * r / RADIUS_M.1 - rough / (0.16 * r),
        [-g[0] / l, -g[1] / l],
    ))
}

/// Builds the terraces of a zone: the ground and the pools.
pub(crate) fn build(zone: &mut Zone, caves: &Caves, look: Look) {
    let seed = zone.seed ^ 0x7E44_ACE5;
    let safe = caves.safe_radius_m - RADIUS_M.1;
    let n = (safe / GRID_M).floor() as i32;
    let mut found = Vec::new();
    for iz in -n..=n {
        for ix in -n..=n {
            let r = |salt: u32| hash01(ix, iz, seed ^ salt);
            let (x, z) = (
                (ix as f32 + r(1) - 0.5) * GRID_M,
                (iz as f32 + r(2) - 0.5) * GRID_M,
            );
            if x.hypot(z) > safe {
                continue;
            }
            let radius = RADIUS_M.0 + (RADIUS_M.1 - RADIUS_M.0) * r(3);
            if let Some((s, down)) = score(zone, caves, x, z, radius) {
                found.push((s + 0.8 * r(4), [x, z], radius, down));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let want = 1 + (hash01(1, 2, seed) * MOST as f32) as usize;
    let mut made: Vec<Terrace> = Vec::new();
    for (_, at, radius, down) in found {
        if made.len() >= want.min(MOST) {
            break;
        }
        if made
            .iter()
            .any(|t| (t.at[0] - at[0]).hypot(t.at[1] - at[1]) < APART_M)
        {
            continue;
        }
        let own = seed ^ (made.len() as u32 + 1).wrapping_mul(0x9E37_79B9);
        let t = Terrace::new(&zone.heights, at, radius, down, own);
        shape(&t, &mut zone.heights, &mut zone.water, look, zone.seed);
        made.push(t);
    }
    zone.water.terraces = made;
}

/// Shapes the ground of a terrace and fills its pools.
fn shape(t: &Terrace, h: &mut HeightMap, water: &mut Water, look: Look, seed: u32) {
    let n = h.size;
    if water.owner.is_empty() {
        water.owner = vec![0; n * n];
        water.size = n;
        water.spacing = h.spacing;
    }
    let mut pools: std::collections::BTreeMap<(i32, i32), Vec<usize>> = Default::default();
    // The basins that go out of the terrace hold no water.
    let mut cut = std::collections::BTreeSet::new();
    let mut ground = Vec::new();
    for i in t.samples(h) {
        let (x, z) = place(h, i);
        let Some(s) = t.stair(x, z) else {
            continue;
        };
        let g = h.data[i];
        // The floor goes down from the rim.
        let own = hash01(s.id.0, s.id.1, t.seed ^ 0xDE);
        let deep = DEPTH_M.0 + (DEPTH_M.1 - DEPTH_M.0) * own;
        let (face, start) = if s.up_m > 0.0 {
            (FACE_M.1, FACE_M.1)
        } else {
            (FACE_M.0, RIM_M.0)
        };
        // The rim goes over into the floor with no step: so the shore, which
        // is where the ground crosses the water, is a smooth line.
        let bowl = smooth(start - 0.5, start + 2.0, s.edge_m);
        let y = s.level + RIM_M.1 - (RIM_M.1 + deep) * bowl
            + 0.5 * s.up_m * (1.0 - smooth(0.0, face, s.edge_m));
        let dry = y > s.level - 0.02;
        if s.part < 1.0 {
            cut.insert(s.id);
        } else if !dry {
            pools.entry(s.id).or_default().push(i);
        }
        ground.push((i, g + (y - g) * s.part));
    }
    for (i, y) in ground {
        h.data[i] = y;
    }
    let mut rims = Vec::new();
    for (id, wet) in pools.into_iter().filter(|(id, _)| !cut.contains(id)) {
        let level = t.basins[&id].1;
        let wet = largest_part(&wet, n);
        if wet.len() < POOL_MIN || water.bodies.len() + 2 >= u16::MAX as usize {
            continue;
        }
        let number = water.bodies.len() as u32;
        let (mut min, mut max) = ((u32::MAX, u32::MAX), (0, 0));
        let mut deepest = (0.0f32, (0, 0));
        for &i in &wet {
            let (x, z) = ((i % n) as u32, (i / n) as u32);
            min = (min.0.min(x), min.1.min(z));
            max = (max.0.max(x), max.1.max(z));
            if level - h.data[i] > deepest.0 {
                deepest = (level - h.data[i], (x, z));
            }
            water.owner[i] = number as u16 + 1;
        }
        rims.push((level, wet.clone()));
        let first = wet[0];
        let v = look_values(look, first as u32, seed);
        water.bodies.push(WaterBody {
            number,
            kind: WaterKind::Pond,
            level,
            spill: level + RIM_M.1,
            spill_sample: ((first % n) as u32, (first / n) as u32),
            deepest_sample: deepest.1,
            min,
            max,
            wet_samples: wet.len() as u32,
            area_m2: wet.len() as f32 * h.spacing * h.spacing,
            max_depth_m: deepest.0,
            fill_part: 1.0,
            look,
            deep_colour: v.deep_colour,
            clarity_m: v.clarity_m,
            viscosity: look.viscosity(),
            density: v.density,
            temperature: HOT,
            flow_mps: 0.0,
        });
    }
    // The rim holds the water on all sides. It is two samples wide: the sheet
    // of the water ends under the first one (`water_mesh.rs`).
    for (level, wet) in rims {
        for &i in &wet {
            for k in (-2..=2).flat_map(|z: isize| (-2..=2).map(move |x| z * n as isize + x)) {
                let k = (i as isize + k) as usize;
                if water.owner[k] == 0 {
                    h.data[k] = h.data[k].max(level + RIM_M.1 * 0.6);
                }
            }
        }
    }
}

/// The largest group of samples that touch each other.
fn largest_part(wet: &[usize], n: usize) -> Vec<usize> {
    let mut left: std::collections::BTreeSet<usize> = wet.iter().copied().collect();
    let mut best = Vec::new();
    while let Some(first) = left.pop_first() {
        let (mut part, mut at) = (vec![first], 0);
        while at < part.len() {
            let i = part[at];
            at += 1;
            for k in [i - 1, i + 1, i - n, i + n] {
                if left.remove(&k) {
                    part.push(k);
                }
            }
        }
        if part.len() > best.len() {
            best = part;
        }
    }
    best.sort_unstable();
    best
}

/// Paints the mineral of the terraces: pale, with the rims lightest, and with
/// streaks of the living things that like warm water.
pub(crate) fn paint(water: &Water, h: &HeightMap, stone: Rgb, out: &mut [[u8; 3]]) {
    let warm = [0.80, 0.52, 0.28];
    for t in &water.terraces {
        for i in t.samples(h) {
            let (x, z) = place(h, i);
            let Some(s) = t.stair(x, z) else {
                continue;
            };
            let rim = 1.0 - smooth(0.3, 1.8, s.edge_m);
            let d = t.down;
            let (a, b) = (-d[1] * x + d[0] * z, d[0] * x + d[1] * z);
            let turn = 2.0 * gradient_noise(x / 6.0, z / 6.0, t.seed ^ 0x58).value;
            let streak = gradient_noise((a + turn) / 2.2, b / 13.0, t.seed ^ 0x57).value;
            // It lives in the warm water that runs over the rims.
            let live = smooth(0.0, 0.6, streak) * 0.5 * (0.35 + 0.65 * rim);
            for c in 0..3 {
                let v = (stone[c] + (warm[c] - stone[c]) * live) * (0.84 + 0.16 * rim) * 255.0;
                let was = out[i][c] as f32;
                out[i][c] = (was + (v - was) * 0.95 * s.part).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plane that goes down to +x, with one terrace on it.
    fn slope() -> (HeightMap, Water) {
        let mut h = HeightMap::new(128, 1.0);
        for i in 0..h.data.len() {
            h.data[i] = 50.0 - 0.14 * place(&h, i).0;
        }
        let mut water = Water::default();
        let t = Terrace::new(&h, [3.0, -4.0], 36.0, [1.0, 0.0], 7);
        shape(&t, &mut h, &mut water, Look::CopperBlue, 7);
        water.terraces.push(t);
        (h, water)
    }

    #[test]
    fn the_pools_of_a_terrace_hold_their_water() {
        let (h, water) = slope();
        assert!(water.bodies.len() >= 6, "{} pools", water.bodies.len());
        let n = h.size;
        for (i, &o) in water.owner.iter().enumerate().filter(|(_, &o)| o != 0) {
            let level = water.bodies[o as usize - 1].level;
            assert!(h.data[i] < level, "dry ground in a pool");
            for k in [
                i - 1,
                i + 1,
                i - n,
                i + n,
                i - 2,
                i + 2,
                i - 2 * n,
                i + 2 * n,
            ] {
                assert!(
                    water.owner[k] == o || (water.owner[k] == 0 && h.data[k] > level),
                    "a pool runs out at {:?}",
                    place(&h, k)
                );
            }
        }
    }

    #[test]
    fn a_terrace_goes_down_in_steps_the_bear_can_wade() {
        let (h, water) = slope();
        let mut levels: Vec<f32> = water.bodies.iter().map(|b| b.level).collect();
        levels.sort_by(f32::total_cmp);
        assert!(levels[levels.len() - 1] - levels[0] > 3.0);
        for b in &water.bodies {
            assert!(
                b.max_depth_m <= DEPTH_M.1 + 0.01,
                "{} m deep",
                b.max_depth_m
            );
        }
        // Nothing outside the terrace moves.
        for (i, y) in h.data.iter().enumerate() {
            let (x, z) = place(&h, i);
            if (x - 3.0).hypot(z + 4.0) > 48.0 {
                assert_eq!(*y, 50.0 - 0.14 * x);
            }
        }
    }

    #[test]
    fn the_same_seed_makes_the_same_terrace() {
        assert_eq!(slope(), slope());
    }

    #[test]
    fn plain_worlds_have_no_terraces() {
        for p in crate::looks::PALETTES {
            assert!(terrace_look(p.name).is_none() || p.ground.seam_part > 0.0);
        }
    }
}

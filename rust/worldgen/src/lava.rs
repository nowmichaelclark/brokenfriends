//! Lava flows (`plan/mineral-worlds.md`): black tongues of young rock that ran
//! down a slope from a small cone, with light in their cracks near the top.
//!
//! A real flow keeps to the way of the water, so it goes down the slope from
//! its vent. Its sides cool first and stand up as banks (levees), and the hot
//! rock runs between them. At the end it spreads into a round, thick toe, where
//! fresh rock breaks out again. The skin cools to a black crust that cracks
//! into plates, and the hot rock shows in the cracks.
//!
//! The flows come after the water, the caves, the ledges and the dunes, and
//! they keep away from all of them.

use crate::caves::Caves;
use crate::crags::{far_and_dry, CragParams, CELL};
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};

/// The settings of the lava flows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LavaParams {
    /// The most flows of a zone. 0: none.
    pub flows: u32,
    /// The half width of a flow in metres.
    pub half_width_m: f32,
    /// How hot the flows are, 0 (old and black) to 1.
    pub heat: f32,
}

/// The lava of a zone: how much of the ground it covers and how hot it is, for
/// each sample (0 to 255). Both are empty in a zone with none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lava {
    pub cover: Vec<u8>,
    pub heat: Vec<u8>,
    /// The middle of each cone (x, y, z).
    pub vents: Vec<[f32; 3]>,
}

impl Lava {
    /// The map of the heat for the ground shader: its side in cells, and one
    /// byte for each cell of 2 by 2 samples. A crust with no light has 26, a
    /// tenth, and the light starts there. With no lava it is empty.
    pub fn heat_map(&self, size: usize) -> (usize, Vec<u8>) {
        if self.cover.is_empty() {
            return (0, Vec::new());
        }
        let n = size / 2;
        let value = |i: usize| {
            26.0 * f32::from(self.cover[i]) / 255.0 + 229.0 * f32::from(self.heat[i]) / 255.0
        };
        let map = (0..n * n).map(|c| {
            let i = (c / n * 2) * size + c % n * 2;
            (0.25 * (value(i) + value(i + 1) + value(i + size) + value(i + size + 1))) as u8
        });
        (n, map.collect())
    }
}

/// The length of one step of a flow, and the shortest and the longest flow.
const STEP_M: f32 = 4.0;
const LONG_M: (f32, f32) = (70.0, 360.0);
/// The flows start this far apart.
const APART_M: f32 = 220.0;
/// The places that the search looks at.
const TRIES: i32 = 160;
/// The way down at the vent (rise over run).
const SLOPE: (f32, f32) = (0.10, 0.55);
/// How thick a flow is, and how much its banks stand over it, in metres.
const THICK_M: f32 = 1.1;
const BANK_M: f32 = 0.55;
/// The cone: its radius, its height and the radius of its pit.
const CONE_M: f32 = 9.0;
const CONE_HIGH_M: f32 = 3.0;
const PIT_M: f32 = 2.6;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The part of the worlds with this ground that has lava: dark rock that comes
/// out of the deep, and the sulphur of Io.
fn chance_of(ground_name: &str) -> f32 {
    match ground_name {
        "grey basalt" => 0.8,
        "ash plain" => 0.8,
        "sulphur" => 0.6,
        "red canyon" => 0.45,
        "olivine" => 0.3,
        "graphite" => 0.25,
        _ => 0.0,
    }
}

/// Gives a seeded world the lava of its ground. A world with dunes has none.
pub fn with_ground(
    all: &mut crate::highlands::HighlandsParams,
    ground_name: &str,
    draw: &crate::recipe::Draw,
) {
    if all.dunes.height_m > 0.0 || draw.unit("lava.any") >= chance_of(ground_name) {
        return;
    }
    all.lava = LavaParams {
        flows: 2 + (3.0 * draw.unit("lava.flows")) as u32,
        half_width_m: 9.0 + 7.0 * draw.unit("lava.width"),
        heat: 0.7 + 0.3 * draw.unit("lava.heat"),
    };
}

/// The big shape of the ground: the mean of five places.
fn broad(h: &HeightMap, x: f32, z: f32) -> f32 {
    const R: f32 = 9.0;
    let at = |dx: f32, dz: f32| h.sample_world(x + dx, z + dz);
    (at(0.0, 0.0) + at(R, 0.0) + at(-R, 0.0) + at(0.0, R) + at(0.0, -R)) / 5.0
}

/// The way down (a unit vector) and the slope.
fn down(h: &HeightMap, x: f32, z: f32) -> ([f32; 2], f32) {
    const D: f32 = 6.0;
    let gx = (broad(h, x + D, z) - broad(h, x - D, z)) / (2.0 * D);
    let gz = (broad(h, x, z + D) - broad(h, x, z - D)) / (2.0 * D);
    let s = gx.hypot(gz);
    ([-gx / s.max(1e-6), -gz / s.max(1e-6)], s)
}

/// The room at a place, 0 to 1 (`far_and_dry`).
struct Room {
    map: Vec<f32>,
    n: usize,
    cell_m: f32,
    half_m: f32,
}

impl Room {
    fn at(&self, x: f32, z: f32) -> f32 {
        let i = |w: f32| ((w + self.half_m) / self.cell_m).floor();
        let (cx, cz) = (i(x), i(z));
        let n = self.n as f32;
        if cx < 0.0 || cz < 0.0 || cx >= n || cz >= n {
            return 0.0;
        }
        self.map[cz as usize * self.n + cx as usize]
    }
}

/// The way of a flow from its vent.
fn way(h: &HeightMap, room: &Room, from: [f32; 2], seed: u32) -> Vec<[f32; 2]> {
    let mut path = vec![from];
    let mut dir = down(h, from[0], from[1]).0;
    let mut flat = 0;
    while (path.len() as f32) * STEP_M < LONG_M.1 {
        let p = path[path.len() - 1];
        let (low, slope) = down(h, p[0], p[1]);
        // Slow bends, and more of them on flat ground.
        let bend = gradient_noise(p[0] / 45.0, p[1] / 45.0, seed ^ 0x1A7A_0001).value * 0.5;
        let pull = smooth(0.0, 0.15, slope);
        let v = [
            dir[0] * 0.8 + low[0] * pull - dir[1] * bend,
            dir[1] * 0.8 + low[1] * pull + dir[0] * bend,
        ];
        let l = v[0].hypot(v[1]).max(1e-6);
        dir = [v[0] / l, v[1] / l];
        let q = [p[0] + dir[0] * STEP_M, p[1] + dir[1] * STEP_M];
        flat = if slope < 0.03 { flat + 1 } else { 0 };
        if room.at(q[0], q[1]) < 0.15
            || flat > 6
            || broad(h, q[0], q[1]) > broad(h, p[0], p[1]) + 0.3
        {
            break;
        }
        path.push(q);
    }
    path
}

/// The distance from a place to a way, and how far down the way that is.
fn along(path: &[[f32; 2]], x: f32, z: f32) -> (f32, f32) {
    let mut best = (f32::MAX, 0.0);
    for (i, w) in path.windows(2).enumerate() {
        let (ax, az) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let t = (((x - w[0][0]) * ax + (z - w[0][1]) * az) / (ax * ax + az * az)).clamp(0.0, 1.0);
        let d = (x - w[0][0] - ax * t).hypot(z - w[0][1] - az * t);
        if d < best.0 {
            best = (d, (i as f32 + t) * STEP_M);
        }
    }
    best
}

/// Lays the flows on the ground. Call it once, after the dunes.
pub fn lay_lava(zone: &mut Zone, caves: Option<&Caves>, p: &LavaParams) {
    if p.flows == 0 {
        return;
    }
    let (size, spacing, seed) = (zone.heights.size, zone.heights.spacing, zone.seed ^ 0x1A7A);
    let half_m = size as f32 * spacing * 0.5;
    let far = CragParams {
        water_gap_m: 5.0,
        start_gap_m: 24.0,
        mouth_gap_m: 10.0,
        roof_m: 0.0,
        fade_m: 14.0,
        ..CragParams::default()
    };
    let room = Room {
        map: far_and_dry(zone, caves, &far),
        n: size.div_ceil(CELL),
        cell_m: CELL as f32 * spacing,
        half_m,
    };
    // The vents: high places with a long way down, the longest first.
    let mut found: Vec<(f32, Vec<[f32; 2]>)> = (0..TRIES)
        .filter_map(|i| {
            let reach = half_m * 0.55;
            let x = (hash01(i, 1, seed) * 2.0 - 1.0) * reach;
            let z = (hash01(i, 2, seed) * 2.0 - 1.0) * reach;
            let slope = down(&zone.heights, x, z).1;
            if room.at(x, z) < 0.9 || !(SLOPE.0..SLOPE.1).contains(&slope) {
                return None;
            }
            let path = way(&zone.heights, &room, [x, z], seed);
            let long = path.len() as f32 * STEP_M;
            // A flow near the start is found sooner.
            let near = 1.0 - 0.4 * (x.hypot(z) / reach).min(1.0);
            (long >= LONG_M.0).then_some((long * near, path))
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut flows: Vec<Vec<[f32; 2]>> = Vec::new();
    for (_, path) in found {
        let apart = |o: &Vec<[f32; 2]>| {
            (o[0][0] - path[0][0]).hypot(o[0][1] - path[0][1]) >= APART_M
                && path
                    .iter()
                    .step_by(4)
                    .all(|q| along(o, q[0], q[1]).0 > 45.0)
        };
        if flows.len() < p.flows as usize && flows.iter().all(apart) {
            flows.push(path);
        }
    }
    let hot = zone.cones.iter().find(|c| c.hot).copied();
    if flows.is_empty() && hot.is_none() {
        return;
    }
    let mut lava = Lava {
        cover: vec![0; size * size],
        heat: vec![0; size * size],
        vents: Vec::new(),
    };
    for path in &flows {
        let long = (path.len() - 1) as f32 * STEP_M;
        let wide = p.half_width_m * 1.9 + CONE_M;
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for q in path {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k] - wide);
                hi[k] = hi[k].max(q[k] + wide);
            }
        }
        let to_i = |w: f32| (((w + half_m) / spacing).max(0.0) as usize).min(size - 1);
        let vent = path[0];
        let out = {
            let l = (path[1][0] - vent[0]).hypot(path[1][1] - vent[1]);
            [(path[1][0] - vent[0]) / l, (path[1][1] - vent[1]) / l]
        };
        for iz in to_i(lo[1])..=to_i(hi[1]) {
            for ix in to_i(lo[0])..=to_i(hi[0]) {
                let (x, z) = (ix as f32 * spacing - half_m, iz as f32 * spacing - half_m);
                let free = smooth(0.0, 0.5, room.at(x, z));
                if free <= 0.0 {
                    continue;
                }
                let n =
                    |scale: f32, salt: u32| gradient_noise(x / scale, z / scale, seed ^ salt).value;
                let (d, s) = along(path, x, z);
                // Narrow at the vent, wide at the toe, with lobes.
                let t = s / long;
                let w = p.half_width_m * (0.55 + 0.75 * smooth(0.0, 1.0, t) + 0.5 * n(23.0, 3));
                let w = w.max(3.0);
                let r = d / w;
                let body = 1.0 - smooth(0.78, 1.0, r);
                // The banks, in the upper part.
                let bank = smooth(0.45, 0.72, r) * (1.0 - smooth(0.82, 1.0, r));
                let mut up = body * THICK_M * (0.7 + 0.6 * t) * (1.0 + 0.35 * n(7.0, 4))
                    + bank * BANK_M * (1.0 - smooth(0.5, 0.8, t));
                // The cone, open on the side where the lava runs out.
                let (vx, vz) = (x - vent[0], z - vent[1]);
                let v = vx.hypot(vz);
                let open = smooth(0.5, 0.95, (vx * out[0] + vz * out[1]) / v.max(0.01));
                let ring = smooth(CONE_M, PIT_M + 1.4, v) * smooth(PIT_M - 1.0, PIT_M + 1.0, v);
                up += CONE_HIGH_M * ring * (1.0 - 0.8 * open);
                let cone = 1.0 - smooth(CONE_M * 0.7, CONE_M, v);
                let cover = body.max(cone) * free;
                if cover <= 0.004 {
                    continue;
                }
                // Hot between the banks, less with the way, in patches; and
                // hot again where the toe breaks open.
                let core = 1.0 - smooth(0.25, 0.8, r);
                let patch = 0.65 + 0.7 * n(16.0, 5);
                let toe = smooth(0.86, 0.97, t) * smooth(0.0, 0.35, n(11.0, 6));
                let run = (1.0 - t) * (1.0 - 0.4 * t);
                let mut heat = core * (run * patch + 0.75 * toe);
                heat = heat.max(1.0 - smooth(PIT_M * 0.6, PIT_M + 0.6, v));
                let heat = (heat * p.heat * body.max(cone) * free).clamp(0.0, 1.0);
                let i = iz * size + ix;
                zone.heights.data[i] += up * free;
                lava.cover[i] = lava.cover[i].max((cover * 255.0) as u8);
                lava.heat[i] = lava.heat[i].max((heat * 255.0) as u8);
            }
        }
        let y = zone.heights.sample_world(vent[0], vent[1]);
        lava.vents.push([vent[0], y, vent[1]]);
    }
    if let Some(c) = hot {
        // The lake in the bowl of a volcano: plates that drift on the hot rock,
        // brighter where it comes up.
        let (at, bowl) = c.bowl();
        let wide = bowl * 0.8;
        let mid = zone.heights.sample_world(at[0], at[1]);
        let to_i = |w: f32| ((w + half_m) / spacing) as usize;
        for iz in to_i(at[1] - wide)..=to_i(at[1] + wide) {
            for ix in to_i(at[0] - wide)..=to_i(at[0] + wide) {
                let i = iz * size + ix;
                let (x, z) = (ix as f32 * spacing - half_m, iz as f32 * spacing - half_m);
                let over = zone.heights.data[i] - mid;
                let cover = 1.0 - smooth(0.6, 1.4, over);
                let far = (x - at[0]).hypot(z - at[1]) / bowl;
                let n = gradient_noise(x / 21.0, z / 21.0, seed ^ 7).value;
                let heat = cover * (1.0 - 0.45 * smooth(0.1, 0.5, far) + 0.8 * n) * p.heat;
                lava.cover[i] = lava.cover[i].max((cover * 255.0) as u8);
                lava.heat[i] = lava.heat[i].max((heat.clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
        for k in 0..4 {
            let (s, c) = crate::detmath::sin_cos(k as f32 * 1.7);
            let r = 4.5 * k as f32;
            lava.vents.push([at[0] + c * r, mid, at[1] + s * r]);
        }
    }
    zone.water.vents.clone_from(&lava.vents);
    zone.lava = lava;
}

/// The cracks of the crust: the side of the tile in metres and in pixels.
pub const TILE_M: f32 = 12.0;
pub const TILE_PX: usize = 256;
/// The big plates along the tile, and the small ones in them.
const PLATES: (i32, i32) = (7, 17);
/// How far the light of a crack goes, in metres.
const CRACK_M: (f32, f32) = (0.13, 0.06);
/// How deep a crack is for the light on it, in metres.
const DEEP_M: f32 = 0.05;

/// How near a place of the tile is to the edge of a plate: 1 in the crack.
fn crack(x: f32, z: f32, plates: i32, wide_m: f32, salt: u32) -> f32 {
    let step = TILE_M / plates as f32;
    let (cx, cz) = ((x / step).floor() as i32, (z / step).floor() as i32);
    let mut near = [f32::MAX; 2];
    for r in cz - 2..=cz + 2 {
        for c in cx - 2..=cx + 2 {
            let (a, b) = (c.rem_euclid(plates), r.rem_euclid(plates));
            let dx = (c as f32 + 0.1 + 0.8 * hash01(a, b, salt)) * step - x;
            let dz = (r as f32 + 0.1 + 0.8 * hash01(a, b, salt + 1)) * step - z;
            let d = dx.hypot(dz);
            if d < near[0] {
                near = [d, near[0]];
            } else if d < near[1] {
                near[1] = d;
            }
        }
    }
    1.0 - smooth(0.0, wide_m, 0.5 * (near[1] - near[0]))
}

/// The tile as RGBA bytes: red is the crack (255 in the middle of one), green
/// and blue are the slope along x and z (128 is flat), alpha is the tone of the
/// plate (the mean is about 128).
pub fn tile() -> Vec<u8> {
    let n = TILE_PX;
    let px = TILE_M / n as f32;
    let high: Vec<f32> = (0..n * n)
        .map(|i| {
            let wave = |a: f32, b: f32, at: f32| {
                crate::detmath::sin_cos(
                    std::f32::consts::TAU * (a * (i % n) as f32 + b * (i / n) as f32) / n as f32
                        + at,
                )
                .0
            };
            // The edges of the plates are not straight.
            let x = (i % n) as f32 * px + 0.12 * wave(3.0, 7.0, 0.3) + 0.05 * wave(17.0, -9.0, 1.0);
            let z = (i / n) as f32 * px + 0.12 * wave(-6.0, 4.0, 2.1) + 0.05 * wave(8.0, 19.0, 0.0);
            let big = crack(x, z, PLATES.0, CRACK_M.0, 0x1A7A);
            let small = crack(x, z, PLATES.1, CRACK_M.1, 0x2B8B);
            big.max(0.55 * small)
        })
        .collect();
    (0..n * n)
        .flat_map(|i| {
            let (x, z) = (i % n, i / n);
            let at = |x: usize, z: usize| -high[(z % n) * n + x % n] * DEEP_M;
            let slope = |a: f32, b: f32| {
                let s = (b - a) / (2.0 * px);
                (128.0 + 127.0 * s.clamp(-1.0, 1.0)).round() as u8
            };
            [
                (high[i] * 255.0).round() as u8,
                slope(at(x + n - 1, z), at(x + 1, z)),
                slope(at(x, z + n - 1), at(x, z + 1)),
                (150.0 - 90.0 * high[i]) as u8,
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlands::{generate, HighlandsParams};

    #[test]
    fn a_flow_runs_down_and_keeps_off_the_water() {
        let p = LavaParams {
            flows: 3,
            half_width_m: 12.0,
            heat: 1.0,
        };
        let mut zone = generate(7, 1024, 2.0, &HighlandsParams::default());
        let old = zone.heights.clone();
        lay_lava(&mut zone, None, &p);
        assert!(!zone.lava.vents.is_empty());
        let n = zone.heights.size;
        let (mut covered, mut hot) = (0, 0);
        for i in 0..n * n {
            let up = zone.heights.data[i] - old.data[i];
            assert!((-0.01..6.0).contains(&up), "{up}");
            if zone.lava.cover[i] > 200 {
                covered += 1;
                assert!(zone.water.body_at_sample(i % n, i / n).is_none());
            }
            hot += (zone.lava.heat[i] > 200) as u32;
        }
        assert!(covered > 300 && hot > 2, "{covered} {hot}");
        // The same zone gives the same lava.
        let mut again = generate(7, 1024, 2.0, &HighlandsParams::default());
        lay_lava(&mut again, None, &p);
        assert_eq!(again.lava, zone.lava);
    }

    #[test]
    fn the_tile_fits_to_itself() {
        let t = tile();
        let at = |x: usize, z: usize| f32::from(t[(z * TILE_PX + x) * 4]);
        // The step over the edge of the tile is no larger than those in it.
        let step = |x: usize| {
            (0..TILE_PX)
                .map(|z| (at(x, z) - at((x + 1) % TILE_PX, z)).abs())
                .sum::<f32>()
        };
        let inside: f32 = (0..TILE_PX - 1).map(step).fold(0.0, f32::max);
        assert!(step(TILE_PX - 1) <= inside);
    }
}

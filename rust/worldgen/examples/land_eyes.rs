//! Pictures of the bare land from the eyes of the bear, with no game: rays over
//! the ground, the water and the ways through the rock. A look takes seconds.
//!
//! `cargo run --release -p bf-worldgen --example land_eyes -- OUT.ppm "seed,x,z,yaw,pitch,height;..." [COLUMNS]`
//! The views are the ones of the game (`--bf-look-at`): yaw 0 looks to -Z, yaw
//! 90 to -X, the height is over the ground or the water. In place of
//! `x,z,...` a view can name a place: `seed,p2` (number 2, from its open side)
//! or `seed,p2v1` (its view 1, from the bear's own way through it), or `seed,p2,yaw,pitch,height,far` with a camera that looks to its middle.

use bf_worldgen::fingerprint::{game_zone_of, GameZone};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::collections::HashMap;
use std::io::Write;

const W: usize = 640;
const H: usize = 360;

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

fn ray(g: &GameZone, from: [f32; 3], w: [f32; 3]) -> [f32; 3] {
    let (h, water, caves) = (&g.zone.heights, &g.zone.water, &g.caves);
    let half = h.world_size() * 0.5 - 2.0;
    let sky = mix(
        [214.0, 196.0, 170.0],
        [120.0, 140.0, 165.0],
        (w[1] * 2.0).clamp(0.0, 1.0),
    );
    let mut t = 0.2f32;
    let at = |t: f32| [0, 1, 2].map(|k| from[k] + w[k] * t);
    let mut wet: Option<(f32, f32)> = None;
    let mut in_air = false;
    while t < 1400.0 {
        let p = at(t);
        if p[0].abs() > half || p[2].abs() > half || (w[1] > 0.0 && p[1] > 700.0) {
            break;
        }
        let y = h.sample_world(p[0], p[2]);
        if wet.is_none() {
            let level = match water.at(h, p[0], p[2]) {
                Some(b) => Some(b.level),
                None if y > p[1] => g
                    .zone
                    .swims
                    .iter()
                    .map(|s| s.1)
                    .find(|l| p[1] < *l && p[1] > *l - 1.0 && caves.cave_value(p) < 0.0),
                None => None,
            };
            if level.is_some_and(|l| p[1] < l) {
                wet = Some((t, 0.0));
            }
        }
        let over = p[1] - y;
        let mut step = (over * 0.3).clamp(0.12 + t * 0.002, 14.0);
        if over < 0.0 {
            // In the ground: rock, or the air of a cave.
            let v = caves.cave_value(p);
            if v >= 0.0 {
                let e = 0.4;
                let n = if !in_air {
                    let dx = (h.sample_world(p[0] + e, p[2]) - h.sample_world(p[0] - e, p[2]))
                        / (2.0 * e);
                    let dz = (h.sample_world(p[0], p[2] + e) - h.sample_world(p[0], p[2] - e))
                        / (2.0 * e);
                    [-dx, 1.0, -dz]
                } else {
                    [0, 1, 2].map(|k| {
                        let mut q = p;
                        q[k] -= 0.5;
                        let a = caves.cave_value(q);
                        q[k] += 1.0;
                        a - caves.cave_value(q)
                    })
                };
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-3);
                let light = ((n[0] * 0.55 + n[1] * 0.62 + n[2] * 0.4) / l).max(0.0);
                let up = (n[1] / l).max(0.0);
                let bed = ((p[1] / 3.1).sin() * 0.5 + (p[1] / 7.7).sin() * 0.5) * 0.5 + 0.5;
                let rock = mix([150.0, 88.0, 60.0], [196.0, 142.0, 96.0], bed);
                let c = mix(
                    rock,
                    [205.0, 172.0, 128.0],
                    ((up - 0.72) * 6.0).clamp(0.0, 1.0),
                );
                let dark = if in_air { 0.45 } else { 1.0 };
                let mut c = c.map(|v| v * (0.38 + 0.8 * light) * dark);
                if let Some((from, _)) = wet {
                    let deep = 1.0 - (-(t - from) / 5.0).exp();
                    c = mix(c, [38.0, 92.0, 104.0], 0.35 + 0.65 * deep);
                }
                return mix(c, sky, 1.0 - (-t / 620.0).exp());
            }
            step = 0.25;
            in_air = true;
        }
        t += step;
    }
    match wet {
        Some((from, _)) => mix([38.0, 92.0, 104.0], sky, 1.0 - (-from / 620.0).exp()),
        None => sky,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let columns: usize = args.get(2).map_or(3, |c| c.parse().expect("a number"));
    let mut zones: HashMap<u32, GameZone> = HashMap::new();
    let mut pictures: Vec<Vec<[u8; 3]>> = Vec::new();
    for view in args[1].split(';').filter(|v| !v.trim().is_empty()) {
        let part: Vec<&str> = view.trim().split(',').collect();
        let seed: u32 = part[0].parse().expect("a seed");
        let g = zones
            .entry(seed)
            .or_insert_with(|| game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default())));
        let num = |i: usize, or: f32| part.get(i).map_or(or, |v| v.parse().expect("a number"));
        let (x, z, yaw, pitch, up) = if let Some(k) = part[1].strip_prefix('p') {
            let (k, v) = k.split_once('v').map_or((k, None), |(k, v)| (k, Some(v)));
            let p = &g.zone.places.list[k.parse::<usize>().expect("a number") - 1];
            if let Some(v) = v {
                let views = p.views();
                let (a, b) = views[v.parse::<usize>().expect("a number") % views.len()];
                let yaw = (a[0] - b[0]).atan2(a[1] - b[1]).to_degrees();
                (a[0], a[1], yaw + num(2, 0.0), num(3, 4.0), num(4, 2.0))
            } else {
                // From the low side, looking up the hill.
                let yaw = num(2, 0.0) + (-p.up[0]).atan2(-p.up[1]).to_degrees();
                let far = num(5, 1.0) * p.reach_m;
                let (s, c) = yaw.to_radians().sin_cos();
                (
                    p.at[0] + s * far,
                    p.at[1] + c * far,
                    yaw,
                    num(3, -6.0),
                    num(4, 4.0),
                )
            }
        } else {
            (
                num(1, 0.0),
                num(2, 0.0),
                num(3, 0.0),
                num(4, 0.0),
                num(5, 1.5),
            )
        };
        let h = &g.zone.heights;
        let ground = h.sample_world(x, z);
        let top = g.zone.water.at(h, x, z).map_or(ground, |w| w.level);
        // The game counts the height from the ground, also under water.
        println!(
            "{seed},{x:.0},{z:.0},{:.0},{pitch:.0},{:.0}",
            yaw.rem_euclid(360.0),
            top + up - ground
        );
        let ground = top;
        let from = [x, ground + up, z];
        let ((sy, cy), (sp, cp)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
        let g = &*g;
        pictures.push(
            (0..W * H)
                .into_par_iter()
                .map(|i| {
                    let u = ((i % W) as f32 + 0.5 - W as f32 * 0.5) / (H as f32 * 0.5) * 0.7;
                    let v = -((i / W) as f32 + 0.5 - H as f32 * 0.5) / (H as f32 * 0.5) * 0.7;
                    let (f, r) = ([-sy * cp, sp, -cy * cp], [cy, 0.0, -sy]);
                    let t = [sy * sp, cp, cy * sp];
                    let w = [0, 1, 2].map(|k| f[k] + r[k] * u + t[k] * v);
                    let l = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
                    ray(g, from, w.map(|a| a / l)).map(|c| c.clamp(0.0, 255.0) as u8)
                })
                .collect(),
        );
    }
    let rows = pictures.len().div_ceil(columns);
    let mut f = std::fs::File::create(&args[0]).expect("a file");
    write!(f, "P6\n{} {}\n255\n", W * columns, H * rows).unwrap();
    let mut out = vec![0u8; W * columns * H * rows * 3];
    for (n, p) in pictures.iter().enumerate() {
        for (i, c) in p.iter().enumerate() {
            let (x, y) = (i % W + n % columns * W, i / W + n / columns * H);
            out[(y * W * columns + x) * 3..][..3].copy_from_slice(c);
        }
    }
    f.write_all(&out).unwrap();
}

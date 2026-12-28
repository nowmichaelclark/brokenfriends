//! Pictures of the rock forms in a few seconds, with no Godot: a small
//! software renderer (sun, sky light, haze; no shadows, no grain).
//!
//! Run: `cargo run --release -p bf-worldgen --example rock_studio -- --out DIR`
//!
//! - `--kinds fins,dome`: the kinds (slugs; default all).
//! - `--seeds 1,2,3`: one column of the sheet for each seed (default 3).
//! - `--wild 0.6`: the wildness of the style (default 0.6).
//! - `--view whole|foot|far`: the view (default whole). `--far-mesh` draws
//!   the far mesh, to compare it with the near one.
//!
//! It writes `DIR/<kind>.png` (one tile for each seed) and prints the
//! triangles. The place is chosen as in the game, on a small zone. Use it
//! to judge a shape. The look tour is the true picture.

use bf_worldgen::highlands::{generate, HighlandsParams, Zone};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use bf_worldgen::rocks::mesh::{far_mesh, near_mesh, Ground, RockMesh};
use bf_worldgen::rocks::views::{best_of, Which};
use bf_worldgen::rocks::{place_with, Kind, RockStyle, Rocks, KINDS};
use rayon::prelude::*;

const W: usize = 960;
const H: usize = 540;

type V = [f32; 3];

struct Canvas {
    rgb: Vec<[f32; 3]>,
    z: Vec<f32>,
    eye: V,
    right: V,
    up: V,
    ahead: V,
    focal: f32,
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> V {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// A corner: place, normal, colour of the cover and part of rock, UV.
#[derive(Clone, Copy)]
struct Corner {
    p: V,
    n: V,
    c: [f32; 4],
    uv: [f32; 2],
}

impl Canvas {
    fn new(eye: V, target: V) -> Self {
        let ahead = unit(sub(target, eye));
        let right = unit(cross(ahead, [0.0, 1.0, 0.0]));
        Self {
            rgb: vec![[0.72, 0.66, 0.56]; W * H],
            z: vec![f32::MAX; W * H],
            eye,
            right,
            up: cross(right, ahead),
            ahead,
            focal: H as f32 * 0.5 / 37.5f32.to_radians().tan(),
        }
    }

    fn triangle(&mut self, t: [Corner; 3], rock: &dyn Fn(f32) -> [f32; 3]) {
        let mut s = [[0.0f32; 3]; 3];
        for i in 0..3 {
            let d = sub(t[i].p, self.eye);
            let z = dot(d, self.ahead);
            if z < 0.1 {
                return;
            }
            s[i] = [
                W as f32 * 0.5 + dot(d, self.right) / z * self.focal,
                H as f32 * 0.5 - dot(d, self.up) / z * self.focal,
                1.0 / z,
            ];
        }
        let area =
            (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
        if area.abs() < 1e-6 {
            return;
        }
        let lo = |k: usize| s.iter().map(|p| p[k]).fold(f32::MAX, f32::min).max(0.0) as usize;
        let hi = |k: usize, m: usize| {
            (s.iter().map(|p| p[k]).fold(f32::MIN, f32::max) + 1.0).clamp(0.0, m as f32) as usize
        };
        let sun = unit([-0.57 * 0.79, 0.62, -0.82 * 0.79]);
        for y in lo(1)..hi(1, H) {
            for x in lo(0)..hi(0, W) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = |a: [f32; 3], b: [f32; 3]| {
                    (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])
                };
                let w = [
                    e(s[1], s[2]) / area,
                    e(s[2], s[0]) / area,
                    e(s[0], s[1]) / area,
                ];
                if w.iter().any(|v| *v < 0.0) {
                    continue;
                }
                let iz = w[0] * s[0][2] + w[1] * s[1][2] + w[2] * s[2][2];
                let z = 1.0 / iz;
                let i = y * W + x;
                if z >= self.z[i] {
                    continue;
                }
                self.z[i] = z;
                let k = [w[0] * s[0][2] * z, w[1] * s[1][2] * z, w[2] * s[2][2] * z];
                let mix = |f: &dyn Fn(&Corner) -> f32| {
                    f(&t[0]) * k[0] + f(&t[1]) * k[1] + f(&t[2]) * k[2]
                };
                let n = unit([mix(&|c| c.n[0]), mix(&|c| c.n[1]), mix(&|c| c.n[2])]);
                let a = mix(&|c| c.c[3]);
                let r = rock(mix(&|c| c.uv[0]));
                let shade = mix(&|c| c.uv[1]) * 2.0;
                let light = 0.95 * dot(n, sun).max(0.0) + 0.42 + 0.12 * n[1];
                let fog = 1.0 - (-z * 0.0035).exp();
                let air = [0.72, 0.66, 0.56];
                let mut out = [0.0; 3];
                for j in 0..3 {
                    let cover = mix(&|c| c.c[j]);
                    let v = (cover + (r[j] * shade - cover) * a) * light;
                    out[j] = v + (air[j] - v) * fog;
                }
                self.rgb[i] = out;
            }
        }
    }

    fn ground(&mut self, zone: &Zone, colours: &[[u8; 3]]) {
        let g = Ground {
            heights: &zone.heights,
            colours,
        };
        // Rings of cells: small near the eye, big far away.
        let mut half = 24.0f32;
        let mut inner = 0.0f32;
        for step in [0.5f32, 1.0, 2.0, 4.0, 8.0] {
            let n = (half / step) as i32;
            let c = [
                (self.eye[0] / 8.0).round() * 8.0,
                (self.eye[2] / 8.0).round() * 8.0,
            ];
            for iz in -n..n {
                for ix in -n..n {
                    let (x, z) = (c[0] + ix as f32 * step, c[1] + iz as f32 * step);
                    let mid = (x + step * 0.5 - c[0])
                        .abs()
                        .max((z + step * 0.5 - c[1]).abs());
                    if mid < inner {
                        continue;
                    }
                    let at = |x: f32, z: f32| {
                        let col = g.colour(x, z).unwrap_or([0.6, 0.5, 0.4]);
                        Corner {
                            p: [x, g.height(x, z), z],
                            n: g.normal(x, z),
                            c: [col[0], col[1], col[2], 0.0],
                            uv: [0.0, 0.5],
                        }
                    };
                    let q = [
                        at(x, z),
                        at(x + step, z),
                        at(x, z + step),
                        at(x + step, z + step),
                    ];
                    let none = |_: f32| [0.0; 3];
                    self.triangle([q[0], q[1], q[2]], &none);
                    self.triangle([q[1], q[3], q[2]], &none);
                }
            }
            inner = half;
            half *= 2.0;
        }
    }

    fn mesh(&mut self, m: &RockMesh, rocks: &Rocks) {
        let at = |i: u32| {
            let i = i as usize;
            Corner {
                p: m.positions[i],
                n: m.normals[i],
                c: m.colours[i],
                uv: m.uvs[i],
            }
        };
        let rock = |u: f32| rocks.style.palette.layer(&rocks.style.look.strata, u);
        for t in m.indices.chunks_exact(3) {
            let c = [at(t[0]), at(t[1]), at(t[2])];
            // The back faces show as pink, so a wrong turn is seen.
            let n = cross(sub(c[1].p, c[0].p), sub(c[2].p, c[0].p));
            if dot(n, sub(self.eye, c[0].p)) > 0.0 {
                continue;
            }
            self.triangle(c, &rock);
        }
    }
}

fn main() {
    let mut out = std::path::PathBuf::from("studio");
    let mut kinds: Vec<Kind> = Kind::ALL.to_vec();
    let mut seeds: Vec<u32> = vec![1, 2, 3];
    let mut wild = 0.6f32;
    let mut which = Which::Whole;
    let mut far = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = args.next().expect("a folder").into(),
            "--kinds" => {
                let list = args.next().expect("kinds");
                kinds.retain(|k| list.split(',').any(|w| w == k.slug()));
            }
            "--seeds" => {
                seeds = args
                    .next()
                    .expect("seeds")
                    .split(',')
                    .map(|s| s.parse().expect("a number"))
                    .collect()
            }
            "--wild" => wild = args.next().expect("a number").parse().expect("a number"),
            "--view" => {
                which = match args.next().as_deref() {
                    Some("foot") => Which::Foot,
                    Some("far") => Which::Far,
                    _ => Which::Whole,
                }
            }
            "--far-mesh" => far = true,
            other => panic!("unknown option {other}"),
        }
    }
    std::fs::create_dir_all(&out).expect("folder");
    let zones: Vec<(ZoneRecipe, Zone, Vec<[u8; 3]>)> = seeds
        .iter()
        .map(|&s| {
            let recipe = ZoneRecipe::seeded(s, 0, 0, &Base::default());
            let zone = generate(s, 1024, 2.0, &HighlandsParams::default());
            let colours = zone.ground_colours_in(&recipe.looks.ground);
            (recipe, zone, colours)
        })
        .collect();
    for kind in kinds {
        let tiles: Vec<(Vec<[f32; 3]>, String)> = zones
            .par_iter()
            .map(|(recipe, zone, colours)| {
                let mut style = RockStyle::for_world(
                    zone.seed,
                    wild,
                    0.5,
                    false,
                    &recipe.looks.ground,
                    recipe.looks.palette_name(),
                );
                style.weights = [0.0; KINDS];
                let i = Kind::ALL.iter().position(|k| *k == kind).expect("kind");
                style.weights[i] = 1.0;
                style.target = 6;
                let rocks = place_with(zone, None, &[], style);
                let Some((i, v)) = best_of(&rocks, zone, kind, which) else {
                    return (vec![[0.0; 3]; W * H], "none".to_string());
                };
                let ground = Ground {
                    heights: &zone.heights,
                    colours,
                };
                let f = &rocks.forms[i];
                let (look, palette) = (&rocks.style.look, &rocks.style.palette);
                let t = std::time::Instant::now();
                let near = near_mesh(f, look, palette, &ground);
                let s = t.elapsed().as_secs_f32();
                let distant = far_mesh(f, look, palette, &ground, &near);
                let mut c = Canvas::new(v.eye, v.target);
                c.ground(zone, colours);
                c.mesh(if far { &distant } else { &near }, &rocks);
                if let Some(b) = v.bear {
                    // The bear: a post of 0.40 m.
                    let m = |dx: f32, dy: f32| Corner {
                        p: [
                            b[0] + c.right[0] * dx,
                            b[1] + dy,
                            b[2] + c.right[2] * dx,
                        ],
                        n: [0.0, 1.0, 0.0],
                        c: [0.9, 0.3, 0.5, 0.0],
                        uv: [0.0, 0.5],
                    };
                    let q = [m(-0.1, 0.0), m(0.1, 0.0), m(-0.1, 0.4), m(0.1, 0.4)];
                    c.triangle([q[0], q[1], q[2]], &|_| [0.0; 3]);
                    c.triangle([q[1], q[3], q[2]], &|_| [0.0; 3]);
                }
                let text = format!(
                    "seed {}: {} forms, {:.0} m wide, {:.0} m tall, voxel {:.2}, {} tris, far {} tris, loose {} ({:.1} m), open {}, {:.2} s{}",
                    zone.seed,
                    rocks.forms.len(),
                    f.parts_radius() * 2.0,
                    f.top_m,
                    near.voxel_m,
                    near.triangles(),
                    distant.triangles(),
                    near.loose_parts,
                    near.loose_biggest_m,
                    near.open_edges(),
                    s,
                    if v.hidden { ", HIDDEN" } else { "" }
                );
                (c.rgb, text)
            })
            .collect();
        println!("{}", kind.name());
        let n = tiles.len();
        // Half size: four samples for each pixel.
        let (w, h) = (W / 2, H / 2);
        let mut img = vec![0u8; w * n * h * 3];
        for (t, (rgb, text)) in tiles.iter().enumerate() {
            println!("  {text}");
            for y in 0..h {
                for x in 0..w {
                    for j in 0..3 {
                        let s: f32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                            .iter()
                            .map(|(a, b)| rgb[(y * 2 + b) * W + x * 2 + a][j].clamp(0.0, 1.0))
                            .sum();
                        img[(y * w * n + t * w + x) * 3 + j] = (s * 0.25 * 255.0) as u8;
                    }
                }
            }
        }
        let path = out.join(format!("{}.png", kind.slug()));
        image::save_buffer(
            &path,
            &img,
            (w * n) as u32,
            h as u32,
            image::ColorType::Rgb8,
        )
        .expect("png");
    }
}

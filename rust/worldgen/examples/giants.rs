//! Lists the giant crystals of some worlds and draws them, with no game: a
//! quick look at their shape. One row for each giant: from far, and from the
//! height of the bear at its foot.
//!
//! `cargo run --release -p bf-worldgen --example giants -- OUT.ppm 1,2,3 [KIND | list | N]`
//! With a kind (`quartz`) only those, with `list` no picture, with a number at
//! most so many for each world. The words give the place of each and two views
//! for the look tour (`seed,x,z,yaw,pitch,height`).

use bf_worldgen::giants::Giant;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use bf_worldgen::HeightMap;
use rayon::prelude::*;
use std::io::Write;

const W: usize = 640;
const H: usize = 360;
type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-6);
    a.map(|v| v / l)
}

/// The eye, and its yaw and pitch in degrees, as the look tour has them.
struct View {
    eye: V3,
    yaw: f32,
    pitch: f32,
}

struct Raster {
    z: Vec<f32>,
    c: Vec<[f32; 3]>,
    eye: V3,
    right: V3,
    up: V3,
    ahead: V3,
    f: f32,
}

impl Raster {
    fn new(v: &View) -> Self {
        let (sy, cy) = v.yaw.to_radians().sin_cos();
        let (sp, cp) = v.pitch.to_radians().sin_cos();
        let ahead = [-sy * cp, sp, -cy * cp];
        let right = norm(cross(ahead, [0.0, 1.0, 0.0]));
        Self {
            z: vec![f32::MAX; W * H],
            c: vec![[176.0, 190.0, 204.0]; W * H],
            eye: v.eye,
            right,
            up: cross(right, ahead),
            ahead,
            f: H as f32 * 0.5 / 0.65,
        }
    }

    /// One triangle. `paint` gives the colour from the place in it.
    fn tri(&mut self, p: [V3; 3], paint: impl Fn([f32; 3], V3) -> V3) {
        let q = p.map(|p| {
            let d = sub(p, self.eye);
            [dot(d, self.right), dot(d, self.up), dot(d, self.ahead)]
        });
        // Clip at the near plane.
        const NEAR: f32 = 0.15;
        let mut poly: Vec<(V3, V3)> = Vec::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            let e = |k: usize| [0, 1, 2].map(|m| if m == k { 1.0 } else { 0.0 });
            if q[i][2] > NEAR {
                poly.push((q[i], e(i)));
            }
            if (q[i][2] > NEAR) != (q[j][2] > NEAR) {
                let t = (NEAR - q[i][2]) / (q[j][2] - q[i][2]);
                let m = |a: V3, b: V3| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
                poly.push((m(q[i], q[j]), m(e(i), e(j))));
            }
        }
        for k in 1..poly.len().saturating_sub(1) {
            let t = [poly[0], poly[k], poly[k + 1]];
            let s = t.map(|(v, _)| {
                [
                    W as f32 * 0.5 + v[0] / v[2] * self.f,
                    H as f32 * 0.5 - v[1] / v[2] * self.f,
                    1.0 / v[2],
                ]
            });
            let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1])
                - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
            if area.abs() < 1e-6 {
                continue;
            }
            let lo = |k: usize, m: usize| {
                s.iter()
                    .map(|v| v[k])
                    .fold(f32::MAX, f32::min)
                    .max(0.0)
                    .min(m as f32) as usize
            };
            let hi = |k: usize, m: usize| {
                (s.iter().map(|v| v[k]).fold(f32::MIN, f32::max) + 1.0).clamp(0.0, m as f32)
                    as usize
            };
            for y in lo(1, H)..hi(1, H) {
                for x in lo(0, W)..hi(0, W) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = |a: V3, b: V3| {
                        ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area
                    };
                    let w = [e(s[1], s[2]), e(s[2], s[0]), e(s[0], s[1])];
                    if w.iter().any(|v| *v < 0.0) {
                        continue;
                    }
                    let iz = w[0] * s[0][2] + w[1] * s[1][2] + w[2] * s[2][2];
                    let z = 1.0 / iz;
                    let i = y * W + x;
                    if z >= self.z[i] {
                        continue;
                    }
                    let b = [0, 1, 2]
                        .map(|m| (0..3).map(|n| w[n] * s[n][2] * t[n].1[m]).sum::<f32>() * z);
                    let at = [0, 1, 2].map(|m| (0..3).map(|n| b[n] * p[n][m]).sum::<f32>());
                    self.z[i] = z;
                    let c = paint(b, at);
                    let fog = 1.0 - (-z / 900.0).exp();
                    self.c[i] = [0, 1, 2].map(|m| c[m] + ([176.0, 190.0, 204.0][m] - c[m]) * fog);
                }
            }
        }
    }
}

const SUN: V3 = [0.45, 0.62, 0.64];

fn draw(
    v: &View,
    h: &HeightMap,
    giants: &[Giant],
    ground: V3,
    water: &(dyn Fn(f32, f32) -> Option<f32> + Sync),
) -> Vec<[f32; 3]> {
    let mut r = Raster::new(v);
    let sun = norm(SUN);
    // The land, finer near the eye.
    for (step, from, to) in [(2.0f32, 0.0f32, 110.0f32), (8.0, 104.0, 900.0)] {
        let n = (to / step) as i32;
        let base = [
            (v.eye[0] / step).floor() * step,
            (v.eye[2] / step).floor() * step,
        ];
        for j in -n..n {
            for i in -n..n {
                let (x, z) = (base[0] + i as f32 * step, base[1] + j as f32 * step);
                let d = (x - v.eye[0]).abs().max((z - v.eye[2]).abs());
                if d < from || x.abs() > 1000.0 || z.abs() > 1000.0 {
                    continue;
                }
                let mut flat = false;
                let mut p = |x: f32, z: f32| {
                    let y = h.sample_world(x, z);
                    match water(x, z) {
                        Some(w) if w > y => {
                            flat = true;
                            [x, w, z]
                        }
                        _ => [x, y, z],
                    }
                };
                let q = [
                    p(x, z),
                    p(x + step, z),
                    p(x + step, z + step),
                    p(x, z + step),
                ];
                for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                    let mut n = norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                    if n[1] < 0.0 {
                        n = n.map(|v| -v);
                    }
                    let l = 0.32 + 0.75 * dot(n, sun).max(0.0);
                    let c = if flat {
                        [60.0, 105.0, 130.0]
                    } else {
                        ground.map(|v| v * 210.0 * l)
                    };
                    r.tri(t, |_, _| c);
                }
            }
        }
    }
    for g in giants {
        let m = g.mesh();
        for k in (0..m.positions.len()).step_by(3) {
            let p = [m.positions[k], m.positions[k + 1], m.positions[k + 2]];
            let n = m.normals[k];
            if dot(n, sub(v.eye, p[0])) < 0.0 {
                continue;
            }
            let l = 0.34 + 0.72 * dot(n, sun).max(0.0) + 0.1 * n[1].max(0.0);
            let c = m.colours[k];
            r.tri(p, |b, _| {
                let mix = |a: [[f32; 2]; 3], q: usize| (0..3).map(|i| a[i][q] * b[i]).sum::<f32>();
                let (uv, size) = (
                    [m.uv[k], m.uv[k + 1], m.uv[k + 2]],
                    [m.size[k], m.size[k + 1], m.size[k + 2]],
                );
                let e = (mix(size, 0) - mix(uv, 0).abs())
                    .min(mix(uv, 1))
                    .min(mix(size, 1) - mix(uv, 1));
                let k = if e < 0.12 { 1.22 } else { 1.0 };
                c.map(|v| (v * 255.0 * l * k).min(255.0))
            });
        }
    }
    r.c
}

/// The best of 16 places round a giant: the eye sees most of it.
fn look(
    g: &Giant,
    h: &dyn Fn(f32, f32) -> f32,
    d: f32,
    up: f32,
    free: &dyn Fn(V3) -> bool,
) -> View {
    let aim = [g.origin[0], g.origin[1] + 0.42 * g.top_m, g.origin[2]];
    let mut best = (f32::MIN, 0.0);
    for i in 0..24 {
        let a = i as f32 / 24.0 * std::f32::consts::TAU;
        let (x, z) = (g.origin[0] + d * a.cos(), g.origin[2] + d * a.sin());
        let eye = [x, h(x, z) + up, z];
        let clear = (1..=20)
            .map(|k| {
                let t = k as f32 / 25.0;
                let q = [0, 1, 2].map(|m| eye[m] + (aim[m] - eye[m]) * t);
                q[1] - h(q[0], q[2])
            })
            .fold(f32::MAX, f32::min);
        // With the sun in the back, more or less.
        let light = -(norm(sub(aim, eye))[0] * SUN[0] + norm(sub(aim, eye))[2] * SUN[2]);
        let score = clear.min(2.0) + light - if free(eye) { 0.0 } else { 9.0 };
        if score > best.0 {
            best = (score, a);
        }
    }
    let (x, z) = (
        g.origin[0] + d * best.1.cos(),
        g.origin[2] + d * best.1.sin(),
    );
    let eye = [x, h(x, z) + up, z];
    let v = norm(sub(aim, eye));
    View {
        eye,
        yaw: (-v[0]).atan2(-v[2]).to_degrees(),
        pitch: v[1].asin().to_degrees(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = args.get(2).cloned().unwrap_or_default();
    let most: usize = word.parse().unwrap_or(usize::MAX);
    let mut tiles: Vec<Vec<[f32; 3]>> = Vec::new();
    for seed in args[1]
        .split(',')
        .map(|s| s.parse::<u32>().expect("a seed"))
    {
        let recipe = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
        let gz = bf_worldgen::fingerprint::game_zone_of(&recipe);
        let t = std::time::Instant::now();
        let rocks = bf_worldgen::rocks::place(&gz.zone, Some(&gz.caves), &gz.obstacles, &recipe);
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let giants = &rocks.giants.list;
        let h = &gz.zone.heights;
        let (sx, sz) = gz.zone.start_point();
        let tris: usize = giants.iter().map(|g| g.mesh().triangles()).sum();
        println!(
            "Seed {seed}: {}; {}; {} giants, {tris} triangles, {} rocks, {ms:.0} ms with the rocks",
            recipe.looks.palette_name(),
            gz.zone
                .geology
                .as_ref()
                .map_or(String::new(), |g| g.describe()),
            giants.len(),
            rocks.forms.len(),
        );
        let mut shown = 0;
        for (i, g) in giants.iter().enumerate() {
            let free = |p: V3| giants.iter().all(|o| o.distance(p) > 1.0);
            // The eye stays over the water.
            let top = |x: f32, z: f32| {
                h.sample_world(x, z) + gz.zone.water.at(h, x, z).map_or(0.0, |w| w.depth)
            };
            let far = look(
                g,
                &top,
                (2.2 * g.top_m).max(1.7 * g.reach_m).clamp(60.0, 200.0),
                12.0,
                &free,
            );
            if g.cave {
                // A view in the hall: from the air the farthest from the
                // middle that sees it.
                let c = &gz.caves;
                let mut best = (0.0f32, g.origin);
                for a in 0..48 {
                    let (s, k) = (a as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                    for d in 1..60 {
                        let p = [
                            g.origin[0] + k * d as f32,
                            g.origin[1],
                            g.origin[2] + s * d as f32,
                        ];
                        if c.cave_value(p) > -0.8 {
                            break;
                        }
                        if g.distance(p) > 1.2 && d as f32 > best.0 {
                            best = (d as f32, p);
                        }
                    }
                }
                let v = norm(sub(g.origin, best.1));
                println!(
                    "     inside {seed},{:.0},{:.0},{:.0},0,{:.1},1",
                    best.1[0],
                    best.1[2],
                    (-v[0]).atan2(-v[2]).to_degrees(),
                    best.1[1]
                );
            }
            let near = look(g, &top, 0.62 * g.reach_m + 7.0, 0.7, &free);
            let say = |v: &View| {
                let y = v.eye[1] - h.sample_world(v.eye[0], v.eye[2]);
                format!(
                    "{seed},{:.0},{:.0},{:.0},{:.0},{y:.1}",
                    v.eye[0], v.eye[2], v.yaw, v.pitch
                )
            };
            let d = ((g.origin[0] - sx).powi(2) + (g.origin[2] - sz).powi(2)).sqrt();
            println!(
                "  {i} {}{} at {:.0},{:.0},{:.0} ({d:.0} m from the start): {:.0} m wide, {:.0} m high, {} solids, {} triangles; far {} near {}",
                g.kind.name(),
                if g.bridge { " bridge" } else if g.cave { " hall" } else { "" },
                g.origin[0],
                g.origin[1],
                g.origin[2],
                2.0 * g.reach_m,
                g.top_m,
                g.solids.len(),
                g.mesh().triangles(),
                say(&far),
                say(&near)
            );
            let kind = !g.cave && (word.is_empty() || most < usize::MAX || g.kind.name() == word);
            if word == "list" || !kind || shown >= most {
                continue;
            }
            shown += 1;
            let ground = recipe.looks.ground.flat;
            let water = |x: f32, z: f32| {
                gz.zone
                    .water
                    .at(h, x, z)
                    .map(|w| h.sample_world(x, z) + w.depth)
            };
            tiles.extend(
                [far, near]
                    .par_iter()
                    .map(|v| draw(v, h, giants, ground, &water))
                    .collect::<Vec<_>>(),
            );
        }
    }
    if tiles.is_empty() {
        return;
    }
    // Two giants in a row.
    let across = if tiles.len() > 4 { 4 } else { 2 };
    let rows = tiles.len().div_ceil(across);
    let mut out = vec![0u8; across * W * rows * H * 3];
    for (n, t) in tiles.iter().enumerate() {
        for y in 0..H {
            for x in 0..W {
                let o = ((n / across * H + y) * across * W + n % across * W + x) * 3;
                for k in 0..3 {
                    out[o + k] = t[y * W + x][k].clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    let mut f = std::fs::File::create(&args[0]).expect("the file");
    write!(f, "P6\n{} {}\n255\n", across * W, rows * H).expect("write");
    f.write_all(&out).expect("write");
}

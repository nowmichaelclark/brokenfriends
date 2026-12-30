//! Pictures of the cave mouths of a zone, with no Godot (wave "nature").
//!
//! Run: `cargo run --release -p bf-worldgen --example mouths -- --seeds 3,5 --seeded`
//!
//! It draws the same triangles as the game: the terrain with the cut of
//! the edge map, and the cave chunks. For each mouth it draws four views:
//! from 2.2 times the radius plus 6 m in front, from 45 m, from above at
//! the side, and from the inside to the outside. Pink is the sky. Bright
//! red is the back of a triangle: a hole to look through.
//!
//! Options:
//! - `--seeds A,B`: the seeds. Default 3.
//! - `--seeded`: the seeded zones (the recipe), not the plain ones.
//! - `--only N`: only the mouth with this number.
//! - `--normals`: colour by the normal, to see bad shade.
//! - `--width N`: the width of one view in pixels (default 480).
//! - `--eye X,Y,Z --to X,Y,Z`: one view from this place in place of the
//!   four, as the look tour prints it. Use it with `--only`.
//! - `--sun X,Y,Z`: the direction to the sun.
//! - `--out DIR`: the folder (default `mouth-views`).

use bf_worldgen::cave_mesh::{build_chunk, CaveMeshParams, CaveWorld, ChunkInput, CHUNK_M};
use bf_worldgen::caves::mouths::{along, porch_m, way_in};
use bf_worldgen::fingerprint::{game_zone, game_zone_of};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use bf_worldgen::rocks::portal;
use bf_worldgen::rocks::RockStyle;
use rayon::prelude::*;

type V = [f32; 3];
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
    a.map(|v| v / l)
}
fn lin(c: u8) -> f32 {
    (f32::from(c) / 255.0).powf(2.2)
}

/// One corner of a triangle: place, normal, rock colour (linear), sky,
/// ground colour (linear), depth under the ground.
#[derive(Clone, Copy)]
struct Corner {
    p: V,
    n: V,
    c: V,
    sky: f32,
    g: V,
    depth: f32,
}

struct Scene<'a> {
    world: &'a CaveWorld,
    cave: Vec<[Corner; 3]>,
    ground: Vec<[Corner; 3]>,
    rock: Vec<[Corner; 3]>,
}

fn scene<'a>(world: &'a CaveWorld, params: &CaveMeshParams, at: V, way: &[(V, f32)]) -> Scene<'a> {
    let input = ChunkInput {
        caves: &world.caves,
        ground: &world.ground,
        colours: &world.colours,
        rim: &world.rim,
        edge: &world.edge,
        params,
        water: Some(&world.water),
    };
    let mut keys = Vec::new();
    let mut centres = vec![(at, 40.0)];
    let mut s = 0.0;
    while s < 60.0 {
        if let Some((c, _, r)) = along(way, s) {
            centres.push((c, r + 4.0));
        }
        s += 8.0;
    }
    for (c, r) in centres {
        let lo = c.map(|v| ((v - r) / CHUNK_M).floor() as i32);
        let hi = c.map(|v| ((v + r) / CHUNK_M).floor() as i32);
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    let k = [x, y, z];
                    if world.wall_chunks.binary_search(&k).is_ok()
                        || world.rim_chunks.binary_search(&k).is_ok()
                    {
                        keys.push(k);
                    }
                }
            }
        }
    }
    keys.sort_unstable();
    keys.dedup();
    let cave = keys
        .par_iter()
        .flat_map_iter(|&key| {
            let m = build_chunk(&input, key);
            let corner = |i: u32| {
                let i = i as usize;
                let (c, g) = (m.colours[i], m.grounds[i]);
                Corner {
                    p: m.positions[i],
                    n: m.normals[i],
                    c: [c[0], c[1], c[2]],
                    sky: c[3],
                    g: [g[0], g[1], g[2]],
                    depth: g[3],
                }
            };
            m.indices
                .chunks_exact(3)
                .map(|t| [corner(t[0]), corner(t[1]), corner(t[2])])
                .collect::<Vec<_>>()
        })
        .collect();
    let g = &world.ground;
    let half = g.size as isize / 2;
    let (cx, cz) = (
        (at[0] / g.spacing) as isize + half,
        (at[2] / g.spacing) as isize + half,
    );
    let r = 130;
    let corner = |x: isize, z: isize| {
        let n = [
            g.get(x - 1, z) - g.get(x + 1, z),
            2.0 * g.spacing,
            g.get(x, z - 1) - g.get(x, z + 1),
        ];
        let i = z.clamp(0, g.size as isize - 1) as usize * g.size
            + x.clamp(0, g.size as isize - 1) as usize;
        Corner {
            p: [
                (x - half) as f32 * g.spacing,
                g.get(x, z),
                (z - half) as f32 * g.spacing,
            ],
            n: unit(n),
            c: [0.0; 3],
            sky: 1.0,
            g: world.colours[i].map(lin),
            depth: 0.0,
        }
    };
    let mut ground = Vec::new();
    for z in cz - r..cz + r {
        for x in cx - r..cx + r {
            let [a, b, c, d] = [
                corner(x, z),
                corner(x + 1, z),
                corner(x, z + 1),
                corner(x + 1, z + 1),
            ];
            ground.push([a, b, d]);
            ground.push([a, d, c]);
        }
    }
    Scene {
        world,
        cave,
        ground,
        rock: Vec::new(),
    }
}

fn draw(s: &Scene, eye: V, to: V, w: usize, normals: bool, sun: V) -> Vec<u8> {
    let h = w * 9 / 16;
    let f = unit(sub(to, eye));
    let r = unit(cross(f, [0.0, 1.0, 0.0]));
    let u = cross(r, f);
    let k = (75.0f32.to_radians() * 0.5).tan();
    let mut depth = vec![f32::INFINITY; w * h];
    let mut hit: Vec<Option<(Corner, bool, bool)>> = vec![None; w * h];
    for (list, terrain) in [(&s.ground, true), (&s.cave, false), (&s.rock, false)] {
        for t in list.iter() {
            let v = t.map(|c| {
                let d = sub(c.p, eye);
                [dot(d, r), dot(d, u), dot(d, f)]
            });
            // Clip at the near plane: into one or two triangles.
            let near = 0.15;
            let mut poly: Vec<(V, [f32; 3])> = Vec::with_capacity(4);
            for i in 0..3 {
                let j = (i + 1) % 3;
                let mut wi = [0.0; 3];
                wi[i] = 1.0;
                if v[i][2] > near {
                    poly.push((v[i], wi));
                }
                if (v[i][2] > near) != (v[j][2] > near) {
                    let t = (near - v[i][2]) / (v[j][2] - v[i][2]);
                    let mut wt = [0.0; 3];
                    wt[i] = 1.0 - t;
                    wt[j] = t;
                    let p = [0, 1, 2].map(|k| v[i][k] + (v[j][k] - v[i][k]) * t);
                    poly.push((p, wt));
                }
            }
            for i in 2..poly.len() {
                let tri = [poly[0], poly[i - 1], poly[i]];
                let sc = tri.map(|(p, _)| {
                    let z = p[2];
                    [
                        (p[0] / (z * k * 16.0 / 9.0) + 1.0) * 0.5 * w as f32,
                        (1.0 - p[1] / (z * k)) * 0.5 * h as f32,
                        1.0 / z,
                    ]
                });
                let area = (sc[1][0] - sc[0][0]) * (sc[2][1] - sc[0][1])
                    - (sc[2][0] - sc[0][0]) * (sc[1][1] - sc[0][1]);
                if area.abs() < 1e-6 {
                    continue;
                }
                let front = if terrain { true } else { area > 0.0 };
                let lo = [0, 1].map(|a| sc.iter().map(|p| p[a]).fold(f32::INFINITY, f32::min));
                let hi = [0, 1].map(|a| sc.iter().map(|p| p[a]).fold(-1.0, f32::max));
                for y in lo[1].max(0.0) as usize..=(hi[1].min(h as f32 - 1.0)).max(0.0) as usize {
                    for x in lo[0].max(0.0) as usize..=(hi[0].min(w as f32 - 1.0)).max(0.0) as usize
                    {
                        let q = [x as f32 + 0.5, y as f32 + 0.5];
                        let e = |a: usize, b: usize| {
                            ((sc[b][0] - sc[a][0]) * (q[1] - sc[a][1])
                                - (sc[b][1] - sc[a][1]) * (q[0] - sc[a][0]))
                                / area
                        };
                        let b = [e(1, 2), e(2, 0), e(0, 1)];
                        if b.iter().any(|&v| v < 0.0) {
                            continue;
                        }
                        let iz: f32 = (0..3).map(|i| b[i] * sc[i][2]).sum();
                        let z = 1.0 / iz;
                        if z >= depth[y * w + x] {
                            continue;
                        }
                        let mut wt = [0.0f32; 3];
                        for i in 0..3 {
                            for (j, w) in wt.iter_mut().enumerate() {
                                *w += b[i] * sc[i][2] * z * tri[i].1[j];
                            }
                        }
                        let m3 = |g: fn(&Corner) -> V| {
                            [0, 1, 2].map(|k| (0..3).map(|i| g(&t[i])[k] * wt[i]).sum::<f32>())
                        };
                        let m1 =
                            |g: fn(&Corner) -> f32| (0..3).map(|i| g(&t[i]) * wt[i]).sum::<f32>();
                        let p = m3(|c| c.p);
                        if terrain && s.world.edge.at(p[0], p[2]) < 0.0 {
                            continue;
                        }
                        depth[y * w + x] = z;
                        let c = Corner {
                            p,
                            n: unit(m3(|c| c.n)),
                            c: m3(|c| c.c),
                            sky: m1(|c| c.sky),
                            g: m3(|c| c.g),
                            depth: m1(|c| c.depth),
                        };
                        hit[y * w + x] = Some((c, front, terrain));
                    }
                }
            }
        }
    }
    let sun = unit(sun);
    let (ground, caves) = (&s.world.ground, &s.world.caves);
    let top = ground.min_max().1;
    let out: Vec<[u8; 3]> = hit
        .par_iter()
        .map(|h| {
            let Some((c, front, _)) = h else {
                return [255, 0, 255];
            };
            if !front {
                return [255, 30, 30];
            }
            if normals {
                return c.n.map(|v| ((v * 0.5 + 0.5) * 255.0) as u8);
            }
            let bare = (c.depth / 1.4).clamp(0.0, 1.0);
            let bare = bare * bare * (3.0 - 2.0 * bare);
            let base = [0, 1, 2].map(|k| c.g[k] + (c.c[k] - c.g[k]) * bare);
            let nl = dot(c.n, sun).max(0.0);
            let mut lit = 0.0;
            if nl > 0.0 {
                lit = 1.0;
                let mut d = 0.6;
                while d < 160.0 {
                    let p = [0, 1, 2].map(|k| c.p[k] + c.n[k] * 0.3 + sun[k] * d);
                    if p[1] > top {
                        break;
                    }
                    if caves.air_value(ground, p) < 0.0 {
                        lit = 0.0;
                        break;
                    }
                    d += 0.5 + d * 0.05;
                }
            }
            let sky = (0.25 + 0.2 * c.n[1]) * c.sky + 0.02;
            [0, 1, 2].map(|k| {
                let warm = [1.5, 1.25, 1.0][k];
                let v = base[k] * (warm * 1.3 * nl * lit + sky * 1.6);
                ((v / (1.0 + v * 0.4)).powf(1.0 / 2.2) * 255.0).min(255.0) as u8
            })
        })
        .collect();
    out.into_iter().flatten().collect()
}

fn main() {
    let (mut seeds, mut seeded, mut only) = (vec![3u32], false, None);
    let (mut normals, mut w, mut out) = (false, 480usize, String::from("mouth-views"));
    let (mut eye, mut to) = (None, None);
    let mut sun = [0.62, 0.42, 0.66];
    let place_of = |s: &str| -> V {
        let v: Vec<f32> = s.split(',').map(|s| s.parse().expect("a number")).collect();
        [v[0], v[1], v[2]]
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut next = || args.next().expect("a value");
        match a.as_str() {
            "--seeds" => {
                seeds = next()
                    .split(',')
                    .map(|s| s.parse().expect("a number"))
                    .collect();
            }
            "--seeded" => seeded = true,
            "--eye" => eye = Some(place_of(&next())),
            "--to" => to = Some(place_of(&next())),
            "--sun" => sun = place_of(&next()),
            "--normals" => normals = true,
            "--only" => only = Some(next().parse::<usize>().expect("a number")),
            "--width" => w = next().parse().expect("a number"),
            "--out" => out = next(),
            other => panic!("unknown option {other}"),
        }
    }
    std::fs::create_dir_all(&out).expect("the folder");
    let params = CaveMeshParams::default();
    for seed in seeds {
        let g = if seeded {
            game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()))
        } else {
            game_zone(seed)
        };
        let recipe = if seeded {
            ZoneRecipe::seeded(seed, 0, 0, &Base::default())
        } else {
            ZoneRecipe::plain(seed, &Base::default())
        };
        let world = CaveWorld::new(
            g.caves.clone(),
            g.zone.heights.clone(),
            g.zone.ground_colours_in(&recipe.looks.ground),
        );
        let h = w * 9 / 16;
        let style = RockStyle::for_recipe(&recipe);
        let portals = portal::outcrops(&g.zone, &world.caves, &g.obstacles, &recipe);
        println!(
            "seed {seed}: wild {:.2}, {}",
            recipe.dials.wild,
            style.summary()
        );
        for p in portals
            .iter()
            .filter(|p| p.kind == portal::PortalKind::Shelf)
        {
            let (o, t) = (p.form.origin, p.form.turn);
            let (x, z) = (
                o[0] - 11.0 * t[1] + 5.0 * t[0],
                o[2] + 11.0 * t[0] + 5.0 * t[1],
            );
            let yaw = (x - o[0]).atan2(z - o[2]).to_degrees();
            let y = g.zone.heights.sample_world(x, z);
            let rock = g.zone.geology.as_ref().map(|r| r.rock_at(o[0], o[2]));
            println!(
                "shelf at {o:.0?} {rock:?}: view {seed},{x:.1},{z:.1},{yaw:.0},10,{:.1}",
                (o[1] - y - 1.0).max(1.0)
            );
        }
        let mut rows: Vec<Vec<u8>> = Vec::new();
        let mut n = 0;
        for (si, sys) in world.caves.systems.iter().enumerate() {
            for (mi, m) in sys.mouths.iter().enumerate() {
                n += 1;
                if only.is_some_and(|o| o != n - 1) {
                    continue;
                }
                let way = way_in(sys, m);
                let at = m.pos;
                let Some((deep, dir, _)) = along(&way, porch_m(m.radius_m)) else {
                    continue;
                };
                let mut s = scene(&world, &params, at, &way);
                let mut what = String::from("bare");
                if let Some(p) = portals.iter().find(|p| p.system == si && p.index == mi) {
                    let t = std::time::Instant::now();
                    let mesh = {
                        let ground = bf_worldgen::rocks::mesh::Ground {
                            heights: &world.ground,
                            colours: &[],
                        };
                        p.mesh(&style.palette, &world.caves, &ground, p.form.voxel_m)
                    };
                    what = format!(
                        "{}, {} triangles, {} loose, {} open, {} touch, {:.2} s",
                        p.kind.name(),
                        mesh.triangles(),
                        mesh.loose_parts,
                        mesh.open_edges(),
                        mesh.box_touches,
                        t.elapsed().as_secs_f32()
                    );
                    let corner = |i: u32| {
                        let i = i as usize;
                        let c = mesh.colours[i];
                        Corner {
                            p: mesh.positions[i],
                            n: mesh.normals[i],
                            c: [c[0], c[1], c[2]].map(|v| v.powf(2.2)),
                            sky: 1.0,
                            g: [0.0; 3],
                            depth: 4.0,
                        }
                    };
                    s.rock = mesh
                        .indices
                        .chunks_exact(3)
                        .map(|t| [corner(t[0]), corner(t[1]), corner(t[2])])
                        .collect();
                }
                // Out of the mouth on the plane.
                let l = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
                let o = if l > 0.05 {
                    [-dir[0] / l, 0.0, -dir[2] / l]
                } else {
                    [0.8, 0.0, 0.6]
                };
                let place = |d: f32, side: f32, up: f32| {
                    let (x, z) = (
                        at[0] + o[0] * d - o[2] * side,
                        at[2] + o[2] * d + o[0] * side,
                    );
                    [x, world.ground.sample_world(x, z).max(at[1] - 60.0) + up, z]
                };
                let near = m.radius_m * 2.2 + 6.0;
                let mut eyes = vec![
                    (place(near, near * 0.35, 2.0 + near * 0.3), at),
                    (place(45.0, -14.0, 3.0), at),
                    (place(near * 0.5, near * 0.8, m.radius_m * 1.6 + 5.0), at),
                    (
                        along(&way, m.radius_m * 1.5 + 3.0).map_or(deep, |a| a.0),
                        at,
                    ),
                ];
                if let (Some(e), Some(t)) = (eye, to) {
                    eyes = vec![(e, t)];
                }
                let count = eyes.len();
                let views: Vec<Vec<u8>> = eyes
                    .par_iter()
                    .map(|&(e, t)| draw(&s, e, t, w, normals, sun))
                    .collect();
                let mut row = Vec::with_capacity(w * count * h * 3);
                for y in 0..h {
                    for v in &views {
                        row.extend_from_slice(&v[y * w * 3..(y + 1) * w * 3]);
                    }
                }
                rows.push(row);
                println!(
                    "seed {seed} mouth {} (row {}): system {si}, r {:.1} m, at ({:.0}, {:.0}, {:.0}): {what}",
                    n - 1,
                    rows.len() - 1,
                    m.radius_m,
                    at[0],
                    at[1],
                    at[2]
                );
                // The place to look at it in the game: `seed,x,z,yaw,pitch`.
                for (far, side) in [(9.0, 2.0), (16.0, -7.0)] {
                    let f = m.facing;
                    let eye = [
                        m.pos[0] - far * f[0] + side * f[1],
                        m.pos[2] - far * f[1] - side * f[0],
                    ];
                    let (dx, dz) = (m.pos[0] - eye[0], m.pos[2] - eye[1]);
                    let yaw = (-dx).atan2(-dz).to_degrees();
                    println!("    view {seed},{:.1},{:.1},{yaw:.0},8", eye[0], eye[1]);
                }
            }
        }
        let wide = if eye.is_some() && to.is_some() { 1 } else { 4 };
        for (part, some) in rows.chunks(6).enumerate() {
            let data = some.concat();
            image::RgbImage::from_raw((w * wide) as u32, (h * some.len()) as u32, data)
                .expect("the size")
                .save(format!("{out}/seed_{seed}_{part}.png"))
                .expect("the picture");
        }
    }
}

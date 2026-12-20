//! The rock forms of a zone (`bf_worldgen::rocks`), with no Godot.
//!
//! Run: `cargo run --release -p bf-worldgen --example rocks -- 1 7 42`
//!
//! For each seed it prints the style of the world, the forms, the mesh
//! numbers (triangles, loose parts, holes) and the time. Options:
//! - `--map DIR`: also write `DIR/seed_N_rock_map.png`, a map from above
//!   (2 m for each pixel). The colour of the ground is its height (blue
//!   and green are low, brown and white are high) with hill shading.
//!   Water is blue, falls are red, cave mouths are red rings, the start
//!   point is a white cross. Rock forms are drawn in their own rock
//!   colour, lit from the same sun, with a dark outline.
//! - `--plain`: the plain zone (as the tests and the bot see it). With no
//!   option it is the seeded zone, as play makes it.
//! - `--views N`: print N camera views (for `tools/look-tour.sh --at`)
//!   that look at the biggest forms, one kind at a time.

use bf_worldgen::fingerprint::{game_zone, game_zone_of};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use bf_worldgen::rocks::mesh::{mesh_form, RockMesh, FAR_VOXEL};
use bf_worldgen::rocks::{place, Form, Kind, Rocks};
use rayon::prelude::*;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let mut seeds = Vec::new();
    let mut map: Option<PathBuf> = None;
    let mut views = 0usize;
    let mut list = false;
    let mut plain = false;
    let mut only: Vec<u32> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--map" => map = Some(PathBuf::from(args.next().expect("a folder"))),
            "--list" => list = true,
            "--plain" => plain = true,
            "--forms" => {
                only = args
                    .next()
                    .expect("numbers")
                    .split(',')
                    .map(|v| v.parse().expect("a number"))
                    .collect()
            }
            "--views" => views = args.next().expect("a number").parse().expect("a number"),
            s => seeds.push(s.parse::<u32>().expect("a seed")),
        }
    }
    if seeds.is_empty() {
        seeds.push(1);
    }
    for seed in seeds {
        let t = Instant::now();
        let g = if plain {
            game_zone(seed)
        } else {
            game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()))
        };
        let zone_s = t.elapsed().as_secs_f32();
        let t = Instant::now();
        let rocks = place(&g.zone, Some(&g.caves), &g.obstacles, &g.recipe);
        let place_s = t.elapsed().as_secs_f32();
        let t = Instant::now();
        let meshes: Vec<(RockMesh, RockMesh)> = rocks
            .forms
            .par_iter()
            .map(|f| {
                let near = mesh_form(
                    f,
                    &rocks.style.look,
                    &rocks.style.palette,
                    &g.zone.heights,
                    f.voxel_m,
                );
                let far = mesh_form(
                    f,
                    &rocks.style.look,
                    &rocks.style.palette,
                    &g.zone.heights,
                    f.voxel_m * FAR_VOXEL,
                );
                (near, far)
            })
            .collect();
        let mesh_s = t.elapsed().as_secs_f32();
        println!(
            "seed {seed}: world {} (wild {:.2}, {}): {}",
            g.recipe.dials.wild_class().name(),
            g.recipe.dials.wild,
            g.recipe.looks.palette_name(),
            rocks.style.summary()
        );
        let mut counts = std::collections::BTreeMap::new();
        for f in &rocks.forms {
            *counts.entry(f.kind.name()).or_insert(0) += 1;
        }
        let tris: usize = meshes.iter().map(|m| m.0.triangles()).sum();
        let far_tris: usize = meshes.iter().map(|m| m.1.triangles()).sum();
        let loose: u32 = meshes.iter().map(|m| m.0.loose_parts).sum();
        let touches: u32 = meshes.iter().map(|m| m.0.box_touches).sum();
        let open: usize = meshes.iter().map(|m| m.0.open_edges()).sum();
        let biggest = meshes.iter().map(|m| m.0.triangles()).max().unwrap_or(0);
        println!(
            "  {} forms {:?}; misses {:?}",
            rocks.forms.len(),
            counts,
            rocks.misses
        );
        let guess: f32 = rocks.forms.iter().map(|f| f.triangle_guess()).sum();
        println!("  guess {:.0}k", guess / 1000.0);
        println!(
            "  near {tris} tris (biggest {biggest}), far {far_tris} tris; loose parts removed {loose}; box touches {touches}; open edges {open}"
        );
        println!("  time: zone {zone_s:.1} s, place {place_s:.2} s, meshes {mesh_s:.2} s");
        if let Some(dir) = &map {
            std::fs::create_dir_all(dir).expect("folder");
            let path = dir.join(format!("seed_{seed}_rock_map.png"));
            write_map(&g, &meshes, &path);
            println!("  map: {}", path.display());
        }
        if list {
            for (f, m) in rocks.forms.iter().zip(&meshes) {
                let fall = g
                    .zone
                    .water
                    .falls
                    .iter()
                    .flat_map(|w| w.path.iter().map(move |p| (p, w.width_m)))
                    .map(|(p, wd)| {
                        (
                            (p[0] - f.origin[0]).hypot(p[2] - f.origin[2]) - f.reach_m,
                            wd,
                        )
                    })
                    .fold((f32::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a });
                println!(
                    "  form {} {}: ({:.0}, {:.1}, {:.0}) reach {:.1} top {:.1} voxel {:.2} tris {} open {} fall gap {:.0} m (width {:.0})",
                    f.number,
                    f.kind.name(),
                    f.origin[0],
                    f.origin[1],
                    f.origin[2],
                    f.reach_m,
                    f.top_m,
                    f.voxel_m,
                    m.0.triangles(),
                    m.0.open_edges(),
                    fall.0,
                    fall.1
                );
            }
        }
        if views > 0 {
            for v in pick_views(&g, &rocks, &meshes, views, &only) {
                println!("  view {v}");
            }
        }
    }
}

/// Camera views at the biggest forms, one of each kind first.
fn pick_views(
    g: &bf_worldgen::fingerprint::GameZone,
    rocks: &Rocks,
    meshes: &[(RockMesh, RockMesh)],
    n: usize,
    only: &[u32],
) -> Vec<String> {
    let mut order: Vec<usize> = (0..rocks.forms.len())
        .filter(|i| only.is_empty() || only.contains(&rocks.forms[*i].number))
        .collect();
    let score = |f: &Form| f.top_m * f.reach_m;
    order.sort_by(|a, b| score(&rocks.forms[*b]).total_cmp(&score(&rocks.forms[*a])));
    let mut picked: Vec<usize> = Vec::new();
    let mut kinds: Vec<Kind> = Vec::new();
    for &i in &order {
        if !kinds.contains(&rocks.forms[i].kind) {
            kinds.push(rocks.forms[i].kind);
            picked.push(i);
        }
    }
    for &i in &order {
        if !picked.contains(&i) {
            picked.push(i);
        }
    }
    let h = &g.zone.heights;
    let mut out = Vec::new();
    for i in picked {
        if out.len() >= n {
            break;
        }
        let f = &rocks.forms[i];
        if meshes[i].0.triangles() == 0 {
            continue;
        }
        let c = [f.origin[0], f.origin[1], f.origin[2]];
        let r = (f.reach_m - f.fillet_m).max(3.0);
        let tall = f.top_m.max(2.0);
        // Try directions; take the one with dry ground and a clear line.
        let mut best: Option<(f32, String)> = None;
        for k in 0..16 {
            let a = k as f32 * std::f32::consts::TAU / 16.0;
            let dist = r * 1.5 + tall * 0.6 + 6.0;
            let (cx, cz) = (c[0] + a.cos() * dist, c[2] + a.sin() * dist);
            if g.zone.water.body_at(cx, cz).is_some() {
                continue;
            }
            let ground = h.sample_world(cx, cz);
            let target = [c[0], c[1] + tall * 0.45, c[2]];
            // The lowest eye that sees the target over the ground (1 m
            // of room) and over the other forms.
            let mut eye: f32 = ground + (tall * 0.3).clamp(3.0, 12.0);
            for s in 1..60 {
                let t = s as f32 / 60.0 * 0.92;
                let p = [cx + (target[0] - cx) * t, cz + (target[2] - cz) * t];
                let mut top = h.sample_world(p[0], p[1]) + 1.0;
                for (j, o) in rocks.forms.iter().enumerate() {
                    if j == i {
                        continue;
                    }
                    let d = ((o.origin[0] - p[0]).powi(2) + (o.origin[2] - p[1]).powi(2)).sqrt();
                    if d < o.reach_m {
                        top = top.max(o.origin[1] + o.top_m + 1.0);
                    }
                }
                // eye + (target - eye) * t >= top
                eye = eye.max((top - target[1] * t) / (1.0 - t));
            }
            let eye_h = eye - ground;
            if eye_h > 30.0 {
                continue;
            }
            let clear = -eye_h;
            // Prefer the sun behind the camera (the first renders showed
            // the sun toward -x -z of the camera at +x +z).
            let sun = (-(a.cos() * 0.5 + a.sin() * 0.6)).max(0.0) * 30.0;
            let score = clear + sun;
            let vx = target[0] - cx;
            let vz = target[2] - cz;
            let yaw = (-vx).atan2(-vz).to_degrees();
            let horiz = (vx * vx + vz * vz).sqrt();
            let pitch = (target[1] - eye).atan2(horiz).to_degrees();
            // A steep look down shows mostly ground; a steep look up
            // shows mostly sky.
            if !(-30.0..=20.0).contains(&pitch) {
                continue;
            }
            let spec = format!(
                "{} {} {}: {},{:.0},{:.0},{:.0},{:.0},{:.1}",
                f.kind.name().replace(' ', "_"),
                f.number,
                format_args!("{:.0}x{:.0}m", r * 2.0, tall),
                g.zone.seed,
                cx,
                cz,
                yaw,
                pitch,
                eye_h
            );
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, spec));
            }
        }
        if let Some((_, s)) = best {
            out.push(s);
        }
    }
    out
}

fn write_map(
    g: &bf_worldgen::fingerprint::GameZone,
    meshes: &[(RockMesh, RockMesh)],
    path: &std::path::Path,
) {
    let h = &g.zone.heights;
    let world = h.world_size();
    let px = 2.0f32;
    let n = (world / px) as usize;
    let half = world * 0.5;
    let (lo, hi) = h.min_max();
    // The top of the rock in each pixel, and its colour.
    let mut rock_top = vec![f32::NEG_INFINITY; n * n];
    let mut rock_col = vec![[0.0f32; 3]; n * n];
    for (m, _) in meshes {
        for t in m.indices.chunks_exact(3) {
            for &i in t {
                let p = m.positions[i as usize];
                let ix = ((p[0] + half) / px) as isize;
                let iz = ((p[2] + half) / px) as isize;
                if ix < 0 || iz < 0 || ix >= n as isize || iz >= n as isize {
                    continue;
                }
                let k = iz as usize * n + ix as usize;
                if p[1] > rock_top[k] && p[1] > h.sample_world(p[0], p[2]) + 0.3 {
                    rock_top[k] = p[1];
                    let c = m.colours[i as usize];
                    rock_col[k] = [c[0], c[1], c[2]];
                }
            }
        }
    }
    // Fill small gaps between vertices.
    let top0 = rock_top.clone();
    let col0 = rock_col.clone();
    for z in 1..n - 1 {
        for x in 1..n - 1 {
            let k = z * n + x;
            if top0[k].is_finite() {
                continue;
            }
            let mut best = f32::NEG_INFINITY;
            let mut c = [0.0; 3];
            let mut count = 0;
            for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let j = (z as i32 + dz) as usize * n + (x as i32 + dx) as usize;
                if top0[j].is_finite() {
                    count += 1;
                    if top0[j] > best {
                        best = top0[j];
                        c = col0[j];
                    }
                }
            }
            if count >= 3 {
                rock_top[k] = best;
                rock_col[k] = c;
            }
        }
    }
    let height_colour = |t: f32| -> [f32; 3] {
        let stops: [(f32, [f32; 3]); 5] = [
            (0.0, [0.22, 0.30, 0.20]),
            (0.25, [0.30, 0.48, 0.34]),
            (0.5, [0.66, 0.60, 0.40]),
            (0.75, [0.52, 0.36, 0.26]),
            (1.0, [0.95, 0.93, 0.90]),
        ];
        for w in stops.windows(2) {
            if t <= w[1].0 {
                let u = (t - w[0].0) / (w[1].0 - w[0].0);
                return [
                    w[0].1[0] + (w[1].1[0] - w[0].1[0]) * u,
                    w[0].1[1] + (w[1].1[1] - w[0].1[1]) * u,
                    w[0].1[2] + (w[1].1[2] - w[0].1[2]) * u,
                ];
            }
        }
        stops[4].1
    };
    let mut img = vec![0u8; n * n * 3];
    let sun = [0.5f32, 0.7, 0.5];
    let sl = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
    let surface = |k: usize, wx: f32, wz: f32| -> f32 {
        if rock_top[k].is_finite() {
            rock_top[k]
        } else {
            h.sample_world(wx, wz)
        }
    };
    for z in 0..n {
        for x in 0..n {
            let k = z * n + x;
            let wx = x as f32 * px - half + px * 0.5;
            let wz = z as f32 * px - half + px * 0.5;
            let s0 = surface(k, wx, wz);
            let sx = surface(z * n + (x + 1).min(n - 1), wx + px, wz);
            let sz = surface((z + 1).min(n - 1) * n + x, wx, wz + px);
            let nrm = [-(sx - s0) / px, 1.0, -(sz - s0) / px];
            let nl = (nrm[0] * nrm[0] + 1.0 + nrm[2] * nrm[2]).sqrt();
            let lit =
                ((nrm[0] * sun[0] + nrm[1] * sun[1] + nrm[2] * sun[2]) / (nl * sl)).clamp(0.0, 1.0);
            let light = 0.35 + 0.75 * lit;
            let mut c = if rock_top[k].is_finite() {
                rock_col[k]
            } else {
                let t = (h.sample_world(wx, wz) - lo) / (hi - lo).max(1.0);
                height_colour(t)
            };
            if !rock_top[k].is_finite() && g.zone.water.body_at(wx, wz).is_some() {
                c = [0.12, 0.32, 0.62];
            }
            // A dark outline round the rocks.
            let edge = rock_top[k].is_finite()
                && [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(dx, dz)| {
                        let xx = (x as i32 + dx).clamp(0, n as i32 - 1) as usize;
                        let zz = (z as i32 + dz).clamp(0, n as i32 - 1) as usize;
                        !rock_top[zz * n + xx].is_finite()
                    });
            let f = if edge { 0.25 } else { light };
            for (j, v) in c.iter().enumerate() {
                img[k * 3 + j] = ((v * f).clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    let mut dot = |x: f32, z: f32, r: f32, col: [u8; 3], ring: bool| {
        let cx = (x + half) / px;
        let cz = (z + half) / px;
        let rr = r / px;
        let reach = rr.ceil() as i32 + 1;
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                let on = if ring { (d - rr).abs() < 1.0 } else { d <= rr };
                if !on {
                    continue;
                }
                let (ix, iz) = (cx as i32 + dx, cz as i32 + dz);
                if ix < 0 || iz < 0 || ix >= n as i32 || iz >= n as i32 {
                    continue;
                }
                let k = (iz as usize * n + ix as usize) * 3;
                img[k..k + 3].copy_from_slice(&col);
            }
        }
    };
    for f in &g.zone.water.falls {
        for p in &f.path {
            dot(p[0], p[2], 2.5, [220, 30, 30], false);
        }
    }
    for m in g.caves.mouths() {
        dot(m.pos[0], m.pos[2], m.radius_m.max(6.0), [230, 40, 40], true);
    }
    let (sx, sz) = g.zone.start_point();
    for d in -8..=8 {
        dot(sx + d as f32 * px, sz, 1.0, [255, 255, 255], false);
        dot(sx, sz + d as f32 * px, 1.0, [255, 255, 255], false);
    }
    image::save_buffer(path, &img, n as u32, n as u32, image::ColorType::Rgb8).expect("png");
}

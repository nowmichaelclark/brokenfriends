//! A close map of the water from above, as the game draws it: the water
//! meshes over the shaded ground, with no Godot (seconds, not minutes).
//!
//! Run: `cargo run --release -p bf-worldgen --example water_map -- \
//!   --seed 5 --at 100,-40 --width 80 --out map.png`
//!
//! Options: `--plain` (not the seeded zone), `--wire` (the triangles),
//! `--falls` (print the falls and the river cells of the map),
//! `--nums` (print the ground around each place),
//! `--px N` (the size of the picture, 900). Repeat `--at` for more maps:
//! they go side by side. The colours: water from pale (thin) to blue (deep),
//! red where the drawn surface is more than 0.15 m over dry ground, white
//! falls paths, orange river lines, one dark line for each metre of ground.

use bf_worldgen::fingerprint::{game_zone, game_zone_of};
use bf_worldgen::water_mesh::{build_meshes, MeshParams};

fn main() {
    let (mut seed, mut width, mut px) = (1u32, 80.0f32, 900usize);
    let (mut plain, mut wire, mut falls, mut nums) = (false, false, false, false);
    let mut out = String::from("water_map.png");
    let mut ats: Vec<[f32; 2]> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut next = || args.next().expect("a value");
        match a.as_str() {
            "--seed" => seed = next().parse().expect("a number"),
            "--width" => width = next().parse().expect("a number"),
            "--px" => px = next().parse().expect("a number"),
            "--out" => out = next(),
            "--plain" => plain = true,
            "--wire" => wire = true,
            "--falls" => falls = true,
            "--nums" => nums = true,
            "--at" => {
                let v = next();
                let p: Vec<f32> = v.split(',').map(|s| s.parse().expect("x,z")).collect();
                ats.push([p[0], p[1]]);
            }
            other => panic!("unknown option {other}"),
        }
    }
    if ats.is_empty() {
        ats.push([0.0, 0.0]);
    }
    let g = if plain {
        game_zone(seed)
    } else {
        let base = bf_worldgen::recipe::Base::default();
        game_zone_of(&bf_worldgen::recipe::ZoneRecipe::seeded(seed, 0, 0, &base))
    };
    let (h, w) = (&g.zone.heights, &g.zone.water);
    let tiles = build_meshes(w, h, &MeshParams::default());
    if falls {
        for (n, f) in w.falls.iter().enumerate() {
            let near = |p: &[f32; 3]| {
                ats.iter()
                    .any(|a| (p[0] - a[0]).abs() < width * 0.5 && (p[2] - a[1]).abs() < width * 0.5)
            };
            if !f.path.iter().any(near) {
                continue;
            }
            println!(
                "fall {n} of body {}, {:?}, {:.1} m high, {:.1} m wide",
                f.body, f.feature, f.height_m, f.width_m
            );
            for (p, wide) in f.path.iter().zip(&f.widths) {
                println!(
                    "  {:.1},{:.1} level {:.2} ground {:.2} wide {wide:.1}",
                    p[0],
                    p[2],
                    p[1],
                    h.sample_world(p[0], p[2])
                );
            }
        }
        for c in &w.river_cells {
            let p = w.river_cell_world(c);
            if ats
                .iter()
                .any(|a| (p[0] - a[0]).abs() < width * 0.5 && (p[2] - a[1]).abs() < width * 0.5)
            {
                println!(
                    "cell {:.1},{:.1} body {} level {:.2} ground {:.2} wide {:.1}",
                    p[0],
                    p[2],
                    c.body,
                    c.level,
                    h.sample_world(p[0], p[2]),
                    c.width_m
                );
            }
        }
    }
    if nums {
        for a in &ats {
            println!(
                "ground at {},{} (centimetres over the water near there; * wet):",
                a[0], a[1]
            );
            let l = (0..40)
                .flat_map(|r| [(r, 0), (-r, 0), (0, r), (0, -r)])
                .find_map(|(x, z)| w.at(h, a[0] + x as f32, a[1] + z as f32))
                .map_or(0.0, |q| q.level);
            for dz in -7..=7 {
                let row: Vec<String> = (-9..=9)
                    .map(|dx| {
                        let (x, z) = ((a[0] + dx as f32).round(), (a[1] + dz as f32).round());
                        let (sx, sz) = w.nearest_sample(x, z).unwrap_or((0, 0));
                        let wet = w.owner[sz * w.size + sx] != 0;
                        let g = h.get(sx as isize, sz as isize);
                        format!("{:5.0}{}", (g - l) * 100.0, if wet { '*' } else { ' ' })
                    })
                    .collect();
                println!("{}", row.join(""));
            }
        }
    }
    let mut img = image::RgbImage::new((px * ats.len()) as u32, px as u32);
    for (n, at) in ats.iter().enumerate() {
        let scale = px as f32 / width;
        let (x0, z0) = (at[0] - width * 0.5, at[1] - width * 0.5);
        let mut buf = vec![[0.0f32; 3]; px * px];
        for (i, c) in buf.iter_mut().enumerate() {
            let (x, z) = (x0 + (i % px) as f32 / scale, z0 + (i / px) as f32 / scale);
            let y = h.sample_world(x, z);
            let (sx, sz) = (
                h.sample_world(x + 0.5, z) - h.sample_world(x - 0.5, z),
                h.sample_world(x, z + 0.5) - h.sample_world(x, z - 0.5),
            );
            let light = (0.75 - 0.35 * sx - 0.25 * sz) / (1.0 + sx * sx + sz * sz).sqrt();
            let slope = (sx * sx + sz * sz).sqrt().max(0.05);
            let line = (y - y.round()).abs() / slope * scale;
            let k = light.clamp(0.1, 1.0) * if line < 0.7 { 0.75 } else { 1.0 };
            *c = [225.0 * k, 190.0 * k, 135.0 * k];
        }
        for t in &tiles {
            for tri in t
                .indices
                .chunks_exact(3)
                .chain(t.deep_indices.chunks_exact(3))
            {
                let v = [tri[0], tri[1], tri[2]].map(|i| t.positions[i as usize]);
                let d = [tri[0], tri[1], tri[2]].map(|i| t.uvs[i as usize]);
                let p = v.map(|q| [(q[0] - x0) * scale, (q[2] - z0) * scale]);
                let lo = |k: usize| p[0][k].min(p[1][k]).min(p[2][k]).floor().max(0.0) as usize;
                let hi = |k: usize| p[0][k].max(p[1][k]).max(p[2][k]).ceil().max(0.0) as usize;
                let den = (p[1][1] - p[2][1]) * (p[0][0] - p[2][0])
                    + (p[2][0] - p[1][0]) * (p[0][1] - p[2][1]);
                if den.abs() < 1e-6 {
                    continue;
                }
                for pz in lo(1)..hi(1).min(px) {
                    for qx in lo(0)..hi(0).min(px) {
                        let (fx, fz) = (qx as f32, pz as f32);
                        let a = ((p[1][1] - p[2][1]) * (fx - p[2][0])
                            + (p[2][0] - p[1][0]) * (fz - p[2][1]))
                            / den;
                        let b = ((p[2][1] - p[0][1]) * (fx - p[2][0])
                            + (p[0][0] - p[2][0]) * (fz - p[2][1]))
                            / den;
                        let c = 1.0 - a - b;
                        if a < 0.0 || b < 0.0 || c < 0.0 {
                            continue;
                        }
                        let (x, z) = (x0 + fx / scale, z0 + fz / scale);
                        let y = a * v[0][1] + b * v[1][1] + c * v[2][1];
                        let over = y - h.sample_world(x, z);
                        // The ground hides the edge of the sheet.
                        if over < 0.0 {
                            continue;
                        }
                        let depth = a * d[0][0] + b * d[1][0] + c * d[2][0];
                        let foam = (a * d[0][1] + b * d[1][1] + c * d[2][1]) % 10.0;
                        let k = 1.0 - (-depth / 0.6).exp();
                        let mut col = [150.0 - 130.0 * k, 205.0 - 110.0 * k, 225.0 - 50.0 * k];
                        for q in &mut col {
                            *q += (250.0 - *q) * foam.clamp(0.0, 1.0) * 0.6;
                        }
                        if over > depth + 0.15 {
                            col = [230.0, 40.0, 40.0];
                        }
                        if wire && a.min(b).min(c) < 0.04 {
                            col = col.map(|q| q * 0.5);
                        }
                        buf[pz * px + qx] = col;
                    }
                }
            }
        }
        let mut dot = |x: f32, z: f32, r: i32, c: [f32; 3]| {
            let (cx, cz) = (((x - x0) * scale) as i32, ((z - z0) * scale) as i32);
            for dz in -r..=r {
                for dx in -r..=r {
                    let (a, b) = (cx + dx, cz + dz);
                    if a >= 0 && b >= 0 && (a as usize) < px && (b as usize) < px {
                        buf[b as usize * px + a as usize] = c;
                    }
                }
            }
        };
        for c in &w.river_cells {
            dot(c.at[0], c.at[1], 1, [240.0, 130.0, 20.0]);
        }
        for f in &w.falls {
            for s in f.path.windows(2) {
                for k in 0..20 {
                    let t = k as f32 / 20.0;
                    let m = |i: usize| s[0][i] + (s[1][i] - s[0][i]) * t;
                    dot(m(0), m(2), 1, [255.0, 255.0, 255.0]);
                }
            }
        }
        for (i, c) in buf.iter().enumerate() {
            let q = image::Rgb(c.map(|v| v.clamp(0.0, 255.0) as u8));
            img.put_pixel((n * px + i % px) as u32, (i / px) as u32, q);
        }
    }
    img.save(&out).expect("write the picture");
    println!("{out}");
}

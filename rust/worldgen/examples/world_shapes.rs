//! Draws the bare shape of many worlds side by side, to see if they differ:
//! one row for each seed, with the land from above, the caves from above and
//! the caves from the side. No plants, no loose rocks, no sky.
//!
//! `cargo run --release -p bf-worldgen --example world_shapes -- OUT.ppm 1,2,3 [plain | LAND | CAVE]`
//! With the name of a landform (`towers`) all worlds have that land, with the
//! name of a kind of cave (`maze`) only caves of that kind.
//!
//! The land has the light from the north-west, blue water and lines each 50 m.
//! The caves have the colour of their depth under the ground: yellow is near
//! the ground, red deeper, violet the deepest. White dots are the mouths. The
//! words of each row go to the terminal.

use bf_worldgen::caves::{CaveKind, NodeKind};
use bf_worldgen::landform::Kind;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::io::Write;

/// The side of one picture, in pixels, and of one pixel, in metres.
const N: usize = 400;
const PX: f32 = 5.0;
/// The height of the cut picture is this many metres for a pixel.
const PY: f32 = 2.0;

fn ramp(t: f32) -> [f32; 3] {
    let stops = [
        [255.0, 235.0, 120.0],
        [245.0, 140.0, 50.0],
        [200.0, 50.0, 60.0],
        [110.0, 40.0, 130.0],
        [60.0, 40.0, 160.0],
    ];
    let u = t.clamp(0.0, 0.999) * (stops.len() - 1) as f32;
    let (i, f) = (u as usize, u.fract());
    [0, 1, 2].map(|k| stops[i][k] + (stops[i + 1][k] - stops[i][k]) * f)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seeds: Vec<u32> = args[1]
        .split(',')
        .map(|s| s.parse().expect("a seed"))
        .collect();
    let plain = args.get(2).is_some_and(|a| a == "plain");
    let land = args
        .get(2)
        .filter(|_| !plain)
        .and_then(|n| Kind::by_name(n));
    let mut sheet: Vec<u8> = Vec::new();
    let gap = 6;
    let width = 3 * N + 2 * gap;
    for &seed in &seeds {
        let base = Base::default();
        let mut recipe = if plain {
            ZoneRecipe::plain(seed, &base)
        } else {
            ZoneRecipe::seeded_with(seed, 0, 0, &base, land)
        };
        recipe.caves.only_kind = args
            .get(2)
            .and_then(|a| CaveKind::ALL.into_iter().find(|k| k.name() == a));
        let t0 = std::time::Instant::now();
        let zone = bf_worldgen::fingerprint::game_zone_of(&recipe);
        let secs = t0.elapsed().as_secs_f32();
        let (h, water, caves) = (&zone.zone.heights, &zone.zone.water, &zone.caves);
        let at = |i: usize| (i as f32 - N as f32 * 0.5) * PX;
        // The land from above.
        let land: Vec<[f32; 3]> = (0..N * N)
            .into_par_iter()
            .map(|i| {
                let (x, z) = (at(i % N), at(i / N));
                let e = 2.5;
                let dx = (h.sample_world(x + e, z) - h.sample_world(x - e, z)) / (2.0 * e);
                let dz = (h.sample_world(x, z + e) - h.sample_world(x, z - e)) / (2.0 * e);
                let l = (1.0 + dx * dx + dz * dz).sqrt();
                let mut q = ((dx * 0.6 + dz * 0.45 + 0.66) / l).max(0.0) * 235.0;
                let y = h.sample_world(x, z);
                if (y / 50.0).floor() != (h.sample_world(x + PX, z) / 50.0).floor()
                    || (y / 50.0).floor() != (h.sample_world(x, z + PX) / 50.0).floor()
                {
                    q *= 0.72;
                }
                if water.at(h, x, z).is_some() {
                    [q * 0.25, 60.0 + q * 0.4, 120.0 + q * 0.5]
                } else {
                    [q, q * 0.97, q * 0.9]
                }
            })
            .collect();
        // The caves: each column of air under the ground.
        let (lo, _) = h.min_max();
        let low = caves.systems.iter().map(|s| s.lowest_y).fold(lo, f32::min) - 10.0;
        let columns: Vec<(f32, Vec<bool>)> = (0..N * N)
            .into_par_iter()
            .map(|i| {
                let (x, z) = (at(i % N), at(i / N));
                let g = h.sample_world(x, z);
                let n = ((g - low) / PY).max(0.0) as usize;
                let mut col = Vec::new();
                caves.fill_cave([x, low, z], PY, [1, n + 1, 1], &mut col);
                let air: Vec<bool> = col
                    .iter()
                    .enumerate()
                    .map(|(k, v)| *v < 0.0 && low + k as f32 * PY < g)
                    .collect();
                (g, air)
            })
            .collect();
        let mut plan = vec![[24.0f32; 3]; N * N];
        let mut cut = vec![0.0f32; N * N];
        let mut deep = vec![0.0f32; N * N];
        let mut ridge = vec![low; N];
        let mut volume = 0.0f64;
        for (i, (g, air)) in columns.iter().enumerate() {
            let x = i % N;
            ridge[x] = ridge[x].max(*g);
            let shade = land[i][0] * 0.16 + 18.0;
            plan[i] = [shade; 3];
            for (k, _) in air.iter().enumerate().filter(|a| *a.1) {
                volume += f64::from(PX * PX * PY);
                let depth = g - (low + k as f32 * PY);
                plan[i] = ramp(depth / 160.0);
                if k < N {
                    let c = (N - 1 - k) * N + x;
                    cut[c] += 1.0;
                    deep[c] += depth;
                }
            }
            // The highest air of the column wins; dark under several floors.
            if let Some(top) = air.iter().rposition(|a| *a) {
                let depth = g - (low + top as f32 * PY);
                plan[i] = ramp(depth / 160.0);
            }
        }
        for m in caves.systems.iter().flat_map(|s| &s.mouths) {
            let (cx, cz) = (
                m.pos[0] / PX + N as f32 * 0.5,
                m.pos[2] / PX + N as f32 * 0.5,
            );
            for dz in -2i32..=2 {
                for dx in -2i32..=2 {
                    let (x, z) = (cx as i32 + dx, cz as i32 + dz);
                    if x >= 0 && z >= 0 && (x as usize) < N && (z as usize) < N {
                        plan[z as usize * N + x as usize] = [255.0; 3];
                    }
                }
            }
        }
        for row in 0..N {
            let mut line: Vec<[f32; 3]> = Vec::with_capacity(width);
            line.extend(&land[row * N..(row + 1) * N]);
            line.extend(vec![[0.0; 3]; gap]);
            line.extend(&plan[row * N..(row + 1) * N]);
            line.extend(vec![[0.0; 3]; gap]);
            for (x, top) in ridge.iter().enumerate() {
                let y = low + (N - 1 - row) as f32 * PY;
                let c = row * N + x;
                line.push(if cut[c] > 0.0 {
                    let light = (0.45 + 0.09 * cut[c].sqrt()).min(1.0);
                    ramp(deep[c] / cut[c] / 160.0).map(|v| v * light)
                } else if y < *top {
                    [44.0; 3]
                } else {
                    [120.0, 130.0, 140.0]
                });
            }
            sheet.extend(line.iter().flatten().map(|v| v.clamp(0.0, 255.0) as u8));
        }
        sheet.extend(vec![0u8; width * gap * 3]);
        println!("{} ({secs:.1} s)", recipe.describe());
        for s in &caves.systems {
            let rooms = s
                .nodes
                .iter()
                .filter(|n| n.kind == NodeKind::Chamber)
                .count();
            println!(
                "  {:>2} {:9} at {:4.0} {:4.0}: {} mouths, {rooms} rooms, {:.0} m of ways, {:.0} m deep",
                s.index,
                s.kind.name(),
                s.mouths[0].pos[0],
                s.mouths[0].pos[2],
                s.mouths.len(),
                s.edges.iter().map(|e| e.length_m).sum::<f32>(),
                s.highest_mouth_y() - s.lowest_y,
            );
        }
        println!("  cave air: {:.0} thousand cubic metres", volume / 1000.0);
    }
    let rows = sheet.len() / width / 3;
    let mut f = std::fs::File::create(&args[0]).expect("the file");
    write!(f, "P6\n{width} {rows}\n255\n").expect("write");
    f.write_all(&sheet).expect("write");
}

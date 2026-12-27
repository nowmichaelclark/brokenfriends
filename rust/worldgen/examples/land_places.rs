//! Draws the places of the land from above, one row for each seed: the whole
//! zone, then each place with one pixel for 1 m (`landform/places.rs`). The
//! blue is the water, the lines are 10 m apart, orange is a way through rock.
//!
//! `cargo run --release -p bf-worldgen --example land_places -- OUT.ppm 1,2,3 [LAND]`

use bf_worldgen::highlands::{generate, Zone};
use bf_worldgen::landform::Kind;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::io::Write;

const N: usize = 330;
const MOST: usize = 6;

/// A picture of the ground round a point with this many metres for a pixel.
fn picture(zone: &Zone, at: [f32; 2], px: f32, line_m: f32) -> Vec<[u8; 3]> {
    let h = &zone.heights;
    (0..N * N)
        .into_par_iter()
        .map(|i| {
            let x = at[0] + ((i % N) as f32 - N as f32 * 0.5) * px;
            let z = at[1] + ((i / N) as f32 - N as f32 * 0.5) * px;
            let e = 0.5 * px.max(1.0);
            let dx = (h.sample_world(x + e, z) - h.sample_world(x - e, z)) / (2.0 * e);
            let dz = (h.sample_world(x, z + e) - h.sample_world(x, z - e)) / (2.0 * e);
            let l = (1.0 + dx * dx + dz * dz).sqrt();
            let mut q = ((dx * 0.6 + dz * 0.45 + 0.66) / l).max(0.0) * 220.0 + 15.0;
            let y = h.sample_world(x, z);
            let step = |a: f32| (a / line_m).floor();
            if step(y) != step(h.sample_world(x + px, z))
                || step(y) != step(h.sample_world(x, z + px))
            {
                q *= 0.72;
            }
            let way = zone.carves.iter().any(|c| {
                c.path
                    .iter()
                    .any(|p| (p[0] - x).hypot(p[2] - z) < 0.6 * px.max(1.0) + 0.6)
            });
            let rgb = if way {
                [255.0, 130.0, 20.0]
            } else if let Some(w) = zone.water.at(h, x, z) {
                let d = (1.0 - w.depth / 9.0).clamp(0.25, 1.0);
                [
                    q * 0.2 * d,
                    (60.0 + q * 0.45) * d,
                    (130.0 + q * 0.45) * d.max(0.5),
                ]
            } else {
                [q, q * 0.97, q * 0.9]
            };
            rgb.map(|v: f32| v.clamp(0.0, 255.0) as u8)
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let land = args.get(2).and_then(|n| Kind::by_name(n));
    let gap = 4;
    let width = (MOST + 1) * (N + gap);
    let mut sheet: Vec<u8> = Vec::new();
    for seed in args[1]
        .split(',')
        .map(|s| s.parse::<u32>().expect("a seed"))
    {
        let r = ZoneRecipe::seeded_with(seed, 0, 0, &Base::default(), land);
        let t = std::time::Instant::now();
        let zone = generate(r.zone_seed(), 2048, 1.0, &r.highlands);
        println!(
            "Seed {seed}: {} on {:?}, {:.1} s, {} falls, {} waters",
            r.highlands.land.map_or(String::new(), |l| l.describe()),
            r.highlands.geology.as_ref().map(|g| g.rock),
            t.elapsed().as_secs_f32(),
            zone.water.falls.len(),
            zone.water.bodies.len(),
        );
        for (i, line) in zone.places.describe().iter().enumerate() {
            println!("  {} {line}", i + 1);
        }
        for (c, _) in &zone.places.ways {
            let level = |k: usize, l: usize| {
                let (a, b) = (c.path[k], c.path[l]);
                (0..6)
                    .map(|m| {
                        let t = 0.33 * m as f32;
                        let p = [a[0] + (a[0] - b[0]) * t, a[2] + (a[2] - b[2]) * t];
                        zone.water
                            .at(&zone.heights, p[0], p[1])
                            .map_or(0.0, |w| w.level)
                    })
                    .collect::<Vec<_>>()
            };
            let n = c.path.len() - 1;
            for q in [c.path[0], c.path[n]] {
                let y = zone.heights.sample_world(q[0], q[2]);
                let w = zone.water.body_at(q[0], q[2]);
                print!(
                    "  end {:.0} {:.0} ground {y:.1} {:?};",
                    q[0],
                    q[2],
                    w.map(|b| (b.kind, b.level, b.spill))
                );
            }
            println!(
                "  way at {:.1}: {:.1?} {:.1?}",
                c.path[0][1],
                level(0, 1),
                level(n, n - 1)
            );
        }
        println!("  waters in the rock: {:?}", zone.swims);
        let mut row = vec![picture(&zone, [0.0, 0.0], 2048.0 / N as f32, 50.0)];
        for p in zone.places.list.iter().take(MOST) {
            row.push(picture(&zone, p.at, 1.0, 10.0));
        }
        row.resize(MOST + 1, vec![[0; 3]; N * N]);
        for y in 0..N + gap {
            for pic in &row {
                for x in 0..N + gap {
                    let c = if x < N && y < N {
                        pic[y * N + x]
                    } else {
                        [0; 3]
                    };
                    sheet.extend(c);
                }
            }
        }
    }
    let high = sheet.len() / 3 / width;
    let mut f = std::fs::File::create(&args[0]).expect("a file");
    write!(f, "P6\n{width} {high}\n255\n").unwrap();
    f.write_all(&sheet).unwrap();
}

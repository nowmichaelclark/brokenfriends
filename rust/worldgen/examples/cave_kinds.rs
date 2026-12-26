//! Close-ups of the cave systems of one kind: the plan and the side, at the
//! same scale, and the numbers that tell two kinds apart.
//!
//! `cargo run --release -p bf-worldgen --example cave_kinds -- OUT.ppm KIND|all 1,2,3 [MOST]`
//!
//! One row for each system, the largest first. Left: the floors from above, as
//! light as they are high (rock that stands in the cave is dark). Right: the
//! air from the side, with the ground as a line. The grid has 20 m squares.

use bf_worldgen::caves::{CaveKind, Caves, EdgeKind, NodeKind};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::io::Write;

const N: usize = 320;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let only = CaveKind::ALL.into_iter().find(|k| k.name() == args[1]);
    let most: usize = args.get(3).map_or(2, |a| a.parse().expect("a number"));
    let mut sheet: Vec<u8> = Vec::new();
    println!("kind      seed  size m   deep  ways m  wide  high  rooms  loops mouths throat  shapes  air m3  largest  build ms");
    for seed in args[2]
        .split(',')
        .map(|s| s.parse::<u32>().expect("a seed"))
    {
        let mut recipe = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
        recipe.caves.only_kind = only;
        let zone =
            bf_worldgen::highlands::generate(recipe.zone_seed(), 2048, 1.0, &recipe.highlands);
        let t0 = std::time::Instant::now();
        let caves = Caves::generate(&zone, &recipe.smoke, &recipe.caves);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        println!("# {}: {} shapes", recipe.describe(), caves.shape_count());
        let mut order: Vec<usize> = (0..caves.systems.len()).collect();
        let size = |i: &usize| {
            let s = &caves.systems[*i];
            -s.edges.iter().map(|e| e.length_m).sum::<f32>()
        };
        order.sort_by(|a, b| size(a).total_cmp(&size(b)));
        for (row, &i) in order.iter().enumerate() {
            let s = &caves.systems[i];
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            let mut grow = |p: [f32; 3], r: f32| {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k] - r);
                    hi[k] = hi[k].max(p[k] + r);
                }
            };
            for e in &s.edges {
                e.path
                    .iter()
                    .zip(&e.radii)
                    .for_each(|(p, r)| grow(*p, r + 3.0));
            }
            for n in s.nodes.iter().filter(|n| n.kind == NodeKind::Chamber) {
                grow(n.pos, n.radius_m + 3.0);
            }
            for f in &s.air {
                let (a, b) = f.duct.bounds();
                grow(a, 3.0);
                grow(b, 3.0);
            }
            lo[1] = s.lowest_y - 4.0;
            hi[1] = s.highest_y + 6.0;
            // The side view looks along the short side of the plan.
            let turn = hi[2] - lo[2] > hi[0] - lo[0];
            let span = (hi[0] - lo[0]).max(hi[2] - lo[2]).max(hi[1] - lo[1]);
            let px = (span / N as f32).max(0.25);
            let mid = [0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5);
            let ny = (span / px) as usize + 1;
            let y0 = mid[1] - span * 0.5;
            let h = &zone.heights;
            // Only the systems with a picture get their air counted.
            let cells = if row < most { N * N } else { 0 };
            let columns: Vec<(f32, Vec<bool>)> = (0..cells)
                .into_par_iter()
                .map(|q| {
                    let x = mid[0] + ((q % N) as f32 - N as f32 * 0.5) * px;
                    let z = mid[2] + ((q / N) as f32 - N as f32 * 0.5) * px;
                    let g = h.sample_world(x, z);
                    let mut col = Vec::new();
                    if caves.wall_near(x, z) {
                        caves.fill_cave([x, y0, z], px, [1, ny, 1], &mut col);
                    }
                    let air = col
                        .iter()
                        .enumerate()
                        .map(|(k, v)| *v < 0.0 && y0 + k as f32 * px < g)
                        .collect();
                    (g, air)
                })
                .collect();
            let volume: f32 = columns
                .iter()
                .map(|c| c.1.iter().filter(|a| **a).count())
                .sum::<usize>() as f32
                * px.powi(3);
            // Tunnels only: how wide and high the free space round a way is.
            let (mut wide, mut high, mut n) = (0.0f32, 0.0f32, 0.0f32);
            for e in s.edges.iter().filter(|e| e.kind == EdgeKind::Tunnel) {
                for w in e.path.windows(2) {
                    let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
                    let l = d[0].hypot(d[1]).max(1e-3);
                    let m = [0, 1, 2].map(|k| (w[0][k] + w[1][k]) * 0.5);
                    let free = |v: [f32; 3]| {
                        (0..80)
                            .map(|k| k as f32 * 0.5)
                            .find(|t| {
                                let q = [m[0] + v[0] * t, m[1] + v[1] * t, m[2] + v[2] * t];
                                caves.cave_value(q) >= 0.0
                            })
                            .unwrap_or(40.0)
                    };
                    let side = [-d[1] / l, 0.0, d[0] / l];
                    wide += free(side) + free(side.map(|v| -v));
                    high += free([0.0, 1.0, 0.0]) + free([0.0, -1.0, 0.0]);
                    n += 1.0;
                }
            }
            let rooms = s.chambers().count();
            let largest = s
                .chambers()
                .map(|c| s.nodes[c].radius_m * 2.0)
                .fold(0.0, f32::max);
            let loops = s.edges.len() + 1 - s.nodes.len().min(s.edges.len());
            let throat = s.edges[0].length_m;
            println!(
                "{:9} {seed:4} {:4.0}x{:<4.0} {:4.0} {:6.0} {:6.1}{:6.1} {rooms:5} {loops:6} {:5} {throat:7.0} {:7} {volume:8.0} {largest:6.0} {ms:8.0}   at {:.0},{:.0}",
                s.kind.name(),
                hi[0] - lo[0],
                hi[2] - lo[2],
                s.highest_y - s.lowest_y,
                s.edges.iter().map(|e| e.length_m).sum::<f32>(),
                wide / n.max(1.0),
                high / n.max(1.0),
                s.mouths.len(),
                s.air.len() + s.stones.len(),
                s.mouths[0].pos[0],
                s.mouths[0].pos[2],
            );
            if row >= most {
                continue;
            }
            let mut plan = vec![[30.0f32; 3]; N * N];
            let mut side = vec![0.0f32; N * N];
            let mut line = vec![f32::MIN; N];
            for (q, (g, air)) in columns.iter().enumerate() {
                let (x, z) = (q % N, q / N);
                let along = if turn { z } else { x };
                line[along] = line[along].max(*g);
                let mut last = false;
                for (k, a) in air.iter().enumerate() {
                    if *a && k < N {
                        side[(N - 1 - k) * N + along] += 1.0;
                    }
                    if *a && !last {
                        // A floor: the highest one shows.
                        let t = k as f32 / ny as f32;
                        let up = air[k..].iter().take_while(|a| **a).count() as f32 * px;
                        let day = up + k as f32 * px + y0 > g - 1.5;
                        plan[q] = if day {
                            [255.0, 235.0, 120.0]
                        } else {
                            [70.0 + 150.0 * t, 110.0 + 70.0 * t, 200.0 - 90.0 * t]
                        };
                        let shade = 0.6 + 0.4 * (up / 14.0).min(1.0);
                        plan[q] = plan[q].map(|v| v * shade);
                    }
                    last = *a;
                }
                let m = [
                    mid[0] + (x as f32 - N as f32 * 0.5) * px,
                    mid[2] + (z as f32 - N as f32 * 0.5) * px,
                ];
                if m.iter().any(|v| v.rem_euclid(20.0) < px) {
                    plan[q] = plan[q].map(|v| v * 0.85 + 12.0);
                }
            }
            for z in 0..N {
                for x in 0..N {
                    sheet.extend(plan[z * N + x].map(|v| v.clamp(0.0, 255.0) as u8));
                }
                sheet.extend([0u8; 12]);
                let y = y0 + (N - 1 - z) as f32 * px;
                for x in 0..N {
                    let c = side[z * N + x];
                    let light = if c > 0.0 {
                        70.0 + 185.0 * (c * px / 30.0).min(1.0).sqrt()
                    } else {
                        0.0
                    };
                    let base = if y > line[x] {
                        [120.0, 135.0, 150.0]
                    } else {
                        [40.0; 3]
                    };
                    let grid = if y.rem_euclid(20.0) < px { 14.0 } else { 0.0 };
                    let v = if c > 0.0 {
                        [light, light * 0.8, light * 0.45]
                    } else {
                        base
                    };
                    sheet.extend(v.map(|v| (v + grid).clamp(0.0, 255.0) as u8));
                }
            }
            sheet.extend(vec![0u8; (2 * N + 4) * 3 * 6]);
        }
    }
    let width = 2 * N + 4;
    let rows = sheet.len() / width / 3;
    let mut f = std::fs::File::create(&args[0]).expect("the file");
    write!(f, "P6\n{width} {rows}\n255\n").expect("write");
    f.write_all(&sheet).expect("write");
}

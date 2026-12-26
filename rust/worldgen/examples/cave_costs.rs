//! What the caves of a world cost: the time to make them, the time of one
//! chunk of 32 m, and the triangles that the game can have in view.
//!
//! `cargo run --release -p bf-worldgen --example cave_costs -- 1,2,3 [plain]`

use bf_worldgen::cave_mesh::{build_chunk, CaveMeshParams, CaveWorld, ChunkInput, CHUNK_M};
use bf_worldgen::caves::Caves;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::time::Instant;

/// The game has a mesh for the chunks this near to the camera.
const NEAR_M: f32 = 96.0;

/// The time that this thread really ran, in ms: other programs do not count.
fn cpu_ms() -> f32 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|t| t.split(' ').next()?.parse::<f64>().ok())
        .map_or(0.0, |ns| (ns * 1e-6) as f32)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let plain = args.get(1).is_some_and(|a| a == "plain");
    for seed in args[0]
        .split(',')
        .map(|s| s.parse::<u32>().expect("a seed"))
    {
        let recipe = if plain {
            ZoneRecipe::plain(seed, &Base::default())
        } else {
            ZoneRecipe::seeded(seed, 0, 0, &Base::default())
        };
        let zone =
            bf_worldgen::highlands::generate(recipe.zone_seed(), 2048, 1.0, &recipe.highlands);
        let ms = |t: Instant| t.elapsed().as_secs_f32() * 1000.0;
        let mut best = f32::MAX;
        let mut caves = None;
        for _ in 0..3 {
            let t = Instant::now();
            caves = Some(Caves::generate(&zone, &recipe.smoke, &recipe.caves));
            best = best.min(ms(t));
        }
        let caves = caves.expect("three tries");
        let t = Instant::now();
        let world = CaveWorld::new(caves.into(), zone.heights.clone(), zone.ground_colours());
        let world_ms = ms(t);
        let params = CaveMeshParams::default();
        let input = ChunkInput {
            caves: &world.caves,
            ground: &world.ground,
            colours: &world.colours,
            rim: &world.rim,
            edge: &world.edge,
            params: &params,
            water: Some(&world.water),
        };
        let chunks: Vec<([f32; 3], usize, f32)> = world
            .wall_chunks
            .par_iter()
            .map(|&k| {
                let t = cpu_ms();
                let m = build_chunk(&input, k);
                (
                    k.map(|v| (v as f32 + 0.5) * CHUNK_M),
                    m.indices.len() / 3,
                    cpu_ms() - t,
                )
            })
            .collect();
        let near = |c: [f32; 3]| -> usize {
            let d = |q: &[f32; 3]| (0..3).map(|i| (q[i] - c[i]).powi(2)).sum::<f32>().sqrt();
            chunks
                .iter()
                .filter(|q| d(&q.0) < NEAR_M)
                .map(|q| q.1)
                .sum()
        };
        let sum = |f: &dyn Fn(&bf_worldgen::caves::CaveExtra) -> usize| -> usize {
            world.caves.systems.iter().map(|s| f(&s.extra)).sum()
        };
        println!(
            "seed {seed}: rimstone {}, crystals {}, canyons {}, beds {}, lakes {} asked, {} waters made",
            sum(&|e| e.gours.len()),
            sum(&|e| e.crystals.len()),
            sum(&|e| e.canyons.len()),
            sum(&|e| e.beds.len()),
            sum(&|e| e.pools.len()),
            world.water.bodies.len(),
        );
        let slow = chunks
            .iter()
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .expect("a chunk");
        let own = world.caves.systems.iter().min_by(|a, b| {
            let d = |s: &bf_worldgen::caves::CaveSystem| {
                s.nodes
                    .iter()
                    .map(|n| (0..3).map(|i| (n.pos[i] - slow.0[i]).powi(2)).sum::<f32>())
                    .fold(f32::MAX, f32::min)
            };
            d(a).total_cmp(&d(b))
        });
        println!(
            "slowest: {:.0} ms at {:?} in {:?}",
            slow.2,
            slow.0,
            own.map(|s| s.kind)
        );
        let most = chunks.iter().map(|c| near(c.0)).max().unwrap_or(0);
        let mut times: Vec<f32> = chunks.iter().map(|c| c.2).collect();
        times.sort_by(f32::total_cmp);
        let at = |t: f32| times[((times.len() - 1) as f32 * t) as usize];
        println!(
            "seed {seed}: caves {best:.0} ms (best of 3), world {world_ms:.0} ms, {} systems, {} shapes, {} chunks, {} thousand triangles, at most {} thousand within {NEAR_M} m, a chunk {:.1} ms (middle) {:.1} (95%) {:.1} (most)",
            world.caves.systems.len(),
            world.caves.shape_count(),
            chunks.len(),
            chunks.iter().map(|c| c.1).sum::<usize>() / 1000,
            most / 1000,
            at(0.5),
            at(0.95),
            at(1.0),
        );
    }
}

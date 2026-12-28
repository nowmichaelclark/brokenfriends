//! Prints the water of the caves of some seeds: the mood, the pools,
//! the streams and the falls, and the time to make them.
//!
//! `--list` prints each body. `--seeded` uses the seeded zones. `--eyes` prints
//! a view over each large body, for `--bf-look-at`: from its water, toward the
//! longest free line.
//!
//! `cargo run --release -p bf-worldgen --example cave_water -- 1 3 7 12 42 99`

use bf_worldgen::cave_water::{CaveWater, CaveWaterParams};
use bf_worldgen::fingerprint::{game_zone, game_zone_of};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use std::time::Instant;

fn main() {
    let list = std::env::args().any(|a| a == "--list");
    let near: Option<Vec<f32>> = std::env::var("CW_NEAR")
        .ok()
        .map(|v| v.split(',').map(|x| x.parse().unwrap()).collect());
    for arg in std::env::args().skip(1).filter(|a| !a.starts_with("--")) {
        let seed: u32 = arg.parse().expect("a seed");
        let g = if std::env::args().any(|a| a == "--seeded") {
            game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()))
        } else {
            game_zone(seed)
        };
        let t = Instant::now();
        let w = CaveWater::generate(&g.caves, &g.zone.heights, &CaveWaterParams::default());
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let tris: usize = w
            .meshes(&g.caves, &g.zone.heights)
            .iter()
            .map(|m| m.indices.len() / 3)
            .sum();
        println!(
            "seed {seed}: {} ({ms:.0} ms, {tris} triangles)",
            w.summary()
        );
        println!("  {:?}", w.stats);
        if std::env::args().any(|a| a == "--eyes") {
            for b in w.bodies.iter().filter(|b| b.area_m2 > 200.0) {
                let best = b
                    .cells
                    .iter()
                    .filter(|(_, cell)| cell.wet)
                    .step_by(7)
                    .flat_map(|((i, j), cell)| {
                        let eye = [*i as f32 * w.cell_m, cell.level + 1.0, *j as f32 * w.cell_m];
                        (0..16).map(move |k| (eye, k as f32 * std::f32::consts::FRAC_PI_8))
                    })
                    .filter(|(eye, _)| g.caves.cave_value(*eye) < -0.8)
                    .map(|(eye, a)| {
                        let d = [a.cos(), 0.0, a.sin()];
                        let free = g.caves.ray_hit(&g.zone.heights, eye, d, 90.0);
                        (free.unwrap_or(5.0), eye, d)
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((free, eye, d)) = best {
                    println!(
                        "  {} {:.0} m2, {free:.0} m free: {seed},{:.1},{:.1},{:.0},4,{:.1},1",
                        b.kind.name(),
                        b.area_m2,
                        eye[0],
                        eye[2],
                        (-d[0]).atan2(-d[2]).to_degrees(),
                        eye[1]
                    );
                }
            }
        }
        if let Some(n) = &near {
            for b in &w.bodies {
                for (c, cell) in &b.cells {
                    let (x, z) = (c.0 as f32 * w.cell_m, c.1 as f32 * w.cell_m);
                    if (x - n[0]).hypot(z - n[2]) < n[3] && (cell.level - n[1]).abs() < 6.0 {
                        println!(
                            "  near: body {} {} cell {:?} wet {} level {:.2} floor {:.2}",
                            b.number,
                            b.kind.name(),
                            c,
                            cell.wet,
                            cell.level,
                            cell.floor
                        );
                        break;
                    }
                }
            }
            for f in &w.falls {
                if (f.top[0] - n[0]).hypot(f.top[2] - n[2]) < n[3] * 2.0 {
                    println!(
                        "  near fall {} top {:?} bottom {:?} w {} dir {:?}",
                        f.source.name(),
                        f.top,
                        f.bottom,
                        f.width_m,
                        f.dir
                    );
                }
            }
        }
        if list {
            for b in &w.bodies {
                let wet = b.cells.iter().filter(|c| c.1.wet).count();
                let c = b
                    .cells
                    .iter()
                    .find(|c| c.1.wet)
                    .map(|c| c.0)
                    .unwrap_or((0, 0));
                println!(
                    "  #{} {} sys {} {} level {:.1} area {:.0} deep {:.1} cells {} at ({}, {}) {}",
                    b.number,
                    b.kind.name(),
                    b.system,
                    b.look.name(),
                    b.level,
                    b.area_m2,
                    b.max_depth_m,
                    wet,
                    c.0,
                    c.1,
                    b.note
                );
            }
            for f in &w.falls {
                println!(
                    "  fall {} sys {} {} h {:.1} w {:.1} top ({:.0},{:.0},{:.0}) pool {:?}",
                    f.source.name(),
                    f.system,
                    f.look.name(),
                    f.height_m(),
                    f.width_m,
                    f.top[0],
                    f.top[1],
                    f.top[2],
                    f.pool
                );
            }
        }
    }
}

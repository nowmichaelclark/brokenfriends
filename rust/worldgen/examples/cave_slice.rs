//! Draws an upright cut through the caves with characters: `#` rock, `.` air,
//! `~` water, `*` the place itself. For a place where the bear gets stuck.
//!
//! `cargo run --release -p bf-worldgen --example cave_slice -- SEED
//! plain|seeded X,Y,Z [DEGREES] [HALF_WIDTH]`: one column and one row for
//! each half metre. The cut runs along +X at 0 degrees, along +Z at 90.

use bf_worldgen::cave_water::{CaveWater, CaveWaterParams};
use bf_worldgen::fingerprint::{game_zone, game_zone_of};
use bf_worldgen::recipe::{Base, ZoneRecipe};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let seed: u32 = a[0].parse().expect("a seed");
    let g = if a[1] == "seeded" {
        game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()))
    } else {
        game_zone(seed)
    };
    let number = |s: &String| -> f32 { s.parse().expect("a number") };
    let v: Vec<f32> = a[2].split(',').map(|x| number(&x.to_string())).collect();
    let (sn, cs) = a.get(3).map_or(0.0, number).to_radians().sin_cos();
    let half = (a.get(4).map_or(20.0, number) * 2.0) as i32;
    let water = CaveWater::generate(&g.caves, &g.zone.heights, &CaveWaterParams::default());
    for row in (-20..=28).rev() {
        let y = v[1] + row as f32 * 0.5;
        let line: String = (-half..=half)
            .map(|k| {
                let (x, z) = (v[0] + k as f32 * 0.5 * cs, v[2] + k as f32 * 0.5 * sn);
                match (k, row) {
                    (0, 0) => '*',
                    _ if g.caves.cave_value([x, y, z]) >= 0.0 => '#',
                    _ if water.at(x, y, z, 0.0).is_some_and(|w| w.level > y) => '~',
                    _ => '.',
                }
            })
            .collect();
        println!("{y:7.1} {line}");
    }
}

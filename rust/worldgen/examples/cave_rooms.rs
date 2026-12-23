//! Lists the special rooms and passages of seeded zones, and the time of
//! the caves.
//!
//! `cargo run --release -p bf-worldgen --example cave_rooms -- 1 2 3`

use bf_worldgen::fingerprint::game_zone_of;
use bf_worldgen::recipe::{Base, ZoneRecipe};

fn main() {
    for a in std::env::args().skip(1) {
        let seed: u32 = a.parse().expect("a seed");
        let g = game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()));
        println!("seed {seed}: wild {:.2}", g.recipe.dials.wild);
        for s in &g.caves.systems {
            let e = &s.extra;
            println!(
                "  system {}: beds {}, chains {}, crystals {}, pools planned {}",
                s.index,
                e.beds.len(),
                e.chains.len(),
                e.crystals.len(),
                e.pools.len()
            );
            for r in &e.rooms {
                println!(
                    "    {} at {:.0?}, radius {:.0} m",
                    r.kind.name(),
                    r.look,
                    r.radius_m
                );
            }
        }
    }
}

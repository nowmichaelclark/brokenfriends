//! Prints the ground and the water of a square as numbers, to find the shape
//! behind a fault of a picture or of the audit.
//!
//! `cargo run --release -p bf-worldgen --example ground_grid -- SEED
//! plain|seeded X0,Z0,X1,Z1,STEP`: the height of each sample, and after a `~`
//! the body and the depth of the water. The bodies come at the end.

use bf_worldgen::fingerprint::{game_zone, game_zone_of};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use std::collections::BTreeSet;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [seed, kind, area] = &args[..] else {
        eprintln!("give: SEED plain|seeded X0,Z0,X1,Z1,STEP");
        std::process::exit(2);
    };
    let seed: u32 = seed.parse().expect("a seed");
    let area: Vec<i32> = area
        .split(',')
        .map(|v| v.parse().expect("a number"))
        .collect();
    let g = if kind == "seeded" {
        game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()))
    } else {
        game_zone(seed)
    };
    let (water, h) = (&g.zone.water, &g.zone.heights);
    let level = water.level_field();
    let half = h.size as i32 / 2;
    let step = area[4].max(1) as usize;
    let columns = || (area[0]..=area[2]).step_by(step);
    let mut seen = BTreeSet::new();
    let head: Vec<String> = columns().map(|x| format!("{x:>7}{:9}", "")).collect();
    println!("      {}", head.join(""));
    for z in (area[1]..=area[3]).step_by(step) {
        let mut line = format!("{z:6}");
        for x in columns() {
            let i = (z + half) as usize * h.size + (x + half) as usize;
            line += &match water.owner[i] {
                0 => format!("{:7.1}{:9}", h.data[i], ""),
                o => {
                    seen.insert(o as usize - 1);
                    format!(
                        "{:7.1} ~{:<7}",
                        h.data[i],
                        format!("{}:{:.1}", o - 1, level[i] - h.data[i])
                    )
                }
            };
        }
        println!("{line}");
    }
    for o in seen {
        let b = &water.bodies[o];
        println!("body {o}: {:?} {:?}, level {:.2}", b.kind, b.look, b.level);
    }
}

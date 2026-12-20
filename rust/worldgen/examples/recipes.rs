//! Lists the seeded recipes of many seeds: the wildness, the dials, the
//! palette and the main terrain and water values (`plan/variety.md`).
//! No zone is made, so 10,000 seeds take less than a second.
//!
//! Run: `cargo run --release -p bf-worldgen --example recipes -- --count 40`
//!
//! Options:
//! - `--seeds A,B,C` or `--count N` (the seeds 1 to N). Default 1 to 20.
//! - `--table N`: only the share of each wildness class and palette in
//!   the seeds 1 to N.

use bf_worldgen::looks::PALETTES;
use bf_worldgen::recipe::{Base, WildClass, ZoneRecipe};

fn main() {
    let mut seeds: Vec<u32> = Vec::new();
    let mut table = 0u32;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--seeds" => seeds.extend(
                args.next()
                    .expect("--seeds needs a list")
                    .split(',')
                    .map(|s| s.trim().parse::<u32>().expect("a seed is a number")),
            ),
            "--count" => {
                let n: u32 = args.next().expect("a number").parse().expect("a number");
                seeds.extend(1..=n);
            }
            "--table" => table = args.next().expect("a number").parse().expect("a number"),
            other => panic!("unknown option {other}"),
        }
    }
    let base = Base::default();
    if table > 0 {
        let mut class = [0u32; 4];
        let mut pal = vec![0u32; PALETTES.len()];
        for seed in 1..=table {
            let r = ZoneRecipe::seeded(seed, 0, 0, &base);
            class[r.dials.wild_class() as usize] += 1;
            pal[r.looks.palette] += 1;
        }
        let pct = |c: u32| 100.0 * c as f32 / table as f32;
        let names = [
            WildClass::Calm,
            WildClass::Ordinary,
            WildClass::Wild,
            WildClass::Extraordinary,
        ];
        for (n, c) in names.iter().zip(&class) {
            println!("{}: {:.1}%", n.name(), pct(*c));
        }
        for (p, c) in PALETTES.iter().zip(&pal) {
            println!("{}: {:.1}%", p.name, pct(*c));
        }
        return;
    }
    if seeds.is_empty() {
        seeds = (1..=20).collect();
    }
    println!("| Seed | Class | Palette | Relief m | Fog | Sun | Full lakes | Dials |");
    println!("|---|---|---|---|---|---|---|---|");
    for seed in seeds {
        let r = ZoneRecipe::seeded(seed, 0, 0, &base);
        let line = r.describe();
        let dials = line.split_once(": ").map_or("", |(_, d)| d);
        println!(
            "| {seed} | {} {:.2} | {} | {:.0} | {:.2} | {:+.0} | {:.2} | {dials} |",
            r.dials.wild_class().name(),
            r.dials.wild,
            r.looks.palette_name(),
            r.highlands.relief_m,
            r.looks.fog_scale,
            r.looks.sun_shift_deg,
            r.highlands.water.full_lake_chance,
        );
    }
}

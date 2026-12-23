//! The recipe audit (S-227): checks the numbers that the seeds choose.
//!
//! Run: `cargo run --release -p bf-worldgen --example recipe_audit`
//!
//! Options:
//! - `--recipes N`: the count of recipes of level 1 (default 10000).
//! - `--corners K/N`: also makes the zones of the part K (0 to N-1) of
//!   the corners, each with one knob at an end. `0/1` is the full list
//!   (about 10 to 20 s for each corner on 4 cores).
//! - `--seed N`: the seed of the corners (default 3).
//! - `--out FILE`: the report (default `recipes.md`).
//! - `--gate`: exit with code 1 if level 1 has a fault. A corner over a
//!   gate of the shape rules is in the report only.
//!
//! The seeded zones (level 2) are `--example audit -- --seeded`. The rules
//! are in `rust/worldgen/src/audit/recipes.rs`.

use bf_worldgen::audit::recipes::{
    audit_corner, check_recipes, corner_recipes, part_of, ports, recipe_report,
};
use bf_worldgen::recipe::Base;

fn main() {
    let mut recipes = 10_000;
    let mut corners: Option<(usize, usize)> = None;
    let mut seed = 3;
    let mut out = String::from("recipes.md");
    let mut gate = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut next = |what: &str| args.next().unwrap_or_else(|| panic!("{a} needs {what}"));
        match a.as_str() {
            "--recipes" => recipes = next("a number").parse().expect("a number"),
            "--corners" => {
                let text = next("K/N");
                let (k, n) = text.split_once('/').expect("--corners needs K/N");
                corners = Some((k.parse().expect("a number"), n.parse().expect("a number")));
            }
            "--seed" => seed = next("a number").parse().expect("a number"),
            "--out" => out = next("a file"),
            "--gate" => gate = true,
            other => panic!("unknown option {other}"),
        }
    }
    let base = Base::default();
    let ports = ports();
    let level_1 = check_recipes(recipes, &ports, &base);
    eprintln!("{recipes} recipes: {:.2} s", level_1.seconds);
    let list = corner_recipes(seed, &ports, &base);
    let all = list.len();
    let mut done = Vec::new();
    if let Some((k, n)) = corners {
        for c in part_of(list, k, n) {
            let a = audit_corner(&c);
            eprintln!(
                "{}: zone {:.1} s, {} faults",
                a.name,
                a.zone_s,
                a.faults.len()
            );
            done.push(a);
        }
    }
    let text = recipe_report(&level_1, &done, all);
    std::fs::write(&out, &text).expect("write the report");
    println!("{text}");
    if gate && !level_1.faults.is_empty() {
        eprintln!("A recipe breaks a rule. See {out}.");
        std::process::exit(1);
    }
}

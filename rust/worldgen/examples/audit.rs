//! The world audit (S-214): rules on the data of zones, with no Godot.
//!
//! Run: `cargo run --release -p bf-worldgen --example audit -- --seeds 1,7,42`
//!
//! Options:
//! - `--seeds A,B,C` or `--seed N` (repeat it): the seeds. Default 1,7,42.
//! - `--count N`: the seeds 1 to N (the nightly job uses 50).
//! - `--out FILE`: the report (default `audit.md`).
//! - `--gate`: exit with code 1 if a rule is over its gate.
//! - `--seeded`: the seeded zones (the recipe), not the plain ones.
//!
//! The rules and the limits are in `rust/worldgen/src/audit/mod.rs`.

use bf_worldgen::audit::{audit_seed, audit_seeded, report};

fn main() {
    let mut seeds: Vec<u32> = Vec::new();
    let mut out = String::from("audit.md");
    let mut gate = false;
    let mut seeded = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--seeds" => seeds.extend(
                args.next()
                    .expect("--seeds needs a list")
                    .split(',')
                    .map(|s| s.trim().parse::<u32>().expect("a seed is a number")),
            ),
            "--seed" => seeds.push(
                args.next()
                    .expect("--seed needs a number")
                    .parse()
                    .expect("a number"),
            ),
            "--count" => {
                let n: u32 = args
                    .next()
                    .expect("--count needs a number")
                    .parse()
                    .expect("a number");
                seeds.extend(1..=n);
            }
            "--out" => out = args.next().expect("--out needs a file"),
            "--gate" => gate = true,
            "--seeded" => seeded = true,
            other => panic!("unknown option {other}"),
        }
    }
    if seeds.is_empty() {
        seeds = vec![1, 7, 42];
    }
    let mut audits = Vec::new();
    for seed in seeds {
        let a = if seeded {
            audit_seeded(seed)
        } else {
            audit_seed(seed)
        };
        eprintln!(
            "seed {seed}: zone {:.1} s, audit {:.1} s",
            a.zone_s, a.audit_s
        );
        audits.push(a);
    }
    let text = report(&audits);
    std::fs::write(&out, &text).expect("write the report");
    println!("{text}");
    if gate && audits.iter().any(|a| !a.gate_faults().is_empty()) {
        eprintln!("The audit is over a gate. See {out}.");
        std::process::exit(1);
    }
}

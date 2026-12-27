//! The world audit (S-214): rules on the data of zones, with no Godot.
//!
//! Run: `cargo run --release -p bf-worldgen --example audit -- --seeds 1,7,42`
//!
//! Options:
//! - `--seeds A,B,C` or `--seed N` (repeat it): the seeds. Default 1,7,42.
//! - `--count N`: the seeds 1 to N (the nightly job uses 50).
//! - `--out FILE`: the report (default `audit.md`).
//! - `--gate`: exit with code 1 if a rule is over its gate.
//! - `--only PART`: only the rules of `water`, `falls`, `props`, `caves`,
//!   `ways` (the cave tunnels), `start` or `rocks` (fast; the caves take
//!   most of the time).
//! - `--list RULE`: print each place over the limit of a rule, the ones within
//!   12 m of each other as one line (the count, the worst, the place).
//! - `--seeded`: the seeded zones (the recipe), not the plain ones.
//!
//! The rules and the limits are in `rust/worldgen/src/audit/mod.rs`.

use bf_worldgen::audit::{audit_seed_part, audit_seeded_part, report};

fn main() {
    let mut seeds: Vec<u32> = Vec::new();
    let mut out = String::from("audit.md");
    let mut gate = false;
    let mut seeded = false;
    let mut only: Option<String> = None;
    let mut list: Option<String> = None;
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
            "--list" => list = Some(args.next().expect("--list needs a rule")),
            "--only" => only = Some(args.next().expect("--only needs a part")),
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
            audit_seeded_part(seed, only.as_deref())
        } else {
            audit_seed_part(seed, only.as_deref())
        };
        eprintln!(
            "seed {seed}: zone {:.1} s, audit {:.1} s",
            a.zone_s, a.audit_s
        );
        if let Some(rule) = &list {
            let mut all = a.finding(rule).list.clone();
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut groups: Vec<(u32, f32, bf_worldgen::audit::Place)> = Vec::new();
            for (v, p) in all {
                match groups
                    .iter_mut()
                    .find(|g| (g.2.x - p.x).hypot(g.2.z - p.z) < 12.0)
                {
                    Some(g) => g.0 += 1,
                    None => groups.push((1, v, p)),
                }
            }
            for (n, v, p) in groups {
                println!(
                    "{rule} seed {seed}: {n} x, worst {v:.2} at {:.1},{:.1} {}",
                    p.x, p.z, p.note
                );
            }
        }
        if seeded {
            // The gates that the tests hold for a zone with a landform.
            for fault in bf_worldgen::audit::recipes::wide_gate_faults(&a) {
                println!("WIDE {fault}");
            }
        }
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

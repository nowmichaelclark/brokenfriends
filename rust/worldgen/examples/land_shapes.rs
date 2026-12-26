//! Draws the bare land and the water of many zones on one sheet, with no caves:
//! fast, to see if the landforms differ.
//!
//! `cargo run --release -p bf-worldgen --example land_shapes -- OUT.ppm 1,2,3 [towers,tables | all] [pixels] [x,z,metres]`
//!
//! With names of landforms: one row for each of them, and one column for each
//! seed. Without: the landforms that the seeds choose, six in a row. The light
//! is from the north-west, the water blue (falls white), and a line each 50 m.
//! The words of each picture go to the terminal.

use bf_worldgen::fingerprint::{GAME_SIZE, GAME_SPACING};
use bf_worldgen::landform::Kind;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seeds: Vec<u32> = args[1]
        .split(',')
        .map(|s| s.parse().expect("a seed"))
        .collect();
    let kinds: Vec<Option<Kind>> = match args.get(2).map(String::as_str) {
        None | Some("-") => vec![None],
        Some("all") => Kind::ALL.iter().map(|k| Some(*k)).collect(),
        Some(list) => list
            .split(',')
            .map(|n| Some(Kind::by_name(n).unwrap_or_else(|| panic!("no landform {n}"))))
            .collect(),
    };
    let n: usize = args.get(3).map_or(340, |s| s.parse().expect("pixels"));
    let part: Vec<f32> = args.get(4).map_or(vec![0.0, 0.0, 2000.0], |s| {
        s.split(',').map(|v| v.parse().expect("a number")).collect()
    });
    let px = part[2] / n as f32;
    let across = if kinds == [None] {
        seeds.len().min(6)
    } else {
        seeds.len()
    };
    let all: Vec<(Option<Kind>, u32)> = kinds
        .iter()
        .flat_map(|k| seeds.iter().map(move |s| (*k, *s)))
        .collect();
    let mut pictures: Vec<Vec<[u8; 3]>> = Vec::new();
    for (kind, seed) in &all {
        let recipe = ZoneRecipe::seeded_with(*seed, 0, 0, &Base::default(), *kind);
        let t0 = std::time::Instant::now();
        let zone = bf_worldgen::highlands::generate(
            recipe.zone_seed(),
            GAME_SIZE,
            GAME_SPACING,
            &recipe.highlands,
        );
        let secs = t0.elapsed().as_secs_f32();
        let h = &zone.heights;
        let water = &zone.water;
        let picture: Vec<[u8; 3]> = (0..n * n)
            .into_par_iter()
            .map(|i| {
                let x = part[0] + ((i % n) as f32 - n as f32 * 0.5) * px;
                let z = part[1] + ((i / n) as f32 - n as f32 * 0.5) * px;
                let e = 0.5 * px.max(1.0);
                let dx = (h.sample_world(x + e, z) - h.sample_world(x - e, z)) / (2.0 * e);
                let dz = (h.sample_world(x, z + e) - h.sample_world(x, z - e)) / (2.0 * e);
                let l = (1.0 + dx * dx + dz * dz).sqrt();
                let mut q = ((dx * 0.6 + dz * 0.45 + 0.66) / l).max(0.0) * 215.0 + 20.0;
                let y = h.sample_world(x, z);
                if (y / 50.0).floor() != (h.sample_world(x + px, z) / 50.0).floor()
                    || (y / 50.0).floor() != (h.sample_world(x, z + px) / 50.0).floor()
                {
                    q *= 0.7;
                }
                let c = if water.at(h, x, z).is_some() {
                    [q * 0.25, 60.0 + q * 0.4, 120.0 + q * 0.5]
                } else {
                    [q, q * 0.97, q * 0.9]
                };
                c.map(|v| v.clamp(0.0, 255.0) as u8)
            })
            .collect();
        let (lo, hi) = h.min_max();
        let cells = (GAME_SIZE * GAME_SIZE) as f32;
        let wet = water.owner.iter().filter(|o| **o != 0).count() as f32 / cells;
        let steep = (0..GAME_SIZE * GAME_SIZE)
            .step_by(7)
            .filter(|i| {
                let (a, b) = zone.slope(i % GAME_SIZE, i / GAME_SIZE);
                a.hypot(b) > 2.0
            })
            .count() as f32
            * 7.0
            / cells;
        let tall = water.falls.iter().map(|f| f.height_m).fold(0.0, f32::max);
        let (sx, sz) = zone.start_point();
        println!(
            "{}\n   {secs:.2} s, {lo:.0} to {hi:.0} m, water {:.0}%, cliffs {:.0}%, {} bodies, {} falls to {tall:.0} m, {} ways, start {sx:.0},{sz:.0} at {:.0} m",
            recipe.describe(),
            100.0 * wet,
            100.0 * steep,
            water.bodies.len(),
            water.falls.len(),
            zone.carves.len(),
            h.sample_world(sx, sz),
        );
        pictures.push(picture);
    }
    let gap = 5;
    let rows = pictures.len().div_ceil(across);
    let (w, t) = (across * (n + gap) - gap, rows * (n + gap) - gap);
    let mut sheet = vec![0u8; w * t * 3];
    for (k, p) in pictures.iter().enumerate() {
        let (x0, z0) = (k % across * (n + gap), k / across * (n + gap));
        for (i, c) in p.iter().enumerate() {
            let at = ((z0 + i / n) * w + x0 + i % n) * 3;
            sheet[at..at + 3].copy_from_slice(c);
        }
    }
    let mut f = std::fs::File::create(&args[0]).expect("the file");
    write!(f, "P6\n{w} {t}\n255\n").expect("write");
    f.write_all(&sheet).expect("write");
}

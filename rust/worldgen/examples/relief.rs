//! How much shape the land has at each size, and pictures of it from above.
//!
//! `cargo run --release -p bf-worldgen --example relief -- OUT.ppm SEED [SEED…]`
//!
//! For each world: the whole zone in shade, and four windows of 160 m with a
//! height line for each 2 m. Printed: the middle and the 90 % value of the
//! height that is left after the mean plane, in windows of 8, 24, 72 and 216 m.

use bf_worldgen::heightmap::HeightMap;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use std::io::Write;

/// The spread of the height round its mean plane in a window, in metres.
fn rough(h: &HeightMap, x: f32, z: f32, side: f32) -> f32 {
    const N: i32 = 12;
    let at = |i: i32| ((i as f32 + 0.5) / N as f32 - 0.5) * side;
    let (mut s, mut sx, mut sz, mut xx) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut all = Vec::new();
    for i in 0..N {
        for k in 0..N {
            let (dx, dz) = (at(i), at(k));
            let y = f64::from(h.sample_world(x + dx, z + dz));
            s += y;
            sx += y * f64::from(dx);
            sz += y * f64::from(dz);
            xx += f64::from(dx * dx);
            all.push((f64::from(dx), f64::from(dz), y));
        }
    }
    let n = all.len() as f64;
    let e: f64 = all
        .iter()
        .map(|(dx, dz, y)| (y - s / n - sx / xx * dx - sz / xx * dz).powi(2))
        .sum();
    (e / n).sqrt() as f32
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    const S: usize = 640;
    let seeds: Vec<u32> = args[1..]
        .iter()
        .map(|a| a.parse().expect("a seed"))
        .collect();
    let (w, tall) = (S * 5 + 16, seeds.len() * (S + 4));
    let mut out = vec![[255u8; 3]; w * tall];
    for (row, &seed) in seeds.iter().enumerate() {
        let r = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
        let z = bf_worldgen::highlands::generate(r.zone_seed(), 2048, 1.0, &r.highlands);
        let h = &z.heights;
        if let Some(l) = r.highlands.land {
            println!("{}", l.describe());
        }
        let wet = |x: f32, z1: f32| z.water.at(h, x, z1).is_some();
        let mut line = format!("seed {seed:4}:");
        for side in [8.0, 24.0, 72.0, 216.0] {
            let mut all: Vec<f32> = (0..40 * 40)
                .map(|i| {
                    (
                        (i % 40) as f32 * 30.0 - 600.0,
                        (i / 40) as f32 * 30.0 - 600.0,
                    )
                })
                .filter(|p| !wet(p.0, p.1))
                .map(|p| rough(h, p.0, p.1, side))
                .collect();
            all.sort_by(f32::total_cmp);
            line += &format!(
                "  {side:.0} m {:.2} {:.2}",
                all[all.len() / 2],
                all[all.len() * 9 / 10]
            );
        }
        println!("{line}");
        let views = [
            (0.0, 0.0, 1300.0, 0.0),
            (-300.0, -300.0, 160.0, 2.0),
            (250.0, -150.0, 160.0, 2.0),
            (-150.0, 250.0, 160.0, 2.0),
            (350.0, 350.0, 160.0, 2.0),
        ];
        for (col, (cx, cz, side, lines)) in views.into_iter().enumerate() {
            let m = side / S as f32;
            for j in 0..S {
                for i in 0..S {
                    let x = cx + (i as f32 - S as f32 * 0.5) * m;
                    let z1 = cz + (j as f32 - S as f32 * 0.5) * m;
                    let e = m.max(0.7);
                    let y = h.sample_world(x, z1);
                    let gx = (h.sample_world(x + e, z1) - h.sample_world(x - e, z1)) / (2.0 * e);
                    let gz = (h.sample_world(x, z1 + e) - h.sample_world(x, z1 - e)) / (2.0 * e);
                    let l = (gx * gx + gz * gz + 1.0).sqrt();
                    let lit = ((gx * 0.6 + gz * 0.5 + 0.65) / l).clamp(0.0, 1.0);
                    let mut c = [235.0 * lit + 20.0, 220.0 * lit + 20.0, 195.0 * lit + 25.0];
                    if lines > 0.0
                        && ((y / lines).fract().abs() * lines) < 0.12 * (l * m * 8.0).max(1.0)
                    {
                        c = c.map(|v| v * 0.72);
                    }
                    if wet(x, z1) {
                        c = [90.0 * lit + 20.0, 130.0 * lit + 30.0, 170.0 * lit + 40.0];
                    }
                    out[(row * (S + 4) + j) * w + col * (S + 4) + i] = c.map(|v| v as u8);
                }
            }
        }
    }
    let mut f = std::fs::File::create(&args[0]).expect("the file");
    write!(f, "P6\n{w} {tall}\n255\n").expect("written");
    f.write_all(&out.concat()).expect("written");
}

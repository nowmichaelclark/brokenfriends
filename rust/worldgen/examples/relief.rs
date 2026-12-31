//! How much shape the land has at each size, and pictures of it from above.
//!
//! `cargo run --release -p bf-worldgen --example relief -- OUT.ppm SEED[@X,Z] [SEED…]`
//!
//! For each world: the whole zone in shade, and four windows of 160 m with a
//! height line for each 2 m. Printed: the middle and the 90 % value of the
//! height that is left after the mean plane, in windows of 8, 24, 72 and 216 m, and how
//! much of the land is flat and steep.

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

/// Places where the bear can stand and sees much land: `seed,x,z,yaw,pitch,height`
/// for `--bf-look-at`.
fn eyes(seed: u32, h: &HeightMap, wet: impl Fn(f32, f32) -> bool) -> String {
    let far = |x: f32, z: f32, way: f32, up: f32| {
        // How far the eye sees over the ground, and how high the land stands there.
        let (c, s) = (-way.to_radians().sin(), -way.to_radians().cos());
        let y = h.sample_world(x, z) + 0.9;
        let mut d = 2.0f32;
        while d < 400.0 {
            if h.sample_world(x + c * d, z + s * d) > y + up * d {
                break;
            }
            d *= 1.06;
        }
        d
    };
    let mut all: Vec<(f32, f32, f32, i32, f32)> = Vec::new();
    for i in 0..60 * 60 {
        let (x, z) = (
            (i % 60) as f32 * 20.0 - 590.0,
            (i / 60) as f32 * 20.0 - 590.0,
        );
        let g = |a: f32, b: f32| h.sample_world(x + a, z + b);
        let slope = ((g(1.5, 0.0) - g(-1.5, 0.0)) / 3.0).hypot((g(0.0, 1.5) - g(0.0, -1.5)) / 3.0);
        if slope > 0.4 || wet(x, z) {
            continue;
        }
        for k in 0..12 {
            let way = k as f32 * 30.0;
            // Land in the middle distance, over and under the eye.
            let mut score = 0.0;
            let mut last = 0.0f32;
            for side in [-24.0, -12.0, 0.0, 12.0, 24.0] {
                let low = far(x, z, way + side, 0.0);
                let high = far(x, z, way + side, 0.25);
                score += (low.min(140.0) / 140.0) + 0.6 * f32::from(high < 300.0 && high > 25.0);
                score += 0.3 * ((low.ln() - last).abs()).min(1.0);
                last = low.ln();
            }
            all.push((score, x, z, k * 30, slope));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(f32, f32, i32)> = Vec::new();
    for (_, x, z, yaw, _) in all {
        if out.len() < 6 && out.iter().all(|o| (o.0 - x).hypot(o.1 - z) > 160.0) {
            out.push((x, z, yaw));
        }
    }
    let one = |(x, z, yaw): &(f32, f32, i32)| format!("{seed},{x:.0},{z:.0},{yaw},2,0.9");
    out.iter().map(one).collect::<Vec<_>>().join(";")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    const S: usize = 640;
    // `SEED@X,Z` puts the windows round that place, from 40 m to 320 m wide.
    let at = |a: &String| -> Option<(f32, f32)> {
        let (x, z) = a.split_once('@')?.1.split_once(',')?;
        Some((x.parse().ok()?, z.parse().ok()?))
    };
    let seeds: Vec<(u32, Option<(f32, f32)>)> = args[1..]
        .iter()
        .map(|a| {
            (
                a.split('@').next().unwrap_or(a).parse().expect("a seed"),
                at(a),
            )
        })
        .collect();
    let (w, tall) = (S * 5 + 16, seeds.len() * (S + 4));
    let mut out = vec![[255u8; 3]; w * tall];
    for (row, &(seed, at)) in seeds.iter().enumerate() {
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
        let slopes: Vec<f32> = (0..200 * 200)
            .map(|i| {
                (
                    (i % 200) as f32 * 6.0 - 600.0,
                    (i / 200) as f32 * 6.0 - 600.0,
                )
            })
            .filter(|p| !wet(p.0, p.1))
            .map(|(x, z)| {
                let d = |a: f32, b: f32| h.sample_world(x + a, z + b);
                ((d(1.0, 0.0) - d(-1.0, 0.0)) / 2.0).hypot((d(0.0, 1.0) - d(0.0, -1.0)) / 2.0)
            })
            .collect();
        let part = |a: f32, b: f32| {
            let some = slopes.iter().filter(|s| **s >= a && **s < b).count();
            100.0 * some as f32 / slopes.len() as f32
        };
        println!(
            "{line}  falls {}, water {:.0}%, flat (to 15 degrees) {:.0}%, slope {:.0}%, steep (from 45) {:.0}%",
            z.water.falls.len(),
            100.0 - slopes.len() as f32 / 400.0,
            part(0.0, 0.268),
            part(0.268, 1.0),
            part(1.0, 1e9)
        );
        println!("{}", eyes(seed, h, wet));
        let mut views = [
            (0.0, 0.0, 1300.0, 0.0),
            (-300.0, -300.0, 160.0, 2.0),
            (250.0, -150.0, 160.0, 2.0),
            (-150.0, 250.0, 160.0, 2.0),
            (350.0, 350.0, 160.0, 2.0),
        ];
        if let Some((x, z)) = at {
            for (k, side) in [40.0, 80.0, 160.0, 320.0].into_iter().enumerate() {
                views[k + 1] = (x, z, side, 2.0);
            }
        }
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

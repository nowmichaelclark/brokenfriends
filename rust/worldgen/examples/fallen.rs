//! The rooms that fell in: where they are, views into them, and two upright
//! cuts through each.
//!
//! `cargo run --release -p bf-worldgen --example fallen -- OUT.ppm SEED [SEED…]`
//!
//! In a cut, air is dark, rock is light, a floor to stand on is green and
//! water is blue. One pixel is half a metre.

use bf_worldgen::fingerprint::game_zone_of;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::io::Write;

const W: usize = 280;
const H: usize = 260;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut rows: Vec<Vec<[u8; 3]>> = Vec::new();
    for a in &args[1..] {
        let seed: u32 = a.parse().expect("a seed");
        let g = game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()));
        for s in &g.caves.systems {
            for pool in &s.extra.pools {
                if !pool.note.contains("fell in") {
                    continue;
                }
                let at = pool.at;
                let far = |p: [f32; 3]| (p[0] - at[0]).hypot(p[2] - at[2]);
                let Some(room) = s
                    .chambers()
                    .map(|n| &s.nodes[n])
                    .filter(|n| n.radius_m > 9.0 && (n.floor_y - at[1]).abs() < 1.0)
                    .min_by(|a, b| far(a.pos).total_cmp(&far(b.pos)))
                else {
                    continue;
                };
                let c = room.pos;
                let high = c[1] + room.half_height_m - room.floor_y;
                println!(
                    "seed {seed} system {} {:?}: at {:.0},{:.0},{:.0} half {:.0} high {:.0}, {:.0} m from the way in, ground {:.0} m over it",
                    s.index, s.kind, c[0], room.floor_y, c[2], room.radius_m, high, room.mouth_path_m,
                    g.zone.heights.sample_world(c[0], c[2]) - room.floor_y - high
                );
                let mut views = Vec::new();
                for n in &s.nodes {
                    let d = (n.pos[0] - c[0]).hypot(n.pos[2] - c[2]);
                    let y = n.pos[1] - n.radius_m;
                    if d < 0.5 * room.radius_m
                        || d > room.radius_m * 1.35
                        || y < room.floor_y - 1.0
                        || y > room.floor_y + high
                    {
                        continue;
                    }
                    let (dx, dz) = (c[0] - n.pos[0], c[2] - n.pos[2]);
                    let yaw = (-dx).atan2(-dz).to_degrees().rem_euclid(360.0);
                    let e = [n.pos[0] + dx * 0.12, n.pos[2] + dz * 0.12];
                    // The eye is in the air: over a block, not in it.
                    let eye = (0..8)
                        .map(|i| y + 1.2 + 0.5 * i as f32)
                        .find(|y| g.caves.cave_value([e[0], *y, e[1]]) < -0.5);
                    let Some(eye) = eye else {
                        continue;
                    };
                    views.push(format!(
                        "{seed},{:.1},{:.1},{yaw:.0},{:.0},{:.1},1",
                        e[0],
                        e[1],
                        if y - room.floor_y > 0.4 * high {
                            -14
                        } else {
                            14
                        },
                        eye
                    ));
                }
                views.dedup();
                println!("{}", views.join(";"));
                let mut row = vec![[0u8; 3]; 2 * W * H];
                row.par_iter_mut().enumerate().for_each(|(i, px)| {
                    let (x, y) = (i % (2 * W), H - 1 - i / (2 * W));
                    let (side, x) = (x / W, x % W);
                    let m = (x as f32 - W as f32 * 0.5) * 0.5;
                    let y = room.floor_y - 12.0 + y as f32 * 0.5;
                    let p = if side == 0 {
                        [c[0] + m, y, c[2]]
                    } else {
                        [c[0], y, c[2] + m]
                    };
                    let v = g.caves.wall_value(p);
                    let sky = g.zone.heights.sample_world(p[0], p[2]) < y;
                    *px = if sky {
                        [200, 220, 245]
                    } else if v > 0.0 {
                        [170, 150, 130]
                    } else if y < pool.level
                        && (p[0] - at[0]).hypot(p[2] - at[2]) < room.radius_m * 1.3
                    {
                        [50, 110, 200]
                    } else if g.caves.wall_value([p[0], y - 0.6, p[2]]) > 0.0 {
                        [80, 190, 90]
                    } else {
                        [30, 28, 34]
                    };
                });
                rows.push(row);
            }
        }
    }
    let mut f = std::fs::File::create(&args[0]).expect("the file");
    writeln!(f, "P6\n{} {}\n255", 2 * W, H * rows.len()).expect("written");
    for r in rows {
        f.write_all(&r.concat()).expect("written");
    }
}

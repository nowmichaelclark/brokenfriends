//! Places to look from in each cave system of a world, for `--bf-look-at`.
//!
//! `cargo run --release -p bf-worldgen --example cave_eyes -- SEED [KIND|NUMBER] [VIEWS]`
//!
//! One line for each system: its number, its kind and the views, as
//! `seed,x,z,yaw,pitch,height` with a `;` between. The first view is from
//! outside its first mouth, the others are in the cave at the height of the
//! eye of the follow camera, toward the longest free line.

use bf_worldgen::caves::NodeKind;
use bf_worldgen::recipe::{Base, ZoneRecipe};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seed: u32 = args[0].parse().expect("a seed");
    let views: usize = args.get(2).map_or(3, |a| a.parse().expect("a number"));
    let zone = bf_worldgen::fingerprint::game_zone_of(&ZoneRecipe::seeded(
        seed,
        0,
        0,
        &Base::default(),
    ));
    let (caves, h) = (&zone.caves, &zone.zone.heights);
    let look = |eye: [f32; 3], d: [f32; 3]| {
        let flat = d[0].hypot(d[2]);
        format!(
            "{seed},{:.1},{:.1},{:.0},{:.0},{:.1},1",
            eye[0],
            eye[2],
            (-d[0]).atan2(-d[2]).to_degrees(),
            d[1].atan2(flat).to_degrees(),
            eye[1]
        )
    };
    for (i, s) in caves.systems.iter().enumerate() {
        if args.get(1).is_some_and(|a| *a != s.kind.name() && *a != i.to_string() && a != "all") {
            continue;
        }
        let m = &s.mouths[0];
        let mut out = Vec::new();
        let f = m.facing;
        let eye = [m.pos[0] - f[0] * 13.0, 0.0, m.pos[2] - f[1] * 13.0];
        let y = (h.sample_world(eye[0], eye[2]) + 1.3).max(m.pos[1] - 3.0);
        out.push(look([eye[0], y, eye[2]], [f[0], (m.pos[1] - y) / 13.0, f[1]]));
        // All floors of the cave, with their longest free line.
        let mut spots: Vec<(f32, [f32; 3], [f32; 3])> = Vec::new();
        let points = s
            .edges
            .iter()
            .flat_map(|e| e.path.iter().step_by(2).copied())
            .chain(s.nodes.iter().filter(|n| n.kind == NodeKind::Chamber).map(|n| n.pos));
        for p in points {
            let Some(floor) = caves.floor_below(h, p, 60.0) else { continue };
            let eye = [p[0], floor + 1.1, p[2]];
            if eye[1] > h.sample_world(p[0], p[2]) - 2.0 {
                continue;
            }
            for k in 0..16 {
                let a = k as f32 * 0.3927;
                for up in [0.0f32, 0.18] {
                    let l = (1.0 + up * up).sqrt();
                    let d = [a.cos() / l, up / l, a.sin() / l];
                    let free = caves.ray_hit(h, eye, d, 60.0).unwrap_or(60.0);
                    // Not along a wall.
                    let side = [-d[2], 0.0, d[0]];
                    let wide = caves
                        .ray_hit(h, eye, side, 4.0)
                        .unwrap_or(4.0)
                        .min(caves.ray_hit(h, eye, side.map(|v| -v), 4.0).unwrap_or(4.0));
                    spots.push((free.min(45.0) + 6.0 * wide, eye, d));
                }
            }
        }
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut kept: Vec<[f32; 3]> = Vec::new();
        for gap in [40.0f32, 14.0, 3.0] {
            for (_, eye, d) in &spots {
                let far = |q: &[f32; 3]| {
                    (q[0] - eye[0]).hypot(q[2] - eye[2]).hypot(q[1] - eye[1]) > gap
                };
                if kept.len() < views && kept.iter().all(far) {
                    kept.push(*eye);
                    out.push(look(*eye, *d));
                }
            }
        }
        println!("{i} {} {}", s.kind.name(), out.join(";"));
    }
}

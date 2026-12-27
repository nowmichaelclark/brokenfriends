//! Places to look from in each cave system of a world, for `--bf-look-at`,
//! and quick pictures of them with no game: a ray for each pixel, with a lamp
//! at the eye.
//!
//! `cargo run --release -p bf-worldgen --example cave_eyes -- SEED [KIND|NUMBER|all] [VIEWS] [OUT.ppm] [only]`
//!
//! With `only`, the world has the caves of that kind alone, and two of them
//! show.
//! One line for each system: its number, its kind and the views, as
//! `seed,x,z,yaw,pitch,height` with a `;` between. The first view is from
//! outside its first mouth, the others are in the cave at the height of the
//! eye of the follow camera, toward the longest free line.

use bf_worldgen::caves::{CaveKind, Caves, NodeKind};
use bf_worldgen::heightmap::HeightMap;
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;
use std::io::Write;

const W: usize = 320;
const H: usize = 180;

/// One picture: rock with a lamp at the eye, the sky pale blue.
fn picture(caves: &Caves, h: &HeightMap, eye: [f32; 3], d: [f32; 3]) -> Vec<[u8; 3]> {
    let l = d[0].hypot(d[2]).max(1e-3);
    let side = [-d[2] / l, 0.0, d[0] / l];
    let top = [
        -d[1] * side[2],
        side[2] * d[0] - side[0] * d[2],
        d[1] * side[0],
    ];
    let k = (0.5f32 * 75.0f32.to_radians()).tan();
    let one = |i: usize| {
        let x = ((i % W) as f32 + 0.5 - W as f32 * 0.5) / (H as f32 * 0.5) * k;
        let y = (H as f32 * 0.5 - (i / W) as f32 - 0.5) / (H as f32 * 0.5) * k;
        let v = [0, 1, 2].map(|c| d[c] + side[c] * x - top[c] * -y);
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let v = v.map(|c| c / n);
        let Some(t) = caves.ray_hit(h, eye, v, 110.0) else {
            return [170, 200, 225];
        };
        let p = [0, 1, 2].map(|c| eye[c] + v[c] * t);
        let f = |q: [f32; 3]| caves.air_value(h, q);
        const E: f32 = 0.35;
        let g = [0, 1, 2].map(|c| {
            let (mut a, mut b) = (p, p);
            a[c] += E;
            b[c] -= E;
            f(a) - f(b)
        });
        let m = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt().max(1e-5);
        let g = g.map(|c| c / m);
        let lamp = -(g[0] * v[0] + g[1] * v[1] + g[2] * v[2]);
        let day = p[1] > h.sample_world(p[0], p[2]) - 1.0;
        let light = (0.25 + 0.6 * lamp.max(0.0) + 0.25 * g[1]) * (0.18 + 0.82 / (1.0 + t / 26.0));
        let c = if day {
            [225.0, 215.0, 170.0]
        } else {
            [230.0, 190.0, 150.0]
        };
        c.map(|c: f32| (c * light).clamp(0.0, 255.0) as u8)
    };
    (0..W * H).into_par_iter().map(one).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seed: u32 = args[0].parse().expect("a seed");
    let views: usize = args.get(2).map_or(3, |a| a.parse().expect("a number"));
    let mut recipe = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
    if args.get(4).is_some_and(|a| a == "only") {
        recipe.caves.only_kind = CaveKind::ALL.into_iter().find(|k| k.name() == args[1]);
    }
    let zone = bf_worldgen::fingerprint::game_zone_of(&recipe);
    let (caves, h) = (&zone.caves, &zone.zone.heights);
    let mut sheet: Vec<Vec<[u8; 3]>> = Vec::new();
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
        if args
            .get(1)
            .is_some_and(|a| *a != s.kind.name() && *a != i.to_string() && a != "all")
        {
            continue;
        }
        // The large one and a middle one are enough of one kind.
        if recipe.caves.only_kind.is_some() && i > 1 {
            break;
        }
        let m = &s.mouths[0];
        let mut out = Vec::new();
        let f = m.facing;
        let eye = [m.pos[0] - f[0] * 13.0, 0.0, m.pos[2] - f[1] * 13.0];
        let y = (h.sample_world(eye[0], eye[2]) + 1.3).max(m.pos[1] - 3.0);
        let first = if f == [0.0, 0.0] {
            // A pit: from its edge, down into it.
            let r = m.radius_m + 4.5;
            let y = h.sample_world(m.pos[0] - r, m.pos[2]).max(m.pos[1]) + 3.5;
            let (d, l) = (m.pos[1] - 2.0 - y, r.hypot(m.pos[1] - 2.0 - y));
            ([m.pos[0] - r, y, m.pos[2]], [r / l, d / l, 0.0])
        } else {
            ([eye[0], y, eye[2]], [f[0], (m.pos[1] - y) / 13.0, f[1]])
        };
        out.push(look(first.0, first.1));
        let mut shots = vec![first];
        // All floors of the cave, with their longest free line.
        let mut spots: Vec<(f32, [f32; 3], [f32; 3])> = Vec::new();
        let points = s
            .edges
            .iter()
            .flat_map(|e| e.path.iter().step_by(2).copied())
            .chain(
                s.nodes
                    .iter()
                    .filter(|n| n.kind == NodeKind::Chamber)
                    .map(|n| n.pos),
            );
        for p in points {
            let Some(floor) = caves.floor_below(h, p, 60.0) else {
                continue;
            };
            let eye = [p[0], floor + 1.1, p[2]];
            // Well in the cave: no view from the lip.
            let low = (0..8)
                .map(|k| k as f32 * 0.785)
                .map(|a| h.sample_world(p[0] + 7.0 * a.cos(), p[2] + 7.0 * a.sin()))
                .fold(h.sample_world(p[0], p[2]), f32::min);
            if eye[1] > low - 5.0 {
                continue;
            }
            for k in 0..16 {
                let a = k as f32 * std::f32::consts::FRAC_PI_8;
                for up in [0.0f32, 0.18] {
                    let l = (1.0 + up * up).sqrt();
                    let d = [a.cos() / l, up / l, a.sin() / l];
                    // The day at the end of a way tells nothing of the cave.
                    let free = caves.ray_hit(h, eye, d, 60.0).unwrap_or(9.0);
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
                let far =
                    |q: &[f32; 3]| (q[0] - eye[0]).hypot(q[2] - eye[2]).hypot(q[1] - eye[1]) > gap;
                if kept.len() < views && kept.iter().all(far) {
                    kept.push(*eye);
                    out.push(look(*eye, *d));
                    shots.push((*eye, *d));
                }
            }
        }
        let g = zone.zone.geology.as_ref().expect("a geology");
        println!(
            "{i} {} {} {:.0}..{:.0} {}",
            s.kind.name(),
            g.rock_at(m.pos[0], m.pos[2]).name(),
            s.lowest_y,
            s.highest_y,
            out.join(";")
        );
        if args.len() > 3 {
            shots.resize(views + 1, ([0.0, -9000.0, 0.0], [1.0, 0.0, 0.0]));
            sheet.extend(shots.iter().map(|(e, d)| picture(caves, h, *e, *d)));
        }
    }
    if let Some(name) = args.get(3) {
        let wide = views + 1;
        let rows = sheet.len() / wide;
        let mut f = std::fs::File::create(name).expect("the file");
        write!(f, "P6\n{} {}\n255\n", wide * W, rows * H).expect("write");
        for r in 0..rows {
            for y in 0..H {
                for c in 0..wide {
                    let p = &sheet[r * wide + c][y * W..(y + 1) * W];
                    f.write_all(&p.concat()).expect("write");
                }
            }
        }
    }
}

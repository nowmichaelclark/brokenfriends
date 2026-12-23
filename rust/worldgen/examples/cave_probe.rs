//! Casts rays through the cave field from an eye (a check of what a
//! picture shows): the distance to the rock, and the rooms at both ends.
//!
//! `cargo run --release -p bf-worldgen --example cave_probe -- SEED x,y,z tx,ty,tz`

use bf_worldgen::fingerprint::game_zone_of;
use bf_worldgen::recipe::{Base, ZoneRecipe};

fn v3(s: &str) -> [f32; 3] {
    let v: Vec<f32> = s.split(',').map(|x| x.parse().expect("a number")).collect();
    [v[0], v[1], v[2]]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let g = game_zone_of(&ZoneRecipe::seeded(
        a[0].parse().expect("a seed"),
        0,
        0,
        &Base::default(),
    ));
    let (eye, to) = (v3(&a[1]), v3(&a[2]));
    let h = &g.zone.heights;
    let f = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let yaw = f[0].atan2(f[2]);
    let pitch = f[1].atan2(f[0].hypot(f[2]));
    println!("recipe: {}", g.recipe.describe());
    println!("eye room {:?}", g.caves.chamber_at(eye));
    for dp in (-2..=6).rev() {
        let mut line = String::new();
        for dy in -5..=5 {
            // One step is 6 degrees; the picture is x to the right.
            let (y, p) = (yaw - dy as f32 * 0.105, pitch + dp as f32 * 0.105);
            let d = [y.sin() * p.cos(), p.sin(), y.cos() * p.cos()];
            let t = g.caves.ray_hit(h, eye, d, 600.0).unwrap_or(999.0);
            line += &format!("{t:6.0}");
        }
        println!("{line}");
    }
    for (si, sys) in g.caves.systems.iter().enumerate() {
        for i in sys.chambers() {
            let n = &sys.nodes[i];
            if (n.pos[0] - eye[0]).hypot(n.pos[2] - eye[2]) < n.radius_m + 60.0
                && (n.pos[1] - eye[1]).abs() < 150.0
            {
                println!(
                    "room {si}/{i} pos {:?} r {:.0} hy {:.0} floor {:.0} lobe {}",
                    n.pos,
                    n.radius_m,
                    n.half_height_m,
                    n.floor_y,
                    sys.lobes.contains(&i)
                );
            }
        }
    }
}

//! The parts near one room of a cave, to find out why no way goes there:
//! `cargo run --release -p bf-worldgen --example cave_node -- SEED KIND X Y Z`
use bf_worldgen::caves::CaveKind;
use bf_worldgen::recipe::{Base, ZoneRecipe};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let seed: u32 = a[0].parse().expect("a seed");
    let p: Vec<f32> = a[2..5].iter().map(|v| v.parse().expect("m")).collect();
    let mut recipe = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
    recipe.caves.only_kind = CaveKind::ALL.into_iter().find(|k| k.name() == a[1]);
    let zone = bf_worldgen::fingerprint::game_zone_of(&recipe);
    let caves = &zone.caves;
    for (i, s) in caves.systems.iter().enumerate() {
        for (n, c) in s.nodes.iter().enumerate() {
            let far = (c.pos[0] - p[0]).hypot(c.pos[2] - p[2]);
            if far < 45.0 && (c.pos[1] - p[1]).abs() < 45.0 {
                println!(
                    "{i} node {n} {:?} at {:.1?} r {:.1} floor {:.1} value {:.2} mouth {:.0}",
                    c.kind,
                    c.pos,
                    c.radius_m,
                    c.floor_y,
                    caves.cave_value(c.pos),
                    c.mouth_path_m
                );
                for e in s.edges.iter().filter(|e| e.a == n || e.b == n) {
                    println!("    {:?} {} to {}", e.kind, e.a, e.b);
                }
            }
        }
    }
    // Two cuts through the place: # rock, . air.
    for dy in (-14..=22).rev() {
        let row = |f: &dyn Fn(i32) -> [f32; 3]| -> String {
            (-26..=26)
                .map(|d| {
                    if caves.cave_value(f(d)) < 0.0 {
                        '.'
                    } else {
                        '#'
                    }
                })
                .collect()
        };
        let y = p[1] + dy as f32;
        let (x, z) = (
            row(&|d| [p[0] + d as f32, y, p[2]]),
            row(&|d| [p[0], y, p[2] + d as f32]),
        );
        println!("{x}  {z}");
    }
}

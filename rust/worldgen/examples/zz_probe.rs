use bf_worldgen::cave_mesh::CaveWorld;
use bf_worldgen::fingerprint::game_zone_of;
use bf_worldgen::recipe::{Base, ZoneRecipe};
fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    for seed in a[0]..=a[1] {
        for wild in [false, true] {
            let b = Base::default();
            let g = if wild { game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &b)) } else { game_zone_of(&ZoneRecipe::plain(seed, &b)) };
            let sys = g.caves.systems.len();
            let w = CaveWorld::new(g.caves, g.zone.heights, Vec::new());
            let mut v = Vec::new();
            for m in w.caves.mouths().filter(|m| m.facing != [0.0, 0.0]) {
                let open = |k: i32| { let s = k as f32 * 0.25; w.edge.at(m.pos[0] + m.facing[0] * s, m.pos[2] + m.facing[1] * s) < 0.0 };
                let Some(k0) = (0..400).flat_map(|k| [k, -k]).find(|&k| open(k)) else { v.push(0.0); continue };
                let up = (k0..k0 + 800).take_while(|&k| open(k)).count();
                let dn = (1..800).take_while(|&k| open(k0 - k)).count();
                v.push((up + dn) as f32 * 0.25 / (2.0 * m.radius_m));
            }
            println!("R {seed} {wild} {sys} {}", v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" "));
        }
    }
}

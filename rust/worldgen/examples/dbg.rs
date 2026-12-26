use bf_worldgen::recipe::{Base, ZoneRecipe};
fn main() {
    let r = ZoneRecipe::seeded(42, 0, 0, &Base::default());
    let z = bf_worldgen::fingerprint::game_zone_of(&r);
    let h = &z.zone.heights;
    println!("before obstacles; ground {}", h.sample_world(177.0, 365.0));
    for m in z.caves.mouths() {
        let d = (m.pos[0] - 177.0).hypot(m.pos[2] - 365.0);
        if d < 60.0 {
            println!(
                "{:?} {:?} d {d} exempt {} r {}",
                m.kind, m.pos, m.exempt_radius_m, m.radius_m
            );
        }
    }
    for s in &z.caves.systems {
        for b in &s.stones {
            let (c, q) = b.shape.ball();
            if (c[0] - 177.0).hypot(c[2] - 365.0) < 8.0 {
                println!("{:?} stone {c:?} {q}", s.kind);
            }
        }
        for b in &s.air {
            let (lo, hi) = b.duct.bounds();
            if lo[0] < 177.0 && hi[0] > 177.0 && lo[2] < 365.0 && hi[2] > 365.0 {
                println!("{:?} air {:?}", s.kind, b);
            }
        }
    }
    for dz in -4..=4 {
        let l: Vec<String> = (-4..=4)
            .map(|dx| {
                let (x, w) = (177.0 + dx as f32, 365.0 + dz as f32);
                let g = h.sample_world(x, w);
                let deep = (0..40).find(|k| z.caves.cave_value([x, g - *k as f32 * 0.25, w]) < 0.0);
                format!(
                    "{:.1}:{}",
                    g,
                    deep.map_or("-".into(), |k| format!("{:.1}", k as f32 * 0.25))
                )
            })
            .collect();
        println!("{}", l.join(" "));
    }
}

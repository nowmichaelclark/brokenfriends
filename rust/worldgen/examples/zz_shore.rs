use bf_worldgen::recipe::{Base, ZoneRecipe};
fn main() {
    let a: Vec<i32> = std::env::args()
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect();
    let r = ZoneRecipe::seeded(a[0] as u32, 0, 0, &Base::default());
    let z = bf_worldgen::highlands::generate(r.zone_seed(), 2048, 1.0, &r.highlands);
    for dz in -8..=8 {
        let l: Vec<String> = (-10..=10)
            .map(|dx| {
                let (x, y) = ((a[1] + dx + 1024) as usize, (a[2] + dz + 1024) as usize);
                format!(
                    "{:6.2}{}",
                    z.heights.data[y * 2048 + x],
                    if z.water
                        .level_at_sample(x, y)
                        .is_some_and(|l| l > z.heights.data[y * 2048 + x])
                    {
                        "~"
                    } else {
                        " "
                    }
                )
            })
            .collect();
        println!("{}", l.join(""));
    }
}

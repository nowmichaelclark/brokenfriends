//! The water at some points of a seeded zone: the ground, the owner and the
//! level of each sample beside the point, the river edges, the drawn triangles
//! over it, and the level that the bear swims in.
//!
//!     cargo run --release -p bf-worldgen --example water_spot -- SEED x,z [x,z]

use bf_worldgen::recipe::{Base, ZoneRecipe};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let seed: u32 = a[0].parse().unwrap();
    let r = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
    let z = bf_worldgen::highlands::generate(r.zone_seed(), 2048, 1.0, &r.highlands);
    let tiles = bf_worldgen::water_mesh::build_meshes(&z.water, &z.heights, &Default::default());
    for p in &a[1..] {
        let v: Vec<f32> = p.split(',').map(|s| s.parse().unwrap()).collect();
        println!(
            "at {p}: {:?}",
            z.water
                .at(&z.heights, v[0], v[1])
                .map(|h| (h.level, h.depth))
        );
        for (i, f) in z.water.falls.iter().enumerate() {
            let (t, b) = (f.top(), f.bottom());
            let (dx, dz) = (b[0] - t[0], b[2] - t[2]);
            let on = ((v[0] - t[0]) * dx + (v[1] - t[2]) * dz) / (dx * dx + dz * dz).max(1.0);
            let on = on.clamp(0.0, 1.0);
            if (t[0] + dx * on - v[0]).hypot(t[2] + dz * on - v[1]) < 25.0 {
                println!("  fall {i} from {t:.1?} to {b:.1?} width {:.1}", f.width_m);
            }
        }
        let half = 1024.0;
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (x, zz) = ((v[0] + half) as usize + dx, (v[1] + half) as usize + dz);
            println!(
                "  corner {} {}: ground {:.3} owner {} level {:?}",
                x as f32 - half,
                zz as f32 - half,
                z.heights.data[zz * 2048 + x],
                z.water.owner[zz * 2048 + x],
                z.water.level_at_sample(x, zz)
            );
        }
        for d in [-1i32, 0, 1] {
            for e in [-1i32, 0, 1, 2] {
                let (x, zz) = (
                    ((v[0] + half) as i32 + e) as usize,
                    ((v[1] + half) as i32 + d) as usize,
                );
                let o = z.water.owner[zz * 2048 + x];
                let k = z
                    .water
                    .river_samples
                    .binary_search(&((zz * 2048 + x) as u32))
                    .ok();
                let g = z
                    .water
                    .river_edge
                    .iter()
                    .find(|g| g.sample as usize == zz * 2048 + x)
                    .map(|g| (g.body + 1, g.level));
                println!(
                    "   {} {}: {o} {:?} fall {:?} edge {g:?}",
                    x as f32 - half,
                    zz as f32 - half,
                    z.water.level_at_sample(x, zz),
                    k.map(|k| z.water.river_sample_fall[k])
                );
            }
        }
        for t in &tiles {
            for (n, tri) in t
                .indices
                .chunks_exact(3)
                .chain(t.deep_indices.chunks_exact(3))
                .enumerate()
            {
                let q = [0, 1, 2].map(|k| t.positions[tri[k] as usize]);
                let s = |i: usize, j: usize| {
                    (q[j][0] - q[i][0]) * (v[1] - q[i][2]) - (q[j][2] - q[i][2]) * (v[0] - q[i][0])
                };
                let (e, f, g) = (s(0, 1), s(1, 2), s(2, 0));
                if (e >= 0.0 && f >= 0.0 && g >= 0.0) || (e <= 0.0 && f <= 0.0 && g <= 0.0) {
                    println!("  tri {n} {q:?}");
                }
            }
        }
    }
}

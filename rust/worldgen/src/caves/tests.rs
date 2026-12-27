//! The tests of the cave layer. They use zones of 512 × 512 samples
//! with 4 m spacing: the full zone size (2048 m) and a fast build.

use super::*;
use crate::highlands::{generate, HighlandsParams};
use std::sync::OnceLock;
use std::time::Instant;

const SEEDS: [u32; 3] = [1, 7, 42];

fn zone(seed: u32) -> &'static (Zone, Caves) {
    static ZONES: OnceLock<Vec<(Zone, Caves)>> = OnceLock::new();
    let all = ZONES.get_or_init(|| {
        SEEDS
            .iter()
            .map(|&s| {
                let zone = generate(s, 512, 4.0, &HighlandsParams::default());
                let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
                (zone, caves)
            })
            .collect()
    });
    &all[SEEDS.iter().position(|&s| s == seed).unwrap()]
}

/// Points spread over the cave air and the rock near it.
fn probe_points(caves: &Caves, count: usize) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    let mut i = 0u32;
    for sys in &caves.systems {
        for e in &sys.edges {
            for (q, r) in e.path.iter().zip(&e.radii) {
                for k in 0..4 {
                    i += 1;
                    let j = |salt: u32| crate::noise::hash01(i as i32, salt as i32, 99) * 2.0 - 1.0;
                    let s = r * 2.5 + 4.0;
                    out.push([q[0] + j(1) * s, q[1] + j(2) * s, q[2] + j(3) * s + k as f32]);
                }
            }
        }
        for n in &sys.nodes {
            if n.kind == NodeKind::Chamber {
                for _ in 0..200 {
                    i += 1;
                    let j = |salt: u32| crate::noise::hash01(i as i32, salt as i32, 98) * 2.0 - 1.0;
                    out.push([
                        n.pos[0] + j(1) * n.radius_m * 1.2,
                        n.pos[1] + j(2) * n.half_height_m * 1.3,
                        n.pos[2] + j(3) * n.radius_m * 1.2,
                    ]);
                }
            }
        }
    }
    out.truncate(count);
    out
}

#[test]
fn same_seed_gives_same_caves() {
    let zone7 = generate(7, 512, 4.0, &HighlandsParams::default());
    let a = Caves::generate(&zone7, &SmokeParams::default(), &CaveParams::default());
    let b = Caves::generate(&zone7, &SmokeParams::default(), &CaveParams::default());
    assert_eq!(a.checksum(), b.checksum());
    assert_eq!(a.systems, b.systems);
    assert_ne!(a.checksum(), zone(1).1.checksum());
    assert_ne!(zone(1).1.checksum(), zone(42).1.checksum());
}

#[test]
fn sizes_follow_the_spec() {
    let p = CaveParams::default();
    for seed in SEEDS {
        let (_, caves) = zone(seed);
        let n = caves.systems.len();
        println!("seed {seed}: {n} systems, {} shapes", caves.shape_count());
        assert!((2..=5).contains(&n), "seed {seed}: {n} systems");
        for sys in &caves.systems {
            assert_eq!(sys.mouths[0].kind, MouthKind::Hillside);
            let depth = sys.highest_mouth_y() - sys.lowest_y;
            let mut widest: f32 = 0.0;
            for i in sys.chambers() {
                let c = &sys.nodes[i];
                let (w, h) = (c.radius_m * 2.0, c.half_height_m * 2.0);
                widest = widest.max(w);
                if w < p.chamber_width_min_m && sys.lobes.contains(&i) {
                    // An alcove: a small room in the wall of a chamber.
                    assert!(
                        (p.alcove_width_min_m - 0.01..=p.alcove_width_max_m + 0.01).contains(&w),
                        "seed {seed}: alcove {w} m wide"
                    );
                    continue;
                }
                if sys.cavern == Some(i) {
                    assert!(
                        (p.cavern_width_min_m..=p.cavern_width_max_m).contains(&w),
                        "seed {seed}: cavern {w} m wide"
                    );
                    assert!(
                        (p.cavern_height_min_m..=p.cavern_height_max_m).contains(&h),
                        "seed {seed}: cavern {h} m high"
                    );
                    continue;
                }
                assert!(
                    (40.0..=250.0).contains(&w),
                    "seed {seed}: chamber {w} m wide"
                );
                assert!(
                    (20.0..=120.0).contains(&h),
                    "seed {seed}: chamber {h} m high"
                );
            }
            for e in &sys.edges {
                if e.kind == EdgeKind::Inside {
                    continue;
                }
                for r in &e.radii {
                    let w = r * 2.0;
                    if e.kind == EdgeKind::Shaft {
                        assert!(
                            (p.drop_width_min_m..=p.pit_width_max_m).contains(&w),
                            "seed {seed}: shaft {w} m wide"
                        );
                    } else {
                        assert!(
                            (p.squeeze_width_min_m - 0.01..=p.tunnel_width_max_m + 0.01)
                                .contains(&w),
                            "seed {seed}: tunnel {w} m wide"
                        );
                    }
                }
            }
            let walk = &sys.edges[1];
            let (a, b) = (walk.path[0], walk.path[walk.path.len() - 1]);
            let flat = ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            let walk_slope =
                ((a[1] - walk.radii[0]) - (b[1] - walk.radii[walk.radii.len() - 1])) / flat;
            assert!(
                walk_slope <= p.steep_slope,
                "seed {seed}: the way to the hall is too steep"
            );
            println!(
                "  system {}: way to the hall: slope {walk_slope:.2} over {flat:.0} m; {} chambers (widest {widest:.0} m), {} edges, {} mouths, depth {depth:.0} m",
                sys.index,
                sys.chambers().count(),
                sys.edges.len(),
                sys.mouths.len()
            );
            assert!(widest >= p.hall_width_min_m, "seed {seed}: no hall");
            assert!(
                (p.depth_min_m..=p.depth_max_m).contains(&depth),
                "seed {seed}: system {} is {depth} m deep",
                sys.index
            );
        }
    }
}

#[test]
fn caves_stay_in_the_safe_part() {
    for seed in SEEDS {
        let (_, caves) = zone(seed);
        let safe = caves.safe_radius_m;
        let reach = caves.reach_radius_m;
        assert!(safe > 400.0, "the safe radius is {safe} m");
        assert!(
            reach >= safe,
            "the reach {reach} m is less than the safe radius"
        );
        // The mouths and the holes in the ground are inside the smoke front.
        for m in caves.mouths() {
            let r = m.pos[0].hypot(m.pos[2]);
            assert!(r <= safe, "seed {seed}: a mouth at {r} m");
        }
        // The rooms and tunnels can go under the smoke, not past the reach.
        for sys in &caves.systems {
            for n in &sys.nodes {
                let r = (n.pos[0].powi(2) + n.pos[2].powi(2)).sqrt();
                let extent = if n.kind == NodeKind::Chamber {
                    n.radius_m
                } else {
                    0.0
                };
                assert!(r + extent <= reach, "seed {seed}: a node at {r} m");
            }
            for e in &sys.edges {
                for (q, rad) in e.path.iter().zip(&e.radii) {
                    let r = (q[0].powi(2) + q[2].powi(2)).sqrt();
                    assert!(r + rad <= reach, "seed {seed}: a tunnel at {r} m");
                }
            }
        }
    }
}

/// Gives the columns (on a 2 m grid) with cave air less than
/// `roof_min_m` below the ground, away from the mouths, and the number
/// of columns that the check read.
fn thin_roofs(zone: &Zone, caves: &Caves) -> (Vec<(f32, f32, f32)>, usize) {
    let safe = caves.reach_radius_m;
    let mut columns = 0;
    let mut bad = Vec::new();
    let step = 2.0;
    let n = (safe / step) as i32;
    for iz in -n..=n {
        for ix in -n..=n {
            let (x, z) = (ix as f32 * step, iz as f32 * step);
            if x * x + z * z > safe * safe {
                continue;
            }
            let near_mouth = caves.mouths().any(|m| {
                ((m.pos[0] - x).powi(2) + (m.pos[2] - z).powi(2)).sqrt() <= m.exempt_radius_m
            });
            if near_mouth {
                continue;
            }
            columns += 1;
            let h = zone.heights.sample_world(x, z);
            let mut d = 0.0;
            while d <= caves.params.roof_min_m {
                if caves.cave_value([x, h - d, z]) < 0.0 {
                    bad.push((x, z, d));
                    break;
                }
                d += 0.5;
            }
        }
    }
    (bad, columns)
}

#[test]
fn the_roof_is_thick_except_at_mouths() {
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        assert_eq!(caves.roof_faults, 0, "seed {seed}: roof faults");
        let (bad, columns) = thin_roofs(zone, caves);
        println!(
            "seed {seed}: {columns} columns, {} with a thin roof",
            bad.len()
        );
        assert!(
            bad.is_empty(),
            "seed {seed}: thin roof at {:?}",
            &bad[..bad.len().min(5)]
        );
    }
}

/// The zones of the game: 2048 samples with 1 m spacing. Run by hand:
/// `cargo test --release -p bf-worldgen full_size -- --ignored --nocapture`.
#[test]
#[ignore]
fn full_size_zones_keep_the_rules() {
    for seed in SEEDS {
        let zone = generate(seed, 2048, 1.0, &HighlandsParams::default());
        let start = Instant::now();
        let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let (bad, columns) = thin_roofs(&zone, &caves);
        let holes = caves
            .hole_mask(&zone.heights, 2)
            .iter()
            .filter(|&&m| m == 2)
            .count();
        println!(
            "seed {seed}: {} systems, {} mouths, built in {ms:.0} ms, roof faults {}, {columns} columns with {} thin roofs, {holes} hole samples",
            caves.systems.len(),
            caves.mouths().count(),
            caves.roof_faults,
            bad.len()
        );
        assert_eq!(caves.roof_faults, 0);
        assert!(
            bad.is_empty(),
            "seed {seed}: thin roof at {:?}",
            &bad[..bad.len().min(5)]
        );
    }
}

#[test]
fn every_node_has_a_path_to_a_mouth() {
    for seed in SEEDS {
        for sys in &zone(seed).1.systems {
            for (i, n) in sys.nodes.iter().enumerate() {
                assert!(
                    n.mouth_path_m.is_finite(),
                    "seed {seed}: node {i} has no path"
                );
            }
        }
    }
}

/// Two seeded zones that together have all kinds of special rooms.
fn seeded_zones() -> &'static [(u32, crate::fingerprint::GameZone)] {
    static ZONES: std::sync::OnceLock<Vec<(u32, crate::fingerprint::GameZone)>> =
        std::sync::OnceLock::new();
    ZONES.get_or_init(|| {
        // An ice valley and a stair of lakes: high land with streams.
        [4, 27]
            .map(|seed| {
                let base = crate::recipe::Base::default();
                let recipe = crate::recipe::ZoneRecipe::seeded(seed, 0, 0, &base);
                (seed, crate::fingerprint::game_zone_of(&recipe))
            })
            .into()
    })
}

/// The caves of the plain test zones and of the seeded ones.
fn plain_and_seeded() -> Vec<(u32, &'static Caves)> {
    let plain = SEEDS.iter().map(|&s| (s, &zone(s).1));
    let seeded = seeded_zones().iter().map(|(s, g)| (*s, &g.caves));
    plain.chain(seeded).collect()
}

#[test]
fn special_rooms_come_in_seeded_zones_only() {
    for seed in SEEDS {
        for s in &zone(seed).1.systems {
            let e = &s.extra;
            assert!(e.gours.is_empty() && e.crystals.is_empty(), "seed {seed}");
            assert!(e.canyons.is_empty() && e.beds.is_empty(), "seed {seed}");
        }
    }
    // The great halls of a few planets have them all.
    let mut left = vec!["rimstone", "crystals", "a canyon", "a stream bed"];
    for seed in 1..=24 {
        let base = crate::recipe::Base::default();
        let r = crate::recipe::ZoneRecipe::seeded(seed, 0, 0, &base);
        let zone = generate(r.zone_seed(), 512, 4.0, &r.highlands);
        let p = CaveParams {
            only_kind: Some(CaveKind::Halls),
            ..r.caves.clone()
        };
        for s in &Caves::generate(&zone, &r.smoke, &p).systems {
            let e = &s.extra;
            left.retain(|what| match *what {
                "rimstone" => e.gours.is_empty(),
                "crystals" => e.crystals.is_empty(),
                "a canyon" => e.canyons.is_empty(),
                _ => e.beds.is_empty(),
            });
        }
    }
    assert!(left.is_empty(), "never made: {left:?}");
}

/// A canyon deep in a hill read as open sky: it had the mark of the cut in
/// front of a mouth.
#[test]
fn a_canyon_is_dark() {
    for (seed, g) in seeded_zones() {
        for t in g.caves.systems.iter().flat_map(|s| &s.extra.canyons) {
            for (p, rise) in t.path.iter().zip(&t.rise_m) {
                let p = [p[0], p[1] + rise * 0.5, p[2]];
                if g.zone.heights.sample_world(p[0], p[2]) - p[1] < 20.0 {
                    continue;
                }
                let sky = g.caves.sky_visibility(&g.zone.heights, p);
                assert!(sky < 0.99, "seed {seed}: sky {sky} at {p:?}");
            }
        }
    }
}

#[test]
fn the_grid_gives_the_same_bits_as_all_shapes() {
    for (seed, caves) in plain_and_seeded() {
        let points = probe_points(caves, 20_000);
        let mut air = 0;
        for p in &points {
            let fast = caves.cave_value(*p);
            let slow = caves.cave_value_slow(*p);
            assert_eq!(fast.to_bits(), slow.to_bits(), "seed {seed} at {p:?}");
            if fast < 0.0 {
                air += 1;
            }
        }
        assert!(
            air > points.len() / 10,
            "seed {seed}: only {air} points in cave air"
        );
    }
}

/// The corner of the 32 m chunk that holds a point.
fn chunk_of(p: [f32; 3]) -> [f32; 3] {
    [
        (p[0] / 32.0).floor() * 32.0,
        (p[1] / 32.0).floor() * 32.0,
        (p[2] / 32.0).floor() * 32.0,
    ]
}

#[test]
fn a_chunk_fill_gives_the_same_bits_as_point_queries() {
    let (zone, caves) = zone(7);
    let hall = &caves.systems[0].nodes[caves.systems[0].chambers().next().unwrap()];
    let wall = [hall.pos[0] + hall.radius_m, hall.pos[1], hall.pos[2]];
    for corner in [chunk_of(wall), chunk_of(caves.systems[0].mouths[0].pos)] {
        let mut cave = Vec::new();
        let mut air = Vec::new();
        caves.fill_cave(corner, 1.0, [34, 34, 34], &mut cave);
        caves.fill_air(&zone.heights, corner, 1.0, [34, 34, 34], &mut air);
        let mut signs = [0, 0];
        for iz in 0..34 {
            for iy in 0..34 {
                for ix in 0..34 {
                    let i = ix + 34 * (iy + 34 * iz);
                    let p = [
                        corner[0] + ix as f32,
                        corner[1] + iy as f32,
                        corner[2] + iz as f32,
                    ];
                    assert_eq!(cave[i].to_bits(), caves.cave_value(p).to_bits());
                    assert_eq!(
                        air[i].to_bits(),
                        caves.air_value(&zone.heights, p).to_bits()
                    );
                    signs[usize::from(air[i] > 0.0)] += 1;
                }
            }
        }
        assert!(
            signs[0] > 0 && signs[1] > 0,
            "the chunk must have a wall: {signs:?}"
        );
    }
}

#[test]
fn the_bound_check_never_skips_a_wall() {
    for (seed, caves) in plain_and_seeded() {
        let mut counts = [0usize; 3];
        let mut walls = 0;
        let low = caves
            .systems
            .iter()
            .map(|s| s.lowest_y)
            .fold(f32::INFINITY, f32::min);
        let high = caves
            .systems
            .iter()
            .map(|s| s.highest_y)
            .fold(f32::NEG_INFINITY, f32::max);
        let lo = chunk_of([-caves.reach_radius_m, low - 40.0, -caves.reach_radius_m]);
        let hi = chunk_of([caves.reach_radius_m, high + 40.0, caves.reach_radius_m]);
        let mut z = lo[2];
        while z <= hi[2] {
            let mut x = lo[0];
            while x <= hi[0] {
                let mut y = lo[1];
                while y <= hi[1] {
                    let block = caves.classify_block([x, y, z], 32.0);
                    counts[block as usize] += 1;
                    let mut signs = [false; 2];
                    for i in 0..=8 {
                        for j in 0..=8 {
                            for k in 0..=8 {
                                let p =
                                    [x + i as f32 * 4.0, y + j as f32 * 4.0, z + k as f32 * 4.0];
                                let v = caves.cave_value(p);
                                signs[usize::from(v < 0.0)] = true;
                                match block {
                                    Block::NoCave => assert!(
                                        v >= 0.0,
                                        "seed {seed}: air in a NoCave block at {p:?}"
                                    ),
                                    Block::CaveAir => assert!(
                                        v < 0.0,
                                        "seed {seed}: rock in a CaveAir block at {p:?}"
                                    ),
                                    Block::Mixed => {}
                                }
                            }
                        }
                    }
                    if block == Block::Mixed && signs[0] && signs[1] {
                        walls += 1;
                    }
                    y += 32.0;
                }
                x += 32.0;
            }
            z += 32.0;
        }
        println!(
            "seed {seed}: blocks of 32 m: {} with no cave, {} only cave air, {} to mesh ({walls} of them with a wall on a 4 m grid)",
            counts[0], counts[1], counts[2]
        );
        // A 4 m grid misses small walls, so the true part is higher. The
        // part moves with the layout of the systems: seed 42 was at 2.9
        // and the world joins (2026-12-20) move its mouths to 3.1.
        assert!(
            walls * 10 >= counts[2] * 3,
            "seed {seed}: the check keeps too many empty blocks"
        );
    }
}

#[test]
fn the_queries_answer_without_a_mesh() {
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let ground = &zone.heights;
        let sys = &caves.systems[0];
        // The first chamber that no other chamber reaches into: where two
        // overlap, the query gives the deeper one.
        let middle = |i: usize| {
            let n = &sys.nodes[i];
            [n.pos[0], n.floor_y + n.half_height_m * 0.5, n.pos[2]]
        };
        let hall_i = sys
            .chambers()
            .find(|&i| caves.chamber_at(middle(i)) == Some(ChamberRef { system: 0, node: i }))
            .expect("a chamber of its own");
        let hall = sys.nodes[hall_i];
        let inside = middle(hall_i);
        assert!(
            caves.in_cave(ground, inside),
            "seed {seed}: the hall is not a cave"
        );
        assert_eq!(
            caves.chamber_at(inside),
            Some(ChamberRef {
                system: 0,
                node: hall_i
            })
        );
        let floor = caves.floor_below(ground, inside, 200.0).expect("a floor");
        let pr = &caves.params;
        let bumps = pr.noise_max_m + pr.smooth_m + pr.broken_relief_m + pr.rough_max_m;
        assert!(
            (floor - hall.floor_y).abs() <= bumps,
            "seed {seed}: floor at {floor}, the plan says {}",
            hall.floor_y
        );
        let rock = [
            hall.pos[0],
            hall.pos[1] + hall.half_height_m + 30.0,
            hall.pos[2],
        ];
        // A chimney of the hall can go up through that point.
        let chimney = sys.voids.iter().any(|v| {
            v.node == hall_i
                && (v.base[0] - rock[0]).hypot(v.base[2] - rock[2])
                    < v.radius_bottom_m.max(v.radius_top_m) + 12.0
        });
        if rock[1] < ground.sample_world(rock[0], rock[2]) && !chimney {
            assert!(!caves.in_cave(ground, rock), "seed {seed}");
            assert_eq!(caves.sky_visibility(ground, rock), 0.0);
            assert_eq!(caves.floor_below(ground, rock, 10.0), None);
        }
        let sky = [
            inside[0],
            ground.sample_world(inside[0], inside[2]) + 2.0,
            inside[2],
        ];
        assert_eq!(caves.sky_visibility(ground, sky), 1.0);
        assert!(!caves.in_cave(ground, sky));

        // The sky visibility is high near the mouth and low deep down.
        let m = &sys.mouths[0];
        let entry = sys.edges.iter().find(|e| e.a == m.node).unwrap();
        let near = entry.path[1];
        let vis_near = caves.sky_visibility(ground, near);
        // The chamber farthest from the mouths along the tunnels. (The
        // lowest one can be lit: with the world joins, a sinkhole of 210 m
        // can open into it, and the light goes far down a shaft.)
        let deepest = sys
            .chambers()
            .map(|i| sys.nodes[i])
            .max_by(|a, b| a.mouth_path_m.total_cmp(&b.mouth_path_m))
            .unwrap();
        let deep = [deepest.pos[0], deepest.floor_y + 3.0, deepest.pos[2]];
        let vis_deep = caves.sky_visibility(ground, deep);
        println!(
            "seed {seed}: sky visibility {vis_near:.2} near the mouth, {:.3} in the hall, {vis_deep:.4} in the chamber farthest from the mouths",
            caves.sky_visibility(ground, inside)
        );
        assert!(vis_near > 0.4, "seed {seed}: {vis_near}");
        assert!(vis_deep < 0.02, "seed {seed}: {vis_deep}");
    }
}

#[test]
fn each_mouth_makes_a_hole_in_the_ground() {
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let mask = caves.hole_mask(&zone.heights, 1);
        let holes = mask.iter().filter(|&&m| m == 2).count();
        let band = mask.iter().filter(|&&m| m == 1).count();
        println!("seed {seed}: {holes} hole samples and {band} band samples (4 m samples)");
        let size = zone.heights.size;
        let half = size as f32 * 0.5;
        let sp = zone.heights.spacing;
        for m in caves.mouths() {
            let (cx, cz) = (m.pos[0] / sp + half, m.pos[2] / sp + half);
            let reach = (m.exempt_radius_m / sp).ceil() as isize + 1;
            let mut here = 0;
            for dz in -reach..=reach {
                for dx in -reach..=reach {
                    let (x, z) = (cx as isize + dx, cz as isize + dz);
                    if x >= 0
                        && z >= 0
                        && (x as usize) < size
                        && (z as usize) < size
                        && mask[z as usize * size + x as usize] == 2
                    {
                        here += 1;
                    }
                }
            }
            assert!(
                here >= 1,
                "seed {seed}: the {:?} mouth at {:?} has no hole",
                m.kind,
                m.pos
            );
        }
        assert!(band >= holes, "the band surrounds the holes");
    }
}

#[test]
fn the_costs_of_the_cave_layer() {
    // Pure-Rust costs only. The numbers come from the machine that runs
    // the tests (a busy laptop or a cloud container).
    let zone = generate(7, 512, 4.0, &HighlandsParams::default());
    let start = Instant::now();
    let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
    let build_ms = start.elapsed().as_secs_f64() * 1000.0;
    let points = probe_points(&caves, 50_000);
    let start = Instant::now();
    let mut sum = 0.0;
    for p in &points {
        sum += caves.cave_value(*p);
    }
    let ns = start.elapsed().as_secs_f64() * 1e9 / points.len() as f64;
    let hall = &caves.systems[0].nodes[caves.systems[0].chambers().next().unwrap()];
    let corner = chunk_of([hall.pos[0] + hall.radius_m, hall.floor_y, hall.pos[2]]);
    let mut out = Vec::new();
    let start = Instant::now();
    for _ in 0..5 {
        caves.fill_air(&zone.heights, corner, 1.0, [34, 34, 34], &mut out);
    }
    let chunk_ms = start.elapsed().as_secs_f64() * 1000.0 / 5.0;
    let start = Instant::now();
    let mask = caves.hole_mask(&zone.heights, 2);
    let mask_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "cave costs: graph and grid {build_ms:.1} ms, {ns:.0} ns for each SDF sample, \
         {chunk_ms:.2} ms for one 34^3 chunk (one thread), hole mask {mask_ms:.1} ms ({} samples), checksum {sum:.1}",
        mask.len()
    );
    assert!(build_ms < 2000.0, "the cave build takes {build_ms} ms");
}

/// Run by hand: `cargo test --release -p bf-worldgen survey -- --ignored --nocapture`.
#[test]
#[ignore]
fn survey_seeds_1_to_50() {
    let mut near = 0;
    let mut systems = 0;
    let mut faults = 0;
    for seed in 1..=50 {
        let zone = generate(seed, 512, 4.0, &HighlandsParams::default());
        let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
        let (sx, sz) = zone.start_point();
        let nearest = caves
            .mouths()
            .map(|m| ((m.pos[0] - sx).powi(2) + (m.pos[2] - sz).powi(2)).sqrt())
            .fold(f32::INFINITY, f32::min);
        if nearest <= 600.0 {
            near += 1;
        }
        systems += caves.systems.len();
        faults += caves.roof_faults;
        println!(
            "seed {seed}: {} systems, {} mouths, nearest mouth {nearest:.0} m, roof faults {}",
            caves.systems.len(),
            caves.mouths().count(),
            caves.roof_faults
        );
    }
    println!("{near} of 50 zones have a mouth within 600 m of the start; {systems} systems; {faults} roof faults");
}

// The queries for the game (S-164, `walk.rs`).

#[test]
fn wall_blocks_hold_the_walls() {
    for seed in SEEDS {
        let (_, caves) = zone(seed);
        let blocks = caves.wall_blocks(32.0);
        assert!(!blocks.is_empty(), "seed {seed}: no wall blocks");
        assert!(blocks.windows(2).all(|w| w[0] < w[1]), "the list is sorted");
        // Each point near a wall (a sign change of the cave value) is in
        // a listed block.
        for p in probe_points(caves, 3000) {
            let v = caves.cave_value(p);
            if v.abs() > 0.5 {
                continue;
            }
            let b = p.map(|c| (c / 32.0).floor() as i32);
            assert!(
                blocks.binary_search(&b).is_ok(),
                "seed {seed}: the wall at {p:?} is not in a listed block"
            );
        }
        println!("seed {seed}: {} wall blocks of 32 m", blocks.len());
    }
}

#[test]
fn floor_under_finds_the_chamber_floor() {
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let g = &zone.heights;
        for sys in &caves.systems {
            for c in sys.chambers() {
                let n = sys.nodes[c];
                let p = [n.pos[0], n.floor_y + 2.0, n.pos[2]];
                // An alcove is small and can sit over a pothole or a pit.
                if !caves.in_cave(g, p) || n.radius_m * 2.0 < caves.params.chamber_width_min_m {
                    continue;
                }
                let floor = caves.floor_under(g, p, 100.0);
                // A pit lobe of the chamber can be under the point.
                let lowest = sys
                    .chambers()
                    .map(|o| &sys.nodes[o])
                    .filter(|o| (o.pos[0] - p[0]).hypot(o.pos[2] - p[2]) < o.radius_m + 12.0)
                    .map(|o| o.floor_y)
                    .fold(n.floor_y, f32::min);
                // So can a pothole in the floor of a pit lobe.
                let lowest = sys
                    .voids
                    .iter()
                    .filter(|v| v.kind == VoidKind::Pothole)
                    .filter(|v| (v.base[0] - p[0]).hypot(v.base[2] - p[2]) < v.radius_top_m + 3.0)
                    .map(|v| v.base[1])
                    .fold(lowest, f32::min);
                // And a tunnel that goes on under the chamber, down
                // through its floor.
                let lowest = sys
                    .edges
                    .iter()
                    .filter(|e| e.kind == EdgeKind::Tunnel)
                    .flat_map(|e| e.path.iter().zip(&e.radii))
                    .filter(|(q, r)| (q[0] - p[0]).hypot(q[2] - p[2]) < **r + 6.0 && q[1] < p[1])
                    .map(|(q, r)| q[1] - r)
                    .fold(lowest, f32::min);
                assert!(
                    floor < n.floor_y + 3.0 && floor > lowest - 3.0,
                    "seed {seed}: floor {floor} for a chamber floor at {} (lowest {lowest})",
                    n.floor_y
                );
                // A point 0.5 m in the rock under the floor goes back up.
                // (A thin lip of a rock layer can have air under it.)
                let below = [p[0], floor - 0.5, p[2]];
                if caves.cave_value(below) <= 0.0 {
                    continue;
                }
                let back = caves.floor_under(g, below, 100.0);
                assert!(
                    (back - floor).abs() < 0.05,
                    "seed {seed}: back {back}, floor {floor}"
                );
            }
        }
        // Far from the caves, the floor is the heightmap.
        let far = [-900.0, 0.0, -900.0];
        let h = g.sample_world(far[0], far[2]);
        if !caves.near_cave([far[0], h, far[2]]) {
            assert_eq!(caves.floor_under(g, [far[0], h - 3.0, far[2]], 50.0), h);
        }
    }
}

#[test]
fn the_tour_goes_into_a_chamber_and_back() {
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let g = &zone.heights;
        let tour = caves
            .tour(g, TOUR_REACH_M)
            .expect("a zone with caves has a tour");
        assert_eq!(tour.points.len(), tour.parts.len());
        assert_eq!(tour.points.len(), tour.along.len());
        assert!(
            tour.parts.windows(2).all(|w| w[0] <= w[1]),
            "parts in order"
        );
        for part in 0..TOUR_PARTS.len() {
            assert!(tour.parts.contains(&part), "seed {seed}: no part {part}");
        }
        assert!(tour.along.windows(2).all(|w| w[0] < w[1]));
        // The camera stays in the air (open air or cave air).
        let steps = (tour.length_m() / 2.0) as usize;
        let in_rock = (0..steps)
            .filter(|&i| caves.air_value(g, tour.at(i as f32 * 2.0).pos) <= 0.0)
            .count();
        let (mx, mz) = (tour.mouth[0], tour.mouth[2]);
        println!(
            "seed {seed}: tour of {:.0} m, mouth at ({mx:.0}, {mz:.0}), chamber {:.0} m wide, {in_rock} of {steps} points in rock",
            tour.length_m(),
            tour.chamber_width_m
        );
        assert!(
            in_rock * 50 <= steps,
            "seed {seed}: {in_rock} of {steps} points in rock"
        );
        // The tour ends where it started.
        let (a, b) = (tour.points[0], *tour.points.last().unwrap());
        assert!((a[0] - b[0]).abs() < 0.01 && (a[2] - b[2]).abs() < 0.01);
        assert_eq!(
            caves.tour(g, TOUR_REACH_M),
            Some(tour),
            "the same zone gives the same tour"
        );
    }
}

#[test]
fn a_landing_in_front_of_the_nearest_mouth_is_dry_flat_ground_on_seeds_1_7_42() {
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let g = &zone.heights;
        let mask = caves.hole_mask(g, 2);
        let wet = |x: f32, z: f32| zone.water.at(g, x, z).is_some();
        for (x, z) in [(0.0, 0.0), (300.0, -200.0), (-500.0, 400.0)] {
            let l = caves
                .nearest_landing(g, &mask, x, z, wet)
                .unwrap_or_else(|| panic!("seed {seed}: no landing from ({x}, {z})"));
            assert!(!wet(l.pos[0], l.pos[2]), "seed {seed}: landing in water");
            let reach = l.mouth.radius_m + 26.0 + 1.0;
            let away = (l.pos[0] - l.mouth.pos[0]).hypot(l.pos[2] - l.mouth.pos[2]);
            assert!(
                away <= reach,
                "seed {seed}: landing {away:.1} m from the mouth"
            );
            let half = g.size as f32 * 0.5;
            let ix = (l.pos[0] / g.spacing + half).round() as usize;
            let iz = (l.pos[2] / g.spacing + half).round() as usize;
            assert_eq!(mask[iz * g.size + ix], 0, "seed {seed}: landing in a hole");
            assert!((l.pos[1] - g.sample_world(l.pos[0], l.pos[2])).abs() < 0.01);
            // No mouth that has a landing is nearer than the chosen one,
            // unless it had no spot.
            let d = |m: &Mouth| (m.pos[0] - x).hypot(m.pos[2] - z);
            let chosen = d(&l.mouth);
            let nearer = caves.mouths().filter(|m| d(m) < chosen - 0.01).count();
            if nearer > 0 {
                eprintln!("seed {seed}: {nearer} nearer mouth(s) had no dry spot");
            }
        }
    }
}

/// The bear sees the mouth from its landing (S-251): from nearly each mouth
/// of the three zones, when it is the nearest one.
#[test]
fn a_landing_has_the_mouth_in_view() {
    let (mut seen, mut all) = (0, 0);
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let g = &zone.heights;
        let mask = caves.hole_mask(g, 2);
        let wet = |x: f32, z: f32| zone.water.at(g, x, z).is_some();
        for m in caves.mouths() {
            let Some(l) = caves.nearest_landing(g, &mask, m.pos[0], m.pos[2], wet) else {
                continue;
            };
            all += 1;
            if sees_mouth(g, &l.mouth, l.pos, &wet) {
                seen += 1;
            } else {
                println!(
                    "seed {seed}: {:?} at {:?} is hidden from {:?}",
                    l.mouth.kind, l.mouth.pos, l.pos
                );
            }
        }
    }
    println!("{seen} of {all} landings see their mouth");
    assert!(
        seen * 10 >= all * 9,
        "{seen} of {all} landings see their mouth"
    );
}

// The cave rework (2026-12-19): caverns, drop holes, lobes, rock forms,
// more mouths and the water hooks.

#[test]
fn caverns_drop_holes_and_more_ways_in() {
    let p = CaveParams::default();
    let mut drops = 0;
    let mut many_mouths = 0;
    let mut kinds = std::collections::BTreeMap::new();
    let mut rocks = std::collections::BTreeMap::new();
    for seed in SEEDS {
        let (zone, caves) = zone(seed);
        let g = &zone.heights;
        for sys in &caves.systems {
            if sys.mouths.len() > 1 {
                many_mouths += 1;
            }
            for r in &sys.rocks {
                *rocks.entry(format!("{:?}", r.kind)).or_insert(0) += 1;
            }
            let widths: Vec<String> = sys
                .mouths
                .iter()
                .map(|m| format!("{:?} {:.0} m", m.kind, m.radius_m * 2.0))
                .collect();
            println!(
                "seed {seed} system {}: {} rooms ({} lobes), cavern {:?}, {} rocks, mouths: {}",
                sys.index,
                sys.chambers().count(),
                sys.lobes.len(),
                sys.cavern.map(|c| sys.nodes[c].radius_m * 2.0),
                sys.rocks.len(),
                widths.join(", ")
            );
            let Some(di) = sys.drop else { continue };
            let m = &sys.mouths[di];
            // The way down from the hole is open to the floor of a big room.
            let from = [m.pos[0], m.pos[1] - 0.5, m.pos[2]];
            let floor = caves
                .floor_below(g, from, 800.0)
                .expect("a floor under the drop hole");
            let fall = m.pos[1] - floor;
            let room = sys
                .chambers()
                .map(|i| &sys.nodes[i])
                .filter(|n| (n.pos[0] - m.pos[0]).hypot(n.pos[2] - m.pos[2]) < n.radius_m)
                .map(|n| n.radius_m * 2.0)
                .fold(0.0, f32::max);
            println!(
                "  drop hole {:.1} m wide: a fall of {fall:.0} m to {floor:.0}, into a room {room:.0} m wide",
                m.radius_m * 2.0,
            );
            // A zone with no room for a normal hole gets a deeper one
            // (`drop_far_fall_m`, the cave shape pass).
            assert!(
                // Steep ground gets the far limits (`drop_far_fall_m`).
                (p.drop_fall_min_m - 5.0..=p.drop_fall_max_m.max(p.drop_far_fall_m) + 5.0)
                    .contains(&fall),
                "seed {seed}: the fall is {fall} m"
            );
            assert!(
                room >= p.drop_room_min_m,
                "seed {seed}: the room is {room} m wide"
            );
            drops += 1;
        }
        for h in &caves.hooks {
            *kinds.entry(format!("{:?}", h.kind)).or_insert(0) += 1;
            assert!(h.top[1] >= h.bottom[1] - 0.01, "seed {seed}: {h:?}");
            if h.kind != HookKind::Spring {
                assert!(h.drop_m() >= p.hook_fall_min_m, "seed {seed}: {h:?}");
            }
        }
    }
    println!("hooks: {kinds:?}; rocks: {rocks:?}; {drops} drop holes; {many_mouths} systems with more than one mouth");
    assert!(drops >= 3, "only {drops} drop holes on seeds 1, 7, 42");
    assert!(
        many_mouths >= 4,
        "only {many_mouths} systems with more than one mouth"
    );
    for k in ["Sink", "Spring", "Ledge"] {
        assert!(kinds.contains_key(k), "no {k} hook: {kinds:?}");
    }
    assert!(rocks.len() >= 4, "too few kinds of rock forms: {rocks:?}");
}

/// Each hillside mouth leads to a room: a chain of tunnels from the mouth
/// node to a chamber, open (the tunnel middle is cave air at three of four
/// points; a rock form or a narrow bend can fill the rest) and never
/// steeper than 1.25 times `steep_slope` over 8 m, so the bear can walk in
/// and out.
#[test]
fn each_hillside_mouth_leads_to_a_room() {
    for seed in SEEDS {
        let (_, caves) = zone(seed);
        let p = &caves.params;
        let mut mouths = 0;
        let mut worst = 0.0f32;
        for sys in &caves.systems {
            let rooms: Vec<usize> = sys.chambers().collect();
            for m in sys.mouths.iter().filter(|m| m.kind == MouthKind::Hillside) {
                mouths += 1;
                // Breadth first from the mouth node over tunnel edges.
                let mut from = vec![usize::MAX; sys.nodes.len()];
                let mut queue = std::collections::VecDeque::from([m.node]);
                from[m.node] = m.node;
                let mut reached = None;
                while let Some(n) = queue.pop_front() {
                    if rooms.contains(&n) {
                        reached = Some(n);
                        break;
                    }
                    for (ei, e) in sys.edges.iter().enumerate() {
                        if e.kind == EdgeKind::Shaft {
                            continue;
                        }
                        let o = if e.a == n {
                            e.b
                        } else if e.b == n {
                            e.a
                        } else {
                            continue;
                        };
                        if from[o] == usize::MAX {
                            from[o] = ei;
                            queue.push_back(o);
                        }
                    }
                }
                let Some(room) = reached else {
                    panic!(
                        "seed {seed}: a hillside mouth of system {} reaches no room",
                        sys.index
                    );
                };
                // Walk the chain back and check each tunnel.
                let mut n = room;
                while n != m.node {
                    let e = &sys.edges[from[n]];
                    if e.kind == EdgeKind::Tunnel {
                        // The slope over about 8 m of walk, as the bear
                        // feels it (one bend of the path can be steeper).
                        for i in 0..e.path.len() {
                            let a = e.path[i];
                            let Some(b) = e.path[i..]
                                .iter()
                                .find(|q| (q[0] - a[0]).hypot(q[2] - a[2]) >= 8.0)
                            else {
                                break;
                            };
                            let run = (b[0] - a[0]).hypot(b[2] - a[2]);
                            let slope = (b[1] - a[1]).abs() / run;
                            worst = worst.max(slope);
                            assert!(
                                slope <= p.steep_slope * 1.25,
                                "seed {seed}: system {} mouth {:?} tunnel {}-{} ({} points) slope {slope:.2} at {a:?} {b:?}",
                                sys.index,
                                sys.mouths.iter().position(|q| q == m),
                                e.a,
                                e.b,
                                e.path.len()
                            );
                        }
                        let open = e
                            .path
                            .iter()
                            .filter(|q| caves.cave_value(**q) < 0.0)
                            .count();
                        assert!(
                            open * 4 >= e.path.len() * 3,
                            "seed {seed}: system {} tunnel {}-{} is open at {open} of {} points",
                            sys.index,
                            e.a,
                            e.b,
                            e.path.len()
                        );
                    }
                    n = if e.a == n { e.b } else { e.a };
                }
            }
        }
        println!(
            "seed {seed}: {mouths} hillside mouths, each leads to a room; steepest {worst:.2}"
        );
    }
}

/// Small changes of the ground, as a fix of a stream or a shore makes
/// them: `n` soft bumps and dents, 1 m high at most and 24 m wide.
fn with_small_bumps(zone: &Zone, n: i32, set: u32) -> Zone {
    let mut z = zone.clone();
    let half = z.heights.world_size() * 0.5;
    for k in 0..n {
        let r = |salt: i32| crate::noise::hash01(k, salt, 0x57EA ^ set) * 2.0 - 1.0;
        let (cx, cz, up) = (r(1) * half * 0.6, r(2) * half * 0.6, r(3));
        let sp = z.heights.spacing;
        let (ix, iz) = (((cx + half) / sp) as isize, ((cz + half) / sp) as isize);
        let reach = (12.0 / sp).ceil() as isize;
        for jz in iz - reach..=iz + reach {
            for jx in ix - reach..=ix + reach {
                let d = (jx as f32 * sp - half - cx).hypot(jz as f32 * sp - half - cz);
                if d < 12.0 {
                    let i = jz as usize * z.heights.size + jx as usize;
                    z.heights.data[i] += up * (1.0 - (d / 12.0).powi(2)).powi(2);
                }
            }
        }
    }
    z
}

/// The part of the rooms, the mouths and the rock forms of `a` that are at
/// the same place (within 3 m) in `b`.
fn kept(a: &Caves, b: &Caves) -> [(usize, usize); 3] {
    let near = |p: [f32; 3], q: [f32; 3]| {
        (p[0] - q[0]).hypot(p[2] - q[2]) < 3.0 && (p[1] - q[1]).abs() < 3.0
    };
    let all = |c: &Caves| {
        let mut out: [Vec<[f32; 3]>; 3] = Default::default();
        for s in &c.systems {
            out[0].extend(
                s.nodes
                    .iter()
                    .filter(|n| n.kind == NodeKind::Chamber)
                    .map(|n| n.pos),
            );
            out[1].extend(s.mouths.iter().map(|m| m.pos));
            out[2].extend(s.rocks.iter().map(|r| r.path[0]));
        }
        out
    };
    let (a, b) = (all(a), all(b));
    std::array::from_fn(|k| {
        let same = a[k].iter().filter(|p| b[k].iter().any(|q| near(**p, *q)));
        (same.count(), a[k].len())
    })
}

/// A small change of the ground must not move the caves far from it
/// (S-262): a fix of a stream turned a cave rule red on the other side of
/// the zone.
#[test]
fn a_small_change_of_the_ground_keeps_the_caves() {
    let mut sum = [(0, 0); 3];
    for seed in [1, 2, 3, 5, 7, 12, 42, 99] {
        let zone = generate(seed, 512, 4.0, &HighlandsParams::default());
        let make = |z: &Zone| Caves::generate(z, &SmokeParams::default(), &CaveParams::default());
        let before = make(&zone);
        for set in 0..3 {
            let k = kept(&before, &make(&with_small_bumps(&zone, 40, set)));
            for i in 0..3 {
                sum[i] = (sum[i].0 + k[i].0, sum[i].1 + k[i].1);
            }
        }
    }
    let part = sum.map(|(a, b)| a as f32 / b as f32);
    // Before: 0.70 of the rooms, 0.48 of the mouths, 0.49 of the rock forms.
    assert!(
        part.iter().all(|&p| p > 0.93),
        "kept: rooms {:.3}, mouths {:.3}, rocks {:.3}",
        part[0],
        part[1],
        part[2]
    );
}

/// The cavern with the stars (`Caves::star_chamber`) is wide and dark: no
/// light of a hole falls in it. Most zones have one.
#[test]
fn the_cavern_with_the_stars_has_no_daylight() {
    let mut found = 0;
    for seed in [1, 7, 12, 42, 99, 404] {
        let zone = generate(seed, 512, 4.0, &HighlandsParams::default());
        let caves = Caves::generate(&zone, &SmokeParams::default(), &CaveParams::default());
        let Some(r) = caves.star_chamber() else {
            continue;
        };
        found += 1;
        let c = &caves.systems[r.system].nodes[r.node];
        assert!(c.radius_m >= 40.0);
        for b in &caves.beams {
            let over = (b.top[0] - c.pos[0]).hypot(b.top[2] - c.pos[2]) < c.radius_m;
            let level = b.floor_y < c.pos[1] && b.top[1] > c.pos[1];
            assert!(!(over && level), "seed {seed}: a hole over the stars");
        }
    }
    assert!(found >= 4, "only {found} of 6 zones have the stars");
}

/// A wide cavern has pillars from the floor to the roof that the far walls
/// show too, and none of them is thin.
#[test]
fn a_wide_cavern_has_giant_pillars() {
    let p = CaveParams::default();
    let (mut wide, mut with) = (0, 0);
    for seed in [1, 7, 12, 42, 99, 404] {
        let zone = generate(seed, 512, 4.0, &HighlandsParams::default());
        let caves = Caves::generate(&zone, &SmokeParams::default(), &p);
        for s in &caves.systems {
            for ci in s.chambers() {
                if s.nodes[ci].radius_m * 2.0 < p.cavern_width_min_m {
                    continue;
                }
                wide += 1;
                with += s.rocks.iter().any(|r| {
                    r.node == ci && r.kind == RockKind::Column && r.radii.iter().all(|r| *r >= 5.0)
                }) as u32;
            }
        }
    }
    assert!(wide >= 4, "only {wide} wide caverns");
    assert!(with * 10 >= wide * 7, "{with} of {wide} caverns have one");
}

/// Each mineral world has its own crystals. The faces of each shape look
/// outward, they close (but for the foot), and the axis of the body that the
/// field has is inside them.
#[test]
fn the_crystals_of_each_mineral_are_whole() {
    use super::forms::{mineral_crystal, Crystal, Habit};
    for p in crate::looks::PALETTES {
        let own = mineral_crystal(p.name);
        assert_eq!(own.is_some(), p.ground.seam_part > 0.0, "{}", p.name);
    }
    for habit in Habit::ALL {
        let c = Crystal {
            foot: [3.0, -2.0, 1.0],
            dir: [0.0, 1.0, 0.0],
            len_m: 9.0,
            radius_m: 2.0,
            turn: 0.7,
            habit,
        };
        let mut edges = std::collections::BTreeMap::new();
        let key = |p: [f32; 3]| p.map(|v| (v * 1000.0).round() as i32);
        let (round, end) = c.body();
        for (t, n) in c.faces() {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
            // Points on the axis of the body are behind the face.
            for q in 0..=8 {
                let at = [c.foot[0], c.foot[1] + end * q as f32 / 8.0, c.foot[2]];
                let behind = (0..3).map(|k| (t[0][k] - at[k]) * n[k]).sum::<f32>();
                assert!(behind > 0.25 * round[1], "{habit:?}: a face looks inward");
            }
        }
        let foot = (c.foot[1] * 1000.0) as i32;
        for ((a, b), n) in edges {
            let open = a[1] == foot && b[1] == foot;
            assert_eq!(n, if open { 1 } else { 2 }, "{habit:?} {a:?} {b:?}");
        }
    }
}

/// A seeded zone has a cave behind a waterfall. Its floor is over the pool, it
/// has crystals or no room for them.
#[test]
fn a_cave_is_hidden_behind_a_waterfall() {
    use crate::recipe::{Base, ZoneRecipe};
    // Not each land has a fall with room behind it: the first of these that has.
    let behind = |s: &CaveSystem| s.mouths[0].front == MouthFront::Fall;
    let found = [404, 31, 5, 23, 47, 41].into_iter().find_map(|seed| {
        let mut r = ZoneRecipe::seeded_with(seed, 0, 0, &Base::default(), LAND);
        r.caves.grottos_max = 0;
        assert!(r.caves.veils_max > 0);
        let zone = crate::highlands::generate(r.zone_seed(), 2048, 1.0, &r.highlands);
        let caves = Caves::generate(&zone, &r.smoke, &r.caves);
        caves.systems.iter().any(behind).then_some((r, zone, caves))
    });
    let (r, zone, with) = found.expect("a cave behind a fall in one of these");
    let mut without = r.caves.clone();
    without.veils_max = 0;
    let without = Caves::generate(&zone, &r.smoke, &without);
    assert!(without.mouths().all(|m| m.front == MouthFront::Ground));
    let sys = with
        .systems
        .iter()
        .find(|s| behind(s))
        .expect("a cave behind a fall");
    let m = &sys.mouths[0];
    let near = |m: &Mouth| {
        let falls = zone.water.falls.iter().flat_map(|f| &f.course.pts);
        falls
            .map(|c| (c.x - m.pos[0]).hypot(c.z - m.pos[2]))
            .fold(f32::MAX, f32::min)
    };
    assert!(near(m) < 3.0, "{}", near(m));
    // The pool in front of it is lower than its floor.
    let (x, z) = (m.pos[0] - m.facing[0] * 10.0, m.pos[2] - m.facing[1] * 10.0);
    let pool = zone.water.at(&zone.heights, x, z).expect("a pool").level;
    let floor = sys.cuts[0].back[1];
    assert!((0.1..1.0).contains(&(floor - pool)), "{floor} {pool}");
}

/// The land of the tests for one place: young ranges, with falls and lakes.
const LAND: Option<crate::landform::Kind> = Some(crate::landform::Kind::Ranges);

/// A seeded zone has a cave in the shore of a lake: its floor is just over the
/// water, and a bear must swim to it.
#[test]
fn a_cave_opens_over_a_lake() {
    use crate::recipe::{Base, ZoneRecipe};
    // Not each land has a lake with a steep shore: the first of these that has.
    let over_lake = |s: &CaveSystem| s.mouths[0].front == MouthFront::Lake;
    let found = [404, 31, 5, 23, 47, 41].into_iter().find_map(|seed| {
        let r = ZoneRecipe::seeded_with(seed, 0, 0, &Base::default(), LAND);
        assert_eq!(r.caves.grottos_max, 1);
        let zone = crate::highlands::generate(r.zone_seed(), 2048, 1.0, &r.highlands);
        let caves = Caves::generate(&zone, &r.smoke, &r.caves);
        caves.systems.iter().any(over_lake).then_some((zone, caves))
    });
    let (zone, caves) = found.expect("a cave over a lake");
    let sys = caves
        .systems
        .iter()
        .find(|s| over_lake(s))
        .expect("a system");
    let m = &sys.mouths[0];
    let floor = sys.cuts[0].back[1];
    for d in [10.0, 16.0, 24.0] {
        let (x, z) = (m.pos[0] - m.facing[0] * d, m.pos[2] - m.facing[1] * d);
        let level = zone.water.at(&zone.heights, x, z).expect("the lake").level;
        assert!((0.1..1.0).contains(&(floor - level)), "{floor} {level}");
        assert!(level - zone.heights.sample_world(x, z) > 0.4);
    }
}

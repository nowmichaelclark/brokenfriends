//! The tests of the kinds of caves. They use whole seeded zones.

use super::*;
use crate::caves::{EdgeKind, NodeKind};
use crate::recipe::{Base, ZoneRecipe};
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::OnceLock;

fn make(seed: u32, only: Option<CaveKind>) -> (Zone, Caves) {
    let r = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
    let zone = crate::highlands::generate(r.zone_seed(), 1024, 2.0, &r.highlands);
    let params = CaveParams {
        only_kind: only,
        ..r.caves.clone()
    };
    let caves = Caves::generate(&zone, &r.smoke, &params);
    (zone, caves)
}

const SEEDS: [u32; 4] = [2, 3, 6, 11];

fn worlds() -> &'static Vec<(Zone, Caves)> {
    static WORLDS: OnceLock<Vec<(Zone, Caves)>> = OnceLock::new();
    WORLDS.get_or_init(|| SEEDS.iter().map(|s| make(*s, None)).collect())
}

/// A kind and the worlds with this kind alone.
type Found = (CaveKind, Vec<(Zone, Caves)>);

/// Two seeds with places for each kind.
fn each_kind() -> &'static Vec<Found> {
    static KINDS: OnceLock<Vec<Found>> = OnceLock::new();
    KINDS.get_or_init(|| {
        let zones: Vec<_> = [1, 5]
            .iter()
            .map(|s| {
                let r = ZoneRecipe::seeded(*s, 0, 0, &Base::default());
                let zone = crate::highlands::generate(r.zone_seed(), 1024, 2.0, &r.highlands);
                (r, zone)
            })
            .collect();
        CaveKind::ALL
            .into_iter()
            .filter(|k| *k != CaveKind::Halls)
            .map(|k| {
                let all = zones
                    .iter()
                    .map(|(r, zone)| {
                        let p = CaveParams {
                            only_kind: Some(k),
                            ..r.caves.clone()
                        };
                        (zone.clone(), Caves::generate(zone, &r.smoke, &p))
                    })
                    .collect();
                (k, all)
            })
            .collect()
    })
}

#[test]
fn the_same_seed_gives_the_same_caves() {
    let (_, again) = make(SEEDS[0], None);
    assert_eq!(again.checksum(), worlds()[0].1.checksum());
    assert_eq!(again.systems, worlds()[0].1.systems);
}

#[test]
fn a_world_has_many_caves_of_many_kinds() {
    let mut all = BTreeSet::new();
    for ((zone, caves), seed) in worlds().iter().zip(SEEDS) {
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for s in &caves.systems {
            *kinds.entry(s.kind.name()).or_default() += 1;
        }
        println!("seed {seed}: {kinds:?}");
        assert!(caves.systems.len() >= 14, "seed {seed}: few caves");
        assert!(kinds.len() >= 7, "seed {seed}: few kinds");
        let most = kinds.values().max().copied().unwrap_or(0);
        assert!(
            most * 10 <= caves.systems.len() * 4,
            "seed {seed}: one kind is too common"
        );
        // A player meets some in the first minutes.
        let (sx, sz) = zone.start_point();
        let near = caves.systems.iter().filter(|s| {
            s.mouths
                .iter()
                .any(|m| dist2([m.pos[0], m.pos[2]], [sx, sz]) < NEAR_M.1)
        });
        assert!(near.count() >= 2, "seed {seed}: no cave near the start");
        all.extend(kinds.into_keys());
    }
    assert!(all.len() >= 14, "{all:?}");
}

/// Walks through the air of a system from its first mouth, in steps of 1 m.
fn air_from_the_mouth(zone: &Zone, caves: &Caves, s: &CaveSystem) -> HashSet<[i32; 3]> {
    let air = |c: [i32; 3]| {
        let p = c.map(|v| v as f32);
        let g = zone.heights.sample_world(p[0], p[2]);
        p[1] < g + 2.0 && (p[1] > g || caves.cave_value(p) < -0.1)
    };
    let m = &s.mouths[0];
    // The way in goes from the open end to the place with a full roof.
    let way = s
        .edges
        .iter()
        .find(|e| e.a == m.node || e.b == m.node)
        .expect("a way in");
    let inner = if way.a == m.node {
        way.path[way.path.len() - 1]
    } else {
        way.path[0]
    };
    let mut seen = HashSet::new();
    let mut open = VecDeque::new();
    let c = inner.map(|v| v.round() as i32);
    for d in [
        [0, 0, 0],
        [1, 0, 0],
        [0, 0, 1],
        [-1, 0, 0],
        [0, 0, -1],
        [0, 1, 0],
    ] {
        let q = [0, 1, 2].map(|i| c[i] + d[i]);
        if air(q) && seen.insert(q) {
            open.push_back(q);
        }
    }
    while let Some(q) = open.pop_front() {
        for d in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let n = [0, 1, 2].map(|i| q[i] + d[i]);
            // Over the ground only near the mouth: the walk stays in the cave.
            let g = zone.heights.sample_world(n[0] as f32, n[2] as f32);
            let near = dist2([n[0] as f32, n[2] as f32], [m.pos[0], m.pos[2]]) < 14.0;
            if (n[1] as f32 > g && !near) || !air(n) || !seen.insert(n) {
                continue;
            }
            open.push_back(n);
        }
        assert!(seen.len() < 4_000_000, "the walk left the cave");
    }
    seen
}

/// Prints two cuts through a place: # rock, . air.
fn cut(caves: &Caves, p: [f32; 3]) {
    for dy in (-16..=24).rev() {
        let row = |x: f32, z: f32| -> String {
            (-26..=26)
                .map(|d| d as f32)
                .map(|d| [p[0] + d * x, p[1] + dy as f32, p[2] + d * z])
                .map(|q| if caves.cave_value(q) < 0.0 { '.' } else { '#' })
                .collect()
        };
        println!("{}  {}", row(1.0, 0.0), row(0.0, 1.0));
    }
}

#[test]
fn a_bear_reaches_each_room_of_each_kind_from_the_first_mouth() {
    for (kind, zones) in each_kind() {
        for (zone, caves) in zones {
            for s in caves.systems.iter().filter(|s| s.kind == *kind).take(2) {
                let seen = air_from_the_mouth(zone, caves, s);
                for (i, n) in s.nodes.iter().enumerate() {
                    if s.mouths.iter().any(|m| m.node == i) {
                        continue;
                    }
                    let c = n.pos.map(|v| v.round() as i32);
                    let near = (-2..=2).any(|x| {
                        (-3..=3).any(|y| {
                            (-2..=2).any(|z| seen.contains(&[c[0] + x, c[1] + y, c[2] + z]))
                        })
                    });
                    if !near {
                        cut(caves, n.pos);
                        for e in s.edges.iter().filter(|e| e.a == i || e.b == i) {
                            let o = &s.nodes[e.a + e.b - i];
                            println!("{:?} to {:?} at {:?}", e.kind, o.kind, o.pos);
                        }
                    }
                    assert!(
                        near,
                        "{} {}: no way to node {i} ({:?}, {:.1} m) at {:?} ({} cells)",
                        kind.name(),
                        caves.seed,
                        n.kind,
                        n.radius_m,
                        n.pos,
                        seen.len()
                    );
                }
            }
        }
    }
}

#[test]
fn the_ground_has_no_hole_away_from_a_mouth() {
    for (zone, caves) in worlds() {
        let bad = caves
            .open_columns(&zone.heights, 2.0, CRUST_M - 0.5)
            .into_iter()
            .filter(|(i, j, _)| {
                let p = [*i as f32 * 2.0, *j as f32 * 2.0];
                caves
                    .mouths()
                    .all(|m| dist2([m.pos[0], m.pos[2]], p) > m.exempt_radius_m)
            })
            .count();
        assert_eq!(bad, 0, "seed {}", caves.seed);
    }
}

/// The numbers that tell the kinds apart: the mean half size of the ways to
/// the side and up, the height of the system against its width, the loops for
/// each way, and the part of its floor that is in rooms.
fn numbers(caves: &Caves, kind: CaveKind) -> Option<[f32; 5]> {
    // Not the ways that the land asked for.
    let s = caves.systems.iter().rev().find(|s| s.kind == kind)?;
    let ways: Vec<_> = s
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Tunnel)
        .collect();
    let free = |p: [f32; 3], v: [f32; 3]| {
        (0..60)
            .map(|k| k as f32 * 0.5)
            .find(|t| caves.cave_value([0, 1, 2].map(|i| p[i] + v[i] * t)) >= 0.0)
            .unwrap_or(30.0)
    };
    let (mut wide, mut high, mut n) = (0.0, 0.0, 0.0f32);
    for e in &ways {
        for w in e.path.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
            let l = d[0].hypot(d[1]).max(1e-3);
            let side = [-d[1] / l, 0.0, d[0] / l];
            let m = [0, 1, 2].map(|k| (w[0][k] + w[1][k]) * 0.5);
            wide += free(m, side) + free(m, side.map(|v| -v));
            high += free(m, [0.0, 1.0, 0.0]) + free(m, [0.0, -1.0, 0.0]);
            n += 1.0;
        }
    }
    let long: f32 = ways.iter().map(|e| e.length_m).sum();
    let rooms: f32 = s
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Chamber)
        .map(|n| 3.1 * n.radius_m * n.radius_m)
        .sum();
    Some([
        wide / n.max(1.0),
        high / n.max(1.0),
        s.highest_y - s.lowest_y,
        long,
        rooms,
    ])
}

#[test]
fn two_kinds_differ_in_their_numbers() {
    let mut list = Vec::new();
    println!("kind        wide   high   deep   ways m   rooms m2");
    for (kind, zones) in each_kind() {
        let found: Vec<[f32; 5]> = zones.iter().filter_map(|z| numbers(&z.1, *kind)).collect();
        assert!(!found.is_empty(), "{} never comes", kind.name());
        let n = found.len() as f32;
        let mean = [0, 1, 2, 3, 4].map(|i| found.iter().map(|f| f[i]).sum::<f32>() / n);
        println!(
            "{:10} {:5.1}  {:5.1}  {:5.0}  {:7.0}  {:7.0}",
            kind.name(),
            mean[0],
            mean[1],
            mean[2],
            mean[3],
            mean[4]
        );
        list.push((kind, mean));
    }
    for (i, (a, x)) in list.iter().enumerate() {
        for (b, y) in &list[i + 1..] {
            // One number at least is 1.3 times the other.
            let apart = (0..5)
                .map(|k| ((x[k] + 1.0) / (y[k] + 1.0)).max((y[k] + 1.0) / (x[k] + 1.0)))
                .fold(0.0, f32::max);
            assert!(
                apart > 1.3,
                "{} is like {}: {x:?} {y:?}",
                a.name(),
                b.name()
            );
        }
    }
}

#[test]
fn a_way_that_the_land_asks_for_is_open_at_both_ends() {
    let (mut zone, _) = make(3, Some(CaveKind::Halls));
    let g = zone.geology.clone().expect("a geology");
    // A ridge that a line crosses under at least 12 m of rock.
    let at = |x: f32, z: f32| zone.heights.sample_world(x, z);
    let mut found = None;
    'all: for iz in -40..40 {
        for ix in -40..40 {
            let (x, z) = (ix as f32 * 12.0, iz as f32 * 12.0);
            let y = at(x - 30.0, z).max(at(x + 30.0, z)) + 3.0;
            if at(x, z) > y + 14.0 && y < at(x, z) {
                found = Some((x, y, z));
                break 'all;
            }
        }
    }
    let (x, y, z) = found.expect("a ridge");
    zone.carves.push(Carve {
        kind: crate::geology::CarveKind::Bridge,
        path: vec![[x - 34.0, y, z], [x, y, z], [x + 34.0, y, z]],
        radii: vec![3.0; 3],
        tall_m: None,
    });
    let r = ZoneRecipe::seeded(3, 0, 0, &Base::default());
    let p = CaveParams {
        only_kind: Some(CaveKind::Halls),
        ..r.caves.clone()
    };
    let _ = g;
    let caves = Caves::generate(&zone, &r.smoke, &p);
    let s = caves
        .systems
        .iter()
        .find(|s| s.kind == CaveKind::Arch)
        .expect("the way");
    assert!(s.mouths.len() >= 2);
    for k in -33..=33 {
        let q = [x + k as f32, y, z];
        assert!(caves.air_value(&zone.heights, q) > 0.0, "closed at {q:?}");
    }
}

/// Looks if the rock at a place goes on: more than `most` cells of a metre, or
/// up to rock that does (`solid`). If not, gives its cells.
fn loose_rock(
    caves: &Caves,
    from: [i32; 3],
    most: usize,
    solid: &mut HashSet<[i32; 3]>,
) -> Option<usize> {
    let mut seen = HashSet::from([from]);
    let mut open = VecDeque::from([from]);
    while let Some(c) = open.pop_front() {
        if solid.contains(&c) || seen.len() > most {
            solid.extend(seen);
            return None;
        }
        for axis in 0..3 {
            for step in [-1, 1] {
                let mut n = c;
                n[axis] += step;
                if caves.wall_value(n.map(|v| v as f32)) > 0.0 && seen.insert(n) {
                    open.push_back(n);
                }
            }
        }
    }
    Some(seen.len())
}

/// A block that fell lies on something: none hangs in the air of a hall.
#[test]
fn no_block_hangs_in_the_air() {
    /// More rock than a pile of blocks has.
    const PILE: usize = 9000;
    let (mut blocks, mut loose) = (0, 0);
    for ((_, caves), seed) in worlds().iter().zip(SEEDS) {
        let mut solid = HashSet::new();
        for s in &caves.systems {
            for stone in &s.stones {
                let StoneShape::Block { c, .. } = stone.shape else {
                    continue;
                };
                let at = c.map(|v| v.round() as i32);
                if caves.wall_value(at.map(|v| v as f32)) <= 0.0 {
                    continue;
                }
                blocks += 1;
                if let Some(rock) = loose_rock(caves, at, PILE, &mut solid) {
                    println!(
                        "seed {seed}: {} has a loose block of {rock} m³ at {c:?}",
                        s.kind.name()
                    );
                    loose += 1;
                }
            }
        }
    }
    assert!(blocks > 50, "only {blocks} blocks");
    assert_eq!(loose, 0, "of {blocks} blocks");
}

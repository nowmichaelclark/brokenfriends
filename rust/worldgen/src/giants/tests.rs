use super::solid::Solid;
use super::*;
use crate::rocks::sdf::{cross, dot, length, sub};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// The world of a seed and its giants, made once for all tests.
type World = (crate::fingerprint::GameZone, Giants);

fn worlds() -> &'static Vec<World> {
    static WORLDS: OnceLock<Vec<World>> = OnceLock::new();
    // These have limestone, basalt, granite, ironstone, salt and ice.
    WORLDS.get_or_init(|| [1u32, 2, 4, 6, 8, 9].map(world).into())
}

fn world(seed: u32) -> World {
    let recipe = ZoneRecipe::seeded(seed, 0, 0, &crate::recipe::Base::default());
    let g = crate::fingerprint::game_zone_of(&recipe);
    let rocks = crate::rocks::place(&g.zone, Some(&g.caves), &g.obstacles, &recipe);
    (g, rocks.giants)
}

#[test]
fn each_seeded_world_has_giants_and_the_first_is_near_the_start() {
    let mut kinds = HashSet::new();
    for (g, giants) in worlds() {
        let n = giants.list.len();
        assert!((3..=16).contains(&n), "seed {}: {n}", g.zone.seed);
        let (x, z) = g.zone.start_point();
        let near = giants
            .list
            .iter()
            .map(|g| dist([x, z], [g.origin[0], g.origin[2]]) - g.reach_m)
            .fold(f32::MAX, f32::min);
        assert!(near < 250.0, "seed {}: {near} m", g.zone.seed);
        kinds.extend(giants.list.iter().map(|g| g.kind));
        let triangles: usize = giants.list.iter().map(|g| g.mesh().triangles()).sum();
        assert!(triangles < 45_000, "seed {}: {triangles}", g.zone.seed);
    }
    assert!(kinds.len() >= 6, "{kinds:?}");
}

#[test]
fn the_same_seed_gives_the_same_giants_and_a_plain_world_has_none() {
    // The ground too, to the last bit, and not only the giants on it.
    let (again, first) = (world(4), &worlds()[2]);
    let ground = |w: &World| (w.0.heights_before_obstacles, w.0.zone.heights.checksum());
    assert_eq!(ground(&again), ground(first));
    assert_eq!(again.1, first.1);
    let recipe = ZoneRecipe::plain(1, &crate::recipe::Base::default());
    let g = crate::fingerprint::game_zone_of(&recipe);
    let rocks = crate::rocks::place(&g.zone, Some(&g.caves), &g.obstacles, &recipe);
    assert!(rocks.giants.list.is_empty());
}

/// Each edge of a closed mesh has one triangle on each side.
fn is_closed(s: &Solid) -> bool {
    let mut m = GiantMesh::default();
    s.mesh([1.0; 3], &mut m);
    let key = |p: [f32; 3]| p.map(f32::to_bits);
    let mut edges: HashMap<_, i32> = HashMap::new();
    for t in m.positions.chunks(3) {
        for i in 0..3 {
            let (a, b) = (key(t[i]), key(t[(i + 1) % 3]));
            *edges.entry((a, b)).or_default() += 1;
            *edges.entry((b, a)).or_default() -= 1;
        }
    }
    edges.values().all(|n| *n == 0)
}

#[test]
fn the_solids_are_closed_and_their_faces_look_out() {
    for (g, giants) in worlds() {
        for (i, giant) in giants.list.iter().enumerate() {
            for (k, s) in giant.solids.iter().enumerate() {
                let at = format!("seed {} {i} {} {k}", g.zone.seed, giant.kind.name());
                assert!(is_closed(s), "{at}");
                let mut m = GiantMesh::default();
                s.mesh([1.0; 3], &mut m);
                let c = scale(add(s.lo, s.hi), 0.5);
                // The volume from the middle: more than 0 with all faces out.
                let mut volume = 0.0;
                for (t, n) in m.positions.chunks(3).zip(m.normals.chunks(3)) {
                    // Godot turns the front faces with the clock.
                    let face = cross(sub(t[2], t[0]), sub(t[1], t[0]));
                    if length(face) > 0.05 {
                        assert!(dot(face, n[0]) > 0.0, "{at}: a normal looks in");
                    }
                    volume += dot(face, sub(t[0], c));
                }
                assert!(volume > 0.0, "{at}: {volume}");
            }
        }
    }
}

#[test]
fn the_giants_stand_in_the_ground_and_the_start_is_free() {
    for (g, giants) in worlds() {
        let h = &g.zone.heights;
        let (x, z) = g.zone.start_point();
        let bear = [x, h.sample_world(x, z) + 1.0, z];
        for giant in giants.list.iter().filter(|g| !g.cave) {
            let at = format!("seed {} {}", g.zone.seed, giant.kind.name());
            assert!(giant.distance(bear) > 12.0, "{at}");
            assert!(giant.top_m > 5.0, "{at}: {} m", giant.top_m);
            for s in &giant.solids {
                assert!(s.points().flatten().all(f32::is_finite), "{at}");
                if s.rests == 0 {
                    let in_ground = s.rings[0]
                        .iter()
                        .all(|p| p[1] < h.sample_world(p[0], p[2]) - 0.2);
                    assert!(in_ground, "{at}");
                } else {
                    let held = giant.solids.iter().any(|o| o != s && o.touches(s));
                    assert!(held, "{at}: a solid hangs in the air");
                }
            }
        }
    }
}

#[test]
fn no_giant_stands_in_a_cave_mouth() {
    for (g, giants) in worlds() {
        for m in g.caves.mouths() {
            for giant in &giants.list {
                let p = [m.pos[0], m.pos[1] + 0.5, m.pos[2]];
                assert!(
                    giant.distance(p) > 1.5,
                    "seed {} {}",
                    g.zone.seed,
                    giant.kind.name()
                );
            }
        }
    }
}

#[test]
fn a_hall_has_beams_that_the_rock_holds_at_both_ends() {
    let mut halls = 0;
    for (g, giants) in worlds() {
        for hall in giants.list.iter().filter(|g| g.cave) {
            halls += 1;
            assert!(hall.solids.len() >= 5);
            for s in &hall.solids {
                for k in 0..s.rings.len() {
                    assert!(
                        g.caves.cave_value(s.middle(k)) > 0.5,
                        "an end is in the air"
                    );
                }
            }
        }
    }
    assert!(halls >= 2, "{halls}");
}

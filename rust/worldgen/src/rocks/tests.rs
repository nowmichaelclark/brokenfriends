use super::mesh::{far_mesh, near_mesh, Ground};
use super::*;
use crate::highlands::{generate, HighlandsParams};
use crate::recipe::{Base, ZoneRecipe};
use std::collections::HashSet;

fn seeded(seed: u32) -> ZoneRecipe {
    ZoneRecipe::seeded(seed, 0, 0, &Base::default())
}

fn small_zone(seed: u32) -> Zone {
    generate(seed, 512, 2.0, &HighlandsParams::default())
}

#[test]
fn worlds_get_different_styles() {
    let mut tempers = HashSet::new();
    let mut palettes = HashSet::new();
    let mut kinds_sets = HashSet::new();
    for seed in 1..60 {
        let s = RockStyle::for_recipe(&seeded(seed));
        tempers.insert(s.temper.name());
        palettes.insert(s.palette.name);
        let kinds: Vec<bool> = s.weights.iter().map(|w| *w > 0.0).collect();
        kinds_sets.insert(kinds);
        assert!(s.weights.iter().filter(|w| **w > 0.0).count() >= 2);
    }
    assert_eq!(tempers.len(), 4, "{tempers:?}");
    assert!(palettes.len() >= 6, "{palettes:?}");
    assert!(kinds_sets.len() >= 30, "few mixes: {}", kinds_sets.len());
}

#[test]
fn the_same_seed_gives_the_same_forms() {
    let zone = small_zone(7);
    let a = place(&zone, None, &[], &seeded(7));
    let b = place(&zone, None, &[], &seeded(7));
    assert_eq!(a.forms, b.forms);
}

#[test]
fn every_kind_makes_a_closed_mesh_on_the_ground() {
    // One kind at a time: with all kinds in one zone, the triangle budget
    // drops most of the small ones. A kind with no place in the first zone
    // (a mesa needs wide flat ground) tries the next zones.
    let zones: Vec<Zone> = [12, 3, 7, 5].map(small_zone).into();
    let missing: Vec<&str> = std::thread::scope(|scope| {
        let work: Vec<_> = (0..4)
            .map(|n| {
                let zones = &zones;
                scope.spawn(move || {
                    let mut missing = Vec::new();
                    for kind in Kind::ALL.into_iter().skip(n).step_by(4) {
                        let mut seen = HashSet::new();
                        for zone in zones {
                            let mut style = RockStyle::for_recipe(&seeded(12));
                            style.weights = [0.0; KINDS];
                            style.weights[kind.index()] = 1.0;
                            style.target = 5;
                            style.temper = Temper::Wild;
                            check_meshes(zone, &place_with(zone, None, &[], style), &mut seen);
                            if seen.contains(&kind) {
                                break;
                            }
                        }
                        if !seen.contains(&kind) {
                            missing.push(kind.name());
                        }
                    }
                    missing
                })
            })
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(missing.is_empty(), "no place in any zone: {missing:?}");
}

fn check_meshes(zone: &Zone, rocks: &Rocks, seen: &mut HashSet<Kind>) {
    for f in &rocks.forms {
        let ground = Ground {
            heights: &zone.heights,
            colours: &[],
        };
        let m = near_mesh(f, &rocks.style.look, &rocks.style.palette, &ground);
        let far = far_mesh(f, &rocks.style.look, &rocks.style.palette, &ground, &m);
        assert_eq!(far.open_edges(), 0, "the far {} has holes", f.kind.name());
        assert!(
            m.triangles() > 0,
            "{} {} has no mesh (size {:.1} m, voxel {:.2} m, {} parts, {} loose parts removed, origin {:?})",
            f.kind.name(),
            f.number,
            f.size_m,
            f.voxel_m,
            f.parts.len(),
            m.loose_parts,
            f.origin
        );
        assert_eq!(
            m.box_touches,
            0,
            "{} {} touches its box",
            f.kind.name(),
            f.number
        );
        assert_eq!(
            m.open_edges(),
            0,
            "{} {} has holes",
            f.kind.name(),
            f.number
        );
        for part in m.parts() {
            let low = part
                .iter()
                .map(|&i| {
                    let p = m.positions[i as usize];
                    p[1] - zone.heights.sample_world(p[0], p[2])
                })
                .fold(f32::INFINITY, f32::min);
            assert!(low < 0.0, "{} {} floats", f.kind.name(), f.number);
        }
        seen.insert(f.kind);
    }
}

#[test]
fn no_form_stands_in_water_or_at_the_start() {
    let zone = small_zone(3);
    let rocks = place(&zone, None, &[], &seeded(3));
    let (sx, sz) = zone.start_point();
    for f in &rocks.forms {
        let d = ((f.origin[0] - sx).powi(2) + (f.origin[2] - sz).powi(2)).sqrt();
        assert!(d > f.reach_m + 40.0, "form {} near the start", f.number);
        let wet = zone.water.body_at(f.origin[0], f.origin[2]);
        if f.kind == Kind::Towers {
            // A tower stands in a lake or a pond, never in a river.
            assert!(wet.is_some_and(|b| b.kind != crate::water::WaterKind::River));
        } else {
            assert!(wet.is_none());
        }
    }
    let towers = rocks.forms.iter().filter(|f| f.kind == Kind::Towers);
    assert!(towers.count() > 0, "no towers in the lakes");
}

#[test]
fn no_form_stands_in_a_lava_flow() {
    let mut zone = small_zone(3);
    let first = place(&zone, None, &[], &seeded(3));
    // Lava where the first form stands.
    let (size, spacing) = (zone.heights.size, zone.heights.spacing);
    let at = first.forms[0].origin;
    let far = |i: usize, c: f32| ((i as f32 - size as f32 * 0.5) * spacing - c).abs();
    zone.lava.cover = (0..size * size)
        .map(|i| {
            let near = far(i % size, at[0]).max(far(i / size, at[2])) < 12.0;
            if near {
                255
            } else {
                0
            }
        })
        .collect();
    let rocks = place(&zone, None, &[], &seeded(3));
    assert!(!rocks.forms.is_empty());
    for f in &rocks.forms {
        let lava = zone.lava_at(f.origin[0], f.origin[2]);
        assert!(lava == 0.0, "form {} stands in lava", f.number);
    }
}

#[test]
fn the_rocks_follow_the_wildness_and_the_ground() {
    // A wilder zone never tries fewer forms in a lower temper, and the
    // soft rock is the steep rock of the ground.
    let mut by_temper = [0u32; 4];
    for seed in 1..80 {
        let r = seeded(seed);
        let s = RockStyle::for_recipe(&r);
        let want = if r.dials.wild < TEMPER_CUTS[0] {
            Temper::Plain
        } else if r.dials.wild < TEMPER_CUTS[1] {
            Temper::Mundane
        } else if r.dials.wild < TEMPER_CUTS[2] {
            Temper::Wild
        } else {
            Temper::Extraordinary
        };
        assert_eq!(s.temper, want, "seed {seed}");
        assert_eq!(s.palette.soft, r.looks.ground.rock, "seed {seed}");
        assert_eq!(s.palette.name, r.looks.palette_name());
        by_temper[want as usize] += 1;
    }
    // Each temper is in the first 80 seeds.
    assert!(by_temper.iter().all(|n| *n > 0), "{by_temper:?}");
    // The plain recipe (tests, bot) has all kinds.
    let plain = ZoneRecipe::plain(5, &Base::default());
    let s = RockStyle::for_recipe(&plain);
    assert_eq!(s.temper, Temper::Mundane);
    assert!(
        s.weights[..FIRST_KINDS].iter().all(|w| *w > 0.0)
            && s.weights[FIRST_KINDS..].iter().all(|w| *w == 0.0)
    );
}

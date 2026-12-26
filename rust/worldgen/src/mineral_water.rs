//! The water of a mineral world (`plan/mineral-worlds.md`).
//!
//! The chemistry of the rock is also in its water: brine turns pink where a
//! sea dries, acid of a volcano is turquoise or yellow, water on copper ore is
//! blue. This part gives the lakes, the ponds and the rivers of such a world
//! new looks, and their shores a crust of the mineral.

use crate::cave_water::{CaveLook, CaveTable};
use crate::heightmap::HeightMap;
use crate::looks::Rgb;
use crate::noise::gradient_noise;
use crate::water::{look_values, rand, Look, Water, WaterBody, WaterKind};
use crate::waterfalls::THICK_VISCOSITY;
use std::collections::HashMap;

/// The largest tar pool, in square metres. Larger water, and a river, is thin
/// oil.
const TAR_MOST_M2: f32 = 400.0;

/// How often each look comes in a mineral world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MineralWater {
    /// In lakes and ponds.
    pub(crate) still: [(Look, f32); 3],
    /// In rivers.
    pub(crate) river: [(Look, f32); 3],
}

/// The water of a world, by the name of its ground colours.
pub fn mineral_water(ground_name: &str) -> Option<MineralWater> {
    use Look::*;
    let (still, river) = match ground_name {
        // Small living things make strong brine pink.
        "salt pan" => (
            [(PinkBrine, 0.6), (MilkyAlkaline, 0.2), (ClearSpring, 0.2)],
            [(ClearSpring, 0.5), (MilkyAlkaline, 0.3), (PinkBrine, 0.2)],
        ),
        "teal salt" => (
            [(MilkyAlkaline, 0.4), (PinkBrine, 0.3), (CraterBlue, 0.3)],
            [(ClearSpring, 0.5), (MilkyAlkaline, 0.3), (CraterBlue, 0.2)],
        ),
        // The lakes in craters, and the springs round them.
        "sulphur" => (
            [(CraterBlue, 0.5), (AcidYellow, 0.4), (RustOrange, 0.1)],
            [(AcidYellow, 0.4), (RustOrange, 0.3), (CraterBlue, 0.3)],
        ),
        // Blue vitriol in the lakes; iron makes the rivers below an ore red.
        "copper" => (
            [(CopperBlue, 0.6), (RustOrange, 0.2), (ClearSpring, 0.2)],
            [(RustOrange, 0.4), (CopperBlue, 0.4), (ClearSpring, 0.2)],
        ),
        // Springs out of olivine rock are very alkaline: clear or pale blue.
        "olivine" => (
            [(ClearSpring, 0.5), (CraterBlue, 0.4), (GreenAlgae, 0.1)],
            [(ClearSpring, 0.7), (CraterBlue, 0.2), (SiltyBrown, 0.1)],
        ),
        "graphite" => (
            [(BlackTar, 0.6), (GreyMud, 0.1), (ClearSpring, 0.3)],
            [(BlackTar, 0.6), (GreyMud, 0.05), (ClearSpring, 0.35)],
        ),
        "rainbow strata" => (
            [(RustOrange, 0.4), (SiltyBrown, 0.2), (ClearSpring, 0.4)],
            [(RustOrange, 0.5), (SiltyBrown, 0.3), (ClearSpring, 0.2)],
        ),
        "violet" => (
            [(CraterBlue, 0.4), (ClearSpring, 0.4), (MilkyAlkaline, 0.2)],
            [(ClearSpring, 0.7), (CraterBlue, 0.2), (MilkyAlkaline, 0.1)],
        ),
        _ => return None,
    };
    Some(MineralWater { still, river })
}

/// The water in the caves of a world.
pub fn mineral_cave_water(ground_name: &str) -> Option<CaveTable> {
    //  clear turq milky rust silty mud sulph glowG glowB brine copper oil
    let weights = match ground_name {
        "salt pan" => [0.8, 0.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 2.0, 0.0, 0.0],
        "teal salt" => [0.8, 1.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.2, 0.2, 0.6, 0.0, 0.0],
        "sulphur" => [0.3, 1.5, 0.3, 0.4, 0.0, 0.1, 1.8, 0.2, 0.0, 0.0, 0.0, 0.0],
        "copper" => [0.6, 0.4, 0.0, 0.6, 0.0, 0.0, 0.0, 0.1, 0.2, 0.0, 2.0, 0.0],
        "olivine" => [1.5, 1.2, 0.8, 0.0, 0.0, 0.0, 0.0, 0.4, 0.0, 0.0, 0.0, 0.0],
        "graphite" => [0.7, 0.0, 0.0, 0.0, 0.1, 0.1, 0.0, 0.0, 0.3, 0.0, 0.0, 2.0],
        "rainbow strata" => [1.0, 0.4, 0.0, 1.5, 0.6, 0.0, 0.0, 0.2, 0.2, 0.0, 0.0, 0.0],
        "violet" => [1.0, 1.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.2, 0.0, 0.0],
        _ => return None,
    };
    Some(CaveLook::table(None, &weights))
}

impl MineralWater {
    /// Gives the bodies their new looks. Water that glows stays.
    pub(crate) fn fill(&self, water: &mut Water, seed: u32) {
        let size = water.size as u32;
        for b in water.bodies.iter_mut().filter(|b| !b.look.glows()) {
            let table = if b.kind == WaterKind::River {
                &self.river
            } else {
                &self.still
            };
            let key = b.spill_sample.1 * size + b.spill_sample.0;
            let mut r = rand(key, seed, 31) * table.iter().map(|t| t.1).sum::<f32>();
            let look = table
                .iter()
                .find(|(_, w)| {
                    r -= w;
                    r < 0.0
                })
                .map_or(table[0].0, |t| t.0);
            // Tar holds the bear: 14 m to the shore took all of its strength.
            // So only small water is tar.
            let small = b.kind != WaterKind::River && b.area_m2 < TAR_MOST_M2;
            let look = match look {
                Look::BlackTar if !small => Look::DarkOil,
                look => look,
            };
            let v = look_values(look, key, seed);
            b.look = look;
            b.deep_colour = v.deep_colour;
            b.clarity_m = v.clarity_m;
            b.viscosity = look.viscosity();
            b.density = v.density;
        }
        // The falls were found before: they take the water of their river.
        for f in &mut water.falls {
            let b = &water.bodies[f.body as usize];
            f.colour = b.deep_colour;
            f.glow = b.look.glows();
            f.thick = b.viscosity >= THICK_VISCOSITY;
        }
    }
}

/// The crust reaches this high over the water, in metres.
const CRUST_M: f32 = 2.4;
/// And this far from it, in samples.
const CRUST_REACH: u32 = 18;

/// What dries on the shore of a look, or `None`.
fn crust_of(look: Look) -> Option<Rgb> {
    match look {
        Look::PinkBrine | Look::MilkyAlkaline => Some([0.93, 0.89, 0.85]),
        Look::CraterBlue | Look::AcidYellow => Some([0.90, 0.80, 0.34]),
        Look::CopperBlue => Some([0.40, 0.70, 0.62]),
        Look::RustOrange => Some([0.58, 0.28, 0.13]),
        Look::BlackTar | Look::DarkOil => Some([0.07, 0.06, 0.06]),
        // The metal is paler in a dry crust than in the water.
        Look::Solution(_) | Look::Cloud(_) => Some(look.colour().map(|v| 0.9 - 0.55 * (0.9 - v))),
        _ => None,
    }
}

/// The way from the water to a dry sample beside it.
#[derive(Clone, Copy)]
pub(crate) struct Way {
    pub steps: u32,
    /// The sample of the shore that it comes from.
    pub from: usize,
    /// The highest ground on the way, in metres over the water.
    pub high: f32,
}

/// The dry samples around a body, out to `reach` steps from the water. The
/// ground is from `over_m.0` to `over_m.1` metres over the water.
pub(crate) fn shore_steps(
    water: &Water,
    heights: &HeightMap,
    b: &WaterBody,
    over_m: (f32, f32),
    reach: u32,
) -> HashMap<usize, Way> {
    let size = water.size;
    let id = b.number as u16 + 1;
    let mut steps = HashMap::new();
    let mut front: Vec<(usize, Way)> = Vec::new();
    let around = |i: usize| {
        let (x, z) = (i % size, i / size);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < size).then(|| i + 1),
            (z > 0).then(|| i - size),
            (z + 1 < size).then(|| i + size),
        ]
        .into_iter()
        .flatten()
    };
    for z in b.min.1..=b.max.1 {
        for x in b.min.0..=b.max.0 {
            let i = z as usize * size + x as usize;
            if water.owner[i] == id && around(i).any(|k| water.owner[k] == 0) {
                let way = Way {
                    steps: 0,
                    from: i,
                    high: 0.0,
                };
                front.push((i, way));
            }
        }
    }
    for steps_now in 1..=reach {
        let mut next = Vec::new();
        for &(i, way) in &front {
            for k in around(i) {
                let above = heights.data[k] - b.level;
                if water.owner[k] == 0
                    && (over_m.0..over_m.1).contains(&above)
                    && !steps.contains_key(&k)
                {
                    let way = Way {
                        steps: steps_now,
                        high: way.high.max(above),
                        ..way
                    };
                    steps.insert(k, way);
                    next.push((k, way));
                }
            }
        }
        front = next;
    }
    steps
}

/// Paints the crusts on the shores of the lakes and the ponds of a mineral
/// world. A lake that dries leaves a ring at each level that it had, so the
/// crust has rings, and it is thinner the higher it is.
pub(crate) fn paint_crusts(water: &Water, heights: &HeightMap, seed: u32, out: &mut [[u8; 3]]) {
    let size = water.size;
    if water.owner.len() != size * size {
        return;
    }
    for b in water.bodies.iter().filter(|b| b.kind != WaterKind::River) {
        let Some(crust) = crust_of(b.look) else {
            continue;
        };
        let steps = shore_steps(water, heights, b, (-0.3, CRUST_M), CRUST_REACH);
        for (&i, way) in &steps {
            let step = way.steps;
            let (x, z) = ((i % size) as f32, (i / size) as f32);
            let rough = gradient_noise(x / 5.0, z / 5.0, seed ^ 0xC457).value;
            let above = (heights.data[i] - b.level).max(0.0) + 0.25 * rough;
            let ring = 0.5 + 0.5 * crate::detmath::sin_cos(above * 9.0).0;
            let far = 1.0 - step as f32 / (CRUST_REACH + 1) as f32;
            let k = (1.0 - above / CRUST_M).clamp(0.0, 1.0) * far.min(0.33) * 3.0;
            let k = (k * (0.62 + 0.38 * ring) * (0.95 + 0.4 * rough)).clamp(0.0, 0.92);
            for c in 0..3 {
                let v = out[i][c] as f32;
                out[i][c] = (v + (crust[c] * 255.0 - v) * k).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mineral_world_has_its_water() {
        for p in crate::looks::PALETTES {
            let own = mineral_water(p.name);
            assert_eq!(own.is_some(), p.ground.seam_part > 0.0, "{}", p.name);
            assert_eq!(own.is_some(), mineral_cave_water(p.name).is_some());
        }
    }

    #[test]
    fn a_fall_has_the_colour_of_its_river() {
        for name in ["salt pan", "graphite"] {
            let mut p = crate::highlands::HighlandsParams::default();
            p.water.mineral = mineral_water(name);
            let zone = crate::highlands::generate(8, 2048, 1.0, &p);
            assert!(zone.water.falls.len() > 3);
            for f in &zone.water.falls {
                let b = &zone.water.bodies[f.body as usize];
                assert_eq!(f.colour, b.deep_colour, "fall {} in {name}", f.number);
                assert_eq!(f.thick, b.viscosity >= THICK_VISCOSITY);
            }
        }
    }

    #[test]
    fn the_looks_come_as_often_as_the_table_says() {
        let own = mineral_water("graphite").unwrap();
        let mut one = crate::water_mesh::tests::pond().0.bodies[0].clone();
        one.area_m2 = 90.0;
        let bodies = (0..400)
            .map(|i| crate::water::WaterBody {
                spill_sample: (i % 64, i / 64),
                ..one.clone()
            })
            .collect();
        let mut water = Water {
            size: 64,
            bodies,
            ..Water::default()
        };
        own.fill(&mut water, 7);
        let tar = water.bodies.iter().filter(|b| b.look == Look::BlackTar);
        let n = tar.count();
        assert!((200..280).contains(&n), "{n} of 400 are tar");
        water.bodies.iter_mut().for_each(|b| b.area_m2 = 900.0);
        own.fill(&mut water, 7);
        assert!(water.bodies.iter().all(|b| b.look != Look::BlackTar));
        let oil = water.bodies.iter().filter(|b| b.look == Look::DarkOil);
        assert_eq!(oil.count(), n);
        assert!(water
            .bodies
            .iter()
            .all(|b| b.viscosity == b.look.viscosity()));
    }
}

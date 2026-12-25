//! Groves of glowing fungus in the caves (`plan/mineral-worlds.md`).
//!
//! Some real fungi glow in the dark on dead wood: foxfire. They make the light
//! with luciferin and oxygen, and it is a steady blue-green. Deep in a cave no
//! plant can live from the sun, but fungus can live from what the water brings
//! down. Ours are giants, up to twice as high as the bear and more.
//!
//! The fungus stands on the floor of a dark chamber, close together in the
//! middle and thin at the edge. Its light on the rock is baked, as the light of
//! the glowing water is (`cave_light.rs`), so it costs nothing in play.

use crate::cave_light::Lamp;
use crate::cave_water::CaveWater;
use crate::caves::Caves;
use crate::heightmap::HeightMap;
use crate::noise::{gradient_noise, hash01};
use crate::plants::{Plant, Shape};

/// One fungus: its foot, its turn and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fungus {
    pub at: [f32; 3],
    pub yaw: f32,
    pub size: f32,
    /// 0 or 1: which of the two kinds of the grove.
    pub kind: u8,
}

/// The fungus in one chamber.
#[derive(Clone, Debug, PartialEq)]
pub struct Grove {
    pub at: [f32; 3],
    pub radius_m: f32,
    /// The colour of its light (linear).
    pub light: [f32; 3],
    /// The two kinds, for `plant_mesh`.
    pub kinds: [Plant; 2],
    pub fungi: Vec<Fungus>,
}

/// From one place to the next, in metres.
const STEP_M: f32 = 1.35;
/// The most fungi in one grove.
const MOST: usize = 150;
/// The least and the most radius of a grove, in metres.
const RADIUS_M: (f32, f32) = (6.0, 13.0);
/// A chamber with less than this radius has none.
const CHAMBER_M: f32 = 16.0;
/// It stands in the dark: at most this much of the sky shows.
const SKY: f32 = 0.12;

/// Foxfire is blue-green. The others are our guess for other life.
const LIGHTS: [[f32; 3]; 5] = [
    [0.10, 1.00, 0.42],
    [0.08, 0.72, 1.00],
    [0.45, 0.25, 1.00],
    [1.00, 0.48, 0.10],
    [0.75, 1.00, 0.16],
];

/// The groves of a zone, at most `most` and one in each cave system.
pub fn groves(caves: &Caves, ground: &HeightMap, water: &CaveWater, most: usize) -> Vec<Grove> {
    if most == 0 {
        return Vec::new();
    }
    let seed = caves.seed ^ 0xF0F1_4E00;
    let light = LIGHTS[(hash01(1, 0, seed) * LIGHTS.len() as f32) as usize % LIGHTS.len()];
    const SHAPES: [Shape; 4] = [Shape::Parasols, Shape::Stalks, Shape::Coils, Shape::Coral];
    let first = (hash01(2, 0, seed) * 1.6) as usize;
    let second = (first + 1 + (hash01(3, 0, seed) * 3.0) as usize) % SHAPES.len();
    let kind = |shape: usize, salt: u32| Plant {
        shape: SHAPES[shape],
        root: light.map(|v| 0.01 + 0.08 * v),
        tip: light.map(|v| 0.02 + 0.55 * v),
        seed: seed ^ salt,
    };
    let kinds = [kind(first, 11), kind(second, 12)];
    let mut out: Vec<Grove> = Vec::new();
    for (si, sys) in caves.systems.iter().enumerate() {
        let mut rooms: Vec<usize> = sys
            .chambers()
            .filter(|n| sys.nodes[*n].radius_m >= CHAMBER_M)
            .collect();
        // In the order of a dice, so a small room can have one too.
        let dice = |n: &usize| hash01(*n as i32, si as i32, seed);
        rooms.sort_by(|a, b| dice(a).total_cmp(&dice(b)));
        let found = rooms.iter().take(5).find_map(|n| {
            let node = &sys.nodes[*n];
            (0..8).find_map(|t| {
                let r = |salt: i32| hash01(t * 7 + salt, *n as i32, seed ^ si as u32);
                let turn = r(1) * std::f32::consts::TAU;
                let (s, c) = crate::detmath::sin_cos(turn);
                let out = node.radius_m * 0.6 * r(2);
                let (x, z) = (node.pos[0] + c * out, node.pos[2] + s * out);
                let radius = (node.radius_m * 0.45).clamp(RADIUS_M.0, RADIUS_M.1);
                let y = caves.floor_below(ground, [x, node.pos[1], z], 90.0)?;
                let dark = caves.sky_visibility(ground, [x, y + 1.0, z]) < SKY;
                let grove = Grove {
                    at: [x, y, z],
                    radius_m: radius,
                    light,
                    kinds,
                    fungi: if dark {
                        plant_all(caves, ground, water, [x, y, z], radius, seed)
                    } else {
                        Vec::new()
                    },
                };
                (grove.fungi.len() >= 25).then_some(grove)
            })
        });
        out.extend(found);
        if out.len() >= most {
            break;
        }
    }
    out
}

/// The fungi of one grove.
fn plant_all(
    caves: &Caves,
    ground: &HeightMap,
    water: &CaveWater,
    at: [f32; 3],
    radius: f32,
    seed: u32,
) -> Vec<Fungus> {
    let n = (radius / STEP_M) as i32;
    let mut out = Vec::new();
    for gz in -n..=n {
        for gx in -n..=n {
            let r = |salt: u32| hash01(gx, gz, seed ^ (at[0] as i32 as u32) ^ (salt << 8));
            let x = at[0] + (gx as f32 + 0.8 * (r(1) - 0.5)) * STEP_M;
            let z = at[2] + (gz as f32 + 0.8 * (r(2) - 0.5)) * STEP_M;
            let far = (x - at[0]).hypot(z - at[2]) / radius;
            let clump = 0.5 + 0.9 * gradient_noise(x / 4.0, z / 4.0, seed ^ 5).value;
            if far >= 1.0 || r(3) > (1.15 - far * far) * clump {
                continue;
            }
            let Some(y) = caves.floor_below(ground, [x, at[1] + 4.0, z], 9.0) else {
                continue;
            };
            // Not on a wall, and not in the water.
            let level = |dx: f32, dz: f32| {
                caves
                    .floor_below(ground, [x + dx, y + 1.2, z + dz], 2.4)
                    .is_some_and(|b| (b - y).abs() < 0.45)
            };
            if !level(0.4, 0.0) || !level(-0.2, 0.35) || water.at(x, y, z, 0.3).is_some() {
                continue;
            }
            let kind = u8::from(gradient_noise(x / 5.5, z / 5.5, seed ^ 6).value > 0.1);
            let big = 1.0 - 0.55 * far;
            out.push(Fungus {
                at: [x, y - 0.03, z],
                yaw: r(4) * std::f32::consts::TAU,
                size: (0.22 + 0.75 * r(5) * r(5)) * big + 0.05,
                kind,
            });
        }
    }
    // The largest ones stay if there are too many.
    out.sort_by(|a, b| b.size.total_cmp(&a.size));
    out.truncate(MOST);
    out
}

/// The light of the groves on the rock: one lamp for each 5 m.
pub fn lamps(groves: &[Grove]) -> Vec<Lamp> {
    let mut out = Vec::new();
    for g in groves {
        let mut cells: std::collections::BTreeMap<(i32, i32), ([f32; 3], f32)> = Default::default();
        for f in &g.fungi {
            let c = (
                (f.at[0] / 5.0).floor() as i32,
                (f.at[2] / 5.0).floor() as i32,
            );
            let (sum, area) = cells.entry(c).or_default();
            let a = f.size * f.size;
            for (s, v) in sum.iter_mut().zip(f.at) {
                *s += v * a;
            }
            *area += a;
        }
        for (sum, area) in cells.into_values() {
            let mid = sum.map(|v| v / area);
            out.push(Lamp {
                at: [mid[0], mid[1] + 1.3, mid[2]],
                light: g.light.map(|v| v * area * 0.9),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::game_zone_of;
    use crate::recipe::{Base, ZoneRecipe};

    #[test]
    fn a_grove_stands_on_a_dark_dry_floor() {
        let mut r = ZoneRecipe::seeded(5, 0, 0, &Base::default());
        r.caves.groves_max = 3;
        let g = game_zone_of(&r);
        let water = CaveWater::generate(&g.caves, &g.zone.heights, &Default::default());
        assert!(!water.groves.is_empty());
        for grove in &water.groves {
            assert!((25..=MOST).contains(&grove.fungi.len()));
            for f in &grove.fungi {
                let [x, y, z] = f.at;
                assert!(water.at(x, y + 0.03, z, 0.2).is_none());
                assert!(g.caves.in_cave(&g.zone.heights, [x, y + 0.4, z]));
            }
        }
        assert!(!lamps(&water.groves).is_empty());
        let again = CaveWater::generate(&g.caves, &g.zone.heights, &Default::default());
        assert_eq!(water.groves, again.groves);
    }
}

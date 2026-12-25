//! The plants of a world (`plan/mineral-worlds.md`): each seed grows its own.
//!
//! A plant is a machine to catch light, so its colour follows from its pigment.
//! Chlorophyll takes red and blue and leaves green. Retinal, which some salt
//! lake microbes use, takes green and leaves purple. Under a dim red star a
//! plant has to take all of the light, so it is black. The shape follows from
//! the dry heat: thick leaves that hold water, thin blades that turn away from
//! the sun, and tubes and fans that catch what the smog carries.
//!
//! The scatter puts them where the dead shrubs of a plain world stand, with the
//! same number of triangles.

use crate::detmath::sin_cos;
use crate::noise::hash01;
use crate::props::{add, cross, normalize, scale, sub, MeshData};

type V3 = [f32; 3];

/// The shape of a plant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Stalks with a bulb at the end.
    Stalks,
    /// A flat fan of branches.
    Fan,
    /// Long thin blades.
    Tuft,
    /// Thick leaves in a ring, like an agave.
    Rosette,
    /// Thick limbs with round ends, like coral.
    Coral,
    /// Coils that unroll, like a young fern.
    Coils,
    /// Reeds with dark heads. Only on the shores of lakes.
    Reeds,
    /// Flat round leaves on the water. Only on lakes.
    Pads,
    /// A thin stem with a flat cap.
    Parasols,
    /// Round bodies that hold water.
    Barrels,
}

impl Shape {
    pub const ALL: [Shape; 8] = [
        Shape::Stalks,
        Shape::Fan,
        Shape::Tuft,
        Shape::Rosette,
        Shape::Coral,
        Shape::Coils,
        Shape::Parasols,
        Shape::Barrels,
    ];
}

/// One kind of plant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    pub shape: Shape,
    /// The colour at the root and at the tips.
    pub root: V3,
    pub tip: V3,
    pub seed: u32,
}

/// The pigments: the colour at the root and at the tips.
const PIGMENTS: [(&str, V3, V3); 7] = [
    ("chlorophyll", [0.16, 0.22, 0.09], [0.40, 0.52, 0.20]),
    ("retinal", [0.20, 0.10, 0.24], [0.56, 0.30, 0.58]),
    ("carotene", [0.30, 0.10, 0.05], [0.84, 0.40, 0.16]),
    ("red algae", [0.24, 0.05, 0.08], [0.70, 0.18, 0.24]),
    ("black", [0.04, 0.04, 0.05], [0.17, 0.15, 0.20]),
    ("wax", [0.20, 0.28, 0.29], [0.56, 0.70, 0.67]),
    ("pale", [0.42, 0.36, 0.28], [0.88, 0.82, 0.68]),
];

/// The part of the seeded worlds with living plants, and the part of these
/// where no dead shrub stands.
const ALIVE: f32 = 0.7;
const FULL: f32 = 0.45;

/// The plants of a seeded world, one for each variant of the shrub. `None`: the
/// dead shrub. `ground` is the colour of the flat ground: a plant that has the
/// same colour does not show.
pub fn of_world(draw: &crate::recipe::Draw, ground: V3) -> [Option<Plant>; 2] {
    if draw.unit("plants.alive") >= ALIVE {
        return [None; 2];
    }
    let shows = |tip: V3| (0..3).map(|k| (tip[k] - ground[k]).abs()).sum::<f32>() > 0.42;
    let seen: Vec<usize> = (0..PIGMENTS.len())
        .filter(|i| shows(PIGMENTS[*i].2))
        .collect();
    let pick = |u: f32, n: usize| ((u * n as f32) as usize).min(n.max(1) - 1);
    let (_, root, tip) = PIGMENTS[seen
        .get(pick(draw.unit("plants.pigment"), seen.len()))
        .copied()
        .unwrap_or(0)];
    let first = pick(draw.unit("plants.first"), Shape::ALL.len());
    // The second plant has another shape.
    let second =
        (first + 1 + pick(draw.unit("plants.second"), Shape::ALL.len() - 1)) % Shape::ALL.len();
    let plant = |shape: usize, name: &str| Plant {
        shape: Shape::ALL[shape],
        root,
        tip,
        seed: (draw.unit(name) * 1.0e6) as u32,
    };
    let full = draw.unit("plants.full") < FULL;
    [
        full.then(|| plant(second, "plants.seed2")),
        Some(plant(first, "plants.seed1")),
    ]
}

/// The plants of the lake shores of a world with these plants.
pub fn of_shores(plants: &[Option<Plant>; 2]) -> [Option<Plant>; 2] {
    let shore = |shape: Shape| plants[1].map(|p| Plant { shape, ..p });
    [shore(Shape::Reeds), shore(Shape::Pads)]
}

struct Maker {
    mesh: MeshData,
    root: V3,
    tip: V3,
    seed: u32,
    count: i32,
}

impl Maker {
    fn next(&mut self) -> f32 {
        self.count += 1;
        hash01(self.count, 91, self.seed)
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }

    /// The colour between the root (0) and the tip (1).
    fn colour(&self, t: f32) -> [f32; 4] {
        let t = t.clamp(0.0, 1.0);
        let c = |k: usize| (1.3 * (self.root[k] + (self.tip[k] - self.root[k]) * t)).min(1.0);
        [c(0), c(1), c(2), 1.0]
    }

    /// A tube along some points. `ends` are the colours at its two ends.
    fn tube(&mut self, points: &[V3], radii: &[f32], sides: usize, ends: (f32, f32)) {
        let n = points.len();
        let mut last: Vec<V3> = Vec::new();
        for i in 0..n {
            let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
            let axis = normalize(sub(b, a));
            let helper = if axis[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let u = normalize(cross(axis, helper));
            let v = cross(axis, u);
            let ring: Vec<V3> = (0..sides)
                .map(|k| {
                    let (s, c) = sin_cos(k as f32 / sides as f32 * std::f32::consts::TAU);
                    add(
                        points[i],
                        add(scale(u, c * radii[i]), scale(v, s * radii[i])),
                    )
                })
                .collect();
            if i > 0 {
                let t = (i as f32 - 0.5) / (n - 1) as f32;
                let colour = self.colour(ends.0 + (ends.1 - ends.0) * t);
                for k in 0..sides {
                    let k1 = (k + 1) % sides;
                    self.mesh.push_triangle(last[k], last[k1], ring[k1], colour);
                    if radii[i] > 1e-4 {
                        self.mesh.push_triangle(last[k], ring[k1], ring[k], colour);
                    }
                }
            }
            last = ring;
        }
    }

    /// A round body: rings of 7 corners from the bottom to the top.
    fn bulb(&mut self, at: V3, wide: f32, high: f32, colours: (f32, f32)) {
        const RINGS: [(f32, f32); 5] = [
            (0.0, 0.45),
            (0.25, 0.92),
            (0.55, 1.0),
            (0.85, 0.62),
            (1.0, 0.0),
        ];
        let points: Vec<V3> = RINGS
            .iter()
            .map(|r| add(at, [0.0, r.0 * high, 0.0]))
            .collect();
        let radii: Vec<f32> = RINGS.iter().map(|r| r.1 * wide).collect();
        self.tube(&points, &radii, 7, colours);
    }

    /// A blade or a leaf along some points: two faces, `half` wide.
    fn leaf(&mut self, points: &[V3], half: &[f32], side: V3, ends: (f32, f32)) {
        let n = points.len();
        for i in 1..n {
            let t = (i as f32 - 0.5) / (n - 1) as f32;
            let colour = self.colour(ends.0 + (ends.1 - ends.0) * t);
            let edge = |j: usize, s: f32| add(points[j], scale(side, s * half[j]));
            let (a, b) = (edge(i - 1, -1.0), edge(i - 1, 1.0));
            let (c, d) = (edge(i, 1.0), edge(i, -1.0));
            self.mesh.push_triangle(a, b, c, colour);
            self.mesh.push_triangle(a, c, b, colour);
            if half[i] > 1e-4 {
                self.mesh.push_triangle(a, c, d, colour);
                self.mesh.push_triangle(a, d, c, colour);
            }
        }
    }
}

/// A way out from the middle, at a part of a turn.
fn around(turn: f32) -> V3 {
    let (s, c) = sin_cos(turn * std::f32::consts::TAU);
    [c, 0.0, s]
}

/// A living plant is this much larger than a dead shrub.
const LARGER: f32 = 1.4;

/// Makes the mesh of a plant. It stands on Y = 0, and it is one to three times as
/// high as a shrub.
pub fn plant_mesh(plant: &Plant) -> MeshData {
    let mut m = Maker {
        mesh: MeshData::default(),
        root: plant.root,
        tip: plant.tip,
        seed: plant.seed,
        count: 0,
    };
    let start = m.next();
    match plant.shape {
        Shape::Stalks => {
            let (bulb, lean) = (m.range(0.05, 0.12), m.range(0.12, 0.4));
            for i in 0..4 {
                let out = around(start + i as f32 * 0.27);
                let high = m.range(0.7, 1.7);
                let points: Vec<V3> = (0..4)
                    .map(|k| {
                        let t = k as f32 / 3.0;
                        add(scale(out, 0.05 + lean * high * t * t), [0.0, high * t, 0.0])
                    })
                    .collect();
                m.tube(&points, &[0.035, 0.028, 0.022, 0.02], 3, (0.0, 0.7));
                m.bulb(points[3], bulb, bulb * 1.9, (0.8, 1.0));
            }
        }
        Shape::Fan => {
            // Each branch makes two, in one plane.
            let side = around(start);
            let mut open = vec![([0.0f32; 3], 0.0f32, 0.42f32, 0.035f32)];
            for level in 0..5 {
                let mut next = Vec::new();
                for (at, angle, long, r) in open {
                    let (s, c) = sin_cos(angle);
                    let to = add(at, add(scale(side, s * long), [0.0, c * long, 0.0]));
                    let t = level as f32 / 5.0;
                    m.tube(&[at, to], &[r, r * 0.75], 3, (t, t + 0.2));
                    let spread = m.range(0.22, 0.42);
                    for way in [-1.0, 1.0] {
                        let l = long * m.range(0.62, 0.8);
                        next.push((to, angle + way * spread, l, r * 0.75));
                    }
                }
                open = next;
            }
        }
        Shape::Tuft => {
            let bend = m.range(0.3, 1.0);
            for i in 0..16 {
                let out = around(start + i as f32 * 0.382);
                let high = m.range(0.5, 1.15);
                let far = bend * m.range(0.25, 0.8);
                let points: Vec<V3> = (0..4)
                    .map(|k| {
                        let t = k as f32 / 3.0;
                        let up = high * (t - 0.35 * far * t * t);
                        add(scale(out, 0.03 + far * high * t * t), [0.0, up, 0.0])
                    })
                    .collect();
                let side = [-out[2], 0.0, out[0]];
                m.leaf(&points, &[0.025, 0.022, 0.014, 0.0], side, (0.0, 1.0));
            }
        }
        Shape::Rosette => {
            let flat = m.range(0.25, 0.85);
            for i in 0..13 {
                let out = around(start + i as f32 * 0.382);
                // The inner leaves stand up.
                let t = i as f32 / 12.0;
                let up = flat + (1.35 - flat) * t;
                let long = 0.72 - 0.25 * t;
                let points: Vec<V3> = [0.0, 0.45, 1.0]
                    .iter()
                    .map(|k| {
                        let curl = 0.12 * k * k;
                        add(
                            scale(out, long * k * (1.0 - 0.45 * up * k)),
                            [0.0, 0.03 + long * k * up * 0.8 + curl, 0.0],
                        )
                    })
                    .collect();
                m.tube(&points, &[0.05, 0.075, 0.0], 3, (0.1, 1.0));
            }
        }
        Shape::Coral => {
            let thick = m.range(0.05, 0.085);
            for i in 0..4 {
                let out = around(start + i as f32 * 0.25 + 0.08 * m.next());
                let knee = add(
                    scale(out, m.range(0.15, 0.3)),
                    [0.0, m.range(0.3, 0.5), 0.0],
                );
                m.tube(
                    &[scale(out, 0.04), knee],
                    &[thick * 1.2, thick],
                    5,
                    (0.0, 0.5),
                );
                for way in [-0.12, 0.12] {
                    let out = around(start + i as f32 * 0.25 + way);
                    let to = add(knee, add(scale(out, 0.14), [0.0, m.range(0.25, 0.5), 0.0]));
                    let end = add(to, scale(normalize(sub(to, knee)), thick * 0.6));
                    let radii = [thick * 0.9, thick * 0.85, 0.0];
                    m.tube(&[knee, to, end], &radii, 5, (0.5, 1.0));
                }
            }
        }
        Shape::Coils => {
            for i in 0..4 {
                let out = around(start + i as f32 * 0.25);
                let high = m.range(0.7, 1.3);
                let r0 = m.range(0.16, 0.26);
                let mut points = vec![
                    scale(out, 0.04),
                    add(scale(out, 0.1), [0.0, high * 0.5, 0.0]),
                ];
                let top = add(scale(out, 0.1 + r0), [0.0, high, 0.0]);
                for k in 0..9 {
                    let t = k as f32 / 8.0;
                    let r = r0 * (1.0 - 0.85 * t);
                    let (s, c) = sin_cos(std::f32::consts::PI * (1.0 - 2.8 * t));
                    points.push(add(top, add(scale(out, r * c), [0.0, r * s, 0.0])));
                }
                let n = points.len();
                let radii: Vec<f32> = (0..n)
                    .map(|k| 0.034 * (1.0 - 0.75 * k as f32 / (n - 1) as f32))
                    .collect();
                m.tube(&points, &radii, 3, (0.0, 1.0));
            }
        }
        Shape::Parasols => {
            let flat = m.range(0.06, 0.22);
            for i in 0..3 {
                let out = around(start + i as f32 * 0.35);
                let high = [1.7, 1.1, 0.65][i] * m.range(0.85, 1.15);
                let wide = high * m.range(0.24, 0.36);
                let foot = scale(out, 0.12 * i as f32);
                let top = add(scale(out, 0.3 * i as f32), [0.0, high, 0.0]);
                m.tube(&[foot, top], &[0.03, 0.02], 3, (0.0, 0.5));
                let up = |h: f32| add(top, [0.0, h * wide, 0.0]);
                // The cap from below its edge, over the edge, to the middle.
                let points = [up(-0.02), up(-flat), up(flat * 0.6), up(flat)];
                m.tube(&points, &[0.02, wide, wide * 0.6, 0.0], 9, (0.4, 1.1));
            }
        }
        Shape::Reeds => {
            for i in 0..4 {
                let out = around(start + i as f32 * 0.382);
                let high = m.range(0.5, 0.75);
                let points = [
                    scale(out, 0.03),
                    add(scale(out, 0.07), [0.0, high * 0.6, 0.0]),
                    add(scale(out, 0.2), [0.0, high, 0.0]),
                ];
                let side = [-out[2], 0.0, out[0]];
                m.leaf(&points, &[0.014, 0.017, 0.0], side, (0.2, 1.0));
            }
            for i in 0..2 {
                let out = around(start + 0.2 + i as f32 * 0.45);
                let high = m.range(0.68, 0.92);
                let at = |t: f32| add(scale(out, 0.05 + 0.05 * t), [0.0, high * t, 0.0]);
                m.tube(&[at(0.0), at(0.74)], &[0.009, 0.008], 3, (0.2, 0.8));
                let head = [at(0.74), at(0.93), at(1.0)];
                m.tube(&head, &[0.021, 0.018, 0.0], 3, (0.0, 0.1));
            }
        }
        Shape::Pads => {
            for i in 0..3 {
                let out = around(start + i as f32 * 0.36);
                let wide = [0.27, 0.19, 0.14][i] * m.range(0.85, 1.1);
                let at = scale(out, [0.05, 0.42, 0.4][i]);
                let edge = |k: usize| {
                    // A cut from the edge to the middle, as a water lily has.
                    let turn = start + 0.03 + 0.94 * k as f32 / 8.0;
                    add(add(at, scale(around(turn), wide)), [0.0, 0.006, 0.0])
                };
                for k in 0..8 {
                    let colour = m.colour(0.55 + 0.1 * (k % 2) as f32);
                    m.mesh.push_triangle(at, edge(k + 1), edge(k), colour);
                }
            }
            // One flower.
            let at = scale(around(start), 0.05);
            for i in 0..5 {
                let out = around(start + i as f32 * 0.2);
                let (side, colour) = ([-out[2], 0.0, out[0]], m.colour(1.6));
                let mid = add(at, add(scale(out, 0.045), [0.0, 0.04, 0.0]));
                let to = add(at, add(scale(out, 0.075), [0.0, 0.1, 0.0]));
                let (a, b) = (add(mid, scale(side, 0.022)), sub(mid, scale(side, 0.022)));
                m.mesh.push_triangle(at, a, to, colour);
                m.mesh.push_triangle(at, to, a, colour);
                m.mesh.push_triangle(at, b, to, colour);
                m.mesh.push_triangle(at, to, b, colour);
            }
        }
        Shape::Barrels => {
            let tall = m.range(1.0, 2.4);
            for i in 0..4 {
                let out = around(start + i as f32 * 0.3);
                let wide = [0.24, 0.17, 0.13, 0.1][i] * m.range(0.85, 1.15);
                let at = add(scale(out, 0.27 * i.min(1) as f32), [0.0, -0.03, 0.0]);
                m.bulb(at, wide, wide * tall, (0.1, 1.0));
            }
        }
    }
    for v in m.mesh.positions.iter_mut().flatten() {
        *v *= LARGER;
    }
    m.mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::{Base, ZoneRecipe};

    #[test]
    fn each_plant_is_small_and_has_few_triangles() {
        for shape in Shape::ALL {
            for seed in 0..6 {
                let mesh = plant_mesh(&Plant {
                    shape,
                    root: [0.1; 3],
                    tip: [0.9; 3],
                    seed,
                });
                let n = mesh.triangle_count();
                assert!((60..=270).contains(&n), "{shape:?}: {n} triangles");
                let (lo, hi) = mesh.bounds();
                assert!(lo[1] > -0.17 && lo[1] < 0.07, "{shape:?}: {lo:?}");
                assert!((0.28..3.4).contains(&hi[1]), "{shape:?}: {hi:?}");
                let wide = hi[0].max(hi[2]).max(-lo[0]).max(-lo[2]);
                assert!(wide < 1.8, "{shape:?}: {wide}");
                assert!(mesh.positions.iter().flatten().all(|v| v.is_finite()));
            }
        }
    }

    #[test]
    fn most_seeded_worlds_live_and_a_plain_world_is_dead() {
        let base = Base::default();
        let alive = (1..200)
            .filter(|s| ZoneRecipe::seeded(*s, 0, 0, &base).scatter.plants[1].is_some())
            .count();
        assert!((115..165).contains(&alive), "{alive}");
        let plain = ZoneRecipe::plain(3, &base).scatter;
        assert_eq!((plain.plants, plain.reeds), ([None; 2], [None; 2]));
        for shape in [Shape::Reeds, Shape::Pads] {
            let root = [0.1; 3];
            let tip = [0.9; 3];
            let mesh = plant_mesh(&Plant {
                shape,
                root,
                tip,
                seed: 4,
            });
            let n = mesh.triangle_count();
            assert!((30..=90).contains(&n), "{shape:?}: {n} triangles");
        }
    }
}

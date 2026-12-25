//! The loose rocks of a seeded world. The way in which a rock breaks and wears
//! gives its shape, so the boulders of a world look alike:
//!
//! - **Block:** granite and limestone break along their joints.
//! - **Slab:** shale and sandstone split along their layers.
//! - **Column:** lava that cools slowly cracks into hexagonal columns.
//! - **Shard:** volcanic glass breaks into sharp blades.
//! - **Bomb:** lava that turns in the air gets the shape of a spindle.
//! - **Ventifact:** sand in the wind cuts flat faces with keels between them.
//! - **Cobble:** water rolls a stone smooth.
//! - **Ball:** a concretion grows in all directions in mud, like the Moeraki
//!   boulders of New Zealand.
//!
//! Each shape has at most 80 triangles, as the rocks of the plain worlds.

use crate::noise::hash01;
use crate::props::{add, cross, dot, icosphere, normalize, scale, sub, MeshData};

type V3 = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Block,
    Slab,
    Column,
    Shard,
    Bomb,
    Ventifact,
    Cobble,
    Ball,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Block,
        Kind::Slab,
        Kind::Column,
        Kind::Shard,
        Kind::Bomb,
        Kind::Ventifact,
        Kind::Cobble,
        Kind::Ball,
    ];
}

/// One rock shape of a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stone {
    pub kind: Kind,
    pub seed: u32,
}

/// The part of the seeded worlds that keep the stones of the plain worlds.
const PLAIN: f32 = 0.15;

/// The land of a world that has a say in its stones.
#[derive(Clone, Copy, Debug, Default)]
pub struct Land {
    pub lava: bool,
    pub dunes: bool,
    pub slots: bool,
    pub holes: bool,
}

/// The two rock shapes of a seeded world, one for each variant. `None`: the
/// rock of the plain worlds.
pub fn of_world(draw: &crate::recipe::Draw, land: Land) -> [Option<Stone>; 2] {
    use Kind::*;
    if draw.unit("stones.plain") < PLAIN {
        return [None; 2];
    }
    let fit: &[Kind] = if land.lava {
        &[Column, Shard, Bomb]
    } else if land.dunes {
        &[Ventifact, Ball, Slab]
    } else if land.slots {
        &[Slab, Ball, Block]
    } else if land.holes {
        &[Block, Cobble, Slab]
    } else {
        &Kind::ALL
    };
    let pick = |name: &str, n: usize| ((draw.unit(name) * n as f32) as usize).min(n - 1);
    let first = pick("stones.first", fit.len());
    let second = (first + 1 + pick("stones.second", fit.len() - 1)) % fit.len();
    let stone = |i: usize, name: &str| {
        Some(Stone {
            kind: fit[i],
            seed: (draw.unit(name) * 1.0e6) as u32,
        })
    };
    [stone(first, "stones.seed1"), stone(second, "stones.seed2")]
}

/// One flat face: its normal, and its distance from the middle.
type Plane = (V3, f32);

/// The faces of the body behind all planes, each a ring of corners that runs
/// counter-clockwise as seen from outside.
fn cut_body(planes: &[Plane]) -> Vec<(V3, Vec<V3>)> {
    let n = planes.len();
    let mut faces: Vec<(V3, Vec<V3>)> = planes.iter().map(|p| (p.0, Vec::new())).collect();
    for i in 0..n {
        for j in i + 1..n {
            for k in j + 1..n {
                let ((a, da), (b, db), (c, dc)) = (planes[i], planes[j], planes[k]);
                let volume = dot(a, cross(b, c));
                if volume.abs() < 1.0e-4 {
                    continue;
                }
                let sum = add(
                    add(scale(cross(b, c), da), scale(cross(c, a), db)),
                    scale(cross(a, b), dc),
                );
                let p = scale(sum, 1.0 / volume);
                if planes.iter().any(|(m, d)| dot(*m, p) > d + 1.0e-4) {
                    continue;
                }
                for f in [i, j, k] {
                    let near = |q: &V3| {
                        let d = sub(*q, p);
                        dot(d, d) < 1.0e-6
                    };
                    if !faces[f].1.iter().any(near) {
                        faces[f].1.push(p);
                    }
                }
            }
        }
    }
    faces.retain(|f| f.1.len() >= 3);
    for (normal, ring) in &mut faces {
        let sum = ring.iter().fold([0.0; 3], |s, p| add(s, *p));
        let middle = scale(sum, 1.0 / ring.len() as f32);
        let u = normalize(sub(ring[0], middle));
        let v = cross(*normal, u);
        let turn = |p: &V3| {
            // Goes from 0 to 4 round the middle, like an angle.
            let d = sub(*p, middle);
            let (x, y) = (dot(d, u), dot(d, v));
            let part = x / (x.abs() + y.abs()).max(1.0e-9);
            if y >= 0.0 {
                1.0 - part
            } else {
                3.0 + part
            }
        };
        ring.sort_by(|p, q| turn(p).total_cmp(&turn(q)));
    }
    faces
}

struct Dice {
    seed: u32,
    count: i32,
}

impl Dice {
    /// A number from -1 to 1.
    fn next(&mut self) -> f32 {
        self.count += 1;
        2.0 * hash01(self.count, 57, self.seed) - 1.0
    }

    /// A direction that is a little off.
    fn near(&mut self, v: V3, off: f32) -> V3 {
        let d = [self.next(), self.next(), self.next()];
        normalize(add(v, scale(d, off)))
    }
}

/// The direction at a turn round the axis Y, that looks up by `rise`.
fn round(turn: f32, rise: f32) -> V3 {
    let (s, c) = crate::detmath::sin_cos(turn);
    normalize([c, rise, s])
}

fn planes_of(kind: Kind, dice: &mut Dice) -> Vec<Plane> {
    let tau = std::f32::consts::TAU;
    let mut planes: Vec<Plane> = Vec::new();
    match kind {
        Kind::Slab => {
            planes.push((dice.near([0.0, 1.0, 0.0], 0.05), 0.16));
            planes.push(([0.0, -1.0, 0.0], 0.16));
            for i in 0..7 {
                let turn = (i as f32 + 0.35 * dice.next()) / 7.0 * tau;
                planes.push((round(turn, 0.3 * dice.next()), 0.42 + 0.08 * dice.next()));
            }
        }
        Kind::Column => {
            // A short stump, broken at both ends.
            let long = 0.48 + 0.12 * dice.next();
            planes.push((dice.near([0.0, 1.0, 0.0], 0.22), long));
            planes.push((dice.near([0.0, -1.0, 0.0], 0.1), long));
            for i in 0..6 {
                let turn = (i as f32 + 0.12 * dice.next()) / 6.0 * tau;
                planes.push((round(turn, 0.0), 0.42 + 0.03 * dice.next()));
            }
        }
        Kind::Shard => {
            planes.push(([0.0, -1.0, 0.0], 0.3));
            for i in 0..5 {
                let turn = (i as f32 + 0.4 * dice.next()) / 5.0 * tau;
                let wide = if i % 2 == 0 { 0.17 } else { 0.27 };
                planes.push((round(turn, 0.28 + 0.12 * dice.next()), wide));
            }
        }
        Kind::Ventifact => {
            planes.push(([0.0, -1.0, 0.0], 0.2));
            let faces = if dice.next() > 0.0 { 3 } else { 4 };
            for i in 0..faces {
                let turn = (i as f32 + 0.3 * dice.next()) / faces as f32 * tau;
                planes.push((round(turn, 1.25 + 0.3 * dice.next()), 0.2));
            }
            for i in 0..6 {
                let turn = (i as f32 + 0.4 * dice.next()) / 6.0 * tau;
                planes.push((round(turn, -0.1), 0.44 + 0.07 * dice.next()));
            }
        }
        _ => {
            for (axis, far) in [([1.0, 0.0, 0.0], 0.5), ([0.0, 0.0, 1.0], 0.42)] {
                planes.push((dice.near(axis, 0.1), far));
                planes.push((dice.near(scale(axis, -1.0), 0.1), far));
            }
            planes.push((dice.near([0.0, 1.0, 0.0], 0.1), 0.36));
            planes.push(([0.0, -1.0, 0.0], 0.36));
            // Some corners and edges are gone.
            for _ in 0..4 {
                let up = 0.4 + 0.6 * dice.next();
                let side = |d: f32| if d < 0.0 { -1.0 } else { 1.0 };
                let way = normalize([side(dice.next()), up, side(dice.next())]);
                planes.push((way, 0.52 + 0.05 * dice.next()));
            }
        }
    }
    planes
}

/// Makes the mesh of a stone: about 1 m wide, with its foot at Y = 0.
pub fn stone_mesh(stone: &Stone) -> MeshData {
    let mut dice = Dice {
        seed: stone.seed ^ 0x0005_70E5,
        count: 0,
    };
    let mut triangles: Vec<[V3; 3]> = Vec::new();
    let ball = |bump: f32, form: &dyn Fn(V3) -> V3, dice: &mut Dice| -> Vec<[V3; 3]> {
        let (corners, faces) = icosphere(1);
        let points: Vec<V3> = corners
            .iter()
            .map(|v| scale(form(*v), 0.5 * (1.0 + bump * dice.next())))
            .collect();
        faces.iter().map(|f| f.map(|i| points[i])).collect()
    };
    match stone.kind {
        Kind::Ball => triangles = ball(0.015, &|v| v, &mut dice),
        Kind::Cobble => triangles = ball(0.05, &|v| [v[0], 0.55 * v[1], 0.74 * v[2]], &mut dice),
        Kind::Bomb => {
            // Round in the middle, with two thin ends that bend a little.
            let form = |v: V3| {
                let thin = 1.0 - 0.72 * v[0].abs();
                let bend = 0.16 * v[0] * v[0];
                [1.25 * v[0], 0.62 * v[1] * thin + bend, 0.62 * v[2] * thin]
            };
            triangles = ball(0.06, &form, &mut dice);
        }
        kind => {
            // The stone leans a little on the ground.
            let lean = match kind {
                Kind::Column => 0.3,
                Kind::Shard => 0.4,
                Kind::Slab => 0.16,
                _ => 0.08,
            } * dice.next();
            let (s, c) = crate::detmath::sin_cos(lean);
            let tip = |p: V3| [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]];
            for (_, ring) in cut_body(&planes_of(kind, &mut dice)) {
                for i in 1..ring.len() - 1 {
                    triangles.push([tip(ring[0]), tip(ring[i]), tip(ring[i + 1])]);
                }
            }
        }
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for p in triangles.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let wide = (hi[0] - lo[0]).max(hi[2] - lo[2]).max(1.0e-3);
    let high = (hi[1] - lo[1]).max(1.0e-3);
    let size = (1.0 / wide).min(1.15 / high);
    let middle = [(lo[0] + hi[0]) * 0.5, lo[1], (lo[2] + hi[2]) * 0.5];

    let mut mesh = MeshData::default();
    for t in &triangles {
        let [a, b, c] = t.map(|p| scale(sub(p, middle), size));
        // Dark near the ground, and each flat face has one tone.
        let up = (a[1] + b[1] + c[1]) / 3.0 / (high * size);
        let n = normalize(cross(sub(b, a), sub(c, a)));
        let tone = |v: f32| (v * 8.0).round() as i32;
        let grain = 0.88 + 0.24 * hash01(tone(n[0]) * 31 + tone(n[2]), tone(n[1]), stone.seed);
        let k = (0.62 + 0.38 * up.clamp(0.0, 1.0)) * grain;
        mesh.push_triangle(a, b, c, [k, k, k, 1.0]);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_stone_is_closed_small_and_about_one_metre_wide() {
        for kind in Kind::ALL {
            for seed in 0..60 {
                let mesh = stone_mesh(&Stone { kind, seed });
                let n = mesh.triangle_count();
                assert!((8..=80).contains(&n), "{kind:?} {seed}: {n} triangles");
                let (lo, hi) = mesh.bounds();
                assert!(lo[1].abs() < 1.0e-4, "{kind:?} {seed}: foot at {}", lo[1]);
                assert!(
                    hi[1] > 0.2 && hi[1] < 1.2,
                    "{kind:?} {seed}: {} high",
                    hi[1]
                );
                let wide = (hi[0] - lo[0]).max(hi[2] - lo[2]);
                assert!((0.6..=1.01).contains(&wide), "{kind:?} {seed}: {wide} wide");
                // The areas of a closed body, with their directions, add up to
                // nothing, and each face looks away from the middle.
                let points = mesh.unique_points();
                let sum = points.iter().fold([0.0; 3], |s, p| add(s, *p));
                let middle = scale(sum, 1.0 / points.len() as f32);
                let mut areas = [0.0; 3];
                for t in 0..n {
                    let [a, b, c] = [0, 1, 2].map(|k| mesh.positions[3 * t + k]);
                    let area = cross(sub(c, a), sub(b, a));
                    areas = add(areas, area);
                    assert!(
                        dot(area, sub(a, middle)) > -1.0e-4,
                        "{kind:?} {seed}: a face looks in"
                    );
                }
                assert!(dot(areas, areas) < 1.0e-6, "{kind:?} {seed}: open");
            }
        }
    }

    #[test]
    fn the_stones_fit_the_land() {
        for seed in 0..40 {
            let draw = crate::recipe::Draw::new(seed, 0);
            let lava = Land {
                lava: true,
                ..Land::default()
            };
            for stone in of_world(&draw, lava).into_iter().flatten() {
                assert!(matches!(
                    stone.kind,
                    Kind::Column | Kind::Shard | Kind::Bomb
                ));
            }
            let [a, b] = of_world(&draw, Land::default());
            assert!(a.is_none() || a.map(|s| s.kind) != b.map(|s| s.kind));
        }
    }
}

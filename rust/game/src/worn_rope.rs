//! The rope and the spike on the body of the bear, when they are not in use
//! (`plan/rope.md`, from Mikey's drawing). The shape has no Godot types, and
//! unit tests cover it. `rope_look.rs` makes the node.
//!
//! Three loops lie over the right shoulder, go across the chest and come
//! together at the left side of the belly, as a sash. The spike is on the
//! other diagonal, tucked below the loops. A last piece of rope goes from the
//! shoulder to the ring of the spike.
//!
//! All places are in the space of the body part: the origin is the body
//! joint, +X is the left side of the bear and +Z is its front.

use crate::bear_shape::Skin;
use glam::{Vec2, Vec3};

/// The number of loops. Each one is a third of the rope.
pub const LOOPS: usize = 3;
/// The points of one loop.
const POINTS: usize = 56;
/// The sides of the tube.
const SIDES: usize = 6;
/// The number of the loop that stands for the spike and its knot: they show
/// only with the whole rope on the bear.
pub const SPIKE_LOOP: usize = LOOPS;

/// The sizes of the worn rope, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WornParams {
    /// Half the thickness of the rope.
    pub radius: f32,
    /// Where the loops go over the right shoulder.
    pub shoulder: Vec3,
    /// Where the loops come together at the left side.
    pub side: Vec3,
    /// How much lower each loop hangs on the chest, in radians.
    pub fan: f32,
    /// The ring and the point of the spike.
    pub ring: Vec2,
    pub point: Vec2,
    /// Half the thickness of the spike.
    pub spike_radius: f32,
}

impl Default for WornParams {
    fn default() -> Self {
        Self {
            radius: 0.0055,
            shoulder: Vec3::new(-0.043, 0.036, 0.004),
            side: Vec3::new(0.066, -0.046, 0.030),
            fan: 14f32.to_radians(),
            ring: Vec2::new(0.052, 0.012),
            point: Vec2::new(-0.026, -0.060),
            spike_radius: 0.0062,
        }
    }
}

/// The triangles of the worn rope. `colours` and `uvs` are as `rope.gdshader`
/// reads them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WornMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub colours: Vec<[f32; 3]>,
    pub indices: Vec<i32>,
}

/// A point of a worn piece of rope.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lie {
    at: Vec3,
    /// How much it swings (0 to 1).
    slack: f32,
}

/// The spike on the body: its point and its ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WornSpike {
    pub point: Vec3,
    pub ring: Vec3,
}

/// Gives how many loops the bear wears while `out` metres of the rope are in
/// use, or `None` for the whole rope with its spike. The loops go one after
/// the other. This is the value `loops` of `rope.gdshader`.
pub fn loops_left(out: Option<f32>, length: f32) -> f32 {
    match out {
        Some(out) => LOOPS as f32 * (1.0 - out / length.max(0.1)).clamp(0.0, 1.0),
        None => SPIKE_LOOP as f32 + 1.0,
    }
}

/// The spike lies on the belly: a straight line that the skin touches in the
/// middle.
pub fn worn_spike(skin: &Skin, p: &WornParams) -> WornSpike {
    let front = |xy: Vec2| {
        skin.along(Vec3::new(xy.x, xy.y, 0.0) * 0.6, Vec3::Z, 0.0)
            .at
    };
    let mid = p.ring.lerp(p.point, 0.5);
    // The fur gives in a little.
    let on = skin.along(Vec3::new(mid.x, mid.y, 0.0), Vec3::Z, p.spike_radius * 0.6);
    let flat = Vec3::new(p.ring.x - p.point.x, p.ring.y - p.point.y, 0.0);
    let lean = front(p.ring).z - front(p.point).z;
    let along = (flat + Vec3::Z * lean).normalize_or(Vec3::X);
    let along = (along - on.out * along.dot(on.out)).normalize_or(Vec3::X);
    let half = 0.5 * flat.length();
    WornSpike {
        point: on.at - along * half,
        ring: on.at + along * half,
    }
}

/// Gives the distance from `q` to the line of the spike, and the way out.
fn off_spike(q: Vec3, spike: &WornSpike) -> Vec3 {
    let line = spike.ring - spike.point;
    let t = ((q - spike.point).dot(line) / line.length_squared()).clamp(0.0, 1.0);
    q - (spike.point + line * t)
}

/// Pulls a piece of rope tight over the skin and over the spike.
fn settle(line: &mut [Lie], closed: bool, skin: &Skin, spike: &WornSpike, p: &WornParams) {
    let n = line.len();
    for _ in 0..8 {
        let old: Vec<Vec3> = line.iter().map(|l| l.at).collect();
        for i in 0..n {
            if !closed && (i == 0 || i == n - 1) {
                continue;
            }
            let mid = (old[(i + n - 1) % n] + old[(i + 1) % n]) * 0.5;
            let mut at = old[i].lerp(mid, 0.5);
            let deep = p.radius - skin.distance(at);
            if deep > 0.0 {
                at = skin.nearest(at, p.radius).at;
            }
            let off = off_spike(at, spike);
            let room = p.radius + p.spike_radius;
            if off.length() < room {
                // Over the spike, not under it.
                let out = skin.nearest(at, 0.0).out;
                at += out * (room - off.dot(out)).clamp(0.0, 2.0 * room);
            }
            line[i].at = at;
        }
    }
}

/// One loop of the sash. Each loop hangs lower on the chest than the one
/// before it.
fn sash(skin: &Skin, number: usize, spike: &WornSpike, p: &WornParams) -> Vec<Lie> {
    let (a, b) = (p.shoulder, p.side);
    let along = (b - a).normalize();
    let up = Vec3::Z.cross(along).normalize();
    let up = if up.y < 0.0 { -up } else { up };
    let front = along.cross(up);
    let front = if front.z < 0.0 { -front } else { front };
    let turn = p.fan * number as f32;
    let ahead = front * turn.cos() - up * turn.sin();
    // Side by side on the shoulder.
    let beside = up * (p.radius * 1.9 * (1.0 - number as f32));
    let centre = a.lerp(b, 0.5) + beside;
    let mut line: Vec<Lie> = (0..POINTS)
        .map(|i| {
            let (sin, cos) = (i as f32 / POINTS as f32 * std::f32::consts::TAU).sin_cos();
            Lie {
                at: skin.along(centre, along * cos + ahead * sin, p.radius).at,
                slack: sin.max(0.0).powi(2) * (0.35 + 0.65 * number as f32 / (LOOPS - 1) as f32),
            }
        })
        .collect();
    settle(&mut line, true, skin, spike, p);
    line
}

/// The piece from the shoulder to the ring of the spike.
fn tail(skin: &Skin, spike: &WornSpike, p: &WornParams) -> Vec<Lie> {
    let from = skin
        .along(p.shoulder * 0.6, Vec3::new(-0.35, 0.45, 0.8), p.radius)
        .at;
    let to = spike.ring;
    let n = 18;
    let mut line: Vec<Lie> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let straight = from.lerp(to, t) - Vec3::Y * (0.010 * 4.0 * t * (1.0 - t));
            let at = if i == n || skin.distance(straight) > p.radius {
                straight
            } else {
                skin.nearest(straight, p.radius).at
            };
            Lie {
                at,
                slack: 0.4 * (t * std::f32::consts::PI).sin(),
            }
        })
        .collect();
    let skip = WornSpike {
        point: to + Vec3::Z,
        ring: to + Vec3::Z * 1.1,
    };
    settle(&mut line, false, skin, &skip, p);
    line
}

impl WornMesh {
    /// A plain piece of rope along these points.
    pub fn plain(points: &[Vec3], radius: f32) -> WornMesh {
        let line: Vec<Lie> = points.iter().map(|&at| Lie { at, slack: 0.0 }).collect();
        let mut mesh = WornMesh::default();
        mesh.tube(&line, false, (radius, radius), 0, false);
        mesh
    }

    /// A tube along a line. `radii`: from the first point to the last one.
    fn tube(&mut self, line: &[Lie], closed: bool, radii: (f32, f32), number: usize, metal: bool) {
        let n = line.len();
        let rings = if closed { n + 1 } else { n };
        let first = self.positions.len() as i32;
        let (mut side, mut long) = (Vec3::ZERO, 0.0);
        for ring in 0..rings {
            let i = ring % n;
            let (before, after) = if closed {
                (line[(i + n - 1) % n].at, line[(i + 1) % n].at)
            } else {
                (line[i.saturating_sub(1)].at, line[(i + 1).min(n - 1)].at)
            };
            let dir = (after - before).normalize_or(Vec3::Y);
            if ring > 0 {
                long += line[i].at.distance(line[(ring - 1) % n].at);
            }
            side = (side - dir * side.dot(dir)).normalize_or(dir.any_orthonormal_vector());
            let up = dir.cross(side);
            let radius = radii.0 + (radii.1 - radii.0) * ring as f32 / (rings - 1) as f32;
            for k in 0..=SIDES {
                let turn = k as f32 / SIDES as f32;
                let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
                let out = side * cos + up * sin;
                self.positions.push(line[i].at + out * radius);
                self.normals.push(out);
                self.uvs.push(Vec2::new(turn, long));
                self.colours.push([
                    line[i].slack,
                    number as f32 / 8.0,
                    if metal { 1.0 } else { 0.0 },
                ]);
            }
            if ring > 0 {
                let wide = SIDES as i32 + 1;
                let b = first + ring as i32 * wide;
                let a = b - wide;
                for k in 0..SIDES as i32 {
                    self.indices
                        .extend([a + k, b + k, a + k + 1, a + k + 1, b + k, b + k + 1]);
                }
            }
        }
    }

    #[cfg(test)]
    fn triangles(&self) -> usize {
        self.indices.len() / 3
    }
}

/// The points of a round ring.
fn ring_line(middle: Vec3, across: Vec3, radius: f32) -> Vec<Lie> {
    let a = across.any_orthonormal_vector();
    let b = across.cross(a);
    (0..12)
        .map(|i| {
            let (sin, cos) = (i as f32 / 12.0 * std::f32::consts::TAU).sin_cos();
            Lie {
                at: middle + (a * cos + b * sin) * radius,
                slack: 0.0,
            }
        })
        .collect()
}

/// Makes the worn rope and the worn spike for this body.
pub fn worn_mesh(skin: &Skin, p: &WornParams) -> WornMesh {
    let mut mesh = WornMesh::default();
    let spike = worn_spike(skin, p);
    // The first loops to go are the low ones.
    for number in 0..LOOPS {
        let line = sash(skin, number, &spike, p);
        mesh.tube(&line, true, (p.radius, p.radius), number, false);
    }
    let line = tail(skin, &spike, p);
    mesh.tube(&line, false, (p.radius, p.radius), SPIKE_LOOP, false);
    let along = (spike.ring - spike.point).normalize();
    let rod = |t: f32| Lie {
        at: spike.point.lerp(spike.ring, t),
        slack: 0.0,
    };
    let r = p.spike_radius;
    // The point, the rod and its flat end.
    mesh.tube(
        &[rod(-0.16), rod(0.1)],
        false,
        (0.0008, r),
        SPIKE_LOOP,
        true,
    );
    mesh.tube(&[rod(0.1), rod(0.92)], false, (r, r), SPIKE_LOOP, true);
    mesh.tube(&[rod(0.92), rod(0.925)], false, (r, 0.0), SPIKE_LOOP, true);
    // The ring that the rope goes through.
    let out = skin.nearest(spike.ring, 0.0).out;
    let across = (out - along * out.dot(along)).normalize_or(Vec3::Z);
    let ring = ring_line(spike.ring, across, 1.7 * r);
    mesh.tube(&ring, true, (0.4 * r, 0.4 * r), SPIKE_LOOP, true);
    mesh
}

/// The swing of the slack part of the loops: a point on a damped spring. It
/// moves in the space of the body, thus it uses no ray casts and no chain.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WornSwing {
    at: Vec3,
    v: Vec3,
    last: Option<(Vec3, Vec3)>,
}

impl WornSwing {
    /// One step. `middle` is the place of the body in the world and `to_body`
    /// turns a world direction into the space of the body. Gives how far the
    /// loops swing now, in the space of the body.
    pub fn step(&mut self, middle: Vec3, to_body: impl Fn(Vec3) -> Vec3, dt: f32) -> Vec3 {
        let dt = dt.clamp(1e-3, 0.05);
        let (last, last_v) = self.last.unwrap_or((middle, Vec3::ZERO));
        let v = (middle - last) / dt;
        self.last = Some((middle, v));
        // A restart puts the body at a new place: no swing from that.
        let push = if v.length() > 60.0 {
            Vec3::ZERO
        } else {
            to_body((last_v - v) / dt).clamp_length_max(60.0)
        };
        // Its own weight pulls a loop down when the bear leans or hangs.
        let weight = to_body(-Vec3::Y * 9.0) + Vec3::Y * 9.0;
        let a = (push + weight) * 0.55 - self.at * 900.0 - self.v * 11.0;
        self.v += a * dt;
        self.at += self.v * dt;
        let most = 0.016;
        if self.at.length() > most {
            self.at = self.at.clamp_length_max(most);
            self.v *= 0.5;
        }
        // Into the belly it cannot go.
        Vec3::new(self.at.x, self.at.y, self.at.z.max(-0.001))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bear_shape::{define, PartId, Recipe};

    fn body() -> Skin {
        let parts = define(&Recipe::default());
        Skin::new(parts.iter().find(|d| d.id == PartId::Body).unwrap())
    }

    #[test]
    fn the_worn_rope_lies_on_the_body() {
        let (skin, p) = (body(), WornParams::default());
        let spike = worn_spike(&skin, &p);
        for number in 0..LOOPS {
            for l in sash(&skin, number, &spike, &p) {
                let far = skin.distance(l.at);
                assert!(far > 0.6 * p.radius, "loop {number} is in the body: {far}");
                assert!(far < 0.035, "loop {number} floats: {far} at {}", l.at);
            }
        }
        for l in tail(&skin, &spike, &p) {
            let far = skin.distance(l.at);
            assert!((0.5 * p.radius..0.03).contains(&far), "the tail: {far}");
        }
    }

    #[test]
    fn the_worn_rope_looks_as_in_the_drawing() {
        let (skin, p) = (body(), WornParams::default());
        let spike = worn_spike(&skin, &p);
        // The ring is high on the left side, the point low on the right side.
        assert!(spike.ring.x > 0.03 && spike.ring.y > -0.01, "{spike:?}");
        assert!(spike.point.x < -0.01 && spike.point.y < -0.04, "{spike:?}");
        assert!(spike.ring.z > 0.03 && spike.point.z > 0.03, "{spike:?}");
        let mut low = 1.0;
        for number in 0..LOOPS {
            let line = sash(&skin, number, &spike, &p);
            // Each loop crosses the middle of the chest lower than the last.
            let mid = line
                .iter()
                .filter(|l| l.at.z > 0.0)
                .min_by(|a, b| a.at.x.abs().total_cmp(&b.at.x.abs()))
                .unwrap();
            assert!(mid.at.y < low - 0.008, "{number}: {} {low}", mid.at.y);
            low = mid.at.y;
            // They come together at the shoulder and at the side.
            let high = line.iter().map(|l| l.at.y).fold(-1.0, f32::max);
            assert!(high > 0.03, "{high}");
            // Over the spike, not in it.
            for l in &line {
                let off = off_spike(l.at, &spike).length();
                assert!(off > 0.8 * (p.radius + p.spike_radius), "{number}: {off}");
            }
        }
    }

    #[test]
    fn the_loops_go_as_the_rope_goes_out() {
        assert_eq!(loops_left(Some(0.0), 15.0), LOOPS as f32);
        assert!((loops_left(Some(7.5), 15.0) - 1.5).abs() < 1e-5);
        assert_eq!(loops_left(Some(20.0), 15.0), 0.0);
        assert!(loops_left(None, 15.0) > LOOPS as f32);
    }

    #[test]
    fn the_worn_rope_is_cheap() {
        let mesh = worn_mesh(&body(), &WornParams::default());
        assert!(mesh.triangles() < 3000, "{}", mesh.triangles());
        let n = mesh.positions.len();
        assert!(mesh.normals.len() == n && mesh.uvs.len() == n && mesh.colours.len() == n);
        assert!(mesh.indices.iter().all(|i| (*i as usize) < n));
    }

    #[test]
    fn the_loops_swing_a_little_and_come_to_rest() {
        let mut s = WornSwing::default();
        let mut at = Vec3::ZERO;
        let mut most: f32 = 0.0;
        for i in 0..600 {
            // A run that starts and stops.
            let v = if i < 60 { 3.0 } else { 0.0 };
            at.z += v / 60.0;
            let by = s.step(at, |w| w, 1.0 / 60.0);
            most = most.max(by.length());
            if i > 400 {
                assert!(by.length() < 1e-3, "{i}: {by}");
            }
        }
        assert!((0.002..0.02).contains(&most), "{most}");
    }
}

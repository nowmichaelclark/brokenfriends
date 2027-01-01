//! The rope that the bear leaves behind (Mikey, 2027-01-01: "can there also be
//! the option that the rope + stake stays somewhere and the bear can walk away
//! from it?"), with no Godot types. `plan/rope.md` has the rules.
//!
//! The rope keeps its real length. It falls from the paws, lies on the ground or
//! hangs over an edge, and comes to rest. Then it is only a line of places: it
//! needs no rock near it, so it stays while that part of the world is not there.
//!
//! A bear that comes back holds the rope only with its paws. What is below the
//! paws hangs down from them, and the rope stays when the bear steps off.

use crate::climb::{Hit, Surface};
use crate::rope::{Line, RopeParams};
use crate::rope_cord::Cord;
use glam::Vec3;
use std::f32::consts::TAU;

/// The number of points of a rope that lies in the world.
const POINTS: usize = 90;
/// A loop of the rope that falls from the paws has this radius, in metres.
const LOOP_M: f32 = 0.15;
/// The rope comes to rest in this time, in seconds, and it rests when no point
/// goes farther than this in one step, in metres.
const FALLS_S: f32 = 7.0;
const RESTS_M: f32 = 0.0009;
/// The look for the way along the rope keeps this far from the rock, in metres.
const OFF_ROCK_M: f32 = 0.16;
/// The bear throws the loops over an edge at this speed, in m/s: along the edge's
/// way out, and up.
const OVER_MS: (f32, f32) = (2.6, 1.3);

/// The rope in the world, from its spike on.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftRope {
    /// While it lies there: the whole rope. While the bear holds it: the part
    /// from the bear on.
    cord: Cord,
    /// Its length, in metres. The drawn way around rock can be a little longer than
    /// the rope of the rules: then nothing pulls it short.
    long: f32,
    /// The time that it still falls, in seconds. 0: it is at rest.
    falls: f32,
    /// How long it did not move.
    still: f32,
}

/// A place on the rope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub at: Vec3,
    /// How far away the bear is from it, in metres.
    pub far: f32,
    /// The point of the rope before it.
    point: usize,
}

impl LeftRope {
    /// The rope falls from the bear. `way` goes from the spike to the knot, and
    /// `p.length` is the whole rope. What is over falls in loops beside the bear,
    /// at `side`, or goes over an edge, if `over` is the way out there.
    pub fn falls_from(
        way: &[Vec3],
        side: Vec3,
        over: Option<Vec3>,
        dt: f32,
        p: &RopeParams,
    ) -> Self {
        let knot = way.last().copied().unwrap_or_default();
        let used: f32 = way.windows(2).map(|w| w[0].distance(w[1])).sum();
        let spare = (p.length - used).max(0.0);
        let long = used.max(p.length);
        let mut line = way.to_vec();
        let side = Vec3::new(side.x, 0.0, side.z).normalize_or(Vec3::X);
        let ahead = side.cross(Vec3::Y);
        let middle = knot + side * (LOOP_M + 0.12);
        const STEPS: usize = 12;
        let n = (spare / (TAU * LOOP_M) * STEPS as f32).ceil() as usize;
        for i in 1..=n {
            let turn = i as f32 / STEPS as f32;
            let (sin, cos) = (turn * TAU).sin_cos();
            // No loop lies just on the one before it.
            let k = 1.0 + 0.28 * (turn * 2.3).sin();
            let off = ahead * (0.05 * (turn * 1.7).sin()) + side * (0.05 * (turn * 1.1).cos());
            let high = -0.08 + 0.007 * turn;
            line.push(middle + off - (side * cos + ahead * sin) * (LOOP_M * k) + Vec3::Y * high);
        }
        let line = cut(line, long);
        let cord = Cord::of(&line, POINTS).or_else(|| Cord::of(&[knot, knot], POINTS));
        // `of` fails only for an empty line.
        let mut cord = cord.expect("a line with two points");
        if let Some(out) = over {
            let first = (used / p.length.max(0.1) * POINTS as f32) as usize;
            let out = Vec3::new(out.x, 0.0, out.z).normalize_or_zero();
            cord.push(dt, |i| {
                let part = i.saturating_sub(first) as f32 / (POINTS - first.min(POINTS - 1)) as f32;
                // The end goes first, and the loops run out behind it.
                let go = if i > first { 0.85 + 0.25 * part } else { 0.0 };
                (out * OVER_MS.0 + Vec3::Y * OVER_MS.1) * go
            });
        }
        LeftRope {
            cord,
            long,
            falls: FALLS_S,
            still: 0.0,
        }
    }

    /// The places of the rope.
    pub fn points(&self) -> &[Vec3] {
        self.cord.points()
    }

    /// The rope is at rest.
    pub fn rests(&self) -> bool {
        self.falls <= 0.0
    }

    /// One step of a rope that lies in the world.
    pub fn step(&mut self, surface: &mut impl Surface, dt: f32) {
        if self.rests() {
            return;
        }
        let spike = self.cord.spike();
        self.cord.step(surface, Some(spike), None, self.long, dt);
        self.still = if self.cord.moves() < RESTS_M {
            self.still + dt
        } else {
            0.0
        };
        self.falls = if self.still > 0.25 {
            0.0
        } else {
            self.falls - dt
        };
    }

    /// The bear went away, or the rock is not there any more: the rope stays as it
    /// is.
    pub fn stop(&mut self) {
        self.falls = 0.0;
    }

    /// The place of the rope that is nearest to the bear.
    pub fn near(&self, body: Vec3) -> Near {
        let points = self.points();
        let mut best = Near {
            at: points[0],
            far: f32::INFINITY,
            point: 0,
        };
        for (i, w) in points.windows(2).enumerate() {
            let along = w[1] - w[0];
            let t = (body - w[0]).dot(along) / along.length_squared().max(1e-9);
            let at = w[0] + along * t.clamp(0.0, 1.0);
            let far = at.distance(body);
            if far < best.far {
                best = Near { at, far, point: i };
            }
        }
        best
    }

    /// The place where a bear takes the rope: the first one from the spike on that
    /// is at most `reach` away, and not a loop that lies at its feet.
    pub fn hold_at(&self, body: Vec3, reach: f32) -> Option<Near> {
        let mut best: Option<Near> = None;
        for (i, w) in self.points().windows(2).enumerate() {
            let along = w[1] - w[0];
            let t = (body - w[0]).dot(along) / along.length_squared().max(1e-9);
            let at = w[0] + along * t.clamp(0.0, 1.0);
            let far = at.distance(body);
            match best {
                Some(b) if far > b.far + 0.01 => break,
                Some(b) if far >= b.far => {}
                None if far > reach => {}
                _ => best = Some(Near { at, far, point: i }),
            }
        }
        best
    }

    /// The bear takes the rope here. Gives the rope from the spike to the bear, as
    /// the rules know it, with its bends. From now on, `self` is the part below
    /// the paws.
    pub fn take(
        &mut self,
        surface: &mut impl Surface,
        hit: &Hit,
        near: Near,
        body: Vec3,
        p: &RopeParams,
    ) -> Line {
        let points = self.points().to_vec();
        let mut last = off_rock(surface, points[0] + hit.normal * 0.05);
        let mut line = Line::new(hit, last, p);
        let held = points.iter().take(near.point + 1).skip(1);
        let way: Vec<Vec3> = held.map(|&at| off_rock(surface, at)).collect();
        for to in way.into_iter().chain([body]) {
            line.wrap(surface, last, to, p);
            line.follow(to, p);
            last = to;
        }
        self.hold(&points[near.point + 1..], body);
        line
    }

    fn hold(&mut self, below: &[Vec3], body: Vec3) {
        let mut line = vec![body];
        line.extend(below);
        if line.len() < 2 {
            line.push(body - Vec3::Y * 0.1);
        }
        if let Some(cord) = Cord::of(&line, POINTS) {
            self.cord = cord;
        }
    }

    /// One step of the part below the paws: it hangs from the bear. `out` is the
    /// rope between the spike and the bear.
    pub fn hangs(
        &mut self,
        surface: &mut impl Surface,
        body: Vec3,
        out: f32,
        dt: f32,
        p: &RopeParams,
    ) {
        let long = (p.length - out).max(0.05);
        self.cord.step(surface, Some(body), None, long, dt);
    }

    /// The bear lets go of a rope that stays: it falls back to where it hung.
    /// `way` goes from the spike to the bear.
    pub fn let_go(&mut self, way: &[Vec3], p: &RopeParams) {
        let mut line = way.to_vec();
        line.extend(self.points());
        let drawn: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        self.long = drawn.clamp(p.length, 1.15 * p.length);
        if let Some(cord) = Cord::of(&line, POINTS) {
            self.cord = cord;
        }
        self.falls = FALLS_S;
        self.still = 0.0;
    }
}

/// The first `long` metres of a line. A line that is longer than its rope would pull
/// itself up at once.
fn cut(mut line: Vec<Vec3>, long: f32) -> Vec<Vec3> {
    let mut left = long;
    for i in 1..line.len() {
        let (a, b) = (line[i - 1], line[i]);
        let far = a.distance(b);
        if far > left {
            line[i] = a.lerp(b, left / far);
            line.truncate(i + 1);
            break;
        }
        left -= far;
    }
    line
}

/// The line through the points, with no corners, for the look.
pub fn smooth(points: &[Vec3]) -> Vec<Vec3> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(3 * n);
    for i in 0..n - 1 {
        let (a, b) = (points[i], points[i + 1]);
        let before = if i > 0 { points[i - 1] } else { a * 2.0 - b };
        let after = points.get(i + 2).map_or(b * 2.0 - a, |p| *p);
        for k in 0..3 {
            let t = k as f32 / 3.0;
            let (t2, t3) = (t * t, t * t * t);
            let bent = (a * 2.0)
                + (b - before) * t
                + (before * 2.0 - a * 5.0 + b * 4.0 - after) * t2
                + (a * 3.0 - before - b * 3.0 + after) * t3;
            out.push(bent * 0.5);
        }
    }
    out.push(points[n - 1]);
    out
}

/// A place beside the rope that is clear of the rock: the rope lies on the rock,
/// but the bear holds it in the air.
fn off_rock(surface: &mut impl Surface, at: Vec3) -> Vec3 {
    let mut out = at;
    for dir in [Vec3::Y, -Vec3::Y, Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
        if let Some(hit) = surface.cast(at, at + dir * OFF_ROCK_M) {
            let deep = OFF_ROCK_M - (at - hit.point).dot(hit.normal).max(0.0);
            out += hit.normal * deep.max(0.0) * 0.7;
        }
    }
    // Not through other rock.
    surface
        .cast(at, out)
        .map_or(out, |hit| hit.point.lerp(at, 0.3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rope::tests::Rock;

    const DT: f32 = 1.0 / 60.0;

    fn length(points: &[Vec3]) -> f32 {
        points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    fn spike(at: Vec3) -> Hit {
        Hit {
            point: at,
            normal: Vec3::Y,
            id: 1,
        }
    }

    /// Ground at y = 0 with its edge at x = 0. The air is at x > 0, and there is
    /// ground again at y = -10.
    fn cliff() -> Rock<impl Fn(Vec3) -> f32> {
        Rock::new(|v: Vec3| (-v.y).min(-v.x).max(-10.0 - v.y))
    }

    fn rest(rope: &mut LeftRope, rock: &mut impl Surface) -> f32 {
        for i in 0..600 {
            if rope.rests() {
                return i as f32 * DT;
            }
            rope.step(rock, DT);
        }
        panic!("it never comes to rest");
    }

    #[test]
    fn on_flat_ground_it_lies_in_loops_where_the_bear_stood() {
        let p = RopeParams::default();
        let mut rock = Rock::new(|v: Vec3| -v.y);
        let knot = Vec3::new(3.0, 0.25, 0.0);
        let way = [Vec3::new(0.0, 0.03, 0.0), knot];
        let mut rope = LeftRope::falls_from(&way, Vec3::Z, None, DT, &p);
        rest(&mut rope, &mut rock);
        for at in rope.points() {
            assert!((-0.01..0.3).contains(&at.y), "{at}");
        }
        let end = rope.points()[POINTS - 1];
        assert!(end.distance(knot) < 1.2, "the end is at {end}");
        assert!(length(rope.points()) < p.length * 1.03);
        // It stays where it is.
        let was = rope.clone();
        rope.step(&mut rock, DT);
        assert_eq!(was, rope);
    }

    #[test]
    fn at_an_edge_the_loops_go_over_and_hang_down() {
        let p = RopeParams::default();
        let mut rock = cliff();
        let way = [Vec3::new(-1.5, 0.03, 0.0), Vec3::new(-0.4, 0.25, 0.0)];
        let mut rope = LeftRope::falls_from(&way, Vec3::Z, Some(Vec3::X), DT, &p);
        rest(&mut rope, &mut rock);
        let low = rope.points().iter().map(|v| v.y).fold(0.0, f32::min);
        assert!(low < -9.5, "it hangs down to {low}");
        for at in rope.points() {
            let deep = (-at.y).min(-at.x).max(-10.0 - at.y);
            assert!(deep < 0.06, "{at} is {deep} m in the rock");
        }
    }

    #[test]
    fn a_tight_way_that_is_longer_than_the_rope_does_not_shoot_up() {
        let p = RopeParams::default();
        let mut rock = cliff();
        // The drawn way goes in and out along the rock, so it is 18 m long.
        let mut way = vec![Vec3::new(-1.5, 0.03, 0.0), Vec3::new(0.05, 0.05, 0.0)];
        for i in 1..=24 {
            let out = if i % 2 == 0 { 0.05 } else { 0.55 };
            way.push(Vec3::new(out, -9.7 * i as f32 / 24.0, 0.0));
        }
        let mut rope = LeftRope::falls_from(&way, Vec3::Z, None, DT, &p);
        rest(&mut rope, &mut rock);
        let low = rope.points().iter().map(|v| v.y).fold(0.0, f32::min);
        assert!(low < -9.0, "its end is at {low}");
    }

    #[test]
    fn the_rope_falls_from_the_paws_and_never_jumps_up() {
        let p = RopeParams::default();
        // At the foot of a wall: the rope comes down it, and the rest is in loops.
        let mut rock = cliff();
        for spike in [-0.1, -2.0, -5.0] {
            let at = Vec3::new(spike, 0.03, 0.0);
            let way = [at, Vec3::new(0.05, 0.05, 0.0), Vec3::new(0.35, -9.7, 0.0)];
            let mut rope = LeftRope::falls_from(&way, Vec3::Z, None, DT, &p);
            let start = rope.points().to_vec();
            for step in 0..400 {
                rope.step(&mut rock, DT);
                for (i, (a, b)) in start.iter().zip(rope.points()).enumerate() {
                    assert!(b.y < a.y + 0.25, "step {step}, point {i}: {a} to {b}");
                }
            }
        }
    }

    #[test]
    fn a_bear_at_the_foot_takes_it_with_its_bend_at_the_edge_and_steps_off() {
        let p = RopeParams::default();
        let mut rock = cliff();
        let hit = spike(Vec3::new(-1.5, 0.0, 0.0));
        let way = [Vec3::new(-1.5, 0.03, 0.0), Vec3::new(-0.4, 0.25, 0.0)];
        let mut rope = LeftRope::falls_from(&way, Vec3::Z, Some(Vec3::X), DT, &p);
        rest(&mut rope, &mut rock);
        let under = rope.points().iter().find(|v| v.y < -9.0).unwrap();
        let body = Vec3::new(under.x + 0.25, -9.7, under.z);
        let near = rope.hold_at(body, 0.75).unwrap();
        assert!(near.far < 0.35 && near.at.y > -9.95, "{near:?}");
        let line = rope.take(&mut rock, &hit, near, body, &p);
        // The way up goes to the edge, and not through the rock to the spike.
        let pin = line.pin();
        assert!(pin.x > -0.1 && pin.y > -0.3, "the last bend is at {pin}");
        assert!((10.5..12.5).contains(&line.out()), "{}", line.out());
        // What is over hangs from the bear, and falls back when it lets go.
        let mut at = body;
        for _ in 0..120 {
            at.y += 2.0 * DT;
            let out = pin.distance(at) + 1.6;
            rope.hangs(&mut rock, at, out, DT, &p);
            assert!(rope.points()[0].distance(at) < 1e-3);
            assert!(length(rope.points()) < p.length - out + 0.5);
        }
        let way = [way[0], pin, at];
        rope.let_go(&way, &p);
        rest(&mut rope, &mut rock);
        let low = rope.points().iter().map(|v| v.y).fold(0.0, f32::min);
        assert!(low < -9.5, "it hangs down to {low}");
        assert_eq!(rope.points()[0], way[0]);
    }
}

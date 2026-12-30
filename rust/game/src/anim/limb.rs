//! One limb that nothing holds, and the turn of a stiff limb.
//!
//! A limb of the bear is always in one of two hands. A *contact* (a foot on
//! the ground, a paw on a wall) says where its end is. Without a contact, a
//! *spring* moves it: two angles and a length. The spring always takes over
//! at the place and with the speed that the limb has, and a contact always
//! starts where the end of the limb is. So a limb never jumps, and it swings
//! on by itself when something lets it go.

use crate::spring::SecondOrder;
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// A limb on its springs. The angles are `(ahead, out)`: how far the limb
/// goes up in front of the body, and out to its side, from straight down.
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    angles: SecondOrder<Vec2>,
    length: SecondOrder<f32>,
    /// The end of the limb in the last step, in model space.
    pub tip: Vec3,
    /// How fast it moved in the last step, against the bear.
    pub tip_speed: Vec3,
    /// The bear had this limb in the last step.
    pub had: bool,
    /// A contact held the limb in the last step.
    held: bool,
    /// The turn of the limb in the last step, in the space of the body.
    turn: Quat,
}

impl Default for Limb {
    fn default() -> Limb {
        Limb {
            angles: SecondOrder::new(3.5, 0.5, 0.0, Vec2::ZERO),
            length: SecondOrder::new(5.0, 0.7, 0.0, 1.0),
            tip: Vec3::ZERO,
            tip_speed: Vec3::ZERO,
            had: false,
            held: false,
            turn: Quat::IDENTITY,
        }
    }
}

impl Limb {
    /// Moves the springs toward a pose. Gives the direction of the limb in
    /// the space of the body and its length (1 is the rest length).
    pub fn swing(
        &mut self,
        side: f32,
        angles: Vec2,
        length: f32,
        feel: (f32, f32),
        dt: f32,
    ) -> (Vec3, f32) {
        if self.held {
            self.held = false;
            self.let_go(side, angles);
        }
        self.angles.tune(feel.0, feel.1, 0.0);
        let a = self.angles.update(dt, angles);
        let l = self.length.update(dt, length).clamp(0.5, 1.3);
        (direction(side, a), l)
    }

    /// A contact holds the limb: the springs follow it, with its speed.
    pub fn follow(&mut self, side: f32, dir: Vec3, length: f32, dt: f32) {
        self.held = true;
        // A limb that hangs down has its paw straight ahead. On a wall it can
        // come to the other pair of angles, where the paw looks back.
        let last = self.angles.value();
        let hangs = dir.y < -0.35;
        let a = angles_near(side, dir, if hangs { Vec2::ZERO } else { last });
        if hangs && a.distance(last) > 2.0 {
            self.angles.reset(a);
        }
        self.angles.follow(dt, a, 25.0);
        self.length.follow(dt, length, 12.0);
    }

    /// A contact lets the limb go. The same direction has two pairs of angles:
    /// the springs take the pair that is nearer to the pose they go to.
    fn let_go(&mut self, side: f32, goal: Vec2) {
        let (now, mut speed) = (self.angles.value(), self.angles.speed());
        let next = angles_near(side, direction(side, now), goal);
        if (now.x.cos() < 0.0) != (next.x.cos() < 0.0) {
            speed.x = -speed.x;
        }
        // Straight ahead, a small move is a large turn to the side.
        speed.y *= next.x.cos().abs();
        self.angles.reset(next);
        self.angles.kick(speed);
    }

    /// The turn that brings the limb from its rest direction to `dir`, both in
    /// the space of the body. The limb goes there on the shortest way, and
    /// then its paw rolls softly back to where it looks straight. So a limb
    /// that points straight ahead or up never flips around its length.
    pub fn aim(&mut self, side: f32, rest: Vec3, dir: Vec3, dt: f32) -> Quat {
        let turn = Quat::from_rotation_arc(self.turn * rest, dir) * self.turn;
        let a = self.angles.value();
        let straight =
            upright(side, a) * upright(side, angles_near(side, rest, Vec2::ZERO)).inverse();
        let across = rest.any_orthonormal_vector();
        let (now, goal) = (turn * across, straight * across);
        let roll = dir.dot(now.cross(goal)).atan2(now.dot(goal));
        // Straight ahead, "straight" means nothing.
        let sure = a.x.cos().powi(2);
        let most = 14.0 * dt;
        let roll = (roll * (1.0 - (-18.0 * dt).exp())).clamp(-most, most) * sure;
        self.turn = (Quat::from_axis_angle(dir, roll) * turn).normalize();
        self.turn
    }

    /// Something else turned the limb: it goes on from there.
    pub fn turned(&mut self, turn: Quat) {
        self.turn = turn;
    }

    /// The turn of the limb in the last step, in the space of the body.
    pub fn now(&self) -> Quat {
        self.turn
    }

    /// The direction and the length now, with no move.
    pub fn still(&self, side: f32) -> (Vec3, f32) {
        let length = self.length.value().clamp(0.5, 1.3);
        (direction(side, self.angles.value()), length)
    }

    /// Puts the limb at rest in a pose.
    pub fn rest(&mut self, side: f32, dir: Vec3) {
        self.angles.reset(angles_near(side, dir, Vec2::ZERO));
        self.length.reset(1.0);
        self.turn = Quat::IDENTITY;
    }

    /// Adds to the speed of the angles, in radians for each second.
    pub fn kick(&mut self, speed: Vec2) {
        self.angles.kick(speed);
    }

    /// The angles now.
    #[cfg(test)]
    pub fn angles(&self) -> Vec2 {
        self.angles.value()
    }
}

/// The unit direction of a limb with the angles `(ahead, out)`. `side` is 1
/// for the left side of the bear and -1 for the right side.
pub fn direction(side: f32, a: Vec2) -> Vec3 {
    let (sa, ca) = a.x.sin_cos();
    let (so, co) = (a.y * side).sin_cos();
    Vec3::new(ca * so, -ca * co, sa)
}

/// The angles of a direction. Two pairs of angles give the same direction
/// (up in front and up at the side end at the same place). This gives the
/// pair that is nearest to `near`.
pub fn angles_near(side: f32, dir: Vec3, near: Vec2) -> Vec2 {
    let up = dir.z.clamp(-1.0, 1.0).asin();
    let first = Vec2::new(up, (dir.x * side).atan2(-dir.y));
    let second = Vec2::new(PI - up, (-dir.x * side).atan2(dir.y));
    let round = |a: Vec2| {
        let turns = ((near - a) / TAU).round();
        a + turns * TAU
    };
    let far = |a: Vec2| {
        // Near straight ahead, the second angle means nothing.
        let d = a - near;
        d.x * d.x + d.y * d.y * near.x.cos().abs().max(0.2)
    };
    let (first, second) = (round(first), round(second));
    // The first pair has a small advantage, so an arm does not stay turned.
    if far(first) <= far(second) + 0.05 {
        first
    } else {
        second
    }
}

/// The turn of a stiff limb with these angles, from straight down.
fn upright(side: f32, a: Vec2) -> Quat {
    Quat::from_rotation_z(a.y * side) * Quat::from_rotation_x(-a.x)
}

/// A blend with this part `k` is not at one of its ends. At an end, a change of
/// the way around does not show.
pub fn on_the_way(k: f32) -> bool {
    (0.005..0.995).contains(&k)
}

/// A direction that goes from `last` to `dir`, but no more than `most` radians
/// now. A half turn goes by the side `past`.
pub fn turn_toward(last: Vec3, dir: Vec3, past: Vec3, most: f32) -> Vec3 {
    let far = last.angle_between(dir);
    if far <= most {
        return dir;
    }
    let by = if far > 2.8 { past } else { dir };
    let across = (by - last * last.dot(by)).normalize_or(past);
    (last * most.cos() + across * most.sin()).normalize_or(dir)
}

/// The part `k` of the way from the turn `from` to `to`. It goes on the way that
/// the signs of the two give, also when that is not the short one.
/// `near_turn` keeps the sign, so a target that moves past a half turn does not
/// change the way around in the middle.
pub fn turn_on(from: Quat, to: Quat, k: f32) -> Quat {
    let by = from.conjugate() * to;
    let (sin, axis) = (by.xyz().length(), by.xyz().normalize_or_zero());
    if sin < 1e-4 {
        return to;
    }
    let angle = 2.0 * sin.atan2(by.w);
    (from * Quat::from_axis_angle(axis, angle * k)).normalize()
}

/// The same turn as `q`, with the sign that is nearer to `last`.
pub fn near_turn(q: Quat, last: Quat) -> Quat {
    if q.dot(last) < 0.0 {
        -q
    } else {
        q
    }
}

/// A stiff limb on the way from one turn to a second one, the part `k` of it.
/// `rest` is its rest direction, and `dir` is where it points now. Only its
/// roll goes from the one to the other. `roll` is how far apart they were in the
/// last step. It counts on past a half turn, so the limb never takes the other
/// way around in the middle. At the two ends of its way it takes the short one.
pub fn roll_between(
    (from, to): (Quat, Quat),
    rest: Vec3,
    dir: Vec3,
    k: f32,
    roll: &mut Option<f32>,
) -> Quat {
    let there = |turn: Quat| Quat::from_rotation_arc((turn * rest).normalize_or(dir), dir) * turn;
    let (from, to) = (there(from), there(to));
    let across = rest.any_orthonormal_vector();
    let (a, b) = (from * across, to * across);
    let mut apart = dir.dot(a.cross(b)).atan2(a.dot(b));
    if let Some(last) = roll.filter(|_| on_the_way(k)) {
        apart += ((last - apart) / TAU).round() * TAU;
    }
    *roll = Some(apart);
    (Quat::from_axis_angle(dir, apart * k) * from).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_angles_of_a_direction_give_the_direction_again() {
        for side in [1.0, -1.0] {
            for ahead in [-1.2, -0.3, 0.0, 0.7, 1.4, 2.2, 2.9] {
                for out in [-0.5, 0.0, 0.4, 1.2] {
                    let a = Vec2::new(ahead, out);
                    let dir = direction(side, a);
                    let back = angles_near(side, dir, a);
                    assert!(back.distance(a) < 1e-3, "{a} became {back}");
                    let again = direction(side, angles_near(side, dir, Vec2::ZERO));
                    assert!(again.distance(dir) < 1e-3);
                }
            }
        }
    }

    #[test]
    fn a_roll_past_a_half_turn_does_not_change_its_way() {
        let dir = Vec3::new(0.3, 0.5, 0.8).normalize();
        let first = Quat::from_rotation_arc(-Vec3::Y, dir);
        let mut roll = None;
        let mut last: Option<Quat> = None;
        for i in 0..80 {
            // The second turn rolls away from the first one.
            let far = Quat::from_axis_angle(dir, 0.1 * i as f32) * first;
            let now = roll_between((first, far), -Vec3::Y, dir, 0.4, &mut roll);
            if let Some(last) = last {
                let step = now.angle_between(last);
                assert!(step < 0.05, "step {i}: a turn of {step}");
            }
            last = Some(now);
        }
    }

    #[test]
    fn a_limb_that_comes_to_a_slope_turns_step_by_step() {
        let past = Vec3::new(0.6, 0.0, 0.8);
        for goal in [Vec3::Y, Vec3::X, Vec3::new(0.0, 0.6, -0.8), Vec3::NEG_Y] {
            let mut dir = Vec3::NEG_Y;
            for _ in 0..12 {
                let next = turn_toward(dir, goal, past, 0.4);
                assert!(next.is_normalized() && next.angle_between(dir) < 0.41);
                dir = next;
            }
            assert!(dir.angle_between(goal) < 1e-2, "{dir} is not {goal}");
        }
    }

    #[test]
    fn a_mix_of_two_turns_does_not_change_its_way() {
        let from = Quat::from_rotation_x(0.3);
        let mut to = from;
        let mut last = from;
        for i in 0..100 {
            // The target goes on past a half turn, as a leg in a stride.
            let goal = Quat::from_rotation_y(0.2) * Quat::from_rotation_x(0.04 * i as f32);
            to = near_turn(goal, to);
            let now = turn_on(from, to, 0.6);
            if i > 0 {
                let step = now.angle_between(last);
                assert!(step < 0.06, "step {i}: a turn of {step}");
            }
            last = now;
        }
        assert!(turn_on(from, to, 1.0).angle_between(to) < 1e-2);
        assert!(turn_on(from, to, 0.0).angle_between(from) < 1e-2);
    }

    #[test]
    fn a_limb_that_is_let_go_swings_on_from_where_it_is() {
        let dt = 1.0 / 60.0;
        let mut limb = Limb::default();
        limb.rest(1.0, -Vec3::Y);
        // A contact moves the limb ahead at 3 radians each second.
        let mut a = Vec2::ZERO;
        for _ in 0..20 {
            a.x += 3.0 * dt;
            limb.follow(1.0, direction(1.0, a), 1.0, dt);
        }
        let mut last = direction(1.0, a);
        let mut far = a.x;
        for i in 0..60 {
            let (dir, _) = limb.swing(1.0, Vec2::ZERO, 1.0, (3.0, 0.5), dt);
            let step = dir.angle_between(last);
            // It goes on with its own speed, and the spring slows it down.
            let most = if i == 0 { 0.08 } else { 0.35 };
            assert!(step < most, "step {i}: a turn of {step}");
            far = far.max(limb.angles().x);
            last = dir;
        }
        assert!(far > a.x + 0.03, "the limb stops at once: {far}, {}", a.x);
    }

    #[test]
    fn a_leg_that_comes_off_a_wall_has_its_foot_straight_again() {
        let dt = 1.0 / 60.0;
        let mut limb = Limb::default();
        let rest = Vec3::new(0.0, -0.98, 0.2).normalize();
        limb.rest(1.0, rest);
        // Up in front, past straight ahead, around to the side and down.
        for i in 0..=120 {
            let t = i as f32 / 120.0;
            let a = Vec2::new(PI * t.min(0.52) + PI * (t - 0.52).max(0.0), PI * t * t);
            limb.follow(1.0, direction(1.0, a), 1.0, dt);
            limb.aim(1.0, rest, direction(1.0, a), dt);
        }
        for _ in 0..40 {
            limb.follow(1.0, rest, 1.0, dt);
            limb.aim(1.0, rest, rest, dt);
        }
        let twist = limb.now().angle_between(Quat::IDENTITY);
        assert!(twist < 0.1, "the foot is turned by {twist}");
    }

    #[test]
    fn a_limb_never_flips_around_its_length() {
        let dt = 1.0 / 60.0;
        let rest = Vec3::new(0.15, -0.95, 0.2).normalize();
        // Over the head in front, up at the side, and past straight ahead.
        type Way = fn(f32) -> Vec2;
        let ways: [Way; 3] = [
            |t| Vec2::new(0.2 + 2.6 * t, 0.1),
            |t| Vec2::new(0.1, 0.1 + 2.6 * t),
            |t| Vec2::new(1.55 + 0.1 * (9.0 * t).sin(), 1.5 * (7.0 * t).sin()),
        ];
        for (n, way) in ways.iter().enumerate() {
            let mut limb = Limb::default();
            limb.rest(1.0, rest);
            let mut last = Quat::IDENTITY;
            for i in 0..=100 {
                let dir = direction(1.0, way(i as f32 / 100.0));
                limb.follow(1.0, dir, 1.0, dt);
                let turn = limb.aim(1.0, rest, dir, dt);
                assert!((turn * rest).distance(dir) < 1e-3);
                if i > 0 {
                    let step = turn.angle_between(last);
                    assert!(step < 0.3, "way {n}: a turn of {step} at step {i}");
                }
                last = turn;
            }
        }
        // A limb that comes back to rest has its paw straight again.
        let mut limb = Limb::default();
        limb.rest(1.0, rest);
        limb.turned(Quat::from_axis_angle(rest, 1.2));
        let mut turn = Quat::IDENTITY;
        for _ in 0..60 {
            limb.follow(1.0, rest, 1.0, dt);
            turn = limb.aim(1.0, rest, rest, dt);
        }
        assert!(turn.angle_between(Quat::IDENTITY) < 0.02);
    }
}

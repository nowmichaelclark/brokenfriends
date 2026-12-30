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
    /// The bear had this limb in the last step.
    pub had: bool,
    /// A contact held the limb in the last step.
    held: bool,
}

impl Default for Limb {
    fn default() -> Limb {
        Limb {
            angles: SecondOrder::new(3.5, 0.5, 0.0, Vec2::ZERO),
            length: SecondOrder::new(5.0, 0.7, 0.0, 1.0),
            tip: Vec3::ZERO,
            had: false,
            held: false,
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
        let a = angles_near(side, dir, self.angles.value());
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

    /// The direction and the length now, with no move.
    pub fn still(&self, side: f32) -> (Vec3, f32) {
        let length = self.length.value().clamp(0.5, 1.3);
        (direction(side, self.angles.value()), length)
    }

    /// Puts the limb at rest in a pose.
    pub fn rest(&mut self, side: f32, dir: Vec3) {
        self.angles.reset(angles_near(side, dir, Vec2::ZERO));
        self.length.reset(1.0);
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

/// The turn that brings a stiff limb from its rest direction to `dir`, both
/// in the space of the body. The limb turns ahead or back first and to the
/// side second, so the paws and the feet do not roll around their length.
/// The shortest turn has no answer for an arm that points straight up.
pub fn aim(rest: Vec3, dir: Vec3) -> Quat {
    let ahead = |v: Vec3| v.z.atan2(-v.y);
    let plane = dir.y.hypot(dir.z);
    let k = ((plane - 0.15) / 0.45).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let turn = (ahead(dir) - ahead(rest) + 2.2).rem_euclid(TAU) - 2.2;
    let first = Quat::from_rotation_x(-turn * k);
    (Quat::from_rotation_arc((first * rest).normalize_or(-Vec3::Y), dir) * first).normalize()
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
    fn an_arm_that_goes_over_the_head_never_rolls() {
        let rest = Vec3::new(0.15, -0.95, 0.2).normalize();
        let mut last = aim(rest, rest);
        assert!(last.angle_between(Quat::IDENTITY) < 1e-3);
        for i in 0..=100 {
            let dir = direction(1.0, Vec2::new(0.2 + i as f32 * 0.028, 0.1));
            let turn = aim(rest, dir);
            assert!((turn * rest).distance(dir) < 1e-3);
            assert!(turn.angle_between(last) < 0.25, "a roll at step {i}");
            last = turn;
        }
    }
}

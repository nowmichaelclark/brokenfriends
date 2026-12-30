//! The pose of the bear on its rope, with no Godot types (`plan/rope.md`).
//! It comes on top of the pose of `anim.rs`: the paws go to the rope and the
//! legs swing, and both fade in and out. Thus a bear that takes the rope or
//! leaps off it never jumps to a different pose.

use crate::anim::{Pose, Rig};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};

/// The rope goes past the face of the bear at this place, relative to the
/// body joint: in front of the chest, on the right side of the snout.
const PAST_FACE: Vec3 = Vec3::new(-0.036, 0.02, 0.092);
/// The highest hold of a paw over that place.
const HIGH_HOLD: f32 = 0.155;
/// Each paw takes a new hold after this much rope.
const HOLD_EVERY: f32 = 0.16;
/// A paw holds the rope for this part of the way.
const HOLD_PART: f32 = 0.62;
/// Faster than this, the rope runs through the paws, in m/s.
const RUNS_THROUGH: f32 = 2.2;

/// The time that the pose takes to come and to go, in seconds.
const FADE_IN_S: f32 = 0.32;
const FADE_OUT_S: f32 = 0.3;

/// What the bear does on the rope now. All directions are in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RopeMove {
    /// The way from the bear up along the rope.
    pub along: Vec3,
    /// The speed up the rope in m/s (negative is down).
    pub reel: f32,
    /// The velocity of the bear.
    pub velocity: Vec3,
    /// The normal of the wall at its feet.
    pub wall: Option<Vec3>,
    /// The arms that the bear has: left, right.
    pub arms: [bool; 2],
}

/// The state of the pose between two steps.
#[derive(Clone, Copy, Debug)]
pub struct RopePose {
    /// How much of the pose shows (0 to 1), and the time of the fade.
    weight: f32,
    fade: f32,
    /// The rope that went through the paws, in metres.
    climbed: f32,
    /// The way that the feet walked on a wall, in metres.
    walked: f32,
    last: Option<RopeMove>,
    /// How far each leg goes ahead and out, in radians.
    legs: [SecondOrder<Vec2>; 2],
    time: f32,
}

impl Default for RopePose {
    fn default() -> RopePose {
        // The legs are not the same, so that they do not swing as one piece.
        let leg = |frequency| SecondOrder::new(frequency, 0.38, 0.4, Vec2::ZERO);
        RopePose {
            weight: 0.0,
            fade: 0.0,
            climbed: 0.0,
            walked: 0.0,
            last: None,
            legs: [leg(1.9), leg(1.6)],
            time: 0.0,
        }
    }
}

/// Where a paw is on the rope: how far over `PAST_FACE`, and how far away
/// from the rope (while it goes to its next hold).
fn hold(climbed: f32, arm: usize) -> (f32, f32) {
    let u = (climbed / HOLD_EVERY + 0.5 * arm as f32).rem_euclid(1.0);
    let low = HIGH_HOLD - HOLD_EVERY * HOLD_PART;
    if u < HOLD_PART {
        // The paw stays at its place on the rope, and the bear goes up.
        return (HIGH_HOLD - HOLD_EVERY * u, 0.0);
    }
    let t = (u - HOLD_PART) / (1.0 - HOLD_PART);
    let ease = t * t * (3.0 - 2.0 * t);
    (
        low + (HIGH_HOLD - low) * ease,
        0.028 * (t * std::f32::consts::PI).sin(),
    )
}

/// The turn of a part that can have a stretch.
fn turn_of(part: &Affine3A) -> Quat {
    let m = part.matrix3;
    let x = m.x_axis.normalize_or(glam::Vec3A::X);
    let y = (m.y_axis - x * x.dot(m.y_axis)).normalize_or(glam::Vec3A::Y);
    Quat::from_mat3a(&glam::Mat3A::from_cols(x, y, x.cross(y))).normalize()
}

/// How far a direction is ahead (0 is down, a half turn is up) and to the
/// side.
fn ahead_and_side(dir: Vec3) -> Vec2 {
    let ahead = (dir.z.atan2(-dir.y) + 2.2).rem_euclid(std::f32::consts::TAU) - 2.2;
    Vec2::new(ahead, dir.x.clamp(-1.0, 1.0).asin())
}

fn from_ahead_and_side(a: Vec2) -> Vec3 {
    let (sa, ca) = a.x.sin_cos();
    let (so, co) = a.y.sin_cos();
    Vec3::new(so, -ca * co, sa * co).normalize()
}

/// The turn of a stiff limb from its rest direction to `dir`: ahead first,
/// to the side second, so that the paws do not roll.
fn aim(rest: Vec3, dir: Vec3) -> Quat {
    let turn = ahead_and_side(dir).x - ahead_and_side(rest).x;
    let first = Quat::from_rotation_x(-turn);
    (Quat::from_rotation_arc((first * rest).normalize_or(-Vec3::Y), dir) * first).normalize()
}

/// Puts the end of a limb nearer to `target` (relative to its joint).
fn reach(limb: &mut Affine3A, rest: Vec3, target: Vec3, k: f32) {
    let long = rest.length().max(1e-4);
    let now = limb.transform_vector3(rest);
    let (a, b) = (now.normalize_or(-Vec3::Y), target.normalize_or(-Vec3::Y));
    // The arms go up in front of the body, never through it.
    let (a, b) = (ahead_and_side(a), ahead_and_side(b));
    let dir = from_ahead_and_side(a.lerp(b, k));
    let stretch = now.length() + (target.length() - now.length()) * k;
    let stretch = (stretch / long).clamp(0.55, 1.2);
    let d = rest / long;
    let longer = Mat3::IDENTITY + Mat3::from_cols(d * d.x, d * d.y, d * d.z) * (stretch - 1.0);
    let old = turn_of(limb);
    let turn = old.slerp(aim(d, dir), k).normalize();
    // The end must be at its place, also in the middle of the fade.
    let turn = Quat::from_rotation_arc((turn * d).normalize_or(dir), dir) * turn;
    *limb = Affine3A::from_mat3_translation(
        Mat3::from_quat(turn.normalize()) * longer,
        limb.translation.into(),
    );
}

impl RopePose {
    /// How much of the pose shows (0 to 1).
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// The arms that hold the rope, the highest one first.
    pub fn paws_from_top(&self, arms: [bool; 2]) -> Vec<usize> {
        let mut out: Vec<usize> = (0..2).filter(|&arm| arms[arm]).collect();
        out.sort_by(|a, b| {
            let up = |arm: usize| hold(self.climbed, 1 - arm).0;
            up(*b).total_cmp(&up(*a))
        });
        out
    }

    /// One step. `model` is the turn of the bear in the world. `now` is
    /// `None` off the rope: the pose fades out.
    pub fn step(
        &mut self,
        now: Option<RopeMove>,
        model: Quat,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let to = if now.is_some() {
            dt / FADE_IN_S
        } else {
            -dt / FADE_OUT_S
        };
        self.fade = (self.fade + to).clamp(0.0, 1.0);
        self.weight = self.fade * self.fade * (3.0 - 2.0 * self.fade);
        self.time = (self.time + dt) % 1024.0;
        if now.is_some() {
            self.last = now;
        } else if self.fade <= 0.0 {
            *self = RopePose::default();
            return;
        }
        let Some(m) = self.last else {
            return;
        };
        let body = turn_of(&pose.body);
        let to_body = (model * body).inverse();
        let along = (to_body * m.along).normalize_or(Vec3::Y);
        let v = to_body * m.velocity;
        let k = self.weight;

        // The paws, hand over hand.
        if m.reel.abs() < RUNS_THROUGH {
            self.climbed += m.reel * dt;
        }
        let paws = self.paws(along, m.arms);
        for (arm, paw) in paws.into_iter().enumerate() {
            let Some(paw) = paw else {
                continue;
            };
            let joint = rig.limb_joint[arm];
            // The rope does not go behind the head.
            let target = Vec3::new(paw.x, paw.y, paw.z.max(0.06)) - joint;
            reach(&mut pose.limbs[arm], rig.limb_tip[arm], target, k);
        }

        // The legs: at a wall, the feet walk on it. In the air, the bear
        // swings them as a child on a swing.
        for leg in 0..2 {
            let side = [1.0, -1.0][leg];
            let i = leg + 2;
            let rest = rig.limb_tip[i];
            let long = rest.length();
            let target = if let Some(n) = m.wall {
                let n = to_body * n;
                let along_wall = m.velocity - n * m.velocity.dot(n);
                if leg == 0 {
                    self.walked += along_wall.length() * dt;
                }
                let u =
                    self.walked / 0.11 * std::f32::consts::PI + leg as f32 * std::f32::consts::PI;
                let step = 0.35 * u.sin();
                let off = 0.12 * u.cos().max(0.0);
                let dir = -n * (0.95 - off) - Vec3::Y * (0.55 - step) + Vec3::X * (side * 0.18);
                let a = angles(dir);
                self.legs[leg].reset(a);
                dir.normalize_or(-Vec3::Y) * (long * 0.92)
            } else {
                let pump = (v.z * 0.13).clamp(-0.55, 0.85);
                let kick = 0.10 * (self.time * 2.3 + leg as f32 * 2.4).sin();
                let goal = Vec2::new(0.12 + pump + side * 0.10 + kick, 0.10 - v.x * side * 0.05);
                let a = self.legs[leg].update(dt, goal);
                // The knees bend when the legs are behind.
                let bent = 1.0 - 0.22 * (-(a.x - 0.05)).clamp(0.0, 1.0) - 0.05;
                let (sa, ca) = a.x.sin_cos();
                let (so, co) = (a.y * side).sin_cos();
                Vec3::new(ca * so, -ca * co, sa) * (long * bent)
            };
            reach(&mut pose.limbs[i], rest, target, k);
        }

        // The bear looks up along the rope and past it.
        let up = 0.18 + 0.12 * (v.y * 0.3).clamp(-1.0, 1.0);
        let look = Quat::from_rotation_y(0.22) * Quat::from_rotation_x(-up);
        pose.head = pose.head.slerp(look, 0.8 * k).normalize();
    }

    /// The places of the paws on the rope, relative to the body joint.
    fn paws(&self, along: Vec3, arms: [bool; 2]) -> [Option<Vec3>; 2] {
        let mut out = [None, None];
        for arm in 0..2 {
            if arms[arm] {
                // The right paw is the higher one at the start.
                let (up, off) = hold(self.climbed, 1 - arm);
                let side = [1.0, -1.0][arm];
                out[arm] =
                    Some(PAST_FACE + along * up + Vec3::new(side * (0.012 + off), 0.0, 0.4 * off));
            }
        }
        out
    }
}

/// How far a direction is ahead and out, from straight down.
fn angles(dir: Vec3) -> Vec2 {
    let d = dir.normalize_or(-Vec3::Y);
    Vec2::new(d.z.clamp(-1.0, 1.0).asin(), d.x.abs().atan2(-d.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bear_shape::{define, Recipe};

    fn rig() -> Rig {
        let parts = define(&Recipe::default());
        Rig::from_points(parts.iter().map(|d| (d.id, d.joint, d.tip))).unwrap()
    }

    fn rest(rig: &Rig) -> Pose {
        Pose {
            body: Affine3A::from_translation(rig.body_joint)
                * Affine3A::from_scale(Vec3::new(1.03, 0.94, 1.03)),
            head: Quat::IDENTITY,
            ears: [Quat::IDENTITY; 2],
            // As from `anim.rs`: a squash of the body, and longer limbs.
            limbs: rig.limb_joint.map(|joint| {
                let long = Mat3::from_diagonal(Vec3::new(1.0, 1.08, 1.0));
                Affine3A::from_mat3_translation(Mat3::from_rotation_x(0.2) * long, joint)
            }),
            hump: Vec3::ZERO,
            ends: [Quat::IDENTITY; 4],
        }
    }

    fn hangs(reel: f32, velocity: Vec3) -> RopeMove {
        RopeMove {
            along: Vec3::Y,
            reel,
            velocity,
            wall: None,
            arms: [true, true],
        }
    }

    #[test]
    fn the_paws_hold_the_rope_beside_the_face() {
        let rig = rig();
        let mut s = RopePose::default();
        let mut pose = rest(&rig);
        for _ in 0..120 {
            pose = rest(&rig);
            s.step(
                Some(hangs(0.0, Vec3::ZERO)),
                Quat::IDENTITY,
                &mut pose,
                &rig,
                1.0 / 60.0,
            );
        }
        for arm in 0..2 {
            let paw = pose.limbs[arm].transform_point3(rig.limb_tip[arm]);
            let off = Vec2::new(paw.x - PAST_FACE.x, paw.z - PAST_FACE.z).length();
            assert!(off < 0.03, "arm {arm} is {off} from the rope at {paw}");
            assert!(paw.y > 0.05, "{paw}");
        }
    }

    #[test]
    fn the_pose_works_for_each_way_of_the_rope() {
        let rig = rig();
        let mut s = RopePose::default();
        for i in 0..3000 {
            let t = i as f32 * 0.37;
            let mut now = hangs(t.sin() * 3.0, Vec3::new(t.cos(), t.sin(), 1.3) * 7.0);
            now.along = Vec3::new((t * 1.7).sin(), t.cos(), (t * 0.9).sin()).normalize();
            now.wall = (i % 7 == 0).then(|| Vec3::new(t.sin(), 0.0, t.cos()).normalize());
            let mut pose = rest(&rig);
            let now = (i % 50 > 9).then_some(now);
            s.step(now, Quat::from_rotation_y(t), &mut pose, &rig, 1.0 / 60.0);
            assert!(pose.limbs.iter().all(|l| l.is_finite()), "step {i}");
        }
    }

    #[test]
    fn nothing_jumps_on_the_way_in_up_the_rope_and_out() {
        let rig = rig();
        let mut s = RopePose::default();
        let mut last: Option<[Vec3; 4]> = None;
        for i in 0..400 {
            let mut pose = rest(&rig);
            let now = match i {
                0..=30 => None,
                31..=300 => Some(hangs(
                    1.1,
                    Vec3::new(0.0, 0.0, 6.0 * (i as f32 * 0.03).sin()),
                )),
                _ => None,
            };
            s.step(now, Quat::IDENTITY, &mut pose, &rig, 1.0 / 60.0);
            let ends = [0, 1, 2, 3].map(|i| pose.limbs[i].transform_point3(rig.limb_tip[i]));
            if let Some(last) = last {
                for limb in 0..4 {
                    let step = ends[limb].distance(last[limb]);
                    assert!(step < 0.06, "step {i}, limb {limb}: {step} m");
                }
            }
            last = Some(ends);
        }
    }
}

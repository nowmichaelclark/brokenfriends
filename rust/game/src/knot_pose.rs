//! The paws of a bear that ties its rope on or unties it (`rope_left.rs`). No
//! Godot types. It comes on top of the other poses: the bear looks down at its
//! belly, and its paws pull at the knot in turns. Without arms, it bends down to
//! the knot with its mouth.

use crate::anim::limb::{roll_between, Limb};
use crate::anim::{Pose, Rig};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Mat3A, Quat, Vec3, Vec3A};
use std::f32::consts::PI;

/// The pose comes and goes in this time, in seconds.
const FADE_IN_S: f32 = 0.16;
const FADE_OUT_S: f32 = 0.28;
/// The knot, relative to the joint of the body.
const KNOT: Vec3 = Vec3::new(-0.01, -0.02, 0.100);
/// Each paw pulls so many times in a second, and so far, in metres.
const PULLS: f32 = 2.2;
const PULL_M: f32 = 0.035;

/// The state of the pose between two steps.
#[derive(Clone, Copy, Debug)]
pub struct KnotPose {
    fade: f32,
    time: f32,
    /// The ends of the arms, relative to their joints. 1 is the rest length.
    ends: [SecondOrder<Vec3>; 2],
    arms: [Limb; 2],
    rolls: [Option<f32>; 2],
}

impl Default for KnotPose {
    fn default() -> KnotPose {
        KnotPose {
            fade: 0.0,
            time: 0.0,
            ends: [SecondOrder::new(6.0, 0.8, 0.2, -Vec3::Y); 2],
            arms: [Limb::default(); 2],
            rolls: [None; 2],
        }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The turn of a part that can have a stretch.
fn turn_of(part: &Affine3A) -> Quat {
    let m = part.matrix3;
    let x = m.x_axis.normalize_or(Vec3A::X);
    let y = (m.y_axis - x * x.dot(m.y_axis)).normalize_or(Vec3A::Y);
    Quat::from_mat3a(&Mat3A::from_cols(x, y, x.cross(y))).normalize()
}

impl KnotPose {
    /// One step. `busy`: the bear works at the knot now. `arms`: the ones it has,
    /// left and right.
    pub fn step(&mut self, busy: bool, arms: [bool; 2], pose: &mut Pose, rig: &Rig, dt: f32) {
        let was = self.fade > 0.0;
        let step = if busy {
            dt / FADE_IN_S
        } else {
            -dt / FADE_OUT_S
        };
        self.fade = (self.fade + step).clamp(0.0, 1.0);
        if !was {
            self.time = 0.0;
            self.rolls = [None; 2];
        }
        self.time += dt;
        let w = smooth(self.fade);
        for i in 0..2 {
            let rest = rig.limb_tip[i];
            let long = rest.length().max(1e-4);
            let base = pose.limbs[i].transform_vector3(rest) / long;
            let theirs = turn_of(&pose.limbs[i]);
            if self.fade <= 0.0 || !arms[i] {
                self.ends[i].follow(dt, base, 30.0);
                self.arms[i].turned(theirs);
                continue;
            }
            let side = [1.0, -1.0][i];
            // One paw pulls out and up, while the other one goes back to the knot.
            let pull = (self.time * PULLS * PI + i as f32 * 0.5 * PI).sin().powi(2);
            let out = Vec3::new(0.5 * side, 0.35, 0.8) * (PULL_M * pull);
            let place = KNOT + Vec3::new(0.016 * side, 0.0, 0.0) + out;
            let goal = ((place - rig.limb_joint[i]) / long).clamp_length(0.5, 1.2);
            let mine = self.ends[i].update(dt, goal);
            let unit = rest / long;
            let dir = base
                .normalize_or(-Vec3::Y)
                .lerp(mine.normalize_or(-Vec3::Y), w)
                .normalize_or(Vec3::Z);
            let (a, b) = (base.length(), mine.length());
            let stretch = (a + (b - a) * w).clamp(0.5, 1.25);
            self.arms[i].follow(side, dir, stretch, dt);
            let turn = self.arms[i].aim(side, unit, dir, dt);
            let turn = roll_between((theirs, turn), unit, dir, w, &mut self.rolls[i]);
            let longer = Mat3::IDENTITY
                + Mat3::from_cols(unit * unit.x, unit * unit.y, unit * unit.z) * (stretch - 1.0);
            pose.limbs[i] = Affine3A::from_mat3_translation(
                Mat3::from_quat(turn) * longer,
                pose.limbs[i].translation.into(),
            );
        }
        if self.fade <= 0.0 {
            return;
        }
        // The head looks at the knot, or its mouth goes to it.
        let tugs = (self.time * PULLS * PI).sin();
        let down = if arms == [false; 2] {
            0.95 - 0.22 * tugs
        } else {
            0.42 + 0.03 * tugs
        };
        pose.head = pose
            .head
            .slerp(Quat::from_rotation_x(down) * pose.head, w)
            .normalize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bear_shape::{define, Recipe};
    use crate::limbs::LimbSet;

    const DT: f32 = 1.0 / 60.0;

    fn rig() -> Rig {
        let parts = define(&Recipe::default());
        Rig::from_points(parts.iter().map(|d| (d.id, d.joint, d.tip))).unwrap()
    }

    fn rest(rig: &Rig, has: LimbSet) -> Pose {
        let body = if has.legs() > 0 {
            Affine3A::from_translation(rig.body_joint)
        } else {
            let lies = Quat::from_rotation_x(1.34);
            let hips = Vec3::new(0.0, 0.065, 0.0);
            Affine3A::from_rotation_translation(lies, hips - lies * rig.hip_pivot)
        };
        Pose {
            body,
            head: Quat::IDENTITY,
            ears: [Quat::IDENTITY; 2],
            limbs: rig.limb_joint.map(Affine3A::from_translation),
            hump: Vec3::ZERO,
            ends: [Quat::IDENTITY; 4],
        }
    }

    fn paw(pose: &Pose, rig: &Rig, arm: usize) -> Vec3 {
        pose.limbs[arm].transform_point3(rig.limb_tip[arm])
    }

    #[test]
    fn the_paws_go_to_the_knot_and_back_and_never_jump() {
        let rig = rig();
        let rest = rest(&rig, LimbSet::ALL);
        let mut knot = KnotPose::default();
        let mut before = [paw(&rest, &rig, 0), paw(&rest, &rig, 1)];
        let mut nearest = [f32::MAX; 2];
        for i in 0..120 {
            let mut pose = rest;
            knot.step(i < 60, [true; 2], &mut pose, &rig, DT);
            for arm in 0..2 {
                let now = paw(&pose, &rig, arm);
                assert!(now.distance(before[arm]) < 0.03, "step {i}, arm {arm}");
                before[arm] = now;
                nearest[arm] = nearest[arm].min(now.distance(KNOT));
            }
        }
        assert!(nearest.iter().all(|n| *n < 0.05), "{nearest:?}");
        assert!(before[0].distance(paw(&rest, &rig, 0)) < 1e-3);
    }
}

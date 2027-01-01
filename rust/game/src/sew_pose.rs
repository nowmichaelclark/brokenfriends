//! The poses of a bear that puts a limb back on. No Godot types. `sew.rs` says
//! what the bear does, and this module moves its body, its limbs and the loose
//! limb.
//!
//! It comes on top of the other poses. The body goes into the stance of the way
//! (`Stance`): on its seat, on its back, or over the limb. The loose limb hops
//! up to its seam and comes nearer with each stitch. A paw pulls the thread,
//! or the mouth does it. In the end, the bear tries the limb: it waves the arm or
//! kicks with the leg.

use crate::anim::limb::{roll_between, Limb};
use crate::anim::{Pose, Rig};
use crate::sew::{gap, stitch, Stance, Way, FIT, PICK, SEWN};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Mat3A, Quat, Vec3, Vec3A};
use std::f32::consts::{PI, TAU};

/// The pose comes and goes in this time, in seconds.
const FADE_IN_S: f32 = 0.30;
const FADE_OUT_S: f32 = 0.38;
/// The hips of a bear on its seat and on its back are so high, in metres.
const SEAT_M: f32 = 0.045;
const BACK_M: f32 = 0.056;
/// The tilt of a bear that lies, in radians.
const LIES: f32 = 1.36;
/// A limb in the paw is so far from its seam, in metres.
const IN_PAW_M: f32 = 0.085;
/// The neck, relative to the joint of the body.
const NECK: Vec3 = Vec3::new(0.0, 0.058, 0.004);
/// The mouth, relative to the neck, in the space of the head.
pub const MOUTH: Vec3 = Vec3::new(0.0, 0.016, 0.086);

/// What the bear does now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SewView {
    pub way: Way,
    /// 0 to 1 through the whole move.
    pub part: f32,
    /// Where the loose limb was at the start, in the world.
    pub from: Affine3A,
}

/// The state of the pose between two steps.
#[derive(Clone, Copy, Debug)]
pub struct SewPose {
    fade: f32,
    last: Option<SewView>,
    /// The tilt, the turn and the roll of the body, in this order.
    body: SecondOrder<Vec3>,
    /// The place of the hips, in the space of the model.
    hips: SecondOrder<Vec3>,
    /// The turn of the head to the side, down, and its tilt.
    look: SecondOrder<Vec3>,
    /// The ends of the limbs, relative to their joints, in the space of the body.
    /// 1 is the rest length.
    ends: [SecondOrder<Vec3>; 4],
    limbs: [Limb; 4],
    rolls: [Option<f32>; 4],
    /// The loose limb, in the space of the model.
    loose: Option<Affine3A>,
    /// The two ends of the thread, in the space of the model.
    thread: Option<[Vec3; 2]>,
}

impl Default for SewPose {
    fn default() -> SewPose {
        SewPose {
            fade: 0.0,
            last: None,
            body: SecondOrder::new(3.2, 0.8, 0.3, Vec3::ZERO),
            hips: SecondOrder::new(3.6, 0.8, 0.3, Vec3::ZERO),
            look: SecondOrder::new(4.0, 0.75, 0.3, Vec3::ZERO),
            ends: [SecondOrder::new(5.0, 0.75, 0.3, -Vec3::Y); 4],
            limbs: [Limb::default(); 4],
            rolls: [None; 4],
            loose: None,
            thread: None,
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

/// The goal of the body: the tilt, the turn and the roll, and the place of the
/// hips.
struct Body {
    lean: Vec3,
    hips: Vec3,
}

/// How a stitch goes: how deep the paw is in it (1: at the seam), and how hard it
/// pulls the thread (1: as far as it goes).
fn work(part: f32) -> (f32, f32) {
    match stitch(part) {
        Some((_, t)) => {
            let pulls = smooth((t - 0.38) / 0.32) * (1.0 - smooth((t - 0.78) / 0.22));
            (1.0 - pulls, pulls)
        }
        None => (smooth((part - PICK) / (FIT - PICK)), 0.0),
    }
}

/// How the bear tries the new limb: 0 to 1 through it, and how much it shows.
fn trial(part: f32) -> (f32, f32) {
    let t = ((part - SEWN) / (1.0 - SEWN)).clamp(0.0, 1.0);
    (t, smooth(t / 0.25) * (1.0 - smooth((t - 0.8) / 0.2)))
}

/// Where the sewn limb points, in the space of the body (`s`: its side).
fn limb_way(way: &Way, part: f32) -> Vec3 {
    let s = [1.0, -1.0][way.limb % 2];
    let arm = way.limb < 2;
    let sewn = match (way.stance, arm) {
        (Stance::Stands | Stance::Hops, _) => Vec3::new(0.50 * s, -0.55, 0.70),
        (Stance::OnItsBack | Stance::Floats, true) => Vec3::new(0.50 * s, 0.05, 0.85),
        (Stance::OnItsBack | Stance::Floats, false) => Vec3::new(0.30 * s, -0.25, 0.92),
        (Stance::Rolls, true) => Vec3::new(0.90 * s, 0.30, 0.15),
        (Stance::Rolls, false) => Vec3::new(0.55 * s, -0.85, 0.05),
        (Stance::Sits, true) => Vec3::new(0.30 * s, -0.72, 0.62),
        (Stance::Sits, false) if way.paw.is_none() => Vec3::new(0.10 * s, 0.05, 1.0),
        (Stance::Sits, false) => Vec3::new(0.22 * s, 0.30, 0.93),
        (Stance::Holds, true) => Vec3::new(0.75 * s, -0.55, 0.10),
        (Stance::Holds, false) => Vec3::new(0.30 * s, -0.90, 0.30),
    };
    let (t, k) = trial(part);
    let tries = if arm {
        // A wave.
        let wave = (t * TAU * 2.0).sin();
        Vec3::new((0.55 + 0.45 * wave) * s, 0.85, 0.25)
    } else {
        // Two kicks.
        let kick = (t * TAU * 2.0).sin();
        Vec3::new(0.25 * s, -0.25 + 0.55 * kick, 0.90)
    };
    sewn.normalize().lerp(tries.normalize(), k).normalize()
}

impl SewPose {
    /// How much of the pose shows (0 to 1).
    pub fn weight(&self) -> f32 {
        smooth(self.fade)
    }

    /// The loose limb, in the space of the model. `None`: it is on, or nobody
    /// sews.
    pub fn loose(&self) -> Option<Affine3A> {
        self.loose
    }

    /// The thread from the seam to the paw or the mouth, in the space of the
    /// model. `None`: there is none.
    pub fn thread(&self) -> Option<[Vec3; 2]> {
        self.thread
    }

    /// One step. `model` is the place of the bear in the world. With no `now`,
    /// the pose goes away by itself.
    pub fn step(
        &mut self,
        now: Option<SewView>,
        model: &Affine3A,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        self.loose = None;
        self.thread = None;
        let was = self.fade > 0.0;
        if now.is_none() && !was {
            self.follow_the_pose(pose, rig, dt);
            return;
        }
        if !was {
            let lean = self.lean_of(pose);
            self.body.reset(lean);
            self.hips.reset(pose.body.transform_point3(rig.hip_pivot));
            self.look.reset(Vec3::ZERO);
            self.rolls = [None; 4];
        }
        let step = match now {
            Some(_) => dt / FADE_IN_S,
            None => -dt / FADE_OUT_S,
        };
        self.fade = (self.fade + step).clamp(0.0, 1.0);
        let Some(m) = now.or(self.last) else {
            return;
        };
        self.last = (self.fade > 0.0).then_some(m);
        self.pose_the_bear(now.is_some(), &m, model, pose, rig, dt);
    }

    /// The tilt, the turn and the roll of a body.
    fn lean_of(&self, pose: &Pose) -> Vec3 {
        let (x, y, z) = turn_of(&pose.body).to_euler(glam::EulerRot::XYZ);
        Vec3::new(x, y, z)
    }

    fn follow_the_pose(&mut self, pose: &Pose, rig: &Rig, dt: f32) {
        for i in 0..4 {
            let rest = rig.limb_tip[i];
            let end = pose.limbs[i].transform_vector3(rest) / rest.length().max(1e-4);
            self.ends[i].follow(dt, end, 30.0);
            self.limbs[i].turned(turn_of(&pose.limbs[i]));
        }
    }

    /// Where the body goes.
    fn body_goal(&self, m: &SewView, base: (Vec3, Vec3)) -> Body {
        let (lean, hips) = base;
        let s = [1.0, -1.0][m.way.limb % 2];
        let arm = m.way.limb < 2;
        let (push, pulls) = work(m.part);
        let busy = smooth((m.part - 0.04) / 0.10) * (1.0 - smooth((m.part - SEWN) / 0.08));
        let (t, k) = trial(m.part);
        // It rocks with each stitch: into the push, and back from the pull.
        let rock = (0.10 * push - 0.16 * pulls) * busy;
        let sways = (t * TAU * 2.0).sin() * k;
        let n = stitch(m.part);
        match m.way.stance {
            Stance::Stands => Body {
                lean: lean + Vec3::new(0.10 * busy + rock, 0.28 * s * busy, 0.10 * s * busy),
                hips: hips + Vec3::new(0.0, -0.012 * busy, 0.0),
            },
            Stance::Hops => {
                // One hop for each stitch, with the pull. It leans over its leg.
                let hop = n.map_or(0.0, |(_, t)| ((t - 0.38) / 0.42).clamp(0.0, 1.0));
                let hop = 0.045 * (hop * PI).sin();
                Body {
                    lean: lean + Vec3::new(0.06 * busy + rock, 0.22 * s * busy, 0.16 * s * busy),
                    hips: hips + Vec3::new(0.0, hop, 0.0),
                }
            }
            Stance::Sits => {
                let tilt = if arm { -0.10 } else { 0.22 };
                Body {
                    lean: Vec3::new(
                        tilt * busy - 0.12 * (1.0 - busy) + 1.3 * rock,
                        0.16 * s * busy,
                        -0.05 * s * busy + 0.06 * sways,
                    ),
                    hips: Vec3::new(hips.x, SEAT_M, hips.z),
                }
            }
            Stance::OnItsBack => Body {
                // Around its own length, away from the seam. At the end it rolls back
                // and gets up from its belly.
                lean: Vec3::new(
                    LIES + 0.18 - 0.5 * rock,
                    -s * (PI - 0.35)
                        * smooth(m.part / 0.24)
                        * (1.0 - smooth((m.part - 0.88) / 0.10))
                        + 0.10 * sways,
                    0.0,
                ),
                hips: Vec3::new(hips.x, BACK_M, hips.z),
            },
            Stance::Rolls => {
                // Over the limb and back, one time for each stitch.
                let over = match n {
                    Some((_, t)) => 0.30 - 0.70 * (t * TAU).cos(),
                    None => 0.35 * busy,
                };
                let most = if arm { 1.05 } else { 1.0 };
                let shakes = n.map_or(0.0, |(_, t)| (t * TAU * 2.0).sin() * 0.10);
                Body {
                    lean: Vec3::new(LIES, -s * most * over * busy + 0.25 * sways, shakes),
                    hips: Vec3::new(hips.x, 0.065 + 0.006 * over.abs(), hips.z),
                }
            }
            Stance::Floats => Body {
                lean: Vec3::new(-1.10 + rock, 0.0, 0.10 * sways),
                // High enough that the work is over the water.
                hips: hips + Vec3::new(0.0, 0.035, 0.0),
            },
            Stance::Holds => Body {
                lean: lean + Vec3::new(0.5 * rock, 0.0, -0.10 * s * pulls * busy),
                hips,
            },
        }
    }

    fn pose_the_bear(
        &mut self,
        on: bool,
        m: &SewView,
        model: &Affine3A,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let w = self.weight();
        let old = *pose;
        let old_body = turn_of(&old.body);
        let limb = m.way.limb;
        let s = [1.0, -1.0][limb % 2];
        let arm = limb < 2;
        let old_hips = old.body.transform_point3(rig.hip_pivot);
        let goal = self.body_goal(m, (self.lean_of(&old), old_hips));

        // The body.
        let (turns, goes) = match m.way.stance {
            Stance::Hops => (5.0, 8.0),
            Stance::Rolls => (3.8, 6.0),
            _ => (3.2, 3.6),
        };
        self.body.tune(turns, 0.8, 0.3);
        self.hips.tune(goes, 0.8, 0.3);
        let lean = self.body.update(dt, goal.lean);
        let hips = self.hips.update(dt, goal.hips);
        let mine = Quat::from_euler(glam::EulerRot::XYZ, lean.x, lean.y, lean.z);
        let body = old_body.slerp(mine, w).normalize();
        let at = old_hips.lerp(hips, w) - body * rig.hip_pivot;
        // The stretch of the pose below goes away with it.
        let plain = Affine3A::from_rotation_translation(body, at);
        let shape = Mat3A::from_quat(old_body.inverse()) * old.body.matrix3;
        let shape = Mat3A::from_cols(
            shape.x_axis.lerp(Vec3A::X, w),
            shape.y_axis.lerp(Vec3A::Y, w),
            shape.z_axis.lerp(Vec3A::Z, w),
        );
        pose.body = plain * Affine3A::from_mat3(shape.into());

        // The limb that goes on, and the seam.
        let joint = rig.limb_joint[limb];
        let long = rig.limb_tip[limb].length().max(1e-4);
        let way = limb_way(&m.way, m.part);
        let out = if arm {
            Vec3::new(s, 0.15, 0.0).normalize()
        } else {
            Vec3::new(0.35 * s, -1.0, 0.15).normalize()
        };
        let apart = (way * 0.75 + out * 0.5).normalize() * IN_PAW_M * gap(m.part);
        self.go(limb, way, 6.0, dt);

        // The helpers.
        let (push, pulls) = work(m.part);
        let busy = if on {
            1.0 - smooth((m.part - SEWN) / 0.06)
        } else {
            0.0
        };
        for i in (0..4).filter(|&i| i != limb) {
            let side = [1.0, -1.0][i % 2];
            let reach = rig.limb_tip[i].length().max(1e-4);
            let to = |place: Vec3| (place - rig.limb_joint[i]) / reach;
            let keeps = old.limbs[i].transform_vector3(rig.limb_tip[i]) / reach;
            let (end, f) = if m.way.paw == Some(i) && busy > 0.0 {
                // At the seam, or back with the thread.
                let seam = joint + out * 0.022 + apart * 0.6 + Vec3::new(0.0, 0.0, 0.030);
                let back = seam + Vec3::new(side * 0.075, if arm { 0.05 } else { 0.085 }, 0.075);
                let first = joint + apart + way * (0.45 * long) + Vec3::new(0.0, 0.0, 0.02);
                let near = first.lerp(seam, push);
                let there = if stitch(m.part).is_some() {
                    seam.lerp(back, pulls)
                } else {
                    near
                };
                (to(there), 7.5)
            } else if m.way.holds == Some(i) && busy > 0.0 {
                let lift = if i >= 2 && !arm {
                    // The foot stamps the leg on.
                    Vec3::new(0.0, 0.035 + 0.055 * pulls, 0.02)
                } else {
                    Vec3::new(-0.35 * s, 0.25, 0.0) * 0.06
                };
                let along = if i >= 2 && arm {
                    0.95
                } else if i >= 2 {
                    0.30
                } else {
                    0.60
                };
                (to(joint + apart + way * (along * long) + lift), 7.0)
            } else {
                match (m.way.stance, i < 2) {
                    (Stance::Sits, false) => {
                        let kick = 0.10 * pulls * busy;
                        (Vec3::new(0.34 * side, 0.02 + kick, 0.94), 4.0)
                    }
                    (Stance::Sits, true) => (Vec3::new(0.55 * side, -0.75, 0.15), 4.0),
                    (Stance::OnItsBack, true) => (Vec3::new(0.85 * side, -0.25, 0.25), 4.0),
                    (Stance::Floats, false) => {
                        let paddle = (m.part * TAU * 5.0 + side).sin() * 0.2;
                        (Vec3::new(0.35 * side, -0.85, 0.30 + paddle), 4.0)
                    }
                    (Stance::Floats, true) => (Vec3::new(0.85 * side, -0.30, 0.2), 4.0),
                    _ => (keeps, 7.0),
                }
            };
            self.go(i, end.clamp_length(0.55, 1.22), f, dt);
        }
        for i in 0..4 {
            let keeps = i != limb
                && match m.way.stance {
                    Stance::Stands | Stance::Hops | Stance::Holds => {
                        m.way.paw != Some(i) && m.way.holds != Some(i)
                    }
                    Stance::Rolls => true,
                    _ => false,
                };
            let plants = m.way.stance == Stance::Stands && i >= 2;
            self.put(i, (keeps, plants), w, &old, pose, rig, dt);
        }

        // The head looks at the seam. Without a paw, it pulls the thread.
        let to_seam = (joint + apart * 0.5 - NECK).normalize_or(Vec3::Z);
        let yaw = to_seam.x.atan2(to_seam.z.max(0.25)).clamp(-0.95, 0.95);
        let down = (-to_seam.y).clamp(-0.2, 1.0) * if arm { 0.75 } else { 0.62 };
        let mouth = m.way.paw.is_none();
        let look = if busy <= 0.0 {
            Vec3::new(0.35 * yaw, if arm { -0.15 } else { 0.25 }, 0.0)
        } else if mouth {
            Vec3::new(
                yaw * (1.1 - 0.9 * pulls),
                down + 0.15 - 0.85 * pulls,
                -0.25 * s * (1.0 - pulls),
            )
        } else {
            Vec3::new(yaw * 0.85, down - 0.10 * pulls, 0.10 * s * pulls)
        };
        if mouth {
            self.look.tune(6.5, 0.75, 0.3);
        } else {
            self.look.tune(4.0, 0.75, 0.3);
        }
        let look = self.look.update(dt, look);
        let turn = Quat::from_rotation_y(look.x)
            * Quat::from_rotation_x(look.y)
            * Quat::from_rotation_z(look.z);
        // A bear on its belly holds its head up to look ahead.
        let turn = if m.way.stance == Stance::Rolls {
            old.head.slerp(turn, 0.6)
        } else {
            turn
        };
        pose.head = old.head.slerp(turn, w).normalize();
        for ear in &mut pose.ears {
            let back = (-self.look.speed().y * 0.03).clamp(-0.4, 0.4);
            *ear *= Quat::from_rotation_x(back * w);
        }

        if !on || m.part >= SEWN {
            return;
        }
        self.loose = Some(self.loose_limb(m, model, pose, apart));
        if stitch(m.part).is_some() {
            let seam = pose.body.transform_point3(joint + out * 0.012);
            let end = match m.way.paw {
                Some(paw) => {
                    (pose.body * pose.limbs[paw]).transform_point3(rig.limb_tip[paw] * 0.97)
                }
                None => pose.body.transform_point3(NECK + pose.head * MOUTH),
            };
            self.thread = Some([seam, end]);
        }
    }

    /// Where the loose limb is: it hops from its place to the paw, and then it
    /// goes with the body.
    fn loose_limb(&self, m: &SewView, model: &Affine3A, pose: &Pose, apart: Vec3) -> Affine3A {
        let limb = &pose.limbs[m.way.limb];
        let (t, turn) = (Vec3::from(limb.translation), turn_of(limb));
        // First it is the wrong way round, and the bear turns it.
        let way = turn * Vec3::NEG_Y;
        let wrong = 2.2 * (1.0 - smooth((m.part - PICK) / (FIT - PICK)));
        let turn = Quat::from_axis_angle(way.normalize_or(Vec3::Y), wrong) * turn;
        let body =
            Affine3A::from_rotation_translation(turn_of(&pose.body), pose.body.translation.into());
        let held = body * Affine3A::from_rotation_translation(turn, t + apart);
        let p = m.part / PICK;
        if p >= 1.0 {
            return held;
        }
        let from = model.inverse() * m.from;
        let (a, b) = (Vec3::from(from.translation), Vec3::from(held.translation));
        let up = turn_of(model).inverse() * Vec3::Y;
        let high = (0.07 + 0.15 * a.distance(b)) * 4.0 * p * (1.0 - p);
        let axis = Vec3::Y.cross(b - a).normalize_or(Vec3::X);
        let spin = Quat::from_axis_angle(axis, TAU * smooth(p));
        let turn = spin * turn_of(&from).slerp(turn_of(&held), smooth(p));
        Affine3A::from_rotation_translation(turn.normalize(), a.lerp(b, p) + up * high)
    }

    /// Moves the spring of the end of a limb. An end that goes to the other side
    /// of its joint goes around it, in front of the body.
    fn go(&mut self, i: usize, goal: Vec3, f: f32, dt: f32) {
        self.ends[i].tune(f, 0.78, 0.2);
        let was = self.ends[i].value();
        let goal = if was.dot(goal) < -0.2 {
            let out = Vec3::new([0.5, -0.5][i % 2], 0.0, 0.7);
            (was.normalize_or_zero() + goal.normalize_or_zero() + out).normalize_or(out)
        } else {
            goal
        };
        let way = self.ends[i].update(dt, goal) - was;
        let most = 30.0 * dt;
        if way.length() > most {
            self.ends[i].follow(dt, was + way.clamp_length_max(most), 30.0);
        }
    }

    /// Puts one limb where its spring is, for the part `w` of the way. `keeps`:
    /// it stays as it is in the pose below. `plants`: its foot stays at its place.
    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        i: usize,
        (keeps, plants): (bool, bool),
        w: f32,
        old: &Pose,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let rest = rig.limb_tip[i];
        let long = rest.length().max(1e-4);
        let side = [1.0, -1.0][i % 2];
        let base = if plants {
            let foot = (old.body * old.limbs[i]).transform_point3(rest);
            (pose.body.inverse().transform_point3(foot) - rig.limb_joint[i]) / long
        } else {
            old.limbs[i].transform_vector3(rest) / long
        };
        let k = if keeps { 0.0 } else { w };
        if keeps {
            self.ends[i].follow(dt, base, 30.0);
            if !plants {
                self.limbs[i].turned(turn_of(&old.limbs[i]));
                return;
            }
        }
        let mine = self.ends[i].value();
        let (a, b) = (base.length(), mine.length());
        let dir = base
            .normalize_or(-Vec3::Y)
            .lerp(mine.normalize_or(-Vec3::Y), k)
            .normalize_or(Vec3::Z);
        let stretch = (a + (b - a) * k).clamp(0.5, 1.25);
        self.limbs[i].follow(side, dir, stretch, dt);
        let unit = rest / long;
        let turn = self.limbs[i].aim(side, unit, dir, dt);
        let theirs = turn_of(&old.limbs[i]);
        let turn = roll_between((theirs, turn), unit, dir, k, &mut self.rolls[i]);
        let longer = Mat3::IDENTITY
            + Mat3::from_cols(unit * unit.x, unit * unit.y, unit * unit.z) * (stretch - 1.0);
        pose.limbs[i] = Affine3A::from_mat3_translation(
            Mat3::from_quat(turn) * longer,
            pose.limbs[i].translation.into(),
        );
        if i >= 2 {
            pose.ends[i] = old.ends[i].slerp(Quat::IDENTITY, k).normalize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bear_shape::{define, Recipe};
    use crate::limbs::LimbSet;
    use crate::sew::{way, Place};

    const DT: f32 = 1.0 / 60.0;

    fn rig() -> Rig {
        let parts = define(&Recipe::default());
        Rig::from_points(parts.iter().map(|d| (d.id, d.joint, d.tip))).unwrap()
    }

    /// A bear that stands, or that lies on its belly without legs.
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

    /// Each limb that can go on, for each set of the other limbs and each place.
    fn all_ways() -> Vec<(LimbSet, Way)> {
        let mut out = Vec::new();
        for bits in 0..16 {
            let has = (0..4).fold(LimbSet::ALL, |s, i| s.with(i, bits & (1 << i) != 0));
            for limb in (0..4).filter(|&i| !has.has(i)) {
                for place in [Place::Ground, Place::Water, Place::Wall, Place::Rope] {
                    out.push((has, way(limb, has, place)));
                }
            }
        }
        out
    }

    struct Step {
        part: f32,
        pose: Pose,
        loose: Option<Affine3A>,
        thread: Option<[Vec3; 2]>,
    }

    fn play(has: LimbSet, way: Way) -> Vec<Step> {
        let rig = rig();
        let mut s = SewPose::default();
        let model = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(0.7),
            Vec3::new(3.0, 1.0, -2.0),
        );
        let on_ground = Affine3A::from_translation(Vec3::new(0.3, 0.03, 0.2));
        let from = model * on_ground;
        let mut out = Vec::new();
        for _ in 0..10 {
            s.step(None, &model, &mut rest(&rig, has), &rig, DT);
        }
        let steps = (way.seconds() / DT) as i32;
        for i in 0..steps + 40 {
            let part = i as f32 / steps as f32;
            let has = if part >= SEWN {
                has.with(way.limb, true)
            } else {
                has
            };
            let mut pose = rest(&rig, has);
            let view = SewView { way, part, from };
            s.step((i < steps).then_some(view), &model, &mut pose, &rig, DT);
            out.push(Step {
                part,
                pose,
                loose: s.loose(),
                thread: s.thread(),
            });
        }
        out
    }

    #[test]
    fn the_loose_limb_goes_to_its_seam_and_never_jumps() {
        let rig = rig();
        for (has, way) in all_ways() {
            let steps = play(has, way);
            let first = steps[0].loose.unwrap().translation;
            assert!(first.distance(Vec3A::new(0.3, 0.03, 0.2)) < 0.02);
            let mut last: Option<Vec3A> = None;
            for s in &steps {
                let limb = s.pose.body * s.pose.limbs[way.limb];
                let now = s.loose.unwrap_or(limb);
                let tip = now.transform_point3a(rig.limb_tip[way.limb].into());
                let at = now.translation;
                if let Some(was) = last {
                    // 4 m/s at most.
                    let went = was.distance(at);
                    assert!(went < 0.067, "{has:?} {way:?} {}: {went}", s.part);
                }
                last = Some(at);
                assert!(tip.is_finite());
                assert_eq!(s.loose.is_some(), s.part < SEWN);
                if s.part >= PICK && s.part < SEWN {
                    let off = at.distance(limb.translation);
                    assert!((off - IN_PAW_M * gap(s.part)).abs() < 0.03, "{way:?} {off}");
                }
            }
        }
    }

    #[test]
    fn the_paw_or_the_mouth_pulls_the_thread() {
        for (has, way) in all_ways() {
            let steps = play(has, way);
            let long: Vec<f32> = steps
                .iter()
                .filter_map(|s| s.thread)
                .map(|[a, b]| a.distance(b))
                .collect();
            assert!(long.len() > 40, "{way:?}");
            let most = long.iter().copied().fold(0.0, f32::max);
            let least = long.iter().copied().fold(1.0, f32::min);
            // In at the seam and out again. The mouth does not get so near.
            let near = if way.paw.is_some() { 0.07 } else { 0.14 };
            assert!(least < near, "{} {has:?}: {least}", way.name());
            assert!(
                (least + 0.02..0.22).contains(&most),
                "{} {most}",
                way.name()
            );
        }
    }

    #[test]
    fn the_body_turns_softly_and_stays_over_the_ground() {
        for (has, way) in all_ways() {
            if matches!(way.stance, Stance::Floats | Stance::Holds) {
                continue;
            }
            let steps = play(has, way);
            for pair in steps.windows(2) {
                let (a, b) = (turn_of(&pair[0].pose.body), turn_of(&pair[1].pose.body));
                let turn = a.angle_between(b) / DT;
                assert!(turn < 16.0, "{} {}: {turn}", way.name(), pair[1].part);
                let hips = pair[1].pose.body.transform_point3(rig().hip_pivot);
                assert!((0.03..0.30).contains(&hips.y), "{} {hips}", way.name());
            }
        }
    }
}

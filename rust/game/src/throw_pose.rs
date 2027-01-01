//! The bear throws the stake of its rope, yanks it out of the rock, catches
//! it, and swings it up for the next throw. No Godot types (`plan/rope.md`).
//!
//! It comes on top of the pose of `anim.rs` and of `rope_pose.rs`. The body
//! turns into the throw and rocks back from the yank. On the ground the feet
//! stay where they are; in the air the legs swing against the body. The arm
//! that throws goes round on one circle: down, back, up, over, and on to the
//! target. A catch puts the paw on that circle again, so the next throw
//! starts with the speed of the catch.

use crate::anim::limb::{roll_between, Limb};
use crate::anim::{Pose, Rig};
use crate::rope_throw::{Act, ThrowView};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3, Vec3A};
use std::f32::consts::TAU;

/// The time that the whole move takes to go away, in seconds.
const FADE_OUT_S: f32 = 0.28;
/// The arm is ready to throw at this angle from the target, up and back.
const COCKED: f32 = 2.45;
/// The part of the wind-up where the arm is up and back.
const READY_AT: f32 = 0.6;
/// A bear that swings the spike around has its arm up for this part of the
/// wind-up. Then it throws.
const SWINGS_UNTIL: f32 = 0.78;
/// Each paw takes a new hold after this much rope, in metres.
const HAUL_M: f32 = 0.55;
/// The bear stops to haul and holds a paw out at this part of the way back.
const REACHES_AT: f32 = 0.86;
/// How far the body turns away from the target, and then into the throw.
const TURN_AWAY: f32 = 1.0;
const TURN_INTO: f32 = 0.75;
/// The follow-through runs on for this time into the flight of the stake,
/// and the pull into its way back, in seconds.
const GOES_ON_S: f32 = 0.18;
const PULLS_ON_S: f32 = 0.09;
/// With one arm, the body does more: all its moves are larger by this.
const ONE_ARM: f32 = 1.35;
/// The place that both paws pull the rope from, relative to the body joint.
const CHEST: Vec3 = Vec3::new(0.0, 0.0, 0.085);

/// The state of the pose between two steps.
#[derive(Clone, Copy, Debug)]
pub struct ThrowPose {
    /// How much of the pose shows (0 to 1).
    fade: f32,
    last: Option<ThrowView>,
    /// The time in this stage, in seconds.
    age: f32,
    /// The arm that throws: 0 is left, 1 is right.
    arm: usize,
    /// The angle of that arm on the circle: 0 points at the target, a half
    /// turn is away from it, and it gets less on the way of the throw.
    round: SecondOrder<f32>,
    /// Where the arm came onto the circle, and how far beside it.
    from: f32,
    beside: Vec3,
    /// The lean ahead, the turn and the roll of the body.
    body: SecondOrder<Vec3>,
    /// How much longer the body is, and thinner by half of that.
    swell: SecondOrder<f32>,
    /// How far the body moves, in metres.
    shift: SecondOrder<Vec3>,
    /// The ends of the limbs, relative to their joints, in the space of the
    /// body. 1 is the rest length of the limb.
    ends: [SecondOrder<Vec3>; 4],
    limbs: [Limb; 4],
    /// How far each limb rolls from the pose below, in radians.
    rolls: [Option<f32>; 4],
    /// The turn of the head to the side, and down.
    look: SecondOrder<Vec2>,
    /// The first step of a throw or a yank.
    starts: bool,
    /// How much the ground (or a wall) holds the legs.
    stands: f32,
    /// The stake in the paw: its place and the way of its point.
    stake: Option<(Vec3, Vec3)>,
}

impl Default for ThrowPose {
    fn default() -> ThrowPose {
        ThrowPose {
            fade: 0.0,
            last: None,
            age: 0.0,
            arm: 1,
            round: SecondOrder::new(3.0, 0.75, 1.0, 0.0),
            from: 0.0,
            beside: Vec3::ZERO,
            body: SecondOrder::new(5.0, 0.7, 0.5, Vec3::ZERO),
            swell: SecondOrder::new(7.0, 0.5, 0.0, 0.0),
            shift: SecondOrder::new(5.0, 0.6, 0.0, Vec3::ZERO),
            ends: [SecondOrder::new(5.0, 0.7, 0.5, -Vec3::Y); 4],
            limbs: [Limb::default(); 4],
            rolls: [None; 4],
            look: SecondOrder::new(5.0, 0.8, 0.5, Vec2::ZERO),
            starts: false,
            stands: 1.0,
            stake: None,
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
    Quat::from_mat3a(&glam::Mat3A::from_cols(x, y, x.cross(y))).normalize()
}

/// The circle of the arm that throws: `d` points at the target, and the
/// second direction is up, back and out from it.
fn circle(d: Vec3, side: f32) -> Vec3 {
    let up = Vec3::new(0.45 * side, 1.0, -0.6);
    (up - d * up.dot(d)).normalize_or(Vec3::X * side)
}

/// The arm goes past the body and the head, not through them.
fn beside_the_body(dir: Vec3, side: f32) -> Vec3 {
    let out = 0.24 - 0.85 * smooth(dir.z / 0.7);
    let x = (dir.x * side).max(out) * side;
    Vec3::new(x, dir.y, dir.z).normalize_or(Vec3::X * side)
}

/// The part of the wind-up where the arm goes into the throw.
fn ready_at(m: &ThrowView) -> f32 {
    if m.heavy {
        SWINGS_UNTIL
    } else {
        READY_AT
    }
}

/// Where a paw is that hauls the rope in, relative to the chest. `d` is the way
/// to the spike. The paws take turns: one pulls down past the hip while the
/// other one goes up for the next hold.
fn haul(d: Vec3, hauled: f32, arm: usize) -> Vec3 {
    let s = [1.0, -1.0][arm];
    let u = (hauled / (2.0 * HAUL_M) + 0.5 * arm as f32).rem_euclid(1.0);
    let high = d * 0.16 + Vec3::new(0.02 * s, 0.0, 0.0);
    let low = Vec3::new(0.09 * s, -0.10, 0.03);
    if u < 0.5 {
        high.lerp(low, smooth(2.0 * u))
    } else {
        // The empty paw goes up a little farther out.
        let t = smooth(2.0 * u - 1.0);
        let out = Vec3::new(0.06 * s, 0.0, 0.03) * (t * std::f32::consts::PI).sin();
        low.lerp(high, t) + out
    }
}

impl ThrowPose {
    /// How much of the pose shows (0 to 1).
    pub fn weight(&self) -> f32 {
        smooth(self.fade)
    }

    /// The stake in the paw, in the space of the model: the place of the paw
    /// and the way that the point of the stake looks. `None`: no paw has it.
    pub fn stake_in_paw(&self) -> Option<(Vec3, Vec3)> {
        self.stake
    }

    /// The arm that throws and catches: 0 is left, 1 is right.
    pub fn arm(&self) -> usize {
        self.arm
    }

    /// One step. `model` is the place of the bear in the world. `now` is
    /// `None` when there is no throw: the pose goes away by itself.
    pub fn step(
        &mut self,
        now: Option<ThrowView>,
        model: &Affine3A,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        self.stake = None;
        let was = self.fade > 0.0;
        if now.is_none() && !was {
            self.follow_the_pose(pose, rig, dt);
            return;
        }
        if !was {
            self.start();
        }
        self.age += dt;
        if let Some(m) = now {
            let stage = self.last.map(|l| l.act);
            if !was || stage != Some(m.act) {
                self.age = 0.0;
            }
            self.arm = m.arm.min(1);
        }
        let step = if now.is_some() {
            dt / 0.06
        } else {
            -dt / FADE_OUT_S
        };
        self.fade = (self.fade + step).clamp(0.0, 1.0);
        let before = self.last;
        let Some(m) = now.or(self.last) else {
            return;
        };
        let fresh = now.is_some() && before.is_none_or(|b| !was || b.act != m.act);
        self.last = Some(m);
        self.pose_the_bear(now.is_some(), fresh, &m, model, pose, rig, dt);
        if self.fade <= 0.0 {
            self.last = None;
        }
    }

    fn start(&mut self) {
        self.body.reset(Vec3::ZERO);
        self.shift.reset(Vec3::ZERO);
        self.swell.reset(0.0);
        self.look.reset(Vec2::ZERO);
        self.rolls = [None; 4];
        self.last = None;
        self.starts = true;
    }

    /// Off the throw, the springs of the limbs go with the pose. So a throw
    /// starts at the place and with the speed that each limb has.
    fn follow_the_pose(&mut self, pose: &Pose, rig: &Rig, dt: f32) {
        for i in 0..4 {
            let rest = rig.limb_tip[i];
            let end = pose.limbs[i].transform_vector3(rest) / rest.length().max(1e-4);
            self.ends[i].follow(dt, end, 30.0);
            self.limbs[i].turned(turn_of(&pose.limbs[i]));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pose_the_bear(
        &mut self,
        on: bool,
        fresh: bool,
        m: &ThrowView,
        model: &Affine3A,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let w = self.weight();
        let to_model = turn_of(model).inverse();
        let side = [1.0, -1.0][self.arm];
        let one_arm = !(m.arms[0] && m.arms[1]);
        let big = if one_arm { ONE_ARM } else { 1.0 };
        let old = *pose;
        let old_body = turn_of(&old.body);
        let stands = if m.air { 0.0 } else { 1.0 };
        if self.starts {
            self.stands = stands;
            self.starts = false;
        }
        self.stands += (stands - self.stands) * (1.0 - (-dt / 0.05).exp());

        // The way to the target, in the space of the model.
        let heart = Vec3::from(old.body.translation);
        let there = to_model * (m.target - model.transform_point3(heart));
        let there = there.normalize_or(Vec3::Z);
        let turn = there.x.atan2(there.z.max(0.15 * there.x.abs()));
        let turn = (turn * Vec2::new(there.x, there.z).length().min(1.0)).clamp(-1.25, 1.25);
        let up = there.y.clamp(-1.0, 1.0);
        let fall = (-(m.velocity.y) / 5.0).clamp(-1.0, 1.0);

        self.body_goal(on, fresh, m, (side, big, turn, up), dt);
        let b = self.body.value() * w;
        let s = self.shift.value() * w;
        // An upside-down bear comes upright for the throw.
        let upright = Quat::IDENTITY.slerp(old_body.inverse(), 0.75 * w * (1.0 - self.stands));
        let by =
            Quat::from_rotation_y(b.y) * Quat::from_rotation_x(b.x) * Quat::from_rotation_z(b.z);
        let pivot = rig.hip_pivot * self.stands;
        let around = heart + old_body * pivot;
        let by = by * upright;
        pose.body = Affine3A::from_rotation_translation(by, around + s - by * around) * old.body;
        let long = self.swell.value().clamp(-0.2, 0.2) * w;
        let shape = Vec3::new(1.0 - 0.5 * long, 1.0 + long, 1.0 - 0.5 * long);
        let from = Affine3A::from_translation(pivot);
        pose.body = pose.body * from * Affine3A::from_scale(shape) * from.inverse();
        let body = turn_of(&pose.body);
        let to_body = body.inverse();

        // The arms.
        let d = to_body * there;
        self.arms(on, fresh, m, (side, one_arm, d), &old, rig, dt);
        self.legs(on, m, (side, big, fall), &old, pose, rig, dt);
        for i in 0..4 {
            let k = if i < 2 && m.wall && i != self.arm {
                0.0
            } else {
                w
            };
            self.put(i, k, old_body, body, &old, pose, rig, dt);
        }

        // The head looks at the target, or at the stake that comes back.
        let at = if matches!(m.act, Act::Back | Act::Catch) {
            to_model * (m.stake - model.transform_point3(heart))
        } else {
            there
        };
        let at = (to_body * at).normalize_or(Vec3::Z);
        let look = Vec2::new(
            at.x.atan2(at.z.max(0.2)).clamp(-1.0, 1.0),
            (-at.y).clamp(-0.75, 0.6),
        );
        let look = self.look.update(dt, look);
        let look = Quat::from_rotation_y(look.x) * Quat::from_rotation_x(look.y);
        pose.head = old.head.slerp(look, 0.9 * w).normalize();
        // The ears are late.
        let late = self.body.speed();
        for (ear, lie) in pose.ears.iter_mut().enumerate() {
            let out = [1.0, -1.0][ear];
            let back = (-late.x * 0.045 + late.y * out * 0.03).clamp(-0.5, 0.5);
            *lie *= Quat::from_rotation_x(back * w);
        }

        let has = if on {
            matches!(m.act, Act::Wind | Act::Catch)
        } else {
            matches!(m.act, Act::Back | Act::Catch) && self.fade > 0.35
        };
        if has && m.arms[self.arm] {
            let limb = pose.body * pose.limbs[self.arm];
            let rest = rig.limb_tip[self.arm];
            let paw = limb.transform_point3(rest * 0.92);
            let along = limb.transform_vector3(rest).normalize_or(-Vec3::Y);
            // On the circle the stake goes with the arm. Then it points at
            // the target, as a spear does.
            let aims = if m.act == Act::Wind {
                if m.heavy {
                    0.0
                } else {
                    smooth((m.part - 0.4) / 0.35)
                }
            } else {
                0.0
            };
            let turn = Quat::IDENTITY.slerp(Quat::from_rotation_arc(along, there), aims);
            self.stake = Some((paw, turn * along));
        }
    }

    /// The lean, the turn, the roll and the way of the body.
    fn body_goal(
        &mut self,
        on: bool,
        fresh: bool,
        m: &ThrowView,
        (side, big, turn, up): (f32, f32, f32, f32),
        dt: f32,
    ) {
        let level = (1.0 - up * up).max(0.0).sqrt();
        let p = m.part;
        let quick = |part: f32| (part / m.seconds.max(0.05)).clamp(3.0, 11.0);
        let (goal, shift, f, zeta) = if !on {
            (Vec3::ZERO, Vec3::ZERO, 3.0, 0.8)
        } else {
            match m.act {
                // The body goes round a little with the spike.
                Act::Wind if m.heavy && p < SWINGS_UNTIL - 0.08 => (
                    Vec3::new(
                        -0.12 - 0.15 * up.max(0.0) + 0.09 * m.spin.cos(),
                        turn * 0.8 + side * (0.45 + 0.10 * m.spin.sin()),
                        side * (0.12 + 0.05 * m.spin.sin()),
                    ) * Vec3::new(big, 1.0, big),
                    Vec3::new(0.0, -0.016 + 0.008 * m.spin.sin(), -0.012) * big,
                    4.5,
                    0.8,
                ),
                // Hand over hand: the body leans back and rocks with each pull.
                Act::Back if m.heavy && p < REACHES_AT => {
                    let pull = (m.hauled / HAUL_M * std::f32::consts::TAU).sin();
                    (
                        Vec3::new(
                            (-0.26 - 0.10 * self.stands) * big + 0.08 * pull,
                            turn * 0.8 + 0.16 * (m.hauled / HAUL_M * std::f32::consts::PI).sin(),
                            0.0,
                        ),
                        Vec3::new(0.0, -0.014 - 0.008 * pull, -0.02) * big,
                        5.0,
                        0.75,
                    )
                }
                Act::Wind if p < ready_at(m) - 0.08 => (
                    Vec3::new(
                        -0.22 - 0.2 * up.max(0.0),
                        turn * 0.7 + side * TURN_AWAY,
                        side * 0.16,
                    ) * Vec3::new(big, 1.0, big),
                    Vec3::new(0.0, -0.022, -0.02) * big,
                    quick(1.1),
                    0.85,
                ),
                Act::Wind => (
                    Vec3::new(
                        0.75 * level - 0.12 * up,
                        turn - side * TURN_INTO,
                        -side * 0.2,
                    ) * Vec3::new(big, 1.0, big),
                    Vec3::new(0.0, 0.02 * up.max(0.0) - 0.01, 0.03 * level) * big,
                    quick(1.0),
                    0.7,
                ),
                Act::Fly => {
                    let k = 1.0 - smooth((self.age - GOES_ON_S + 0.03) / 0.3);
                    (
                        Vec3::new(
                            (0.8 * level - 0.1 * up) * k * big,
                            turn * (0.5 + 0.5 * k) - side * 1.3 * TURN_INTO * k,
                            -side * 0.24 * k,
                        ),
                        Vec3::new(0.0, -0.018 * k, 0.03 * level * k),
                        4.2,
                        0.7,
                    )
                }
                // First the bear reaches up along the rope, then it pulls.
                Act::Yank if p < 0.17 => (
                    Vec3::new(0.2 * level + 0.05, turn * 0.7, 0.0),
                    Vec3::new(0.0, 0.02 * up, 0.015),
                    quick(1.0),
                    0.8,
                ),
                Act::Yank => (
                    Vec3::new(
                        -0.50 * big - 0.22 * self.stands,
                        turn * 0.7,
                        if big > 1.0 { side * 0.35 } else { 0.0 },
                    ),
                    Vec3::new(0.0, -0.02 - 0.012 * self.stands, -0.035) * big,
                    quick(1.1),
                    0.65,
                ),
                Act::Catch => (
                    Vec3::new(0.10, turn * 0.5 - side * 0.1, side * 0.08),
                    Vec3::new(0.0, -0.012, -0.01),
                    4.5,
                    0.6,
                ),
                Act::Back if self.age < PULLS_ON_S => (
                    Vec3::new(-0.55 * big - 0.15 * self.stands, turn * 0.7, 0.0),
                    Vec3::new(0.0, -0.03, -0.04),
                    7.0,
                    0.75,
                ),
                Act::Back => (
                    Vec3::new(
                        -0.3 + 0.35 * smooth(p),
                        turn * 0.5 - side * 0.35 * smooth(p),
                        0.0,
                    ),
                    Vec3::ZERO,
                    3.6,
                    0.7,
                ),
            }
        };
        // It gets short before a move, and long in it.
        let swell = match m.act {
            _ if !on => 0.0,
            Act::Wind if p < ready_at(m) - 0.08 => -0.08,
            Act::Wind => 0.16,
            Act::Fly if self.age < 0.06 => 0.10,
            Act::Fly if self.age < GOES_ON_S => -0.07,
            Act::Fly => 0.0,
            Act::Yank if p < 0.17 => 0.16,
            Act::Yank => -0.17,
            Act::Back if self.age < PULLS_ON_S => -0.14,
            Act::Back => 0.05,
            Act::Catch => -0.10,
        };
        self.swell.update(dt, swell);
        if fresh && m.act == Act::Catch {
            // The catch pushes the bear, and its shoulder goes back with it.
            self.body
                .kick(Vec3::new(-2.5, side * 6.0, side * 1.5) * big);
        }
        self.body.tune(f, zeta, 0.0);
        let was = self.body.value();
        let way = self.body.update(dt, goal) - was;
        let most = 21.0 * dt;
        if way.length() > most {
            self.body.follow(dt, was + way.clamp_length_max(most), 21.0);
        }
        self.shift.tune(f, zeta, 0.0);
        self.shift.update(dt, shift);
    }

    /// Moves the ends of the arms.
    #[allow(clippy::too_many_arguments)]
    fn arms(
        &mut self,
        on: bool,
        fresh: bool,
        m: &ThrowView,
        (side, one_arm, d): (f32, bool, Vec3),
        old: &Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let arm = self.arm;
        let other = 1 - arm;
        let p = m.part;
        let u = circle(d, side);
        let spins = on && m.heavy && m.act == Act::Wind;
        let on_circle = on && !spins && matches!(m.act, Act::Wind | Act::Fly);
        if on_circle && fresh && m.act == Act::Wind {
            let a = self.ends[arm].value().normalize_or(-Vec3::Y);
            let v = self.ends[arm].speed();
            let mut at = a.dot(u).atan2(a.dot(d));
            // The arm goes down, back and up. An arm that is up in front
            // already goes straight back over the shoulder.
            if at < 0.0 || (m.chain && at < 1.2) {
                at += TAU;
            }
            self.from = at;
            self.beside = a - d * at.cos() - u * at.sin();
            self.round.reset(at);
            self.round.kick(v.dot(u * at.cos() - d * at.sin()));
        }
        if on_circle {
            let at = if m.act == Act::Wind {
                let goal = if m.chain {
                    // One motion with no stop.
                    self.from * (1.0 - p.powf(1.35))
                } else if p < READY_AT {
                    self.from + (COCKED - self.from) * smooth(p / READY_AT)
                } else {
                    let t = (p - READY_AT) / (1.0 - READY_AT);
                    COCKED * (1.0 - t.powf(1.7))
                };
                self.round.follow(dt, goal, 60.0);
                goal
            } else if m.heavy && fresh {
                // The arm comes out of the swing: it is on the way to the target.
                let a = self.ends[arm].value().normalize_or(d);
                let at = a.dot(u).atan2(a.dot(d)).clamp(-0.5, 1.2);
                self.beside = a - d * at.cos() - u * at.sin();
                self.round.reset(at);
                self.round.kick(-9.0);
                at
            } else if self.age < GOES_ON_S {
                self.round.tune(3.4, 0.7, 0.0);
                self.round.update(dt, -1.75)
            } else {
                self.round.tune(2.0, 0.8, 0.0);
                self.round.update(dt, -0.12)
            };
            let long = match m.act {
                Act::Wind => 0.95 + 0.2 * smooth((p - READY_AT) / 0.3),
                _ => 1.0 + 0.15 * (1.0 - smooth(self.age / 0.2)),
            };
            self.beside *= (-dt / 0.05).exp();
            let dir = d * at.cos() + u * at.sin() + self.beside;
            let dir = beside_the_body(dir.normalize_or(d), side);
            let now = self.ends[arm].value().length();
            let long = now + (long - now) * (1.0 - (-dt / 0.03).exp());
            // A target behind the bear can turn the circle over: the arm goes
            // there fast, and does not jump.
            let was = self.ends[arm].value();
            let way = (dir * long - was).clamp_length_max(36.0 * dt);
            self.ends[arm].follow(dt, was + way, 90.0);
        }

        // The places of the paws in the other moves, relative to the body.
        let long = |arm: usize| rig.limb_tip[arm].length().max(1e-4);
        let at_the_place = |arm: usize, place: Vec3| (place - rig.limb_joint[arm]) / long(arm);
        let quick = |part: f32| (part / m.seconds.max(0.05)).clamp(3.5, 13.0);
        let out = -side;
        let mut go = |arm: usize, goal: Vec3, f: f32, zeta: f32| {
            let goal = goal.clamp_length(0.6, 1.22);
            self.ends[arm].tune(f, zeta, 0.0);
            // An arm that goes to the other side of its shoulder goes around
            // it, in front of the body, and not through it.
            let was = self.ends[arm].value();
            let goal = if was.dot(goal) < -0.2 {
                let out = Vec3::new([0.5, -0.5][arm], 0.1, 0.6);
                (was.normalize_or_zero() + goal.normalize_or_zero() + out).normalize_or(out)
            } else {
                goal
            };
            let way = self.ends[arm].update(dt, goal) - was;
            let most = 36.0 * dt;
            if way.length() > most {
                self.ends[arm].follow(dt, was + way.clamp_length_max(most), 36.0);
            }
        };
        if !on {
            for arm in 0..2 {
                let rest = rig.limb_tip[arm];
                go(
                    arm,
                    old.limbs[arm].transform_vector3(rest) / long(arm),
                    5.0,
                    0.8,
                );
            }
            return;
        }
        match m.act {
            Act::Wind if m.heavy => {
                if p < SWINGS_UNTIL {
                    // The arm is up beside the head, and the paw goes round
                    // ahead of the spike.
                    let lead = m.spin - 0.9;
                    let round = d * lead.cos() + u * lead.sin();
                    let hub = Vec3::new(0.62 * side, 0.62, 0.30) + d * 0.15;
                    go(arm, hub + round * 0.26, 9.0, 0.8);
                    // The other paw holds the rest of the rope in front.
                    let hold = CHEST + Vec3::new(0.05 * out, -0.03, 0.03);
                    let aim = at_the_place(other, hold).lerp(d * 1.05, smooth(p / 0.6 - 0.4));
                    go(other, aim, 4.0, 0.8);
                } else {
                    // Over the shoulder and out along the way of the spike.
                    go(arm, d * 1.18, 10.0, 0.75);
                    go(other, Vec3::new(0.75 * out, -0.5, -0.35), 5.0, 0.7);
                }
            }
            Act::Back if m.heavy && p < REACHES_AT => {
                for arm in 0..2 {
                    let place = CHEST + haul(d, m.hauled, arm);
                    go(arm, at_the_place(arm, place), 8.0, 0.8);
                }
            }
            Act::Wind if p < READY_AT => {
                // The other arm points at the target.
                let aim = d + Vec3::new(0.25 * out, 0.1, 0.0);
                go(other, aim.normalize_or(d) * 1.1, quick(1.1), 0.8);
            }
            Act::Wind => {
                go(other, Vec3::new(0.75 * out, -0.5, -0.35), quick(1.1), 0.7);
            }
            Act::Fly => {
                let hold = at_the_place(other, CHEST + Vec3::new(0.0, 0.04, 0.02));
                let goal = if self.age < GOES_ON_S {
                    Vec3::new(0.8 * out, -0.25, -0.55)
                } else {
                    hold
                };
                go(other, goal, 4.0, 0.7);
            }
            Act::Yank => {
                for arm in 0..2 {
                    let s = [1.0, -1.0][arm];
                    let (goal, f) = if p < 0.17 {
                        let high = if arm == self_arm(side) { 0.17 } else { 0.11 };
                        (CHEST + d * high + Vec3::X * (0.02 * s), quick(1.6))
                    } else {
                        // Down and past the hip.
                        let pull = Vec3::new(0.09 * s, -0.10, 0.045) - d * 0.03;
                        let one = if one_arm {
                            Vec3::new(0.0, -0.02, -0.05)
                        } else {
                            Vec3::ZERO
                        };
                        (CHEST + pull + one, quick(1.25))
                    };
                    go(arm, at_the_place(arm, goal), f, 0.75);
                }
            }
            Act::Catch => {
                // The stake pulls the paw along, down past the hip.
                let along = Vec3::new(0.35 * side, -0.75, 0.55).lerp(d, 0.35 * (1.0 - p));
                go(arm, along.normalize_or(d) * 0.98, 6.5, 0.7);
                go(other, Vec3::new(0.8 * out, -0.1, 0.35), 4.0, 0.6);
            }
            Act::Back if self.age < PULLS_ON_S => {
                // The pull runs on: both paws are down past the hips.
                for arm in 0..2 {
                    let s = [1.0, -1.0][arm];
                    let low = CHEST + Vec3::new(0.11 * s, -0.11, 0.0);
                    go(arm, at_the_place(arm, low), 7.0, 0.75);
                }
            }
            Act::Back => {
                // The paw goes out to meet the stake, and gives in with it.
                let long = 1.2 - 0.25 * smooth((p - 0.75) / 0.25);
                let meet = (d + Vec3::new(0.2 * side, 0.0, 0.1)).normalize_or(d);
                go(arm, meet * long, quick(1.3).max(5.0), 0.75);
                go(other, Vec3::new(0.9 * out, 0.15, 0.1), 4.0, 0.6);
            }
        }
    }

    /// Moves the ends of the legs. On the ground, the feet stay.
    #[allow(clippy::too_many_arguments)]
    fn legs(
        &mut self,
        on: bool,
        m: &ThrowView,
        (side, big, fall): (f32, f32, f32),
        old: &Pose,
        pose: &Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let into = pose.body.inverse();
        for leg in 0..2 {
            let i = leg + 2;
            let rest = rig.limb_tip[i];
            let long = rest.length().max(1e-4);
            let out = [1.0, -1.0][leg];
            // The leg on the side of the arm that throws.
            let same = out == side;
            let foot = (old.body * old.limbs[i]).transform_point3(rest);
            let ground = (into.transform_point3(foot) - rig.limb_joint[i]) / long;
            let ahead = |a: f32, o: f32, l: f32| {
                Vec3::new(o * out, -(1.0 - o * o).max(0.0).sqrt() * a.cos(), a.sin()) * l
            };
            // A fall lifts the legs, out and up.
            let falls = 0.22 * fall.max(0.0);
            let now = self.ends[i].value();
            let high = now.y > 0.3 || now.z.atan2(-now.y) > 0.9;
            let (goal, f) = if !on {
                (old.limbs[i].transform_vector3(rest) / long, 4.0)
            } else {
                match m.act {
                    // The legs hang and kick against the pull.
                    Act::Back if m.heavy => {
                        let kick = 0.25 * (m.hauled / HAUL_M * std::f32::consts::PI).sin();
                        (ahead(0.45 + out * kick + falls, 0.2 + falls, 0.95), 4.0)
                    }
                    Act::Wind if m.part < ready_at(m) => (
                        if same {
                            ahead(-0.75 * big, 0.2, 0.95)
                        } else {
                            ahead(1.15, 0.15, 0.8)
                        },
                        5.8,
                    ),
                    Act::Wind => (
                        if same {
                            ahead(0.75, 0.15, 0.85)
                        } else {
                            ahead(-0.65 * big, 0.25, 1.1)
                        },
                        5.8,
                    ),
                    Act::Fly if self.age < GOES_ON_S => (
                        if same {
                            ahead(1.15 * big.min(1.2), 0.15, 0.85)
                        } else {
                            ahead(-0.95, 0.25, 1.12)
                        },
                        5.0,
                    ),
                    Act::Fly => (
                        if same {
                            ahead(0.45, 0.2, 0.9)
                        } else {
                            ahead(-0.35, 0.25, 1.05)
                        },
                        3.0,
                    ),
                    // A leg that is high in a swing goes on into the tuck.
                    Act::Yank if m.part < 0.17 && !high => (ahead(-0.35, 0.15, 1.12), 8.0),
                    Act::Yank if high => (ahead(1.4 + 0.15 * out * side, 0.22, 0.62), 4.0),
                    Act::Yank => (ahead(1.4 + 0.15 * out * side, 0.22, 0.62), 7.5),
                    Act::Back if self.age < PULLS_ON_S => {
                        (ahead(1.4 + 0.15 * out * side, 0.22, 0.62), 7.5)
                    }
                    Act::Back | Act::Catch => (
                        if same {
                            ahead(-0.3 - falls, 0.3 + falls, 1.0)
                        } else {
                            ahead(0.75 + falls, 0.3 + falls, 0.95)
                        },
                        3.2,
                    ),
                }
            };
            if self.stands > 0.98 {
                self.ends[i].follow(dt, ground, 20.0);
            } else {
                self.ends[i].tune(f, 0.65, 0.0);
                self.ends[i].update(dt, goal.lerp(ground, self.stands));
            }
        }
    }

    /// Puts one limb where its spring is, for the part `k` of the way.
    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        i: usize,
        k: f32,
        old_body: Quat,
        body: Quat,
        old: &Pose,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let rest = rig.limb_tip[i];
        let long = rest.length().max(1e-4);
        let side = [1.0, -1.0][i % 2];
        let legs = i >= 2 && self.stands > 0.98;
        let was = (old.body * old.limbs[i]).transform_point3(rest);
        let was = pose.body.inverse().transform_point3(was) - rig.limb_joint[i];
        let base = if legs || (i < 2 && k == 0.0) {
            was / long
        } else {
            old.limbs[i].transform_vector3(rest) / long
        };
        let mine = self.ends[i].value();
        let k = if legs { 0.0 } else { k };
        // On the way out the arm goes in front of the body.
        let (a, b) = (base.length(), mine.length());
        let dir = base
            .normalize_or(-Vec3::Y)
            .lerp(mine.normalize_or(-Vec3::Y), k);
        let dir = dir.normalize_or(Vec3::Z);
        let stretch = (a + (b - a) * k).clamp(0.55, 1.25);
        self.limbs[i].follow(side, dir, stretch, dt);
        let unit = rest / long;
        let turn = self.limbs[i].aim(side, unit, dir, dt);
        let theirs = turn_of(&old.limbs[i]);
        let w = self.weight();
        let turn = roll_between((theirs, turn), unit, dir, w, &mut self.rolls[i]);
        let longer = Mat3::IDENTITY
            + Mat3::from_cols(unit * unit.x, unit * unit.y, unit * unit.z) * (stretch - 1.0);
        pose.limbs[i] = Affine3A::from_mat3_translation(
            Mat3::from_quat(turn) * longer,
            pose.limbs[i].translation.into(),
        );
        if i >= 2 {
            // The foot stays flat on its ground.
            let flat = (body * turn).inverse() * old_body * theirs * old.ends[i];
            pose.ends[i] = old.ends[i].slerp(flat, self.stands).normalize();
        }
    }
}

/// The index of the arm on this side.
fn self_arm(side: f32) -> usize {
    usize::from(side < 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bear_shape::{define, Recipe};

    const DT: f32 = 1.0 / 60.0;

    fn rig() -> Rig {
        let parts = define(&Recipe::default());
        Rig::from_points(parts.iter().map(|d| (d.id, d.joint, d.tip))).unwrap()
    }

    fn rest(rig: &Rig) -> Pose {
        Pose {
            body: Affine3A::from_translation(rig.body_joint),
            head: Quat::IDENTITY,
            ears: [Quat::IDENTITY; 2],
            limbs: rig.limb_joint.map(Affine3A::from_translation),
            hump: Vec3::ZERO,
            ends: [Quat::IDENTITY; 4],
        }
    }

    fn throws(target: Vec3, arms: [bool; 2], air: bool) -> ThrowView {
        ThrowView {
            act: Act::Wind,
            part: 0.0,
            seconds: 0.25,
            target,
            stake: target,
            velocity: Vec3::ZERO,
            air,
            wall: false,
            chain: false,
            heavy: false,
            spin: 0.0,
            hauled: 0.0,
            // Far back on the left side, the left arm throws.
            arm: usize::from(arms[1] && !(arms[0] && target.z < -1.0)),
            arms,
        }
    }

    /// A throw, a hang, a yank, a catch and the next throw. Gives the pose
    /// and the stage of each step.
    fn two_throws(first: ThrowView) -> Vec<(Option<ThrowView>, Pose, ThrowPose)> {
        let rig = rig();
        let mut s = ThrowPose::default();
        let mut out = Vec::new();
        let mut run = |stage: Option<Act>, again: bool, seconds: f32| {
            let steps = (seconds / DT).round() as usize;
            for i in 1..=steps {
                let part = i as f32 / steps as f32;
                let now = stage.map(|stage| ThrowView {
                    act: stage,
                    part,
                    seconds,
                    chain: again,
                    spin: crate::rope_throw::spin_angle(part, seconds),
                    hauled: 7.0 * part,
                    ..first
                });
                let mut pose = rest(&rig);
                s.step(now, &Affine3A::IDENTITY, &mut pose, &rig, DT);
                assert!(pose.limbs.iter().all(|l| l.is_finite()));
                assert!(pose.body.is_finite() && pose.head.is_finite());
                out.push((now, pose, s));
            }
        };
        run(None, false, 0.1);
        // The heavy throw takes its time.
        let slow = if first.heavy { 2.4 } else { 1.0 };
        for again in [false, true] {
            run(Some(Act::Wind), again, 0.25 * slow);
            run(Some(Act::Fly), again, 0.15 * slow);
            run(None, again, 0.4);
            run(Some(Act::Yank), again, 0.18 * slow);
            run(Some(Act::Back), again, 0.2 * slow);
            run(Some(Act::Catch), again, 0.06 * slow);
        }
        run(None, false, 0.6);
        out
    }

    fn end(rig: &Rig, pose: &Pose, limb: usize) -> Vec3 {
        (pose.body * pose.limbs[limb]).transform_point3(rig.limb_tip[limb])
    }

    fn targets() -> [Vec3; 5] {
        [
            Vec3::new(0.0, 0.5, 5.0),
            Vec3::new(0.5, 5.0, 0.8),
            Vec3::new(4.0, 2.0, 0.0),
            Vec3::new(-4.0, 2.0, 0.5),
            Vec3::new(1.0, 2.0, -4.0),
        ]
    }

    #[test]
    fn the_arm_that_throws_points_where_the_stake_goes() {
        let rig = rig();
        for target in targets() {
            for arms in [[true, true], [true, false], [false, true]] {
                // A right arm alone does not reach far back on the left side:
                // the movement turns the bear.
                if target.z < -1.0 && !arms[0] {
                    continue;
                }
                let all = two_throws(throws(target, arms, true));
                // The steps where a stake leaves the paw.
                let leaves = all.windows(2).filter(|w| {
                    w[0].0.is_some_and(|m| m.act == Act::Wind)
                        && w[1].0.is_some_and(|m| m.act == Act::Fly)
                });
                let mut count = 0;
                for w in leaves {
                    let (_, pose, s) = &w[0];
                    let arm = s.arm();
                    assert!(arms[arm]);
                    let joint = (pose.body * pose.limbs[arm]).translation;
                    let way = end(&rig, pose, arm) - Vec3::from(joint);
                    let to = target - Vec3::from(joint);
                    let off = way.angle_between(to).to_degrees();
                    assert!(off < 38.0, "{target}, {arms:?}: {off} degrees");
                    count += 1;
                }
                assert_eq!(count, 2);
            }
        }
    }

    #[test]
    fn nothing_jumps_and_the_pose_goes_away() {
        let rig = rig();
        for target in targets() {
            for (arms, air) in [
                ([true, true], true),
                ([true, true], false),
                ([false, true], true),
            ] {
                let all = two_throws(throws(target, arms, air));
                for (i, w) in all.windows(2).enumerate() {
                    for limb in 0..4 {
                        let way = end(&rig, &w[1].1, limb) - end(&rig, &w[0].1, limb);
                        let far = way.length();
                        assert!(
                            far < 0.17,
                            "{target}, air {air}, step {i}, limb {limb}: {far} m"
                        );
                    }
                }
                let still = rest(&rig);
                let (_, last, s) = all.last().unwrap();
                assert_eq!(s.weight(), 0.0);
                for limb in 0..4 {
                    let far = end(&rig, last, limb).distance(end(&rig, &still, limb));
                    assert!(far < 0.01, "limb {limb} is {far} m from its rest");
                }
            }
        }
    }

    #[test]
    fn a_heavy_throw_is_smooth_and_points_at_its_target() {
        let rig = rig();
        for target in targets() {
            for air in [true, false] {
                let first = ThrowView {
                    heavy: true,
                    ..throws(target, [true, true], air)
                };
                let all = two_throws(first);
                for (i, w) in all.windows(2).enumerate() {
                    for limb in 0..4 {
                        let way = end(&rig, &w[1].1, limb) - end(&rig, &w[0].1, limb);
                        let far = way.length();
                        assert!(far < 0.15, "{target}, step {i}, limb {limb}: {far} m");
                    }
                    let act = |k: usize| w[k].0.map(|m: ThrowView| m.act);
                    if (act(0), act(1)) == (Some(Act::Wind), Some(Act::Fly)) {
                        let (_, pose, s) = &w[0];
                        let joint = Vec3::from((pose.body * pose.limbs[s.arm()]).translation);
                        let way = end(&rig, pose, s.arm()) - joint;
                        let off = way.angle_between(target - joint).to_degrees();
                        assert!(off < 45.0, "{target}: {off} degrees");
                    }
                }
                assert_eq!(all.last().unwrap().2.weight(), 0.0);
            }
        }
    }

    #[test]
    fn the_paws_take_turns_on_the_rope() {
        let d = Vec3::new(0.0, 0.8, 0.6);
        let along = |hauled: f32, arm: usize| haul(d, hauled, arm).dot(d);
        // While one paw pulls, the other one goes up.
        let e = 0.01;
        for i in 0..20 {
            let at = i as f32 * 0.137;
            let (a, b) = (
                along(at + e, 0) - along(at, 0),
                along(at + e, 1) - along(at, 1),
            );
            assert!(a * b < 1e-4, "both paws go the same way at {at} m");
        }
    }

    #[test]
    fn a_yank_at_the_leap_off_a_swing_takes_the_high_legs_along() {
        let rig = rig();
        let mut s = ThrowPose::default();
        // The legs are high ahead, as at the end of a swing.
        let swings = || {
            let mut pose = rest(&rig);
            for i in 2..4 {
                pose.limbs[i].matrix3 = glam::Mat3A::from_rotation_x(-2.6 - 0.2 * i as f32);
            }
            pose
        };
        let mut last = swings();
        for i in 0..40 {
            let mut pose = swings();
            let now = (i > 9).then(|| ThrowView {
                act: Act::Yank,
                part: ((i - 9) as f32 / 11.0).min(1.0),
                velocity: Vec3::new(0.0, 3.0, 7.0),
                ..throws(Vec3::new(0.0, 1.0, -4.0), [true; 2], true)
            });
            s.step(now, &Affine3A::IDENTITY, &mut pose, &rig, DT);
            for foot in 2..4 {
                let way = end(&rig, &pose, foot).distance(end(&rig, &last, foot));
                assert!(way < 0.06, "step {i}, foot {foot}: {way} m");
            }
            last = pose;
        }
    }

    #[test]
    fn on_the_ground_the_feet_stay() {
        let rig = rig();
        let still = rest(&rig);
        for (_, pose, _) in two_throws(throws(Vec3::new(0.0, 2.0, 5.0), [true; 2], false)) {
            for foot in 2..4 {
                let far = end(&rig, &pose, foot).distance(end(&rig, &still, foot));
                assert!(far < 0.03, "{far} m");
            }
        }
    }

    #[test]
    fn the_stake_is_in_the_paw_in_the_wind_up_and_then_it_is_not() {
        for (now, _, s) in two_throws(throws(Vec3::new(0.0, 3.0, 4.0), [true; 2], true)) {
            match now.map(|m| m.act) {
                Some(Act::Wind | Act::Catch) => assert!(s.stake_in_paw().is_some()),
                Some(_) => assert!(s.stake_in_paw().is_none()),
                None => {}
            }
        }
    }
}

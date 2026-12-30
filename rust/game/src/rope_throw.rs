//! The bear throws the stake of its rope, yanks it out of the rock, catches
//! it, and swings it up for the next throw. No Godot types (`plan/rope.md`).
//!
//! It comes on top of the pose of `anim.rs` and of `rope_pose.rs`. The body
//! turns into the throw and rocks back from the yank. On the ground the feet
//! stay where they are; in the air the legs swing against the body. The arm
//! that throws goes round on one circle: down, back, up, over, and on to the
//! target. A catch puts the paw on that circle again, so the next throw
//! starts with the speed of the catch.

use crate::anim::limb::Limb;
use crate::anim::{Pose, Rig};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3, Vec3A};
use std::f32::consts::{PI, TAU};

/// The time that the whole move takes to go away, in seconds.
const FADE_OUT_S: f32 = 0.28;
/// The arm is ready to throw at this angle from the target, up and back.
const COCKED: f32 = 2.45;
/// The part of the wind-up where the arm is up and back.
const READY_AT: f32 = 0.6;
/// How far the body turns away from the target, and then into the throw.
const TURN_AWAY: f32 = 0.85;
const TURN_INTO: f32 = 0.6;
/// With one arm, the body does more: all its moves are larger by this.
const ONE_ARM: f32 = 1.35;
/// The place that both paws pull the rope from, relative to the body joint.
const CHEST: Vec3 = Vec3::new(0.0, 0.0, 0.085);

/// What the bear does with the stake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThrowStage {
    /// From the button to the stake leaving the paw. While the player aims,
    /// `part` stays at 0.6: the arm is up and back.
    WindUp,
    /// The stake flies to its place.
    Flies,
    /// Both paws pull. The stake comes loose at the end.
    Yank,
    /// The stake flies back. The paw has it at the end.
    Returns,
}

/// The throw in this step. All places and directions are in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowMove {
    pub stage: ThrowStage,
    /// How far the stage is (0 to 1), and how long all of it takes.
    pub part: f32,
    pub seconds: f32,
    /// Where the stake goes to, or where it is stuck.
    pub target: Vec3,
    /// The stake now.
    pub stake: Vec3,
    /// The velocity of the bear.
    pub velocity: Vec3,
    /// Nothing holds the legs: they swing with the throw.
    pub air: bool,
    /// The bear holds a wall: the other paw stays there.
    pub wall: bool,
    /// The next throw follows the catch at once.
    pub again: bool,
    /// The arms that the bear has: left, right.
    pub arms: [bool; 2],
}

/// The state of the pose between two steps.
#[derive(Clone, Copy, Debug)]
pub struct ThrowPose {
    /// How much of the pose shows (0 to 1).
    fade: f32,
    last: Option<ThrowMove>,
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
    /// How far the body moves, in metres.
    shift: SecondOrder<Vec3>,
    /// The ends of the limbs, relative to their joints, in the space of the
    /// body. 1 is the rest length of the limb.
    ends: [SecondOrder<Vec3>; 4],
    limbs: [Limb; 4],
    /// The turn of the head to the side, and down.
    look: SecondOrder<Vec2>,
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
            shift: SecondOrder::new(5.0, 0.6, 0.0, Vec3::ZERO),
            ends: [SecondOrder::new(5.0, 0.7, 0.5, -Vec3::Y); 4],
            limbs: [Limb::default(); 4],
            look: SecondOrder::new(5.0, 0.8, 0.5, Vec2::ZERO),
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
        now: Option<ThrowMove>,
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
            let stage = self.last.map(|l| l.stage);
            if !was || stage != Some(m.stage) {
                self.age = 0.0;
            }
            // The right paw throws. The left one does it with no right arm.
            self.arm = usize::from(m.arms[1] || !m.arms[0]);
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
        let fresh = now.is_some() && before.is_none_or(|b| !was || b.stage != m.stage);
        self.last = Some(m);
        self.pose_the_bear(now.is_some(), fresh, &m, model, pose, rig, dt);
        if self.fade <= 0.0 {
            self.last = None;
        }
    }

    fn start(&mut self) {
        self.body.reset(Vec3::ZERO);
        self.shift.reset(Vec3::ZERO);
        self.look.reset(Vec2::ZERO);
        self.last = None;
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
        m: &ThrowMove,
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
        let by = Quat::from_rotation_y(b.y) * Quat::from_rotation_x(b.x) * Quat::from_rotation_z(b.z);
        let pivot = rig.hip_pivot * self.stands;
        let around = heart + old_body * pivot;
        let by = by * upright;
        pose.body = Affine3A::from_rotation_translation(by, around + s - by * around) * old.body;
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
        let at = if m.stage == ThrowStage::Returns {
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
            *lie = *lie * Quat::from_rotation_x(back * w);
        }

        let has = (m.stage == ThrowStage::WindUp && on)
            || (!on && m.stage == ThrowStage::Returns && self.fade > 0.35);
        if has && m.arms[self.arm] {
            let limb = pose.body * pose.limbs[self.arm];
            let rest = rig.limb_tip[self.arm];
            let paw = limb.transform_point3(rest * 0.92);
            let along = limb.transform_vector3(rest).normalize_or(-Vec3::Y);
            // On the circle the stake goes with the arm. Then it points at
            // the target, as a spear does.
            let aims = if m.stage == ThrowStage::WindUp {
                smooth((m.part - 0.4) / 0.35)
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
        m: &ThrowMove,
        (side, big, turn, up): (f32, f32, f32, f32),
        dt: f32,
    ) {
        let level = (1.0 - up * up).max(0.0).sqrt();
        let p = m.part;
        let quick = |part: f32| (part / m.seconds.max(0.05)).clamp(3.0, 11.0);
        let (goal, shift, f, zeta) = if !on {
            (Vec3::ZERO, Vec3::ZERO, 3.0, 0.8)
        } else {
            match m.stage {
                ThrowStage::WindUp if p < READY_AT => (
                    Vec3::new(
                        -0.22 - 0.2 * up.max(0.0),
                        turn * 0.7 + side * TURN_AWAY,
                        side * 0.16,
                    ) * Vec3::new(big, 1.0, big),
                    Vec3::new(0.0, -0.022, -0.02) * big,
                    quick(1.1),
                    0.85,
                ),
                ThrowStage::WindUp => (
                    Vec3::new(
                        0.62 * level - 0.12 * up,
                        turn - side * TURN_INTO,
                        -side * 0.2,
                    ) * Vec3::new(big, 1.0, big),
                    Vec3::new(0.0, 0.02 * up.max(0.0) - 0.01, 0.03 * level) * big,
                    quick(1.5),
                    0.7,
                ),
                ThrowStage::Flies => {
                    let k = 1.0 - smooth((self.age - 0.08) / 0.3);
                    (
                        Vec3::new(
                            (0.5 * level - 0.1 * up) * k * big,
                            turn * (0.5 + 0.5 * k) - side * TURN_INTO * k,
                            -side * 0.15 * k,
                        ),
                        Vec3::new(0.0, 0.0, 0.02 * level * k),
                        3.2,
                        0.7,
                    )
                }
                // First the bear reaches up along the rope, then it pulls.
                ThrowStage::Yank if p < 0.3 => (
                    Vec3::new(0.2 * level + 0.05, turn * 0.7, 0.0),
                    Vec3::new(0.0, 0.02 * up, 0.015),
                    quick(1.0),
                    0.8,
                ),
                ThrowStage::Yank => (
                    Vec3::new(-0.7 * big, turn * 0.7, if big > 1.0 { side * 0.35 } else { 0.0 }),
                    Vec3::new(0.0, -0.02, -0.035) * big,
                    quick(0.9),
                    0.65,
                ),
                ThrowStage::Returns => (
                    Vec3::new(-0.3 + 0.35 * smooth(p), turn * 0.5 - side * 0.35 * smooth(p), 0.0),
                    Vec3::ZERO,
                    3.6,
                    0.7,
                ),
            }
        };
        if fresh && m.stage == ThrowStage::WindUp && m.again {
            // The catch pushes the bear, and its shoulder goes back with it.
            self.body.kick(Vec3::new(-2.5, side * 6.0, side * 1.5) * big);
        }
        self.body.tune(f, zeta, 0.0);
        self.body.update(dt, goal);
        self.shift.tune(f, zeta, 0.0);
        self.shift.update(dt, shift);
    }

    /// Moves the ends of the arms.
    #[allow(clippy::too_many_arguments)]
    fn arms(
        &mut self,
        on: bool,
        fresh: bool,
        m: &ThrowMove,
        (side, one_arm, d): (f32, bool, Vec3),
        old: &Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let arm = self.arm;
        let other = 1 - arm;
        let p = m.part;
        let u = circle(d, side);
        let on_circle = on && matches!(m.stage, ThrowStage::WindUp | ThrowStage::Flies);
        if on_circle && fresh && m.stage == ThrowStage::WindUp {
            let a = self.ends[arm].value().normalize_or(-Vec3::Y);
            let v = self.ends[arm].speed();
            let mut at = a.dot(u).atan2(a.dot(d));
            // The arm goes down, back and up. An arm that is up in front
            // already goes straight back over the shoulder.
            if at < 0.0 || (m.again && at < 1.2) {
                at += TAU;
            }
            self.from = at;
            self.beside = a - d * at.cos() - u * at.sin();
            self.round.reset(at);
            self.round.kick(v.dot(u * at.cos() - d * at.sin()));
        }
        if on_circle {
            let at = if m.stage == ThrowStage::WindUp {
                let goal = if m.again {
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
            } else if self.age < 0.12 {
                self.round.tune(3.2, 0.7, 0.0);
                self.round.update(dt, -1.15)
            } else {
                self.round.tune(2.0, 0.8, 0.0);
                self.round.update(dt, -0.12)
            };
            let long = match m.stage {
                ThrowStage::WindUp => 0.95 + 0.2 * smooth((p - READY_AT) / 0.3),
                _ => 1.0 + 0.15 * (1.0 - smooth(self.age / 0.2)),
            };
            self.beside *= (-dt / 0.05).exp();
            let dir = d * at.cos() + u * at.sin() + self.beside;
            let dir = beside_the_body(dir.normalize_or(d), side);
            let now = self.ends[arm].value().length();
            let long = now + (long - now) * (1.0 - (-dt / 0.03).exp());
            self.ends[arm].follow(dt, dir * long, 90.0);
        }

        // The places of the paws in the other moves, relative to the body.
        let long = |arm: usize| rig.limb_tip[arm].length().max(1e-4);
        let at_the_place = |arm: usize, place: Vec3| (place - rig.limb_joint[arm]) / long(arm);
        let quick = |part: f32| (part / m.seconds.max(0.05)).clamp(3.5, 13.0);
        let out = -side;
        let mut go = |arm: usize, goal: Vec3, f: f32, zeta: f32| {
            let goal = goal.clamp_length(0.6, 1.22);
            self.ends[arm].tune(f, zeta, 0.0);
            self.ends[arm].update(dt, goal);
        };
        if !on {
            for arm in 0..2 {
                let rest = rig.limb_tip[arm];
                go(arm, old.limbs[arm].transform_vector3(rest) / long(arm), 5.0, 0.8);
            }
            return;
        }
        match m.stage {
            ThrowStage::WindUp if p < READY_AT => {
                // The other arm points at the target.
                let aim = d + Vec3::new(0.25 * out, 0.1, 0.0);
                go(other, aim.normalize_or(d) * 1.1, quick(1.1), 0.8);
            }
            ThrowStage::WindUp => {
                go(other, Vec3::new(0.75 * out, -0.5, -0.35), quick(1.1), 0.7);
            }
            ThrowStage::Flies => {
                let hold = at_the_place(other, CHEST + Vec3::new(0.0, 0.04, 0.02));
                let goal = if self.age < 0.12 {
                    Vec3::new(0.7 * out, -0.4, -0.3)
                } else {
                    hold
                };
                go(other, goal, 4.0, 0.7);
            }
            ThrowStage::Yank => {
                for arm in 0..2 {
                    let s = [1.0, -1.0][arm];
                    let (goal, f) = if p < 0.3 {
                        let high = if arm == self_arm(side) { 0.17 } else { 0.11 };
                        (CHEST + d * high + Vec3::X * (0.02 * s), quick(1.4))
                    } else {
                        // Down and past the hip.
                        let pull = Vec3::new(0.055 * s, -0.10, 0.06) - d * 0.03;
                        let one = if one_arm { Vec3::new(0.0, -0.02, -0.05) } else { Vec3::ZERO };
                        (CHEST + pull + one, quick(1.0))
                    };
                    go(arm, at_the_place(arm, goal), f, 0.75);
                }
            }
            ThrowStage::Returns => {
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
        m: &ThrowMove,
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
            let (goal, f) = if !on {
                (old.limbs[i].transform_vector3(rest) / long, 4.0)
            } else {
                match m.stage {
                    ThrowStage::WindUp if m.part < READY_AT => (
                        if same { ahead(-0.75 * big, 0.2, 0.95) } else { ahead(1.15, 0.15, 0.8) },
                        7.0,
                    ),
                    ThrowStage::WindUp => (
                        if same { ahead(0.75, 0.15, 0.85) } else { ahead(-0.65 * big, 0.25, 1.1) },
                        7.0,
                    ),
                    ThrowStage::Flies => (
                        if same { ahead(0.45, 0.2, 0.9) } else { ahead(-0.35, 0.25, 1.05) },
                        3.0,
                    ),
                    ThrowStage::Yank if m.part < 0.3 => (ahead(-0.35, 0.15, 1.12), 8.0),
                    ThrowStage::Yank => (
                        ahead(1.35 + 0.15 * out * side, 0.22, 0.66),
                        6.5,
                    ),
                    ThrowStage::Returns => (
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
        let dir = base.normalize_or(-Vec3::Y).lerp(mine.normalize_or(-Vec3::Y), k);
        let dir = dir.normalize_or(Vec3::Z);
        let stretch = (a + (b - a) * k).clamp(0.55, 1.25);
        self.limbs[i].follow(side, dir, stretch, dt);
        let unit = rest / long;
        let turn = self.limbs[i].aim(side, unit, dir, dt);
        let theirs = turn_of(&old.limbs[i]);
        let turn = theirs.slerp(turn, self.weight());
        let turn = (Quat::from_rotation_arc((turn * unit).normalize_or(dir), dir) * turn).normalize();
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

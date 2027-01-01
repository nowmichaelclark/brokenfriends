//! The pose of the bear on its rope, with no Godot types (`plan/rope.md`).
//! It comes on top of the pose of `anim.rs`: the paws go to the rope and the
//! legs swing, and both fade in and out. Thus a bear that takes the rope or
//! leaps off it never jumps to a different pose.

use crate::anim::limb::{on_the_way, roll_between};
use crate::anim::{AnimInput, Pose, Rig};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use std::f32::consts::TAU;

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
/// The paws are on the rope before the body and the legs have their swing.
const PAWS_IN_S: f32 = 0.24;
const FADE_OUT_S: f32 = 0.3;

/// The gravity that a load of 1 stands for, in m/s each second.
const GRAVITY: f32 = 9.8;
/// A bear that lets go faster than this stretches and tucks, in m/s.
const LEAP_SPEED: f32 = 2.5;
/// The times after it lets go: the end of the stretch, of the tuck, and of
/// the whole move, in seconds.
const STRETCH_S: f32 = 0.16;
const TUCK_S: f32 = 0.5;
const LEAP_S: f32 = 0.7;
/// The time that a bear takes to start to pant and to stop, in seconds.
const PANTS_S: f32 = 0.35;
/// The middle of the body, relative to the body joint.
const CHEST: Vec3 = Vec3::new(0.0, 0.05, 0.0);
/// The paw that brakes a rappel holds the rope here, at the hip, relative to
/// the body joint. The other paw holds it this high over `PAST_FACE`.
const BRAKE: Vec3 = Vec3::new(-0.112, -0.045, 0.062);
const GUIDE_HOLD: f32 = 0.1;
/// The paw takes this time to go to the hip and back, in seconds.
const BRAKE_S: f32 = 0.35;
/// The feet make at most this many steps on the wall in one second.
const STEPS: f32 = 5.5;
/// How fast a paw goes back from rock: whole ways in each second.
const KEEP_OUT_RATE: f32 = 12.0;
/// The time that the feet take from the swing to a wall and back, in seconds.
const FEET_S: f32 = 0.16;
/// The fastest change of the way that a leg wants to go, in radians each
/// second. Without a limit, a leg jumps when the bear lets go.
const LEG_RATE: f32 = 15.0;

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
    /// How hard a tired bear pants while it rests, from 0 to 1.
    pub pants: f32,
    /// The bear goes down a wall, or stands on it, with one paw as the brake.
    pub rappels: bool,
    /// Its feet are off the wall between two bounds.
    pub bounds: bool,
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
    /// How much of the swing shows in the body and the legs (0 to 1). It
    /// stays for a moment after the paws are off the rope.
    life: f32,
    /// The time since the bear let go, in seconds.
    away: f32,
    /// The velocity in the last step.
    before: Vec3,
    /// How far each leg goes ahead and out, in radians, and its length.
    legs: [SecondOrder<Vec3>; 2],
    /// Where each leg wants to go now, for its spring.
    goals: [Vec3; 2],
    /// How much of the walk on a wall shows (0 to 1), and the last wall.
    feet: f32,
    wall: Vec3,
    /// How much of the rappel shows in the arms, and of a bound in the legs
    /// (0 to 1).
    brake: f32,
    bound: f32,
    /// The way of each limb from the pose below.
    round: [Round; 4],
    /// The lean of the body: ahead, and around itself.
    lean: SecondOrder<Vec2>,
    /// How far the body drops along the rope under a load, in metres.
    drop: SecondOrder<f32>,
    /// The turn of the head: to the side, and down.
    look: SecondOrder<Vec2>,
    time: f32,
    /// How hard the bear pants (0 to 1), and where it is in a breath, in
    /// radians.
    pants: f32,
    breath: f32,
    /// The middle of the body and the place of each paw on the rope in model
    /// space, and the part of the way between them that has no rock in it.
    holds: [Option<(Vec3, Vec3)>; 2],
    free: [f32; 2],
}

impl Default for RopePose {
    fn default() -> RopePose {
        // The legs are not the same, so that they do not swing as one piece.
        let leg = |frequency| SecondOrder::new(frequency, 0.42, 1.0, Vec3::Z);
        RopePose {
            weight: 0.0,
            fade: 0.0,
            climbed: 0.0,
            walked: 0.0,
            last: None,
            life: 0.0,
            away: 0.0,
            before: Vec3::ZERO,
            legs: [leg(2.1), leg(1.7)],
            goals: [Vec3::Z; 2],
            feet: 0.0,
            wall: Vec3::Z,
            brake: 0.0,
            bound: 0.0,
            round: [Round::default(); 4],
            lean: SecondOrder::new(1.7, 0.5, 0.8, Vec2::ZERO),
            drop: SecondOrder::new(2.6, 0.4, 0.0, 0.0),
            look: SecondOrder::new(2.2, 0.7, 0.8, Vec2::ZERO),
            time: 0.0,
            pants: 0.0,
            breath: 0.0,
            holds: [None; 2],
            free: [1.0; 2],
        }
    }
}

/// What `anim.rs` reads of a bear that hangs, or that throws the spike to
/// hang: water below it is no reason to
/// dive. The dive starts when the bear lets go.
pub fn input_on_rope(mut input: AnimInput, rope: bool) -> AnimInput {
    if rope {
        input.view.water = f32::INFINITY;
    }
    input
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
    let ahead = (dir.z.atan2(-dir.y) + 2.2).rem_euclid(TAU) - 2.2;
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

/// How far a limb went round, in radians.
#[derive(Clone, Copy, Debug, Default)]
struct Round {
    ahead: Option<f32>,
    roll: Option<f32>,
}

/// Puts the end of a limb nearer to `target` (relative to its joint). `round`
/// is how far ahead the limb was in the last step, and how far it rolled. Both
/// count on past a half turn: thus a limb that goes round behind its joint does
/// not change its way.
fn reach(limb: &mut Affine3A, rest: Vec3, target: Vec3, k: f32, round: &mut Round) {
    let long = rest.length().max(1e-4);
    let now = limb.transform_vector3(rest);
    let (a, b) = (now.normalize_or(-Vec3::Y), target.normalize_or(-Vec3::Y));
    // The arms go up in front of the body, never through it.
    let (mut a, b) = (ahead_and_side(a), ahead_and_side(b));
    if let Some(last) = round.ahead.filter(|_| on_the_way(k)) {
        a.x += ((last - a.x) / TAU).round() * TAU;
    }
    round.ahead = Some(a.x);
    let dir = from_ahead_and_side(a.lerp(b, k));
    let stretch = now.length() + (target.length() - now.length()) * k;
    let stretch = (stretch / long).clamp(0.55, 1.2);
    let d = rest / long;
    let longer = Mat3::IDENTITY + Mat3::from_cols(d * d.x, d * d.y, d * d.z) * (stretch - 1.0);
    // The end must be at its place, also in the middle of the fade.
    let turns = (turn_of(limb), aim(d, dir));
    let turn = roll_between(turns, d, dir, k, &mut round.roll);
    *limb =
        Affine3A::from_mat3_translation(Mat3::from_quat(turn) * longer, limb.translation.into());
}

impl RopePose {
    /// How much of the pose shows (0 to 1).
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// The arms that hold the rope, the highest one first.
    pub fn paws_from_top(&self, arms: [bool; 2]) -> Vec<usize> {
        let mut out: Vec<usize> = (0..2).filter(|&arm| arms[arm]).collect();
        if self.brake > 0.5 {
            return out;
        }
        out.sort_by(|a, b| {
            let up = |arm: usize| hold(self.climbed, 1 - arm).0;
            up(*b).total_cmp(&up(*a))
        });
        out
    }

    /// The way from the body to each paw on the rope in the last step, in model
    /// space. The rope can lead into rock, but the paws stay out of it.
    pub fn holds(&self) -> [Option<(Vec3, Vec3)>; 2] {
        self.holds
    }

    /// The part of the way to this paw that has no rock in it (0 to 1).
    pub fn keep_out(&mut self, arm: usize, free: f32, dt: f32) {
        let now = &mut self.free[arm];
        let (nearer, back) = (KEEP_OUT_RATE * dt, 0.4 * KEEP_OUT_RATE * dt);
        *now += (free.clamp(0.2, 1.0) - *now).clamp(-nearer, back);
    }

    /// One step. `model` is the turn of the bear in the world. `now` is
    /// `None` off the rope: the pose fades out. `air`: the bear flies.
    pub fn step(
        &mut self,
        now: Option<RopeMove>,
        air: bool,
        model: Quat,
        pose: &mut Pose,
        rig: &Rig,
        dt: f32,
    ) {
        let to = if now.is_some() {
            dt / PAWS_IN_S
        } else {
            -dt / FADE_OUT_S
        };
        self.fade = (self.fade + to).clamp(0.0, 1.0);
        self.weight = self.fade * self.fade * (3.0 - 2.0 * self.fade);
        self.time = (self.time + dt) % 1024.0;
        let started = now.is_some() && self.last.is_none();
        if now.is_some() {
            self.last = now;
        } else if self.fade <= 0.0 && self.life <= 0.0 {
            *self = RopePose::default();
            return;
        }
        let Some(m) = self.last else {
            return;
        };
        self.follow_the_swing(now.is_some(), started, air, &m, model, dt);
        // The body leans and drops first: the limbs go with it.
        let lean = self.lean.value() * self.life;
        let drop = m.along * (-self.drop.value() * self.life);
        let place = pose.body.translation + glam::Vec3A::from(model.inverse() * drop);
        // A bear that takes the rope in the middle of a dive comes upright.
        let upright = Quat::IDENTITY.slerp(turn_of(&pose.body).inverse(), self.weight);
        let turned = Affine3A::from_rotation_x(lean.x)
            * Affine3A::from_rotation_y(lean.y)
            * Affine3A::from_quat(upright);
        pose.body.translation = glam::Vec3A::ZERO;
        pose.body = turned * pose.body;
        pose.body.translation = place;

        let body = turn_of(&pose.body);
        let to_body = (model * body).inverse();
        let along = (to_body * m.along).normalize_or(Vec3::Y);
        let k = self.weight;

        // The paws, hand over hand.
        if m.reel.abs() < RUNS_THROUGH && now.is_some() {
            self.climbed += m.reel * dt;
        }
        let brakes = m.rappels && m.arms == [true; 2] && now.is_some();
        let to = if brakes { dt } else { -dt };
        self.brake = (self.brake + to / BRAKE_S).clamp(0.0, 1.0);
        let paws = self.paws(along, m.arms);
        self.holds = [None; 2];
        for (arm, paw) in paws.into_iter().enumerate() {
            let Some(paw) = paw else {
                continue;
            };
            if now.is_some() {
                let place = |p: Vec3| pose.body.transform_point3(p);
                self.holds[arm] = Some((place(CHEST), place(paw)));
            }
            let paw = CHEST.lerp(paw, self.free[arm]);
            let joint = rig.limb_joint[arm];
            // The rope does not go behind the head.
            let target = Vec3::new(paw.x, paw.y, paw.z.max(0.06)) - joint;
            let round = &mut self.round[arm];
            reach(&mut pose.limbs[arm], rig.limb_tip[arm], target, k, round);
        }

        // The legs: in the air, the bear swings them as a child on a swing. At
        // a wall, the feet walk on it.
        let at_wall = m.wall.filter(|_| now.is_some());
        let to = if at_wall.is_some() { dt } else { -dt };
        self.feet = (self.feet + to / FEET_S).clamp(0.0, 1.0);
        self.wall = at_wall.unwrap_or(self.wall);
        let on_wall = self.feet * self.feet * (3.0 - 2.0 * self.feet);
        let n = to_body * self.wall;
        if at_wall.is_some() {
            let v = to_body * m.velocity;
            // Long steps on a fast way down: short legs cannot step faster.
            let speed = (v - n * v.dot(n)).length();
            self.walked += (speed * dt / 0.11).min(STEPS * dt);
        }
        let flies = m.bounds && at_wall.is_some();
        let to = if flies { dt / 0.12 } else { -dt / 0.18 };
        self.bound = (self.bound + to).clamp(0.0, 1.0);
        let tuck = self.bound * self.bound * (3.0 - 2.0 * self.bound);
        for leg in 0..2 {
            let side = [1.0, -1.0][leg];
            let i = leg + 2;
            let rest = rig.limb_tip[i];
            let a = self.legs[leg].value();
            let (sa, ca) = a.x.sin_cos();
            let (so, co) = (a.y * side).sin_cos();
            let mut dir = Vec3::new(ca * so, -ca * co, sa);
            let mut long = a.z.clamp(0.6, 1.12);
            if on_wall > 0.0 {
                use std::f32::consts::PI;
                let u = self.walked * PI + leg as f32 * PI;
                // The leg that is off the rock goes the other way.
                let step = 0.42 * u.sin() * (1.0 - tuck);
                let off = 0.24 * u.cos().max(0.0) * (1.0 - tuck);
                let to = -n * (0.95 - off) - Vec3::Y * (0.55 - step) + Vec3::X * (side * 0.18);
                // The legs go to the wall below the body, never through it.
                let (from, to) = (
                    ahead_and_side(dir),
                    ahead_and_side(to.normalize_or(-Vec3::Y)),
                );
                dir = from_ahead_and_side(from.lerp(to, on_wall));
                let bent = 0.95 - 0.8 * off - 0.2 * tuck;
                long += (bent - long) * on_wall;
            }
            reach(
                &mut pose.limbs[i],
                rest,
                dir * (rest.length() * long),
                self.life,
                &mut self.round[i],
            );
        }

        let look = self.look.value();
        let look = Quat::from_rotation_y(look.x) * Quat::from_rotation_x(look.y);
        pose.head = pose.head.slerp(look, 0.85 * self.life).normalize();
    }

    /// The life of the bear on the rope: its legs lead the swing and trail
    /// it, its body leans against them and drops under a load, and it looks
    /// where it goes. After it lets go fast, it stretches, tucks and opens.
    fn follow_the_swing(
        &mut self,
        hangs: bool,
        started: bool,
        air: bool,
        m: &RopeMove,
        model: Quat,
        dt: f32,
    ) {
        let v = model.inverse() * m.velocity;
        // How much the bear swings ahead (1) or back (-1).
        let s = (v.z / 4.0).tanh();
        let fast = (m.velocity.length() / 4.0).min(1.0);
        // The pump: 0 on the way down, 1 from the lowest place on up.
        let pump = (0.45 + 0.45 * v.y).clamp(0.0, 1.0);
        let pump = pump * pump * (3.0 - 2.0 * pump);
        if started {
            // The body stops, and the legs fly on past it.
            for leg in &mut self.legs {
                leg.reset(Vec3::new(-0.75 * s, 0.1, 1.0));
            }
            self.goals = self.legs.map(|leg| leg.value());
            self.before = m.velocity;
        }
        let pull = if dt > 0.0 && hangs {
            (m.velocity - self.before) / dt + Vec3::Y * GRAVITY
        } else {
            Vec3::ZERO
        };
        self.before = m.velocity;
        let load = (pull.dot(m.along) / GRAVITY - 1.0).clamp(-0.8, 1.6);

        self.away = if hangs { 0.0 } else { self.away + dt };
        let leaps = !hangs && air && m.wall.is_none() && m.velocity.length() > LEAP_SPEED;
        let shows = hangs || (leaps && self.away < LEAP_S);
        let step = if shows {
            dt / FADE_IN_S
        } else {
            -dt / FADE_OUT_S
        };
        self.life = (self.life + step).clamp(0.0, 1.0);

        let to = if hangs { m.pants } else { 0.0 };
        self.pants += (to - self.pants).clamp(-dt / PANTS_S, dt / PANTS_S);
        let tired = self.pants;
        // The breath gets slower while the strength comes back.
        self.breath = (self.breath + (0.9 + 0.8 * tired) * TAU * dt) % TAU;
        let puff = tired * self.breath.sin();

        let t = self.time;
        for (leg, spring) in self.legs.iter_mut().enumerate() {
            let side = [1.0, -1.0][leg];
            let late = leg as f32 * 2.4;
            let kick = 0.13 * (1.0 - 0.6 * fast) * (t * 2.6 + late).sin();
            let goal = if hangs {
                // Ahead: short legs trail on the way down, and long legs
                // kick up in front from the lowest place on. Back: the legs
                // trail behind.
                let (ahead, long) = if s > 0.0 {
                    (s * (-0.55 + 1.95 * pump), 1.0 + s * (-0.24 + 0.34 * pump))
                } else {
                    (0.75 * s, 1.0 + 0.3 * s)
                };
                Vec3::new(
                    0.1 + ahead + side * (0.10 + 0.10 * fast) + kick,
                    0.12 - v.x * side * 0.06,
                    long - 0.06 * load + 0.03 * tired,
                )
            } else if self.away < STRETCH_S {
                Vec3::new(-0.65 + side * 0.12, 0.1, 1.1)
            } else if self.away < TUCK_S {
                Vec3::new(1.45 + side * 0.08, 0.16, 0.62)
            } else {
                Vec3::new(0.45 + side * 0.3, 0.2, 1.0)
            };
            let last = &mut self.goals[leg];
            *last += (goal - *last).clamp_length_max(LEG_RATE * dt);
            spring.update(dt, *last);
        }
        let lean = if hangs && m.wall.is_none() {
            let back = if s > 0.0 {
                s * (0.22 - 0.68 * pump)
            } else {
                -0.28 * s
            };
            Vec2::new(
                back,
                (-v.x * 0.05).clamp(-0.3, 0.3) + 0.08 * (t * 1.3).sin(),
            )
        } else if hangs {
            Vec2::ZERO
        } else if self.away < STRETCH_S {
            Vec2::new(-0.25, 0.0)
        } else if self.away < TUCK_S {
            Vec2::new(0.4, 0.0)
        } else {
            Vec2::ZERO
        };
        // A tired bear hangs its head, and its whole body goes with each breath.
        let slump = Vec2::new(0.14 * tired + 0.13 * puff, 0.0);
        self.lean.update(dt, lean + slump);
        let drop = if hangs { 0.026 * load } else { 0.0 };
        self.drop.update(dt, drop + 0.02 * tired - 0.020 * puff);

        // The bear looks where it swings to, and up the rope when it is slow.
        let ahead = Vec2::new(
            v.x.atan2(v.z.max(1.0)).clamp(-0.6, 0.6),
            (-(v.y / v.z.abs().max(1.5)).atan() * 0.6).clamp(-0.5, 0.45),
        );
        let slow = Vec2::new(0.22 + 0.25 * (t * 0.7).sin(), -0.2 + 0.1 * (t * 1.1).sin());
        let look = slow.lerp(ahead, if s < 0.0 { 0.35 * fast } else { fast });
        let look = look.lerp(
            Vec2::new(0.0, 0.5 - 0.16 * puff),
            tired * (1.0 - 0.6 * fast),
        );
        // The head stays on its way while the body leans.
        self.look
            .update(dt, look - Vec2::new(0.0, 0.7 * self.lean.value().x));
    }

    /// The places of the paws on the rope, relative to the body joint.
    fn paws(&self, along: Vec3, arms: [bool; 2]) -> [Option<Vec3>; 2] {
        let mut out = [None, None];
        for arm in 0..2 {
            if arms[arm] {
                // The right paw is the higher one at the start.
                let (up, off) = hold(self.climbed, 1 - arm);
                let side = [1.0, -1.0][arm];
                let climbs =
                    PAST_FACE + along * up + Vec3::new(side * (0.012 + off), 0.0, 0.4 * off);
                let brakes = [PAST_FACE + along * GUIDE_HOLD, BRAKE][arm];
                let b = self.brake * self.brake * (3.0 - 2.0 * self.brake);
                out[arm] = Some(climbs.lerp(brakes, b));
            }
        }
        out
    }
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
            pants: 0.0,
            rappels: false,
            bounds: false,
        }
    }

    #[test]
    fn a_tired_bear_pants_and_paws_stay_out_of_the_rock() {
        let rig = rig();
        let mut s = RopePose::default();
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        let mut head: f32 = 0.0;
        for i in 0..240 {
            let mut pose = rest(&rig);
            let now = RopeMove {
                pants: 1.0,
                ..hangs(0.0, Vec3::ZERO)
            };
            // Rock is over the bear from the middle of the way to the paws on.
            for arm in 0..2 {
                assert_eq!(s.holds()[arm].is_some(), i > 0);
                s.keep_out(arm, 0.5, 1.0 / 60.0);
            }
            s.step(
                Some(now),
                false,
                Quat::IDENTITY,
                &mut pose,
                &rig,
                1.0 / 60.0,
            );
            if i > 120 {
                let y = pose.body.translation.y;
                (low, high) = (low.min(y), high.max(y));
                head = head.max((pose.head * Vec3::Z).y.abs());
                // The higher paw. The lower one is as short as an arm can be.
                let (from, to) = s.holds()[1].unwrap();
                let paw = pose.limbs[1].transform_point3(rig.limb_tip[1]);
                let paw = pose.body.transform_point3(paw);
                let part = from.distance(paw) / from.distance(to);
                assert!(part < 0.75, "{part} {from} {to} {paw}");
            }
        }
        assert!((0.012..0.05).contains(&(high - low)), "{}", high - low);
        assert!(head > 0.35, "{head}");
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
                false,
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
            s.step(
                now,
                i % 3 == 0,
                Quat::from_rotation_y(t),
                &mut pose,
                &rig,
                1.0 / 60.0,
            );
            assert!(pose.limbs.iter().all(|l| l.is_finite()), "step {i}");
        }
    }

    /// The way of a foot ahead of its joint, on a swing with this velocity.
    fn foot_ahead(velocity: Vec3) -> f32 {
        let rig = rig();
        let mut s = RopePose::default();
        let mut pose = rest(&rig);
        for _ in 0..120 {
            pose = rest(&rig);
            let now = Some(hangs(0.0, velocity));
            s.step(now, false, Quat::IDENTITY, &mut pose, &rig, 1.0 / 60.0);
        }
        let foot = pose.body * pose.limbs[2];
        foot.transform_vector3(rig.limb_tip[2]).z
    }

    #[test]
    fn the_legs_trail_the_way_down_and_lead_the_way_up() {
        let down = foot_ahead(Vec3::new(0.0, -4.0, 5.0));
        let up = foot_ahead(Vec3::new(0.0, 4.0, 5.0));
        assert!(down < 0.0 && up > 0.05, "down {down}, up {up}");
    }

    #[test]
    fn a_bear_that_lets_go_stretches_and_then_tucks() {
        let rig = rig();
        let mut s = RopePose::default();
        let mut long = Vec::new();
        for i in 0..200 {
            let mut pose = rest(&rig);
            let now = (i < 100).then(|| hangs(0.0, Vec3::new(0.0, 3.0, 6.0)));
            s.step(now, true, Quat::IDENTITY, &mut pose, &rig, 1.0 / 60.0);
            long.push(pose.limbs[2].transform_vector3(rig.limb_tip[2]).length());
        }
        let most = long[101..115].iter().copied().fold(0.0, f32::max);
        let least = long[115..135].iter().copied().fold(1.0, f32::min);
        assert!(least < 0.8 * most, "{most}, {least}");
    }

    #[test]
    fn a_bear_that_takes_the_rope_in_a_dive_comes_upright() {
        let rig = rig();
        let mut s = RopePose::default();
        let mut up = Vec3::Y;
        for _ in 0..20 {
            let mut pose = rest(&rig);
            pose.body.matrix3 = glam::Mat3A::from_rotation_x(2.1) * pose.body.matrix3;
            let now = Some(hangs(0.0, Vec3::ZERO));
            s.step(now, true, Quat::IDENTITY, &mut pose, &rig, 1.0 / 60.0);
            up = pose.body.transform_vector3(Vec3::Y).normalize();
        }
        assert!(up.y > 0.85, "{up}");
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
            s.step(now, i > 300, Quat::IDENTITY, &mut pose, &rig, 1.0 / 60.0);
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

    #[test]
    fn an_arm_that_goes_round_does_not_jump_at_the_grab() {
        let rig = rig();
        for (way, start) in [(1.0, 0.0), (-1.0, 0.0), (1.0, 2.0), (-1.0, 2.0)] {
            let mut s = RopePose::default();
            let mut last: Option<[Vec3; 2]> = None;
            for i in 0..60 {
                let mut pose = rest(&rig);
                // The arms go round on the pose below, as in a throw.
                let at = start + way * 0.2 * i as f32;
                for arm in 0..2 {
                    let joint = pose.limbs[arm].translation;
                    let turn = Quat::from_rotation_x(at);
                    pose.limbs[arm] = Affine3A::from_rotation_translation(turn, joint.into());
                }
                let now = (i >= 5).then_some(hangs(0.0, Vec3::new(0.0, -2.0, 3.0)));
                s.step(now, true, Quat::IDENTITY, &mut pose, &rig, 1.0 / 60.0);
                let ends = [0, 1].map(|i| pose.limbs[i].transform_point3(rig.limb_tip[i]));
                if let Some(last) = last {
                    for arm in 0..2 {
                        let step = ends[arm].distance(last[arm]);
                        assert!(step < 0.09, "way {way}, step {i}, arm {arm}: {step} m");
                    }
                }
                last = Some(ends);
            }
        }
    }

    #[test]
    fn the_feet_come_to_a_wall_and_off_it_softly() {
        let rig = rig();
        for n in [Vec3::NEG_Z, Vec3::Z, Vec3::X] {
            let mut s = RopePose::default();
            let mut last: Option<[Vec3; 2]> = None;
            for i in 0..200 {
                let mut pose = rest(&rig);
                // It swings, then its feet are on the wall for a while.
                let v = Vec3::new(0.0, 2.0, 4.0) * (i as f32 * 0.05).cos();
                let mut now = hangs(0.0, v);
                now.wall = (60..120).contains(&i).then_some(n);
                s.step(
                    Some(now),
                    false,
                    Quat::IDENTITY,
                    &mut pose,
                    &rig,
                    1.0 / 60.0,
                );
                let ends = [2, 3].map(|i| pose.limbs[i].transform_point3(rig.limb_tip[i]));
                if let Some(last) = last {
                    for foot in 0..2 {
                        let step = ends[foot].distance(last[foot]);
                        assert!(step < 0.07, "wall {n}, step {i}, foot {foot}: {step} m");
                    }
                }
                last = Some(ends);
            }
        }
    }
}

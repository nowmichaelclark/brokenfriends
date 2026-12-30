//! The strokes of a swimming bear (S-170), with no Godot types. `anim.rs`
//! mixes them with the other poses by [`SwimPose::weight`].
//!
//! - **At the surface: a dog paddle.** The body lies half forward, so the
//!   head stays out of the water. Each arm sweeps down and back (the power
//!   stroke) and comes forward again tucked in (the recovery). The limbs
//!   stroke in the order left arm, left leg, right arm, right leg, as
//!   swimming dogs do (Hub, "Swimming in land mammals").
//! - **Under water: a frog stroke.** The body lies along its way. Both
//!   arms sweep out and back together, the bear glides, the arms come
//!   forward under the chest, and the legs kick together.
//! - **Into the water.** A bear that comes with speed dives in: its body
//!   follows the way of the fall like an arrow, with the paws first. It
//!   stays an arrow until the water has slowed it, and then it strokes.
//! - **A turn.** The head goes first and the body follows it: it banks, bends
//!   to the side of the turn, and one arm pulls it around.
//! - **Rest.** A bear that does nothing treads water slowly. Under water it
//!   hangs loose, with its limbs out.
//! - **Fewer limbs.** Each limb that is left keeps its stroke. The body
//!   rolls and turns with the strokes of one side when the other side has
//!   no arm. A bear with no limbs wriggles like a tadpole.
//!
//! The limbs are stiff: a limb turns at its joint and gets a little shorter
//! when it is tucked in. All turns are in the space of the body, where the
//! limbs hang along -Y and the belly is +Z.

use crate::limbs::LimbSet;
use crate::spring::SecondOrder;
use glam::{Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// The tuning values of the strokes. The model copies them from its exported
/// fields. Angles in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwimAnimParams {
    /// Strokes each second of a bear that treads water.
    pub tread_rate: f32,
    /// Strokes each second at the paddle speed.
    pub paddle_rate: f32,
    /// Strokes each second at the paddle speed with jog.
    pub jog_rate: f32,
    /// Frog strokes each second at the speed under water.
    pub frog_rate: f32,
    /// How far the body tips forward when it treads water.
    pub tread_pitch: f32,
    /// How far the body tips forward when it paddles.
    pub paddle_pitch: f32,
    /// How far an arm reaches ahead in the dog paddle, from straight down.
    pub arm_reach: f32,
    /// How far an arm goes back in the dog paddle, from straight down.
    pub arm_back: f32,
    /// How far a leg swings to each side of its middle in a kick.
    pub leg_kick: f32,
    /// The body rolls this far with each arm stroke.
    pub roll: f32,
    /// The part of the body tilt that the head removes, to look ahead.
    pub head_level: f32,
    /// The body of a bear at the surface is this much higher than the
    /// collision shape, in metres, so that the eyes are out of the water.
    pub surface_lift: f32,
}

impl Default for SwimAnimParams {
    fn default() -> SwimAnimParams {
        SwimAnimParams {
            tread_rate: 0.8,
            paddle_rate: 1.9,
            jog_rate: 2.8,
            frog_rate: 1.05,
            tread_pitch: 25f32.to_radians(),
            paddle_pitch: 64f32.to_radians(),
            arm_reach: 72f32.to_radians(),
            arm_back: 35f32.to_radians(),
            leg_kick: 32f32.to_radians(),
            roll: 7f32.to_radians(),
            head_level: 0.85,
            surface_lift: 0.035,
        }
    }
}

/// What the movement code does with a bear in the water.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwimMove {
    /// The bear is under water.
    pub under: bool,
    /// The player pushes a direction, up or down.
    pub paddling: bool,
    pub jog: bool,
    /// The velocity in the water (the current does not count), in the world.
    pub velocity: Vec3,
    /// The swim speed at the surface or under water, in m/s: a full stroke.
    pub full_speed: f32,
}

/// The pose of the swim for one step.
#[derive(Clone, Copy, Debug)]
pub struct SwimPose {
    /// How much of the pose is the swim: 0 on land, 1 in the water.
    pub weight: f32,
    /// The turn of the body in model space.
    pub body: Quat,
    /// How far the middle of the body moves, in model space.
    pub shift: Vec3,
    /// Each limb: its turn at the joint in the space of the body, and its
    /// length (1 is the rest length).
    pub limbs: [(Quat, f32); 4],
    /// The head: pitch, yaw, roll.
    pub head: Vec3,
    /// How far the water bends the ears back.
    pub ears: f32,
}

/// The state of the strokes.
#[derive(Clone, Debug)]
pub struct SwimAnim {
    weight: f32,
    /// 1 under water, 0 at the surface.
    under: f32,
    /// 1 when the bear swims on, 0 when it rests.
    effort: f32,
    /// The place in the stroke, from 0 to 1.
    phase: f32,
    pitch: SecondOrder<f32>,
    /// 1 while the bear dives in as an arrow, 0 when it strokes.
    arrow: f32,
    /// The heading of the model in the step before, how far the body is behind
    /// it in a turn, and how hard the bear turns (1 is full to the left).
    heading: Option<f32>,
    behind: f32,
    turns: SecondOrder<f32>,
}

impl Default for SwimAnim {
    fn default() -> SwimAnim {
        SwimAnim {
            weight: 0.0,
            under: 0.0,
            effort: 0.0,
            phase: 0.0,
            pitch: SecondOrder::new(1.3, 0.85, 0.0, 0.0),
            arrow: 0.0,
            heading: None,
            behind: 0.0,
            turns: SecondOrder::new(2.2, 0.9, 0.0, 0.0),
        }
    }
}

/// The start of each stroke in a cycle, in the order of the limb arrays (left
/// arm, right arm, left leg, right leg).
const PADDLE_START: [f32; 4] = [0.0, 0.5, 0.75, 0.25];
/// The part of a dog paddle stroke that pushes.
const POWER_PART: f32 = 0.42;
/// Below this speed in the water (m/s), an arrow becomes a stroke.
const ARROW_SPEED: f32 = 1.5;
const SIDE: [f32; 4] = [1.0, -1.0, 1.0, -1.0];

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Moves `value` toward `target` with a rate for each second.
fn ease(value: &mut f32, target: f32, rate: f32, dt: f32) {
    *value += (target - *value) * (1.0 - (-rate * dt).exp());
}

/// The place of a paddling limb on its arc: 1 is ahead, 0 is behind. It is
/// quick on the way back and slower on the way ahead. The second value is how
/// much the limb is tucked in (0 to 1).
fn paddle_arc(u: f32) -> (f32, f32) {
    let u = u.rem_euclid(1.0);
    if u < POWER_PART {
        (1.0 - smooth(u / POWER_PART), 0.0)
    } else {
        let back = (u - POWER_PART) / (1.0 - POWER_PART);
        (smooth(back), (PI * back).sin())
    }
}

/// A limb raised by `ahead` in front of the belly and `out` to its side.
fn raise(side: f32, out: f32, ahead: f32) -> Quat {
    Quat::from_rotation_z(side * out) * Quat::from_rotation_x(-ahead)
}

/// The turns of an arm between two poses. An arm goes from behind to over the
/// head in front of the body, never on the shortest way, because that way can
/// change its side in one step.
pub fn between_arms(side: f32, from: Quat, to: Quat, k: f32) -> Quat {
    let angles = |q: Quat| {
        let d = q * -Vec3::Y;
        let ahead = d.z.atan2(-d.y);
        let ahead = if ahead < -1.9 { ahead + TAU } else { ahead };
        (ahead, (d.x * side).clamp(-1.0, 1.0).asin())
    };
    // `raise` with the sideways turn inside, so both angles are exact.
    let turn = |(ahead, out): (f32, f32)| {
        Quat::from_rotation_x(-ahead) * Quat::from_rotation_z(side * out)
    };
    let (a, b) = (angles(from), angles(to));
    // An arm that points to the side has no such way.
    let aside = |a: (f32, f32)| smooth((a.1.abs() - 0.75) / 0.4);
    let short = aside(a).max(aside(b));
    let rest_a = turn(a).inverse() * from;
    let rest_b = turn(b).inverse() * to;
    let over = turn((mix(a.0, b.0, k), mix(a.1, b.1, k))) * rest_a.slerp(rest_b, k);
    over.slerp(from.slerp(to, k), short).normalize()
}

/// An arm in the dog paddle. `pitch` is how far the body tips forward: the
/// arc is fixed in the water, not in the body.
fn paddle_arm(side: f32, u: f32, size: f32, pitch: f32, p: &SwimAnimParams) -> (Quat, f32) {
    let (ahead, tuck) = paddle_arc(u);
    let middle = 0.5 * (p.arm_reach - p.arm_back);
    let half = 0.5 * (p.arm_reach + p.arm_back) * size;
    let angle = middle + half * (2.0 * ahead - 1.0);
    let out = mix(0.26, 0.12, tuck);
    (raise(side, out, angle + pitch), 1.05 - 0.22 * tuck * size)
}

/// A leg in the dog paddle.
fn paddle_leg(side: f32, u: f32, size: f32, p: &SwimAnimParams) -> (Quat, f32) {
    let (ahead, tuck) = paddle_arc(u);
    let angle = 0.35 + p.leg_kick * size * (2.0 * ahead - 1.0);
    (raise(side, 0.14, angle), 1.0 - 0.15 * tuck * size)
}

/// Both arms in the frog stroke: reach, sweep out and back, glide, and come
/// forward under the chest. Each key pose turns on to the next, so the paw
/// pads never flip.
fn frog_arm(side: f32, u: f32) -> (Quat, f32) {
    let reach = raise(side, 0.22, 2.65);
    let out = Quat::from_rotation_z(side * 1.65) * Quat::from_rotation_x(-0.35);
    let back = raise(side, 0.30, 0.10);
    let under = raise(side, 0.10, 1.35);
    let u = u.rem_euclid(1.0);
    if u < 0.18 {
        (reach.slerp(out, smooth(u / 0.18 * 0.5) * 2.0), 1.08)
    } else if u < 0.36 {
        let k = (smooth(0.5 + (u - 0.18) / 0.36) - 0.5) * 2.0;
        (out.slerp(back, k), 1.05)
    } else if u < 0.55 {
        (back, 1.0)
    } else if u < 0.76 {
        let k = smooth((u - 0.55) / 0.42) * 2.0;
        (back.slerp(under, k), 1.0 - 0.2 * k)
    } else {
        let k = (smooth(0.5 + (u - 0.76) / 0.48) - 0.5) * 2.0;
        (under.slerp(reach, k), 0.8 + 0.28 * k)
    }
}

/// Both legs in the frog stroke: they open while the arms come forward, and
/// kick together when the arms reach.
fn frog_leg(side: f32, u: f32) -> (Quat, f32) {
    let u = u.rem_euclid(1.0);
    let open = if u < 0.45 {
        0.0
    } else if u < 0.82 {
        smooth((u - 0.45) / 0.37)
    } else {
        1.0 - smooth((u - 0.82) / 0.18)
    };
    (
        raise(side, 0.06 + 0.95 * open, 0.05 + 0.75 * open),
        1.0 - 0.18 * open,
    )
}

/// A limb of a bear that hangs loose under water.
fn loose(i: usize, u: f32) -> (Quat, f32) {
    let sway = (TAU * u + i as f32 * 1.7).sin();
    if i < 2 {
        (raise(SIDE[i], 0.95 + 0.14 * sway, 0.75), 1.0)
    } else {
        (raise(SIDE[i], 0.28 + 0.08 * sway, 0.40 + 0.10 * sway), 1.0)
    }
}

/// A limb of a bear that dives in: the arms together ahead of the head, the
/// legs together behind.
fn arrow_limb(i: usize) -> (Quat, f32) {
    if i < 2 {
        (raise(SIDE[i], 0.10, 3.0), 1.10)
    } else {
        (raise(SIDE[i], 0.02, -0.22), 1.06)
    }
}

impl SwimAnim {
    /// How much of the pose is the swim now, from 0 to 1.
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// How far the body tips forward now, in radians; 0 out of the water.
    pub fn body_pitch(&self) -> f32 {
        self.pitch.value() * self.weight
    }

    /// Moves the strokes by one step. `swim` is `None` out of the water.
    /// `plunge` is the velocity in the world of a bear in the air that goes
    /// into the water head first. `turn` is the turn of the model in the
    /// world.
    pub fn update(
        &mut self,
        p: &SwimAnimParams,
        swim: Option<&SwimMove>,
        plunge: Option<Vec3>,
        turn: Quat,
        limbs: LimbSet,
        dt: f32,
    ) -> SwimPose {
        ease(
            &mut self.weight,
            f32::from(swim.is_some() || plunge.is_some()),
            match (swim, plunge) {
                (_, Some(_)) => 12.0,
                (Some(_), _) => 7.0,
                _ => 4.0,
            },
            dt,
        );
        if self.weight < 1e-3 {
            self.weight = 0.0;
            if swim.is_none() {
                self.pitch.reset(0.0);
                self.under = 0.0;
            }
        } else if self.weight > 0.999 {
            self.weight = 1.0;
        }
        let m = swim.copied().unwrap_or_default();
        let v = turn.inverse() * plunge.unwrap_or(m.velocity);
        let along = Vec3::new(v.x, 0.0, v.z).length();
        let speed = v.length();
        let arrow = match swim {
            // The water takes the speed, and the arrow opens.
            Some(_) if self.arrow > 0.0 => ((speed - ARROW_SPEED) / 0.8).clamp(0.0, 1.0),
            Some(_) => 0.0,
            None => f32::from(plunge.is_some()),
        };
        let rate = if arrow > self.arrow { 16.0 } else { 7.0 };
        ease(&mut self.arrow, arrow, rate, dt);
        if self.arrow < 1e-3 {
            self.arrow = 0.0;
        }
        let arrow = self.arrow;
        ease(&mut self.under, f32::from(m.under), 5.0, dt);
        ease(&mut self.effort, f32::from(m.paddling), 6.0, dt);
        let (under, effort) = (self.under, self.effort);

        // The strokes. A bear that pushes at a wall still strokes.
        let paddle = if m.jog { p.jog_rate } else { p.paddle_rate };
        let frog = p.frog_rate * if m.jog { 1.45 } else { 1.0 };
        let rate = mix(
            mix(p.tread_rate, paddle, effort),
            mix(0.4 * p.tread_rate, frog, effort),
            under,
        );
        if swim.is_some() {
            self.phase = (self.phase + rate * dt).fract();
        }
        let wave = TAU * self.phase;

        // The body: half forward at the surface; along its way under water.
        let full = m.full_speed.max(0.1);
        let moving = (speed / (0.5 * full)).clamp(0.0, 1.0);
        let climb = if speed > 0.05 {
            v.y.atan2(along.max(0.02)).clamp(-1.25, 1.25)
        } else {
            0.0
        };
        let surface_pitch = mix(p.tread_pitch, p.paddle_pitch, effort);
        let hover_pitch = 0.7;
        let under_pitch = mix(hover_pitch, FRAC_PI_2 - climb, moving * effort);
        // An arrow points along its way, and its nose goes down a moment
        // ahead of the fall.
        let along_way = along.atan2(v.y - 1.2 * f32::from(plunge.is_some()));
        // The water holds a long body: it turns up slower than it turned over.
        let quick = if plunge.is_some() { 3.4 } else { 2.0 };
        let stroke_pitch = mix(surface_pitch, under_pitch, under);
        self.pitch
            .tune(mix(1.3, quick, arrow), mix(0.85, 0.9, arrow), 0.0);
        let pitch = self.pitch.update(
            dt,
            mix(stroke_pitch, along_way.clamp(0.3, 2.7), smooth(arrow)),
        );

        // A turn: the model turns at once, and the body comes after it.
        let ahead = turn * Vec3::Z;
        let heading = ahead.x.atan2(ahead.z);
        let last = self.heading.replace(heading).filter(|_| swim.is_some());
        let turned = last.map_or(0.0, |last| (heading - last + PI).rem_euclid(TAU) - PI);
        self.behind = (self.behind + turned) * (-7.0 * dt).exp();
        self.behind = self.behind.clamp(-0.9, 0.9);
        let turns = self
            .turns
            .update(dt, (self.behind / 0.7).clamp(-1.0, 1.0))
            .clamp(-1.0, 1.0);

        // The body rolls toward the arm that pulls. With an arm on one side
        // only, each pull also turns the bear, and it swings back.
        let pull = |i: usize| {
            if !limbs.has(i) {
                return 0.0;
            }
            let u = (self.phase + PADDLE_START[i]).fract();
            if u < POWER_PART {
                (PI * u / POWER_PART).sin()
            } else {
                -0.35 * (PI * (u - POWER_PART) / (1.0 - POWER_PART)).sin()
            }
        };
        let uneven = pull(0) - pull(1);
        let one_sided = limbs.arms() == 1;
        let roll_size = mix(0.4, 1.0, effort) * mix(1.0, 0.35, under);
        let roll = p.roll * uneven * roll_size * if one_sided { 1.7 } else { 1.0 };
        let mut yaw = if one_sided {
            -0.16 * uneven * effort
        } else {
            0.0
        };
        yaw -= self.behind;
        let mut flex = 0.0;
        if limbs.count() == 0 {
            // No limbs: the body waves from side to side, and up and down a
            // little.
            yaw = 0.42 * wave.sin() * mix(0.35, 1.0, effort);
            flex = 0.16 * (wave + 1.2).sin() * mix(0.35, 1.0, effort);
        }
        let bank = Quat::from_rotation_z(-turns * mix(0.25, 0.6, under));
        let body = Quat::from_rotation_y(yaw)
            * bank
            * Quat::from_rotation_x(pitch + flex)
            * Quat::from_rotation_y(roll);

        // The body goes up and down a little with the strokes.
        let bob = (1.0 - under) * mix(0.004, 0.007, effort) * (2.0 * wave).sin();
        let surge = under * effort * 0.018 * (wave - 1.0).sin();
        let shift = Vec3::new(0.0, (1.0 - under) * p.surface_lift + bob, 0.0) * (1.0 - arrow)
            + Quat::from_rotation_x(pitch) * Vec3::Y * surge;

        let mut out = [(Quat::IDENTITY, 1.0); 4];
        for (i, limb) in out.iter_mut().enumerate() {
            let side = SIDE[i];
            let u = self.phase + PADDLE_START[i];
            let size = mix(0.45, 1.0, effort);
            let (dog, frog) = if i < 2 {
                (
                    paddle_arm(side, u, size, pitch, p),
                    frog_arm(side, self.phase),
                )
            } else {
                (paddle_leg(side, u, size, p), frog_leg(side, self.phase))
            };
            let rest = loose(i, self.phase);
            let deep = (
                rest.0.slerp(frog.0, effort).normalize(),
                mix(rest.1, frog.1, effort),
            );
            let stroke = (
                dog.0.slerp(deep.0, under).normalize(),
                mix(dog.1, deep.1, under),
            );
            // In a turn the legs bend to its side, the arm there pulls down and
            // back, and the other one sweeps wide.
            let k = turns.abs() * mix(0.5, 1.0, under);
            let stroke = if i >= 2 {
                (
                    Quat::from_rotation_z(0.75 * turns * under) * stroke.0,
                    stroke.1,
                )
            } else {
                let pulls = if turns * side > 0.0 {
                    raise(side, 0.55, 1.0)
                } else {
                    raise(side, 1.15, 1.5)
                };
                (stroke.0.slerp(pulls, 0.75 * k).normalize(), stroke.1)
            };
            let dive = arrow_limb(i);
            *limb = (
                if i < 2 {
                    between_arms(side, stroke.0, dive.0, arrow)
                } else {
                    stroke.0.slerp(dive.0, arrow).normalize()
                },
                mix(stroke.1, dive.1, arrow),
            );
        }

        // The head looks ahead, and down a little under water.
        let level = p.head_level.clamp(0.0, 1.0) * mix(mix(1.0, 0.8, under), 0.25, arrow);
        let head = Vec3::new(
            (-level * pitch).clamp(-1.35, 0.4),
            (-0.6 * (yaw + self.behind) + 0.8 * self.behind + 0.3 * turns).clamp(-0.9, 0.9),
            0.0,
        );
        SwimPose {
            weight: self.weight,
            body,
            shift,
            limbs: out,
            head,
            ears: (0.35 * v.z).clamp(-0.2, 0.45),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn swim(m: SwimMove, limbs: LimbSet, steps: usize) -> (SwimAnim, Vec<SwimPose>) {
        let p = SwimAnimParams::default();
        let mut a = SwimAnim::default();
        let poses = (0..steps)
            .map(|_| a.update(&p, Some(&m), None, Quat::IDENTITY, limbs, DT))
            .collect();
        (a, poses)
    }

    fn paddle() -> SwimMove {
        SwimMove {
            under: false,
            paddling: true,
            jog: false,
            velocity: Vec3::new(0.0, 0.0, 0.8),
            full_speed: 0.8,
        }
    }

    fn dive(velocity: Vec3) -> SwimMove {
        SwimMove {
            under: true,
            velocity,
            full_speed: 0.95,
            ..paddle()
        }
    }

    /// The tip of a limb in model space, relative to its joint.
    fn tip(p: &SwimPose, i: usize) -> Vec3 {
        p.body * p.limbs[i].0 * Vec3::NEG_Y * p.limbs[i].1
    }

    #[test]
    fn the_body_lies_forward_at_the_surface_and_flat_under_water() {
        let (a, _) = swim(paddle(), LimbSet::ALL, 240);
        assert!((a.body_pitch() - 64f32.to_radians()).abs() < 0.05);
        let (a, _) = swim(dive(Vec3::Z), LimbSet::ALL, 240);
        assert!((a.body_pitch() - FRAC_PI_2).abs() < 0.05);
        // Straight down: head first.
        let (a, _) = swim(dive(Vec3::new(0.0, -0.9, 0.0)), LimbSet::ALL, 240);
        assert!(a.body_pitch() > 2.5, "{}", a.body_pitch());
        let (a, _) = swim(dive(Vec3::new(0.0, 0.9, 0.0)), LimbSet::ALL, 240);
        assert!(a.body_pitch() < 0.6, "{}", a.body_pitch());
    }

    #[test]
    fn a_dog_paddle_pulls_back_under_the_body_and_the_arms_take_turns() {
        let (_, poses) = swim(paddle(), LimbSet::ALL, 360);
        let late = &poses[240..];
        for i in 0..2 {
            let z: Vec<f32> = late.iter().map(|p| tip(p, i).z).collect();
            let (lo, hi) = z
                .iter()
                .fold((9.0f32, -9.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
            assert!(hi > 0.75 && lo < -0.35, "arm {i}: {lo} to {hi}");
            // The paws stay below the shoulders.
            assert!(late.iter().all(|p| tip(p, i).y < -0.1));
        }
        // One arm is ahead while the other is behind.
        let product: f32 = late
            .iter()
            .map(|p| (tip(p, 0).z - 0.25) * (tip(p, 1).z - 0.25))
            .sum();
        assert!(product < 0.0);
    }

    #[test]
    fn a_frog_stroke_is_even_and_no_limb_goes_through_the_body() {
        let (_, poses) = swim(dive(Vec3::Z), LimbSet::ALL, 360);
        for p in &poses[240..] {
            for (i, side) in SIDE.into_iter().enumerate() {
                let t = p.limbs[i].0 * Vec3::NEG_Y;
                // Out to its own side, or in front of the belly: not
                // through the body.
                assert!(t.x * side > 0.0 || t.z > 0.3, "limb {i}: {t:?}");
                assert!(t.z > -0.35, "limb {i} behind the back: {t:?}");
            }
            let (l, r) = (p.limbs[0].0 * Vec3::NEG_Y, p.limbs[1].0 * Vec3::NEG_Y);
            assert!((l.x + r.x).abs() < 0.01 && (l.y - r.y).abs() < 0.01);
        }
    }

    #[test]
    fn no_limb_jumps_from_one_step_to_the_next() {
        for m in [paddle(), dive(Vec3::Z), dive(Vec3::new(0.0, -0.9, 0.3))] {
            let (_, poses) = swim(m, LimbSet::ALL, 360);
            for w in poses.windows(2) {
                for i in 0..4 {
                    let d = w[0].limbs[i].0.angle_between(w[1].limbs[i].0);
                    assert!(d < 0.42, "limb {i} turned {d} in one step");
                }
            }
        }
    }

    #[test]
    fn a_bear_with_one_arm_turns_with_each_pull_and_one_with_no_limbs_waves() {
        let swing = |limbs: LimbSet| {
            let (_, poses) = swim(paddle(), limbs, 360);
            poses[240..]
                .iter()
                .map(|p| (p.body * Vec3::Y).x.abs())
                .fold(0.0f32, f32::max)
        };
        let all = swing(LimbSet::ALL);
        let one = swing(LimbSet::ALL.with(0, false));
        let none = (0..4).fold(LimbSet::ALL, |s, i| s.with(i, false));
        assert!(one > all + 0.05, "{one} {all}");
        assert!(swing(none) > one, "{}", swing(none));
    }

    #[test]
    fn out_of_the_water_the_swim_has_no_weight() {
        let p = SwimAnimParams::default();
        let (mut a, _) = swim(paddle(), LimbSet::ALL, 120);
        let mut last = 1.0;
        for _ in 0..130 {
            last = a
                .update(&p, None, None, Quat::IDENTITY, LimbSet::ALL, DT)
                .weight;
        }
        assert_eq!(last, 0.0);
        assert_eq!(a.body_pitch(), 0.0);
    }
}

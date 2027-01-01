//! The procedural animation of the bear (R18), with no Godot types.
//! Unit tests cover this module.
//!
//! The bear has no skeleton and no animation clips. In each physics
//! step, [`BearAnim::update`] reads where the bear is and gives a
//! [`Pose`]: one transform for each part. The movement code stays in
//! control. The animation only follows it.
//!
//! The pose is a sum of layers, as in the talk "Animation Bootcamp: An
//! Indie Approach" (David Rosen, GDC 2014). The code is our own.
//! - **The stride wheel.** The distance that the bear moves turns a
//!   wheel. The place on the wheel (the phase) tells each leg when to
//!   stand and when to swing. A fast bear makes longer strides, and its
//!   feet are on the ground for a shorter part of the stride.
//! - **Planted feet.** A foot that stands stays at one place in the
//!   world. A ray finds the ground for each step. A foot slips on low
//!   grip and sinks into soft ground.
//! - **Aim IK.** A teddy bear has no knees or elbows. Each limb turns at
//!   its joint toward its target and stretches a little. IK (inverse
//!   kinematics) finds the turn of a limb from the place of its end.
//! - **The body.** It bounces with the steps, tilts with acceleration,
//!   leans with the slope and squashes on a landing.
//! - **Contacts and springs** (`anim/limb.rs`). A limb either holds a place
//!   in the world, or springs move it. Each one starts where the other one
//!   ends, so no change of the pose jumps.
//! - **The way into a move and out of it.** Paws come up to a wall before the
//!   bear is there, legs reach for the ground before it lands, the body gives
//!   by the speed of the landing and leans against each start, stop and turn
//!   (`anim/arms.rs`, `anim/body.rs`, `anim/feet.rs`).
//! - **Springs.** The head, the ears, the hump and the paws follow
//!   their targets through springs ([`SecondOrder`]), so the bear is
//!   soft and floppy.
//! - **Gaits.** The limbs that the bear has set the gait (`limbs.rs`).
//!   With one leg, the bear hops. Without legs, it lies on its belly and
//!   pulls with its arms, drags itself with one arm, or wriggles.
//! - **Holds on a wall.** Each hand and foot holds one place on the
//!   wall. When the body moves too far from it, the limb steps to a new
//!   place that a fan of rays finds. The hands step in turn, and the
//!   body hangs from them.
//! - **The swim** (`anim_swim.rs`). In water, the body turns onto its
//!   belly and the limbs stroke: a dog paddle at the surface, a frog
//!   stroke under water.
//!
//! Model space: the origin is between the feet, Y is up, the bear looks
//! along +Z and its left side is +X.

// The limbs and the feet are small arrays with fixed places. A loop
// over the index is the clear way to read them.
#![allow(clippy::needless_range_loop)]

mod arms;
mod ball;
mod blocked;
mod body;
mod bonk;
mod feet;
mod life;
pub(crate) mod limb;
mod seat;
#[cfg(test)]
mod tests;
mod wall;

use self::arms::{Air, WallAhead};
use self::ball::Ball;
use self::blocked::Blocked;
use self::body::{slope_height, smooth_noise, BodyNow};
use self::bonk::Bonk;
use self::feet::{leg_wave, probe, Foot, FootState};
use self::life::{Life, Rest};
use self::limb::{angles_near, turn_toward, Limb};
use self::seat::Somersault;
use self::wall::{Hold, HoldState, OnWall};
use crate::anim_swim::{between_arms, SwimAnim, SwimAnimParams, SwimMove};
use crate::bear_shape::PartId;
use crate::climb::{Hit, Surface};
use crate::flow::{MoveState, MoveView};
use crate::limbs::{Gait, GaitProfile, LimbSet};
use crate::spring::SecondOrder;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// The arms and the legs, in the order of the limb arrays.
pub const LIMBS: [PartId; 4] = [
    PartId::LeftArm,
    PartId::RightArm,
    PartId::LeftLeg,
    PartId::RightLeg,
];

/// The side of each limb: +1 is left (+X), -1 is right.
const SIDE: [f32; 4] = [1.0, -1.0, 1.0, -1.0];

/// If the bear moves more than this distance in one step, it is a jump
/// to a new place (for example a restart). The animation starts again.
const TELEPORT_M: f32 = 1.0;
/// A limb that comes to a slope turns no faster than this, in radians each
/// second.
const LIMB_TURN: f32 = 27.0;

/// The height of the middle of the bear above its feet, in metres: half of
/// its height (`HALF_HEIGHT` of the bear).
const SWIM_MIDDLE_M: f32 = 0.20;

/// The radius of the collision capsule of the bear (`bear.rs`), in metres.
const BODY_RADIUS: f32 = 0.11;

/// How short and how long a pulling arm of a bear that lies may get. The
/// shoulder passes close over the paw, so the arm has to get short.
const CRAWL_STRETCH: (f32, f32) = (0.58, 1.2);
/// A bear that ducks bends forward by this angle, in radians, and gets lower
/// by this part.
const DUCK_PITCH: f32 = 1.25;
const DUCK_SQUASH: f32 = 0.26;

/// How short and how long a leg may get. A short leg is a bent leg.
const LEG_STRETCH: (f32, f32) = (0.48, 1.14);

/// How short and how long an arm on a wall may get.
const WALL_STRETCH: (f32, f32) = (0.55, 1.3);

/// The bear is "on the ground" for this time after it leaves the floor.
/// A bump in the ground must not start the air pose.
const AIR_DELAY_S: f32 = 0.08;

/// The ground below the feet: a [`Surface`] that also knows how soft
/// it is.
pub trait Ground: Surface {
    /// Gives the softness at a hit: 0 is firm, 1 is loose sand.
    fn softness(&mut self, hit: &Hit) -> f32;
}

/// The fixed points of the bear that the animation needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rig {
    /// The joint of the body in model space. The body node sits there.
    pub body_joint: Vec3,
    /// The point between the hips, relative to the body joint. The body
    /// tilts around it.
    pub hip_pivot: Vec3,
    /// The joint of each limb, relative to the body joint.
    pub limb_joint: [Vec3; 4],
    /// The end of each limb (paw or sole), relative to its joint.
    pub limb_tip: [Vec3; 4],
    /// The centre of the hump, relative to the body joint.
    pub hump_centre: Vec3,
    /// The radius of the part of the body that moves with the hump.
    pub hump_radius: f32,
}

impl Rig {
    /// Makes a rig from the joint and the tip of each part, in model
    /// space. The tip of the body is the centre of its hump.
    pub fn from_points(points: impl IntoIterator<Item = (PartId, Vec3, Vec3)>) -> Option<Rig> {
        let points: Vec<_> = points.into_iter().collect();
        let find = |id: PartId| points.iter().find(|p| p.0 == id).map(|p| (p.1, p.2));
        let (body_joint, hump) = find(PartId::Body)?;
        let mut limb_joint = [Vec3::ZERO; 4];
        let mut limb_tip = [Vec3::ZERO; 4];
        for (i, id) in LIMBS.into_iter().enumerate() {
            let (joint, tip) = find(id)?;
            limb_joint[i] = joint - body_joint;
            limb_tip[i] = tip - joint;
        }
        let hip_y = 0.5 * (limb_joint[2].y + limb_joint[3].y);
        Some(Rig {
            body_joint,
            hip_pivot: Vec3::new(0.0, hip_y, 0.0),
            limb_joint,
            limb_tip,
            hump_centre: hump - body_joint,
            hump_radius: 0.34 * body_joint.y,
        })
    }

    /// Gives the place below a foot (0 left, 1 right) when the bear
    /// stands, in model space.
    fn foot_home(&self, foot: usize) -> Vec3 {
        let home = self.body_joint + self.limb_joint[2 + foot] + self.limb_tip[2 + foot];
        Vec3::new(home.x, 0.0, home.z)
    }

    /// Gives the height of the hips above the ground when the bear stands.
    fn hip_height(&self) -> f32 {
        self.body_joint.y + self.hip_pivot.y
    }
}

/// The tuning values of the animation. The model copies them from its
/// exported fields. Lengths are in metres, angles in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimParams {
    /// The length of one full stride (two steps) of a bear that stands.
    pub stride_base: f32,
    /// The stride gets this much longer for each m/s of speed.
    pub stride_per_speed: f32,
    /// How far the body moves while one foot stands.
    pub stance_length: f32,
    /// The height of a step.
    pub step_height: f32,
    /// The time of a step when the bear stands and moves a foot back
    /// below its hip, in seconds.
    pub idle_step_time: f32,
    /// A foot of a bear that stands steps when it is this far from the
    /// place below its hip.
    pub idle_step_distance: f32,
    /// The distance from the middle of the sole to the toes. A foot that
    /// is not below the hip stands on its toes or its heel.
    pub foot_half_length: f32,
    /// How far the body moves up and down with the steps.
    pub bob_height: f32,
    /// How far the body rolls toward the foot that stands.
    pub waddle: f32,
    /// How far the hips turn with the legs.
    pub twist: f32,
    /// The forward lean for each m/s of speed.
    pub speed_lean: f32,
    /// The tilt for each m/s² of acceleration.
    pub accel_tilt: f32,
    /// The forward lean of a bear that stands.
    pub idle_slump: f32,
    /// How far a bear that stands sways.
    pub idle_sway: f32,
    /// The part of the slope that the body leans with (0 to 1).
    pub slope_lean: f32,
    /// The frequency of the tilt spring, in Hz.
    pub tilt_frequency: f32,
    /// The damping of the tilt spring.
    pub tilt_damping: f32,
    /// The squash speed for each m/s of landing speed.
    pub land_squash: f32,
    /// The stretch speed at the start of a jump.
    pub jump_stretch: f32,
    /// The frequency of the squash spring, in Hz.
    pub squash_frequency: f32,
    /// The damping of the squash spring.
    pub squash_damping: f32,
    /// How deep a foot sinks into loose sand.
    pub sink_depth: f32,
    /// The part of the body movement that a foot with no grip slides.
    pub slip_amount: f32,
    /// With this grip or more, a foot does not slip.
    pub firm_grip: f32,
    /// How far the arms swing at the walk speed.
    pub arm_swing: f32,
    /// The frequency of the paw springs, in Hz.
    pub arm_frequency: f32,
    /// The damping of the paw springs.
    pub arm_damping: f32,
    /// How far a paw stays behind for each m/s² of acceleration.
    pub arm_inertia: f32,
    /// The part of the body tilt that the head removes, to stay level.
    pub head_level: f32,
    /// How far the head turns into a turn, for each rad/s.
    pub head_turn: f32,
    /// The frequency of the head spring, in Hz.
    pub head_frequency: f32,
    /// The damping of the head spring.
    pub head_damping: f32,
    /// How far an ear bends for each m/s² of acceleration.
    pub ear_flop: f32,
    /// The frequency of the ear springs, in Hz.
    pub ear_frequency: f32,
    /// The damping of the ear springs.
    pub ear_damping: f32,
    /// How far the hump moves for each m/s² of acceleration.
    pub hump_wobble: f32,
    /// The frequency of the hump spring, in Hz.
    pub hump_frequency: f32,
    /// The damping of the hump spring.
    pub hump_damping: f32,
    /// How high the body goes in a hop on one leg.
    pub hop_height: f32,
    /// The part of a hop in which the foot stands.
    pub hop_duty: f32,
    /// How far the body leans over the leg in a hop.
    pub hop_lean: f32,
    /// How far the arms go out for balance in a hop.
    pub hop_arms_out: f32,
    /// How far a bear without legs tips forward onto its belly.
    pub lie_angle: f32,
    /// The height of the hips above the ground when the bear lies.
    pub lie_height: f32,
    /// The part of the belly tilt that the head removes, to look ahead.
    pub lie_head: f32,
    /// In a crawl, a paw lands at this part of the arm length from the
    /// shoulder, in front of it.
    pub crawl_reach: f32,
    /// How far the body rolls along its length in a crawl or a drag.
    pub drag_roll: f32,
    /// How far the body turns from side to side in a wriggle.
    pub wriggle_yaw: f32,
    /// How far the body rolls along its length in a wriggle.
    pub wriggle_roll: f32,
    /// On a wall, a hand reaches up this part of the arm length.
    pub hand_reach: f32,
    /// On a wall, a hand or a foot steps when it is this far from its place.
    pub hold_step: f32,
    /// The time of a step of a hand on a wall, in seconds.
    pub hand_step_time: f32,
    /// The time of a step of a foot on a wall, in seconds.
    pub foot_step_time: f32,
    /// The distance between the rays of the fan of a hand.
    pub fan_spread: f32,
    /// How far a hand or a foot comes off the wall in a step.
    pub hold_lift: f32,
    /// The part of the hand movement that the body follows on a wall.
    pub hang_follow: f32,
    /// How far the body hangs below the hands, and more for each hand that
    /// is in a step.
    pub hang_sag: f32,
    /// The roll of the body on a wall for each metre between the heights
    /// of the hands.
    pub hang_roll: f32,
    /// The strokes in the water.
    pub swim: SwimAnimParams,
}

impl Default for AnimParams {
    fn default() -> AnimParams {
        AnimParams {
            stride_base: 0.13,
            stride_per_speed: 0.165,
            stance_length: 0.11,
            step_height: 0.03,
            idle_step_time: 0.14,
            idle_step_distance: 0.025,
            foot_half_length: 0.035,
            bob_height: 0.008,
            waddle: 0.07,
            twist: 0.05,
            speed_lean: 0.035,
            accel_tilt: 0.006,
            idle_slump: 0.03,
            idle_sway: 0.012,
            slope_lean: 0.4,
            tilt_frequency: 2.2,
            tilt_damping: 0.45,
            land_squash: 0.9,
            jump_stretch: 1.5,
            squash_frequency: 3.5,
            squash_damping: 0.35,
            sink_depth: 0.015,
            slip_amount: 0.6,
            firm_grip: 0.7,
            arm_swing: 0.45,
            arm_frequency: 3.5,
            arm_damping: 0.5,
            arm_inertia: 0.0015,
            head_level: 0.6,
            head_turn: 0.04,
            head_frequency: 3.0,
            head_damping: 0.5,
            ear_flop: 0.012,
            ear_frequency: 5.5,
            ear_damping: 0.25,
            hump_wobble: 0.0004,
            hump_frequency: 4.5,
            hump_damping: 0.3,
            hop_height: 0.035,
            hop_duty: 0.45,
            hop_lean: 6f32.to_radians(),
            hop_arms_out: 34f32.to_radians(),
            lie_angle: 77f32.to_radians(),
            lie_height: 0.065,
            lie_head: 0.75,
            crawl_reach: 0.9,
            drag_roll: 9f32.to_radians(),
            wriggle_yaw: 14f32.to_radians(),
            wriggle_roll: 11f32.to_radians(),
            hand_reach: 0.42,
            hold_step: 0.055,
            hand_step_time: 0.16,
            foot_step_time: 0.14,
            fan_spread: 0.035,
            hold_lift: 0.03,
            hang_follow: 0.4,
            hang_sag: 0.01,
            hang_roll: 3.0,
            swim: SwimAnimParams::default(),
        }
    }
}

/// What the movement code does with the bear now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimMode {
    /// The bear walks, jumps or falls.
    Ground,
    /// The bear is on a wall. `travel` is the distance that it climbed.
    Climb { travel: f32 },
    /// The bear moves from a wall onto a ledge.
    Mantle,
    /// The bear floats, or it is under water.
    Swim(SwimMove),
}

/// What the animation reads in each step.
#[derive(Clone, Copy, Debug)]
pub struct AnimInput {
    /// The time of the step in seconds.
    pub dt: f32,
    /// The place and the turn of the model in the world (no scale).
    pub model: Affine3A,
    /// The bear stands on a floor.
    pub on_floor: bool,
    /// The normal of that floor, in the world.
    pub floor_normal: Vec3,
    pub mode: AnimMode,
    /// The limbs that the bear has.
    pub limbs: LimbSet,
    /// What the limbs can do (the cell of the gait table).
    pub profile: GaitProfile,
    /// What the bear does, what it did before, and the forces on it.
    pub view: MoveView,
}

/// The transforms of the parts for one step.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// The body, relative to the model.
    pub body: Affine3A,
    /// The turn of the head at the neck.
    pub head: Quat,
    /// The turn of the left and the right ear at its base.
    pub ears: [Quat; 2],
    /// Each limb, relative to the body, in the order of [`LIMBS`].
    pub limbs: [Affine3A; 4],
    /// How far the hump moves, in the space of the body.
    pub hump: Vec3,
    /// How far each paw or foot turns at its own end, in the space of its
    /// limb: a foot lies flat on a slope with it. The model bends the end of
    /// the limb by this.
    #[allow(dead_code)] // The model reads it when its limbs bend.
    pub ends: [Quat; 4],
}

/// The tuning values of the way into a move and out of it. Lengths are in
/// metres, times in seconds, angles in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    /// The strides of a walk and of a run are longer by these factors.
    pub walk_stride: f32,
    pub run_stride: f32,
    /// The lean of a fast bear, as a factor of `speed_lean`.
    pub speed_lean: f32,
    /// The lean against a start and a stop, as a factor of `accel_tilt`.
    pub accel_lean: f32,
    /// The lean into a turn, as a factor of `accel_tilt`.
    pub turn_lean: f32,
    /// How far a paw stays behind a start, as a factor of `arm_inertia`, in
    /// radians.
    pub arm_drag: f32,
    /// How far the arms go out when the bear loses its balance.
    pub balance_out: f32,
    /// How fast the body rocks when the bear stumbles.
    pub stumble: f32,
    /// The paws come up this long before the bear is at a wall.
    pub reach_time: f32,
    /// The legs reach for the ground this long before a landing.
    pub brace_time: f32,
    /// The part of the landing speed that the body goes on down with.
    pub land_give: f32,
    /// The deepest that the body goes down in a landing.
    pub land_deepest: f32,
    /// The frequency of the body when it gives, in Hz.
    pub give_frequency: f32,
    /// The same after a very hard landing: the bear comes up slowly.
    pub give_slow: f32,
    /// The damping of the body when it gives.
    pub give_damping: f32,
    /// How far the body tips forward for each metre that it gives.
    pub give_pitch: f32,
    /// The body stays behind the feet of a jump with this speed.
    pub jump_push: f32,
    /// How far ahead of the hips the feet go for each m/s² of a stop.
    pub brake_step: f32,
    /// The part of a quick turn that the body follows later.
    pub turn_lag: f32,
    /// The look into a turn, as a factor of `head_turn`.
    pub head_lead: f32,
    /// How far a bear that stands moves its weight from side to side.
    pub weight_shift: f32,
    /// How near to the wall the belly is.
    pub hug: f32,
    /// The least part of a stride in which a foot stands, in a walk and in a
    /// run.
    pub walk_duty: f32,
    pub run_duty: f32,
    /// How much shorter the steps are on the steepest ground.
    pub steep_steps: f32,
    /// The bounce of all gaits on two legs, and how much more a run has, as
    /// factors of `bob_height`.
    pub bounce: f32,
    pub run_bounce: f32,
    /// The turn of the hips in a run, as a factor of `twist`.
    pub run_twist: f32,
    /// On a wall, a hand reaches this much further than `hand_reach`, and a
    /// step is this much longer than `hold_step`.
    pub wall_reach: f32,
    pub wall_step: f32,
    /// How far the body goes to the side and down while a hand reaches.
    pub wall_sway: f32,
    pub wall_sag: f32,
    /// How hard the arm pulls the body on, as a part of the climb speed.
    pub wall_pull: f32,
    /// The part of [`Pose::ends`] that the model shows. At 0 the feet are as
    /// stiff as the legs, and they roll over their heels and toes.
    pub flat_feet: f32,
    /// The time that the bear needs to get up over its hands and knees, and
    /// how low its hips are at the start.
    pub rise_time: f32,
    pub rise_low: f32,
    /// The height of the hips of a bear that sits.
    pub seat_height: f32,
    /// The ball of a bear that rolls: its middle over the joint of the body,
    /// the radius of its back, and how much longer it is than round.
    pub ball_middle: f32,
    pub ball_radius: f32,
    pub ball_length: f32,
}

impl Default for Flow {
    fn default() -> Flow {
        Flow {
            walk_stride: 1.0,
            run_stride: 1.2,
            walk_duty: 0.51,
            run_duty: 0.21,
            bounce: 1.35,
            steep_steps: 0.35,
            speed_lean: 2.3,
            accel_lean: 4.5,
            turn_lean: 3.4,
            arm_drag: 14.0,
            balance_out: 1.15,
            stumble: 2.2,
            reach_time: 0.16,
            brace_time: 0.26,
            land_give: 0.24,
            land_deepest: 0.086,
            give_frequency: 2.9,
            give_slow: 1.5,
            give_damping: 0.55,
            give_pitch: 6.0,
            jump_push: 1.5,
            brake_step: 0.0022,
            turn_lag: 0.5,
            head_lead: 1.6,
            weight_shift: 0.031,
            hug: 0.022,
            run_bounce: 2.0,
            run_twist: 2.6,
            wall_reach: 1.08,
            wall_step: 1.45,
            wall_sway: 0.016,
            wall_sag: 0.014,
            wall_pull: 0.45,
            flat_feet: 0.0,
            rise_time: 0.62,
            rise_low: 0.055,
            seat_height: 0.050,
            ball_middle: 0.018,
            ball_radius: 0.082,
            ball_length: 0.040,
        }
    }
}

/// What the animation knows about this step.
#[derive(Clone, Copy, Debug)]
struct Now {
    dt: f32,
    mode: AnimMode,
    /// The bear walks, jumps or falls.
    mode_ground: bool,
    origin: Vec3,
    turn: Quat,
    to_model: Quat,
    heading: f32,
    /// The move of the model in this step.
    step: Vec3,
    velocity: Vec3,
    velocity_m: Vec3,
    accel_m: Vec3,
    /// The speed on the ground plane.
    speed: f32,
    limbs: LimbSet,
    /// The normal of the ground, smoothed, in model space.
    normal_m: Vec3,
    /// What the movement says about this step.
    view: MoveView,
    /// The bear slides on its seat.
    slides: bool,
    /// The bear flies: nothing carries it.
    flies: bool,
}

/// The animation state of one bear.
#[derive(Clone, Debug)]
pub struct BearAnim {
    /// The tuning values of the way into a move and out of it.
    pub flow: Flow,
    started: bool,
    time: f32,
    last_origin: Vec3,
    velocity: Vec3,
    /// The smoothed acceleration in the world.
    acceleration: Vec3,
    last_heading: f32,
    turn_rate: f32,
    /// The place on the stride wheel, from 0 to 1.
    phase: f32,
    /// The part of the stride in which a foot stands.
    duty: f32,
    /// 1 when the bear moves on the ground, 0 when it stands.
    moving: f32,
    /// The bear walked in the last step.
    walked: bool,
    /// How much of the bounce of the steps is on.
    on_feet: f32,
    /// The limbs, with the springs of those that hold nothing.
    limbs: [Limb; 4],
    /// The places where the bear stands: the feet, or the paws in a
    /// crawl. [`contact_limb`] gives the limb of each.
    feet: [Foot; 2],
    /// A foot pushes the bear off the ground for this time.
    push_off: [f32; 2],
    last_plant: Vec3,
    /// The gait of the last step.
    gait: Gait,
    /// 1 when the bear lies on its belly, 0 when it stands.
    lie: f32,
    /// How much of the sway of a walk is on, and the lean of a hop.
    walk: f32,
    hop_lean: f32,
    /// How much the arms swing with the legs. It ends softly in the air.
    arm_swing: f32,
    /// The hands and the feet on a wall, in the order of [`LIMBS`].
    holds: [Hold; 4],
    /// The bear gallops up a slope, and the place on its stride (0 to 1).
    gallops: bool,
    gallop: f32,
    /// The bear was on a wall in the last step.
    was_climbing: bool,
    /// The time since the bear took hold of the wall.
    grab_time: f32,
    /// The bear came to the wall at a run, and its feet run on up the wall.
    runs_up: bool,
    /// The number of ray casts of the holds, for the tests.
    hold_casts: usize,
    /// How far the body is from the middle of the bear, in model space.
    hang: SecondOrder<Vec3>,
    /// The way over an edge: its time, the two steps, and their starts.
    edge_time: f32,
    edge_step: [Option<Vec3>; 2],
    edge_from: [Vec3; 2],
    /// This hand let go of the edge.
    edge_off: [bool; 2],
    /// The leg that comes over the edge first.
    edge_first: usize,
    /// The place on the edge that a hand still has to take.
    edge_hand: [Option<Vec3>; 2],
    /// The time since the bear left the floor.
    air_time: f32,
    grounded: bool,
    /// The largest fall speed since the bear left the floor.
    fall_speed: f32,
    /// The time since the bear fell that fast.
    fall_age: f32,
    /// The speed of the last landing.
    last_hit: f32,
    air: Air,
    wall: WallAhead,
    roll: Somersault,
    /// 1 when the bear starts to get up from the ground, 0 when it is up.
    rise: f32,
    /// The bear slid or rolled in the last step.
    was_carried: bool,
    /// The bear landed in this step: the feet start steps in their middle.
    landed: bool,
    /// The time that a dive goes on when the water is reached, in seconds.
    dives: f32,
    /// The time that is left for a bear that swam to wade out, in seconds.
    swam: f32,
    /// 1 when the bear just lost its balance.
    balance: f32,
    /// 1 while the bear stumbles after its own weight, 0 when it is steady.
    trips: f32,
    /// 1 on ground that is not even.
    rough: f32,
    /// How far ahead of the hips the feet go now, in model space.
    brace_shift: Vec3,
    /// A hit on a wall, and a limb that is gone.
    ball: Ball,
    bonk: Bonk,
    blocked: Blocked,
    /// The life in a bear that does nothing.
    rest: Rest,
    /// The smoothed slip of the feet (0 to 1).
    slip: f32,
    tilt: SecondOrder<Vec2>,
    height: SecondOrder<f32>,
    /// How far the body gives, in metres down.
    give: SecondOrder<f32>,
    /// How far the body is behind the way that the bear looks.
    yaw_spring: SecondOrder<f32>,
    yaw: f32,
    squash: SecondOrder<f32>,
    normal: SecondOrder<Vec3>,
    /// The way up of the body in the world.
    up: SecondOrder<Vec3>,
    head: SecondOrder<Vec3>,
    ears: [SecondOrder<Vec2>; 2],
    hump: SecondOrder<Vec3>,
    /// The strokes in the water.
    swim: SwimAnim,
}

impl Default for BearAnim {
    fn default() -> BearAnim {
        let p = AnimParams::default();
        let flow = Flow::default();
        BearAnim {
            flow,
            started: false,
            time: 0.0,
            last_origin: Vec3::ZERO,
            velocity: Vec3::ZERO,
            acceleration: Vec3::ZERO,
            last_heading: 0.0,
            turn_rate: 0.0,
            phase: 0.0,
            duty: 0.6,
            moving: 0.0,
            walked: false,
            on_feet: 0.0,
            limbs: [Limb::default(); 4],
            feet: [Foot::default(); 2],
            push_off: [0.0; 2],
            last_plant: Vec3::ZERO,
            gait: Gait::Walk,
            lie: 0.0,
            walk: 1.0,
            hop_lean: 0.0,
            arm_swing: 0.0,
            holds: [Hold {
                pos: Vec3::ZERO,
                state: HoldState::Free { retry: 0.0 },
                speed: Vec3::ZERO,
            }; 4],
            gallops: false,
            gallop: 0.0,
            was_climbing: false,
            grab_time: 0.0,
            runs_up: false,
            hold_casts: 0,
            hang: SecondOrder::new(3.0, 0.6, 0.0, Vec3::ZERO),
            edge_time: 0.0,
            edge_step: [None; 2],
            edge_from: [Vec3::ZERO; 2],
            edge_off: [false; 2],
            edge_first: 0,
            edge_hand: [None; 2],
            air_time: 0.0,
            grounded: false,
            fall_speed: 0.0,
            fall_age: 0.0,
            last_hit: 0.0,
            air: Air::default(),
            wall: WallAhead::default(),
            roll: Somersault::default(),
            rise: 0.0,
            was_carried: false,
            landed: false,
            dives: 0.0,
            swam: 0.0,
            balance: 0.0,
            trips: 0.0,
            rough: 0.0,
            brace_shift: Vec3::ZERO,
            ball: Ball::default(),
            bonk: Bonk::default(),
            blocked: Blocked::default(),
            rest: Rest::default(),
            slip: 0.0,
            tilt: SecondOrder::new(p.tilt_frequency, p.tilt_damping, 0.0, Vec2::ZERO),
            height: SecondOrder::new(4.0, 0.8, 0.0, 0.0),
            give: SecondOrder::new(flow.give_frequency, flow.give_damping, 0.0, 0.0),
            yaw_spring: SecondOrder::new(3.2, 0.6, 0.0, 0.0),
            yaw: 0.0,
            squash: SecondOrder::new(p.squash_frequency, p.squash_damping, 0.0, 0.0),
            normal: SecondOrder::new(2.5, 0.9, 0.0, Vec3::Y),
            up: SecondOrder::new(4.5, 0.9, 0.0, Vec3::Y),
            head: SecondOrder::new(p.head_frequency, p.head_damping, 0.0, Vec3::ZERO),
            ears: [SecondOrder::new(p.ear_frequency, p.ear_damping, 0.0, Vec2::ZERO); 2],
            hump: SecondOrder::new(p.hump_frequency, p.hump_damping, 0.0, Vec3::ZERO),
            swim: SwimAnim::default(),
        }
    }
}

/// Gives the length of one full stride at a speed.
pub fn stride_length(speed: f32, slip: f32, p: &AnimParams) -> f32 {
    let length = p.stride_base + p.stride_per_speed * speed.max(0.0);
    // On slippery ground, the bear makes shorter, faster steps.
    (length * (1.0 - 0.4 * slip.clamp(0.0, 1.0))).max(0.02)
}

/// Gives the part of the stride in which a foot stands. Above 0.5 is a
/// walk: one foot is always on the ground. Below 0.5 is a run.
pub fn duty_factor(stride: f32, p: &AnimParams) -> f32 {
    (p.stance_length / stride.max(0.02)).clamp(0.2, 0.65)
}

/// A scale of `stretch` along the unit direction `dir` only.
fn stretch_along(dir: Vec3, stretch: f32) -> Mat3 {
    Mat3::IDENTITY + Mat3::from_cols(dir * dir.x, dir * dir.y, dir * dir.z) * (stretch - 1.0)
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The part of the way to a target for one step of exponential smoothing.
fn blend(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// The bear is on its feet, or it will be.
fn mode_walks(view: &MoveView) -> bool {
    matches!(
        view.state,
        MoveState::Stand | MoveState::Walk | MoveState::Run
    )
}

/// How much ground with the normal `n` goes up along the way `v` (the tangent
/// of the angle). Both are in model space.
fn rise_along(n: Vec3, v: Vec3) -> f32 {
    -flat(v).normalize_or_zero().dot(n) / n.y.max(0.3)
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// The distance from the centre of the bear to the wall in model space,
/// while it climbs (the hold distance of `climb.rs`).
const WALL_Z: f32 = 0.12;

/// Gives the limb (an index of [`LIMBS`]) that stands on the ground at
/// contact `c` (0 or 1) in a gait. `None`: the gait has no contact
/// there.
pub fn contact_limb(gait: Gait, c: usize) -> Option<usize> {
    match gait {
        Gait::Walk => Some(2 + c),
        Gait::Hop { leg } => (c == leg).then_some(2 + leg),
        Gait::ArmCrawl => Some(c),
        Gait::OneArmDrag { arm } => (c == arm).then_some(arm),
        Gait::Wriggle => None,
    }
    .filter(|_| c < 2)
}

impl Rig {
    /// Gives where a point of the body (relative to the body joint) is
    /// when the bear lies on its belly, in model space.
    fn lie_point(&self, p: &AnimParams, local: Vec3) -> Vec3 {
        let pivot = self.body_joint + self.hip_pivot;
        let low = Vec3::new(pivot.x, p.lie_height, pivot.z);
        low + Quat::from_rotation_x(p.lie_angle) * (local - self.hip_pivot)
    }

    /// Gives the place on the ground of contact `c` in a gait, in model
    /// space. In a crawl, the paw lands in front of the shoulder.
    fn contact_home(&self, p: &AnimParams, gait: Gait, c: usize) -> Option<Vec3> {
        let limb = contact_limb(gait, c)?;
        if limb >= 2 {
            let mut home = self.foot_home(c);
            if let Gait::Hop { .. } = gait {
                // One leg stands below the middle of the body.
                home.x *= 0.3;
            }
            return Some(home);
        }
        let shoulder = self.lie_point(p, self.limb_joint[limb]);
        let reach = p.crawl_reach * self.limb_tip[limb].length();
        let ahead = (reach * reach - shoulder.y * shoulder.y).max(0.0).sqrt();
        Some(Vec3::new(
            shoulder.x + SIDE[limb] * 0.02,
            0.0,
            shoulder.z + ahead,
        ))
    }
}

/// The height of the body in a hop at a place `phase` of the hop, from
/// -0.25 (the foot pushes) to 1 (the top of the hop).
fn hop_lift(phase: f32, duty: f32) -> f32 {
    if phase >= duty {
        (PI * (phase - duty) / (1.0 - duty).max(0.05)).sin()
    } else {
        -0.25 * (PI * phase / duty.max(0.05)).sin()
    }
}

impl BearAnim {
    /// Starts again at the next update: the feet plant below the hips.
    pub fn reset(&mut self) {
        self.started = false;
    }

    /// Makes the pose for one physics step.
    pub fn update(
        &mut self,
        rig: &Rig,
        p: &AnimParams,
        input: &AnimInput,
        ground: &mut dyn Ground,
    ) -> Pose {
        let dt = input.dt.clamp(1e-4, 0.1);
        let origin = Vec3::from(input.model.translation);
        let turn = Quat::from_mat3a(&input.model.matrix3).normalize();
        let to_model = turn.inverse();
        let forward = turn * Vec3::Z;
        let heading = if flat(forward).length() > 0.2 {
            forward.x.atan2(forward.z)
        } else {
            self.last_heading
        };
        let gait = input.profile.gait;
        if !self.started || origin.distance(self.last_origin) > TELEPORT_M {
            self.restart(rig, p, gait, origin, turn, heading);
            let fell = input.view.before == MoveState::Tumble && input.view.time < 0.1;
            if fell && mode_walks(&input.view) && gait == Gait::Walk {
                self.rise = 1.0;
            }
        }
        self.time = (self.time + dt) % 4096.0;
        self.tune(p);
        let new_gait = gait != self.gait;
        self.gait = gait;

        // The speed and the acceleration come from the movement of the
        // model. This works in all modes, also on a wall.
        let step = origin - self.last_origin;
        let velocity = step / dt;
        let acceleration = ((velocity - self.velocity) / dt).clamp_length_max(60.0);
        self.acceleration = self.acceleration.lerp(acceleration, blend(25.0, dt));
        let before = self.velocity;
        self.velocity = velocity;
        self.last_origin = origin;
        let mode_ground = input.mode == AnimMode::Ground;
        let speed = flat(velocity).length();
        let turned = crate::motion::angle_difference(self.last_heading, heading);
        self.last_heading = heading;
        let turn_target = if mode_ground { turned / dt } else { 0.0 };
        self.turn_rate += (turn_target - self.turn_rate) * blend(15.0, dt);

        let swim_move = match input.mode {
            AnimMode::Swim(m) => Some(m),
            _ => None,
        };
        // Out of the water onto a beach: the bear lies in it, so the paws go
        // down first and push, and the hips come up over the feet.
        if swim_move.is_some() {
            // A bear that only wades through deep places does not lie down.
            self.swam = if self.swim.weight() > 0.75 { 0.3 } else { 0.0 };
        } else if self.swam > 0.0 {
            self.swam -= dt;
            if mode_ground && input.on_floor && gait == Gait::Walk {
                self.rise = self.rise.max(0.85);
                self.swam = 0.0;
            }
        }
        let in_air = mode_ground && !input.on_floor;
        let mut plunge = self.plunge(&input.view, in_air, origin, ground);
        if plunge.is_some() {
            self.dives = 0.2;
        } else if in_air && self.dives > 0.0 {
            // The paws are in the water already, and the dive goes on.
            self.dives -= dt;
            plunge = Some(input.view.velocity);
        } else {
            self.dives = 0.0;
        }
        let swim = self
            .swim
            .update(&p.swim, swim_move.as_ref(), plunge, turn, input.limbs, dt);

        // On the floor or in the air. The water stops a fall: the bear does
        // not squash when it wades out.
        let slides = Self::slides(&input.view, mode_ground);
        let rolls = mode_ground && input.view.state == MoveState::Roll;
        let shoulder = if self.air.lead == 0 { -1.0 } else { 1.0 };
        self.roll
            .update(dt, rolls.then_some(input.view.part), shoulder);
        // The seat or the back carries the bear, not its feet.
        let carried = slides || rolls || (mode_ground && input.on_floor && self.roll.is_over());
        if swim_move.is_some() || carried {
            self.air_time = AIR_DELAY_S;
            if self.fall_speed > 1.0 && carried && !self.was_carried {
                // The landing goes on as a slide or a roll.
                let hit = self.fall_speed;
                self.squash
                    .kick((0.5 * hit * p.land_squash).clamp(0.0, 3.5));
                self.give.kick(0.4 * hit * self.flow.land_give);
                self.head.kick(Vec3::new(0.3 * hit, 0.0, 0.0));
            }
            self.fall_speed = 0.0;
        } else if input.mode == AnimMode::Mantle {
            // The feet are on the edge when the way over it ends.
            self.air_time = 0.0;
            self.fall_speed = 0.0;
        } else if input.on_floor {
            self.air_time = 0.0;
        } else {
            self.air_time += dt;
            // The speed just before the ground counts. A rope can stop a fast
            // fall long before the bear lands.
            let falls = (-velocity.y).max(0.0);
            if falls > 0.8 * self.fall_speed {
                self.fall_age = 0.0;
                self.fall_speed = self.fall_speed.max(falls);
            } else {
                self.fall_age += dt;
                if self.fall_age > 0.1 {
                    self.fall_speed += (falls - self.fall_speed) * blend(14.0, dt);
                }
            }
        }
        // A jump is in the air at once. A bump in the ground is not.
        let jumps = !input.on_floor && velocity.y > 1.0;
        let grounded = mode_ground && self.air_time < AIR_DELAY_S && !jumps;
        let normal_target = if grounded {
            (to_model * input.floor_normal).normalize_or(Vec3::Y)
        } else {
            Vec3::Y
        };
        let normal = self.normal.update(dt, normal_target).normalize_or(Vec3::Y);
        let now = Now {
            dt,
            mode: input.mode,
            mode_ground,
            origin,
            turn,
            to_model,
            heading,
            step,
            velocity,
            velocity_m: to_model * velocity,
            accel_m: to_model * self.acceleration,
            speed,
            limbs: input.limbs,
            normal_m: normal,
            view: input.view,
            slides,
            flies: mode_ground && !grounded && !carried,
        };
        self.was_carried = carried;
        if slides && input.view.bump > 0.25 {
            // A bump goes through the seat, the head and the arms.
            let hit = input.view.bump.min(4.0);
            self.give.kick(0.30 * hit);
            self.squash.kick((0.5 * hit * p.land_squash).min(2.0));
            self.head.kick(Vec3::new(0.45 * hit, 0.0, 0.0));
            for arm in 0..2 {
                self.limbs[arm].kick(Vec2::new(-0.6 * hit, 1.1 * hit));
            }
        }

        let mut homes = [0, 1].map(|c| rig.contact_home(p, gait, c));
        if gait.lies() {
            // The bear lies along the slope, so its paws land along it.
            let pivot = flat(rig.body_joint + rig.hip_pivot);
            let below =
                pivot + Vec3::Y * (p.lie_height / normal.y.max(0.2)) - normal * p.lie_height;
            let lean = Quat::from_rotation_arc(Vec3::Y, normal);
            for home in homes.iter_mut().flatten() {
                *home = flat(below + lean * (*home - pivot));
            }
        } else if let Gait::Walk = gait {
            // A bear that is not sure of its balance stands wide. Across a
            // slope, the feet stay near each other.
            let across = smooth(normal.x.abs() / 0.55);
            for (c, home) in homes.iter_mut().enumerate() {
                if let Some(home) = home {
                    home.x *= 1.0 - 0.45 * across;
                    let stance = self.rest.stance[c];
                    home.x += SIDE[c] * 0.014 * self.balance + stance.x;
                    home.z += stance.y;
                }
            }
        }
        self.changes(p, &now, grounded, before, new_gait, homes, ground);
        self.bonk(&now, ground);
        self.roll_ball(&now, p.lie_angle);

        // The stride wheel turns with the distance on the ground.
        let walk = 1.0 + (self.flow.walk_stride - 1.0) * smooth((speed - 0.3) / 0.8);
        let long = walk + (self.flow.run_stride - walk) * smooth((speed - 1.3) / 1.2);
        // Steep ground takes shorter steps: a short leg does not reach far up.
        let rise = (rise_along(normal, now.velocity_m)).abs();
        let steep = smooth(rise / 0.85);
        let long = long * (1.0 - self.flow.steep_steps * steep);
        // A stumble is a row of quick small steps, with the feet apart.
        let trips = f32::from(input.view.stumble && grounded);
        let rate = if trips > self.trips { 25.0 } else { 5.0 };
        self.trips += (trips - self.trips) * blend(rate, dt);
        if grounded {
            self.trips = self.trips.max(self.bonk.staggers());
        }
        let long = long * (1.0 - 0.34 * self.trips);
        let stride =
            long * stride_length(speed, self.slip, p) * input.profile.stride_scale.max(0.1);
        self.duty = match gait {
            Gait::Hop { .. } => p.hop_duty.clamp(0.2, 0.8),
            Gait::OneArmDrag { .. } => 0.6,
            Gait::Walk => {
                // A walk always has a foot on the ground: that is its weight.
                // A run flies, but each foot still takes the body for a while.
                let f = &self.flow;
                let run = smooth((speed - 1.5) / 1.2);
                let least = f.walk_duty + (f.run_duty - f.walk_duty) * run;
                let most = 0.4 + (0.075 - 0.4) * smooth(rise / 0.6);
                duty_factor(stride, p).max(least).min(most / stride)
            }
            _ => duty_factor(stride, p),
        };
        let phase_step = if grounded {
            // A bear that lies pulls itself along the slope.
            let length = if gait.lies() {
                step.length()
            } else {
                flat(step).length()
            };
            length / stride
        } else {
            0.0
        };
        self.phase = (self.phase + phase_step).fract();
        // A slow gait is "moving" at a lower speed.
        let slow = input.profile.speed_scale.clamp(0.05, 1.0);
        let moving_target = if grounded {
            (speed / (0.5 * slow)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.moving += (moving_target - self.moving) * blend(10.0, dt);
        let brake = if grounded {
            flat(-now.accel_m * self.flow.brake_step).clamp_length_max(0.05)
        } else {
            Vec3::ZERO
        };
        let rate = if brake.length() > self.brace_shift.length() {
            25.0
        } else {
            4.0
        };
        self.brace_shift = self.brace_shift.lerp(brake, blend(rate, dt));
        self.balance *= (-1.9 * dt).exp();
        let unsteady = 1.0 - input.view.balance.clamp(0.0, 1.0);
        self.balance = self.balance.max(unsteady).max(self.trips);
        self.rough *= (-0.9 * dt).exp();
        if grounded {
            self.step_feet(p, homes, &now, slow, stride, phase_step, ground);
        }
        self.look_down(&now, ground);
        self.look_ahead(rig, &now, ground);
        // Paws that a hit throws around do not reach for the wall.
        self.wall.near *= 1.0 - self.bonk.busy();
        let ease = |v: &mut f32, to: f32, rate: f32| *v += (to - *v) * blend(rate, dt);
        let lies = f32::from(gait.lies() && mode_ground);
        ease(&mut self.lie, lies, 5.0);
        ease(&mut self.walk, f32::from(gait == Gait::Walk), 10.0);

        // The hands and the feet on a wall, and over its edge.
        let mut on_wall = OnWall::default();
        let climbing = matches!(input.mode, AnimMode::Climb { .. });
        if climbing {
            on_wall = self.climb_holds(rig, p, &now, ground);
        } else {
            self.was_climbing = false;
        }
        if input.mode == AnimMode::Mantle {
            on_wall.targets = self.over_edge(rig, &now, ground);
        } else {
            self.edge_time = 0.0;
        }

        // The body.
        // Off the ground, the bounce ends softly.
        ease(&mut self.on_feet, f32::from(grounded), 18.0);
        let on = self.on_feet;
        let gait_weight = self.moving * on;
        let walk_weight = gait_weight * self.walk;
        let mut life = self.live(dt, &now);
        self.bonk_life(&mut life);
        let running = ((0.5 - self.duty) / 0.25).clamp(0.0, 1.0);
        let mid_stance = self.phase - 0.5 * self.duty;
        let speed_part = (speed / 2.0).min(1.0);
        let bob = match gait {
            Gait::Hop { leg } => {
                let p_leg = (self.phase + 0.5 * leg as f32).fract();
                gait_weight * p.hop_height * hop_lift(p_leg, self.duty)
            }
            // A walk is highest in the middle of a stance. A run is
            // lowest there. A bear that lies bobs less.
            _ => {
                gait_weight
                    * p.bob_height
                    * self.flow.bounce
                    * (0.5 + 0.5 * speed_part)
                    * (1.0 - (1.0 + self.flow.run_bounce) * running)
                    * (1.0 - 0.5 * self.lie)
                    * (2.0 * TAU * mid_stance).cos()
            }
        };
        let height = self.height_goal(rig, p, &now, homes, normal);
        let height = self.height.update(dt, height) + bob - self.flow.rise_low * self.rise_low();
        // A hard landing takes longer to come up from.
        let hard = smooth((self.last_hit - 4.4) / 2.2);
        let rate =
            self.flow.give_frequency + (self.flow.give_slow - self.flow.give_frequency) * hard;
        self.give
            .tune(rate, self.flow.give_damping + 0.25 * hard, 0.0);
        let give = self.give.update(dt, 0.0);
        // The deeper the body is, the harder it gets.
        let deepest = self.flow.land_deepest.max(0.01);
        let give = if give > 0.0 {
            // The hips never go into the ground.
            (give / (1.0 + give / (2.0 * deepest))).min(0.72 * rig.hip_height())
        } else {
            give.max(-0.02)
        };
        let pull = self.pull(gait_weight * self.lie * (1.0 - self.ball.weight));
        let squash = self.squash.update(dt, 0.0).clamp(-0.2, 0.35)
            + life.breath
            + on_wall.squash
            + pull.squash
            + now.view.duck * DUCK_SQUASH * (1.0 - self.lie)
            + self.ball.squash(p.lie_angle);
        let hang = self.hang.update(dt, on_wall.hang).clamp_length_max(0.07)
            + Vec3::new(0.0, pull.up, pull.ahead);

        let goal = self.slam_lean(self.lean_goal(p, &now, &on_wall));
        let tilt = self
            .tilt
            .update(dt, goal.clamp_length_max(if slides { 1.25 } else { 0.9 }))
            .clamp_length_max(1.3);
        let hop_lean = match gait {
            // The body leans over the leg that it stands on.
            Gait::Hop { leg } => -SIDE[2 + leg] * p.hop_lean * on,
            _ => 0.0,
        };
        ease(&mut self.hop_lean, hop_lean, 10.0);
        ease(
            &mut self.arm_swing,
            walk_weight * (1.0 - self.wall.near),
            14.0,
        );
        let calm = self.rest.calm;
        let sway = calm * p.idle_sway;
        let pitch = tilt.x
            + give.max(0.0) * self.flow.give_pitch * (1.0 - self.lie)
            + sway * 0.6 * smooth_noise(self.time * 0.31, 50.0)
            + life.pitch
            + 1.15 * self.rise_pitch()
            + now.view.duck * DUCK_PITCH * (1.0 - self.lie);
        let roll = tilt.y - walk_weight * p.waddle * (TAU * mid_stance).cos()
            + life.roll
            + sway * smooth_noise(self.time * 0.43, 60.0)
            + self.hop_lean;
        let wave = TAU * self.phase;
        let twist = match gait {
            // The hips turn with the leg that goes ahead, more in a run.
            Gait::Walk => {
                let size = p.twist * (1.0 + (self.flow.run_twist - 1.0) * running);
                -walk_weight * size * leg_wave(self.phase, self.duty)
            }
            Gait::Wriggle => {
                gait_weight * (1.0 - self.ball.weight) * p.wriggle_yaw * wave.sin() + self.ball.sway
            }
            _ => pull.yaw,
        };
        // A quick turn: the body comes a moment later than the way it looks.
        self.yaw_spring.shift(-turned * self.flow.turn_lag);
        let lag = self.yaw_spring.update(dt, on_wall.twist);
        self.yaw = if mode_ground || climbing {
            lag.clamp(-0.8, 0.8)
        } else {
            lag.clamp(-0.8, 0.8) * (1.0 - swim.weight)
        };
        // A roll along the length of a body that lies.
        let spin = self.lie
            * (1.0 - self.ball.weight)
            * gait_weight
            * match gait {
                Gait::Wriggle => p.wriggle_roll * (wave + 1.0).sin(),
                Gait::OneArmDrag { arm } => SIDE[arm] * p.drag_roll * (0.5 - 0.5 * wave.cos()),
                Gait::ArmCrawl => 0.5 * p.drag_roll * wave.sin(),
                _ => 0.0,
            };
        // A bear that lies, lies along the slope.
        let lean_to = Vec3::Y.lerp(normal, self.lie).normalize_or(Vec3::Y);
        let lean = Quat::from_rotation_arc(Vec3::Y, lean_to);
        // A roll goes over one shoulder.
        let ball = self.roll.ball;
        let over = self.roll.side * ball * 0.38 * (0.5 * self.roll.angle).sin();
        let pitch = pitch + pull.pitch;
        let tip = pitch + self.lie * p.lie_angle;
        let ends = Quat::from_rotation_z(roll) * Quat::from_rotation_y(spin);
        // The way around of a roll stays out of the change into the water:
        // that change takes the shorter side, and the shorter side flips in
        // the middle of a roll.
        let around =
            ends.inverse() * Quat::from_rotation_x(self.roll.angle + self.ball.angle) * ends;
        let body_turn = (lean
            * Quat::from_rotation_y(twist + self.yaw + life.turn - over)
            * Quat::from_rotation_z(-0.6 * over)
            * Quat::from_rotation_z(-0.8 * self.ball.sway)
            * Quat::from_rotation_x(tip)
            * ends)
            .normalize()
            .slerp(swim.body, swim.weight)
            * around;
        let body_turn = body_turn.normalize();
        // A squash makes the body shorter and wider. The hips come down
        // by the same part, so the feet stay on the ground.
        let scale = Vec3::new(1.0 + 0.5 * squash, 1.0 - squash, 1.0 + 0.5 * squash);
        let sag = give + squash * rig.hip_height() * (1.0 - self.lie);
        // The hips go back when the body gives, so the weight stays over
        // the feet.
        let back = -0.35 * give.max(0.0);
        let body_place = rig.body_joint + Vec3::new(life.shift, height - sag, back) + hang;
        // In the water, the body turns around the middle of the bear.
        let middle = Vec3::new(0.0, SWIM_MIDDLE_M, 0.0);
        let from_pivot = (middle - rig.body_joint - rig.hip_pivot) * scale;
        let swim_place = middle + swim.shift - body_turn * from_pivot - rig.hip_pivot;
        let body_place = body_place.lerp(swim_place, swim.weight);
        let body_place = self.ball_place(
            rig,
            body_place,
            body_turn,
            tip + self.roll.angle + self.ball.angle,
        );
        // The movement turns the whole bear onto a slope or a wall quickly.
        // The body takes a moment to come along, so nothing jerks.
        let up = self.up.update(dt, turn * Vec3::Y).normalize_or(Vec3::Y);
        let late = Quat::from_rotation_arc(Vec3::Y, (to_model * up).normalize_or(Vec3::Y));
        let from_middle = body_place + rig.hip_pivot - middle;
        let body_place = middle + late * from_middle - rig.hip_pivot;
        let body_turn = (late * body_turn).normalize();
        let body_place = if grounded {
            let low = self.too_high(rig, &now, homes, body_place, body_turn);
            self.height.shift(-low);
            body_place - Vec3::Y * low
        } else {
            body_place
        };
        // A wall makes the body flat from its side.
        let (flatten, to_wall) = self.bonk.flatten();
        let place = Affine3A::from_translation(body_place + rig.hip_pivot + to_wall)
            * Affine3A::from_mat3(
                flatten * Mat3::from_quat(body_turn) * Mat3::from_diagonal(scale),
            )
            * Affine3A::from_translation(-rig.hip_pivot);
        let body = BodyNow {
            place,
            to_local: body_turn.inverse(),
            pitch: (pitch + self.lie * p.lie_angle) * (1.0 - swim.weight),
            roll,
            walk: walk_weight,
            calm,
            life,
        };

        // The limbs.
        let swims = swim_move.is_some();
        let world_up = to_model * Vec3::Y;
        let mut limbs = [Affine3A::IDENTITY; 4];
        let mut ends = [Quat::IDENTITY; 4];
        let body_inverse = place.inverse();
        for i in 0..4 {
            let joint = place.transform_point3(rig.limb_joint[i]);
            let rest = rig.limb_tip[i];
            let rest_length = rest.length().max(1e-4);
            let rest_dir = rest / rest_length;
            let contact = self.contact(i, &on_wall, homes, &now, rig, p, joint);
            let (dir, length) = match contact {
                Some((target, limits)) => {
                    let mut to = target - joint;
                    let on = match input.mode {
                        AnimMode::Climb { .. } => Some(turn * -Vec3::Z),
                        _ if grounded => Some(self.feet[i % 2].normal),
                        _ => None,
                    };
                    if let (true, Some(on)) = (i >= 2, on) {
                        // The turn of the leg moves the sole, and the sole
                        // turns the leg: two rounds are enough.
                        let last = self.limbs[i].now();
                        for _ in 0..2 {
                            let dir = (body.to_local * to).normalize_or(rest_dir);
                            let leg = Quat::from_rotation_arc(last * rest_dir, dir) * last;
                            let sole = self.sole_roll(on, turn * body_turn * leg, p);
                            to = target + to_model * sole - joint;
                            // A foot next to the hip has no direction: the leg
                            // stays below the body. A bear that just got up is
                            // not upright yet, so "below" is that of the world.
                            if grounded {
                                let above = to.dot(world_up) + 0.40 * rest_length;
                                to -= world_up * above.max(0.0);
                            }
                        }
                    }
                    let mut dir = (body.to_local * to).normalize_or(rest_dir);
                    if self.was_climbing && (self.gallops || self.grab_time < 0.25) {
                        // The bear comes to a slope fast, and its body turns at
                        // once. The limb gets there a moment later.
                        let last = self.limbs[i].now() * rest_dir;
                        let past = Vec3::new(SIDE[i] * 0.6, 0.0, 0.8);
                        dir = turn_toward(last, dir, past, LIMB_TURN * dt);
                    }
                    let length = (to.length() / rest_length).clamp(limits.0, limits.1);
                    self.limbs[i].follow(SIDE[i], dir, length, dt);
                    (dir, length)
                }
                None if swims => {
                    // The strokes take the limb over from where it is, and
                    // leave it to its springs where they are.
                    let (stroke, length) = swim.limbs[i];
                    if swim.weight > 0.98 {
                        self.limbs[i].follow(SIDE[i], stroke * rest_dir, length, dt);
                    }
                    self.limbs[i].still(SIDE[i])
                }
                None if i < 2 => {
                    let (angles, length) = if slides {
                        self.seat_arm(i, &now, &body)
                    } else if self.roll.angle != 0.0 {
                        self.ball_arm(i)
                    } else {
                        self.arm_goal(i, rig, p, &now, &body)
                    };
                    let feel = self.arm_feel(p);
                    let (dir, length) = self.limbs[i].swing(SIDE[i], angles, length, feel, dt);
                    (self.walk_swing(i, dir, p, speed_part), length)
                }
                None => {
                    let (angles, length) = if slides {
                        self.seat_leg(i - 2, &now, &body)
                    } else if self.roll.angle != 0.0 {
                        self.ball_leg(i - 2)
                    } else {
                        self.slam_leg(i - 2, self.leg_goal(i - 2, rig, &body))
                    };
                    let feel = if self.roll.ball > 0.0 { 5.8 } else { 4.2 };
                    self.limbs[i].swing(SIDE[i], angles, length, (feel, 0.62), dt)
                }
            };
            let mut local = self.limbs[i].aim(SIDE[i], rest_dir, dir, dt);
            if swim.weight > 0.0 {
                let stroke = swim.limbs[i].0;
                local = if i < 2 {
                    between_arms(SIDE[i], local, stroke, swim.weight)
                } else {
                    local.slerp(stroke, swim.weight).normalize()
                };
                if swim.weight > 0.98 {
                    self.limbs[i].turned(local);
                }
            }
            let length = length + (swim.limbs[i].1 - length) * swim.weight;
            let mut in_model = Affine3A::from_mat3_translation(
                Mat3::from_quat(body_turn * local) * stretch_along(rest_dir, length),
                joint,
            );
            let rolls = carried && self.roll.ball > 0.0;
            if (i < 2 && grounded || rolls) && contact.is_none() {
                // At the end of a roll, the feet go ahead to the ground.
                let folds = rolls && now.view.part < 0.8;
                self.keep_above(&mut in_model, rest, normal, 0.0, folds);
            } else if slides {
                // The limbs come up from the slope softly when it sits down.
                let floor = Self::seat_ground(&now) - 0.12 * (1.0 - smooth(now.view.time / 0.25));
                self.keep_above(&mut in_model, rest, Vec3::Y, floor, i >= 2);
            }
            limbs[i] = body_inverse * in_model;
            let tip = in_model.transform_point3(rest);
            self.limbs[i].tip_speed = ((tip - self.limbs[i].tip) / dt).clamp_length_max(4.0);
            self.limbs[i].tip = tip;
            self.limbs[i].had = input.limbs.has(i);
            if i >= 2 && grounded && contact.is_some() {
                ends[i] = self.foot_turn(i - 2, turn * body_turn * local, &now);
            }
        }

        self.get_up(dt, &now);
        let look = self.head_goal(p, &now, &body, &life, on_wall.look);
        let look = self.blocked_look(&now, look);
        // In water, the head looks at once where the stick points.
        let ahead = Vec3::new(0.0, 0.45 * now.view.side, 0.0);
        let look = look.lerp(swim.head + ahead, swim.weight);
        let h = self.head.update(dt, look).clamp_length_max(1.5);
        let head = self.bonk.head()
            * Quat::from_rotation_y(h.y)
            * Quat::from_rotation_x(h.x)
            * Quat::from_rotation_z(h.z);

        // The ears and the hump stay behind when the bear accelerates.
        let accel_m = now.accel_m;
        let mut ears = [Quat::IDENTITY; 2];
        for (i, ear) in ears.iter_mut().enumerate() {
            let side = SIDE[i];
            let target = Vec2::new(
                -p.ear_flop * accel_m.z,
                p.ear_flop * (accel_m.x - side * accel_m.y),
            );
            // Water pushes the ears back.
            let target = target + Vec2::new(-swim.ears * swim.weight, 0.0);
            let e = self.ears[i].update(dt, target).clamp_length_max(0.7);
            *ear = Quat::from_rotation_x(e.x) * Quat::from_rotation_z(e.y);
        }
        let hump = self
            .hump
            .update(dt, -accel_m * p.hump_wobble)
            .clamp_length_max(0.3 * rig.hump_radius);

        Pose {
            body: place,
            head,
            ears,
            limbs,
            hump,
            ends,
        }
    }

    /// What happens in one step: a take-off, a landing, or new limbs. Each
    /// one gives a push to the springs, and the feet go on from where they
    /// are.
    #[allow(clippy::too_many_arguments)]
    fn changes(
        &mut self,
        p: &AnimParams,
        now: &Now,
        grounded: bool,
        before: Vec3,
        new_gait: bool,
        homes: [Option<Vec3>; 2],
        ground: &mut dyn Ground,
    ) {
        let f = self.flow;
        if !self.started {
            // The first step: the feet stand below the hips.
            for (c, home) in homes.iter().enumerate() {
                if let (Some(home), true) = (home, grounded) {
                    self.plant(c, now.origin + now.turn * *home, now, p, ground);
                }
            }
        } else if grounded && !self.grounded {
            let hit = self.fall_speed;
            self.last_hit = hit;
            self.squash
                .kick((0.6 * hit * p.land_squash).clamp(0.0, 4.5));
            // A small jump gives a little, and a deep fall gives a lot more.
            let deep = 0.6 + 1.7 * smooth((hit - 3.9) / 2.0);
            self.give.kick(hit * deep * f.land_give);
            // The speed on goes into a lean, the arms fall on.
            let on = (0.05 * hit * now.speed).min(1.2);
            self.tilt.kick(Vec2::new(on, 0.0));
            self.head.kick(Vec3::new(0.35 * hit, 0.0, 0.0));
            for arm in 0..2 {
                let down = 0.75 * hit;
                self.limbs[arm].kick(Vec2::new(-down, -0.8 * down));
            }
            self.balance = (self.balance + smooth((hit - 5.0) / 4.0)).min(1.0);
            self.land_feet(homes, now, p, ground);
        } else if new_gait && grounded {
            self.new_contacts(homes, now);
        }
        if !grounded && self.grounded && now.flies {
            // The leg that stood last pushes; the other one goes first.
            let up = now.velocity.y > 1.0;
            let planted = [0, 1].map(|c| self.feet[c].state == FootState::Planted);
            let behind = |c: usize| (self.feet[c].pos - now.origin).dot(now.velocity);
            let push = match planted {
                [true, false] => 0,
                [false, true] => 1,
                _ => usize::from(behind(1) < behind(0)),
            };
            self.air.lead = 1 - push;
            self.air.leap = smooth((now.speed - 0.3) / 2.2);
            if up {
                self.give.kick(f.jump_push);
                self.squash.kick(-p.jump_stretch);
                self.push_off = planted.map(|p| if p { 0.09 } else { 0.0 });
                for arm in 0..2 {
                    self.limbs[arm].kick(Vec2::new(9.0, 2.0));
                }
            }
        }
        if grounded || !now.mode_ground {
            self.push_off = [0.0; 2];
        }
        if grounded {
            self.fall_speed = 0.0;
        }
        if matches!(now.mode, AnimMode::Climb { .. }) && !self.was_climbing && self.started {
            // The speed of the bear goes on into the wall, and the arms and
            // the legs take it.
            let into = now.to_model * before;
            self.hang.kick((into * 0.35).clamp_length_max(1.1));
            self.squash.kick((0.5 * into.length()).min(2.0));
            self.fall_speed = 0.0;
        }
        self.grounded = grounded;
        self.started = true;
    }

    /// The height of the body over its rest place: the feet on low ground
    /// pull it down, sand and slopes too.
    fn height_goal(
        &self,
        rig: &Rig,
        p: &AnimParams,
        now: &Now,
        homes: [Option<Vec3>; 2],
        normal: Vec3,
    ) -> f32 {
        if now.slides && self.lie < 0.5 {
            return self.seat_height(now) - rig.hip_height();
        }
        if !self.grounded {
            return self.lie * (p.lie_height - rig.hip_height());
        }
        let world = now.turn * normal;
        let mut lowest = 0.0_f32;
        let mut soft = 0.0;
        let mut contacts = 0.0;
        for (c, foot) in self.feet.iter().enumerate() {
            if homes[c].is_none() {
                continue;
            }
            if foot.state == FootState::Planted {
                // The place below the hip of this foot, along the slope: the
                // foot that is ahead or behind does not count.
                let way = foot.pos - now.origin;
                lowest = lowest.min(way.y - slope_height(world, way));
            }
            soft += foot.soft;
            contacts += 1.0;
        }
        let soft = if contacts > 0.0 { soft / contacts } else { 0.0 };
        // The round end of the capsule stands off a slope.
        let off = BODY_RADIUS * (1.0 / normal.y.clamp(0.5, 1.0) - 1.0);
        let stand = lowest.max(-0.06).min(-off.min(0.05)) - soft * p.sink_depth;
        // The hips of a bear that lies are as far from a slope as from a
        // floor.
        let lie = p.lie_height - rig.hip_height()
            + slope_height(normal, rig.body_joint + rig.hip_pivot)
            + p.lie_height * (1.0 / normal.y.max(0.2) - 1.0)
            + lowest.max(-0.06)
            - soft * p.sink_depth;
        stand + (lie - stand) * self.lie
    }

    /// How far the body has to come down in this step so that the legs reach
    /// the feet that stand. On rough ground, the hips follow the lower foot.
    fn too_high(
        &self,
        rig: &Rig,
        now: &Now,
        homes: [Option<Vec3>; 2],
        place: Vec3,
        turn: Quat,
    ) -> f32 {
        let mut low = 0.0_f32;
        let mut room = f32::MAX;
        for (c, foot) in self.feet.iter().enumerate() {
            let Some(limb) = contact_limb(self.gait, c).filter(|&l| l >= 2) else {
                continue;
            };
            if homes[c].is_none() {
                continue;
            }
            let pivot = rig.hip_pivot;
            let joint = place + pivot + turn * (rig.limb_joint[limb] - pivot);
            let way = now.to_model * (foot.pos - now.origin) - joint;
            // The hips stay above the higher foot, also while it steps.
            room = room.min(-way.y - 0.68 * rig.limb_tip[limb].length());
            if foot.state != FootState::Planted {
                continue;
            }
            let reach = 0.99 * LEG_STRETCH.1 * rig.limb_tip[limb].length();
            // A foot that is too far to the side does not pull the body down.
            let down = (reach * reach - flat(way).length_squared()).max(0.0).sqrt();
            if down > 0.4 * reach {
                low = low.max(-way.y - down);
            }
        }
        // Not faster than a fall.
        low.min(room.max(0.0)).min(1.4 * now.dt)
    }

    /// The place that holds a limb now, in model space, and how short and
    /// how long the limb may get to reach it. `None`: nothing holds it.
    #[allow(clippy::too_many_arguments)]
    fn contact(
        &mut self,
        i: usize,
        on_wall: &OnWall,
        homes: [Option<Vec3>; 2],
        now: &Now,
        rig: &Rig,
        p: &AnimParams,
        joint: Vec3,
    ) -> Option<(Vec3, (f32, f32))> {
        if let Some(target) = on_wall.targets[i] {
            return Some((target, WALL_STRETCH));
        }
        let c = (0..2).find(|&c| homes[c].is_some() && contact_limb(self.gait, c) == Some(i))?;
        if !now.limbs.has(i) || !now.mode_ground {
            return None;
        }
        let mut to = now.to_model * (self.feet[c].pos - now.origin);
        if i >= 2 && self.grounded {
            to += now.to_model * (Vec3::Y * self.foot_lift(c, p));
        }
        if self.grounded {
            return Some((to, if i >= 2 { LEG_STRETCH } else { CRAWL_STRETCH }));
        }
        // A foot stays on the ground until the leg of a jump is long.
        if self.push_off[c] > 0.0 && i >= 2 {
            self.push_off[c] -= now.dt;
            if (to - joint).length() < 1.3 * rig.limb_tip[i].length() {
                return Some((to, (LEG_STRETCH.0, 1.3)));
            }
            self.push_off[c] = 0.0;
        }
        None
    }

    /// The feel of the arm springs: quick in the air and at a wall.
    fn arm_feel(&self, p: &AnimParams) -> (f32, f32) {
        let quick = (0.8 * self.air.brace)
            .max(self.wall.near)
            .max(1.2 * self.roll.ball);
        (
            p.arm_frequency * (1.0 + 0.8 * quick),
            p.arm_damping + 0.15 * quick,
        )
    }

    /// The swing of an arm against the leg of its side, on top of its spring:
    /// a spring is too slow for the steps.
    fn walk_swing(&self, arm: usize, dir: Vec3, p: &AnimParams, speed_part: f32) -> Vec3 {
        let size = self.arm_swing * p.arm_swing * (0.7 + 0.8 * speed_part);
        if size < 1e-3 {
            return dir;
        }
        let other = (self.phase + 0.5 * (1 - arm) as f32).fract();
        let wave = leg_wave(other, self.duty);
        // The paw comes in to the middle in front and goes out behind.
        let across = -0.22 * SIDE[arm] * size * wave * speed_part;
        Quat::from_rotation_y(across) * Quat::from_rotation_x(-size * wave) * dir
    }

    /// Turns an arm that hangs into the ground up out of it.
    /// `shorter` pulls the limb in instead: a turn would throw it around when
    /// the joint is low.
    fn keep_above(&self, limb: &mut Affine3A, rest: Vec3, normal: Vec3, floor: f32, shorter: bool) {
        let paw = limb.transform_point3(rest);
        let above = paw.dot(normal) - floor;
        if above < 0.02 {
            let joint = Vec3::from(limb.translation);
            let to = paw - joint;
            // An arm that points at the ground has no side to turn to, so it
            // does not turn: a turn there would throw it from side to side.
            let mut along = to.normalize_or(-Vec3::Y);
            if !shorter {
                let up = (to + normal * (0.02 - above)).normalize_or(along);
                let aside = along.reject_from(normal).length();
                let most = 1.1 * smooth((aside - 0.15) / 0.75);
                let turn = Quat::from_rotation_arc(along, up);
                let part = most / turn.to_axis_angle().1.abs().max(most).max(1e-3);
                let turn = Quat::IDENTITY.slerp(turn, part);
                limb.matrix3 = (Mat3::from_quat(turn) * Mat3::from(limb.matrix3)).into();
                along = turn * along;
            }
            // The elbow bends for the rest of the way.
            let high = joint.dot(normal) - floor;
            let low = -along.dot(normal) * to.length();
            let part = if low > 1e-3 { (high - 0.01) / low } else { 1.0 };
            let part = part.clamp(0.45, 1.0);
            limb.matrix3 = (stretch_along(along, part) * Mat3::from(limb.matrix3)).into();
        }
    }

    /// Starts the animation again at a new place.
    fn restart(
        &mut self,
        rig: &Rig,
        p: &AnimParams,
        gait: Gait,
        origin: Vec3,
        turn: Quat,
        heading: f32,
    ) {
        let (phase, flow) = (self.phase, self.flow);
        // After a tumble, the bear still knows which limbs it had.
        let bonk = self.bonk;
        *self = BearAnim::default();
        self.bonk = bonk;
        self.phase = phase;
        self.flow = flow;
        self.gait = gait;
        self.lie = if gait.lies() { 1.0 } else { 0.0 };
        self.walk = f32::from(gait == Gait::Walk);
        self.up.reset(turn * Vec3::Y);
        self.last_origin = origin;
        self.last_plant = origin;
        self.last_heading = heading;
        for c in 0..2 {
            let home = rig.contact_home(p, gait, c).unwrap_or(rig.foot_home(c));
            self.feet[c].pos = origin + turn * home;
            self.feet[c].heading = heading;
        }
        for i in 0..4 {
            let rest = rig.limb_tip[i];
            self.limbs[i].rest(SIDE[i], rest.normalize_or(-Vec3::Y));
            self.limbs[i].tip = rig.body_joint + rig.limb_joint[i] + rest;
        }
        self.height
            .reset(self.lie * (p.lie_height - rig.hip_height()));
    }

    /// Gives the exported spring values to the springs.
    fn tune(&mut self, p: &AnimParams) {
        self.tilt.tune(p.tilt_frequency, p.tilt_damping, 0.0);
        self.squash.tune(p.squash_frequency, p.squash_damping, 0.0);
        self.head.tune(p.head_frequency, p.head_damping, 0.0);
        self.hump.tune(p.hump_frequency, p.hump_damping, 0.0);
        for (i, ear) in self.ears.iter_mut().enumerate() {
            // The ears are not the same, so they do not move as one.
            ear.tune(
                p.ear_frequency * (1.0 + 0.11 * i as f32),
                p.ear_damping,
                0.0,
            );
        }
    }

    /// Puts a foot on the ground below `at`. This uses one ray cast.
    fn plant(&mut self, foot: usize, at: Vec3, now: &Now, p: &AnimParams, g: &mut dyn Ground) {
        let below = probe(g, at, now.origin.y, true);
        self.feet[foot] = Foot {
            pos: below.point - Vec3::Y * p.sink_depth * below.soft,
            state: FootState::Planted,
            grip: below.grip,
            soft: below.soft,
            normal: below.normal,
            heading: now.heading,
        };
    }

    /// How far the body tips forward in the water now, in radians (0: the
    /// bear stands, PI / 2: it lies on its belly). The collision capsule
    /// turns with it.
    pub fn swim_pitch(&self) -> f32 {
        self.swim.body_pitch()
    }

    /// Gives the place on the stride wheel, from 0 to 1.
    #[allow(dead_code)] // For the tests.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Gives the place of the sole of a foot (0 left, 1 right) in the
    /// world, and tells if the foot stands.
    #[allow(dead_code)] // For the tests.
    pub fn foot(&self, foot: usize) -> (Vec3, bool) {
        let f = &self.feet[foot.min(1)];
        (f.pos, f.state == FootState::Planted)
    }

    /// Gives the place of the hold of a limb on a wall, and tells if the
    /// limb holds it now (not in a step and not free).
    #[cfg(test)]
    fn hold(&self, limb: usize) -> (Vec3, bool) {
        let h = &self.holds[limb.min(3)];
        (h.pos, h.state == HoldState::Held)
    }

    /// Tells if the legs follow the planted feet now.
    #[allow(dead_code)] // For the tests.
    pub fn is_grounded(&self) -> bool {
        self.grounded
    }
}

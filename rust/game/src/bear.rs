//! The teddy bear: the player.

use crate::anim::{AnimInput, AnimMode, Ground, LIMBS};
use crate::bear_model::{BfBearModel, LimbLook};
use crate::bear_options::Options;
use crate::bear_puffs::BfBearPuffs;
use crate::climb::{
    find_grab, hang, hang_cost, scramble_share, slope_angle, stamina_drain, wall_axes, wall_input,
    Climb, ClimbParams, Hit, Rhythm, Stall, Step, Surface,
};
use crate::flow::{Balance, Corner, FlowParams, MoveView, Path, Presses, Roll};
use crate::follow_camera::FOLLOW_CAMERA_GROUP;
use crate::knock::{KnockParams, Stagger};
use crate::limbs::{profile, GaitProfile, GaitTuning, LimbSet};
use crate::lost_limb::{self, BfLostLimb, LostLimbSpec, BEAR_PARTS_LAYER, LOST_LIMB_GROUP};
use crate::motion::{angle_difference, approach, jump_speed, JumpTimers};
use crate::playtest::tape;
use crate::ragdoll::Ragdoll;
use crate::swim::{self, StuckTimer, SwimParams, WaterState};
use crate::tear::{Change, Seams, Stage, TearParams};
use crate::terrain::{BfTerrain, WaterAt, TERRAIN_GROUP};
use crate::tumble::{get_up_yaw, impact, start_spin, Settle, TumbleParams};
use crate::wetness::{WetParams, Wetness, PARTS};
use glam::{Vec2, Vec3};
use godot::classes::base_material_3d::{BillboardMode, CullMode};
use godot::classes::cpu_particles_3d::Parameter;
use godot::classes::{
    CapsuleShape3D, CharacterBody3D, CollisionShape3D, CpuParticles3D, ICharacterBody3D, Input,
    InputEvent, InputEventKey, Material, PhysicsBody3D, PhysicsDirectSpaceState3D,
    PhysicsRayQueryParameters3D, ProjectSettings, QuadMesh, StandardMaterial3D,
};
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;

/// The radius of the collision capsule in metres.
const RADIUS: f32 = 0.11;
/// The distance from the feet to the centre of the bear in metres.
const HALF_HEIGHT: f32 = 0.20;
/// After a jump in a corner under a roof, the paws reach for this time.
const ROOF_REACH_S: f32 = 0.25;
/// Ground this far above the bear is not the ground under it: the bear is in
/// the rock of a cave wall (`open_ground`), in metres.
const ROCK_OVER_M: f32 = 1.0;
/// This near to its last place in the open, the bear is only at the wall.
const IN_THE_WALL_M: f32 = 0.6;
/// Farther away than this, something put the bear at a new place.
const LOST_M: f32 = 6.0;
/// Tells if a point is in the air: over the ground, or in a cave. Then the floor
/// is below it. This is a few numbers, and the search for the floor of a high
/// cave (`floor_at`) is hundreds.
pub(crate) fn in_the_air(t: &crate::terrain::BfTerrain, at: Vector3) -> bool {
    at.y > t.height_at(at.x, at.z) || t.in_cave(at.x, at.y, at.z)
}

/// A press of jump that is shorter than this is a tap, in seconds.
const TAP_S: f32 = 0.11;

/// The collider metadata that gives the grip of an object (0 to 1).
/// Without it, the terrain gives the grip.
pub const GRIP_META: &str = "bf_grip";
/// After a slide off a slippery wall, the bear on the ground leaves such walls
/// alone for this time, in seconds.
const SLIPPED_S: f32 = 3.0;
/// With the switch "heave", the way over the edge of a wall takes this much
/// longer.
const HEAVE_SLOWER: f32 = 2.3;
/// The collider metadata that gives the softness of an object (0 to 1).
/// Without it, the terrain gives the softness: only sand is soft.
pub const SOFT_META: &str = "bf_soft";

mod ball_glue;
mod duck_glue;
mod flow_glue;
mod knock_glue;
mod rope_glue;
mod swim_glue;
mod tape_glue;

/// A soft round white dot, for small particles.
pub(crate) fn soft_dot() -> Option<Gd<godot::classes::ImageTexture>> {
    swim_glue::drop_texture()
}

/// What the bear does now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mode {
    /// The bear walks, jumps or falls. The physics engine moves it.
    #[default]
    Walk,
    /// The bear is on a wall. Ray casts move it.
    Climb(Climb),
    /// The bear moves from a wall to a place to stand, in a short time.
    /// The way is in `mantle_path`.
    Mantle { time: f32 },
    /// The bear slides on its seat, on ground that is too steep to walk or
    /// with a tuck (`flow.rs`).
    Slide(flow_glue::Slide),
    /// A somersault on the ground.
    Roll(Roll),
    /// The bear tumbles: it is a ragdoll, and Jolt moves it (R11).
    Tumble,
}

fn to_glam(v: Vector3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_godot(v: Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}

/// Under a roof, the drawn bear turns this part of the way to upright, and it is
/// this much lower.
const HANG_TILT: f32 = 0.65;
const HANG_LOWER_M: f32 = 0.08;

/// The physics world as a climbing surface. Each `cast` is one ray cast.
struct RaySurface {
    space: Gd<PhysicsDirectSpaceState3D>,
    query: Gd<PhysicsRayQueryParameters3D>,
    terrain: Option<Gd<Node>>,
}

impl Surface for RaySurface {
    fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
        self.query.set_from(to_godot(from));
        self.query.set_to(to_godot(to));
        let result = self.space.intersect_ray(&self.query);
        let point = result.get("position")?.try_to::<Vector3>().ok()?;
        let normal = result.get("normal")?.try_to::<Vector3>().ok()?;
        let id = result.get("collider_id")?.try_to::<i64>().unwrap_or(0);
        Some(Hit {
            point: to_glam(point),
            normal: to_glam(normal).normalize_or(Vec3::Y),
            id: id as u64,
        })
    }

    fn grip(&mut self, hit: &Hit) -> f32 {
        let collider = (hit.id != 0)
            .then(|| Gd::<Object>::try_from_instance_id(InstanceId::from_i64(hit.id as i64)).ok())
            .flatten();
        if let Some(collider) = collider {
            if collider.has_meta(GRIP_META) {
                let grip = collider.get_meta(GRIP_META).try_to::<f32>();
                return grip.unwrap_or(1.0).clamp(0.0, 1.0);
            }
        }
        let Some(terrain) = &mut self.terrain else {
            return 1.0;
        };
        let at = [hit.point.x.to_variant(), hit.point.z.to_variant()];
        terrain.call("grip_at", &at).try_to::<f32>().unwrap_or(1.0)
    }
}

impl Ground for RaySurface {
    fn softness(&mut self, hit: &Hit) -> f32 {
        let collider = (hit.id != 0)
            .then(|| Gd::<Object>::try_from_instance_id(InstanceId::from_i64(hit.id as i64)).ok())
            .flatten();
        if let Some(collider) = collider {
            if collider.has_meta(SOFT_META) {
                let soft = collider.get_meta(SOFT_META).try_to::<f32>();
                return soft.unwrap_or(0.0).clamp(0.0, 1.0);
            }
        }
        let Some(terrain) = &mut self.terrain else {
            return 0.0;
        };
        // Only the loose sand of the riverbeds is soft.
        let at = [hit.point.x.to_variant(), hit.point.z.to_variant()];
        let name = terrain.call("ground_name_at", &at).to_string();
        if name == "sand" {
            1.0
        } else {
            0.0
        }
    }
}

/// What the player pushes now.
#[derive(Clone, Copy, Default)]
struct Controls {
    /// The move direction on the ground (x, z), 1 long at most.
    wish: Vector2,
    jog: bool,
    jump: bool,
    /// The let-go button (R21). In the water, it dives.
    let_go: bool,
    /// The rope buttons (`plan/rope.md`).
    rope: rope_glue::RopeInput,
}

/// The group that holds the bear. Other nodes find it there.
pub const BEAR_GROUP: &str = "bf_bear";

/// The teddy bear. It is 0.40 m tall. It walks, jogs, jumps and climbs.
///
/// Keys: W, A, S, D or the arrow keys to move, Shift to jog, Space to
/// jump, C to let go of a wall. Gamepad: left stick to move, A to jump,
/// the right shoulder button to jog, B to let go.
///
/// The rope (`plan/rope.md`): R or X plants the spike, holds to aim a throw,
/// and brings the spike back. E or the right trigger goes up the rope, Q or
/// the left trigger goes down.
///
/// In deep water, hold the let-go button to dive and to go down, and hold
/// jump to go up. A bear that does nothing under water drifts up slowly.
///
/// A jog uses stamina (R20). A tired bear walks.
///
/// The bear starts to climb when it pushes into a surface that is too
/// steep to walk. On the wall, "into the wall" is up and "away from
/// the wall" is down. Jump makes a hop up the wall, and it uses
/// stamina (R20). Jump with the stick away from the wall jumps off.
/// The let-go button drops the bear (R21).
///
/// The bear can lose limbs (R12). The limbs that it has set its gait,
/// its speed, its jump and its climb limits (`limbs.rs`). Debug keys:
/// 1 to 4 remove or give back the left arm, the right arm, the left leg
/// and the right leg. 0 gives back all limbs.
#[derive(GodotClass)]
#[class(base = CharacterBody3D, init)]
pub struct BfBear {
    /// The walk speed in metres per second.
    #[export]
    #[init(val = 1.4)]
    walk_speed: f32,

    /// The jog speed in metres per second (hold Shift).
    #[export]
    #[init(val = 3.2)]
    jog_speed: f32,

    /// How fast the bear gets its speed on the ground, in m/s each second.
    #[export]
    #[init(val = 18.0)]
    acceleration: f32,

    /// How fast the bear stops on the ground, in m/s each second.
    #[export]
    #[init(val = 24.0)]
    deceleration: f32,

    /// The part of the control that the bear has in the air (0 to 1).
    #[export]
    #[init(val = 0.45)]
    air_control: f32,

    /// The height of a jump in metres.
    #[export]
    #[init(val = 0.55)]
    jump_height: f32,

    /// A tap of jump keeps this part of the height that is left.
    #[export]
    #[init(val = 0.35)]
    tap_jump_part: f32,

    /// The gravity on the bear in m/s each second.
    #[export]
    #[init(val = 14.0)]
    fall_acceleration: f32,

    /// The gravity is multiplied by this value while the bear falls.
    #[export]
    #[init(val = 1.4)]
    fall_gravity_factor: f32,

    /// The highest fall speed in metres per second.
    #[export]
    #[init(val = 25.0)]
    max_fall_speed: f32,

    /// The time after an edge in which the bear can jump, in seconds.
    #[export]
    #[init(val = 0.12)]
    coyote_time: f32,

    /// The time before a landing in which a jump press counts, in seconds.
    #[export]
    #[init(val = 0.14)]
    jump_buffer_time: f32,

    /// The steepest slope that the bear can walk, in degrees.
    #[export]
    #[init(val = 50.0)]
    max_slope_degrees: f32,

    /// How fast the bear turns to its move direction, in degrees per second.
    #[export]
    #[init(val = 720.0)]
    turn_speed_degrees: f32,

    /// The stick must move more than this value (0 to 1).
    #[export]
    #[init(val = 0.2)]
    stick_dead_zone: f32,

    /// The climb speed in metres per second.
    #[export]
    #[init(val = 0.7)]
    climb_speed: f32,

    /// The climb stops on a slope this much flatter than `max_slope_degrees`.
    #[export]
    #[init(val = 5.0)]
    climb_stop_margin_degrees: f32,

    /// The steepest surface that the bear can hold, in degrees (90 is a wall).
    #[export]
    #[init(val = 110.0)]
    climb_max_degrees: f32,

    /// With two arms, the bear climbs on hand over hand under a roof up to this angle.
    #[export]
    #[init(val = 150.0)]
    hang_max_degrees: f32,

    /// Hand over hand, the climb uses the stamina this many times as fast.
    #[export]
    #[init(val = 3.0)]
    hang_stamina_factor: f32,

    /// How far the paws reach past the body to find a wall, in metres.
    #[export]
    #[init(val = 0.14)]
    climb_reach: f32,

    /// How long the bear on the ground must push into a wall to start a climb, in seconds.
    #[export]
    #[init(val = 0.15)]
    grab_delay: f32,

    /// A bear that moves faster than this speed cannot grab a wall, in m/s.
    #[export]
    #[init(val = 8.5)]
    max_grab_speed: f32,

    /// A grab uses this much stamina for each m/s above 3.5 m/s (0 to 1).
    #[export]
    #[init(val = 0.03)]
    grab_speed_stamina: f32,

    /// The height of the jump off a wall in metres.
    #[export]
    #[init(val = 0.3)]
    climb_jump_height: f32,

    /// The speed away from the wall when the bear jumps off, in m/s.
    #[export]
    #[init(val = 1.8)]
    climb_jump_push: f32,

    /// The height of a hop up the wall in metres (jump, with the stick not away from the wall).
    #[export]
    #[init(val = 0.35)]
    climb_hop_height: f32,

    /// The time of a hop up the wall in seconds.
    #[export]
    #[init(val = 0.25)]
    climb_hop_time: f32,

    /// The stamina that one hop uses (0 to 1). A climb of the same height uses about 0.017.
    #[export]
    #[init(val = 0.04)]
    climb_hop_stamina: f32,

    /// Hops in rhythm go higher and cost half: press jump when a hop ends.
    #[export]
    #[init(val = true)]
    hop_rhythm: bool,

    /// On a wall, a jump with the stick this far away from the wall jumps off (0 to 1).
    #[export]
    #[init(val = 0.5)]
    jump_off_stick: f32,

    /// How long the stamina lasts while the bear jogs on the ground, in seconds.
    #[export]
    #[init(val = 20.0)]
    jog_stamina_seconds: f32,

    /// The time after a jump off or a slide off in which the bear cannot grab, in seconds.
    #[export]
    #[init(val = 0.4)]
    regrab_time: f32,

    /// How long the stamina lasts on a vertical wall, in seconds.
    #[export]
    #[init(val = 30.0)]
    stamina_seconds: f32,

    /// The part of the stamina use on the least steep climb (0 to 1).
    #[export]
    #[init(val = 0.3)]
    gentle_drain_factor: f32,

    /// The time on the ground that makes the stamina full again, in seconds.
    #[export]
    #[init(val = 3.0)]
    stamina_recover_seconds: f32,

    /// After the stamina is gone, the bear can climb again at this part of it (0 to 1).
    #[export]
    #[init(val = 0.3)]
    regrab_stamina_part: f32,

    /// A bear whose strength ran out on a wall climbs on by itself at this part
    /// of it. A new push of the stick or a jump does it from
    /// `regrab_stamina_part`.
    #[export]
    #[init(val = 0.6)]
    rested_part: f32,

    /// With this grip or more, the bear does not slide on a wall (0 to 1).
    #[export]
    #[init(val = 0.7)]
    firm_grip: f32,

    /// With this grip or less, the bear slides off completely (0 to 1).
    #[export]
    #[init(val = 0.25)]
    loose_grip: f32,

    /// The fastest slow slide on a slippery wall, in m/s.
    #[export]
    #[init(val = 0.35)]
    slow_slide_speed: f32,

    /// If the bear slides faster than this speed, it lets go, in m/s.
    #[export]
    #[init(val = 1.5)]
    let_go_slide_speed: f32,

    /// The time to climb from a wall onto a ledge, in seconds.
    #[export]
    #[init(val = 0.2)]
    mantle_time: f32,

    /// How fast the body turns to the wall direction, in 1/s.
    #[export]
    #[init(val = 12.0)]
    climb_turn_rate: f32,

    /// The speed of a bear with two legs and fewer than two arms, as a part of the normal speed.
    #[export]
    #[init(val = 0.95)]
    armless_walk_speed_scale: f32,

    /// The speed of a hop on one leg with two arms, as a part of the normal speed.
    #[export]
    #[init(val = 0.6)]
    hop_speed_scale: f32,

    /// The hop gets slower by this part for each missing arm (0 to 1).
    #[export]
    #[init(val = 0.15)]
    hop_arm_slowdown: f32,

    /// The jump height on one leg, as a part of the normal jump.
    #[export]
    #[init(val = 0.6)]
    hop_jump_scale: f32,

    /// The speed of an arm-crawl (no legs), as a part of the normal speed.
    #[export]
    #[init(val = 0.3)]
    crawl_speed_scale: f32,

    /// The speed of a one-arm drag (no legs, one arm), as a part of the normal speed.
    #[export]
    #[init(val = 0.18)]
    drag_speed_scale: f32,

    /// The speed of a wriggle (no limbs), as a part of the normal speed.
    #[export]
    #[init(val = 0.1)]
    wriggle_speed_scale: f32,

    /// The steepest surface that a bear with one arm can hold, in degrees.
    #[export]
    #[init(val = 68.0)]
    one_arm_climb_degrees: f32,

    /// The climb stamina use of a bear with one arm is multiplied by this value.
    #[export]
    #[init(val = 1.6)]
    one_arm_stamina_factor: f32,

    /// The climb stamina use of a bear with one leg is multiplied by this value.
    #[export]
    #[init(val = 1.15)]
    one_leg_stamina_factor: f32,

    /// The climb stamina use of a bear with no legs is multiplied by this value.
    #[export]
    #[init(val = 1.3)]
    no_legs_stamina_factor: f32,

    /// A hit at this speed or faster makes the bear tumble, in m/s (a landing, a wall in the air).
    #[export]
    #[init(val = TumbleParams::default().impact_speed)]
    tumble_impact_speed: f32,

    /// A bear that slides off a wall at this speed or faster tumbles, in m/s.
    #[export]
    #[init(val = TumbleParams::default().let_go_speed)]
    tumble_let_go_speed: f32,

    /// At the start of a tumble, the body turns this fast for each m/s of speed, in rad/s.
    #[export]
    #[init(val = TumbleParams::default().spin_per_speed)]
    tumble_spin_per_speed: f32,

    /// The fastest turn at the start of a tumble, in rad/s.
    #[export]
    #[init(val = TumbleParams::default().max_spin)]
    tumble_max_spin: f32,

    /// The ragdoll is at rest below this speed, in m/s.
    #[export]
    #[init(val = TumbleParams::default().rest_speed)]
    tumble_rest_speed: f32,

    /// The ragdoll is at rest below this turn rate, in rad/s.
    #[export]
    #[init(val = TumbleParams::default().rest_spin)]
    tumble_rest_spin: f32,

    /// The ragdoll must be at rest this long before the bear gets up, in seconds.
    #[export]
    #[init(val = TumbleParams::default().rest_time)]
    tumble_rest_seconds: f32,

    /// The shortest tumble in seconds.
    #[export]
    #[init(val = TumbleParams::default().min_time)]
    tumble_min_seconds: f32,

    /// After this time, the bear gets up even if the ragdoll still moves, in seconds.
    #[export]
    #[init(val = TumbleParams::default().max_time)]
    tumble_max_seconds: f32,

    /// How strongly the wind carries a tumbling bear, in 1/s.
    #[export]
    #[init(val = 2.0)]
    tumble_wind_drag: f32,

    /// A hit on a limb slower than this does no damage to its seam, in m/s.
    #[export]
    #[init(val = TearParams::default().damage_speed)]
    seam_damage_speed: f32,

    /// The seam health (0 to 1) that each m/s above `seam_damage_speed` takes away.
    #[export]
    #[init(val = TearParams::default().damage_per_speed)]
    seam_damage_per_speed: f32,

    /// The seam health that the thread of a dangling limb loses for each metre the bear moves.
    #[export]
    #[init(val = TearParams::default().thread_wear_per_m)]
    thread_wear_per_m: f32,

    /// A bear with no limbs rolls like a ball. Without this, it wriggles.
    #[export]
    #[init(val = true)]
    ball_rolls: bool,

    /// How fast the stick rolls the ball on level ground, in m/s.
    #[export]
    #[init(val = crate::ball::BallParams::default().speed)]
    ball_speed: f32,

    /// The hop of the ball, as a part of the jump of the bear.
    #[export]
    #[init(val = crate::ball::BallParams::default().hop)]
    ball_hop: f32,

    /// The bear sews a lost limb on again when it is this near to it, in metres:
    /// from its body to the nearest part of the limb.
    #[export]
    #[init(val = 0.45)]
    sew_distance_m: f32,

    /// A lost limb hops to its bear from this far, in metres, when the bear stands or hangs still.
    #[export]
    #[init(val = 1.1)]
    limb_hop_m: f32,

    /// The bear must stand still on a lost limb this long to sew it on, in seconds.
    #[export]
    #[init(val = 1.0)]
    sew_seconds: f32,

    /// The most lost limbs in the world. The oldest go first.
    #[export]
    #[init(val = 12)]
    max_lost_limbs: i32,

    /// A turn keeps the speed of the bear.
    #[export]
    #[init(val = true)]
    flow_turns: bool,

    /// The bear keeps its speed in the air.
    #[export]
    #[init(val = true)]
    flow_air: bool,

    /// A landing goes on as a run, a roll or a slide.
    #[export]
    #[init(val = true)]
    flow_landings: bool,

    /// The bear slides on its seat where the ground is too steep to walk, and
    /// with a tuck on a slope.
    #[export]
    #[init(val = true)]
    flow_slide: bool,

    /// A run down a dune of loose sand turns into a slide.
    #[export]
    #[init(val = true)]
    sand_slides: bool,

    /// How much faster up the bear leaps out of a fast slide on a dune, in
    /// m/s.
    #[export]
    #[init(val = 1.6)]
    sand_leap: f32,

    /// The let-go button on the ground makes a roll.
    #[export]
    #[init(val = true)]
    flow_roll: bool,

    /// The bear can end a tumble that still moves.
    #[export]
    #[init(val = true)]
    flow_tumble: bool,

    /// The bear takes its speed onto a wall, and hops the way of the stick.
    #[export]
    #[init(val = true)]
    flow_climb: bool,

    /// The bear comes over an edge with speed.
    #[export]
    #[init(val = true)]
    flow_edges: bool,

    /// The bear takes its speed into the water, and can leap out of it.
    #[export]
    #[init(val = true)]
    flow_water: bool,

    /// A run down a steep hill or over rough ground can lose its balance.
    #[export]
    #[init(val = true)]
    flow_balance: bool,

    /// The bear runs a little faster down a slope and slower up it.
    #[export]
    #[init(val = true)]
    flow_slopes: bool,

    /// The bear walks up low steps and scrambles onto higher ones.
    #[export]
    #[init(val = true)]
    flow_steps: bool,

    /// The bear ducks by itself under a roof that is a little too low.
    #[export]
    #[init(val = true)]
    ducks: bool,

    /// The speed of a bear that ducks, in m/s.
    #[export]
    #[init(val = 1.1)]
    duck_speed: f32,

    /// Hits hurt: a bonk, a slam, a wreck. Off: the rules before 2026-12-30.
    #[export]
    #[init(val = true)]
    flow_fails: bool,

    /// A wall at this speed makes the bear bonk, if its paws do not reach for it,
    /// in m/s (`knock.rs`).
    #[export]
    #[init(val = KnockParams::default().bonk)]
    knock_bonk: f32,

    /// The same with the stick to a wall that the bear can climb. A normal run
    /// goes up it.
    #[export]
    #[init(val = KnockParams::default().run_bonk)]
    knock_run_bonk: f32,

    /// In the air, the stick alone catches a wall up to this speed, in m/s.
    #[export]
    #[init(val = KnockParams::default().catch)]
    knock_catch: f32,

    /// With the jump button just before the wall, the paws catch it up to this
    /// speed, in m/s.
    #[export]
    #[init(val = KnockParams::default().timed_catch)]
    knock_timed_catch: f32,

    /// How long before the wall that press counts, in seconds.
    #[export]
    #[init(val = KnockParams::default().catch_window)]
    knock_catch_window: f32,

    /// A wall at this speed makes the bear bounce off and tumble, in m/s.
    #[export]
    #[init(val = KnockParams::default().slam)]
    knock_slam: f32,

    /// A wall at this speed takes a limb off, in m/s.
    #[export]
    #[init(val = KnockParams::default().wreck)]
    knock_wreck: f32,

    /// A hit less straight than this (0 to 1) only scrapes along the wall.
    #[export]
    #[init(val = KnockParams::default().scrape)]
    knock_scrape: f32,

    /// A roof over the head at this speed is a bonk, in m/s.
    #[export]
    #[init(val = KnockParams::default().head)]
    knock_head: f32,

    /// After a slam into a wall, the bear is flat on it for this time, in
    /// seconds.
    #[export]
    #[init(val = 0.1)]
    knock_flat_seconds: f32,

    /// A landing at this speed with no roll makes the bear stagger, in m/s (7.6
    /// is a fall of 1.5 m).
    #[export]
    #[init(val = KnockParams::default().land_bonk)]
    knock_land_bonk: f32,

    /// A landing at this speed with no roll makes it tumble, in m/s (9.6 is 2.3
    /// m).
    #[export]
    #[init(val = KnockParams::default().land_slam)]
    knock_land_slam: f32,

    /// A landing at this speed takes a limb off, in m/s (14 is 5 m).
    #[export]
    #[init(val = KnockParams::default().land_wreck)]
    knock_land_wreck: f32,

    /// A roll just before the ground saves the bear up to this speed, in m/s (13
    /// is 4.3 m).
    #[export]
    #[init(val = KnockParams::default().land_save)]
    knock_land_save: f32,

    /// A bear that falls onto a steep face faster than this does not sit down on
    /// it by itself, in m/s.
    #[export]
    #[init(val = KnockParams::default().sit)]
    knock_sit: f32,
    /// A touch slower into the face than this never makes the bear fall, in m/s.
    #[export]
    #[init(val = KnockParams::default().sit_touch)]
    knock_sit_touch: f32,

    /// A bonk takes the control away for this long, in seconds.
    #[export]
    #[init(val = KnockParams::default().bonk_seconds)]
    knock_bonk_seconds: f32,

    /// The bear stands still for this long at the start of a bonk, in seconds.
    #[export]
    #[init(val = KnockParams::default().bonk_stop)]
    knock_bonk_stop: f32,

    /// How fast a bonk throws the bear back, in m/s.
    #[export]
    #[init(val = KnockParams::default().recoil)]
    knock_recoil: f32,

    /// The part of the speed along the wall that a bonk keeps.
    #[export]
    #[init(val = KnockParams::default().bonk_keep)]
    knock_bonk_keep: f32,

    /// The part of the speed that a slam gives back.
    #[export]
    #[init(val = KnockParams::default().bounce)]
    knock_bounce: f32,

    /// The part of a seam that the lightest slam costs.
    #[export]
    #[init(val = KnockParams::default().harm.0)]
    knock_harm_least: f32,

    /// The part of a seam that the hardest slam costs. A wreck takes the limb.
    #[export]
    #[init(val = KnockParams::default().harm.1)]
    knock_harm_most: f32,

    /// The bear walks up a step of this height without a stop, in metres.
    #[export]
    #[init(val = 0.1)]
    step_height: f32,

    /// The bear scrambles onto a step of this height, in metres. A higher
    /// one is a wall to climb.
    #[export]
    #[init(val = 0.21)]
    vault_height: f32,

    /// The part of the speed that a step of 1 m would cost.
    #[export]
    #[init(val = 1.5)]
    step_cost: f32,

    /// How fast the drawn bear follows the body up a step, in 1/s.
    #[export]
    #[init(val = 16.0)]
    step_settle_rate: f32,

    /// A run down a slope less steep than this is always steady, in degrees.
    #[export]
    #[init(val = 24.0)]
    steady_fall_degrees: f32,

    /// The balance that a bend of the ground costs a running bear, for each
    /// radian (0 to 1).
    #[export]
    #[init(val = FlowParams::default().rough_cost)]
    rough_cost: f32,

    /// The part of the speed that a slope gives on the way down (for a sine
    /// of 1).
    #[export]
    #[init(val = FlowParams::default().slope_gain_down)]
    slope_gain_down: f32,

    /// The part of the speed that a slope takes on the way up (for a sine
    /// of 1).
    #[export]
    #[init(val = FlowParams::default().slope_loss_up)]
    slope_loss_up: f32,

    /// Speed above a run fades this fast on the ground, in m/s each second.
    #[export]
    #[init(val = FlowParams::default().carry_fade)]
    carry_fade: f32,

    /// With no stick, the bear in the air loses this much speed, in m/s each
    /// second.
    #[export]
    #[init(val = FlowParams::default().air_idle_brake)]
    air_idle_brake: f32,

    /// A running bear rolls after a landing at this speed, in m/s.
    #[export]
    #[init(val = FlowParams::default().land_roll_speed)]
    land_roll_speed: f32,

    /// A landing at this speed costs a part of the speed, in m/s.
    #[export]
    #[init(val = FlowParams::default().land_heavy_speed)]
    land_heavy_speed: f32,

    /// The part of the speed that is left after a heavy landing.
    #[export]
    #[init(val = FlowParams::default().land_heavy_keep)]
    land_heavy_keep: f32,

    /// The let-go button just before a landing saves the bear from a tumble
    /// up to this speed, in m/s.
    #[export]
    #[init(val = FlowParams::default().tuck_save_speed)]
    tuck_save_speed: f32,

    /// A bear that runs on rolls out of a landing up to this speed without a
    /// tuck, in m/s (9.6 is a fall of about 2.3 m).
    #[export]
    #[init(val = FlowParams::default().run_save_speed)]
    run_save_speed: f32,

    /// The let-go button counts this long before a landing, in seconds.
    #[export]
    #[init(val = 0.25)]
    tuck_window: f32,

    /// A fast landing on a slope this steep goes on as a slide, in degrees.
    #[export]
    #[init(val = 34.0)]
    land_slide_degrees: f32,

    /// On ground this steep, the let-go button starts a slide and not a roll,
    /// in degrees.
    #[export]
    #[init(val = 16.0)]
    tuck_slide_degrees: f32,

    /// The friction of a slide on firm ground.
    #[export]
    #[init(val = FlowParams::default().slide_friction)]
    slide_friction: f32,

    /// The drag of a slide for each (m/s) of speed squared, in 1/m.
    #[export]
    #[init(val = FlowParams::default().slide_drag)]
    slide_drag: f32,

    /// How fast a slide turns, in degrees per second.
    #[export]
    #[init(val = 150.0)]
    slide_steer_degrees: f32,

    /// How fast the stick pushes a slide to the side, across the hill, in m/s
    /// each second.
    #[export]
    #[init(val = FlowParams::default().slide_carve)]
    slide_carve: f32,

    /// A slide without a brake gets faster by this much each second, in m/s.
    #[export]
    #[init(val = FlowParams::default().slide_gain)]
    slide_gain: f32,

    /// The most speed that this gives, in m/s.
    #[export]
    #[init(val = FlowParams::default().slide_gain_most)]
    slide_gain_most: f32,

    /// The most speed across the hill that this push gives, in m/s.
    #[export]
    #[init(val = FlowParams::default().slide_carve_speed)]
    slide_carve_speed: f32,

    /// The paws hold a slide at about this speed, in m/s. With the let-go
    /// button held, they do not.
    #[export]
    #[init(val = FlowParams::default().slide_hold_speed)]
    slide_hold_speed: f32,

    /// How strongly the paws brake a slide, in m/s each second.
    #[export]
    #[init(val = FlowParams::default().slide_brake)]
    slide_brake: f32,

    /// How strongly the paws brake with the stick back, in m/s each second.
    #[export]
    #[init(val = FlowParams::default().slide_back_brake)]
    slide_back_brake: f32,

    /// A tired bear rests on a face up to this steep. On a steeper one its
    /// paws slip, and at `slide_slip_degrees` they slip at `slide_creep` m/s.
    #[export]
    #[init(val = 56.0)]
    slide_rest_degrees: f32,
    #[export]
    #[init(val = 76.0)]
    slide_slip_degrees: f32,
    #[export]
    #[init(val = FlowParams::default().slide_creep)]
    slide_creep: f32,
    /// The part of a jump that a tired bear has on a face that it cannot stand
    /// on.
    #[export]
    #[init(val = 0.45)]
    tired_jump_part: f32,

    /// A bear that goes over a steep edge slower than this sits down and
    /// slides. A faster one flies, in m/s.
    #[export]
    #[init(val = 4.2)]
    lip_max_speed: f32,

    /// The part of the speed that a slide keeps where the ground bends up.
    #[export]
    #[init(val = FlowParams::default().slide_bend_keep)]
    slide_bend_keep: f32,

    /// A sliding bear slower than this grabs the face when the player pushes
    /// up it, in m/s.
    #[export]
    #[init(val = 4.0)]
    slide_catch_speed: f32,

    /// The length of a roll in metres.
    #[export]
    #[init(val = FlowParams::default().roll_length)]
    roll_length_m: f32,

    /// The slowest roll, in m/s.
    #[export]
    #[init(val = FlowParams::default().roll_speed.0)]
    roll_min_speed: f32,

    /// The fastest roll, in m/s.
    #[export]
    #[init(val = FlowParams::default().roll_speed.1)]
    roll_max_speed: f32,

    /// The stamina that a roll from the button uses (0 to 1).
    #[export]
    #[init(val = 0.03)]
    roll_stamina: f32,

    /// The player can end a tumble after this time, in seconds.
    #[export]
    #[init(val = 0.3)]
    recover_seconds: f32,

    /// With the stick held, a tumble slower than this ends, in m/s.
    #[export]
    #[init(val = 2.0)]
    recover_walk_speed: f32,

    /// Down a steep face, the stick turns a tumble into a slide after this
    /// time, in seconds.
    #[export]
    #[init(val = 1.0)]
    recover_face_seconds: f32,

    /// A tumble after a fall goes on with this part of the speed along the
    /// ground (0 to 1).
    #[export]
    #[init(val = 0.75)]
    tumble_keep: f32,

    /// The part of the speed of a tumble that the bear keeps.
    #[export]
    #[init(val = 0.8)]
    recover_keep: f32,

    /// The part of the speed into a wall that carries the bear up it.
    #[export]
    #[init(val = ClimbParams::default().carry_up)]
    climb_carry_up: f32,

    /// The part of the speed along a wall that stays after a grab.
    #[export]
    #[init(val = ClimbParams::default().carry_along)]
    climb_carry_along: f32,

    /// How fast the paws stop that speed, in m/s each second.
    #[export]
    #[init(val = ClimbParams::default().carry_brake)]
    climb_carry_brake: f32,

    /// With the jog button, the bear scrambles up a slope of up to about 65
    /// degrees on all fours, at this speed in m/s. 0 turns it off.
    #[export]
    #[init(val = ClimbParams::default().scramble_speed)]
    scramble_speed: f32,

    /// A scramble uses all of the stamina in this time, in seconds.
    #[export]
    #[init(val = 18.0)]
    scramble_seconds: f32,

    /// How fast the climb gets to its speed, in m/s each second.
    #[export]
    #[init(val = ClimbParams::default().climb_acceleration)]
    climb_acceleration: f32,

    /// A running bear waits this long at a wall before it climbs, in seconds.
    #[export]
    #[init(val = 0.03)]
    run_grab_delay: f32,

    /// After a grab, the body swings to the wall at this rate, in 1/s.
    #[export]
    #[init(val = 18.0)]
    grab_settle_rate: f32,

    /// A bear that loses a wall can still jump off it for this time, in
    /// seconds.
    #[export]
    #[init(val = 0.12)]
    wall_coyote_time: f32,

    /// The fastest fall into deep water that the water does not stop at once,
    /// in m/s.
    #[export]
    #[init(val = 5.0)]
    plunge_speed: f32,

    /// The height of a leap out of the water in metres.
    #[export]
    #[init(val = 0.3)]
    water_leap_height: f32,

    /// The stamina of a leap out of the water (0 to 1).
    #[export]
    #[init(val = 0.04)]
    water_leap_stamina: f32,

    /// The way from the body to the drawn bear just after a step.
    step_gap: Vec3,
    /// The stick when the player took it, and `turned_alone` of the camera
    /// then.
    stick_from: Option<(Vector2, f32)>,
    /// A slam turns the bear this much faster than a fall does.
    slam_spin: f32,
    /// A rock that took the speed of a bear on its feet a moment ago: its
    /// normal, and how long the bear still goes along it, in seconds.
    beside: Option<(Vec3, f32)>,
    /// A corner with no way on that the bear pushes into.
    corner: Corner,
    duck: duck_glue::Duck,
    /// The hops up a wall, one after the other.
    rhythm: Rhythm,
    /// The bear pushes on at one place of a wall.
    stall: Stall,
    /// A jump under a low roof: the paws reach for the roof for this time, in
    /// seconds.
    roof_reach: f32,
    /// The velocity before the move of this step, that a touch then changes.
    speed_before: Vec3,
    /// The bonk that goes on.
    stagger: Option<Stagger>,
    /// The strength ran out on a wall. The bear holds a wall again by itself
    /// when it is rested, and at once after a new push of the stick.
    worn_out: bool,
    /// How long the stick is at rest, in seconds.
    stick_rest: f32,
    /// The bear is flat on a wall after a slam.
    flat: Option<knock_glue::Flat>,
    /// The bear was in the water a moment ago, in seconds.
    wet_left: f32,
    /// How long the bear runs down a dune, in seconds.
    sand_run: f32,
    /// The last place in the open, not in the rock (`open_ground`).
    open_at: Option<Vector3>,
    /// The height of the relief in the last step (`MoveView::bump`).
    last_relief: f32,
    /// How fast a swimming bear turns now, in rad/s.
    swim_spin: f32,
    /// The number and the level of the water in the last step of a swim.
    swim_level: Option<(u32, f32)>,
    /// How much the paws hold on to the rock beside a stream (0 to 1).
    stream_held: f32,
    /// The balance of the bear on its feet.
    balance: Balance,
    /// The way from the place on the wall to the body, just after a grab.
    grab_gap: Vec3,
    /// The buttons of the last moment.
    presses: Presses,
    /// The player holds the jog button.
    jog_down: bool,
    /// The speed along the ground that the ragdoll gets after its first hit.
    tumble_way: Option<Vector2>,
    /// The way of the mantle that runs now.
    mantle_path: Path,
    /// What the animation reads about the movement.
    view: MoveView,
    view_yaw: f32,
    /// The bear is in the air after a leap out of the water.
    leaps: bool,
    /// The time in which a leap keeps the bear out of the water.
    leap_left: f32,

    /// The limbs that work: on the body, and not dangling. The seams set it.
    limbs: LimbSet,
    /// The seam of each limb (`tear.rs`).
    seams: Seams,
    /// The bodies of a tumble.
    ragdoll: Option<Ragdoll>,
    /// Finds when the ragdoll is at rest.
    settle: Settle,
    /// The place of the bear in the last step, for the wear of threads.
    last_feet: Vector3,
    /// The nearest lost limb of the bear, for the look of its head.
    near_limb: Option<Vec3>,
    look_wait: u32,
    /// Counts the steps between two looks for lost limbs to sew.
    sew_wait: u32,
    /// How long the bear stands still on a lost limb, in seconds.
    sew_hold: f32,
    /// The dust and the stuffing that fly (`bear_puffs.rs`).
    puffs: Option<Gd<BfBearPuffs>>,
    /// The collision capsule. It is off while the bear tumbles.
    shape: Option<Gd<CollisionShape3D>>,

    /// A wet part dries in this time in the sun, in seconds.
    #[export]
    #[init(val = WetParams::default().dry_seconds)]
    dry_seconds: f32,

    /// In a cave, the fur dries this many times slower.
    #[export]
    #[init(val = WetParams::default().cave_dry_factor)]
    cave_dry_factor: f32,

    /// A part below the water surface gets fully wet in this time, in seconds.
    #[export]
    #[init(val = WetParams::default().wet_seconds)]
    wet_seconds: f32,

    /// A part is wet when its centre is less than this far above the surface, in metres.
    #[export]
    #[init(val = 0.03)]
    wet_margin_m: f32,

    /// Water less deep than this is shallow: the bear walks, in metres.
    #[export]
    #[init(val = SwimParams::default().shallow_below_m)]
    shallow_depth_m: f32,

    /// In a wade (from `shallow_depth_m` to `swim_depth_m`), the walk speed is this part of the normal speed.
    #[export]
    #[init(val = SwimParams::default().wade_speed_part)]
    wade_speed_part: f32,

    /// Thick water slows the walk in a shallow or a wade by this part of its viscosity.
    #[export]
    #[init(val = SwimParams::default().walk_thick_slow)]
    walk_thick_slow: f32,

    /// The bear floats when the water (level minus ground) is this deep,
    /// in metres.
    #[export]
    #[init(val = SwimParams::default().swim_in_m)]
    swim_depth_m: f32,

    /// The bear stops to float when the water is less deep than this, in
    /// metres.
    #[export]
    #[init(val = SwimParams::default().swim_out_m)]
    swim_out_depth_m: f32,

    /// The feet of a dry floating bear are this far below the surface, in
    /// metres. A dense body (mud, tar) holds the bear higher.
    #[export]
    #[init(val = SwimParams::default().float_line_m)]
    float_line_m: f32,

    /// A soaked bear floats this much lower, in metres.
    #[export]
    #[init(val = SwimParams::default().soaked_extra_m)]
    soaked_extra_m: f32,

    /// The spring that holds a floating bear at its float line (1/s²).
    #[export]
    #[init(val = SwimParams::default().float_spring)]
    float_spring: f32,

    /// The damping of the float spring (1/s). Less damping bobs more.
    #[export]
    #[init(val = SwimParams::default().float_damping)]
    float_damping: f32,

    /// In the thickest water, the float damping is this many times more.
    #[export]
    #[init(val = SwimParams::default().float_thick_damping)]
    float_thick_damping: f32,

    /// The float lifts a bear deep under the surface at this speed at
    /// most, in m/s (S-254).
    #[export]
    #[init(val = SwimParams::default().float_max_rise_speed)]
    float_max_rise_speed: f32,

    /// The speed of a floating bear in clear water, in m/s.
    #[export]
    #[init(val = SwimParams::default().paddle_speed)]
    paddle_speed: f32,

    /// The speed of a floating bear with the jog button, in m/s.
    #[export]
    #[init(val = SwimParams::default().paddle_jog_speed)]
    paddle_jog_speed: f32,

    /// The speed of a floating bear with no stamina, in m/s.
    #[export]
    #[init(val = SwimParams::default().tired_paddle_speed)]
    tired_paddle_speed: f32,

    /// In the thickest water (viscosity 1), the paddle speed is this part
    /// of the speed in clear water.
    #[export]
    #[init(val = SwimParams::default().thick_speed_part)]
    thick_speed_part: f32,

    /// How fast a floating bear gets to its paddle speed, in m/s each
    /// second (in clear water).
    #[export]
    #[init(val = SwimParams::default().paddle_acceleration)]
    paddle_acceleration: f32,

    /// In the thickest water, the paddle acceleration loses this part (0 to 0.95).
    #[export]
    #[init(val = SwimParams::default().thick_accel_loss)]
    thick_accel_loss: f32,

    /// How fast a gliding bear loses speed in clear water, in 1/s.
    #[export]
    #[init(val = SwimParams::default().water_drag)]
    water_drag: f32,

    /// How fast the speed above the speed of the strokes fades at the
    /// surface, in 1/s (0: a hard brake).
    #[export]
    #[init(val = SwimParams::default().glide_fade)]
    glide_fade: f32,

    /// The same under water: a dive glides on.
    #[export]
    #[init(val = SwimParams::default().glide_fade_under)]
    glide_fade_under: f32,

    /// The fastest turn of the body in the water, in degrees per second.
    #[export]
    #[init(val = 400.0)]
    swim_turn_degrees: f32,

    /// How fast that turn starts and ends, in degrees per second each second.
    #[export]
    #[init(val = 2600.0)]
    swim_turn_ease: f32,

    /// Against a stream, the paws of a bear near a bank or the ground hold on to the rock
    /// and take away this part of the current (0 to 1).
    #[export]
    #[init(val = 0.85)]
    stream_hold: f32,

    /// How fast the stick turns a glide in the water, in degrees per second.
    #[export]
    #[init(val = SwimParams::default().glide_turn.to_degrees())]
    glide_turn_degrees: f32,

    /// In the thickest water, the drag is this much more, in 1/s.
    #[export]
    #[init(val = SwimParams::default().thick_drag)]
    thick_drag: f32,

    /// A paddle in water thicker than this (viscosity 0 to 1) uses stamina.
    #[export]
    #[init(val = SwimParams::default().thick_paddle_viscosity)]
    thick_paddle_viscosity: f32,

    /// In the thickest water, a paddle empties the stamina in this time, in seconds.
    #[export]
    #[init(val = SwimParams::default().thick_paddle_stamina_seconds)]
    thick_paddle_stamina_seconds: f32,

    /// A floating bear that does not use stamina fills it in this time, in seconds.
    #[export]
    #[init(val = SwimParams::default().swim_recover_seconds)]
    swim_recover_seconds: f32,

    /// A bank whose top is higher than this above the water is climbed, not
    /// pulled up onto, in metres.
    #[export]
    #[init(val = SwimParams::default().bank_max_m)]
    bank_max_m: f32,

    /// The time to pull up onto a low bank in clear water, in seconds.
    #[export]
    #[init(val = SwimParams::default().bank_pull_seconds)]
    bank_pull_seconds: f32,

    /// In the thickest water, the pull-up takes this part more time.
    #[export]
    #[init(val = SwimParams::default().bank_thick_extra)]
    bank_thick_extra: f32,

    /// How far ahead of its centre the bear looks for a bank, in metres.
    #[export]
    #[init(val = 0.30)]
    bank_reach_m: f32,

    /// The bear pushes at a bank this long before the recorder writes
    /// `bank_stuck`, in seconds.
    #[export]
    #[init(val = SwimParams::default().bank_stuck_seconds)]
    bank_stuck_seconds: f32,

    /// The bear dives only in water at least this deep, in metres.
    #[export]
    #[init(val = SwimParams::default().dive_min_depth_m)]
    dive_min_depth_m: f32,

    /// The speed straight down while the dive button is held, in m/s.
    #[export]
    #[init(val = SwimParams::default().dive_speed)]
    dive_speed: f32,

    /// The speed straight up while the jump button is held under water, in
    /// m/s.
    #[export]
    #[init(val = SwimParams::default().rise_speed)]
    rise_speed: f32,

    /// The swim speed under water, in m/s.
    #[export]
    #[init(val = SwimParams::default().under_speed)]
    under_speed: f32,

    /// The swim speed under water with the jog button, in m/s.
    #[export]
    #[init(val = SwimParams::default().under_jog_speed)]
    under_jog_speed: f32,

    /// A bear under water that does nothing drifts up at this speed, in m/s.
    #[export]
    #[init(val = SwimParams::default().drift_up_speed)]
    drift_up_speed: f32,

    /// How fast the speed up and down changes under water, in m/s each
    /// second.
    #[export]
    #[init(val = SwimParams::default().dive_acceleration)]
    dive_acceleration: f32,

    /// Each arm gives this part of the swim speed.
    #[export]
    #[init(val = SwimParams::default().arm_share)]
    swim_arm_share: f32,

    /// Each leg gives this part of the swim speed.
    #[export]
    #[init(val = SwimParams::default().leg_share)]
    swim_leg_share: f32,

    /// The drag of the water on a tumbling bear and on a lost limb, in 1/s.
    #[export]
    #[init(val = 8.0)]
    part_water_drag: f32,

    /// A tumble in the water ends after this time under or on it, in
    /// seconds. Then the bear swims.
    #[export]
    #[init(val = 1.4)]
    tumble_float_seconds: f32,

    /// The most air bubbles behind a bear under water. 0 turns them off.
    #[export]
    #[init(val = 8)]
    bubble_amount: i32,

    /// The most rings on the water around a swimming bear. 0 turns them off.
    #[export]
    #[init(val = 5)]
    ring_amount: i32,

    /// The most splash particles at the feet of a wading or swimming bear.
    /// 0 turns the splash off.
    #[export]
    #[init(val = 20)]
    splash_amount: i32,

    /// A bear that falls into deep water slows to this fall speed at
    /// once, in m/s. Thus the water stops a tumble.
    #[export]
    #[init(val = 1.5)]
    water_entry_speed: f32,

    /// A waterfall pushes the bear in its curtain: the push in m/s each
    /// second (S-165). The push goes along the fall and down. 0 turns it
    /// off.
    #[export]
    #[init(val = 16.0)]
    fall_push_accel: f32,

    /// The push of a waterfall does not make the bear faster than this
    /// along the push, in m/s.
    #[export]
    #[init(val = 6.0)]
    fall_push_max_speed: f32,

    /// A thick fall (mud, tar) pushes with this part of the push.
    #[export]
    #[init(val = 0.4)]
    fall_thick_part: f32,

    /// The bear is in the curtain of this fall now (for the events).
    in_fall: Option<u32>,

    /// The switches of the dev menu (`bear_options.rs`).
    options: Options,
    /// The rope with the spike (`bear/rope_glue.rs`).
    rope: rope_glue::RopeKit,
    /// The bear floats now, or it is under water.
    swimming: bool,
    /// The bear is under water: the player took it down (`swim::is_diving`).
    diving: bool,
    /// The dive button and the jump button in this step.
    dive_down: bool,
    rise_down: bool,
    /// The bear swims on, up or down in this step (for the strokes).
    paddling: bool,
    /// The jog of this step makes the strokes faster.
    swim_jog: bool,
    /// How long the ragdoll is in the water, in seconds.
    float_time: f32,
    /// The bubbles behind a bear under water, and the rings around one at
    /// the surface.
    bubbles: Option<Gd<CpuParticles3D>>,
    rings: Option<Gd<CpuParticles3D>>,
    /// The water at the feet in the last physics step.
    water: Option<WaterAt>,
    /// What the water does to the bear now (`swim.rs`).
    water_state: WaterState,
    /// The bear pushes at a bank and does not get out (the event).
    bank_stuck: StuckTimer,
    /// The test input: it replaces the keys and the gamepad (`set_test_input`).
    test_input: Option<(Vector2, bool)>,
    /// The test push up (1) or down (-1) in the water (`set_test_dive`).
    test_dive: f32,
    /// The test buttons of the rope (`set_test_rope`).
    test_rope: rope_glue::RopeInput,
    /// The replay tape that the bear records now (S-124, `tape_glue.rs`).
    recording: Option<tape_glue::Recording>,
    /// The replay that gives the input now (S-124, `BfReplay`).
    playback: Option<tape_glue::Playback>,
    /// The splash at the feet.
    splash: Option<Gd<CpuParticles3D>>,
    /// The time until the bear looks again if it is in a cave, in seconds.
    cave_check_left: f32,
    /// The bear is in a cave (the fur dries slower).
    in_cave: bool,

    /// The wind from the obstacles: a velocity that carries the bear.
    /// `BfObstacles` sets it before each physics step.
    wind: Vector3,
    /// The air lifts a bear in the air: the speed up that it goes to
    /// (m/s) and how fast it changes (m/s each second). `BfObstacles`
    /// sets it before each physics step.
    lift: Vector2,
    /// Sand slows a bear on the ground: from 0 (no slow down) to 1.
    /// `BfObstacles` sets it before each physics step.
    ground_slow: f32,
    /// An obstacle threw the bear. In the air, with no input, the bear
    /// keeps this velocity on the ground plane (x, z).
    thrown: Option<Vector2>,
    /// How wet each part of the fur is (`wetness.rs`). It dries with time.
    wet: Wetness,
    /// The wet values that the model has now.
    wet_shown: [f32; PARTS],

    timers: JumpTimers,
    /// How long the player holds the button of this jump. `None`: the height is
    /// set, or the bear did not jump.
    jump_held: Option<f32>,
    jump_was_down: bool,
    let_go_was_down: bool,
    mode: Mode,
    /// The stamina, from 0 (empty) to 1 (full).
    #[init(val = 1.0)]
    stamina: f32,
    /// The stamina was gone. The bear cannot climb until some comes back.
    exhausted: bool,
    /// The time that is left until the bear can grab a wall again.
    regrab_left: f32,
    /// The bear slid off a slippery wall a moment ago. From the ground, it does
    /// not try such a wall again in this time.
    slipped_left: f32,
    /// How long the bear on the ground pushes into a wall.
    push_time: f32,
    /// The direction that the body looks at, as an angle around Y.
    yaw: f32,
    /// The move direction of the last physics step (x, z).
    last_wish: Vector2,
    /// The time in the air since the bear left the ground, in seconds.
    air_time: f32,
    /// The bear slides on a wall now.
    was_sliding: bool,
    /// Events for the playtest recorder, since its last `take_events`.
    events: Vec<String>,
    /// A second copy of the events for the autoplay bot (S-133), or
    /// `None` while no bot listens.
    tap: Option<Vec<String>>,
    /// One ray query for all ray casts.
    ray_query: Option<Gd<PhysicsRayQueryParameters3D>>,
    /// The visible bear. It turns; the collision shape does not.
    body: Option<Gd<Node3D>>,
    model: Option<Gd<BfBearModel>>,
    /// How far the drawn bear is under its capsule, in metres (`relief_under`).
    sink: Vector3,
    /// How much of the bear shows (`set_shown`).
    #[init(val = 1.0)]
    shown: f32,
    base: Base<CharacterBody3D>,
}

#[godot_api]
impl ICharacterBody3D for BfBear {
    fn ready(&mut self) {
        self.base_mut().add_to_group(BEAR_GROUP);
        self.build_body();
        self.flow_from_command_line();
        self.options_from_command_line();

        // When a new zone shows, go to its start point.
        let tree = self.base().get_tree();
        if let Some(mut terrain) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            let on_zone = self.base().callable("on_zone_changed");
            terrain.connect("zone_changed", &on_zone);
        }
        self.tape_from_command_line();
    }

    fn exit_tree(&mut self) {
        self.flush_tape();
    }

    fn physics_process(&mut self, delta: f64) {
        let delta = delta as f32;
        let Controls {
            wish,
            jog,
            jump: jump_down,
            let_go: let_go_down,
            rope,
        } = self.tick_controls();
        let jump_pressed = jump_down && !self.jump_was_down;
        self.jump_was_down = jump_down;
        let let_go_pressed = let_go_down && !self.let_go_was_down;
        self.let_go_was_down = let_go_down;
        self.last_wish = wish;
        self.dive_down = let_go_down;
        self.rise_down = jump_down;
        self.jog_down = jog;
        self.presses.update(delta, jump_pressed, let_go_pressed);
        // A new push, a jump or a rest ends the wait of a worn out bear.
        let pushes = wish != Vector2::ZERO;
        let new_push = pushes && self.stick_rest > 0.08;
        if new_push || jump_pressed || self.stamina >= self.rested_part.clamp(0.0, 1.0) {
            self.worn_out = false;
        }
        self.stick_rest = if pushes { 0.0 } else { self.stick_rest + delta };
        self.read_water();
        self.regrab_left = (self.regrab_left - delta).max(0.0);
        self.slipped_left = (self.slipped_left - delta).max(0.0);
        self.roof_reach = (self.roof_reach - delta).max(0.0);
        self.leap_left = (self.leap_left - delta).max(0.0);

        let jump_pressed = self.rope_buttons(delta, rope, jump_pressed);
        match self.mode {
            Mode::Walk if self.hangs_on_rope() => {
                self.hang(delta, wish, jog, jump_pressed, let_go_pressed)
            }
            Mode::Walk => self.walk(delta, wish, jog, jump_pressed),
            Mode::Climb(climb) => self.climb(delta, climb, wish, jump_pressed, let_go_pressed),
            Mode::Mantle { time } => self.mantle(delta, time),
            Mode::Slide(slide) => self.slide(delta, slide, wish),
            Mode::Roll(roll) => self.roll(delta, roll, wish),
            Mode::Tumble => self.tumble(delta),
        }
        self.rope_after(delta);
        self.update_view(delta);
        if self.mode != Mode::Tumble {
            self.pose_body(delta);
            self.turn_capsule();
            self.update_duck(delta);
            self.after_move(delta);
        }
        self.update_wet(delta);
        self.tape_end_tick();
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        let Ok(key) = event.try_cast::<InputEventKey>() else {
            return;
        };
        if !key.is_pressed() || key.is_echo() {
            return;
        }
        // Debug keys: 1 to 4 remove or give back one limb, 0 gives back all.
        let limb = match key.get_keycode() {
            Key::KEY_1 => Some(0),
            Key::KEY_2 => Some(1),
            Key::KEY_3 => Some(2),
            Key::KEY_4 => Some(3),
            Key::KEY_0 => {
                self.restore_limbs();
                None
            }
            // 5: a small throw, 6: a hard throw that can tear limbs.
            Key::KEY_5 => {
                self.tumble_now(false);
                None
            }
            Key::KEY_6 => {
                self.tumble_now(true);
                None
            }
            _ => None,
        };
        if let Some(i) = limb {
            let on = self.seams.stage(i) != Stage::Detached;
            self.set_seam(i, if on { 0.0 } else { 1.0 });
        }
    }
}

#[godot_api]
impl BfBear {
    /// Puts the bear on the start point of the zone: the flattest place
    /// near the centre.
    /// A new zone shows: a new segment of the replay tape, then the
    /// start point.
    #[func]
    pub fn on_zone_changed(&mut self) {
        self.tape_zone_changed();
        self.go_to_start();
        self.replay_due_actions();
    }

    #[func]
    pub fn go_to_start(&mut self) {
        let tree = self.base().get_tree();
        let Some(mut terrain) = tree.get_first_node_in_group(TERRAIN_GROUP) else {
            return;
        };
        // The terrain knows the start point. The obstacles stay away
        // from it.
        let start = terrain.call("start_point", &[]).try_to::<Vector2>();
        let (x, z) = start.map_or((0.0, 0.0), |p| (p.x, p.y));
        let height = terrain
            .call("height_at", &[x.to_variant(), z.to_variant()])
            .to::<f32>();
        let position = Vector3::new(x, height + 0.3, z);
        self.end_tumble();
        self.base_mut().set_global_position(position);
        self.base_mut().set_velocity(Vector3::ZERO);
        self.mode = Mode::Walk;
        // A new start is a new bear: all limbs and new seams. The lost
        // limbs go.
        self.remove_lost_limbs(None);
        for i in 0..4 {
            if let Some(change) = self.seams.mend(i) {
                self.seam_changed(change);
            }
        }
        self.last_feet = position;
        self.stamina = 1.0;
        self.exhausted = false;
        self.worn_out = false;
        self.wind = Vector3::ZERO;
        self.lift = Vector2::ZERO;
        self.ground_slow = 0.0;
        self.thrown = None;
        self.swimming = false;
        self.diving = false;
        self.water_state = WaterState::Dry;
        self.bank_stuck = StuckTimer::default();
        self.event("restart");
    }

    /// Removes or gives back a limb: "LeftArm", "RightArm", "LeftLeg"
    /// or "RightLeg". S-114 and the dev menu (S-113) call this.
    #[func]
    pub fn set_limb(&mut self, part: GString, present: bool) {
        let Some(i) = limb_index(&part) else {
            return;
        };
        // A limb that goes falls into the world.
        self.set_seam(i, if present { 1.0 } else { 0.0 });
    }

    /// Gives back all limbs. The lost limbs in the world go.
    #[func]
    pub fn restore_limbs(&mut self) {
        for i in 0..4 {
            self.set_seam(i, 1.0);
            if let Some(model) = &mut self.model {
                model.bind_mut().set_sewn(i, false);
            }
        }
    }

    /// Takes health away from the seam of a limb (0 to 1). At 0, the limb
    /// falls off. Obstacles that tear limbs (S-129) call this.
    #[func]
    pub fn damage_seam(&mut self, part: GString, amount: f32) {
        let Some(i) = limb_index(&part) else {
            return;
        };
        if let Some(change) = self.seams.damage(i, amount) {
            self.seam_changed(change);
        }
    }

    /// Gives the health of the seam of a limb, from 0 (off) to 1 (new).
    #[func]
    pub fn seam_health(&self, part: GString) -> f32 {
        limb_index(&part).map_or(0.0, |i| self.seams.health(i))
    }

    /// The switches of the bear now (the dev menu shows them).
    pub fn options(&self) -> Options {
        self.options
    }

    /// Sets a switch of the bear (`bear_options.rs`), for example "throw". Gives
    /// false if there is no such switch or value.
    #[func]
    pub fn set_option(&mut self, key: GString, value: i32) -> bool {
        let key = key.to_string();
        let done = u8::try_from(value).is_ok_and(|value| self.options.set(&key, value));
        if done {
            self.tape_action(tape::Action::Switch {
                key: key.clone(),
                value: value as u8,
            });
            self.event(&format!("switch:{key}:{value}"));
        }
        done
    }

    /// Tells if the bear tumbles now (it is a ragdoll).
    #[func]
    pub fn is_tumbling(&self) -> bool {
        self.mode == Mode::Tumble
    }

    /// A dev tool: throws the bear, so it tumbles. A hard throw goes down
    /// into the ground fast and can tear limbs.
    #[func]
    pub fn tumble_now(&mut self, hard: bool) {
        if self.mode == Mode::Tumble {
            return;
        }
        self.tape_action(tape::Action::Tumble { hard });
        let forward = Vector3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let (velocity, cause) = if hard {
            (forward * 4.0 + Vector3::new(0.0, -13.0, 0.0), "dev_hard")
        } else {
            (forward * 2.5 + Vector3::new(0.0, 4.5, 0.0), "dev")
        };
        // A hard throw starts a little above the ground.
        if hard {
            let up = self.base().get_global_position() + Vector3::new(0.0, 0.25, 0.0);
            self.base_mut().set_global_position(up);
        }
        self.start_tumble(velocity, cause);
    }

    /// Tells if the player holds the move stick (not in a tumble).
    #[func]
    pub fn stick_held(&self) -> bool {
        self.last_wish.length() > 0.01 && self.mode != Mode::Tumble
    }

    /// Takes health away from a seam, for an obstacle (S-129). `limb` is
    /// 0 to 3, in the order of the limbs. If the bear does not have
    /// that limb, the next limb that it has gets the damage. Gives the
    /// limb that got it, or -1.
    #[func]
    pub fn tear_limb(&mut self, limb: i32, amount: f32) -> i32 {
        for k in 0..4 {
            let i = (limb.max(0) as usize + k) % 4;
            if self.limbs.has(i) {
                if let Some(change) = self.seams.damage(i, amount) {
                    self.seam_changed(change);
                }
                return i as i32;
            }
        }
        -1
    }

    /// Tells if the bear has a limb, for example "LeftLeg".
    #[func]
    pub fn has_limb(&self, part: GString) -> bool {
        let name = part.to_string();
        LIMBS
            .iter()
            .position(|l| l.name() == name)
            .is_some_and(|i| self.limbs.has(i))
    }

    /// Gives the name of the gait now, for example "walk" or "hop".
    #[func]
    pub fn gait_name(&self) -> GString {
        GString::from(self.gait_profile().gait.name())
    }

    /// Kills the bear and starts it again at the start point (R16).
    /// `cause` is a short name for the playtest recorder, for example
    /// "smoke:time". There is no other penalty.
    #[func]
    pub fn die(&mut self, cause: GString) {
        self.event(&format!("death:{cause}"));
        self.go_to_start();
    }

    /// Keeps an event for the playtest recorder. Other nodes use it,
    /// for example the smoke edge ("smoke_enter").
    #[func]
    pub fn report_event(&mut self, name: GString) {
        self.event(&name.to_string());
    }

    /// Sets the wind from the obstacles for the next physics step. The
    /// wind is a velocity that carries the bear, in m/s.
    #[func]
    pub fn set_wind(&mut self, wind: Vector3) {
        self.wind = wind;
    }

    /// Sets the lift of the air for the next physics step: the speed up
    /// (m/s) that a bear in the air goes to, and how fast it changes
    /// (m/s each second). Use 0 and 0 for no lift.
    #[func]
    pub fn set_lift(&mut self, speed: f32, accel: f32) {
        self.lift = Vector2::new(speed, accel);
    }

    /// Sets the slow down of the ground for the next physics step: 0 is
    /// none, 0.5 is half speed and a lower jump.
    #[func]
    pub fn set_ground_slow(&mut self, slow: f32) {
        self.ground_slow = slow.clamp(0.0, 0.95);
    }

    /// An obstacle hits or throws the bear: the bear gets this velocity.
    /// A bear on a wall lets go. In the air, the bear keeps the speed
    /// until the player gives a direction or the bear lands.
    #[func]
    pub fn knock(&mut self, velocity: Vector3) {
        if let (Mode::Tumble, Some(ragdoll)) = (self.mode, &mut self.ragdoll) {
            let now = ragdoll
                .torso()
                .map_or(Vector3::ZERO, |t| t.get_linear_velocity());
            ragdoll.push(velocity - now);
            return;
        }
        match self.mode {
            Mode::Climb(_) => {
                self.event("let_go:knock");
                self.let_go(velocity);
            }
            Mode::Mantle { .. } | Mode::Slide(_) | Mode::Roll(_) => {
                self.mode = Mode::Walk;
                self.base_mut().set_velocity(velocity);
            }
            Mode::Walk => self.base_mut().set_velocity(velocity),
            Mode::Tumble => {}
        }
        self.timers = JumpTimers::default();
        self.thrown = Some(Vector2::new(velocity.x, velocity.z));
        self.regrab_left = self.regrab_time;
    }

    /// Makes the fur wet (1 is fully wet). The fur dries with time.
    #[func]
    pub fn make_wet(&mut self, wet: f32) {
        self.wet.soak(wet);
    }

    /// Puts the bear at a place on the ground (a dev tool).
    #[func]
    pub fn go_to(&mut self, position: Vector3) {
        self.tape_action(tape::Action::GoTo {
            pos: [position.x, position.y, position.z],
            look: [0.0, 0.0],
        });
        self.go_to_inner(position);
    }

    fn go_to_inner(&mut self, position: Vector3) {
        self.end_tumble();
        self.base_mut().set_global_position(position);
        // A place under water: the bear floats at the surface, not on the
        // bed (on seed 1 the dev menu put it 75 m deep in lake #32).
        self.read_water();
        if let Some(w) = self.water.filter(|w| w.level > position.y) {
            self.float_to_surface(w.level, w.density);
        }
        self.base_mut().set_velocity(Vector3::ZERO);
        self.mode = Mode::Walk;
        self.thrown = None;
        // A teleport ends a swim (S-163): the fur stays as wet as it is.
        self.swimming = false;
        self.diving = false;
        self.water_state = WaterState::Dry;
        self.bank_stuck = StuckTimer::default();
        self.event("dev:go_to");
    }

    /// Puts the bear at a place on the ground and turns it to look along
    /// (x, z) (a dev tool: the dev menu "go to the nearest cave mouth").
    #[func]
    pub fn go_to_facing(&mut self, position: Vector3, look: Vector2) {
        self.tape_action(tape::Action::GoTo {
            pos: [position.x, position.y, position.z],
            look: [look.x, look.y],
        });
        self.go_to_inner(position);
        if look.length() > 0.01 {
            self.yaw = look.x.atan2(look.y);
        }
    }

    /// Replaces the keys and the gamepad with a fixed push: the move
    /// direction in the world (x, z) and the jog button. A test uses it
    /// (the swim check). `Vector2::ZERO` with `false` makes the bear
    /// stand; `clear_test_input` gives the keys back.
    #[func]
    pub fn set_test_input(&mut self, wish: Vector2, jog: bool) {
        self.test_input = Some((wish, jog));
    }

    /// Holds the dive button (-1) or the jump button (1) for a test, or none
    /// (0). It counts only while `set_test_input` is on.
    #[func]
    pub fn set_test_dive(&mut self, dive: f32) {
        self.test_dive = dive;
    }

    /// Holds the rope button for a test, and pushes up (1) or down (-1) the
    /// rope. It counts only while `set_test_input` is on.
    #[func]
    pub fn set_test_rope(&mut self, button: bool, climb: f32) {
        self.test_rope = rope_glue::RopeInput {
            button,
            up: climb > 0.0,
            down: climb < 0.0,
            ..self.test_rope
        };
    }

    /// Holds the triggers for a test: the left one aims, the right one throws.
    #[func]
    pub fn set_test_triggers(&mut self, aim: bool, throw: bool) {
        self.test_rope.aim = aim;
        self.test_rope.throw = throw;
    }

    /// Tells if the bear is under water.
    #[func]
    pub fn is_diving(&self) -> bool {
        self.diving
    }

    /// The height of the water that the bear swims or tumbles in. `None` out
    /// of the water. The follow camera reads it.
    pub fn swim_level(&self) -> Option<f32> {
        let in_water = self.swimming || self.float_time > 0.0;
        self.water.filter(|_| in_water).map(|w| w.level)
    }

    /// Gives the keys and the gamepad back to the player.
    #[func]
    pub fn clear_test_input(&mut self) {
        self.test_input = None;
        self.test_dive = 0.0;
        self.test_rope = rope_glue::RopeInput::default();
    }

    /// Gives the gravity on the bear (m/s each second) and the factor
    /// for a fall. The launch vents use them.
    pub fn gravity(&self) -> (f32, f32) {
        (self.fall_acceleration, self.fall_gravity_factor)
    }

    /// Gives the stamina, from 0 (empty) to 1 (full).
    #[func]
    pub fn stamina_part(&self) -> f32 {
        self.stamina
    }

    /// Tells if the stamina was gone and the bear cannot climb yet.
    #[func]
    pub fn is_exhausted(&self) -> bool {
        self.exhausted || self.pants_on_rope()
    }

    /// Sets how much of the bear shows (0 to 1). The follow camera fades
    /// the bear when it is too close to it. The shadow stays.
    pub fn set_shown(&mut self, shown: f32) {
        // The steps of the dither: less than one is no change.
        let shown = (shown.clamp(0.0, 1.0) * 16.0).round() / 16.0;
        if shown == self.shown {
            return;
        }
        self.shown = shown;
        self.apply_shown();
    }

    fn apply_shown(&mut self) {
        if let Some(mut model) = self.model.clone() {
            model.bind_mut().set_shown(self.shown);
        }
        if let Some(ragdoll) = &self.ragdoll {
            ragdoll.set_shown(self.shown);
        }
    }

    /// Gives how much of the bear shows (0 to 1).
    #[func]
    pub fn shown(&self) -> f32 {
        self.shown
    }

    /// How far the drawn bear is from its body, in metres. It is less than 0
    /// just after a step up, and the camera goes with the drawn bear.
    #[func]
    pub fn drawn_height(&self) -> f32 {
        self.step_gap.y
    }

    /// The normal of the ground that the bear slides on. The camera uses it.
    pub fn slide_normal(&self) -> Option<Vec3> {
        match self.mode {
            Mode::Slide(slide) => Some(slide.normal),
            _ => None,
        }
    }

    /// The normal of the wall that the bear holds, while it does not climb up.
    pub fn held_wall(&self) -> Option<Vec3> {
        match self.mode {
            Mode::Climb(climb) if climb.velocity().y < 0.1 => Some(climb.normal),
            _ => None,
        }
    }

    /// Tells if the bear holds on to a wall or a rope, so that rock can be
    /// behind the camera.
    pub fn holds_on(&self) -> bool {
        self.is_climbing() || self.on_its_rope()
    }

    /// Tells if the bear is on a wall now.
    #[func]
    pub fn is_climbing(&self) -> bool {
        matches!(self.mode, Mode::Climb(_))
    }

    /// Gives one line of text for the debug overlay.
    #[func]
    pub fn debug_text(&self) -> GString {
        let stamina = self.stamina * 100.0;
        let mode = match self.mode {
            Mode::Walk if self.swimming => format!(
                "{}{}   water {:.2} m   viscosity {:.2}   wet {:.0}%   stamina {stamina:.0}%",
                self.water.filter(|_| self.diving).map_or_else(
                    || "swim".to_string(),
                    |w| format!(
                        "dive {:.1} m",
                        w.level - self.base().get_global_position().y - HALF_HEIGHT
                    )
                ),
                if self.exhausted { " (tired)" } else { "" },
                self.water.map_or(0.0, |w| w.depth),
                self.water.map_or(0.0, |w| w.viscosity),
                self.wet.mean() * 100.0
            ),
            Mode::Walk if self.water_state == WaterState::Wade => format!(
                "wade   water {:.2} m   wet {:.0}%   stamina {stamina:.0}%",
                self.water.map_or(0.0, |w| w.depth),
                self.wet.mean() * 100.0
            ),
            Mode::Walk if self.hangs_on_rope() => {
                format!("{}   stamina {stamina:.0}%", self.rope_text())
            }
            Mode::Walk if self.exhausted => format!("walk (tired)   stamina {stamina:.0}%"),
            Mode::Walk => format!("walk   stamina {stamina:.0}%"),
            Mode::Mantle { .. } => format!("onto a ledge   stamina {stamina:.0}%"),
            Mode::Slide(slide) => format!(
                "seat slide {:.1} m/s   slope {:.0} deg   stamina {stamina:.0}%",
                slide.velocity.length(),
                slope_angle(slide.normal).to_degrees()
            ),
            Mode::Roll(roll) => format!("roll {:.1} m/s   stamina {stamina:.0}%", roll.speed),
            Mode::Tumble => format!("tumble {:.1} s   stamina {stamina:.0}%", self.settle.time),
            Mode::Climb(c) => format!(
                "climb   slope {:.0} deg   grip {:.2}   slide {:.2} m/s   stamina {stamina:.0}%",
                slope_angle(c.normal).to_degrees(),
                c.grip,
                c.slide_speed
            ),
        };
        let seams: Vec<String> = (0..4)
            .map(|i| format!("{:.0}", self.seams.health(i) * 100.0))
            .collect();
        let text = format!(
            "{mode}   gait {}   limbs {}   seams {}%{}",
            self.gait_profile().gait.name(),
            self.limbs.label(),
            seams.join("/"),
            match self.sign_says() {
                0 => String::new(),
                n => format!("   ring {n}"),
            }
        );
        GString::from(&text)
    }

    /// Gives the state of the bear for the playtest recorder.
    #[func]
    pub fn recorder_state(&self) -> VarDictionary {
        let velocity = self.base().get_velocity();
        let on_floor = self.base().is_on_floor();
        let speed = velocity.length();
        let (state, slope, grip) = match self.mode {
            Mode::Climb(c) => (
                if c.slide_speed > 0.01 {
                    "slide"
                } else {
                    "climb"
                },
                slope_angle(c.normal).to_degrees(),
                c.grip,
            ),
            Mode::Mantle { .. } => ("mantle", 0.0, -1.0),
            Mode::Slide(slide) => ("seat_slide", slope_angle(slide.normal).to_degrees(), -1.0),
            Mode::Roll(_) => ("roll", 0.0, -1.0),
            Mode::Tumble => ("tumble", 0.0, -1.0),
            Mode::Walk if self.swimming => ("swim", 0.0, -1.0),
            Mode::Walk if self.hangs_on_rope() => ("rope", 0.0, -1.0),
            Mode::Walk => {
                let state = if !on_floor {
                    if velocity.y > 0.0 {
                        "jump"
                    } else {
                        "fall"
                    }
                } else if speed > (self.walk_speed + self.jog_speed) * 0.5 {
                    "jog"
                } else if speed > 0.05 {
                    "walk"
                } else {
                    "idle"
                };
                let slope = if on_floor {
                    self.base()
                        .get_floor_normal()
                        .angle_to(Vector3::UP)
                        .to_degrees()
                } else {
                    0.0
                };
                (state, slope, -1.0)
            }
        };
        let mut d = VarDictionary::new();
        d.set("pos", self.base().get_global_position());
        d.set("velocity", velocity);
        // The movement in one word, as the animation sees it (`flow.rs`).
        d.set("move", self.view.state.name());
        d.set("speed", speed);
        d.set("state", state);
        d.set("slope_deg", slope);
        // -1: the recorder asks the terrain for the grip below the bear.
        d.set("grip", grip);
        d.set("stamina", self.stamina);
        d.set("exhausted", self.exhausted);
        d.set("limbs", self.limbs.count() as i64);
        let seam_min = (0..4).map(|i| self.seams.health(i)).fold(1.0, f32::min);
        d.set("seam_min", seam_min);
        d.set("gait", self.gait_profile().gait.name());
        let anim_us = self
            .model
            .as_ref()
            .map_or(0.0, |m| m.bind().anim_microseconds());
        d.set("anim_us", anim_us);
        // In a tumble, the stick does nothing: the bear is not stuck.
        let held = self.last_wish.length() > 0.01 && self.mode != Mode::Tumble;
        d.set("stick_held", held);
        // The water at the feet (S-160). A bear in the air above the
        // water is not in it.
        let feet_y = self.base().get_global_position().y;
        d.set("wet", self.wet.mean());
        if let Some(w) = self.water.filter(|w| self.swimming || feet_y < w.level) {
            let state = match self.water_state {
                _ if self.swimming => "swim",
                WaterState::Dry => "shallow",
                other => other.name(),
            };
            d.set("water_body", w.number as i64);
            d.set("water_kind", w.kind);
            d.set("water_depth", w.depth);
            d.set("water_state", state);
            d.set("water_viscosity", w.viscosity);
            d.set("water_flow", w.flow[0].hypot(w.flow[1]));
        }
        d
    }

    /// Starts or stops a second copy of the events for the autoplay bot
    /// (S-133). The recorder keeps its own copy.
    #[func]
    pub fn set_event_tap(&mut self, on: bool) {
        self.tap = on.then(Vec::new);
    }

    /// Gives the events of the second copy since the last call.
    pub fn take_tap_events(&mut self) -> Vec<String> {
        self.tap.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Gives the events since the last call and forgets them. Each event
    /// is a short name, for example "jump", "grab" or "let_go:jump_off".
    #[func]
    pub fn take_events(&mut self) -> PackedStringArray {
        let events = std::mem::take(&mut self.events);
        events.iter().map(GString::from).collect()
    }
}

impl BfBear {
    /// One step on the ground or in the air.
    fn walk(&mut self, delta: f32, wish: Vector2, jog: bool, jump_pressed: bool) {
        if self.update_water() {
            self.swim(delta, wish, jog);
            return;
        }
        if self.stays_flat(delta) {
            return;
        }
        let Some(wish) = self.staggers(delta, wish) else {
            return;
        };
        let jump_pressed = jump_pressed && self.footing() > 0.5;
        if self.is_ball() {
            self.roll_as_ball(delta, wish, jump_pressed);
            return;
        }
        let max_slope = self.max_slope_degrees.to_radians();
        self.base_mut().set_floor_max_angle(max_slope);
        let on_floor = self.base().is_on_floor();

        let mut velocity = self.base().get_velocity();
        velocity += self.fall_push(delta, velocity);
        // A throw ends when the bear is on the ground and does not go up.
        if on_floor && velocity.y <= 0.01 {
            self.thrown = None;
        }

        // A jog uses stamina. A tired bear walks.
        let jogging = jog && wish != Vector2::ZERO && !self.exhausted && self.stamina > 0.0;
        // Pushing at a rock without a step costs nothing.
        let runs = Vector2::new(velocity.x, velocity.z).length() > 0.3;
        if jogging && on_floor && runs {
            self.stamina -= delta / self.jog_stamina_seconds.max(0.1);
            if self.stamina <= 0.0 {
                self.stamina = 0.0;
                self.exhausted = true;
                self.event("tired:jog");
            }
        }

        // Speed on the ground plane. Fewer limbs are slower.
        let gait = self.gait_profile();
        let slow = if on_floor {
            1.0 - self.ground_slow
        } else {
            1.0
        };
        let water_slow = swim::walk_scale(
            self.water_state,
            self.water.map_or(0.0, |w| w.viscosity),
            &self.swim_params(),
        );
        let speed = gait.speed_scale
            * self.slope_part(wish)
            * slow
            * water_slow
            * if jogging {
                self.jog_speed
            } else {
                self.walk_speed
            };
        let speed = if self.duck.on {
            speed.min(self.duck_speed.max(0.1))
        } else {
            speed
        };
        // A leap out of the water has no ground to push against.
        if on_floor || self.water_state != WaterState::Dry {
            self.leaps = false;
        }
        let speed = if self.leaps {
            speed.min(self.under_jog_speed * 1.2)
        } else {
            speed
        };
        let mut target = (wish.x * speed, wish.y * speed);
        // The wind carries the bear: it is a part of the speed that the
        // bear goes to. An obstacle that threw the bear gives the speed
        // in the air while the player gives no direction.
        target.0 += self.wind.x;
        target.1 += self.wind.z;
        if let (false, true, Some(thrown)) = (on_floor, wish == Vector2::ZERO, self.thrown) {
            target = (thrown.x, thrown.y);
        }
        let rate = if wish == Vector2::ZERO {
            self.deceleration
        } else {
            self.acceleration
        };
        let control = if on_floor { 1.0 } else { self.air_control };
        // Just after the bear leaves a wall, it keeps its speed in the
        // air if the player gives no direction.
        let keeps_speed = !on_floor && wish == Vector2::ZERO && self.regrab_left > 0.0;
        let flows = if on_floor {
            self.flow_turns
        } else {
            self.flow_air
        };
        let flies = !on_floor && wish == Vector2::ZERO && self.thrown.is_some();
        if keeps_speed {
        } else if flows && !flies {
            let run = self.jog_speed * gait.speed_scale * slow * water_slow;
            let v = self.steer_level(delta, velocity, wish, speed, run, on_floor);
            velocity.x = v.x;
            velocity.z = v.y;
        } else {
            let (vx, vz) = approach((velocity.x, velocity.z), target, rate * control * delta);
            velocity.x = vx;
            velocity.z = vz;
        }

        // A short press of jump is a low jump.
        if let Some(held) = self.jump_held {
            if self.jump_was_down && held < TAP_S && self.options.is_on("low_jump") {
                self.jump_held = Some(held + delta);
            } else {
                self.jump_held = None;
                if !self.jump_was_down && velocity.y > 0.0 && self.options.is_on("low_jump") {
                    velocity.y *= self.tap_jump_part.clamp(0.1, 1.0).sqrt();
                    self.event("low_jump");
                }
            }
        }

        // Gravity and the jump.
        if on_floor {
            velocity.y = velocity.y.max(0.0);
        } else {
            let factor = if velocity.y < 0.0 {
                self.fall_gravity_factor
            } else {
                1.0
            };
            let gravity = self
                .throw_gravity()
                .unwrap_or(self.fall_acceleration * factor);
            velocity.y = (velocity.y - gravity * delta).max(-self.max_fall_speed);
            // Warm air lifts the bear, up to the speed that the air gives.
            if self.lift.y > 0.0 && self.lift.x > velocity.y {
                velocity.y = (velocity.y + self.lift.y * delta).min(self.lift.x);
            }
        }
        // A bear without legs cannot jump.
        if self.timers.update(
            delta,
            on_floor,
            jump_pressed && gait.can_jump(),
            self.coyote_time,
            self.jump_buffer_time,
        ) {
            let height = self.jump_height * gait.jump_scale * (1.0 - self.ground_slow * 0.8);
            velocity.y = jump_speed(height, self.fall_acceleration);
            self.presses.forget_jump();
            self.jump_held = Some(0.0);
            self.event("jump");
            // In a corner under a roof there is no room for a jump.
            let place = to_glam(self.base().get_global_position());
            if self.corner.pushes(place) {
                self.roof_reach = ROOF_REACH_S;
            }
        }

        velocity = self.rope_tether(velocity, delta);
        if self.try_step(&mut velocity, wish, delta) {
            return;
        }
        if on_floor && velocity.y < 0.5 {
            self.go_beside(&mut velocity, delta);
            self.stands_in_corner(&mut velocity, wish);
        }
        let place = self.base().get_global_position();
        self.base_mut().set_velocity(velocity);
        self.base_mut().move_and_slide();
        if on_floor && self.flow_steps {
            self.look_beside(to_glam(velocity));
            self.look_corner(place, wish, speed, delta);
            self.try_duck(wish);
        }
        // From the air to the ground: the bear runs, rolls, slides or tumbles on.
        let lands = !on_floor && self.base().is_on_floor() && self.air_time > 0.05;
        if lands && self.land(velocity, wish) {
            self.stay_above_ground();
            return;
        }
        // A hard hit (a landing, a wall in the air) makes the bear tumble.
        let after = self.base().get_velocity();
        let hit = impact(to_glam(velocity), to_glam(after));
        if self.flow_fails {
            if self.meet_wall(delta, to_glam(velocity), wish, on_floor) {
                return;
            }
        } else if hit >= self.tumble_params().impact_speed && !(lands && self.flow_landings) {
            let what = if self.base().is_on_floor() {
                "land"
            } else {
                "wall"
            };
            if what == "wall" && hit <= self.tuck_save_speed && self.catch_wall(delta, wish) {
                return;
            }
            self.start_tumble(velocity, what);
            return;
        }
        self.stay_above_ground();
        if self.keep_balance(delta) {
            return;
        }
        if on_floor && !self.base().is_on_floor() && self.try_lip() {
            return;
        }

        // Turn the body to the move direction.
        if wish != Vector2::ZERO {
            let wanted = wish.x.atan2(wish.y);
            self.turn_to(wanted, delta);
        }

        // A landing after a long time in the air is an event.
        if self.base().is_on_floor() {
            if self.air_time > 0.5 {
                let fall = -velocity.y.min(0.0);
                self.event(&format!("land:{:.1}s:{fall:.1}m/s", self.air_time));
            }
            self.air_time = 0.0;
        } else {
            self.air_time += delta;
        }

        // The stamina comes back on the ground, but not during a jog.
        if self.base().is_on_floor() && !jogging {
            self.recovers(delta);
        }
        self.try_grab(delta, wish);
        self.try_slide();
        if self.mode == Mode::Walk {
            self.try_tuck(wish);
        }
        if self.mode == Mode::Walk && jogging {
            self.try_sand(delta);
        }
    }

    /// Gives the change of velocity that a waterfall makes in this step
    /// (S-165): zero if the bear is not in a curtain. The push goes down
    /// the fall; it stops when the bear is as fast as `fall_push_max_speed`
    /// along it. The recorder gets `fall_in:#<number>` and `fall_out`.
    fn fall_push(&mut self, delta: f32, velocity: Vector3) -> Vector3 {
        let feet = self.base().get_global_position();
        let push = if self.fall_push_accel > 0.0 {
            self.base()
                .get_tree()
                .get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|t| t.try_cast::<BfTerrain>().ok())
                .and_then(|t| t.bind().fall_push_at(feet.x, feet.y + 0.2, feet.z))
        } else {
            None
        };
        let Some(push) = push else {
            if self.in_fall.take().is_some() {
                self.event("fall_out");
            }
            return Vector3::ZERO;
        };
        if self.in_fall != Some(push.fall) {
            self.in_fall = Some(push.fall);
            self.event(&format!("fall_in:#{}", push.fall));
        }
        let dir = Vector3::new(push.direction[0], push.direction[1], push.direction[2]);
        let part = if push.thick {
            self.fall_thick_part.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let room = (self.fall_push_max_speed - velocity.dot(dir)).max(0.0);
        dir * (self.fall_push_accel * push.strength * part * delta).min(room)
    }

    /// Starts a climb if the bear pushes into a surface that is too
    /// steep to walk. This uses 2 ray casts at most.
    fn try_grab(&mut self, delta: f32, wish: Vector2) {
        let velocity = self.base().get_velocity();
        let timed = if self.flow_fails
            && !self.base().is_on_floor()
            && self.presses.jumped(self.knock_catch_window)
        {
            self.knock_timed_catch
        } else {
            0.0
        };
        let can_grab = wish != Vector2::ZERO
            && self.gait_profile().climb.can_climb
            && !self.exhausted
            && !self.worn_out
            && self.regrab_left <= 0.0
            && velocity.length() <= self.max_grab_speed.max(timed);
        if !can_grab {
            self.push_time = 0.0;
            return;
        }
        let Some(mut surface) = self.surface() else {
            return;
        };
        let p = self.climb_params();
        let centre = to_glam(self.base().get_global_position()) + Vec3::Y * HALF_HEIGHT;
        let push = Vec3::new(wish.x, 0.0, wish.y).normalize_or_zero();
        // On the ground, a roof is no wall. A leap gets hold of it.
        let leaps = self.roof_reach > 0.0;
        let most = if self.base().is_on_floor() && !leaps {
            p.grab_angle
        } else {
            p.max_angle
        };
        let found = find_grab(&mut surface, centre, push, most, &p).or_else(|| {
            // The roof over the head of a bear in a wedge.
            let up = (push + Vec3::Y * 0.7).normalize();
            let hit = surface.cast(centre, centre + up * (p.radius + p.reach))?;
            (leaps && slope_angle(hit.normal) <= most && push.dot(hit.normal) < -0.2).then_some(hit)
        });
        let Some(hit) = found else {
            self.push_time = 0.0;
            return;
        };
        let slippery = self.base().is_on_floor() && self.too_slippery(surface.grip(&hit));
        if slippery && self.slipped_left > 0.0 {
            self.push_time = 0.0;
            return;
        }
        // In the air, the bear grabs at once.
        self.push_time += delta;
        let runs = self.flow_climb
            && Vector2::new(self.view.velocity.x, self.view.velocity.z).length()
                > self.walk_speed * 1.3;
        let delay = if runs {
            self.run_grab_delay.min(self.grab_delay)
        } else {
            self.grab_delay
        };
        if self.base().is_on_floor() && self.push_time < delay && !leaps {
            return;
        }
        self.push_time = 0.0;
        if slippery {
            self.slipped_left = SLIPPED_S;
        }
        // The wall took the speed away in this step, so the speed of the step
        // before counts.
        let speed = if self.flow_climb && self.view.velocity.length() > velocity.length() {
            self.view.velocity
        } else {
            to_glam(velocity)
        };
        // Too fast for the paws: the bear hits the wall in the next step.
        if self.flow_fails && !self.swimming && !self.paws_hold(speed, hit.normal, wish) {
            return;
        }
        if speed.length() > self.knock_catch && timed > 0.0 {
            self.event(&format!("catch:{:.1}m/s", speed.length()));
        }
        self.presses.forget_jump();
        // The paws work to stop a fast bear.
        let hard = (speed.length() - 3.5).max(0.0) * self.grab_speed_stamina.max(0.0);
        self.stamina = (self.stamina - hard).max(0.02);
        let climb = Climb::start(&mut surface, hit, speed, &p);
        self.base_mut().set_velocity(Vector3::ZERO);
        // The body is still a little away from the place on the wall. It
        // swings there in the next steps, and does not jump.
        self.grab_gap = if self.flow_climb {
            centre - climb.centre
        } else {
            Vec3::ZERO
        };
        self.set_centre(climb.centre + self.grab_gap);
        self.mode = Mode::Climb(climb);
        self.was_sliding = false;
        self.swimming = false;
        self.diving = false;
        self.event("grab");
    }

    /// A bear that flies fast into a wall, with the stick to it, catches it
    /// with its paws. Gives false if it cannot.
    fn catch_wall(&mut self, delta: f32, wish: Vector2) -> bool {
        if !self.flow_climb {
            return false;
        }
        let wait = std::mem::replace(&mut self.regrab_left, 0.0);
        let most = self.max_grab_speed;
        self.max_grab_speed = most.max(self.tuck_save_speed);
        self.try_grab(delta, wish);
        self.max_grab_speed = most;
        let caught = matches!(self.mode, Mode::Climb(_));
        if !caught {
            self.regrab_left = wait;
        }
        caught
    }

    /// One step on a wall.
    fn climb(
        &mut self,
        delta: f32,
        mut climb: Climb,
        wish: Vector2,
        jump_pressed: bool,
        let_go_pressed: bool,
    ) {
        let p = self.climb_params();
        let gait = self.gait_profile();
        // A bear without arms cannot hold a wall.
        if !gait.climb.can_climb {
            self.event("let_go:no_arms");
            self.let_go(to_godot(climb.slide_velocity()));
            return;
        }
        let Some(mut surface) = self.surface() else {
            self.event("let_go:no_physics");
            self.let_go(Vector3::ZERO);
            return;
        };
        // The let-go button (R21): the bear drops with a small push off the wall.
        if let_go_pressed {
            self.event("let_go:button");
            self.let_go(to_godot(climb.normal * 0.3 + climb.slide_velocity()));
            return;
        }
        let input = wall_input(Vec2::new(wish.x, wish.y), climb.normal);
        if jump_pressed && input.y < -self.jump_off_stick.clamp(0.0, 1.0) {
            // The stick points away from the wall: jump off. The stick to the
            // side turns the jump.
            let up = jump_speed(self.climb_jump_height, self.fall_acceleration);
            let (right, _) = wall_axes(climb.normal);
            let side = if self.flow_climb { input.x } else { 0.0 };
            let level = (climb.normal + right * side) * self.climb_jump_push;
            self.presses.forget_jump();
            self.event("let_go:jump_off");
            self.let_go(to_godot(level + Vec3::Y * up));
            return;
        }
        // Otherwise: a hop the way of the stick (R20). It costs stamina. A
        // press near the end of a hop starts the next one.
        let window = if self.flow_climb {
            self.jump_buffer_time
        } else {
            0.0
        };
        self.rhythm.update(delta, jump_pressed);
        if !climb.is_hopping() && self.presses.take_jump(window) {
            let way = if self.flow_climb { input } else { Vec2::Y };
            let (higher, cost) = if self.hop_rhythm {
                self.rhythm.hop(self.climb_hop_time)
            } else {
                (1.0, 1.0)
            };
            climb.hop(way, self.climb_hop_height * higher, self.climb_hop_time);
            let cost = cost * self.climb_hop_stamina.max(0.0) * hang_cost(climb.angle, &p);
            self.stamina -= cost * gait.climb.stamina_factor;
            let row = self.rhythm.row;
            self.event(&if row > 0 {
                format!("hop:{row}")
            } else {
                "hop".into()
            });
        }
        let sliding_now = climb.slide_speed > 0.01;
        if sliding_now != self.was_sliding {
            self.was_sliding = sliding_now;
            self.event(if sliding_now { "slide" } else { "slide_stop" });
        }

        // A push at a place where the climb can't go on costs nothing.
        let pushes = input.length() > 0.3 && !climb.is_hopping();
        self.stall.update(climb.centre, pushes, delta);
        let moving = input.length() > 0.05 && climb.blocked == 0.0 && !self.stall.is_stuck();
        let sliding = climb.slide_speed > 0.01;
        let share = if self.flow_climb && self.jog_down && moving && input.y > -0.3 {
            let limbs = match self.limbs.count() {
                4 => 1.0,
                3 => 0.7,
                _ => 0.0,
            };
            limbs * scramble_share(climb.angle, climb.grip, self.stamina, &p)
        } else {
            0.0
        };
        climb.set_scramble(if p.scramble_speed > 0.0 { share } else { 0.0 }, delta);
        let factor = gait.climb.stamina_factor;
        let drain = stamina_drain(climb.angle, moving, sliding, &p);
        let drain = drain + (p.scramble_drain - drain).max(0.0) * climb.scramble;
        self.stamina -= drain * factor * delta;
        if self.stamina <= 0.0 {
            self.stamina = 0.0;
            self.exhausted = true;
            self.worn_out = true;
            self.event("let_go:no_stamina");
            self.let_go(to_godot(climb.slide_velocity()));
            return;
        }

        let blocked = climb.blocked;
        match climb.step(&mut surface, input, delta, &p) {
            Step::Hold => {
                let settle = (-self.grab_settle_rate.max(1.0) * delta).exp();
                self.grab_gap *= settle;
                self.set_centre(climb.centre + self.grab_gap);
                self.mode = Mode::Climb(climb);
            }
            // A roof is over the edge: there is no room to stand.
            Step::Ground { feet } if self.no_room_up_there(feet) => {
                climb.stop();
                climb.blocked = blocked + delta;
                self.mode = Mode::Climb(climb);
            }
            Step::Ground { feet } => {
                // The upright bear looks at the wall that it came from.
                self.yaw = (-climb.normal.x).atan2(-climb.normal.z);
                self.event("mantle");
                let to = to_godot(feet) + Vector3::new(0.0, 0.008, 0.0);
                let way = to - self.base().get_global_position();
                if way.y < 0.06 && way.length() < 0.07 {
                    // It slid back to the ground: it stands there already, with
                    // no edge to pull itself over.
                    self.base_mut().set_global_position(to);
                    self.base_mut().set_velocity(Vector3::ZERO);
                    self.mode = Mode::Walk;
                    self.after_change();
                    self.base_mut().apply_floor_snap();
                    return;
                }
                let slower = if self.options.is_on("heave") {
                    HEAVE_SLOWER
                } else {
                    1.0
                };
                self.start_mantle(to, climb.velocity(), self.mantle_time * slower);
                self.mantle_path = self.mantle_path.around(0.5);
            }
            Step::LetGo { velocity } => {
                self.event("let_go:slide_or_edge");
                // On a slippery face, the bear sits down and slides on.
                if self.flow_slide
                    && climb.slide_speed > 0.5
                    && climb.angle.to_degrees() < flow_glue::SLIDE_MAX_DEGREES
                {
                    let along = velocity - climb.normal * velocity.dot(climb.normal);
                    // The upright body is farther from the face than the
                    // body on the wall.
                    let out = (HALF_HEIGHT - RADIUS) * climb.normal.y.max(0.0) + 0.005;
                    self.set_centre(climb.centre + self.grab_gap + climb.normal * out);
                    self.start_slide(along, climb.normal, "wall");
                    return;
                }
                self.let_go(to_godot(velocity));
                if self.flow_climb {
                    self.timers.forgive(self.wall_coyote_time);
                }
                // A fast slide off a wall makes the bear tumble.
                if velocity.length() >= self.tumble_params().let_go_speed {
                    self.start_tumble(to_godot(velocity), "slide");
                }
            }
        }
    }

    /// The bear slides off a wall with this grip.
    fn too_slippery(&self, grip: f32) -> bool {
        grip <= self.loose_grip + 0.05
    }

    /// Stops the climb. The bear falls with this velocity.
    fn let_go(&mut self, velocity: Vector3) {
        if let Mode::Climb(climb) = self.mode {
            self.yaw = (-climb.normal.x).atan2(-climb.normal.z);
            if self.too_slippery(climb.grip) {
                self.slipped_left = SLIPPED_S;
            }
        }
        self.mode = Mode::Walk;
        self.timers = JumpTimers::default();
        self.regrab_left = self.regrab_time;
        self.push_time = 0.0;
        self.base_mut().set_velocity(velocity);
    }

    /// Gives the tuning values of the tumble from the exported fields.
    fn tumble_params(&self) -> TumbleParams {
        TumbleParams {
            impact_speed: self.tumble_impact_speed.max(1.0),
            let_go_speed: self.tumble_let_go_speed.max(0.5),
            spin_per_speed: self.tumble_spin_per_speed.max(0.0),
            max_spin: self.tumble_max_spin.max(0.0),
            rest_speed: self.tumble_rest_speed.max(0.01),
            rest_spin: self.tumble_rest_spin.max(0.01),
            rest_time: self.tumble_rest_seconds.max(0.0),
            min_time: self.tumble_min_seconds.max(0.1),
            max_time: self.tumble_max_seconds.max(0.5),
        }
    }

    /// Gives the tuning values of the seams from the exported fields.
    fn tear_params(&self) -> TearParams {
        TearParams {
            damage_speed: self.seam_damage_speed.max(0.0),
            damage_per_speed: self.seam_damage_per_speed.max(0.0),
            thread_wear_per_m: self.thread_wear_per_m.max(0.0),
        }
    }

    /// The gravity on the ragdoll in m/s each second: the fall gravity
    /// of the bear.
    fn ragdoll_gravity(&self) -> f32 {
        self.fall_acceleration * self.fall_gravity_factor.max(0.1)
    }

    /// Starts a tumble. The ragdoll starts with this velocity. `cause`
    /// is a short name for the recorder, for example "land".
    fn start_tumble(&mut self, velocity: Vector3, cause: &str) {
        if self.ragdoll.is_some() {
            return;
        }
        let Some(mut model) = self.model.clone() else {
            return;
        };
        let looseness = [0, 1, 2, 3].map(|i| self.seams.looseness(i));
        let parts = model.bind().ragdoll_parts(looseness);
        if parts.is_empty() {
            return;
        }
        let facing = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let spin = start_spin(to_glam(velocity), facing, &self.tumble_params());
        let most = self.tumble_max_spin;
        let spin = (spin * self.slam_spin.max(1.0)).clamp_length_max(most);
        let world_gravity = ProjectSettings::singleton()
            .get_setting("physics/3d/default_gravity")
            .try_to::<f32>()
            .unwrap_or(9.8)
            .max(0.1);
        let scale = self.ragdoll_gravity() / world_gravity;
        let mut owner = self.base().clone().upcast::<PhysicsBody3D>();
        self.ragdoll = Some(Ragdoll::build(
            &mut owner,
            parts,
            velocity,
            to_godot(spin),
            scale,
        ));
        self.apply_shown();
        model.set_visible(false);
        self.set_capsule(false);
        self.mode = Mode::Tumble;
        self.swimming = false;
        self.diving = false;
        self.float_time = 0.0;
        self.settle = Settle::default();
        let level = Vector2::new(velocity.x, velocity.z) * self.tumble_keep.clamp(0.0, 1.0);
        self.tumble_way =
            (self.flow_tumble && velocity.y < -3.0 && level.length() > 0.8).then_some(level);
        self.timers = JumpTimers::default();
        self.push_time = 0.0;
        self.event(&format!("tumble:{cause}:{:.1}m/s", velocity.length()));
    }

    /// One step of a tumble: the hits tear the seams, the bear follows
    /// the ragdoll, and it gets up when the ragdoll is at rest.
    fn tumble(&mut self, delta: f32) {
        let gravity = Vector3::new(0.0, -self.ragdoll_gravity(), 0.0);
        let wind = self.wind;
        let drag = self.tumble_wind_drag.max(0.0);
        let Some(ragdoll) = self.ragdoll.as_mut() else {
            self.mode = Mode::Walk;
            return;
        };
        let hits = ragdoll.step(delta, gravity);
        // The first hit on the ground stops the bodies. The tumble goes on the
        // way that the bear had.
        if self.settle.time >= 0.06 {
            if let Some(way) = self.tumble_way.take() {
                let now = ragdoll
                    .torso()
                    .map_or(Vector3::ZERO, |t| t.get_linear_velocity());
                let want = Vector3::new(way.x, now.y.max(way.length() * 0.35), way.y);
                ragdoll.push(want - now);
            }
        }
        ragdoll.wind(wind, drag);
        let Some(torso) = ragdoll.torso() else {
            self.get_up(false);
            return;
        };
        let tear = self.tear_params();
        for (limb, speed) in hits {
            let (_, change) = self.seams.hit(limb, speed, &tear);
            if let Some(change) = change {
                self.seam_changed(change);
            }
        }
        // The bear node follows the body, so the camera and the other
        // nodes see where the bear is.
        // The node stays above the ground, so the tests that look for a
        // fall through the ground do not see a ragdoll that lies flat.
        let at = torso.get_global_position();
        // In the water, each part floats and the river carries it (S-170).
        // After a moment the bear swims.
        if self.tumble_in_water(delta, at) {
            return;
        }
        let velocity = torso.get_linear_velocity();
        let (place, ground) = self.open_ground(at);
        if place != at {
            self.get_up(false);
            return;
        }
        let mut feet = at - Vector3::new(0.0, HALF_HEIGHT, 0.0);
        if let Some(ground) = ground {
            feet.y = feet.y.max(ground);
        }
        self.base_mut().set_global_position(feet);
        self.base_mut().set_velocity(velocity);
        let spin = torso.get_angular_velocity().length();
        let p = self.tumble_params();
        if self.try_recover(at, velocity) {
            return;
        }
        // The body fell through the ground: the same event as for the
        // bear on its feet, so the tests count it.
        let below = ground.filter(|g| at.y < g - 1.0);
        if let Some(g) = below {
            self.event(&format!("back_on_ground:{:.2}m", g - at.y));
        }
        let below = below.is_some();
        if self.settle.update(delta, velocity.length(), spin, &p) || below {
            self.get_up(false);
        }
    }

    /// Ends a tumble: the bear stands up where the ragdoll lies, and the
    /// pose moves back from the ragdoll to the animation. In the water
    /// (`afloat`), it stays at the height of the ragdoll.
    fn get_up(&mut self, afloat: bool) {
        let Some(ragdoll) = self.ragdoll.take() else {
            return;
        };
        let world = ragdoll.transforms();
        let torso = ragdoll.torso().map(|t| t.get_global_transform());
        let time = self.settle.time;
        ragdoll.free();
        self.set_capsule(true);
        self.mode = Mode::Walk;
        self.timers = JumpTimers::default();
        self.air_time = 0.0;
        self.regrab_left = self.regrab_time;
        self.base_mut().set_velocity(Vector3::ZERO);
        let Some(torso) = torso else {
            self.show_model(None);
            return;
        };
        let b = torso.basis;
        let basis =
            glam::Mat3::from_cols(to_glam(b.col_a()), to_glam(b.col_b()), to_glam(b.col_c()));
        self.yaw = get_up_yaw(basis);
        // The feet go on the ground below the body.
        let (at, ground) = self.open_ground(torso.origin);
        if at != torso.origin {
            let far = at.distance_to(torso.origin);
            self.event(&format!("back_on_ground:{far:.2}m"));
        }
        let mut feet = Vector3::new(at.x, at.y - HALF_HEIGHT, at.z);
        if let Some(mut surface) = self.surface().filter(|_| !afloat) {
            let from = to_glam(at) + Vec3::Y * 0.3;
            if let Some(hit) = surface.cast(from, from - Vec3::Y * 1.5) {
                feet = to_godot(hit.point);
            }
        }
        if let Some(ground) = ground {
            feet.y = feet.y.max(ground);
        }
        self.base_mut()
            .set_global_position(feet + Vector3::new(0.0, 0.02, 0.0));
        self.last_feet = feet;
        self.show_model(Some(&world));
        self.event(&format!("get_up:{time:.1}s"));
    }

    /// Removes the ragdoll at once, with no move back (a restart).
    fn end_tumble(&mut self) {
        if let Some(ragdoll) = self.ragdoll.take() {
            ragdoll.free();
            self.set_capsule(true);
            self.mode = Mode::Walk;
            self.show_model(None);
        }
    }

    /// Shows the model again after a tumble, turned to `yaw`. With the
    /// ragdoll pose, the model moves from it to the animation.
    fn show_model(&mut self, world: Option<&[(crate::bear_shape::PartId, Transform3D)]>) {
        let Some(mut model) = self.model.clone() else {
            return;
        };
        let basis = Basis::from_quaternion(Quaternion::from_axis_angle(Vector3::UP, self.yaw));
        let pivot = Vector3::new(0.0, HALF_HEIGHT, 0.0);
        model.set_basis(basis);
        model.set_position(pivot - basis * pivot);
        model.set_visible(true);
        let mut m = model.bind_mut();
        m.reset_anim();
        if let Some(world) = world {
            m.blend_from_world(world);
        }
    }

    /// Turns the collision capsule on or off.
    fn set_capsule(&mut self, on: bool) {
        if let Some(shape) = &mut self.shape {
            shape.set_deferred("disabled", &(!on).to_variant());
        }
    }

    /// The floor below a point, if there is a terrain: the ground, or
    /// the cave floor in a cave (S-164, `BfTerrain::floor_at`).
    fn ground_height(&self, at: Vector3) -> Option<f32> {
        let mut terrain = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)?;
        terrain
            .call(
                "floor_at",
                &[at.x.to_variant(), at.y.to_variant(), at.z.to_variant()],
            )
            .try_to::<f32>()
            .ok()
            .filter(|h| h.is_finite())
    }

    /// Tells if a point is surely over the floor, at a small cost.
    fn over_the_floor(&self, at: Vector3) -> bool {
        self.base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|t| t.try_cast::<crate::terrain::BfTerrain>().ok())
            .is_some_and(|t| in_the_air(&t.bind(), at))
    }

    /// Gives the place of the bear and the ground under it. The wall of a
    /// cave is a mesh, and a bear that is close to it can be a few centimetres
    /// in the rock of the field. The ground there is the hill above the cave,
    /// up to 200 m higher, so it does not count (`None`). A bear that is deep
    /// in the rock gets its last place in the open.
    fn open_ground(&mut self, at: Vector3) -> (Vector3, Option<f32>) {
        // The feet of a body with its middle here are over the floor too.
        let feet = at - Vector3::new(0.0, HALF_HEIGHT, 0.0);
        if self.over_the_floor(at) && self.over_the_floor(feet) {
            self.open_at = Some(at);
            return (at, None);
        }
        // Deep in the rock, the way up to the hill is long to search, and the
        // last place in the open says it all.
        let up = |i: i32| at + Vector3::new(0.0, 0.1 * ROCK_OVER_M * i as f32, 0.0);
        if !(0..=10).any(|i| self.over_the_floor(up(i))) {
            match self.open_at {
                Some(open) if open.distance_to(at) < IN_THE_WALL_M => return (at, None),
                Some(open) if open.distance_to(at) < LOST_M => return (open, None),
                _ => {}
            }
        }
        let Some(ground) = self.ground_height(at) else {
            return (at, None);
        };
        if ground - at.y < ROCK_OVER_M {
            self.open_at = Some(at);
            return (at, Some(ground));
        }
        match self.open_at {
            Some(open) if open.distance_to(at) < IN_THE_WALL_M => (at, None),
            Some(open) if open.distance_to(at) < LOST_M => (open, None),
            _ => (at, Some(ground)),
        }
    }

    /// Gives `BfTerrain::relief_under` for a point, or zero without a terrain.
    fn relief_under(&self, at: Vector3) -> Vector3 {
        let tree = self.base().get_tree();
        tree.get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|t| t.try_cast::<crate::terrain::BfTerrain>().ok())
            .map_or(Vector3::ZERO, |t| t.bind().relief_under(at.x, at.y, at.z))
    }

    /// The strength of the bear comes back for this long, in seconds of a rest
    /// on level ground.
    pub(crate) fn recovers(&mut self, seconds: f32) {
        let gain = seconds / self.stamina_recover_seconds.max(0.01);
        self.stamina = (self.stamina + gain).min(1.0);
        if self.stamina >= self.regrab_stamina_part.clamp(0.0, 1.0) {
            self.exhausted = false;
        }
    }

    /// Gives `BfTerrain::floor_slack_at` for a point, or 0 without a terrain.
    fn floor_slack(&self, at: Vector3) -> f32 {
        let Some(mut terrain) = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
        else {
            return 0.0;
        };
        terrain
            .call(
                "floor_slack_at",
                &[at.x.to_variant(), at.y.to_variant(), at.z.to_variant()],
            )
            .try_to::<f32>()
            .ok()
            .filter(|s| s.is_finite())
            .unwrap_or(0.0)
    }

    /// Sets the health of a seam (a dev key, the dev menu, a restart).
    fn set_seam(&mut self, limb: usize, health: f32) {
        self.tape_action(tape::Action::Seam {
            limb: limb as u8,
            health,
        });
        if let Some(change) = self.seams.set(limb, health) {
            self.seam_changed(change);
        }
    }

    /// A seam changed its stage: events, stuffing, the look of the
    /// limb, the gait, and a lost limb in the world.
    fn seam_changed(&mut self, change: Change) {
        let name = Seams::limb_name(change.limb);
        self.event(&format!("seam:{name}:{}", change.to.name()));
        let looseness = self.seams.looseness(change.limb);
        if let Some(ragdoll) = &mut self.ragdoll {
            ragdoll.loosen(change.limb, looseness);
        }
        if change.to > change.from {
            let amount = match change.to {
                Stage::Frayed => 6,
                Stage::Torn => 14,
                _ => 24,
            };
            self.puff(change.limb, amount);
        }
        if change.to == Stage::Detached {
            // The hole on a body that tumbles shows its stuffing too.
            let tuft = self
                .model
                .as_mut()
                .and_then(|m| m.bind_mut().body_tuft(change.limb));
            let torso = self.ragdoll.as_ref().and_then(|r| r.torso());
            if let (Some(tuft), Some(mut torso)) = (tuft, torso) {
                lost_limb::add_looks(&mut torso, &[tuft]);
            }
            self.drop_limb(change.limb);
            self.event(&format!("limb_lost:{name}"));
        }
        if change.from == Stage::Detached {
            // The limb is on again: it is not in the world any more.
            self.remove_lost_limbs(Some(change.limb));
        }
        self.update_limb_looks();
        self.change_limbs(self.seams.working());
    }

    /// Gives the model the look of each limb from its seam.
    fn update_limb_looks(&mut self) {
        let looks = [0, 1, 2, 3].map(|i| match self.seams.stage(i) {
            Stage::Detached => LimbLook::Gone,
            Stage::Dangling => LimbLook::Dangling,
            _ => LimbLook::On {
                loose: self.seams.looseness(i),
            },
        });
        if let Some(mut model) = self.model.clone() {
            model.bind_mut().set_limb_looks(looks);
        }
    }

    /// Makes a limb that came off into a lost limb in the world.
    fn drop_limb(&mut self, limb: usize) {
        let Some(mut model) = self.model.clone() else {
            return;
        };
        let Some((def, looks, transform)) = model.bind_mut().limb_part(limb) else {
            return;
        };
        let from_ragdoll = self.ragdoll.as_mut().and_then(|r| r.detach(limb));
        let (mut transform, linear, angular) = from_ragdoll.unwrap_or_else(|| {
            let v = model
                .bind()
                .thread_velocity(limb, 1.0 / 60.0)
                .unwrap_or(self.base().get_velocity());
            (transform, v, Vector3::ZERO)
        });
        let Some(mut parent) = self.base().get_parent() else {
            return;
        };
        transform.origin.y +=
            lost_limb::lift_out_of_floor(&def.collider, &transform, |p| self.ground_height(p));
        let owner = self.base().clone().upcast::<PhysicsBody3D>();
        let spec = LostLimbSpec {
            limb,
            id: LIMBS[limb],
            def,
            looks,
            transform,
            linear,
            angular,
            gravity_scale: 1.0,
        };
        let mut lost = lost_limb::spawn(
            &mut parent,
            &owner,
            spec,
            self.max_lost_limbs.max(1) as usize,
        );
        let world_gravity = ProjectSettings::singleton()
            .get_setting("physics/3d/default_gravity")
            .try_to::<f32>()
            .unwrap_or(9.8)
            .max(0.1);
        lost.set_gravity_scale(self.ragdoll_gravity() / world_gravity);
        lost.bind_mut()
            .set_water_drag(self.part_water_drag, self.ragdoll_gravity());
    }

    /// Removes the lost limbs of one limb (or of all limbs) from the world.
    fn remove_lost_limbs(&mut self, limb: Option<usize>) {
        let tree = self.base().get_tree();
        for node in tree.get_nodes_in_group(LOST_LIMB_GROUP).iter_shared() {
            let Ok(mut lost) = node.try_cast::<BfLostLimb>() else {
                continue;
            };
            if limb.is_none_or(|l| lost.bind().limb() == l) {
                lost.remove_from_group(LOST_LIMB_GROUP);
                lost.queue_free();
            }
        }
    }

    /// After a step on the ground or on a wall: the dangling threads
    /// wear with the distance, and the bear sews on a lost limb that it
    /// stands on.
    fn after_move(&mut self, delta: f32) {
        let feet = self.base().get_global_position();
        // A jump to a new place (a restart, a dev tool) is not a move.
        let moved = feet.distance_to(self.last_feet);
        self.last_feet = feet;
        if moved < 1.0 {
            let tear = self.tear_params();
            for change in self.seams.wear(moved, &tear) {
                self.seam_changed(change);
            }
        }
        let lost = (0..4).any(|i| self.seams.stage(i) == Stage::Detached);
        // A bear that floats beside its limb can sew it on too, but not one
        // that dives.
        let dives = self.diving || (self.swimming && self.dive_down);
        // On a slope, it holds the wall or sits, in place of standing.
        let rests = match self.mode {
            Mode::Walk if self.hangs_on_rope() => self.view.velocity.length() < 2.0,
            Mode::Walk => self.base().is_on_floor() || self.swimming,
            Mode::Climb(climb) => climb.velocity().length() < 0.1,
            Mode::Slide(slide) => slide.velocity.length() < 0.3,
            _ => false,
        };
        // On its seat, the stick up the hill holds the bear in its place.
        let holds = matches!(self.mode, Mode::Slide(_));
        let still = rests && (holds || self.last_wish == Vector2::ZERO) && !dives;
        // At the edge of the water, the bear floats in and out. There it sews
        // while it is slow, and also when the stick pushes to the limb.
        let wet = self.swimming || self.water_state != WaterState::Dry;
        let slow = self.view.velocity.length() < 0.8 && self.mode != Mode::Tumble;
        let still = still || (wet && slow && !dives);
        self.wet_left = if wet {
            1.0
        } else {
            (self.wet_left - delta).max(0.0)
        };
        if lost {
            self.look_for_limbs(feet);
        } else {
            self.near_limb = None;
        }
        if !(lost && still) {
            // One wave or one swing does not undo the stitches.
            self.sew_hold = if lost && (self.wet_left > 0.0 || self.hangs_on_rope()) {
                (self.sew_hold - 0.5 * delta).max(0.0)
            } else {
                0.0
            };
            return;
        }
        self.sew_wait = self.sew_wait.saturating_sub(1);
        if self.sew_wait == 0 {
            const EVERY: u32 = 6;
            self.sew_wait = EVERY;
            self.try_sew(delta * EVERY as f32);
        }
    }

    /// Finds the nearest lost limb now and then, for the pose.
    fn look_for_limbs(&mut self, from: Vector3) {
        self.look_wait = self.look_wait.saturating_sub(1);
        if self.look_wait > 0 {
            return;
        }
        self.look_wait = 15;
        let tree = self.base().get_tree();
        self.near_limb = tree
            .get_nodes_in_group(LOST_LIMB_GROUP)
            .iter_shared()
            .filter_map(|n| n.try_cast::<BfLostLimb>().ok())
            .filter(|l| self.seams.stage(l.bind().limb()) == Stage::Detached)
            .map(|l| l.get_global_position())
            .min_by(|a, b| a.distance_to(from).total_cmp(&b.distance_to(from)))
            .filter(|at| at.distance_to(from) < 15.0)
            .map(to_glam);
    }

    /// Sews on a lost limb of the bear that is near and at rest, after
    /// the bear stood still on it for `sew_seconds`. `dt` is the time
    /// since the last call.
    fn try_sew(&mut self, dt: f32) {
        // A bear that floats or holds a wall has its limb beside it, not at its
        // feet.
        let (up, more) = if self.swimming {
            (HALF_HEIGHT, 1.5)
        } else if self.is_climbing() || self.hangs_on_rope() {
            (HALF_HEIGHT, 1.0)
        } else {
            (0.1, 1.0)
        };
        let centre = self.base().get_global_position() + Vector3::new(0.0, up, 0.0);
        let reach = self.sew_distance_m.max(0.0) * more;
        let tree = self.base().get_tree();
        let found = tree
            .get_nodes_in_group(LOST_LIMB_GROUP)
            .iter_shared()
            .filter_map(|n| n.try_cast::<BfLostLimb>().ok())
            .filter(|l| {
                self.seams.stage(l.bind().limb()) == Stage::Detached
                    && (l.bind().is_frozen()
                        || l.bind().is_afloat()
                        || l.get_linear_velocity().length() < 0.4)
            })
            .map(|l| {
                let far = l.bind().distance_to(centre);
                (far, l)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let near = found.as_ref().is_some_and(|(far, _)| *far <= reach);
        if let Some((far, limb)) = &found {
            if !near || limb.bind().is_hopping() {
                self.call_limb(*far, limb.clone(), centre);
            }
        }
        let Some((_, lost)) = found.filter(|_| near) else {
            if self.wet_left <= 0.0 {
                self.sew_hold = 0.0;
            }
            return;
        };
        self.sew_hold += dt;
        if self.sew_hold >= self.sew_seconds.max(0.0) {
            self.sew_hold = 0.0;
            let limb = lost.bind().limb();
            self.event(&format!("limb_sewn:{}", Seams::limb_name(limb)));
            if let Some(change) = self.seams.mend(limb) {
                self.seam_changed(change);
            }
            if let Some(model) = &mut self.model {
                model.bind_mut().set_sewn(limb, true);
            }
            self.puff(limb, 6);
        }
    }

    /// A lost limb that the bear can see hops to it. One that is very near
    /// comes out of its crack too.
    fn call_limb(&mut self, far: f32, mut limb: Gd<BfLostLimb>, centre: Vector3) {
        const NEAR_M: f32 = 0.7;
        if far > self.limb_hop_m {
            return;
        }
        let at = limb.get_global_position();
        let way = to_glam(at - centre).normalize_or(Vec3::NEG_Y);
        let sees = self.surface().is_some_and(|mut rock| {
            let hit = rock.cast(to_glam(centre), to_glam(at));
            hit.is_none_or(|h| to_godot(h.point).distance_to(at) < 0.15)
        });
        if far > NEAR_M && !sees {
            return;
        }
        // It waits a little off its seam, as it hangs on the body.
        let which = limb.bind().limb();
        let seam = self.model.as_ref().and_then(|m| m.bind().seam_place(which));
        let place = match seam {
            Some((joint, out)) => joint + out * 0.03,
            None => centre + to_godot(way * 0.18),
        };
        let turn = self.body.as_ref().map(|b| b.get_global_basis());
        let to = Transform3D::new(turn.unwrap_or_default(), place);
        if limb.bind_mut().hop_to(to) {
            self.event("limb_hops");
        }
    }

    /// Stuffing pops out at the seam of a limb (`bear_puffs.rs`).
    fn puff(&mut self, limb: usize, amount: i32) {
        let place = self.model.as_ref().and_then(|m| m.bind().seam_place(limb));
        let from_ragdoll = self
            .ragdoll
            .as_ref()
            .and_then(|r| Some((r.limb_position(limb)?, r.torso()?.get_global_position())))
            .map(|(at, middle)| (at, at - middle));
        let (Some((at, out)), Some(puffs)) = (from_ragdoll.or(place), &mut self.puffs) else {
            return;
        };
        let power = (amount as f32 / 24.0).sqrt();
        puffs.bind_mut().stuffing(at, out, amount, power);
    }

    /// What the bear does now (`flow.rs`).
    pub fn move_view(&self) -> &MoveView {
        &self.view
    }

    /// Keeps an event for the playtest recorder. At most 64 events wait;
    /// without a recorder, the oldest go.
    fn event(&mut self, name: &str) {
        if self.events.len() >= 64 {
            self.events.remove(0);
        }
        self.events.push(name.to_string());
        if let Some(tap) = &mut self.tap {
            if tap.len() < 256 {
                tap.push(name.to_string());
            }
        }
    }

    /// Puts the centre of the bear at a position.
    fn set_centre(&mut self, centre: Vec3) {
        let feet = to_godot(centre) - Vector3::new(0.0, HALF_HEIGHT, 0.0);
        self.base_mut().set_global_position(feet);
    }

    /// Gives the physics world as a climbing surface.
    fn surface(&mut self) -> Option<RaySurface> {
        let space = self.base().get_world_3d()?.get_direct_space_state()?;
        if self.ray_query.is_none() {
            let mut query = PhysicsRayQueryParameters3D::new_gd();
            let mut exclude = Array::<Rid>::new();
            exclude.push(self.base().get_rid());
            query.set_exclude(&exclude);
            // A ray that starts below the ground must not hit it.
            query.set_hit_back_faces(false);
            // The rays do not see the parts of the bear (the ragdoll and
            // the lost limbs).
            query.set_collision_mask(!BEAR_PARTS_LAYER);
            self.ray_query = Some(query);
        }
        Some(RaySurface {
            space,
            query: self.ray_query.clone()?,
            terrain: self
                .base()
                .get_tree()
                .get_first_node_in_group(TERRAIN_GROUP),
        })
    }

    /// Gives what the limbs of the bear can do (the gait table).
    fn gait_profile(&self) -> GaitProfile {
        let tuning = GaitTuning {
            armless_walk_speed: self.armless_walk_speed_scale.clamp(0.05, 1.0),
            hop_speed: self.hop_speed_scale.clamp(0.05, 1.0),
            hop_arm_slowdown: self.hop_arm_slowdown.clamp(0.0, 0.45),
            hop_jump: self.hop_jump_scale.clamp(0.0, 1.0),
            crawl_speed: self.crawl_speed_scale.clamp(0.02, 1.0),
            drag_speed: self.drag_speed_scale.clamp(0.02, 1.0),
            wriggle_speed: self.wriggle_speed_scale.clamp(0.02, 1.0),
            one_arm_max_degrees: self.one_arm_climb_degrees,
            one_arm_stamina: self.one_arm_stamina_factor.max(0.1),
            one_leg_stamina: self.one_leg_stamina_factor.max(0.1),
            no_legs_stamina: self.no_legs_stamina_factor.max(0.1),
        };
        profile(self.limbs, &tuning)
    }

    /// Changes the limbs that work. The recorder gets an event for each
    /// change.
    fn change_limbs(&mut self, limbs: LimbSet) {
        if limbs == self.limbs {
            return;
        }
        for (i, limb) in LIMBS.iter().enumerate() {
            if limbs.has(i) != self.limbs.has(i) {
                let what = if limbs.has(i) { "limb_on" } else { "limb_off" };
                self.event(&format!("{what}:{}", limb.name()));
            }
        }
        self.limbs = limbs;
        self.event(&format!("gait:{}", self.gait_profile().gait.name()));
    }

    /// Gives the tuning values of the climb from the exported fields.
    fn climb_params(&self) -> ClimbParams {
        let start = self.max_slope_degrees;
        // With one arm, the bear holds only less steep surfaces.
        let max = match self.gait_profile().climb.max_degrees {
            Some(limit) => self.climb_max_degrees.min(limit),
            None => self.climb_max_degrees.max(self.hang_max_degrees),
        };
        ClimbParams {
            start_angle: start.to_radians(),
            stop_angle: (start - self.climb_stop_margin_degrees.max(0.0)).to_radians(),
            max_angle: max.max(start).to_radians(),
            grab_angle: max.min(self.climb_max_degrees).max(start).to_radians(),
            hang_drain: self.hang_stamina_factor,
            radius: RADIUS,
            half_height: HALF_HEIGHT,
            reach: self.climb_reach.max(0.02),
            climb_speed: self.climb_speed,
            gravity: self.fall_acceleration,
            firm_grip: self.firm_grip,
            loose_grip: self.loose_grip.min(self.firm_grip),
            slow_slide_speed: self.slow_slide_speed,
            let_go_slide_speed: self.let_go_slide_speed,
            drain_per_second: 1.0 / self.stamina_seconds.max(0.1),
            gentle_drain_factor: self.gentle_drain_factor.clamp(0.0, 1.0),
            carry_up: if self.flow_climb {
                self.climb_carry_up
            } else {
                0.0
            },
            carry_along: if self.flow_climb {
                self.climb_carry_along
            } else {
                0.0
            },
            carry_brake: self.climb_carry_brake.max(0.5),
            climb_acceleration: if self.flow_climb {
                self.climb_acceleration.max(0.5)
            } else {
                1000.0
            },
            scramble_speed: self.scramble_speed.max(0.0),
            scramble_drain: 1.0 / self.scramble_seconds.max(0.1),
            ..ClimbParams::default()
        }
    }

    /// Turns the model and poses its parts. On the ground, the model
    /// stands and looks along `yaw`. On a wall, the belly is on the wall
    /// and the head is up. The animation (`anim.rs`) poses the parts.
    fn pose_body(&mut self, delta: f32) {
        let Some(mut body) = self.body.clone() else {
            return;
        };
        let (target, rate, mode) = match self.mode {
            Mode::Climb(climb) => {
                // Under a roof, the legs hang down from the arms.
                let level =
                    Vec3::new(climb.normal.x, 0.0, climb.normal.z).normalize_or(climb.normal);
                let wall = climb
                    .normal
                    .lerp(level, HANG_TILT * self.view.hang)
                    .normalize();
                let (_, up) = wall_axes(wall);
                let (up, forward) = (to_godot(up), to_godot(-wall));
                let basis = Basis::from_cols(up.cross(forward), up, forward);
                (
                    basis.get_quaternion(),
                    self.climb_turn_rate,
                    AnimMode::Climb {
                        travel: climb.travel,
                    },
                )
            }
            Mode::Mantle { .. } => (
                Quaternion::from_axis_angle(Vector3::UP, self.yaw),
                self.climb_turn_rate * 2.5,
                AnimMode::Mantle,
            ),
            Mode::Walk if self.swimming => (
                Quaternion::from_axis_angle(Vector3::UP, self.yaw),
                self.climb_turn_rate * 2.5,
                AnimMode::Swim(self.swim_move()),
            ),
            Mode::Walk if self.hangs_on_rope() => {
                (self.hang_turn(), self.climb_turn_rate, AnimMode::Ground)
            }
            Mode::Slide(_) => (
                // The body lies along the slope and looks down the way.
                self.slide_turn(),
                self.climb_turn_rate,
                AnimMode::Ground,
            ),
            Mode::Walk | Mode::Roll(_) | Mode::Tumble => (
                Quaternion::from_axis_angle(Vector3::UP, self.yaw),
                self.climb_turn_rate * 2.5,
                AnimMode::Ground,
            ),
        };
        let now = body.get_basis().get_quaternion();
        let k = 1.0 - (-rate.max(0.0) * delta).exp();
        let turn = now.slerp(target, k).normalized();
        let basis = Basis::from_quaternion(turn);
        // The body turns around the centre of the bear, not around the feet.
        let pivot = Vector3::new(0.0, HALF_HEIGHT, 0.0);
        let hangs = if matches!(self.mode, Mode::Climb(_)) {
            HANG_LOWER_M * self.view.hang
        } else {
            0.0
        };
        let place = pivot - basis * pivot + Vector3::DOWN * hangs;
        body.set_basis(basis);
        // The ground near the eye has clefts and cups that the collision does not
        // have. The drawn bear goes down into them.
        let feet = self.base().get_global_position();
        let low = match self.mode {
            Mode::Walk if self.base().is_on_floor() => self.relief_under(feet),
            Mode::Climb(_) | Mode::Slide(_) => self.relief_under(feet),
            _ => Vector3::ZERO,
        };
        self.sink += (low - self.sink) * (1.0 - (-14.0 * delta).exp());
        self.step_gap *= (-self.step_settle_rate.max(1.0) * delta).exp();
        let step = to_godot(self.step_gap);
        body.set_position(place + self.sink + step);

        let Some(mut model) = self.model.clone() else {
            return;
        };
        let Some(mut ground) = self.surface() else {
            return;
        };
        let on_floor = self.mode == Mode::Walk && self.base().is_on_floor();
        let floor_normal = if on_floor {
            to_glam(self.base().get_floor_normal())
        } else {
            Vec3::Y
        };
        let input = AnimInput {
            dt: delta,
            model: glam::Affine3A::from_rotation_translation(
                glam::Quat::from_xyzw(turn.x, turn.y, turn.z, turn.w),
                to_glam(self.base().get_global_position() + place + step),
            ),
            on_floor,
            floor_normal,
            mode,
            limbs: self.limbs,
            profile: self.gait_profile(),
            view: self.view,
        };
        model.bind_mut().animate(&input, &mut ground);
        let feet_y = self.base().get_global_position().y;
        let floor_y = if on_floor { feet_y } else { feet_y - 1.0 };
        model.bind_mut().after_pose(delta, floor_y);
    }

    /// Reads the keys and the gamepad.
    fn read_input(&mut self) -> Controls {
        if let Some((wish, jog)) = self.test_input {
            return Controls {
                wish,
                jog,
                jump: self.test_dive > 0.0,
                let_go: self.test_dive < 0.0,
                rope: self.test_rope,
            };
        }
        let tree = self.base().get_tree();
        let Some(camera) = tree.get_first_node_in_group(FOLLOW_CAMERA_GROUP) else {
            return Controls::default();
        };
        let Ok(camera) = camera.try_cast::<godot::classes::Camera3D>() else {
            return Controls::default();
        };
        // While a debug camera or the dev menu is active, the bear does not move.
        if !camera.is_current() || crate::dev_menu::is_open() {
            return Controls::default();
        }

        let input = Input::singleton();
        let key = |k: Key| input.is_physical_key_pressed(k);
        let axis = |negative: bool, positive: bool| (positive as i32 - negative as i32) as f32;
        let mut stick = Vector2::new(
            axis(
                key(Key::A) || key(Key::LEFT),
                key(Key::D) || key(Key::RIGHT),
            ),
            axis(key(Key::W) || key(Key::UP), key(Key::S) || key(Key::DOWN)),
        );
        let pad = Vector2::new(
            input.get_joy_axis(0, JoyAxis::LEFT_X),
            input.get_joy_axis(0, JoyAxis::LEFT_Y),
        );
        if pad.length() > self.stick_dead_zone {
            stick += pad;
        }
        if stick.length() > 1.0 {
            stick = stick.normalized();
        }

        // "Up" on the stick is "away from the camera". When the camera turns
        // by itself, a stick that the player holds keeps its way in the
        // world, until the player lets it go or moves it to another side.
        let mut yaw = camera.get_global_rotation().y;
        let alone = camera
            .clone()
            .try_cast::<crate::follow_camera::BfFollowCamera>()
            .map_or(0.0, |c| c.bind().turned_alone());
        self.stick_from = match self.stick_from {
            _ if stick == Vector2::ZERO => None,
            Some((from, turned)) if from.angle_to(stick).abs() < 0.9 => Some((from, turned)),
            _ => Some((stick, alone)),
        };
        if let Some((_, turned)) = self.stick_from {
            yaw -= alone - turned;
        }
        let (sin, cos) = yaw.sin_cos();
        let wish = Vector2::new(
            stick.x * cos + stick.y * sin,
            -stick.x * sin + stick.y * cos,
        );

        let jog = key(Key::SHIFT) || input.is_joy_button_pressed(0, JoyButton::RIGHT_SHOULDER);
        let jump = key(Key::SPACE) || input.is_joy_button_pressed(0, JoyButton::A);
        let let_go = key(Key::C) || input.is_joy_button_pressed(0, JoyButton::B);
        Controls {
            wish,
            jog,
            jump,
            let_go,
            rope: self.read_rope_input(&input),
        }
    }

    /// If the bear is below the ground (or below a cave floor), puts it
    /// back on it. This can occur before Terrain3D or the caves make the
    /// collision of an area.
    fn stay_above_ground(&mut self) {
        let mut position = self.base().get_global_position();
        if self.over_the_floor(position) {
            self.open_at = Some(position);
            return;
        }
        let (place, ground) = self.open_ground(position);
        if place != position {
            let far = place.distance_to(position);
            self.event(&format!("back_on_ground:{far:.2}m"));
            self.base_mut().set_global_position(place);
            self.base_mut().set_velocity(Vector3::ZERO);
        }
        let Some(ground) = ground else {
            return;
        };
        // A bear that stands on something is not below the ground.
        if position.y >= ground - 0.25 || self.base().is_on_floor() {
            return;
        }
        // On a cell that twists, the collision can be below the bilinear
        // floor.
        let slack = self.floor_slack(position);
        if position.y < ground - slack - 0.25 {
            self.event(&format!("back_on_ground:{:.2}m", ground - position.y));
            let stands = self
                .base()
                .get_tree()
                .get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|t| t.try_cast::<crate::terrain::BfTerrain>().ok())
                .map(|t| t.bind().stand_again_at(position.x, position.y, position.z));
            position.y = stands.map_or(ground, |s| s.max(ground)) + 0.05;
            self.base_mut().set_global_position(position);
            let mut velocity = self.base().get_velocity();
            velocity.y = 0.0;
            self.base_mut().set_velocity(velocity);
        }
    }

    /// Makes the collision shape and the visible bear. The origin of
    /// the bear is between its feet.
    fn build_body(&mut self) {
        // The collision shape: a capsule, 0.40 m tall.
        let mut capsule = CapsuleShape3D::new_gd();
        capsule.set_radius(RADIUS);
        capsule.set_height(HALF_HEIGHT * 2.0);
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&capsule);
        shape.set_position(Vector3::new(0.0, HALF_HEIGHT, 0.0));
        self.base_mut().add_child(&shape);
        self.shape = Some(shape);
        let mut puffs = BfBearPuffs::new_alloc();
        puffs.set_name("Puffs");
        self.base_mut().add_child(&puffs);
        self.puffs = Some(puffs);
        self.splash = Some(self.make_splash());
        self.bubbles = Some(self.make_bubbles());
        self.rings = Some(self.make_rings());

        // The model makes its parts when it enters the tree.
        let mut model = BfBearModel::new_alloc();
        model.set_name("Model");
        self.base_mut().add_child(&model);
        self.body = Some(model.clone().upcast());
        self.model = Some(model);
    }
}

/// Finds a limb by its name, for example "LeftArm".
fn limb_index(name: &GString) -> Option<usize> {
    let name = name.to_string();
    let i = LIMBS.iter().position(|l| l.name() == name);
    if i.is_none() {
        godot_warn!("BfBear: no limb with the name {name}");
    }
    i
}

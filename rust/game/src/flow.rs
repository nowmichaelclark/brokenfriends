//! The rules that carry the bear from one movement into the next, with no
//! Godot types. Unit tests cover this module.
//!
//! The idea (hub wiki, `Broken Friends/Approaches to movement`, way B): the
//! stick stays as quick as it was, and the speed that the bear already has
//! counts for more. A change from one movement to the next takes over the
//! speed. It does not start again from zero.
//!
//! - **Steer** ([`steer`]): a turn on the ground or in the air bends the way
//!   of the bear and keeps its speed. Speed above the speed of a run fades.
//! - **Landing** ([`landing`]): the speed of a fall and the ground tell if
//!   the bear runs on, rolls, slides or tumbles.
//! - **Slide** ([`slide_step`]): a bear on ground that is too steep to walk
//!   sits down and slides. It steers, brakes with its paws, or tucks.
//! - **Roll** ([`Roll`]): a somersault that keeps the speed of a fall.
//! - **Path** ([`Path`]): the way over an edge, with a speed at both ends.
//! - **Presses** ([`Presses`]): a button that comes a little too early still
//!   counts after the change.
//!
//! [`MoveView`] is what the animation reads about all this.

use crate::motion::{angle_difference, approach};
use glam::{Vec2, Vec3};

/// What the bear does now, for the animation, the camera and the tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveState {
    #[default]
    Stand,
    Walk,
    Run,
    /// In the air: a jump, a fall or a throw.
    Air,
    /// On its seat, down a slope.
    Slide,
    /// A somersault on the ground.
    Roll,
    Climb,
    /// Over an edge: from a wall onto a ledge, or out of the water.
    Mantle,
    Swim,
    /// Under water.
    Dive,
    Tumble,
    /// A bear with no limbs rolls like a ball.
    Ball,
}

impl MoveState {
    /// A short name for the recorder and the debug overlay.
    pub fn name(self) -> &'static str {
        match self {
            MoveState::Stand => "stand",
            MoveState::Walk => "walk",
            MoveState::Run => "run",
            MoveState::Air => "air",
            MoveState::Slide => "slide",
            MoveState::Roll => "roll",
            MoveState::Climb => "climb",
            MoveState::Mantle => "mantle",
            MoveState::Swim => "swim",
            MoveState::Dive => "dive",
            MoveState::Tumble => "tumble",
            MoveState::Ball => "ball",
        }
    }
}

/// What the animation can know about the movement in one physics step. All
/// vectors are in the world. The movement code writes it (`bear.rs`), and
/// the animation only reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveView {
    pub state: MoveState,
    /// The state before this one.
    pub before: MoveState,
    /// The time since the change to this state, in seconds.
    pub time: f32,
    /// The velocity of the bear in the last step of the state before. On a
    /// grab or a landing, this is the speed that comes in.
    pub came_with: Vec3,
    pub velocity: Vec3,
    /// The change of the velocity in this step, in m/s each second. It is
    /// not smooth.
    pub acceleration: Vec3,
    /// The direction that the player pushes (x, z), 1 long at most.
    pub wish: Vec2,
    pub jog: bool,
    /// How fast the bear turns around Y, in rad/s (left is more than 0).
    pub turn: f32,
    /// The normal of the ground under the bear, or of the wall that it holds.
    /// `Vec3::Y` in the air.
    pub normal: Vec3,
    /// The distance from the feet to the ground below, up to 3 m. In the air
    /// only; 0 on the ground.
    pub drop: f32,
    /// The time since the last landing, and the speed into the ground of that
    /// landing in m/s.
    pub land_age: f32,
    pub land_speed: f32,
    /// How far a roll or a mantle is, from 0 to 1.
    pub part: f32,
    /// The bear makes itself small: a slide with a tuck.
    pub tuck: bool,
    /// How hard the paws brake a slide, or the feet a run (0 to 1).
    pub brake: f32,
    /// The balance: 1 is steady, 0 falls over.
    pub balance: f32,
    /// The way that the bear tips when it loses its balance (x, z), 1 long
    /// at most.
    pub tip: Vec2,
    /// In the air: the distance down to a surface of water below the bear, in
    /// metres. Infinite if there is none.
    pub water: f32,
    /// The distance from the body to a wall that the bear can climb on its way,
    /// in metres. Infinite if it does not get there in the next 0.3 s.
    pub wall: f32,
    /// The normal of that wall.
    pub wall_normal: Vec3,
    /// How high the way of this mantle goes, in metres (0.1 to 0.2 is a step,
    /// more is the top of a wall).
    pub rise: f32,
    /// The bumps that a slide takes in this step, into the body, in m/s.
    pub bump: f32,
    /// The push of the stick across the way of a slide or a swim: -1 is to the
    /// right of the bear, 1 to its left.
    pub side: f32,
    /// Just out of the water: 1 is still flat, 0 stands. It goes down in 0.3 s.
    pub ashore: f32,
    /// The bear stumbles now: quick small steps after its own weight.
    pub stumble: bool,
    /// A bonk that goes on: 1 at the hit, 0 when the bear is fine again.
    pub bonk: f32,
    /// After a slam, the bear is flat on the wall for 0.1 s before it comes
    /// off (`hit_normal`).
    pub flat: bool,
    /// The time since the last hit, in seconds, and how hard it was: 0 to 1 is
    /// a bonk, 1 to 2 a slam, 2 a wreck.
    pub hit_age: f32,
    pub hit_power: f32,
    /// The normal of what the bear hit: it points away from the wall, up from
    /// the ground, and down from a roof.
    pub hit_normal: Vec3,
    /// The bear gallops up a steep slope on all fours.
    pub scramble: bool,
    /// The bear pushes on, but it can't: a wedge, an overhang or an edge with no
    /// room stops it. True after about 0.4 s, for a sign to the player.
    pub blocked: bool,
    /// The hops up a wall in rhythm so far. 0 is a plain hop.
    pub hop_row: u32,
    /// The bear goes low under a roof: 1 is all the way down.
    pub duck: f32,
    /// The bear hangs from its paws under a roof: 1 is its full weight.
    pub hang: f32,
    /// The place of the nearest lost limb of the bear, in the world.
    pub limb_near: Option<Vec3>,
}

impl Default for MoveView {
    fn default() -> Self {
        Self {
            state: MoveState::Stand,
            before: MoveState::Stand,
            time: 0.0,
            came_with: Vec3::ZERO,
            velocity: Vec3::ZERO,
            acceleration: Vec3::ZERO,
            wish: Vec2::ZERO,
            jog: false,
            turn: 0.0,
            normal: Vec3::Y,
            drop: 0.0,
            land_age: 100.0,
            land_speed: 0.0,
            part: 0.0,
            tuck: false,
            brake: 0.0,
            balance: 1.0,
            tip: Vec2::ZERO,
            water: f32::INFINITY,
            wall: f32::INFINITY,
            wall_normal: Vec3::Y,
            rise: 0.0,
            bump: 0.0,
            side: 0.0,
            ashore: 0.0,
            stumble: false,
            bonk: 0.0,
            flat: false,
            hit_age: 100.0,
            hit_power: 0.0,
            hit_normal: Vec3::Y,
            scramble: false,
            hop_row: 0,
            duck: 0.0,
            hang: 0.0,
            blocked: false,
            limb_near: None,
        }
    }
}

impl MoveView {
    /// Goes to a state. A new state keeps the old velocity in `came_with`
    /// and starts its time again. Call it before `velocity` changes.
    pub fn enter(&mut self, state: MoveState, dt: f32) {
        self.time += dt;
        if state != self.state {
            // A stand, a walk and a run are one movement for `before`.
            self.before = self.state;
            self.state = state;
            self.time = 0.0;
            self.came_with = self.velocity;
        }
    }
}

/// The tuning values of this module. The bear copies them from its exported
/// fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowParams {
    /// Speed above the speed that the stick asks for fades this fast while
    /// the stick points along, in m/s each second.
    pub carry_fade: f32,
    /// A turn bends the way and keeps the speed up to this angle between the
    /// way and the stick, in radians. Above it, the bear brakes and goes back.
    pub bend_angle: f32,
    /// The bend is this much quicker than the acceleration alone.
    pub bend_gain: f32,
    /// In the air with no stick, the bear loses this much speed, in m/s each
    /// second.
    pub air_idle_brake: f32,
    /// A landing at this speed into the ground, with speed along it, makes a
    /// roll.
    pub land_roll_speed: f32,
    /// A landing at this speed costs a part of the speed along the ground.
    pub land_heavy_speed: f32,
    /// The part of the speed along the ground after a heavy landing.
    pub land_heavy_keep: f32,
    /// A tuck saves the bear from a tumble up to this speed into the ground.
    pub tuck_save_speed: f32,
    /// A bear that runs on with the stick rolls out of a landing up to this
    /// speed, also without a tuck.
    pub run_save_speed: f32,
    /// A landing on a slope this steep goes on as a slide, in radians.
    pub land_slide_angle: f32,
    /// The rolling friction of a slide on firm ground (0 to 1).
    pub slide_friction: f32,
    /// The drag of a slide for each (m/s) of speed squared, in 1/m.
    pub slide_drag: f32,
    /// The same two on the loose sand of a dune.
    pub sand_friction: f32,
    pub sand_drag: f32,
    /// How fast a slide turns, in rad/s.
    pub slide_steer: f32,
    /// How fast the stick pushes a slide to the side, across the hill, in
    /// m/s each second, and the speed that it can give.
    pub slide_carve: f32,
    pub slide_carve_speed: f32,
    /// The paws hold a slide on firm ground at this speed, in m/s.
    pub slide_hold_speed: f32,
    /// How strongly the paws slow a slide above that speed, in m/s each
    /// second on firm ground.
    pub slide_brake: f32,
    /// A slide without a brake gets faster by this much each second, up to
    /// the most, in m/s.
    pub slide_gain: f32,
    pub slide_gain_most: f32,
    /// The same when the stick points back.
    pub slide_back_brake: f32,
    /// A tired bear can sit still up to the first angle. On a steeper face its
    /// paws slip, at the second angle at `slide_creep` m/s.
    pub slide_rest_angle: (f32, f32),
    pub slide_creep: f32,
    /// The part of the lost speed that a slide keeps where the ground bends
    /// up (0 to 1).
    pub slide_bend_keep: f32,
    /// A roll is this long on the ground, in metres.
    pub roll_length: f32,
    /// The shortest and the longest time of a roll, in seconds.
    pub roll_time: (f32, f32),
    /// The slowest and the fastest roll, in m/s.
    pub roll_speed: (f32, f32),
    /// How fast a roll turns, in rad/s.
    pub roll_steer: f32,
    /// A run down a slope with less than this fall (the sine) is steady.
    pub steady_fall: f32,
    /// The balance that a bend of the ground costs, for each radian.
    pub rough_cost: f32,
    /// The part of the speed that a slope gives on the way down and takes on
    /// the way up, for a sine of 1.
    pub slope_gain_down: f32,
    pub slope_loss_up: f32,
}

impl Default for FlowParams {
    fn default() -> Self {
        Self {
            carry_fade: 3.0,
            bend_angle: 115f32.to_radians(),
            bend_gain: 1.15,
            air_idle_brake: 4.0,
            land_roll_speed: 5.8,
            land_heavy_speed: 5.0,
            land_heavy_keep: 0.7,
            tuck_save_speed: 12.0,
            run_save_speed: 9.6,
            land_slide_angle: 34f32.to_radians(),
            slide_friction: 0.14,
            slide_drag: 0.05,
            sand_friction: 0.03,
            sand_drag: 0.03,
            slide_steer: 2.6,
            slide_carve: 9.0,
            slide_carve_speed: 4.5,
            slide_hold_speed: 5.0,
            slide_brake: 12.0,
            slide_gain: 1.3,
            slide_gain_most: 3.0,
            slide_back_brake: 24.0,
            slide_rest_angle: (56f32.to_radians(), 76f32.to_radians()),
            slide_creep: 1.5,
            slide_bend_keep: 0.6,
            roll_length: 1.0,
            roll_time: (0.3, 0.46),
            roll_speed: (2.4, 7.0),
            roll_steer: 4.0,
            steady_fall: 0.4,
            rough_cost: 0.35,
            slope_gain_down: 0.35,
            slope_loss_up: 0.15,
        }
    }
}

/// The acceleration of a [`steer`], in m/s each second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    /// To a higher speed, and around a bend.
    pub accel: f32,
    /// To a stop, and against the way of the bear.
    pub brake: f32,
    /// To the speed of the stick, up to `over`.
    pub slow: f32,
    /// Above the speed `over`, the bear only loses this much.
    pub fade: f32,
    pub over: f32,
}

/// Moves the velocity (x, z) toward `target` for one step. A stick that
/// points more or less along bends the way and keeps the speed. A stick that
/// points back brakes.
pub fn steer(v: Vec2, target: Vec2, r: &Rates, dt: f32, p: &FlowParams) -> Vec2 {
    let (speed, want) = (v.length(), target.length());
    let straight = |rate: f32| {
        let (x, z) = approach((v.x, v.y), (target.x, target.y), rate * dt);
        Vec2::new(x, z)
    };
    if want < 0.05 {
        // A stop. Speed above a run takes a little longer.
        let rate = if speed > r.over {
            r.brake * 0.6
        } else {
            r.brake
        };
        return straight(rate);
    }
    if speed < 0.3 {
        return straight(r.accel);
    }
    let (from, to) = (v.x.atan2(v.y), target.x.atan2(target.y));
    let angle = angle_difference(from, to);
    if angle.abs() > p.bend_angle {
        return straight(r.brake.max(r.accel));
    }
    let most = r.accel * p.bend_gain / speed.max(want * 0.5) * dt;
    let dir = from + angle.clamp(-most, most);
    let next = if speed <= want {
        (speed + r.accel * dt).min(want)
    } else if speed > r.over {
        (speed - r.fade * dt).max(want.max(r.over))
    } else {
        (speed - r.slow * dt).max(want)
    };
    Vec2::new(dir.sin(), dir.cos()) * next
}

/// How a landing goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    /// The bear walks or runs on, with this velocity (x, z).
    Feet(Vec2),
    /// It rolls on with this velocity along the ground.
    Roll(Vec3),
    /// It slides on.
    Slide(Vec3),
    /// Too hard: it tumbles.
    Tumble,
}

/// What a landing knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// The velocity just before the landing.
    pub velocity: Vec3,
    /// The normal of the ground.
    pub normal: Vec3,
    /// The stick (x, z).
    pub wish: Vec2,
    /// The player pressed the tuck button just before, or holds it.
    pub tuck: bool,
    /// A hit at this speed makes the bear tumble.
    pub tumble_speed: f32,
    /// The bear may roll, and it may slide.
    pub can_roll: bool,
    pub can_slide: bool,
}

/// Gives the way on after a landing.
pub fn landing(t: &Touch, p: &FlowParams) -> Landing {
    let n = t.normal.normalize_or(Vec3::Y);
    let into = (-t.velocity.dot(n)).max(0.0);
    let along = t.velocity + n * into;
    let level = Vec2::new(t.velocity.x, t.velocity.z);
    let slope = n.y.clamp(-1.0, 1.0).acos();
    let speed = level.length();
    // A tuck saves a very hard landing. A run into it saves a hard one.
    let saves = t.can_roll
        && ((t.tuck && into <= p.tuck_save_speed)
            || (speed > 2.2 && t.wish.dot(level) > 0.8 * speed && into <= p.run_save_speed));
    if into >= t.tumble_speed && !saves {
        return Landing::Tumble;
    }
    let downhill = along.y < -0.2 * along.length();
    if t.can_slide && downhill && along.length() > 2.0 {
        let steep = slope >= p.land_slide_angle && along.length() > 4.0;
        if steep || (t.tuck && slope > 0.3) {
            return Landing::Slide(along);
        }
    }
    let ahead = speed > 1.4 && t.wish.dot(level) > 0.4 * speed;
    if t.can_roll && ((t.tuck && speed > 0.8) || (into >= p.land_roll_speed && ahead)) {
        // A part of the fall goes into the roll.
        let way = if speed > 0.3 { level / speed } else { t.wish };
        let fast = speed.max(along.length().min(speed + 0.15 * into));
        let flat = Vec3::new(way.x, 0.0, way.y) * fast;
        return Landing::Roll(flat - n * flat.dot(n));
    }
    if into >= t.tumble_speed {
        return Landing::Tumble;
    }
    let mut out = level;
    if downhill && slope > 0.09 {
        // The slope turns a part of the fall into speed.
        let faster = Vec2::new(along.x, along.z);
        if faster.length() > speed {
            out = faster;
        }
    }
    if into >= p.land_heavy_speed {
        out *= p.land_heavy_keep.clamp(0.0, 1.0);
    }
    Landing::Feet(out)
}

/// What a step of a slide knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlideInput {
    pub velocity: Vec3,
    /// The normal of the ground.
    pub normal: Vec3,
    /// The grip of the ground (0 to 1).
    pub grip: f32,
    pub gravity: f32,
    pub wish: Vec2,
    pub tuck: bool,
    /// The time that the bear slides without a brake, in seconds.
    pub loose: f32,
    /// How well the bear can brake and steer (0 to 1). Fewer paws hold less.
    pub paws: f32,
    /// The bear cannot hold on here: no strength, or too few paws.
    pub tired: bool,
    /// How much of the ground is the loose sand of a dune (0 to 1).
    pub sand: f32,
    pub dt: f32,
}

/// How fast a tired bear slips down a face that it cannot rest on, in m/s.
pub fn creep(normal: Vec3, p: &FlowParams) -> f32 {
    let (rest, most) = p.slide_rest_angle;
    let slope = normal.y.clamp(-1.0, 1.0).acos();
    ((slope - rest) / (most - rest).max(0.01)).clamp(0.0, 1.0) * p.slide_creep
}

/// The part of the usual rest that a bear gets on a face where it only holds
/// on with its paws. A bear that slips rests less.
pub fn face_rest(speed: f32, p: &FlowParams) -> f32 {
    let calm = 1.0 - speed / (p.slide_creep + 0.4).max(0.1);
    if calm <= 0.0 {
        0.0
    } else {
        0.2 + 0.4 * calm
    }
}

/// The velocity along the line where a rock meets the floor, for a bear that
/// runs into the rock with `v`. `None` if it goes away from the rock, or if the
/// two have no clear line.
pub fn along_rock(v: Vec3, floor: Vec3, rock: Vec3) -> Option<Vec3> {
    if v.dot(rock) >= 0.0 {
        return None;
    }
    let line = floor.cross(rock);
    (line.length() > 0.15).then(|| {
        let line = line.normalize();
        line * v.dot(line)
    })
}

/// The speed up after a jump with the speed `up` off a face that the bear
/// slides down with the speed `y` (down is negative). A jump out of a slide
/// goes up, but it does not wipe out a long fall.
pub fn leap_from_fall(y: f32, up: f32) -> f32 {
    y.max(-1.0) + up - 1.2 * (-y - 4.0).max(0.0)
}

/// One step of a slide on the seat. Gives the velocity along the ground and
/// how hard the paws brake (0 to 1).
pub fn slide_step(i: &SlideInput, p: &FlowParams) -> (Vec3, f32) {
    let n = i.normal.normalize_or(Vec3::Y);
    let mut v = i.velocity - n * i.velocity.dot(n);
    // Gravity along the ground.
    let down = Vec3::NEG_Y * i.gravity;
    v += (down - n * down.dot(n)) * i.dt;
    let speed = v.length();
    if speed < 1e-3 {
        return (Vec3::ZERO, 0.0);
    }
    let grip = i.grip.clamp(0.0, 1.0);
    // Loose sand takes more, slick rock takes less.
    let rough = if grip < 0.2 { 2.0 } else { 0.5 + 0.6 * grip };
    let on = |rock: f32, sand: f32| rock + (sand - rock) * i.sand.clamp(0.0, 1.0);
    let friction = on(p.slide_friction * rough, p.sand_friction);
    let mut slow =
        friction * i.gravity * n.y.max(0.0) + on(p.slide_drag, p.sand_drag) * speed * speed;
    // The paws.
    let level = Vec2::new(v.x, v.z);
    // The stick away from the way of the slide brakes, and so does the stick
    // up the hill: the bear can stop from each way.
    let fall = Vec2::new(n.x, n.z);
    let mut back = 0.0f32;
    if level.length() > 0.1 {
        back = -i.wish.dot(level.normalize());
    }
    // On a dune, the speed takes the bear up the next slope.
    if fall.length() > 0.2 && i.sand < 0.5 {
        back = back.max(-i.wish.dot(fall.normalize()));
    }
    let back = back.clamp(0.0, 1.0);
    let mut force = back * p.slide_back_brake;
    if !i.tuck {
        // The paws give way little by little, and more if the player leans
        // down the hill. A brake gets the hold back.
        let lean = if fall.length() > 0.2 {
            i.wish.dot(fall.normalize()).max(0.0)
        } else {
            0.0
        };
        let more = (i.loose * p.slide_gain).min(p.slide_gain_most);
        let hold =
            p.slide_hold_speed + 6.0 * (0.7 - grip).max(0.0) + more * (0.5 + 0.5 * lean) + lean;
        // The paws find no hold in loose sand.
        let paws = ((speed - hold) / 1.5).clamp(0.0, 1.0) * p.slide_brake;
        force = force.max(paws * (1.0 - i.sand));
    }
    force *= i.paws.clamp(0.0, 1.0) * (0.45 + 0.55 * grip);
    slow += force;
    let brake = (force / p.slide_brake.max(0.1)).clamp(0.0, 1.0);
    let slips = if i.tired { creep(n, p) } else { 0.0 };
    v *= (speed - slow * i.dt).max(slips.min(speed)) / speed;
    // The stick turns the way along the ground.
    if i.wish.length() > 0.1 && back < 0.7 && level.length() > 0.2 {
        let angle = angle_difference(v.x.atan2(v.z), i.wish.x.atan2(i.wish.y));
        let most = p.slide_steer * (0.4 + 0.6 * i.paws) * i.wish.length().min(1.0) * i.dt;
        let turned = glam::Quat::from_rotation_y(angle.clamp(-most, most)) * v;
        let flat = turned - n * turned.dot(n);
        if flat.length() > 1e-3 {
            v = flat.normalize() * v.length();
        }
        // A push to the side carves across the hill at once.
        if fall.length() > 0.2 {
            let f = fall.normalize();
            let side = Vec3::new(-f.y, 0.0, f.x);
            let push = i.wish.x * side.x + i.wish.y * side.z;
            let has = v.dot(side) * push.signum();
            if has < p.slide_carve_speed {
                let had = v.length();
                v += side * (push * p.slide_carve * (0.3 + 0.7 * i.paws) * i.dt);
                // On a gentle dune, the stick turns the way and gives no speed.
                if i.sand > 0.5 {
                    v = v.clamp_length_max(had);
                }
            }
        }
    }
    (v, brake)
}

/// One step over the lip of a steep face, before the seat touches it: the
/// speed turns from the edge down along the face (`to` is its normal). `gap`
/// is the distance between the body and the face, in metres.
pub fn over_the_lip(v: Vec3, to: Vec3, gap: f32, gravity: f32, dt: f32) -> Vec3 {
    let ahead = Vec3::new(to.x, 0.0, to.z);
    let down = (ahead - to * ahead.dot(to)).normalize_or(Vec3::NEG_Y);
    // The part across the face stays.
    let across = to.cross(Vec3::Y).normalize_or_zero();
    let side = across * v.dot(across);
    let flat = v - side;
    // All the speed goes down the face, not only the part along it.
    let speed = flat.length().max(1.0) + gravity * dt;
    let pull = to * (gap * 9.0).clamp(0.0, 3.0);
    let k = 1.0 - (-18.0 * dt).exp();
    v.lerp(down * speed + side - pull, k)
}

/// The velocity of a slide on the next piece of ground (`to` is its normal).
/// Where the ground bends up, a straight body loses the speed into it. A
/// round one keeps a part.
pub fn slide_bend(v: Vec3, from: Vec3, to: Vec3, p: &FlowParams) -> Vec3 {
    let along = v - to * v.dot(to);
    let (before, after) = (v.length(), along.length());
    if v.dot(to) >= 0.0 || after < 0.1 || from.dot(to) < 0.6 {
        return along;
    }
    let keep = p.slide_bend_keep.clamp(0.0, 1.0);
    along * (1.0 + (before / after - 1.0).clamp(0.0, 0.7) * keep)
}

/// The way along the crack between two faces, for a stick that points `wish`.
/// `None`: the faces are nearly the same, or the stick points across.
pub fn crack_way(floor: Vec3, wall: Vec3, wish: Vec2) -> Option<Vec3> {
    let crack = floor.cross(wall);
    if crack.length() < 0.3 {
        return None;
    }
    let crack = crack.normalize();
    let along = crack.x * wish.x + crack.z * wish.y;
    (along.abs() > 0.1).then(|| crack * along.signum())
}

/// Tells if a sliding bear stands up: on ground that it can walk, when it is
/// slow, or when the stick pushes along and the ground is nearly flat.
/// `run` is the speed of a run.
pub fn slide_ends(speed: f32, slope: f32, walk_angle: f32, tuck: bool, run: f32) -> bool {
    if slope > walk_angle {
        return false;
    }
    if speed < 0.5 {
        return true;
    }
    if tuck {
        return false;
    }
    // On a steep part, only a slow bear gets up.
    let steep = (slope / walk_angle.max(0.1)).clamp(0.0, 1.0);
    speed < run * (1.7 - 1.3 * steep)
}

/// A bear that pushes into a corner for this long stands still, and tries
/// again after each `CORNER_TRY_S`, in seconds.
const CORNER_S: f32 = 0.1;
const CORNER_TRY_S: f32 = 0.5;
/// After this time, the bear shows that there is no way on, in seconds.
const CORNER_SHUT_S: f32 = 0.45;

/// This far from the corner, in metres, the bear is out of it.
const CORNER_M: f32 = 0.25;

/// A bear on the ground that pushes into a corner with no way on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    /// How long it pushes, in seconds, and the stick and the place at the
    /// start.
    time: f32,
    way: Vec2,
    place: Vec3,
}

impl Corner {
    /// After a step on the ground at `place`: `stuck` tells that the bear
    /// stayed there.
    pub fn push(&mut self, wish: Vec2, place: Vec3, stuck: bool, dt: f32) {
        if !stuck || wish == Vec2::ZERO {
            self.time = 0.0;
            return;
        }
        if self.time == 0.0 {
            self.way = wish;
            self.place = place;
        }
        self.time += dt;
    }

    /// The bear pushes here for a while.
    pub fn pushes(&self, place: Vec3) -> bool {
        self.time > CORNER_S && place.distance(self.place) < CORNER_M
    }

    /// The bear pushes here for so long that nothing will help.
    pub fn is_shut(&self) -> bool {
        self.time > CORNER_SHUT_S
    }

    /// The bear stands still and does not shake. It tries again when the
    /// stick turns, and now and then. After a climb or a jump out of the
    /// corner, it goes on at once.
    pub fn stands(&mut self, wish: Vec2, place: Vec3) -> bool {
        let turned = wish.dot(self.way) < 0.9 * wish.length() * self.way.length();
        if turned || place.distance(self.place) > CORNER_M {
            self.time = 0.0;
        }
        self.time > CORNER_S && self.time % CORNER_TRY_S > 0.034
    }
}

/// From this slope on, a run down loose sand turns into a slide, in degrees.
const SAND_DEGREES: f32 = 11.0;

/// Tells if a bear that runs with `velocity` down a slope of loose sand sits
/// down and slides. `jog` is the speed of a jog.
pub fn sand_takes(velocity: Vec3, normal: Vec3, jog: f32) -> bool {
    let level = Vec3::new(velocity.x, 0.0, velocity.z);
    let fall = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
    normal.y < SAND_DEGREES.to_radians().cos()
        && level.length() > 0.8 * jog
        && level.normalize().dot(fall) > 0.6
}

/// Tells if a slide on loose sand is over. A bear that `runs` goes on with its
/// legs when they are as fast, and another one slides until it nearly stands.
pub fn sand_slide_ends(velocity: Vec3, runs: bool, jog: f32) -> bool {
    let least = if runs { 1.03 } else { 0.35 };
    velocity.length() < least * jog
}

/// A somersault. The bear keeps its speed and can turn a little.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Roll {
    /// The way of the roll as an angle around Y, and its speed in m/s.
    pub yaw: f32,
    pub speed: f32,
    pub time: f32,
    pub length: f32,
}

impl Roll {
    /// Starts a roll. `velocity` is the speed that the bear has (x, z), and
    /// `facing` is the way it looks at when it has none.
    pub fn start(velocity: Vec2, facing: f32, p: &FlowParams) -> Roll {
        let speed = velocity.length();
        let yaw = if speed > 0.3 {
            velocity.x.atan2(velocity.y)
        } else {
            facing
        };
        let speed = speed.clamp(p.roll_speed.0, p.roll_speed.1.max(p.roll_speed.0));
        let length = (p.roll_length / speed.max(0.1)).clamp(p.roll_time.0, p.roll_time.1);
        Roll {
            yaw,
            speed,
            time: 0.0,
            length: length.max(0.05),
        }
    }

    /// One step. Gives the velocity (x, z).
    pub fn step(&mut self, wish: Vec2, dt: f32, p: &FlowParams) -> Vec2 {
        self.time += dt;
        if wish.length() > 0.1 {
            let most = p.roll_steer * dt;
            let angle = angle_difference(self.yaw, wish.x.atan2(wish.y));
            // A stick that points back does not turn the roll around.
            if angle.abs() < 2.4 {
                self.yaw += angle.clamp(-most, most);
            }
        }
        Vec2::new(self.yaw.sin(), self.yaw.cos()) * self.speed
    }

    /// How far the roll is (0 to 1).
    pub fn part(&self) -> f32 {
        (self.time / self.length.max(0.01)).clamp(0.0, 1.0)
    }

    pub fn is_done(&self) -> bool {
        self.time >= self.length
    }
}

/// What the balance knows about one step on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// The velocity and its change (x, z), in m/s and m/s each second.
    pub velocity: Vec2,
    pub acceleration: Vec2,
    pub normal: Vec3,
    /// The speed of a walk and of a run with the limbs of the bear.
    pub walk: f32,
    pub run: f32,
    /// The bear stands less well with fewer legs or paws (1 is all).
    pub limbs: f32,
    pub dt: f32,
}

/// The balance of a bear on its feet. Only a run can lose it: down a steep
/// hill, in a sharp turn on a slope, over rough ground or after a hard
/// landing. A walk always gets it back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    /// 1 is steady. At 0, the bear stumbles.
    pub level: f32,
    /// The way that the bear tips (x, z), 1 long at most.
    pub tip: Vec2,
    /// The time that is left of a stumble, in seconds.
    pub stumble: f32,
    last_normal: Vec3,
}

impl Default for Balance {
    fn default() -> Self {
        Self {
            level: 1.0,
            tip: Vec2::ZERO,
            stumble: 0.0,
            last_normal: Vec3::Y,
        }
    }
}

/// The change of [`Balance`] in one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Steady,
    /// A stumble starts.
    Stumbles,
    /// The stumble is over, and the bear stands.
    Saved,
    /// The stumble is over, and the hill still pulls: the bear falls.
    Falls,
}

/// How long a stumble lasts, in seconds.
const STUMBLE_S: f32 = 0.45;

impl Balance {
    /// A landing at this speed into the ground, in m/s.
    pub fn land(&mut self, speed: f32) {
        self.level = (self.level - (speed - 4.0).max(0.0) * 0.12).clamp(0.05, 1.0);
        self.last_normal = Vec3::Y;
    }

    pub fn step(&mut self, f: &Footing, p: &FlowParams) -> Step {
        let speed = f.velocity.length();
        let part = speed / f.run.max(0.1);
        let runs = speed > f.walk * 1.4;
        let way = f.velocity.normalize_or_zero();
        // How far the ground falls along the way and to the side (sines).
        let fall = f.normal.x * way.x + f.normal.z * way.y;
        let side = (f.normal.x * way.y - f.normal.z * way.x).abs();
        let across = f.acceleration.perp_dot(way).abs() / 18.0;
        let bump = f
            .normal
            .angle_between(self.last_normal.normalize_or(Vec3::Y));
        self.last_normal = f.normal;
        let mut stress = 0.0;
        if runs {
            stress += (fall - p.steady_fall).max(0.0) * 3.0 * part;
            stress += (side - 0.45).max(0.0) * 1.5 * part;
            stress += across.min(1.2) * (0.15 + fall.max(0.0) + 0.5 * side);
            self.level -= bump.min(0.6) * part * p.rough_cost;
        }
        let limbs = f.limbs.clamp(0.3, 1.0);
        let gain = if runs { 1.0 } else { 2.5 };
        self.level += (gain * limbs - stress * 1.9) * f.dt;
        self.level = self.level.clamp(0.0, 1.0);
        // The body tips down the hill, and out of a turn.
        let out = (f.acceleration * -0.04).clamp_length_max(0.6);
        let tip = (way * fall.max(0.0) + out).clamp_length_max(1.0) * (1.0 - self.level);
        self.tip = self.tip.lerp(tip, 1.0 - (-10.0 * f.dt).exp());

        if self.stumble > 0.0 {
            self.stumble -= f.dt;
            if self.stumble > 0.0 {
                return Step::Steady;
            }
            self.stumble = 0.0;
            // A player who lets the bear slow down saves it.
            if fall > 0.45 && part > 0.9 {
                self.level = 0.5;
                return Step::Falls;
            }
            return Step::Saved;
        }
        if self.level <= 0.0 && runs {
            self.stumble = STUMBLE_S;
            self.level = 0.45;
            return Step::Stumbles;
        }
        Step::Steady
    }

    /// The part of the control that the feet have now (0 to 1).
    pub fn control(&self) -> f32 {
        if self.stumble > 0.0 {
            0.35
        } else {
            (0.55 + self.level * 1.2).min(1.0)
        }
    }
}

/// The speed of a walk or a run on a slope, as a part of the speed on the
/// flat. `fall` is the sine of the slope along the way (down is more than 0).
pub fn slope_speed(fall: f32, p: &FlowParams) -> f32 {
    if fall > 0.0 {
        1.0 + p.slope_gain_down * fall
    } else {
        1.0 + p.slope_loss_up * fall
    }
}

/// A smooth way from one place to another with a velocity at both ends (a
/// cubic Hermite curve). The bear goes over an edge on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Path {
    pub from: Vec3,
    pub to: Vec3,
    /// The velocity at the start and at the end, in m/s.
    pub start: Vec3,
    pub end: Vec3,
    pub seconds: f32,
    /// A way around the corner of an edge. Over 0: first up, and then over it.
    /// Below 0: first out, and then down. 0: straight, through the corner.
    pub lead: f32,
}

impl Path {
    /// A way with this time. Velocities that are too high for the distance
    /// would make a loop, so they get a limit.
    pub fn new(from: Vec3, to: Vec3, start: Vec3, end: Vec3, seconds: f32) -> Path {
        let seconds = seconds.max(0.02);
        let most = 2.2 * from.distance(to) / seconds;
        Path {
            from,
            to,
            start: start.clamp_length_max(most),
            end: end.clamp_length_max(most),
            seconds,
            lead: 0.0,
        }
    }

    /// The same way around the corner.
    pub fn around(self, lead: f32) -> Path {
        Path { lead, ..self }
    }

    /// The place at the time `t` in seconds.
    pub fn at(&self, t: f32) -> Vec3 {
        let s = (t / self.seconds).clamp(0.0, 1.0);
        if self.lead == 0.0 {
            return self.along(s, 1.0, 1.0);
        }
        // One part of the way is early, and the other is late. The early one
        // keeps its speed at the start, and the late one that at the end.
        let k = 1.0 + self.lead.abs();
        let early = self.along(1.0 - (1.0 - s).powf(k), 1.0 / k, 1.0);
        let late = self.along(s.powf(k), 1.0, 1.0 / k);
        let (height, level) = if self.lead > 0.0 {
            (early, late)
        } else {
            (late, early)
        };
        Vec3::new(level.x, height.y, level.z)
    }

    /// The place at the part `s` of the way. The speeds at its ends count with
    /// these factors.
    fn along(&self, s: f32, start: f32, end: f32) -> Vec3 {
        let (s2, s3) = (s * s, s * s * s);
        self.from * (2.0 * s3 - 3.0 * s2 + 1.0)
            + self.start * (start * self.seconds * (s3 - 2.0 * s2 + s))
            + self.to * (3.0 * s2 - 2.0 * s3)
            + self.end * (end * self.seconds * (s3 - s2))
    }
}

/// How long ago the player pressed each button. A press that comes a little
/// before the bear can use it still counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Presses {
    jump: f32,
    tuck: f32,
}

impl Default for Presses {
    fn default() -> Self {
        Self {
            jump: f32::INFINITY,
            tuck: f32::INFINITY,
        }
    }
}

impl Presses {
    pub fn update(&mut self, dt: f32, jump: bool, tuck: bool) {
        self.jump = if jump { 0.0 } else { self.jump + dt };
        self.tuck = if tuck { 0.0 } else { self.tuck + dt };
    }

    /// Tells if jump was pressed in the last `window` seconds, and forgets
    /// the press if it was.
    pub fn take_jump(&mut self, window: f32) -> bool {
        let yes = self.jump <= window;
        if yes {
            self.jump = f32::INFINITY;
        }
        yes
    }

    /// The same for the tuck button (the let-go button).
    pub fn take_tuck(&mut self, window: f32) -> bool {
        let yes = self.tuck <= window;
        if yes {
            self.tuck = f32::INFINITY;
        }
        yes
    }

    /// Tells if the tuck button was pressed in the last `window` seconds.
    pub fn tucked(&self, window: f32) -> bool {
        self.tuck <= window
    }

    /// Tells if jump was pressed in the last `window` seconds.
    pub fn jumped(&self, window: f32) -> bool {
        self.jump <= window
    }

    /// The jump press is used: another change must not use it again.
    pub fn forget_jump(&mut self) {
        self.jump = f32::INFINITY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const RUN: f32 = 3.2;

    fn ground() -> Rates {
        Rates {
            accel: 18.0,
            brake: 24.0,
            slow: 18.0,
            fade: 3.0,
            over: RUN,
        }
    }

    /// Steers until the velocity is at the target. Gives the time and the
    /// lowest speed on the way.
    fn turn(from: Vec2, to: Vec2) -> (f32, f32) {
        let p = FlowParams::default();
        let (mut v, mut t, mut least) = (from, 0.0, from.length());
        while v.distance(to) > 0.05 && t < 3.0 {
            v = steer(v, to, &ground(), DT, &p);
            least = least.min(v.length());
            t += DT;
        }
        (t, least)
    }

    #[test]
    fn a_way_around_a_corner_goes_up_first_or_out_first() {
        let (from, to) = (Vec3::ZERO, Vec3::new(0.4, 0.5, 0.0));
        let start = Vec3::new(0.3, 0.2, 0.0);
        let end = Vec3::new(1.0, 0.0, 0.0);
        let way = Path::new(from, to, start, end, 0.5);
        let up = way.around(1.6);
        assert!(up.at(0.25).y > way.at(0.25).y + 0.05);
        assert!(up.at(0.25).x < way.at(0.25).x - 0.05);
        let out = Path::new(to, from, Vec3::ZERO, Vec3::ZERO, 0.5).around(-1.6);
        assert!(
            out.at(0.25).y > 0.3 && out.at(0.25).x < 0.1,
            "{:?}",
            out.at(0.25)
        );
        // The ends stay, and the speed up at the start and ahead at the end.
        for path in [way, up] {
            assert!(path.at(0.0).distance(from) < 1e-5);
            assert!(path.at(0.5).distance(to) < 1e-5);
            assert!((path.at(0.001).y / 0.001 - start.y).abs() < 0.06);
            assert!(((to - path.at(0.499)).x / 0.001 - end.x).abs() < 0.06);
        }
    }

    #[test]
    fn a_turn_in_a_run_keeps_the_speed_and_is_as_quick_as_before() {
        let (t, least) = turn(Vec2::new(0.0, RUN), Vec2::new(RUN, 0.0));
        assert!(least > RUN * 0.98, "lowest speed {least}");
        // The old rule needed 0.25 s for a quarter turn.
        assert!(t <= 0.27, "{t} s");
        // The other way: the bear brakes first.
        let (t, least) = turn(Vec2::new(0.0, RUN), Vec2::new(0.0, -RUN));
        assert!(least < 0.6 && t <= 0.36, "{least} m/s, {t} s");
    }

    #[test]
    fn a_start_and_a_stop_are_as_quick_as_before() {
        let (t, _) = turn(Vec2::ZERO, Vec2::new(0.0, RUN));
        assert!(t <= 0.2, "{t} s");
        let (t, _) = turn(Vec2::new(0.0, RUN), Vec2::ZERO);
        assert!(t <= 0.15, "{t} s");
    }

    #[test]
    fn speed_above_a_run_lasts_a_while() {
        let p = FlowParams::default();
        let mut v = Vec2::new(0.0, 6.0);
        for _ in 0..30 {
            v = steer(v, Vec2::new(0.0, RUN), &ground(), DT, &p);
        }
        assert!((v.y - 4.5).abs() < 0.05, "{v}");
        for _ in 0..60 {
            v = steer(v, Vec2::new(0.0, RUN), &ground(), DT, &p);
        }
        assert!((v.y - RUN).abs() < 0.01, "{v}");
    }

    fn touch(velocity: Vec3, slope: f32) -> Touch {
        let a = slope.to_radians();
        Touch {
            velocity,
            // The ground goes down toward +Z.
            normal: Vec3::new(0.0, a.cos(), a.sin()),
            wish: Vec2::new(0.0, 1.0),
            tuck: false,
            tumble_speed: 8.0,
            can_roll: true,
            can_slide: true,
        }
    }

    #[test]
    fn a_landing_runs_on_rolls_or_tumbles() {
        let p = FlowParams::default();
        // A normal jump: nothing is lost.
        let soft = landing(&touch(Vec3::new(0.0, -4.0, RUN), 0.0), &p);
        assert_eq!(soft, Landing::Feet(Vec2::new(0.0, RUN)));
        // From 1.3 m, in a run: a roll with at least the speed of the run.
        match landing(&touch(Vec3::new(0.0, -7.0, RUN), 0.0), &p) {
            Landing::Roll(v) => assert!(v.z >= RUN, "{v}"),
            other => panic!("{other:?}"),
        }
        // Straight down with no stick: it stays on its feet.
        let mut drop = touch(Vec3::new(0.0, -7.0, 0.0), 0.0);
        drop.wish = Vec2::ZERO;
        assert!(matches!(landing(&drop, &p), Landing::Feet(_)));
        // Too hard: a tumble, but a tuck saves it.
        let mut hard = touch(Vec3::new(0.0, -10.0, RUN), 0.0);
        assert_eq!(landing(&hard, &p), Landing::Tumble);
        hard.tuck = true;
        assert!(matches!(landing(&hard, &p), Landing::Roll(_)));
        // Not for ever.
        hard.velocity.y = -14.0;
        assert_eq!(landing(&hard, &p), Landing::Tumble);
    }

    #[test]
    fn a_landing_on_a_slope_turns_the_fall_into_speed() {
        let p = FlowParams::default();
        match landing(&touch(Vec3::new(0.0, -5.0, RUN), 25.0), &p) {
            Landing::Feet(v) => assert!(v.y > RUN + 0.5, "{v}"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            landing(&touch(Vec3::new(0.0, -6.0, RUN), 45.0), &p),
            Landing::Slide(_)
        ));
        // Up a slope, the bear keeps its run.
        let up = landing(&touch(Vec3::new(0.0, -4.0, RUN), -20.0), &p);
        match up {
            Landing::Feet(v) => assert!(v.y > RUN * 0.65, "{v}"),
            other => panic!("{other:?}"),
        }
    }

    /// Slides down a plane for `seconds`. Gives the last velocity.
    fn slide(degrees: f32, grip: f32, tuck: bool, paws: f32, wish: Vec2, seconds: f32) -> Vec3 {
        let p = FlowParams::default();
        let a = degrees.to_radians();
        let normal = Vec3::new(0.0, a.cos(), a.sin());
        let mut v = Vec3::new(0.0, -a.sin(), a.cos()) * 1.0;
        for _ in 0..(seconds / DT) as usize {
            let (next, _) = slide_step(
                &SlideInput {
                    velocity: v,
                    normal,
                    grip,
                    gravity: 14.0,
                    wish,
                    tuck,
                    loose: 0.0,
                    paws,
                    tired: false,
                    sand: 0.0,
                    dt: DT,
                },
                &p,
            );
            v = next;
        }
        v
    }

    #[test]
    fn the_paws_hold_a_slide_below_the_speed_of_a_tumble() {
        let sit = slide(65.0, 1.0, false, 1.0, Vec2::ZERO, 4.0).length();
        assert!((4.5..7.0).contains(&sit), "{sit}");
        let tuck = slide(65.0, 1.0, true, 1.0, Vec2::ZERO, 4.0).length();
        assert!(tuck > sit + 2.0, "{tuck}");
        // With no paws, nothing holds the bear.
        let none = slide(65.0, 1.0, false, 0.0, Vec2::ZERO, 4.0).length();
        assert!(none > sit + 1.0, "{none}");
        // The stick back slows it more.
        let back = slide(55.0, 1.0, false, 1.0, Vec2::new(0.0, -1.0), 2.0).length();
        assert!(back < 2.0, "{back}");
    }

    #[test]
    fn a_tired_bear_rests_on_a_steep_slope_and_slips_down_a_steeper_one() {
        let p = FlowParams::default();
        let last = |degrees: f32, tired: bool| {
            let a = degrees.to_radians();
            let normal = Vec3::new(0.0, a.cos(), a.sin());
            let mut v = Vec3::new(0.0, -a.sin(), a.cos()) * 2.0;
            for _ in 0..120 {
                let i = SlideInput {
                    velocity: v,
                    normal,
                    grip: 1.0,
                    gravity: 19.6,
                    wish: Vec2::NEG_Y,
                    tuck: false,
                    loose: 0.0,
                    paws: 1.0,
                    tired,
                    sand: 0.0,
                    dt: DT,
                };
                v = slide_step(&i, &p).0;
            }
            v.length()
        };
        assert!(last(75.0, false) < 0.1);
        assert!(last(54.0, true) < 0.1);
        let (some, more) = (last(66.0, true), last(75.0, true));
        assert!(some > 0.4 && more > some && more < 1.8, "{some} {more}");
        assert!(face_rest(0.0, &p) > face_rest(1.0, &p));
        assert_eq!(face_rest(3.0, &p), 0.0);
    }

    #[test]
    fn a_run_along_a_rock_keeps_the_part_along_it() {
        // Up a slope of 38 degrees to -Z, with a wall on the right.
        let a = 38f32.to_radians();
        let floor = Vec3::new(0.0, a.cos(), a.sin());
        let wall = Vec3::NEG_X;
        let v = Vec3::new(1.0, 0.0, -2.0);
        let along = along_rock(v, floor, wall).unwrap();
        assert!(along.x.abs() < 1e-4 && along.z < -1.0, "{along}");
        assert_eq!(along_rock(Vec3::NEG_X, floor, wall), None);
        // Straight into it, nothing is left.
        let none = along_rock(Vec3::X, floor, wall).unwrap();
        assert!(none.length() < 1e-4, "{none}");
    }

    #[test]
    fn a_jump_off_a_face_goes_up_and_keeps_a_long_fall() {
        assert!(leap_from_fall(-3.0, 4.0) > 2.9);
        assert!(leap_from_fall(-20.0, 4.0) < -15.0);
        // A faster fall never ends in a slower one.
        assert!((0..60).all(|i| {
            let y = -0.5 * i as f32;
            leap_from_fall(y - 0.5, 4.0) <= leap_from_fall(y, 4.0)
        }));
    }

    #[test]
    fn a_run_over_a_lip_turns_down_the_face() {
        let a = 65f32.to_radians();
        let face = Vec3::new(0.0, a.cos(), a.sin());
        let (mut v, mut at) = (Vec3::new(0.0, 0.0, RUN), Vec3::ZERO);
        // The distance from the face, along its normal.
        let (mut far, mut last) = (0.0f32, 0.0f32);
        for _ in 0..20 {
            v = over_the_lip(v, face, at.dot(face), 14.0, DT);
            at += v * DT;
            last = at.dot(face);
            far = far.max(last);
        }
        assert!(far < 0.25 && last < 0.03, "{far} {at}");
        assert!(v.length() > RUN, "{v}");
    }

    #[test]
    fn a_bear_that_climbs_out_of_a_corner_walks_on_at_the_top() {
        let foot = Vec3::new(3.0, 1.0, -2.0);
        let mut corner = Corner::default();
        let push = |c: &mut Corner, place: Vec3, n: u32| {
            (0..n).for_each(|_| c.push(Vec2::Y, place, true, DT));
            c.stands(Vec2::Y, place)
        };
        // The push at the wall before the paws take it.
        assert!(push(&mut corner, foot, 12));
        // A new way of the stick is free at once.
        assert!(!corner.clone().stands(Vec2::NEG_Y, foot));
        // A short climb that comes back does not start the shaking again.
        assert!(corner.stands(Vec2::Y, foot + Vec3::Y * 0.1));
        // On top of the wall, the bear walks on.
        let top = foot + Vec3::new(0.0, 1.8, 0.3);
        assert!(!corner.stands(Vec2::Y, top));
        // The next corner counts from its start.
        assert!(!push(&mut corner, top, 4));
        assert!(push(&mut corner, top, 8));
        corner.push(Vec2::Y, top, false, DT);
        assert!(!corner.stands(Vec2::Y, top));
        // A long push shows that there is no way on, and a short one does not.
        push(&mut corner, top, 12);
        assert!(!corner.is_shut());
        push(&mut corner, top, 30);
        assert!(corner.is_shut());
    }

    #[test]
    fn a_dune_slide_gets_fast_and_goes_up_the_next_one() {
        let p = FlowParams::default();
        let on = |degrees: f32, v: f32, seconds: f32, wish: f32| {
            let a = degrees.to_radians();
            let normal = Vec3::new(0.0, a.cos(), a.sin());
            let mut v = Vec3::new(0.0, -a.sin(), a.cos()) * v;
            let mut way = 0.0;
            for _ in 0..(seconds / DT) as usize {
                let i = SlideInput {
                    velocity: v,
                    normal,
                    grip: 0.8,
                    gravity: 14.0,
                    wish: Vec2::new(0.0, wish),
                    tuck: false,
                    loose: 0.0,
                    paws: 1.0,
                    tired: false,
                    sand: 1.0,
                    dt: DT,
                };
                v = slide_step(&i, &p).0;
                way += v.length() * DT;
            }
            (v.length(), way)
        };
        let (fast, _) = on(16.0, 3.0, 3.0, 1.0);
        assert!(fast > 7.0 && fast < 11.0, "{fast}");
        let (up, way) = on(-15.0, fast, 0.8, 1.0);
        assert!(up > 2.0 && way > 3.5, "{up} {way}");
        assert!(on(16.0, 8.0, 1.0, -1.0).0 < 1.0);
        let n = Vec3::new(0.0, 0.96, 0.28);
        assert!(sand_takes(Vec3::Z * 3.2, n, RUN));
        assert!(!sand_takes(Vec3::Z * 1.4, n, RUN));
        assert!(!sand_takes(Vec3::NEG_Z * 3.2, n, RUN));
    }

    #[test]
    fn a_slide_steers_and_stays_on_the_ground() {
        let v = slide(40.0, 1.0, false, 1.0, Vec2::new(1.0, 0.3), 0.5);
        assert!(v.x > 0.8, "{v}");
        let a = 40f32.to_radians();
        assert!(v.dot(Vec3::new(0.0, a.cos(), a.sin())).abs() < 1e-3);
    }

    #[test]
    fn a_wedged_bear_crawls_along_the_crack() {
        // A face that goes down to the north, and a wall that leans over it.
        let face = Vec3::new(0.0, 0.7, -0.7).normalize();
        let wall = Vec3::new(0.0, -0.3, 0.95).normalize();
        let way = crack_way(face, wall, Vec2::new(0.9, 0.4)).expect("a way");
        assert!((way - Vec3::X).length() < 0.01, "{way}");
        let back = crack_way(face, wall, Vec2::new(-0.9, 0.4)).expect("a way");
        assert!((back - Vec3::NEG_X).length() < 0.01, "{back}");
        assert_eq!(crack_way(face, wall, Vec2::Y), None);
        assert_eq!(crack_way(face, face, Vec2::X), None);
    }

    #[test]
    fn a_slide_on_flat_ground_stops_and_the_bear_stands_up() {
        let v = slide(0.0, 1.0, true, 1.0, Vec2::ZERO, 2.0).length();
        assert!(v < 0.1, "{v}");
        let walk = 50f32.to_radians();
        assert!(slide_ends(0.4, 0.1, walk, true, RUN));
        assert!(!slide_ends(4.0, 0.1, walk, true, RUN));
        assert!(slide_ends(4.0, 0.1, walk, false, RUN));
        assert!(!slide_ends(4.0, 0.8, walk, false, RUN));
        assert!(!slide_ends(0.1, 1.0, walk, false, RUN));
    }

    #[test]
    fn a_bend_at_the_foot_of_a_slope_keeps_most_of_the_speed() {
        let p = FlowParams::default();
        let normal = |deg: f32| {
            let a = deg.to_radians();
            Vec3::new(0.0, a.cos(), a.sin())
        };
        let v = Vec3::new(0.0, -50f32.to_radians().sin(), 50f32.to_radians().cos()) * 6.0;
        let out = slide_bend(v, normal(50.0), normal(20.0), &p);
        assert!(out.dot(normal(20.0)).abs() < 1e-3);
        assert!((5.3..6.0).contains(&out.length()), "{}", out.length());
        // A sharp corner is a hit.
        let out = slide_bend(v, normal(70.0), normal(0.0), &p).length();
        assert!(out < 4.0, "{out}");
    }

    #[test]
    fn a_roll_keeps_the_speed_and_ends() {
        let p = FlowParams::default();
        let mut r = Roll::start(Vec2::new(0.0, 4.0), 0.0, &p);
        let mut way = Vec2::ZERO;
        while !r.is_done() {
            way += r.step(Vec2::new(0.0, 1.0), DT, &p) * DT;
        }
        assert!((0.9..1.6).contains(&way.y), "{way}");
        // From a stand, it goes where the bear looks.
        let r = Roll::start(Vec2::ZERO, 1.0, &p);
        assert!(r.yaw == 1.0 && r.speed == p.roll_speed.0);
    }

    /// Runs at `speed` down a slope for `seconds`. Gives the time of the first
    /// stumble and the way that it ended.
    fn run_down(degrees: f32, speed: f32, seconds: f32) -> (Option<f32>, Step) {
        let p = FlowParams::default();
        let a = degrees.to_radians();
        let mut b = Balance::default();
        let mut first = None;
        let mut end = Step::Steady;
        for i in 0..(seconds / DT) as usize {
            let s = b.step(
                &Footing {
                    velocity: Vec2::new(0.0, speed),
                    acceleration: Vec2::ZERO,
                    normal: Vec3::new(0.0, a.cos(), a.sin()),
                    walk: 1.4,
                    run: RUN,
                    limbs: 1.0,
                    dt: DT,
                },
                &p,
            );
            assert!((0.0..=1.0).contains(&b.level) && b.tip.length() <= 1.0);
            match s {
                Step::Stumbles if first.is_none() => first = Some(i as f32 * DT),
                Step::Falls | Step::Saved if end == Step::Steady => end = s,
                _ => {}
            }
        }
        (first, end)
    }

    #[test]
    fn only_a_run_down_a_steep_hill_loses_the_balance() {
        assert_eq!(run_down(0.0, RUN, 10.0).0, None);
        assert_eq!(run_down(25.0, RUN, 10.0).0, None);
        // A walk is steady on each slope that the bear can walk.
        assert_eq!(run_down(48.0, 1.4, 10.0).0, None);
        let (first, end) = run_down(46.0, 3.9, 6.0);
        let first = first.expect("a stumble");
        assert!((0.4..3.0).contains(&first), "{first} s");
        assert_eq!(end, Step::Falls);
    }

    #[test]
    fn a_slope_changes_the_speed_a_little() {
        let p = FlowParams::default();
        assert!((1.1..1.3).contains(&slope_speed(0.5, &p)));
        assert!((0.88..1.0).contains(&slope_speed(-0.5, &p)));
        assert_eq!(slope_speed(0.0, &p), 1.0);
    }

    #[test]
    fn a_path_has_the_speeds_at_its_ends() {
        let (from, to) = (Vec3::ZERO, Vec3::new(0.0, 0.2, 0.2));
        let path = Path::new(from, to, Vec3::Y, Vec3::Z * 1.4, 0.2);
        assert!(path.at(0.0).distance(from) < 1e-5);
        assert!(path.at(0.2).distance(to) < 1e-5);
        let e = 1e-3;
        let start = (path.at(e) - path.at(0.0)) / e;
        let end = (path.at(0.2) - path.at(0.2 - e)) / e;
        assert!(start.distance(Vec3::Y) < 0.05, "{start}");
        assert!(end.distance(Vec3::Z * 1.4) < 0.05, "{end}");
    }

    #[test]
    fn an_early_press_counts_one_time() {
        let mut p = Presses::default();
        assert!(!p.take_jump(0.2));
        p.update(DT, true, false);
        for _ in 0..6 {
            p.update(DT, false, false);
        }
        assert!(p.take_jump(0.15));
        assert!(!p.take_jump(0.15));
        p.update(DT, false, true);
        for _ in 0..20 {
            p.update(DT, false, false);
        }
        assert!(!p.tucked(0.2));
    }

    #[test]
    fn the_view_keeps_the_speed_that_came_in() {
        let mut v = MoveView {
            velocity: Vec3::new(0.0, -5.0, 2.0),
            state: MoveState::Air,
            ..MoveView::default()
        };
        v.enter(MoveState::Climb, DT);
        v.velocity = Vec3::ZERO;
        assert_eq!(v.came_with, Vec3::new(0.0, -5.0, 2.0));
        assert_eq!((v.before, v.time), (MoveState::Air, 0.0));
        v.enter(MoveState::Climb, DT);
        assert!(v.time > 0.0 && v.before == MoveState::Air);
    }
}

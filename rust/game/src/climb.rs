//! Climbing maths with no Godot types. Unit tests cover this module.
//!
//! The bear climbs on a [`Surface`]. A surface answers ray casts. In
//! the game, the physics engine answers them. In the tests, a height
//! function answers them. The bear is a point (its centre) that stays
//! at a fixed distance from the surface. No physics body moves while
//! the bear climbs.

use glam::{Vec2, Vec3};

/// The place where a ray hits a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The hit point.
    pub point: Vec3,
    /// The unit normal of the surface. It points away from the surface.
    pub normal: Vec3,
    /// A number for the object that the ray hit. The surface uses it to
    /// find the grip.
    pub id: u64,
}

/// A thing that the bear can climb.
pub trait Surface {
    /// Casts a ray from `from` to `to`. Gives the first hit. A ray that
    /// starts in the ground gives no hit.
    fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit>;

    /// Gives the grip at a hit: 1 holds fully, 0 does not hold.
    fn grip(&mut self, hit: &Hit) -> f32;
}

/// The tuning values of the climb. The bear copies them from its
/// exported fields. Angles are in radians, lengths in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimbParams {
    /// A surface steeper than this angle starts a climb.
    pub start_angle: f32,
    /// A surface flatter than this angle stops the climb.
    pub stop_angle: f32,
    /// The bear cannot hold a surface steeper than this angle (an
    /// overhang is more than 90 degrees).
    pub max_angle: f32,
    /// On the ground, the bear starts no climb on a surface steeper than this.
    pub grab_angle: f32,
    /// Under a roof that leans out by [`HANG_DEGREES`], the climb uses the
    /// stamina this many times as fast.
    pub hang_drain: f32,
    /// The radius of the body.
    pub radius: f32,
    /// The distance from the centre of the bear to its feet.
    pub half_height: f32,
    /// How far the paws reach past the body.
    pub reach: f32,
    /// The climb speed in metres per second.
    pub climb_speed: f32,
    /// The distance between the centre ray and the side rays.
    pub probe_spread: f32,
    /// How fast the bear turns to a new surface direction, in 1/s.
    pub normal_smoothing: f32,
    /// The gravity in m/s each second.
    pub gravity: f32,
    /// With this grip or more, the bear does not slide.
    pub firm_grip: f32,
    /// With this grip or less, the bear slides off completely.
    pub loose_grip: f32,
    /// The speed of the slow slide just above `loose_grip`, in m/s.
    pub slow_slide_speed: f32,
    /// How fast a slide stops on a surface with more grip, in m/s each
    /// second.
    pub slide_brake: f32,
    /// If the slide is faster than this speed, the bear lets go.
    pub let_go_slide_speed: f32,
    /// The stamina that a climb on a vertical wall uses each second.
    pub drain_per_second: f32,
    /// The part of the drain on the least steep surface (0 to 1).
    pub gentle_drain_factor: f32,
    /// The part of the speed into the wall that carries the bear up it after
    /// a grab (0 to 1).
    pub carry_up: f32,
    /// The part of the speed along the wall that stays after a grab (0 to 1).
    pub carry_along: f32,
    /// How fast the paws stop that speed on firm ground, in m/s each second.
    pub carry_brake: f32,
    /// How fast the climb gets to its speed, in m/s each second.
    pub climb_acceleration: f32,
    /// The speed of a scramble on all fours up a slope, in m/s.
    pub scramble_speed: f32,
    /// How fast the paws stop the speed of the run in a scramble, in m/s
    /// each second.
    pub scramble_brake: f32,
    /// The stamina that a scramble uses each second.
    pub scramble_drain: f32,
}

impl Default for ClimbParams {
    fn default() -> Self {
        Self {
            start_angle: 50f32.to_radians(),
            stop_angle: 45f32.to_radians(),
            max_angle: 150f32.to_radians(),
            grab_angle: 110f32.to_radians(),
            hang_drain: 3.0,
            radius: 0.11,
            half_height: 0.20,
            reach: 0.14,
            climb_speed: 0.7,
            probe_spread: 0.07,
            normal_smoothing: 14.0,
            gravity: 14.0,
            firm_grip: 0.7,
            loose_grip: 0.25,
            slow_slide_speed: 0.35,
            slide_brake: 6.0,
            let_go_slide_speed: 1.5,
            drain_per_second: 1.0 / 30.0,
            gentle_drain_factor: 0.3,
            carry_up: 0.6,
            carry_along: 0.8,
            carry_brake: 11.0,
            climb_acceleration: 9.0,
            scramble_speed: 1.8,
            scramble_brake: 4.0,
            scramble_drain: 1.0 / 18.0,
        }
    }
}

impl ClimbParams {
    /// The distance from the centre of the bear to the surface.
    fn hold(&self) -> f32 {
        self.radius + 0.01
    }
}

/// Gives the angle between a surface and flat ground, in radians.
/// Flat ground is 0. A vertical wall is a quarter turn.
pub fn slope_angle(normal: Vec3) -> f32 {
    normal.y.clamp(-1.0, 1.0).acos()
}

/// From the first angle on, the bear hangs from its arms more and more, and at
/// the second one with its full weight, in degrees.
const HANG_DEGREES: (f32, f32) = (105.0, 130.0);

/// Gives how much a bear on a surface of this angle hangs from its arms, from
/// 0 (its legs carry it too) to 1.
pub fn hang(angle: f32) -> f32 {
    let (from, full) = HANG_DEGREES;
    ((angle.to_degrees() - from) / (full - from)).clamp(0.0, 1.0)
}

/// Gives how many times as much strength a move costs because the bear hangs.
pub fn hang_cost(angle: f32, p: &ClimbParams) -> f32 {
    1.0 + (p.hang_drain - 1.0).max(0.0) * hang(angle)
}

/// Gives the directions "right" and "up" on a wall, for a bear that
/// looks at the wall.
pub fn wall_axes(normal: Vec3) -> (Vec3, Vec3) {
    let up = (Vec3::Y - normal * normal.y).normalize_or_zero();
    // On flat ground, "up the wall" has no meaning. Use a fixed axis.
    let up = if up == Vec3::ZERO { Vec3::Z } else { up };
    (up.cross(normal), up)
}

/// Changes a move direction on the ground into a move direction on the
/// wall. `wish` is (x, z) in the world. Into the wall is up. Away from
/// the wall is down. The result is (right, up).
pub fn wall_input(wish: Vec2, normal: Vec3) -> Vec2 {
    let (right, _) = wall_axes(normal);
    let out = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
    let wish = Vec3::new(wish.x, 0.0, wish.y);
    Vec2::new(wish.dot(right), -wish.dot(out)).clamp_length_max(1.0)
}

/// Looks for a surface that the bear can start to climb. `wish` is the
/// unit move direction on the ground. The bear must push into the
/// surface, and the surface must be too steep to walk. `most` is the
/// steepest surface that it grabs.
pub fn find_grab(
    surface: &mut impl Surface,
    centre: Vec3,
    wish: Vec3,
    most: f32,
    p: &ClimbParams,
) -> Option<Hit> {
    let length = p.radius + p.reach;
    // The second ray points down a little. It finds a slope that the
    // bear stands on.
    let low = (wish - Vec3::Y * 0.7).normalize_or_zero();
    for dir in [wish, low] {
        let Some(hit) = surface.cast(centre, centre + dir * length) else {
            continue;
        };
        let angle = slope_angle(hit.normal);
        let out = Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero();
        if angle > p.start_angle && angle <= most && -wish.dot(out) > 0.35 {
            return Some(hit);
        }
    }
    None
}

/// Gives the new slide speed after one step. `along` is the gravity
/// along the wall.
///
/// - Firm grip: the slide stops.
/// - Between loose and firm grip: a slow slide with a top speed.
/// - Loose grip: the slide gets faster and faster (it keeps momentum).
/// - The paws of a bear that climbs up (`up` 1) dig in and slip half as much.
pub fn slide_step(speed: f32, grip: f32, up: f32, along: f32, dt: f32, p: &ClimbParams) -> f32 {
    let brake = p.slide_brake * dt;
    if grip >= p.firm_grip {
        return (speed - brake).max(0.0);
    }
    let faster = speed + along * (1.0 - grip) * dt;
    if grip <= p.loose_grip {
        return faster;
    }
    let range = (p.firm_grip - p.loose_grip).max(1e-3);
    let dig = 1.0 - 0.5 * up.clamp(0.0, 1.0);
    let top = p.slow_slide_speed * (p.firm_grip - grip) / range * dig;
    if speed > top {
        (speed - brake).max(top)
    } else {
        faster.min(top)
    }
}

/// A row of hops up a wall. A press of jump just when the last hop ends is in
/// rhythm: the next hop goes higher and costs half. A press too early spoils
/// it, so a player who only hammers the button gets nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rhythm {
    /// The time since the last hop began, in seconds.
    since: f32,
    /// The hops in rhythm so far.
    pub row: u32,
    /// When the player pressed, in the same time.
    pressed: Option<f32>,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            since: f32::INFINITY,
            row: 0,
            pressed: None,
        }
    }
}

/// The press can come this part of the hop before its end, and this many
/// seconds after it.
const RHYTHM_EARLY: f32 = 0.4;
const RHYTHM_LATE_S: f32 = 0.14;

impl Rhythm {
    pub fn update(&mut self, dt: f32, press: bool) {
        self.since += dt;
        // The first press after a hop counts.
        if press && self.pressed.is_none() {
            self.pressed = Some(self.since);
        }
    }

    /// Tells if the bear is in a row of hops that take `time` each.
    pub fn goes_on(&self, time: f32) -> bool {
        self.row > 0 && self.since < time + RHYTHM_LATE_S
    }

    /// A hop that takes `time` starts. Gives how much higher it goes and the
    /// part of its cost.
    pub fn hop(&mut self, time: f32) -> (f32, f32) {
        let good = self
            .pressed
            .is_some_and(|t| t > (1.0 - RHYTHM_EARLY) * time && t < time + RHYTHM_LATE_S);
        self.row = if good { self.row + 1 } else { 0 };
        self.since = 0.0;
        self.pressed = None;
        if good {
            (1.0 + 0.12 * self.row.min(3) as f32, 0.5)
        } else {
            (1.0, 1.0)
        }
    }
}

/// Notices a bear that pushes on and does not come on. Under far leaning rock
/// it moves a little to and fro, so one step says nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stall {
    at: Vec3,
    /// How long the bear pushes at one place, in seconds.
    pub time: f32,
}

/// A bear that goes this far comes on, in meters, and one that does not do it
/// in this time is stuck, in seconds.
const STALL_M: f32 = 0.12;
const STALL_S: f32 = 0.7;

impl Stall {
    pub fn update(&mut self, at: Vec3, pushes: bool, dt: f32) {
        if pushes && at.distance(self.at) < STALL_M {
            self.time += dt;
        } else {
            *self = Self { at, time: 0.0 };
        }
    }

    pub fn is_stuck(&self) -> bool {
        self.time > STALL_S
    }
}

/// Gives the stamina that the climb uses each second. A bear that
/// holds still on firm ground uses none, but under a roof its arms get tired.
/// A steep surface uses more.
pub fn stamina_drain(angle: f32, moving: bool, sliding: bool, p: &ClimbParams) -> f32 {
    if !moving && !sliding {
        return p.drain_per_second * hang(angle);
    }
    let quarter = std::f32::consts::FRAC_PI_2;
    let range = (quarter - p.start_angle).max(1e-3);
    let steep = ((angle - p.start_angle) / range).clamp(0.0, 1.0);
    let steep = p.gentle_drain_factor + (1.0 - p.gentle_drain_factor) * steep;
    p.drain_per_second * steep * hang_cost(angle, p)
}

/// Hand over hand, the bear is this part slower than on a wall.
const HANG_SLOWER: f32 = 0.3;

/// The stick to the side that takes the bear along the rim of an overhang.
const RIM_STICK: f32 = 0.15;

/// How far below the crease the bear looks for its old hold, in meters.
const RIM_SLIP: f32 = 0.12;

/// Up to this slope the bear scrambles at full speed, and on a slope steeper
/// than the second one it climbs, in degrees.
const SCRAMBLE_DEGREES: (f32, f32) = (63.0, 70.0);

/// On a real wall, a bear in a hurry climbs a little faster: this part of a
/// scramble (about 0.95 m/s).
const WALL_HURRY: f32 = 0.22;

/// Tells how much of a scramble the bear can do, from 0 to 1, on a face of
/// this angle with this much stamina. It slows down before it is tired.
pub fn scramble_share(angle: f32, grip: f32, stamina: f32, p: &ClimbParams) -> f32 {
    let (full, none) = SCRAMBLE_DEGREES;
    let slope = ((none - angle.to_degrees()) / (none - full)).clamp(0.0, 1.0);
    let strength = ((stamina - 0.06) / 0.24).clamp(0.0, 1.0);
    if grip < p.firm_grip {
        0.0
    } else {
        slope.max(WALL_HURRY) * strength
    }
}

/// The result of one climb step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The bear is still on the wall.
    Hold,
    /// The bear came to ground that it can walk on. `feet` is the
    /// place to stand.
    Ground { feet: Vec3 },
    /// The bear lost the wall. It falls with this velocity.
    LetGo { velocity: Vec3 },
}

/// A bear on a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Climb {
    /// The centre of the bear.
    pub centre: Vec3,
    /// The direction away from the wall. It changes smoothly.
    pub normal: Vec3,
    /// The angle of the surface below the bear, in radians.
    pub angle: f32,
    /// The grip of the surface below the bear.
    pub grip: f32,
    /// The speed of the slide down the wall in m/s.
    pub slide_speed: f32,
    /// The distance that the bear moved on the wall. The animation
    /// uses it.
    pub travel: f32,
    /// The speed of a hop up the wall in m/s. It goes down to 0.
    pub hop_speed: f32,
    /// How fast the hop speed goes down, in m/s each second.
    hop_decay: f32,
    /// The way of the hop on the wall (right, up), 1 long.
    pub hop_way: Vec2,
    /// The speed that the bear brought to the wall (right, up), in m/s. The
    /// paws stop it.
    pub carry: Vec2,
    /// The speed of the climb from the stick (right, up), in m/s.
    pub pull: Vec2,
    /// How much the bear scrambles, from 0 (it climbs) to 1.
    pub scramble: f32,
    /// How long the bear pushes at a place where the climb can't go on, in
    /// seconds.
    pub blocked: f32,
}

/// The fastest that a grab carries the bear up the wall, in m/s.
const CARRY_UP_MAX: f32 = 2.4;

/// Gives the speed on the wall (right, up) that a bear keeps when it grabs
/// it with this velocity. The speed into the wall goes up it.
pub fn carry_onto_wall(velocity: Vec3, normal: Vec3, p: &ClimbParams) -> Vec2 {
    let (right, up) = wall_axes(normal);
    let into = (-velocity.dot(normal)).max(0.0);
    let along = p.carry_along.clamp(0.0, 1.0);
    let rise = velocity.dot(up);
    // The push into the wall lifts the bear. A fast fall goes on down until
    // the paws hold.
    let vertical = (rise * along + into * p.carry_up.clamp(0.0, 1.0)).min(CARRY_UP_MAX);
    Vec2::new(velocity.dot(right) * along, vertical)
}

impl Climb {
    /// Starts a climb at a hit. `velocity` is the velocity of the bear
    /// before the grab. On a surface without firm grip, the bear keeps
    /// its speed down the wall.
    pub fn start(surface: &mut impl Surface, hit: Hit, velocity: Vec3, p: &ClimbParams) -> Self {
        let grip = surface.grip(&hit);
        let (_, up) = wall_axes(hit.normal);
        let down_speed = (-velocity.dot(up)).max(0.0);
        Self {
            centre: hit.point + hit.normal * p.hold(),
            normal: hit.normal,
            angle: slope_angle(hit.normal),
            grip,
            slide_speed: if grip >= p.firm_grip { 0.0 } else { down_speed },
            travel: 0.0,
            hop_speed: 0.0,
            hop_decay: 0.0,
            hop_way: Vec2::Y,
            // On a slippery wall, the slide has the speed down already.
            carry: if grip >= p.firm_grip {
                carry_onto_wall(velocity, hit.normal, p)
            } else {
                let c = carry_onto_wall(velocity, hit.normal, p);
                Vec2::new(c.x, c.y.max(0.0))
            },
            pull: Vec2::ZERO,
            scramble: 0.0,
            blocked: 0.0,
        }
    }

    /// Brings the scramble to `share` in about 0.2 s. The first step of a
    /// climb takes it at once.
    pub fn set_scramble(&mut self, share: f32, dt: f32) {
        self.scramble = if self.travel == 0.0 {
            share
        } else {
            self.scramble + (share - self.scramble).clamp(-5.0 * dt, 5.0 * dt)
        };
    }

    /// Stops the bear on the wall.
    pub fn stop(&mut self) {
        self.carry = Vec2::ZERO;
        self.pull = Vec2::ZERO;
        self.hop_speed = 0.0;
    }

    /// Tells if a hop up the wall is in progress.
    pub fn is_hopping(&self) -> bool {
        self.hop_speed > 0.0
    }

    /// Starts a hop on the wall. The bear goes `height` metres in `time`
    /// seconds, the way of the stick (right, up): up with no stick, and
    /// never down. A hop in progress is not changed.
    pub fn hop(&mut self, way: Vec2, height: f32, time: f32) {
        if self.is_hopping() {
            return;
        }
        let way = Vec2::new(way.x, way.y.max(0.0));
        self.hop_way = if way.length() > 0.3 {
            way.normalize()
        } else {
            Vec2::Y
        };
        let time = time.max(0.05);
        // The speed goes down in a straight line to 0.
        self.hop_speed = 2.0 * height.max(0.0) / time;
        self.hop_decay = self.hop_speed / time;
    }

    /// Gives the velocity of the slide, down the wall.
    pub fn slide_velocity(&self) -> Vec3 {
        let (_, up) = wall_axes(self.normal);
        -up * self.slide_speed
    }

    /// Gives the velocity of the bear on the wall, in the world.
    pub fn velocity(&self) -> Vec3 {
        let (right, up) = wall_axes(self.normal);
        let v = self.pull + self.carry + self.hop_way * self.hop_speed;
        right * v.x + up * (v.y - self.slide_speed)
    }

    /// Moves the bear for one step. `input` is (right, up) on the wall,
    /// 1 long at most. At the rim of an overhang, a stick that points a little
    /// to the side takes the bear along the rim, to look for a way round.
    pub fn step(
        &mut self,
        surface: &mut impl Surface,
        input: Vec2,
        dt: f32,
        p: &ClimbParams,
    ) -> Step {
        let before = *self;
        let step = self.advance(surface, input, dt, p);
        if self.blocked == 0.0 {
            return step;
        }
        let side = if input.x.abs() >= RIM_STICK {
            input.x.signum() * input.length()
        } else if input.y > 0.5 {
            // The paws feel for a way up on both sides.
            match self.way_up_beside(surface, p) {
                Some(side) => side * 0.7,
                None => return step,
            }
        } else if input.y < -0.3 {
            return self.off_the_rim(surface, input.length(), dt, p);
        } else {
            return step;
        };
        for way in [
            Vec2::new(side, 0.0),
            Vec2::new(0.8 * side, -0.6 * side.abs()),
        ] {
            let mut along = before;
            along.carry = Vec2::ZERO;
            along.hop_speed = 0.0;
            along.blocked = 0.0;
            let step = along.advance(surface, way, dt, p);
            if along.blocked == 0.0 && !matches!(step, Step::LetGo { .. }) {
                *self = along;
                return step;
            }
        }
        self.off_the_rim(surface, input.length(), dt, p)
    }

    /// Takes the bear back down from the crease of an overhang. There its hold
    /// is already on the rock that is too steep, thus it can't move at all.
    fn off_the_rim(
        &mut self,
        surface: &mut impl Surface,
        push: f32,
        dt: f32,
        p: &ClimbParams,
    ) -> Step {
        let (_, up) = wall_axes(self.normal);
        let lower = self.centre - up * RIM_SLIP;
        let hit = surface.cast(lower, lower - self.normal * (p.hold() + p.reach));
        if hit.is_some_and(|h| slope_angle(h.normal) <= p.max_angle) {
            self.centre -= up * (0.7 * p.climb_speed * push * dt).min(RIM_SLIP);
        }
        Step::Hold
    }

    /// Looks for rock beside the bear, as far as its arms reach, where the
    /// climb can go on up. Gives the side: 1 is the right.
    fn way_up_beside(&self, surface: &mut impl Surface, p: &ClimbParams) -> Option<f32> {
        let (right, up) = wall_axes(self.normal);
        let depth = self.normal * (p.hold() + p.reach);
        // It keeps the side that it took.
        let first = if self.pull.x < 0.0 { -1.0 } else { 1.0 };
        for far in [0.15, 0.3, 0.45] {
            for side in [first, -first] {
                let at = self.centre + right * (side * far);
                let mut holds = |from: Vec3| {
                    let hit = surface.cast(from, from - depth);
                    hit.is_some_and(|h| slope_angle(h.normal) <= p.max_angle)
                };
                if holds(at) && holds(at + up * 0.15) {
                    return Some(side);
                }
            }
        }
        None
    }

    /// One try of a step this way.
    fn advance(
        &mut self,
        surface: &mut impl Surface,
        input: Vec2,
        dt: f32,
        p: &ClimbParams,
    ) -> Step {
        let (right, up) = wall_axes(self.normal);
        let hold = p.hold();
        let blocked = std::mem::replace(&mut self.blocked, 0.0);
        let pushes = if input.length() > 0.3 { dt } else { 0.0 };

        // The slide.
        let along = p.gravity * slope_angle(self.normal).sin();
        self.slide_speed = slide_step(self.slide_speed, self.grip, input.y, along, dt, p);
        if self.slide_speed > p.let_go_slide_speed {
            return Step::LetGo {
                velocity: self.slide_velocity() + self.normal * 0.3,
            };
        }

        // The stick, and the speed that the bear brought to the wall.
        let share = self.scramble;
        let speed = p.climb_speed + (p.scramble_speed - p.climb_speed).max(0.0) * share;
        let want = input * speed * (1.0 - HANG_SLOWER * hang(self.angle));
        // In a scramble, the speed of the run goes over into the speed of the
        // paws. On a wall it comes on top.
        let way = want.normalize_or_zero();
        let has = self.carry.dot(way).clamp(0.0, want.length());
        let want = want - way * has * share;
        self.pull += (want - self.pull).clamp_length_max(p.climb_acceleration * dt);
        let velocity = self.velocity();
        let brake = p.carry_brake + (p.scramble_brake - p.carry_brake) * share;
        let hold_back = brake * self.grip.clamp(0.2, 1.0) * dt;
        self.carry -= self.carry.clamp_length_max(hold_back);
        self.hop_speed = (self.hop_speed - self.hop_decay * dt).max(0.0);
        let moved = velocity * dt;
        let dist = moved.length();
        let dir = if dist > 1e-6 { moved / dist } else { -up };

        // Ray 1: is something in the way? The body is long from head to
        // feet, thus the ray is longer up and down than to the side.
        if dist > 1e-6 {
            let body = p.radius + (p.half_height - p.radius) * dir.dot(up).abs();
            if let Some(hit) = surface.cast(self.centre, self.centre + dir * (dist + body)) {
                if slope_angle(hit.normal) < p.stop_angle {
                    return Step::Ground { feet: hit.point };
                }
                // A second wall in an inner corner: go onto it.
                if (hit.point - self.centre).length() <= dist + hold {
                    // A roof holds no paws.
                    if slope_angle(hit.normal) > p.max_angle && self.slide_speed < 0.01 {
                        self.stop();
                        self.blocked = blocked + pushes;
                        return Step::Hold;
                    }
                    self.put_on(surface, hit, hit.point + hit.normal * hold, dt, p);
                    return Step::Hold;
                }
            }
        }

        // Ray 2: find the surface again below the new place.
        let target = self.centre + moved;
        let depth = self.normal * (hold + p.reach);
        let mut below = surface.cast(target, target - depth);
        if below.is_none() {
            // The bear went past an outer corner, for example the edge
            // of a ledge. Look back from behind the corner.
            let from = target - self.normal * (hold + 0.5 * p.reach);
            below = surface.cast(from, from - dir * (dist + p.half_height));
        }
        let Some(below) = below else {
            // The edge is thin or has a groove behind it: the bear reaches
            // over it.
            if input.y > 0.3 {
                if let Some(feet) = self.over_the_edge(surface, p) {
                    return Step::Ground { feet };
                }
            }
            // A slow bear stops at the edge and holds on. A fast one goes on
            // with its speed.
            let holds = self.slide_speed < 0.01 && velocity.length() < 1.2 * speed.max(0.5);
            if holds && surface.cast(self.centre, self.centre - depth).is_some() {
                self.stop();
                self.blocked = blocked + pushes;
                return Step::Hold;
            }
            return Step::LetGo { velocity };
        };
        let angle = slope_angle(below.normal);
        if angle < p.stop_angle {
            return Step::Ground { feet: below.point };
        }
        if angle > p.max_angle {
            // Too steep for these paws. A bear that came from a flatter place
            // stops at the edge of it and holds on.
            if self.angle <= p.max_angle && self.slide_speed < 0.01 {
                self.stop();
                self.blocked = blocked + pushes;
                return Step::Hold;
            }
            return Step::LetGo { velocity };
        }

        // Stay on the ray, at the hold distance from the surface. A
        // step along the hit normal moves a bear that holds still.
        let facing = self.normal.dot(below.normal);
        let centre = if facing > 0.5 {
            below.point + self.normal * (hold / facing)
        } else {
            below.point + below.normal * hold
        };

        // Rays 3 to 5: the mean direction of the surface near the bear
        // makes the turn at a corner smooth.
        let mut sum = below.normal;
        for offset in [up, right, -right] {
            let from = target + offset * p.probe_spread;
            if let Some(hit) = surface.cast(from, from - depth) {
                sum += hit.normal;
            }
        }
        let mut near = below;
        near.normal = sum.normalize_or(below.normal);
        self.put_on(surface, near, centre, dt, p);
        self.angle = angle;
        Step::Hold
    }

    /// Looks for a place to stand behind the edge above the bear, as far as its
    /// arms reach.
    fn over_the_edge(&self, surface: &mut impl Surface, p: &ClimbParams) -> Option<Vec3> {
        let into = Vec3::new(-self.normal.x, 0.0, -self.normal.z).normalize_or_zero();
        let high = self.centre + Vec3::Y * 2.0 * p.half_height;
        for k in 1..=5 {
            let over = high + into * (0.13 * k as f32);
            // Something is in the way over the edge.
            if surface.cast(high, over).is_some() {
                return None;
            }
            let hit = surface.cast(over, over - Vec3::Y * 4.0 * p.half_height);
            if let Some(hit) = hit.filter(|h| slope_angle(h.normal) < p.stop_angle) {
                return Some(hit.point);
            }
        }
        None
    }

    /// Puts the bear at `centre` on the surface of `hit`.
    fn put_on(
        &mut self,
        surface: &mut impl Surface,
        hit: Hit,
        centre: Vec3,
        dt: f32,
        p: &ClimbParams,
    ) {
        let k = 1.0 - (-p.normal_smoothing * dt).exp();
        self.normal = self.normal.lerp(hit.normal, k).normalize_or(hit.normal);
        self.angle = slope_angle(hit.normal);
        self.grip = surface.grip(&hit);
        self.travel += (centre - self.centre).length();
        self.centre = centre;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// A test surface: the ground height is a function of x. The grip
    /// is the same at all places.
    struct Ground<F: Fn(f32) -> f32> {
        height: F,
        grip: f32,
        casts: usize,
    }

    impl<F: Fn(f32) -> f32> Ground<F> {
        fn new(height: F, grip: f32) -> Self {
            Self {
                height,
                grip,
                casts: 0,
            }
        }
    }

    impl<F: Fn(f32) -> f32> Surface for Ground<F> {
        fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
            self.casts += 1;
            let above = |p: Vec3| p.y - (self.height)(p.x);
            if above(from) < 0.0 {
                return None;
            }
            let steps = ((to - from).length() / 0.002).ceil().max(1.0) as usize;
            let mut a = 0.0;
            for i in 1..=steps {
                let b = i as f32 / steps as f32;
                if above(from.lerp(to, b)) < 0.0 {
                    let (mut lo, mut hi) = (a, b);
                    for _ in 0..30 {
                        let mid = (lo + hi) * 0.5;
                        if above(from.lerp(to, mid)) < 0.0 {
                            hi = mid;
                        } else {
                            lo = mid;
                        }
                    }
                    let point = from.lerp(to, lo);
                    let e = 1e-3;
                    let rise =
                        ((self.height)(point.x + e) - (self.height)(point.x - e)) / (2.0 * e);
                    return Some(Hit {
                        point,
                        normal: Vec3::new(-rise, 1.0, 0.0).normalize(),
                        id: 0,
                    });
                }
                a = b;
            }
            None
        }

        fn grip(&mut self, _hit: &Hit) -> f32 {
            self.grip
        }
    }

    /// A wall along x and y that looks to +z. A roof is over it at 2 m, but not
    /// beyond `gap`.
    struct Roofed {
        gap: f32,
    }

    impl Surface for Roofed {
        fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
            // The rock: z < 0, and from 2 m up also z < 0.5.
            let inside = |p: Vec3| p.z < 0.0 || p.y > 2.0 && p.x < self.gap && p.z < 0.5;
            if inside(from) {
                return None;
            }
            let steps = ((to - from).length() / 0.001).ceil().max(1.0) as usize;
            (1..=steps)
                .map(|i| from.lerp(to, i as f32 / steps as f32))
                .find(|p| inside(*p))
                .map(|point| Hit {
                    point,
                    normal: if point.z < 0.001 && point.z > -0.01 {
                        Vec3::Z
                    } else {
                        Vec3::NEG_Y
                    },
                    id: 0,
                })
        }

        fn grip(&mut self, _hit: &Hit) -> f32 {
            1.0
        }
    }

    #[test]
    fn a_bear_under_a_roof_finds_the_way_up_beside_it() {
        let p = ClimbParams::default();
        let climb = |gap: f32, input: Vec2, seconds: f32| {
            let mut wall = Roofed { gap };
            let hit = wall.cast(Vec3::new(0.0, 1.2, 1.0), Vec3::new(0.0, 1.2, -1.0));
            let mut c = Climb::start(&mut wall, hit.unwrap(), Vec3::ZERO, &p);
            for _ in 0..(seconds / DT) as usize {
                c.step(&mut wall, input, DT, &p);
            }
            c
        };
        // The stick straight up: the roof ends 0.3 m to the side.
        let c = climb(0.3, Vec2::Y, 5.0);
        assert!(c.centre.y > 2.5, "{}", c.centre);
        // Too far for the arms: the bear holds on and shows it.
        let c = climb(2.0, Vec2::Y, 4.0);
        assert!(
            c.blocked > 0.3 && c.centre.y < 2.0,
            "{} {}",
            c.centre,
            c.blocked
        );
        // With the stick a little to the side, it goes along the roof.
        let c = climb(1.0, Vec2::new(0.4, 0.9), 6.0);
        assert!(c.centre.y > 2.5, "{}", c.centre);
    }

    /// Rock that leans out by 45 degrees from 2 m up.
    struct Crease;

    impl Surface for Crease {
        fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
            let inside = |p: Vec3| p.z < (p.y - 2.0).max(0.0);
            if inside(from) {
                return None;
            }
            let steps = ((to - from).length() / 0.001).ceil().max(1.0) as usize;
            (1..=steps)
                .map(|i| from.lerp(to, i as f32 / steps as f32))
                .find(|p| inside(*p))
                .map(|point| Hit {
                    point,
                    normal: if point.y > 2.0 {
                        Vec3::new(0.0, -1.0, 1.0).normalize()
                    } else {
                        Vec3::Z
                    },
                    id: 0,
                })
        }

        fn grip(&mut self, _hit: &Hit) -> f32 {
            1.0
        }
    }

    #[test]
    fn a_bear_climbs_hand_over_hand_under_a_roof_and_it_costs_much() {
        // The roof leans out by 45 degrees: 135.
        let p = ClimbParams::default();
        let hit = Crease.cast(Vec3::new(0.0, 1.2, 1.0), Vec3::new(0.0, 1.2, -1.0));
        let mut c = Climb::start(&mut Crease, hit.unwrap(), Vec3::ZERO, &p);
        let (mut wall, mut roof) = (0.0, 0.0);
        let mut steps = 0;
        while c.centre.y < 3.5 && steps < 1200 {
            assert_eq!(c.step(&mut Crease, Vec2::Y, DT, &p), Step::Hold);
            let used = stamina_drain(c.angle, true, false, &p) * DT;
            if c.angle < 2.0 {
                wall += used;
            } else {
                roof += used;
            }
            steps += 1;
        }
        // 0.8 m of wall, then 2.1 m of roof.
        assert!(c.centre.y >= 3.5 && c.centre.z > 1.3, "{}", c.centre);
        assert!(wall < 0.06 && (0.35..0.6).contains(&roof), "{wall} {roof}");
        // Its arms get tired also when it holds still, but not on a wall.
        assert!(stamina_drain(c.angle, false, false, &p) > 0.03);
        assert_eq!(stamina_drain(1.6, false, false, &p), 0.0);
    }

    #[test]
    fn a_bear_at_the_crease_of_an_overhang_can_leave_it() {
        // One arm can't hang from a roof.
        let p = ClimbParams {
            max_angle: 110f32.to_radians(),
            ..ClimbParams::default()
        };
        let hit = Crease.cast(Vec3::new(0.0, 1.2, 1.0), Vec3::new(0.0, 1.2, -1.0));
        let mut top = Climb::start(&mut Crease, hit.unwrap(), Vec3::ZERO, &p);
        for _ in 0..240 {
            top.step(&mut Crease, Vec2::Y, DT, &p);
        }
        assert!(top.blocked > 0.3, "{}", top.centre);
        // Its hold is on the steep rock, as at the crease of real rock.
        top.centre.y = 2.02;
        for input in [Vec2::X, Vec2::NEG_X, Vec2::NEG_Y] {
            let mut c = top;
            for _ in 0..180 {
                c.step(&mut Crease, input, DT, &p);
            }
            let went = c.centre - top.centre;
            assert!(went.length() > 1.0 && went.y <= 0.0, "{input} {went}");
        }
    }

    #[test]
    fn a_bear_that_jitters_at_one_place_is_stuck_and_a_slow_climb_is_not() {
        let play = |speed: f32, jitter: f32| {
            let mut s = Stall::default();
            for i in 0..180 {
                let y = speed * i as f32 * DT + jitter * (i % 2) as f32;
                s.update(Vec3::Y * y, true, DT);
            }
            s
        };
        assert!(play(0.0, 0.03).is_stuck());
        assert!(!play(0.25, 0.01).is_stuck());
        // The stick lets go: it rests.
        let mut s = play(0.0, 0.0);
        s.update(Vec3::ZERO, false, DT);
        assert!(!s.is_stuck());
    }

    #[test]
    fn hops_in_rhythm_go_higher_and_hammering_does_not_help() {
        // Presses each `every` seconds: the height and the cost of the 6th hop.
        let play = |every: f32| {
            let mut r = Rhythm::default();
            let (mut wait, mut left, mut hop, mut n) = (0.0, 0.0, (1.0, 1.0), 0);
            let mut asked = false;
            while n < 6 {
                wait -= DT;
                left -= DT;
                let press = wait <= 0.0;
                if press {
                    wait += every;
                }
                asked |= press;
                r.update(DT, press);
                if asked && left <= 0.0 {
                    hop = r.hop(0.25);
                    left = 0.25;
                    asked = false;
                    n += 1;
                }
            }
            hop
        };
        assert_eq!(play(0.3), (1.36, 0.5));
        assert_eq!(play(0.1), (1.0, 1.0));
        assert_eq!(play(0.6), (1.0, 1.0));
    }

    #[test]
    fn paws_that_climb_slip_less() {
        let p = ClimbParams::default();
        let slip = |up: f32| (0..60).fold(0.0, |v, _| slide_step(v, 0.5, up, 10.0, DT, &p));
        assert!((slip(1.0) - 0.5 * slip(0.0)).abs() < 1e-3);
        // A bear that holds still or goes down slips as before.
        assert_eq!(slip(0.0), slip(-1.0));
    }

    /// The speed on a long face of `degrees` after `seconds`, and the most.
    fn scramble_on(degrees: f32, seconds: f32, stamina: f32) -> (f32, f32) {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(degrees, 100.0), 1.0);
        let mut c = on_ramp(&mut ground, 2.0);
        c.travel = 0.0;
        let run = c.normal * Vec3::new(-3.2, 0.0, -3.2);
        c.carry = carry_onto_wall(run, c.normal, &p);
        let mut most = 0f32;
        for _ in 0..(seconds / DT) as usize {
            let share = scramble_share(c.angle, c.grip, stamina, &p);
            c.set_scramble(share, DT);
            c.step(&mut ground, Vec2::Y, DT, &p);
            most = most.max(c.velocity().length());
        }
        (c.velocity().length(), most)
    }

    #[test]
    fn a_bear_scrambles_up_a_slope_and_climbs_a_wall() {
        let (slope, burst) = scramble_on(56.0, 1.5, 1.0);
        assert!((slope - 1.8).abs() < 0.1, "{slope}");
        assert!(burst > 1.85 && burst < 2.6, "{burst}");
        let (wall, _) = scramble_on(75.0, 1.5, 1.0);
        assert!((wall - 0.94).abs() < 0.05, "{wall}");
        let (weak, _) = scramble_on(56.0, 1.5, 0.06);
        assert!((weak - 0.7).abs() < 0.05, "{weak}");
    }

    /// Flat ground, then a ramp that starts at x = 0, then a flat top at
    /// `top` metres.
    fn ramp(degrees: f32, top: f32) -> impl Fn(f32) -> f32 {
        let rise = degrees.to_radians().tan();
        move |x: f32| (x * rise).clamp(0.0, top)
    }

    /// Puts a bear on the ramp, `height` metres up.
    fn on_ramp<F: Fn(f32) -> f32>(ground: &mut Ground<F>, height: f32) -> Climb {
        let p = ClimbParams::default();
        let from = Vec3::new(-1.0, height, 0.0);
        let hit = ground.cast(from, from + Vec3::X * 40.0).expect("the ramp");
        Climb::start(ground, hit, Vec3::ZERO, &p)
    }

    #[test]
    fn the_bear_grabs_a_steep_surface_that_it_pushes_into() {
        let p = ClimbParams::default();
        let mut steep = Ground::new(ramp(70.0, 3.0), 1.0);
        let centre = Vec3::new(-0.12, 0.2, 0.0);
        assert!(find_grab(&mut steep, centre, Vec3::X, p.grab_angle, &p).is_some());
        assert!(find_grab(&mut steep, centre, -Vec3::X, p.grab_angle, &p).is_none());
        assert!(find_grab(&mut steep, centre, Vec3::Z, p.grab_angle, &p).is_none());
        // Too far away.
        let far = Vec3::new(-0.6, 0.2, 0.0);
        assert!(find_grab(&mut steep, far, Vec3::X, p.grab_angle, &p).is_none());
        // A slope that the bear can walk does not start a climb.
        let mut gentle = Ground::new(ramp(40.0, 3.0), 1.0);
        assert!(find_grab(&mut gentle, centre, Vec3::X, p.grab_angle, &p).is_none());
    }

    #[test]
    fn the_bear_grabs_a_slope_that_it_stands_on() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(55.0, 30.0), 1.0);
        // The capsule touches the slope 2 m up. The centre is 0.2 m
        // above the feet.
        let x = 2.0 / 55f32.to_radians().tan();
        let centre = Vec3::new(x - 0.19, 2.0 + 0.03, 0.0);
        assert!(find_grab(&mut ground, centre, Vec3::X, p.grab_angle, &p).is_some());
    }

    #[test]
    fn the_bear_climbs_a_ramp_and_stands_on_the_top() {
        let p = ClimbParams::default();
        for degrees in [55.0, 70.0, 88.0] {
            let mut ground = Ground::new(ramp(degrees, 3.0), 1.0);
            let mut climb = on_ramp(&mut ground, 0.5);
            let mut end = None;
            for _ in 0..1200 {
                match climb.step(&mut ground, Vec2::Y, DT, &p) {
                    Step::Hold => {}
                    other => {
                        end = Some(other);
                        break;
                    }
                }
            }
            let Some(Step::Ground { feet }) = end else {
                panic!("{degrees} degrees: the climb ended with {end:?}");
            };
            assert!((feet.y - 3.0).abs() < 0.02, "{degrees}: feet at {feet}");
            let edge = 3.0 / degrees.to_radians().tan();
            assert!(feet.x > edge - 0.05, "{degrees}: feet at {feet}");
        }
    }

    #[test]
    fn the_bear_climbs_down_to_the_ground() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(75.0, 3.0), 1.0);
        let mut climb = on_ramp(&mut ground, 1.0);
        let mut end = None;
        for _ in 0..600 {
            let step = climb.step(&mut ground, -Vec2::Y, DT, &p);
            if step != Step::Hold {
                end = Some(step);
                break;
            }
        }
        let Some(Step::Ground { feet }) = end else {
            panic!("the climb ended with {end:?}");
        };
        assert!(feet.y.abs() < 0.02, "feet at {feet}");
    }

    #[test]
    fn a_bear_that_holds_still_does_not_move() {
        let p = ClimbParams::default();
        // The ramp gets steeper at x = 0.5: the bear holds on the corner.
        let corner = |x: f32| {
            if x < 0.5 {
                x.max(0.0) * 1.5
            } else {
                0.75 + (x - 0.5) * 6.0
            }
        };
        let mut ground = Ground::new(corner, 1.0);
        let mut climb = on_ramp(&mut ground, 0.8);
        let start = climb.centre;
        for _ in 0..600 {
            assert_eq!(climb.step(&mut ground, Vec2::ZERO, DT, &p), Step::Hold);
        }
        assert!((climb.centre - start).length() < 0.005, "{}", climb.centre);
        assert_eq!(climb.slide_speed, 0.0);
    }

    #[test]
    fn a_run_into_a_wall_goes_on_up_it() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(80.0, 3.0), 1.0);
        let from = Vec3::new(-1.0, 1.5, 0.0);
        let hit = ground.cast(from, from + Vec3::X * 4.0).expect("the ramp");
        let rise = |velocity: Vec3, ground: &mut Ground<_>| {
            let mut climb = Climb::start(ground, hit, velocity, &p);
            let start = climb.centre;
            for _ in 0..60 {
                assert_eq!(climb.step(ground, Vec2::ZERO, DT, &p), Step::Hold);
            }
            assert!(climb.velocity().length() < 1e-3);
            climb.centre - start
        };
        let run = rise(Vec3::new(3.2, 0.0, 0.0), &mut ground);
        assert!((0.1..0.3).contains(&run.y), "{run}");
        // A fast fall skids down before the paws hold, and a run past the
        // wall goes on to the side.
        let fall = rise(Vec3::new(0.2, -4.0, 0.0), &mut ground);
        assert!((-0.6..-0.2).contains(&fall.y), "{fall}");
        let past = rise(Vec3::new(1.0, 0.0, 2.0), &mut ground);
        assert!(past.z > 0.05, "{past}");
    }

    #[test]
    fn a_hop_goes_the_way_of_the_stick() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(80.0, 5.0), 1.0);
        let mut climb = on_ramp(&mut ground, 2.0);
        let start = climb.centre;
        climb.hop(Vec2::new(1.0, 0.0), 0.35, 0.25);
        while climb.is_hopping() {
            climb.step(&mut ground, Vec2::ZERO, DT, &p);
        }
        let way = climb.centre - start;
        assert!(way.z.abs() > 0.3 && way.y.abs() < 0.02, "{way}");
    }

    #[test]
    fn a_move_to_the_side_keeps_the_height() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(80.0, 3.0), 1.0);
        let mut climb = on_ramp(&mut ground, 1.0);
        let start = climb.centre;
        for _ in 0..120 {
            assert_eq!(climb.step(&mut ground, Vec2::X, DT, &p), Step::Hold);
        }
        assert!((climb.centre.y - start.y).abs() < 0.005);
        let moved = (climb.centre.z - start.z).abs();
        // The start takes a moment (`climb_acceleration`).
        assert!((moved - 2.0 * p.climb_speed).abs() < 0.04, "moved {moved}");
        assert!((climb.travel - moved).abs() < 0.02);
    }

    #[test]
    fn a_step_uses_few_rays() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(70.0, 30.0), 1.0);
        let mut climb = on_ramp(&mut ground, 1.0);
        ground.casts = 0;
        climb.step(&mut ground, Vec2::Y, DT, &p);
        assert!(ground.casts <= 6, "{} rays", ground.casts);
    }

    #[test]
    fn medium_grip_makes_a_slow_slide() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(70.0, 30.0), 0.45);
        let mut climb = on_ramp(&mut ground, 20.0);
        let start = climb.centre.y;
        for _ in 0..300 {
            assert_eq!(climb.step(&mut ground, Vec2::ZERO, DT, &p), Step::Hold);
        }
        let top = p.slow_slide_speed * (0.7 - 0.45) / (0.7 - 0.25);
        assert!((climb.slide_speed - top).abs() < 1e-4);
        assert!(climb.centre.y < start - 0.5, "the bear slides down");
        // The bear can still climb up, but slowly.
        let low = climb.centre.y;
        for _ in 0..60 {
            climb.step(&mut ground, Vec2::Y, DT, &p);
        }
        let gain = climb.centre.y - low;
        assert!(gain > 0.2 && gain < 0.6, "gain {gain}");
    }

    #[test]
    fn low_grip_makes_the_bear_slide_off_with_its_speed() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(70.0, 30.0), 0.1);
        let mut climb = on_ramp(&mut ground, 20.0);
        let mut end = None;
        for _ in 0..120 {
            let step = climb.step(&mut ground, Vec2::Y, DT, &p);
            if step != Step::Hold {
                end = Some(step);
                break;
            }
        }
        let Some(Step::LetGo { velocity }) = end else {
            panic!("the climb ended with {end:?}");
        };
        assert!(velocity.y < -1.0, "velocity {velocity}");
        assert!(velocity.length() > p.let_go_slide_speed);
    }

    #[test]
    fn a_grab_on_a_slippery_surface_keeps_the_fall_speed() {
        let p = ClimbParams::default();
        let fall = Vec3::new(0.0, -3.0, 0.0);
        let mut slippery = Ground::new(ramp(70.0, 30.0), 0.4);
        let from = Vec3::new(-1.0, 5.0, 0.0);
        let hit = slippery.cast(from, from + Vec3::X * 5.0).unwrap();
        let climb = Climb::start(&mut slippery, hit, fall, &p);
        assert!(climb.slide_speed > 2.5);
        let mut firm = Ground::new(ramp(70.0, 30.0), 1.0);
        let climb = Climb::start(&mut firm, hit, fall, &p);
        assert_eq!(climb.slide_speed, 0.0);
    }

    #[test]
    fn slide_step_has_three_ranges() {
        let p = ClimbParams::default();
        // Firm grip stops a slide.
        assert!(slide_step(1.0, 0.9, 0.0, 10.0, 0.1, &p) < 1.0);
        assert_eq!(slide_step(0.0, 0.9, 0.0, 10.0, 0.1, &p), 0.0);
        // Loose grip has no top speed.
        let mut speed = 0.0;
        for _ in 0..100 {
            speed = slide_step(speed, 0.1, 0.0, 10.0, 0.1, &p);
        }
        assert!(speed > 50.0);
        // Between them, less grip makes a faster slide.
        let top = |grip: f32| {
            let mut speed = 0.0;
            for _ in 0..100 {
                speed = slide_step(speed, grip, 0.0, 10.0, 0.1, &p);
            }
            speed
        };
        assert!(top(0.3) > top(0.5) && top(0.5) > top(0.65));
        assert!(top(0.3) <= p.slow_slide_speed);
    }

    #[test]
    fn stamina_drains_only_when_the_bear_works() {
        let p = ClimbParams::default();
        let wall = 90f32.to_radians();
        let slope = 52f32.to_radians();
        assert_eq!(stamina_drain(wall, false, false, &p), 0.0);
        assert!((stamina_drain(wall, true, false, &p) - p.drain_per_second).abs() < 1e-6);
        assert!(stamina_drain(wall, false, true, &p) > 0.0);
        assert!(stamina_drain(slope, true, false, &p) < 0.5 * p.drain_per_second);
    }

    #[test]
    fn a_hop_goes_up_the_wall_by_its_height_and_stops() {
        let p = ClimbParams::default();
        let mut ground = Ground::new(ramp(90.0 - 1e-3, 30.0), 1.0);
        let mut climb = on_ramp(&mut ground, 1.0);
        let start = climb.centre.y;
        climb.hop(Vec2::Y, 0.35, 0.25);
        assert!(climb.is_hopping());
        // A second hop in the air does not stack.
        let speed = climb.hop_speed;
        climb.hop(Vec2::Y, 5.0, 0.25);
        assert_eq!(climb.hop_speed, speed);
        // The stick is neutral. Only the hop moves the bear.
        for _ in 0..60 {
            assert_eq!(climb.step(&mut ground, Vec2::ZERO, DT, &p), Step::Hold);
        }
        assert!(!climb.is_hopping());
        let rise = climb.centre.y - start;
        assert!((rise - 0.35).abs() < 0.03, "the hop rose {rise} m");
        // After the hop, the bear holds still.
        let end = climb.centre.y;
        climb.step(&mut ground, Vec2::ZERO, DT, &p);
        assert!((climb.centre.y - end).abs() < 1e-4);
    }

    #[test]
    fn wall_input_turns_the_stick_to_the_wall() {
        // A wall that looks at +Z. The bear looks at -Z.
        let n = Vec3::new(0.0, 0.2, 1.0).normalize();
        let into = wall_input(Vec2::new(0.0, -1.0), n);
        assert!((into - Vec2::Y).length() < 1e-5, "{into}");
        let away = wall_input(Vec2::new(0.0, 1.0), n);
        assert!((away + Vec2::Y).length() < 1e-5, "{away}");
        let side = wall_input(Vec2::new(1.0, 0.0), n);
        assert!((side - Vec2::X).length() < 1e-5, "{side}");
    }
}

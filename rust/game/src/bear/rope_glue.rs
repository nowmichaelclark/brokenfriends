//! The rope on the bear: the button, the throw, the swing and the catch
//! (`plan/rope.md`). The rules are in `rope.rs` (plain Rust, with tests).
//! This file only reads the world, moves the body and tells `BfRope`
//! (`rope_look.rs`) what to show.

use super::*;
use crate::bear_shape::PartId;
use crate::knock::{self, Knock, KnockParams, Reach, Stagger};
use crate::rope::{
    button, catch, find_target, ground_place, hold_of, needs_breath, rest_until, rope_profile,
    shore_target, stamina_on_rope, strain, swing_aim, takes_hit, throw_range, Act, Hold, Place,
    Rope, RopeEvent, RopeParams, RopeProfile, NOTHING,
};
use crate::rope_best::{best_target, From as Thrower};
use crate::rope_cord::{blend, Cord};
use crate::rope_left::smooth;
use crate::rope_lie::{Drawn, Laid};
use crate::rope_look::{BfRope, RopeEnd, RopeShow, ROPE_GROUP};
use crate::rope_pose::RopeMove;
use crate::rope_sign::{
    far_below, Flight, InReach, Says, Shown, Sign, EARLY_MS, LANDS_M, LOOK_AGAIN_S, TOO_FAR_M,
};
use crate::rope_throw::{
    arc_height, clear_arc, on_arc, slow_part, spin_angle, Act::Wind as Winds, Hands, Now, Style,
    ThrowParams, ThrowView,
};
use crate::rope_trigger::{Does, Spike, Trigger};
use crate::rope_view::Hang;
use crate::rope_wall::{find_edge, find_wall, WallFeet, WallParams};
use godot::classes::input::MouseMode;
use godot::classes::{MeshInstance3D, Node3D as GdNode3D};
use godot::global::MouseButton;

mod left;

/// A bear that moves more than this in one step was put at a new place (a
/// restart). The rope does not go with it.
const TELEPORT_M: f32 = 1.0;
/// After it let go, the bear does not take the loose rope for this time.
const TAKE_AGAIN_S: f32 = 0.6;
/// A tumble on the rope ends after this time.
const TUMBLE_ON_ROPE_S: f32 = 0.9;
/// With a real throw, both paws go to the rope this long before the spike
/// holds.
const PAWS_BEFORE_S: f32 = 0.12;
/// A bear on its rope goes this much around the corner of an edge, and not
/// through it (`flow::Path`).
const AROUND_THE_EDGE: f32 = 1.6;
/// A bear in the air can take the rope again in this time after a swing.
const NEXT_SWING_S: f32 = 1.5;
/// A bear that pulls at the end of its rope for this long pulls the spike
/// out: the rope never holds it for ever.
const PULL_OUT_S: f32 = 1.5;

/// A bear that falls faster than this has no time for a whole wind-up, in m/s.
const FALLS_FAST: f32 = 3.0;
/// The drawn rope goes from its flight to the line of the rules in this time
/// after the spike bites, in seconds.
const SETTLES_S: f32 = 0.3;
/// The spike jumps out of the rock at this speed, in m/s.
const POPS_MS: f32 = 3.5;
/// A rope that the bear hauls in ends this far from its paw, in metres.
const IN_THE_PAW_M: f32 = 0.2;

/// A bear that hurries up its rope uses its stamina this many times as fast.
const HURRY_COSTS: f32 = 2.4;

/// The rope buttons of one physics step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct RopeInput {
    /// The rope button: R, or X with the spike on the bear. It plants the spike
    /// by hand.
    pub(super) button: bool,
    pub(super) up: bool,
    pub(super) down: bool,
    /// The left trigger aims, and the right trigger throws (`rope_trigger.rs`).
    pub(super) aim: bool,
    pub(super) throw: bool,
}

impl RopeInput {
    /// The player holds one of them.
    pub(super) fn any(&self) -> bool {
        self.button || self.up || self.down || self.aim || self.throw
    }
}

/// The buttons that do more than one thing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct RopePad {
    /// X on the gamepad plants the spike, and goes down a planted rope. What it
    /// does stays until the player lets it go.
    x_down: Option<bool>,
    /// The click that takes the mouse throws nothing.
    mouse_free: bool,
    aim: bool,
    throw: bool,
}

/// The state of the rope on the bear.
#[derive(Default)]
pub(super) struct RopeKit {
    rope: Rope,
    p: RopeParams,
    can_throw: bool,
    button_was_down: bool,
    pad: RopePad,
    /// The right trigger, and the left one in this step.
    trigger: Trigger,
    aims: bool,
    /// The press of the button did nothing yet: it can be a plant or an aim.
    pressed: bool,
    /// How long the player holds the button.
    held: f32,
    /// The player pressed the button while the spike came back: it goes out
    /// again at once.
    again: bool,
    /// The times of a real throw. `None`: the spike goes and comes at once.
    real: Option<ThrowParams>,
    /// The spike was far below on a wall, and comes back to be planted here.
    replant: bool,
    hands: Hands,
    /// The bear hangs on, and pulls for this time until the spike is out.
    yanks: Option<f32>,
    /// How high the way of the spike goes over the straight line, in metres, and
    /// the time of its flight, in seconds.
    arc: f32,
    fly_s: f32,
    /// The drawn rope while the spike flies or comes back, and the time since
    /// the spike bit.
    cord: Option<Cord>,
    settles: f32,
    /// The place that the bear winds up for.
    throws_at: Option<Vec3>,
    /// The arm that throws and catches: 0 is the left one.
    arm: usize,
    /// The paw at the release of the spike.
    left_from: Vec3,
    /// The way of the spike back to the bear, from the rock on.
    way_back: Vec<Vec3>,
    /// The speed up the rope now, in m/s.
    reel: f32,
    /// The player pushes up or down the rope.
    wants: f32,
    /// The speed at which the bear pulls itself up over the ground, in m/s.
    lift: f32,
    /// How far this swing can still pull the bear up a slope, in metres.
    skim: f32,
    /// The player went down the rope: the bear does not pull itself up.
    low: bool,
    /// The bear threw the spike in the air: it takes the rope at once.
    from_air: bool,
    /// It stood on the ground when it started to throw: it stays there.
    stood: bool,
    /// What a throw does now: while the player aims, and in the air.
    sign: Option<Sign>,
    /// The sign as the player sees it.
    shown: Shown,
    /// The wall that the rope takes the bear to: its normal, and the time until
    /// the bear is there.
    meets: Option<(Vec3, f32)>,
    /// The time until a bear in the air is on the ground, if that is soon.
    lands: Option<f32>,
    /// The time to the next look for the sign in the air.
    look_in: f32,
    /// The bear flew off a swing, and the time since then.
    leapt: Option<f32>,
    /// The rope pulls in this step.
    tight: bool,
    /// The wall at the feet of a bear that hangs: its normal.
    wall: Option<Vec3>,
    /// The rappel: the feet on that wall, and its tuning values. `None`: the
    /// bear only slides down its rope.
    feet: WallFeet,
    wall_p: Option<WallParams>,
    /// The jog button in this step.
    bounds: bool,
    /// The bear goes over an edge backwards, and hangs on its rope after that.
    /// The normal of the wall there.
    goes_over: Option<Vec3>,
    /// The time since the bear let go or took the rope.
    since: f32,
    /// The bear came off a wall with its rope on it, and hangs to rest. It
    /// takes the wall again after a new push of the stick, or when it has this
    /// much strength again. 0: it does not rest.
    rests: f32,
    /// The bear is at the top of its rope: it can't go up more, so it rests.
    at_top: bool,
    /// The player still holds the push up that took the bear off its rope.
    used_up: bool,
    /// The bear came off the rock tired, and gets its breath back first.
    pants: bool,
    /// It hangs and pants since an earlier step.
    panted: bool,
    /// The bear held a wall in the last step.
    climbed: bool,
    /// How long the bear pulls at the end of its rope, in seconds.
    strain: f32,
    /// The height at which the bear swam, until it is on land or on a rope.
    swam_at: Option<f32>,
    /// The time in the air since the bear last hung on the rope. `None`: it
    /// stood or swam since then.
    off_for: Option<f32>,
    /// The middle of the bear in the last step.
    last: Option<Vec3>,
    /// The last place of the spike in a surface, for the way back.
    spike: Option<Vec3>,
    /// How the drawn rope lies on the rock.
    laid: Laid,
    /// The bear leaves the rope somewhere (`rope_glue/left.rs`).
    left: left::LeftKit,
    node: Option<Gd<BfRope>>,
}

/// The rays, moved out to the ground that the terrain draws.
struct DrawnRock {
    rays: RaySurface,
    terrain: Option<Gd<BfTerrain>>,
}

impl Surface for DrawnRock {
    fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
        let mut hit = self.rays.cast(from, to)?;
        if let Some((over, out)) = self.ground_over(hit.point) {
            hit.point += out * over.max(0.0);
        }
        Some(hit)
    }

    fn grip(&mut self, hit: &Hit) -> f32 {
        self.rays.grip(hit)
    }
}

impl Drawn for DrawnRock {
    fn ground_over(&mut self, at: Vec3) -> Option<(f32, Vec3)> {
        /// Farther from the ground than this, `at` belongs to other rock.
        const NEAR_M: f32 = 1.0;
        /// The distance for the slope of the ground.
        const SIDE_M: f32 = 0.5;
        let terrain = self.terrain.as_ref()?.bind();
        let high = |x: f32, z: f32| terrain.camera_heights_at(x, z, 0.0).y;
        let over = high(at.x, at.z) - at.y;
        let out = Vec3::new(
            high(at.x - SIDE_M, at.z) - high(at.x + SIDE_M, at.z),
            2.0 * SIDE_M,
            high(at.x, at.z - SIDE_M) - high(at.x, at.z + SIDE_M),
        );
        let out = out.normalize_or(Vec3::Y);
        let over = over * out.y;
        if over.abs() > NEAR_M || (over > 0.0 && terrain.in_cave(at.x, at.y, at.z)) {
            return None;
        }
        Some((over, out))
    }
}

/// How hard a bear on the rope hits the rock with the normal `n`. `feet`: its
/// feet are up, and they take the hit.
fn knock_on_rope(v: Vec3, n: Vec3, feet: bool, p: &KnockParams) -> Knock {
    if feet {
        Knock::Scrape
    } else if n.y > 0.7 {
        knock::ground((-v.dot(n)).max(0.0), false, p)
    } else {
        // The legs hang ahead of the body and take a light touch.
        knock::wall(v, n, Reach::Flies, p)
    }
}

/// The arms reach this far past the place where the bear stops below its
/// spike, in meters.
const ARMS_M: f32 = 0.25;

/// The box of the head has its snout and its fur in it. This part of it is solid.
const HEAD_PART: f32 = 0.92;

/// Lays a rope around the head and not through it. `head` takes a ball with the
/// radius 1 to the head. A point on the ball comes into each piece that is in it.
fn around_the_head(way: &[Vector3], head: Transform3D) -> Vec<Vector3> {
    // In front, on the right side of the snout, as the paws hold it.
    let past_face = Vector3::new(-0.35, 0.0, 0.45);
    let back = head.affine_inverse();
    let mut out = Vec::new();
    // Points of the rope in the head go first: one around it takes their place.
    let ends = way.len().saturating_sub(1);
    let way: Vec<Vector3> = way
        .iter()
        .enumerate()
        .filter(|(i, p)| *i == 0 || *i == ends || (back * **p).length() > 1.0)
        .map(|(_, p)| *p)
        .collect();
    for pair in way.windows(2) {
        out.push(pair[0]);
        let (a, b) = (back * pair[0], back * pair[1]);
        let along = b - a;
        let t = (-a.dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0);
        let near = a + along * t;
        if near.length() < 1.0 && (0.02..0.98).contains(&t) {
            let side = near + past_face * (1.0 - near.length());
            // Square to the rope, so the point does not go up or down on it.
            let side = side - along * (side.dot(along) / along.length_squared().max(1e-9));
            if let Some(side) = side.try_normalized() {
                out.push(head * side);
            }
        }
    }
    out.extend(way.last());
    out
}

impl BfBear {
    /// The rope buttons of the keyboard, the mouse and the gamepad. The left
    /// trigger or the right mouse button aims. The right trigger or the left mouse
    /// button throws, and yanks at its release. X or R plants the spike by hand.
    /// Up the rope is Y or E, and down is X or Q.
    pub(super) fn read_rope_input(&mut self, input: &Gd<Input>) -> RopeInput {
        let key = |k: Key| input.is_physical_key_pressed(k);
        let pad = |b: JoyButton| input.is_joy_button_pressed(0, b);
        // A trigger half way does not go on and off.
        let trigger =
            |a: JoyAxis, was: bool| input.get_joy_axis(0, a) > if was { 0.2 } else { 0.35 };
        let planted = matches!(self.rope.rope, Rope::Planted(_));
        let keys = &mut self.rope.pad;
        keys.x_down = pad(JoyButton::X).then(|| keys.x_down.unwrap_or(planted));
        let held = input.get_mouse_mode() == MouseMode::CAPTURED;
        let mouse = |b: MouseButton| held && input.is_mouse_button_pressed(b);
        let left = mouse(MouseButton::LEFT);
        keys.mouse_free = held && (keys.mouse_free || !left);
        keys.aim = trigger(JoyAxis::TRIGGER_LEFT, keys.aim);
        keys.throw = trigger(JoyAxis::TRIGGER_RIGHT, keys.throw);
        RopeInput {
            button: key(Key::R) || keys.x_down == Some(false),
            up: key(Key::E) || pad(JoyButton::Y),
            down: key(Key::Q) || keys.x_down == Some(true),
            aim: keys.aim || mouse(MouseButton::RIGHT),
            throw: keys.throw || (left && keys.mouse_free),
        }
    }

    fn rope_node(&mut self) -> Option<Gd<BfRope>> {
        if let Some(node) = self.rope.node.as_ref().filter(|n| n.is_instance_valid()) {
            return Some(node.clone());
        }
        let node = self
            .base()
            .get_tree()
            .get_first_node_in_group(ROPE_GROUP)?
            .try_cast::<BfRope>()
            .ok()?;
        self.rope.node = Some(node.clone());
        Some(node)
    }

    /// The middle of the bear: the rope holds it there.
    fn middle(&self) -> Vec3 {
        to_glam(self.base().get_global_position()) + Vec3::Y * HALF_HEIGHT
    }

    /// The middle of the bear in this step, also in a tumble.
    pub fn middle_now(&self) -> Vector3 {
        match self.ragdoll.as_ref().and_then(|r| r.torso()) {
            Some(torso) => torso.get_global_position(),
            None => to_godot(self.middle()),
        }
    }

    /// How far the drawn bear is down in the cups of the drawn ground.
    pub fn sinks_by(&self) -> Vector3 {
        if self.ragdoll.is_some() {
            Vector3::ZERO
        } else {
            self.sink
        }
    }

    /// The drawn parts of the bear in this step, each with its mesh.
    pub fn seen_parts(&self) -> Vec<(PartId, Gd<MeshInstance3D>)> {
        if let Some(ragdoll) = &self.ragdoll {
            return ragdoll.seen();
        }
        let Some(model) = &self.model else {
            return Vec::new();
        };
        let model = model.bind();
        PartId::ALL
            .into_iter()
            .filter_map(|id| Some((id, model.part(id)?)))
            .filter(|(_, part)| part.is_visible_in_tree())
            .collect()
    }

    /// The body of the visible bear in this frame: the part of the model, or
    /// the body of the ragdoll.
    pub fn visible_body(&self) -> Transform3D {
        if let Some(mut torso) = self.ragdoll.as_ref().and_then(|r| r.torso()) {
            return torso.get_global_transform_interpolated();
        }
        let part = self
            .model
            .as_ref()
            .and_then(|m| m.bind().part(crate::bear_shape::PartId::Body));
        let mut node = match part {
            Some(part) => part.upcast::<GdNode3D>(),
            None => self.base().clone().upcast::<GdNode3D>(),
        };
        node.get_global_transform_interpolated()
    }

    /// The body of the ragdoll, while the bear tumbles.
    pub fn ragdoll_body(&self) -> Option<Gd<godot::classes::RigidBody3D>> {
        self.ragdoll.as_ref()?.torso()
    }

    /// The way of the rope over the bear in this frame, from a rope that
    /// comes from `from`: through the paws that hold it, to the belly.
    pub fn rope_over_bear(&self, from: Vector3) -> Vec<Vector3> {
        let belly = self.visible_body() * Vector3::new(-0.01, -0.02, 0.082);
        let mut way = Vec::new();
        if let (Some(model), None) = (&self.model, &self.ragdoll) {
            let (paws, k) = model.bind().paws_on_rope();
            let far = from.distance_to(belly).max(0.01);
            for paw in paws {
                let part = (from.distance_to(paw) / far).clamp(0.0, 1.0);
                way.push(from.lerp(belly, part).lerp(paw, k));
            }
        }
        way.push(belly);
        way
    }

    /// The same line of the rope, around the head of the visible bear.
    pub fn rope_past_head(&self, line: Vec<Vector3>) -> Vec<Vector3> {
        let parts = self.seen_parts();
        let Some((_, mut head)) = parts.into_iter().find(|(id, _)| *id == PartId::Head) else {
            return line;
        };
        let shape = head.get_aabb();
        let place = head.get_global_transform_interpolated()
            * Transform3D::new(
                Basis::from_scale(shape.size * (0.5 * HEAD_PART)),
                shape.center(),
            );
        around_the_head(&line, place)
    }

    /// The body part of the visible bear, and the rope that it wears on it.
    pub fn worn_rope(
        &self,
        p: &crate::worn_rope::WornParams,
    ) -> Option<(
        Gd<godot::classes::MeshInstance3D>,
        crate::worn_rope::WornMesh,
    )> {
        let model = self.model.as_ref()?.bind();
        let part = crate::bear_shape::PartId::Body;
        let mesh = crate::worn_rope::worn_mesh(model.skin(part)?, p);
        Some((model.part(part)?, mesh))
    }

    /// Tells if the bear hangs on its rope.
    pub fn hangs_on_rope(&self) -> bool {
        self.rope.rope.hangs()
    }

    /// What the ring of the rope says to the player now: 0 nothing, 1 it holds,
    /// 2 it comes loose, 3 too far, 4 the bear falls too fast to hold on, 5 the
    /// spike is far below a tired climber.
    pub fn sign_says(&self) -> u8 {
        match self.rope.shown.said() {
            None => 0,
            Some(Says::Holds) => 1,
            Some(Says::ComesLoose) => 2,
            Some(Says::TooFar) => 3,
            Some(Says::TooFast) => 4,
            Some(Says::FarBelow) => 5,
        }
    }

    /// Tells if the bear hangs on its rope, or flies from one swing to the
    /// next one. The camera stays at its distance all this time.
    pub fn on_its_rope(&self) -> bool {
        self.rope.off_for.is_some_and(|t| t < NEXT_SWING_S)
    }

    /// The wall that the rope takes the bear to (its normal), and the time until
    /// the bear is there.
    pub fn rope_meets(&self) -> Option<(Vec3, f32)> {
        self.rope.meets
    }

    /// What the camera needs of a bear that hangs, if its switch is on.
    pub fn rope_hang(&self) -> Option<Hang> {
        (self.options.is_on("camera") && self.hangs_on_rope()).then(|| Hang {
            wall: self.rope.wall,
            velocity: to_glam(self.base().get_velocity()),
        })
    }

    /// What the pose of a bear on the rope needs. `None` off the rope.
    fn rope_move(&self) -> Option<RopeMove> {
        let (top, reel) = match &self.rope.rope {
            Rope::Planted(planted) if planted.hanging => (planted.line.pin(), self.rope.reel),
            // The paws go up the rope while the spike still flies.
            Rope::Flying { to, left, grip }
                if self.rope.from_air
                    && (self.rope.real.is_none()
                        || (*left < PAWS_BEFORE_S && *grip != NOTHING)) =>
            {
                (to.point, 0.0)
            }
            _ => return None,
        };
        Some(RopeMove {
            along: (top - self.middle()).normalize_or(Vec3::Y),
            reel,
            velocity: to_glam(self.base().get_velocity()),
            wall: self.rope.wall,
            arms: [self.limbs.has(0), self.limbs.has(1)],
            pants: if self.pants_on_rope() {
                1.0 - 0.6 * self.stamina / self.rope.p.pants_until.max(0.01)
            } else {
                0.0
            },
            rappels: self.rope.wall_p.is_some()
                && self.rope.wall.is_some()
                && self.limbs.legs() > 0
                && reel <= 0.05,
            bounds: self.rope.feet.is_bounding(),
        })
    }

    /// Tells if the bear hangs on its rope to get its breath back. It does not
    /// go up or take the rock until then.
    pub(super) fn pants_on_rope(&self) -> bool {
        self.rope.pants && self.rope.rope.hangs()
    }

    fn rope_place(&self) -> Place {
        match self.mode {
            Mode::Climb(_) | Mode::Mantle { .. } => Place::Wall,
            _ if self.rope.rope.hangs() => Place::Rope,
            _ if self.diving => Place::UnderWater,
            _ if self.swimming => Place::Water,
            Mode::Walk if self.base().is_on_floor() => Place::Ground,
            _ => Place::Air,
        }
    }

    /// The start of a step: the buttons of the rope. Gives the press of the
    /// jump button back if the rope did not use it: a jump press in the air
    /// takes the rope.
    pub(super) fn rope_buttons(&mut self, delta: f32, input: RopeInput, jump: bool) -> bool {
        self.rope.bounds = self.jog_down;
        if let Some(node) = self.rope_node() {
            let node = node.bind();
            self.rope.can_throw = node.can_throw();
            let style = Style::of(i32::from(self.options.get("throw")));
            self.rope.real = node.throw_params(style);
            self.rope.wall_p = self.options.is_on("rappel").then(|| node.wall_params());
            self.rope.p = RopeParams {
                gravity: self.fall_acceleration,
                max_slope: self.max_slope_degrees.to_radians(),
                hand_reach: RADIUS + self.climb_reach.max(0.02) + 0.1,
                ..node.params()
            };
        }
        let can = rope_profile(self.limbs);
        if let Some(real) = &self.rope.real {
            let p = &mut self.rope.p;
            p.throw_speed = real.throw_speed;
            p.return_speed = real.back_speed;
            p.yank = real.yank * slow_part(self.limbs.arms());
            p.spare = real.spare;
        }
        if !self.options.is_on("give") {
            self.rope.p.stiff = 0.0;
        }
        if !self.options.is_on("slip") {
            self.rope.p.bend_friction = 0.0;
        }
        if !matches!(self.mode, Mode::Mantle { .. }) {
            self.rope.goes_over = None;
        }
        let p = self.rope.p;
        let was_down = std::mem::replace(&mut self.rope.button_was_down, input.button);
        self.rope.since += delta;
        self.rope.wants = f32::from(input.up) - f32::from(input.down);
        let hurries = self.jog_down && self.options.is_on("hurry");
        let mut wanted = match self.rope.wants {
            w if w > 0.0 => p.up_speed * can.up_part * if hurries { p.hurry_up } else { 1.0 },
            // At a wall, the bounds of `rope_wall.rs` are the fast way down.
            w if w < 0.0 && hurries && self.rope.wall.is_none() => -p.hurry_down * can.down_part,
            w if w < 0.0 => -p.down_speed * can.down_part,
            _ => 0.0,
        };
        if wanted > 0.0 && (self.exhausted || self.stamina <= 0.0 || self.pants_on_rope()) {
            wanted = 0.0;
        }
        let step = p.reel_accel * delta;
        self.rope.reel += (wanted - self.rope.reel).clamp(-step, step);
        if self.rope.wants != 0.0 {
            self.rope.low = self.rope.wants < 0.0;
        }
        if self.mode == Mode::Tumble {
            self.rope.pressed = false;
            self.rope.replant = false;
            self.rope.sign = None;
            self.rope.shown.lands();
            self.rope.shown.step(None, false, delta);
            self.rope.hands.stop();
            self.rope.yanks = None;
            // A trigger that the player lets go of in a tumble counts after it.
            self.rope
                .trigger
                .step(input.throw, Spike::OnItsWay, self.options.is_on("release"));
            self.rope.meets = self.met_wall(delta);
            self.rope.left = left::LeftKit::default();
            return jump;
        }

        // A restart or a dev tool put the bear at a new place.
        let body = self.middle();
        if self
            .rope
            .last
            .is_some_and(|l| l.distance(body) > TELEPORT_M)
        {
            self.rope.rope = Rope::Coiled;
            self.rope.yanks = None;
            self.rope.cord = None;
            self.rope.leapt = None;
            self.rope.goes_over = None;
            self.rope.feet.leave();
            self.rope.tight = false;
            self.rope.last = None;
        }

        let place = self.rope_place();
        self.rope.lands = self.time_to_land(place);
        self.rope.meets = self.wall_to_meet(delta);
        self.left_buttons(delta, input, place);
        let stays = self.rope_stays();
        let mut aiming = false;
        if stays {
            self.rope.pressed = false;
        } else if input.button && !was_down {
            self.rope.held = 0.0;
            self.rope.pressed = true;
            // A quick throw and a pull back do not wait for the release.
            match button(&self.rope.rope, place, false, &can) {
                // The bear yanks already: this press is for the next throw.
                _ if self.rope.yanks.is_some() => {
                    if let Some(real) = &self.rope.real {
                        self.rope.hands.press(real);
                    }
                    self.rope.pressed = false;
                }
                Act::Nothing if self.rope.real.is_some() => {
                    if let (Rope::Returning { .. }, Some(real)) = (&self.rope.rope, &self.rope.real)
                    {
                        self.rope.hands.press(real);
                    }
                    self.rope.pressed = false;
                }
                Act::Nothing => {
                    self.rope.again = matches!(self.rope.rope, Rope::Returning { .. });
                    self.rope.pressed = false;
                }
                Act::Plant => {}
                act => {
                    self.rope.pressed = false;
                    self.rope_act(act, place, false, &can);
                }
            }
        } else if self.rope.pressed {
            self.rope.held += delta;
            let aims = self.rope.held >= p.hold_to_aim;
            if aims && self.rope.can_throw {
                aiming = true;
                self.rope.sign = Some(self.sign_of_throw(place, true, &can));
            }
            if !input.button {
                self.rope.pressed = false;
                let act = button(&self.rope.rope, place, aims, &can);
                self.rope_act(act, place, true, &can);
                aiming = false;
            }
        }
        self.rope.aims = input.aim;
        if input.aim && !aiming && !stays && self.rope.can_throw && can.can_plant {
            aiming = true;
            self.rope.sign = Some(self.sign_of_throw(place, true, &can));
        }
        if !aiming {
            self.sign_in_the_air(delta, place, &can);
        }
        let waits = aiming || self.rope.hands.now().is_some();
        self.rope.shown.step(self.rope.sign, waits, delta);

        self.trigger_step(input, place, &can);
        self.hands_step(delta, place, &can);
        if self.rope.replant && self.rope.rope == Rope::Coiled && self.rope.hands.now().is_none() {
            self.rope.replant = false;
            if place == Place::Wall {
                self.event("rope_replant");
                self.rope_act(Act::Plant, place, false, &can);
            }
        }

        // The player pulls at the rope: the bear takes it and hangs. From a
        // wall, it goes on up the rope. From the ground, it leaps into it.
        if place == Place::Ground && self.rope.wants < 0.0 && self.go_over_edge() {
            return false;
        }
        let in_air = place == Place::Air && self.air_time > self.coyote_time;
        // The push that took the bear off its rope, onto the rock or the top, is
        // used up. If not, it goes back and forth between the two.
        self.rope.used_up &= self.rope.wants > 0.0;
        let pulls = self.rope.wants > 0.0 && can.up_part > 0.0 && !self.rope.used_up;
        let free = !matches!(self.mode, Mode::Mantle { .. });
        // Down a rope that the bear left: also from a slide beside it, or from a wall.
        let down = self.rope.wants < 0.0 && matches!(place, Place::Air | Place::Wall);
        let down = down && self.rope_lies();
        if (pulls || down || (jump && in_air)) && free && self.take_rope(place) {
            return false;
        }
        jump
    }

    /// What the right trigger does now.
    fn trigger_step(&mut self, input: RopeInput, place: Place, can: &RopeProfile) {
        let spike = match (&self.rope.rope, self.rope.hands.now()) {
            _ if self.rope_stays() => Spike::Away,
            (Rope::Flying { .. }, _) | (_, Some((Winds, ..))) => Spike::OnItsWay,
            (Rope::Planted(_), _) if self.rope.yanks.is_none() => Spike::Holds,
            (Rope::Coiled, None) => Spike::InPaw,
            _ => Spike::Back,
        };
        let toggles = self.options.is_on("release");
        match self.rope.trigger.step(input.throw, spike, toggles) {
            Does::Nothing => {}
            Does::Throw => {
                let act = match button(&self.rope.rope, place, true, can) {
                    Act::Throw => Act::Throw,
                    _ => Act::Nothing,
                };
                self.rope_act(act, place, input.aim, can);
            }
            // On the ground, the bear winds up for a whole throw when it has the
            // spike again.
            Does::Waits => {
                if let (Place::Air | Place::Water, Some(real)) = (place, &self.rope.real) {
                    self.rope.hands.press(real);
                }
            }
            Does::Forget => self.rope.hands.forget(),
            Does::Yank => self.rope_act(Act::PullBack, place, false, can),
        }
    }

    /// The bear takes the planted rope and hangs on it. From the ground, it
    /// leaps into it. Gives false if the spike is not above it.
    fn take_rope(&mut self, place: Place) -> bool {
        let body = self.middle();
        if self.rope_lies() && !self.take_left(left::AT_ROPE_M, true) {
            return false;
        }
        let takes = match &mut self.rope.rope {
            Rope::Planted(planted) => planted.grab(body),
            _ => false,
        };
        if !takes {
            return false;
        }
        if let Mode::Climb(_) = self.mode {
            self.let_go(Vector3::ZERO);
        }
        self.mode = Mode::Walk;
        self.swimming = false;
        if place == Place::Ground {
            let up = jump_speed(self.rope.p.leap_height, self.fall_acceleration);
            let mut v = self.base().get_velocity();
            v.y = v.y.max(up);
            self.base_mut().set_velocity(v);
        }
        self.start_swing();
        self.event("rope_take");
        true
    }

    /// Down the rope, for a bear that stands at an edge with its spike planted: it
    /// turns around and goes over the edge backwards. Gives false if there is no
    /// edge here.
    fn go_over_edge(&mut self) -> bool {
        let Some(p) = self.rope.wall_p.filter(|_| self.options.is_on("edge")) else {
            return false;
        };
        let feet = to_glam(self.base().get_global_position());
        let body = self.middle();
        let lies = self.rope_lies();
        let Rope::Planted(planted) = &self.rope.rope else {
            return false;
        };
        let pin = planted.line.pin();
        // A rope that the bear left here: it takes it at the edge.
        let near = planted.left.as_ref().filter(|_| lies);
        let at_it = near.is_some_and(|left| left.near(body).far <= left::AT_ROPE_M);
        let out = if lies {
            planted.hit.point.distance(body)
        } else {
            planted.line.out()
        };
        let left = self.rope.p.length - out;
        // It needs both feet of rope, a paw for it, and a leg for the wall.
        if !(planted.on_bear || at_it)
            || left < 1.0
            || self.limbs.arms() == 0
            || self.limbs.legs() == 0
        {
            return false;
        }
        let wish = Vec3::new(self.last_wish.x, 0.0, self.last_wish.y);
        let facing = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        // Away from the spike is the way that the rope goes over the edge.
        let away = Vec3::new(feet.x - pin.x, 0.0, feet.z - pin.z);
        let away = if away.length() > 0.15 {
            away
        } else {
            Vec3::ZERO
        };
        let side = facing.cross(Vec3::Y);
        let slope = self.max_slope_degrees.to_radians();
        let Some(over) = self.surface().and_then(|mut s| {
            let ways = [wish, facing, away, side, -side, -facing];
            find_edge(&mut s, feet, ways, slope, &p)
        }) else {
            return false;
        };
        if lies && !self.take_left(left::AT_ROPE_M, false) {
            return false;
        }
        self.event("rope_over_edge");
        self.rope.goes_over = Some(over.wall);
        let to = over.to - Vec3::Y * HALF_HEIGHT;
        // Out over the edge first, then down.
        let far = (over.to - feet).length();
        let seconds = p.over_seconds * (far / 0.75).clamp(1.0, 1.6);
        let start = over.out * (1.1 * far / seconds) + Vec3::Y * (0.25 / seconds);
        self.start_mantle(to_godot(to), start, seconds);
        self.mantle_path.end = Vec3::NEG_Y * self.rope.p.down_speed * 0.6;
        self.mantle_path = self.mantle_path.around(-AROUND_THE_EDGE);
        self.rope.used_up = false;
        true
    }

    /// The way over an edge is done: the bear hangs at the wall below it.
    pub(super) fn hangs_over_edge(&mut self) {
        let Some(wall) = self.rope.goes_over.take() else {
            return;
        };
        let body = self.middle();
        if let Rope::Planted(planted) = &mut self.rope.rope {
            if planted.on_bear {
                planted.line.follow(body, &self.rope.p);
                planted.hanging = true;
                self.rope.wall = Some(wall);
                self.start_swing();
                self.rope.low = true;
                self.rope.reel = -0.6 * self.rope.p.down_speed;
                self.yaw = (-wall.x).atan2(-wall.z);
                self.event("rope_lowered");
            }
        }
    }

    /// The wall that a bear turns to on its way over an edge.
    pub(super) fn goes_over_edge(&self) -> Option<Vec3> {
        self.rope.goes_over
    }

    /// The bear hangs on the rope now: a new swing.
    fn start_swing(&mut self) {
        self.rope.low = false;
        let free = match &self.rope.rope {
            Rope::Planted(planted) => planted.line.free(),
            _ => 0.0,
        };
        self.rope.skim = free * self.rope.p.skim_part;
        // The swing comes before a wall that is right there.
        self.regrab_left = self.regrab_left.max(0.35);
        self.push_time = 0.0;
    }

    /// A rope that stays, for the debug text: where the bear would take it.
    pub(super) fn left_text(&self) -> String {
        match &self.rope.rope {
            Rope::Planted(planted) if self.rope_lies() => {
                let body = self.middle();
                let Some(left) = &planted.left else {
                    return String::new();
                };
                let at = left.hold_at(body, 2.0).unwrap_or_else(|| left.near(body));
                let to = at.at - body;
                let up = planted.hit.point.y - body.y;
                format!(
                    "   rope left: {:.2} m away {to:.2}, spike {up:.1} m up",
                    at.far
                )
            }
            _ => String::new(),
        }
    }

    /// The rope for the debug text.
    pub(super) fn rope_text(&self) -> String {
        match &self.rope.rope {
            Rope::Planted(planted) => format!(
                "rope {:.2} of {:.2} m{}{}",
                planted.line.pin().distance(self.middle()),
                planted.line.free(),
                if self.rope.tight { " tight" } else { "" },
                if self.rope.wall.is_some() {
                    " wall"
                } else {
                    ""
                },
            ),
            _ => "no rope".into(),
        }
    }

    /// Does what the rope button does now. `aimed`: the player looked for a
    /// place.
    fn rope_act(&mut self, act: Act, place: Place, aimed: bool, can: &RopeProfile) {
        let p = self.rope.p;
        let body = self.middle();
        match act {
            Act::Nothing => {}
            Act::PullBack => {
                let far = match &self.rope.rope {
                    Rope::Planted(planted) => planted.left_behind(body),
                    _ => 0.0,
                };
                self.rope.replant = place == Place::Wall
                    && can.can_plant
                    && p.replant_far > 0.0
                    && far >= p.replant_far;
                let heaves = self.rope.real.is_some_and(|real| real.heave > 0.0);
                if heaves && self.rope.rope.hangs() && can.can_plant {
                    // It hangs on until the spike is out (`hang`).
                    self.rope.yanks = Some(p.yank);
                    self.event("rope_yank");
                    return;
                }
                self.rope_back();
            }
            Act::Throw => {
                if !self.rope.can_throw {
                    return;
                }
                if let Some(real) = self.rope.real {
                    let slow = slow_part(self.limbs.arms());
                    let falls = place == Place::Air && self.falls_fast();
                    let lands = self.rope.lands;
                    self.rope.stood = place == Place::Ground;
                    if self.rope.hands.throw(aimed, falls, lands, &real, slow) {
                        let wait = self.time_to_throw();
                        let at = self.rope_target(place, aimed, can, wait);
                        self.rope.throws_at = at.map(|hit| hit.point);
                        self.choose_arm();
                    }
                    return;
                }
                let Some(hit) = self.rope_target(place, aimed, can, 0.0) else {
                    self.event("rope_no_target");
                    return;
                };
                let Some(mut surface) = self.surface() else {
                    return;
                };
                let grip = surface.grip(&hit);
                self.rope.rope.throw(hit, grip, body, &p);
                self.rope.from_air = place == Place::Air;
                self.event(&format!("rope_throw:{:.1}m", hit.point.distance(body)));
            }
            Act::Plant if self.rope.hands.now().is_some() => {}
            Act::Plant => {
                let Some(mut surface) = self.surface() else {
                    return;
                };
                let hit = match self.mode {
                    Mode::Climb(climb) => {
                        let (_, up) = wall_axes(climb.normal);
                        let paws = body + up * 0.12;
                        surface.cast(paws, paws - climb.normal * p.hand_reach)
                    }
                    _ => {
                        let facing = Vec2::new(self.yaw.sin(), self.yaw.cos());
                        ground_place(&mut surface, body, facing, HALF_HEIGHT, &p)
                    }
                };
                let Some(hit) = hit else {
                    self.event("rope_no_place");
                    return;
                };
                let grip = surface.grip(&hit);
                let event = self.rope.rope.plant(hit, grip, body, &p);
                // Ground that does not hold gives the spike back from here.
                self.rope.way_back = vec![hit.point];
                self.rope_event(event, 2.0);
            }
        }
    }

    /// The spike comes out and comes back. A bear that hangs flies on.
    fn rope_back(&mut self) {
        if self.rope.rope.hangs() {
            self.regrab_left = self.regrab_time * 0.5;
        }
        if let Rope::Planted(planted) = &self.rope.rope {
            self.rope.way_back = planted.line.pins().collect();
        }
        self.rope.rope.pull_back(&self.rope.p.clone());
        self.event("rope_pull_back");
    }

    fn falls_fast(&self) -> bool {
        self.base().get_velocity().y < -FALLS_FAST
    }

    /// The gravity on a bear in the air while it throws the spike or hauls it
    /// in. `None`: it falls as always.
    pub(super) fn throw_gravity(&self) -> Option<f32> {
        let gravity = self.rope.real?.gravity;
        let busy = !matches!(self.rope.rope, Rope::Planted(_))
            && (self.rope.rope != Rope::Coiled || self.rope.hands.now().is_some());
        (gravity > 0.0 && busy).then_some(gravity)
    }

    /// The time from a press now to the moment that the spike leaves the paw.
    fn time_to_throw(&self) -> f32 {
        let Some(real) = &self.rope.real else {
            return 0.0;
        };
        let slow = slow_part(self.limbs.arms());
        let chain = real.chain_wind_up * slow;
        match (&self.rope.rope, self.rope.hands.now()) {
            (Rope::Returning { left }, _) => left + real.catch * slow + chain,
            (Rope::Planted(planted), _) if self.rope.yanks.is_some() => {
                let back = planted.line.out() / real.back_speed.max(1.0);
                self.rope.yanks.unwrap_or(0.0) + back + real.catch * slow + chain
            }
            (_, Some((Winds, part, time, _))) => {
                let falls = self.rope_place() == Place::Air && self.falls_fast();
                let hurry = self.rope.hands.hurry(falls, self.rope.lands, real, slow);
                (1.0 - part) * time / hurry
            }
            (_, Some((_, part, time, _))) => (1.0 - part) * time + chain,
            _ => {
                let falls = self.rope_place() == Place::Air && self.falls_fast();
                real.winds_up(false, falls, self.rope.lands, slow)
            }
        }
    }

    /// The wall that the bear met, for a moment after that.
    fn met_wall(&self, delta: f32) -> Option<(Vec3, f32)> {
        self.rope
            .meets
            .map(|(n, t)| (n, t - delta))
            .filter(|(_, t)| *t > -0.5)
    }

    /// The wall that a swing ends at, for the camera. It knows the wall when the
    /// spike flies there, and then from the way of the bear.
    fn wall_to_meet(&mut self, delta: f32) -> Option<(Vec3, f32)> {
        const STEEP_Y: f32 = 0.6;
        const AHEAD_S: f32 = 0.7;
        // After the catch, a bear is at the rock of its spike in about this time.
        const PULLS_IN_S: f32 = 0.35;
        let old = self.met_wall(delta);
        let body = self.middle();
        match &self.rope.rope {
            Rope::Flying { to, left, .. } if self.rope.from_air => {
                let n = to.normal;
                (to.id != 0 && n.y.abs() < STEEP_Y).then_some((n, left + PULLS_IN_S))
            }
            rope if rope.hangs() && self.rope.wall.is_none() => {
                let v = to_glam(self.base().get_velocity());
                if v.x.hypot(v.z) < 2.0 {
                    return old;
                }
                let hit = self.surface()?.cast(body, body + v * AHEAD_S);
                match hit {
                    Some(hit) if hit.normal.y.abs() < STEEP_Y => {
                        Some((hit.normal, hit.point.distance(body) / v.length()))
                    }
                    _ => old,
                }
            }
            Rope::Planted(_) => old,
            _ => None,
        }
    }

    /// The time until the feet of a bear in the air are on the ground, if that is
    /// sooner than a whole wind-up. It looks along the way of the fall.
    fn time_to_land(&mut self, place: Place) -> Option<f32> {
        const PIECE_S: f32 = 0.15;
        let real = self.rope.real?;
        let winds = !matches!(self.rope.rope, Rope::Planted(_)) || self.rope.yanks.is_some();
        if !winds || !self.rope.can_throw {
            return None;
        }
        let flight = self.throw_flight(place, 0.0)?;
        let most = real.wind_up * slow_part(self.limbs.arms()) + PIECE_S;
        let feet = |t: f32| flight.later(t).from - Vec3::Y * HALF_HEIGHT;
        let mut surface = self.surface()?;
        let mut t = 0.0;
        let mut from = feet(0.0) + Vec3::Y * 0.05;
        while t < most {
            let to = feet(t + PIECE_S);
            if let Some(hit) = surface.cast(from, to) {
                let part = hit.point.distance(from) / to.distance(from).max(1e-3);
                return Some(t + PIECE_S * part.min(1.0));
            }
            from = to;
            t += PIECE_S;
        }
        None
    }

    /// The way of a bear in the air from the moment that the spike leaves its
    /// paw, in `wait` seconds.
    fn throw_flight(&mut self, place: Place, wait: f32) -> Option<Flight> {
        let real = self.rope.real?;
        if place != Place::Air {
            return None;
        }
        let body = self.middle();
        let now = Flight {
            from: body,
            velocity: to_glam(self.base().get_velocity()),
            gravity: if real.gravity > 0.0 {
                real.gravity
            } else {
                self.fall_acceleration * self.fall_gravity_factor.max(1.0)
            },
            fastest: self.max_fall_speed,
            length: self.rope.p.length + real.spare,
            speed: real.throw_speed,
        };
        let then = now.later(wait);
        let free = self.surface()?.cast(body, then.from).is_none();
        Some(if free { then } else { now })
    }

    /// Finds the place that a throw goes to that leaves the paw in `wait`
    /// seconds. A player who aims decides. A quick throw in the air goes up
    /// over the way of the bear, if the look finds no place that is above it.
    fn rope_target(
        &mut self,
        place: Place,
        aimed: bool,
        can: &RopeProfile,
        wait: f32,
    ) -> Option<Hit> {
        let flight = self.throw_flight(place, wait);
        self.rope_target_in(flight, place, aimed, can)
    }

    fn rope_target_in(
        &mut self,
        flight: Option<Flight>,
        place: Place,
        aimed: bool,
        can: &RopeProfile,
    ) -> Option<Hit> {
        let mut surface = self.surface()?;
        let reach = self.rope.real.map_or(f32::INFINITY, |real| real.reach);
        match flight {
            Some(flight) => {
                let range = flight.length.min(reach) * can.throw_part;
                let mut rock = InReach {
                    rock: &mut surface,
                    flight,
                };
                self.find_rock(&mut rock, place, aimed, flight.from, range, Some(flight))
            }
            None => {
                let range = throw_range(place, can, &self.rope.p).min(reach * can.throw_part);
                self.find_rock(&mut surface, place, aimed, self.middle(), range, None)
            }
        }
    }

    /// The way that the player looks: from the camera to the bear.
    fn look_way(&self) -> Vec3 {
        let (yaw, pitch) = self
            .base()
            .get_tree()
            .get_first_node_in_group(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast::<crate::follow_camera::BfFollowCamera>().ok())
            .map(|c| c.bind().aim())
            .unwrap_or((self.yaw + std::f32::consts::PI, 0.0));
        -Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        )
    }

    /// The way of a quick throw over the ground.
    fn throw_way(&self, look: Vec3) -> Vec2 {
        let v = self.base().get_velocity();
        if v.x.hypot(v.z) > 1.0 {
            Vec2::new(v.x, v.z)
        } else if self.last_wish != Vector2::ZERO {
            Vec2::new(self.last_wish.x, self.last_wish.y)
        } else {
            Vec2::new(look.x, look.z)
        }
    }

    fn find_rock(
        &self,
        surface: &mut impl Surface,
        place: Place,
        aimed: bool,
        body: Vec3,
        range: f32,
        flight: Option<Flight>,
    ) -> Option<Hit> {
        let p = self.rope.p;
        if range <= p.shortest {
            return None;
        }
        let look = self.look_way();
        if aimed {
            return find_target(surface, body, look, range, &p);
        }
        let way = match self.mode {
            // Along the wall that it holds, the rock is above it.
            Mode::Climb(climb) => -Vec2::new(climb.normal.x, climb.normal.z),
            _ => self.throw_way(look),
        };
        let from = Thrower {
            body,
            way,
            look,
            range,
            flight,
        };
        best_target(surface, &from, &p)
            .or_else(|| {
                // A bear that floats means the shore, not the ground below.
                (place == Place::Water)
                    .then(|| shore_target(surface, body, way, range, &p))
                    .flatten()
            })
            .or_else(|| find_target(surface, body, look, range, &p))
            // Nothing is over the bear: the ground some steps ahead.
            .or_else(|| {
                let ahead = Vec3::new(way.x, -0.06, way.y);
                (place == Place::Ground)
                    .then(|| find_target(surface, body, ahead, range, &p))
                    .flatten()
            })
    }

    /// What a throw does that the player starts now.
    fn sign_of_throw(&mut self, place: Place, aimed: bool, can: &RopeProfile) -> Sign {
        let wait = self.time_to_throw();
        let flight = self.throw_flight(place, wait);
        if let Some(hit) = self.rope_target_in(flight, place, aimed, can) {
            let grip = self.surface().map_or(1.0, |mut s| s.grip(&hit));
            let pull = flight.map_or(0.0, |flight| flight.pull(hit.point));
            return Sign {
                at: hit.point,
                normal: hit.normal,
                says: match hold_of(grip, &self.rope.p) {
                    _ if pull + EARLY_MS >= self.rope.p.grip_speed => Says::TooFast,
                    Hold::Firm => Says::Holds,
                    _ => Says::ComesLoose,
                },
                lies: aimed,
            };
        }
        // The rock behind the reach, or the sky.
        let look = self.look_way();
        let way = if aimed || look.y > 0.35 {
            look
        } else {
            swing_aim(self.throw_way(look), &self.rope.p)
        };
        let body = self.middle();
        let to = body + way * TOO_FAR_M;
        let rock = self.surface().and_then(|mut s| s.cast(body, to));
        Sign {
            at: rock.map_or(to, |hit| hit.point),
            normal: -way,
            says: Says::TooFar,
            lies: false,
        }
    }

    /// A bear in the air that can throw shows what a press does. In a hop over
    /// the ground, where it lands at once, it shows only a place in reach.
    fn sign_in_the_air(&mut self, delta: f32, place: Place, can: &RopeProfile) {
        let free = matches!(self.rope.rope, Rope::Coiled | Rope::Returning { .. });
        let flies = place == Place::Air && self.mode == Mode::Walk && self.rope.swam_at.is_none();
        if !(free && flies && self.rope.can_throw && can.can_plant) {
            self.rope.sign = self.sign_on_a_wall(place);
            self.rope.look_in = 0.0;
            self.rope.shown.lands();
            return;
        }
        // A small hop shows nothing.
        let throws = self.rope.pressed || self.rope.hands.now().is_some();
        let up = self.base().get_velocity().y;
        let at_once = throws || self.rope.off_for.is_some();
        if !self.rope.shown.flies(up, at_once, delta) {
            self.rope.sign = None;
            self.rope.look_in = 0.0;
            return;
        }
        self.rope.look_in -= delta;
        if self.rope.look_in > 0.0 {
            return;
        }
        self.rope.look_in = LOOK_AGAIN_S;
        let body = self.middle();
        let lands = self
            .surface()
            .is_some_and(|mut s| s.cast(body, body - Vec3::Y * LANDS_M).is_some());
        let sign = self.sign_of_throw(place, false, can);
        self.rope.sign = (!lands || sign.says != Says::TooFar).then_some(sign);
    }

    /// A climber that gets tired sees that its spike is far below: a rest is a
    /// long fall now, and a press of the button takes the spike along.
    fn sign_on_a_wall(&mut self, place: Place) -> Option<Sign> {
        let Rope::Planted(planted) = &self.rope.rope else {
            return None;
        };
        let shows = self
            .rope
            .sign
            .is_some_and(|sign| sign.says == Says::FarBelow);
        let below = planted.below(self.middle());
        let sign = Sign {
            at: planted.hit.point,
            normal: planted.hit.normal,
            says: Says::FarBelow,
            lies: false,
        };
        let warns = place == Place::Wall && far_below(below, self.stamina, shows);
        if warns && !shows {
            self.event("rope_far_below");
        }
        warns.then_some(sign)
    }

    /// Tells the recorder and the look what the rope did.
    fn rope_event(&mut self, event: RopeEvent, pull: f32) {
        let name = match event {
            RopeEvent::Planted => "rope_plant",
            RopeEvent::DidNotHold => "rope_no_hold",
            RopeEvent::Missed => "rope_miss",
            RopeEvent::Caught => "rope_catch",
            RopeEvent::CameLoose => "rope_loose",
            RopeEvent::Back => "rope_home",
        };
        self.event(name);
        if let Some(mut node) = self.rope_node() {
            node.bind_mut().shake(pull);
        }
    }

    /// The velocity of a bear that walks or swims with the rope on it: it
    /// stops at the end of the rope. In the water, the player can pull the
    /// bear to the spike.
    pub(super) fn rope_tether(&self, velocity: Vector3, delta: f32) -> Vector3 {
        let Rope::Planted(planted) = &self.rope.rope else {
            return velocity;
        };
        if !planted.on_bear {
            return velocity;
        }
        let body = self.middle();
        let mut v = to_glam(velocity);
        if self.swimming && self.rope.reel > 0.0 {
            let along = (planted.line.pin() - body).normalize_or_zero();
            let more = (self.rope.reel - v.dot(along)).max(0.0);
            v += along * more;
        }
        to_godot(planted.line.tether(body, v, delta, &self.rope.p))
    }

    /// One step of a bear that hangs on the rope.
    pub(super) fn hang(
        &mut self,
        delta: f32,
        wish: Vector2,
        jog: bool,
        jump_pressed: bool,
        let_go_pressed: bool,
    ) {
        // Deep water carries the bear, but a bear that goes up the rope
        // comes out of it.
        if self.rope.reel <= 0.0 && self.update_water() {
            self.set_hanging(false);
            self.swim(delta, wish, jog);
            return;
        }
        let p = self.rope.p;
        let can = rope_profile(self.limbs);
        let gravity = self.fall_acceleration;
        let mut velocity = to_glam(self.base().get_velocity());

        if let_go_pressed {
            self.event("rope_let_go");
            self.rope_falls();
            self.leave_rope(velocity);
            self.walk(delta, wish, jog, false);
            return;
        }
        if let Some(left) = &mut self.rope.yanks {
            *left -= delta;
            if *left <= 0.0 {
                // The spike is out: the bear flies on with what it has.
                self.rope.yanks = None;
                self.rope.p.yank = 0.0;
                self.rope_back();
                self.leave_rope(velocity);
                self.walk(delta, wish, jog, false);
                return;
            }
        }
        if jump_pressed {
            if let Some(normal) = self.rope.wall {
                // Off the wall, but still on the rope.
                let out = Vec3::new(normal.x, 0.0, normal.z).normalize_or(normal);
                velocity += out * (p.kick_speed - velocity.dot(out)).max(0.0);
                self.regrab_left = self.regrab_time;
                self.event("rope_kick");
            } else {
                velocity.y = velocity.y.max(0.0) + jump_speed(p.leap_height, gravity);
                self.event("rope_leap");
                if self.rope_stays() {
                    self.rope_falls();
                } else {
                    self.rope_back();
                }
                self.leave_rope(velocity);
                self.walk(delta, wish, jog, false);
                return;
            }
        }

        let body = self.middle();
        let mut rope = std::mem::take(&mut self.rope.rope);
        let Rope::Planted(planted) = &mut rope else {
            self.rope.rope = rope;
            return;
        };
        let lift = match self.surface() {
            Some(mut surface) if !self.rope.low && self.options.is_on("lift") => {
                let skim = if self.rope.skim > 0.0 {
                    planted.line.skim(&mut surface, body, velocity, &p)
                } else {
                    0.0
                };
                self.rope.skim -= skim * delta;
                planted.line.lift(&mut surface, &p).max(skim)
            }
            _ => 0.0,
        };
        // The spare rope of a late catch comes in again.
        let spare = planted.line.out() > p.length + 0.01 && !self.rope.low;
        let lift = lift.max(if spare { 0.5 * p.lift_speed } else { 0.0 });
        let step = p.lift_speed * 6.0 * delta;
        self.rope.lift += (lift - self.rope.lift).clamp(-step, step);
        let reel = if self.rope.reel < 0.0 {
            self.rope.reel
        } else {
            self.rope.reel.max(self.rope.lift)
        };
        // The yank pulls the bear up, too.
        let reel = match (self.rope.yanks, self.rope.real) {
            (Some(_), Some(real)) => reel.max(real.heave),
            _ => reel,
        };
        let up = (planted.line.pin() - body).normalize_or(Vec3::Y);
        // The feet on the wall.
        let mut legs = Vec3::ZERO;
        let rappels = self.rope.wall_p.filter(|_| self.limbs.legs() > 0);
        if let (Some(w), Some(mut surface)) = (rappels, self.surface()) {
            let ahead = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
            // A fast swing hits the wall as before.
            let rock = (velocity.length() < 4.5 || self.rope.feet.is_bounding())
                .then(|| find_wall(&mut surface, body, self.rope.wall, ahead, &w))
                .flatten();
            let stick = Vec2::new(wish.x, wish.y);
            let down = self.rope.reel < 0.0 && self.rope.wants < 0.0;
            let goes_down = down && planted.line.out() < p.length - 0.05;
            let was = self.rope.feet.is_bounding();
            let bounds = self.rope.bounds && goes_down;
            let s = self
                .rope
                .feet
                .step(rock, velocity, stick, goes_down, bounds, delta, &w);
            legs = s.push;
            if rock.is_none() {
                legs += self
                    .rope
                    .wall
                    .map_or(Vec3::ZERO, |n| self.rope.feet.comes_back(n, &w));
            }
            velocity += s.kick;
            if let Some(runs) = s.runs {
                let fast = 14.0 * delta;
                self.rope.reel += (-runs * can.down_part - self.rope.reel).clamp(-fast, fast);
            }
            if s.kick != Vec3::ZERO && !was {
                self.regrab_left = self.regrab_left.max(0.3);
                self.event("rope_bound");
            }
            if s.lands {
                self.event("rope_bound_lands");
            }
            if let Some((n, _)) = rock {
                self.rope.wall = Some(n);
            }
        }
        let reel = if self.rope.reel < 0.0 {
            self.rope.reel
        } else {
            reel
        };
        // In the free air, the bear stops a little below its spike.
        let at_top = self.rope.wall.is_none() && planted.line.free() <= p.close;
        let reel = if reel > 0.0 && (at_top || self.roof_above(up)) {
            0.0
        } else {
            reel
        };
        self.rope.at_top = reel <= 0.0 || planted.line.free() <= p.shortest + 0.02;
        let mut push = Vec3::new(wish.x, 0.0, wish.y) * (p.push * can.push_part * up.y.max(0.0));
        push += to_glam(self.wind) * 1.5;
        push += to_glam(self.fall_push(delta, to_godot(velocity))) / delta.max(1e-4);
        // Feet on the wall step, and do not swing.
        if legs != Vec3::ZERO {
            if let Some(n) = self.rope.wall {
                let out = (wish.x * n.x + wish.y * n.z).max(0.0);
                push = Vec3::new(n.x, 0.0, n.z) * (out * p.push) + to_glam(self.wind) * 1.5;
            }
            push += legs;
        }
        let s = planted.line.swing(body, velocity, reel, push, delta, &p);
        self.rope.tight = s.tight;
        // A slide counts steep rock as a floor. A bear that hangs does not.
        let floor = self.max_slope_degrees.to_radians();
        self.base_mut().set_floor_max_angle(floor);
        self.base_mut().set_velocity(to_godot(s.travel));
        self.base_mut().move_and_slide();

        let ahead = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let caught = catch(s.jerk, s.after, up, ahead, &p);
        // The rock takes the part of the speed that goes into it.
        let mut after = caught.velocity;
        let mut hurts = false;
        let mut worst: Option<(Knock, Vec3)> = None;
        let v = caught.velocity;
        let knocks = self.knock_params();
        let stick = Vec2::new(wish.x, wish.y);
        let mut wall = None;
        for i in 0..self.base().get_slide_collision_count() {
            let Some(c) = self.base_mut().get_slide_collision(i) else {
                continue;
            };
            let n = to_glam(c.get_normal());
            let into = -after.dot(n);
            if into > 0.0 {
                // With the switch, the feet find the wall without the stick.
                let to_wall = if self.options.is_on("feet_first") {
                    -Vec2::new(n.x, n.z).normalize_or_zero()
                } else {
                    stick
                };
                let most = takes_hit(n, to_wall, self.limbs.legs(), &p);
                hurts |= into >= most;
                let k = knock_on_rope(v, n, into < most && most > p.slack_speed, &knocks);
                if k.power() > worst.map_or(0.0, |(w, _)| w.power()) {
                    worst = Some((k, n));
                }
                after += n * into;
            }
            if n.y.abs() < 0.7 {
                wall = Some(n);
            }
        }
        // A bear that hangs at a wall stays "at the wall" while its feet
        // are near it, so that the pose does not change all the time.
        let now = self.middle();
        if let Some(mut surface) = self.surface() {
            if wall.is_none() {
                let far = rappels.map_or(RADIUS + 0.12, |w| w.stand_off + 0.16);
                let bounds = self.rope.feet.is_bounding();
                wall = self
                    .rope
                    .wall
                    .filter(|n| bounds || surface.cast(now, now - *n * far).is_some());
            }
            planted.line.wrap(&mut surface, body, now, &p);
            planted.line.slip(&mut surface, now, delta, &p);
        }
        self.rope.wall = wall;
        self.rope.last = Some(now);
        let loose = planted.load(s.tight, delta);
        self.base_mut().set_velocity(to_godot(after));
        self.rope.rope = rope;
        self.air_time = 0.0;

        if loose.is_some() {
            self.rope_event(RopeEvent::CameLoose, 6.0);
            self.rope_back();
            self.leave_rope(after);
            return;
        }
        let slams = matches!(worst, Some((Knock::Slam(_) | Knock::Wreck, _)));
        if !(self.flow_fails && slams) {
            // One hit costs once: a slam in this step takes the arms' place.
            self.rope_jerk(s.jerk);
        }
        if caught.stamina > 0.0 {
            self.event(&format!("rope_fast_catch:{:.1}m/s", s.jerk));
            self.stamina = (self.stamina - caught.stamina).max(0.0);
        }
        if caught.lost {
            self.event("rope_lost");
            self.rope_falls();
            self.leave_rope(after);
            return;
        }
        if self.flow_fails {
            match worst {
                Some((k @ (Knock::Slam(_) | Knock::Wreck), n)) => {
                    // The rope holds the ragdoll too (`rope_after`).
                    self.start_slam(k, v, n, "rope");
                    return;
                }
                Some((k @ Knock::Bonk(power), n)) => {
                    // The bear goes back from the rock and holds on.
                    let into = -v.dot(n);
                    self.event(&format!("bonk:rope:{into:.1}m/s"));
                    self.show_hit(k, n);
                    let go = Stagger::start(v, n, power, &knocks).go;
                    self.base_mut().set_velocity(to_godot(go));
                }
                _ => {}
            }
        } else if hurts {
            // The rope holds the ragdoll too (`rope_after`).
            self.start_tumble(to_godot(s.after), "rope_wall");
            return;
        }
        self.stay_above_ground();
        self.hang_stamina(delta, &can);

        // The bear looks where it goes, or at the wall.
        let look = match self.rope.wall {
            Some(n) => Vec2::new(-n.x, -n.z),
            None if wish != Vector2::ZERO => Vec2::new(wish.x, wish.y),
            None => Vec2::ZERO,
        };
        if look.length() > 0.1 {
            let step = self.turn_speed_degrees.to_radians() * 0.6 * delta;
            let wanted = look.x.atan2(look.y);
            self.yaw += angle_difference(self.yaw, wanted).clamp(-step, step);
        }

        // Down on the ground: the bear walks on with its speed.
        if self.base().is_on_floor() && reel <= 0.0 {
            self.set_hanging(false);
            self.timers = JumpTimers::default();
            self.event("rope_land");
            self.end_yank();
            return;
        }
        if self.rope.reel > 0.0 && self.climb_over_top() {
            self.rope.used_up = true;
            return;
        }
        if self.rope.reel > 0.0 && self.take_rock_at_spike(wish) {
            self.rope.used_up = true;
            return;
        }
        // At the top of the rope with no place to stand, the bear goes on up
        // the rock with its paws.
        let mut wish = wish;
        if let (Some(n), true) = (self.rope.wall, self.rope.reel > 0.0) {
            let near = matches!(&self.rope.rope, Rope::Planted(planted)
                if planted.line.free() < p.shortest + 0.1);
            // Only a stick that points well away from the wall keeps it off.
            let away = wish.x * n.x + wish.y * n.z;
            if near && away <= 0.5 * wish.length() * n.x.hypot(n.z) {
                wish = Vector2::new(-n.x, -n.z).normalized_or_zero();
                self.rope.rests = 0.0;
            }
        }
        if wish == Vector2::ZERO || self.stamina >= self.rope.rests {
            self.rope.rests = 0.0;
        }
        // Down the rope, the stick steers the feet and does not take the rock.
        let rappels = rappels.is_some() && self.rope.wants < 0.0;
        if self.rope.rests == 0.0 && !self.rope.pants && !rappels {
            self.try_grab(delta, wish);
            self.rope.used_up = matches!(self.mode, Mode::Climb(_));
        }
    }

    /// Tells if a roof is right over a bear that goes up its rope. Then it
    /// stops, so that it never gets pushed into the rock.
    fn roof_above(&mut self, up: Vec3) -> bool {
        const NEAR_M: f32 = 0.08;
        let from = self.base().get_global_transform();
        let hit = godot::classes::KinematicCollision3D::new_gd();
        self.base_mut()
            .test_move_ex(from, to_godot(up * NEAR_M))
            .collision(&hit)
            .done()
            && (0..hit.get_collision_count())
                .any(|i| hit.get_normal_ex().collision_index(i).done().y < -0.4)
    }

    /// A rope that stops a long fall pulls at the arms that hold it. The seams
    /// take it as they take a hit of that speed.
    fn rope_jerk(&mut self, jerk: f32) {
        let tear = self.tear_params();
        if jerk < tear.damage_speed {
            return;
        }
        self.event(&format!("rope_jerk:{jerk:.1}m/s"));
        for arm in 0..2 {
            if self.limbs.has(arm) {
                if let (_, Some(change)) = self.seams.hit(arm, jerk, &tear) {
                    self.seam_changed(change);
                }
            }
        }
    }

    /// At the end of the way up: onto the ground at the top.
    fn climb_over_top(&mut self) -> bool {
        let p = self.rope.p;
        let body = self.middle();
        let Some(mut surface) = self.surface() else {
            return false;
        };
        let Rope::Planted(planted) = &self.rope.rope else {
            return false;
        };
        let Some(feet) = planted
            .line
            .top(&mut surface, body, self.rope.wall.is_some(), &p)
        else {
            return false;
        };
        // Room for the bear to stand.
        let head = feet + Vec3::Y * (HALF_HEIGHT * 2.0);
        if surface.cast(feet + Vec3::Y * 0.05, head).is_some() {
            return false;
        }
        self.event("rope_top");
        let way = feet - body;
        self.yaw = way.x.atan2(way.z);
        let to = to_godot(feet) + Vector3::new(0.0, 0.02, 0.0);
        let speed = to_glam(self.base().get_velocity());
        self.start_mantle(to, speed, self.mantle_time * 1.4);
        self.mantle_path = self.mantle_path.around(AROUND_THE_EDGE);
        self.set_hanging(false);
        true
    }

    /// A bear that goes up its rope takes the rock around the spike with its
    /// paws, also a roof, and climbs on from there. Gives false if it cannot.
    fn take_rock_at_spike(&mut self, wish: Vector2) -> bool {
        let Rope::Planted(planted) = &self.rope.rope else {
            return false;
        };
        let (pin, close) = (planted.line.pin(), self.rope.p.close);
        let body = self.middle();
        let way = pin - body;
        let far = close + ARMS_M;
        // At a wall, the rope takes the bear farther up, to the edge.
        let stops = match self.rope.wall {
            Some(_) => self.rope.p.shortest + 0.1,
            None => far,
        };
        if way.length() > stops
            || self.regrab_left > 0.0
            || self.exhausted
            || self.rope.pants
            || !self.gait_profile().climb.can_climb
        {
            return false;
        }
        let p = self.climb_params();
        let Some(mut surface) = self.surface() else {
            return false;
        };
        // At the spike first, then where the stick points, then around.
        let way = way.normalize_or(Vec3::Y);
        let ahead = Vec3::new(wish.x, 0.0, wish.y).normalize_or(Vec3::new(
            self.yaw.sin(),
            0.0,
            self.yaw.cos(),
        ));
        let side = ahead.cross(Vec3::Y);
        let ways = [Vec3::ZERO, ahead, side, -side, -ahead];
        let hit = ways.into_iter().find_map(|w| {
            let (dir, far) = if w == Vec3::ZERO {
                (way, far)
            } else {
                ((w + way * 0.6).normalize(), close)
            };
            let hit = surface.cast(body, body + dir * far)?;
            let angle = slope_angle(hit.normal);
            (angle > p.start_angle && angle <= p.max_angle).then_some(hit)
        });
        let Some(hit) = hit else {
            return false;
        };
        let speed = to_glam(self.base().get_velocity());
        let climb = Climb::start(&mut surface, hit, speed, &p);
        self.set_hanging(false);
        self.rope.rests = 0.0;
        self.base_mut().set_velocity(Vector3::ZERO);
        // The body swings from the rope to its place on the rock.
        self.grab_gap = body - climb.centre;
        self.mode = Mode::Climb(climb);
        self.was_sliding = false;
        self.event("grab:spike");
        true
    }

    fn hang_stamina(&mut self, delta: f32, can: &RopeProfile) {
        let up = self.rope.wants > 0.0 && self.rope.reel > 0.05 && !self.rope.at_top;
        // A bear that hurries up pays for it.
        let hurries = up && self.jog_down && self.options.is_on("hurry");
        let time = delta * if hurries { HURRY_COSTS } else { 1.0 };
        self.stamina = stamina_on_rope(self.stamina, up, can, time, &self.rope.p);
        if self.stamina <= 0.0 && !self.exhausted {
            self.exhausted = true;
            self.event("tired:rope");
        }
        if self.stamina >= self.regrab_stamina_part.clamp(0.0, 1.0) {
            self.exhausted = false;
        }
    }

    /// The bear is off its rope in the middle of a yank: the spike comes out.
    fn end_yank(&mut self) {
        if self.rope.yanks.take().is_some() && matches!(self.rope.rope, Rope::Planted(_)) {
            self.rope.p.yank = 0.0;
            self.rope_back();
        }
    }

    fn set_hanging(&mut self, on: bool) {
        if let Rope::Planted(planted) = &mut self.rope.rope {
            planted.hanging = on;
        }
        self.rope.tight = false;
        self.rope.wall = None;
    }

    /// The bear is off the rope and flies with this velocity.
    fn leave_rope(&mut self, velocity: Vec3) {
        self.rope.tight = false;
        self.rope.wall = None;
        self.rope.leapt = Some(0.0);
        self.rope.since = 0.0;
        self.timers = JumpTimers::default();
        self.regrab_left = self.regrab_time * 0.5;
        self.base_mut().set_velocity(to_godot(velocity));
    }

    /// The arm that throws and catches the spike: the right one, if it is on.
    fn throwing_arm(&self) -> usize {
        if self.limbs.has(self.rope.arm) {
            self.rope.arm
        } else {
            1 - self.rope.arm
        }
    }

    /// The start of a wind-up: the arm that is nearer to the target throws.
    fn choose_arm(&mut self) {
        let to = self.rope.throws_at.map_or(Vec3::Z, |at| at - self.middle());
        let side = angle_difference(self.yaw, to.x.atan2(to.z));
        // A positive angle is on the left.
        self.rope.arm = usize::from(side < 100f32.to_radians());
        self.event("rope_wind");
        match self.rope.shown.said() {
            Some(Says::TooFar) => self.event("rope_too_far"),
            Some(Says::TooFast) => self.event("rope_too_fast"),
            _ => {}
        }
    }

    /// An arm of the visible bear in this frame.
    pub fn paw(&self, arm: usize) -> Option<Vector3> {
        if self.ragdoll.is_some() {
            return None;
        }
        self.model.as_ref()?.bind().paw(arm)
    }

    /// The wind-up and the catch of a real throw.
    fn hands_step(&mut self, delta: f32, place: Place, can: &RopeProfile) {
        let Some(real) = self.rope.real else {
            self.rope.hands.stop();
            return;
        };
        let free = matches!(place, Place::Air | Place::Water);
        let ready = free && can.can_plant && self.rope.can_throw && self.rope.rope == Rope::Coiled;
        let before = self.rope.hands.now().map(|n| n.0);
        let slow = slow_part(self.limbs.arms());
        // A bear that starts to fall during the wind-up hurries too.
        let falls = place == Place::Air && self.falls_fast();
        let lands = self.rope.lands;
        let hurry = self.rope.hands.hurry(falls, lands, &real, slow);
        let now = self
            .rope
            .hands
            .step(delta * hurry, ready, lands, &real, slow);
        let aimed = self.rope.hands.aimed;
        if before != self.rope.hands.now().map(|n| n.0)
            && matches!(self.rope.hands.now(), Some((Winds, ..)))
        {
            self.rope.stood = false;
            self.rope.hands.aimed = self.rope.aims;
            let wait = self.time_to_throw();
            let at = self.rope_target(place, self.rope.aims, can, wait);
            self.rope.throws_at = at.map(|hit| hit.point);
            self.choose_arm();
        }
        if now == Now::Press && self.rope.rope == Rope::Coiled {
            let act = button(&self.rope.rope, place, false, can);
            self.rope_act(act, place, false, can);
            return;
        }
        if now != Now::Release || self.rope.rope != Rope::Coiled {
            return;
        }
        // The bear jumped, wound up in the air, and has its feet on the ground
        // again: the spike still goes to the place that it had in view.
        let landed = !aimed && place == Place::Ground;
        // A bear that got to a wall in the meantime needs its paws there. But a
        // player who still holds the trigger wants the throw, also from a wall.
        let from_wall = place == Place::Wall && self.rope.trigger.held();
        if !(free || aimed || landed || from_wall) {
            return;
        }
        let p = self.rope.p;
        let body = self.middle();
        let hit = if landed {
            self.still_there(real.reach.min(p.length) * can.throw_part)
        } else {
            self.rope_target(place, aimed, can, 0.0)
        };
        let (hit, grip) = match (hit, self.surface()) {
            (Some(hit), Some(mut surface)) => {
                let grip = surface.grip(&hit);
                (hit, grip)
            }
            _ => {
                // Nothing is there: the spike goes out and comes back.
                let ahead = Vec3::new(self.yaw.sin(), 1.2, self.yaw.cos()).normalize();
                let range = throw_range(place, can, &p).min(real.reach);
                let hit = Hit {
                    point: body + ahead * range,
                    normal: -ahead,
                    id: 0,
                };
                (hit, NOTHING)
            }
        };
        self.rope.left_from = self.paw(self.throwing_arm()).map_or(body, to_glam);
        self.rope.throws_at = Some(hit.point);
        if real.spin > 0.0 {
            if let Some((stake, _)) = self.spinning(body) {
                self.rope.left_from = stake;
            }
        }
        self.rope.rope.throw(hit, grip, body, &p);
        self.rope.fly_s = hit.point.distance(body) / p.throw_speed.max(1.0);
        let (from, to) = (self.rope.left_from, hit.point);
        let high = arc_height(to - from, hit.normal, self.rope.fly_s, real.gravity);
        self.rope.arc = match self.surface() {
            Some(mut surface) if high > 0.0 => clear_arc(&mut surface, from, to, high),
            _ => 0.0,
        };
        self.rope.cord = None;
        self.rope.from_air = place == Place::Air || (landed && !self.rope.stood);
        self.event(&format!("rope_throw:{:.1}m", hit.point.distance(body)));
    }

    /// The place that the wind-up was for, if the bear can still hit it.
    fn still_there(&mut self, range: f32) -> Option<Hit> {
        let at = self.rope.throws_at?;
        let body = self.middle();
        let way = (at - body).normalize_or(Vec3::Y);
        let hit = self.surface()?.cast(body, at + way * 0.3)?;
        let near = hit.point.distance(at) < 0.4 && hit.point.distance(body) < range;
        near.then_some(hit)
    }

    /// The spike that the bear swings around on its rope before a throw: where it
    /// is, and the way that it points. `None`: it does not swing it.
    fn spinning(&self, body: Vec3) -> Option<(Vec3, Vec3)> {
        let real = self.rope.real.filter(|real| real.spin > 0.0)?;
        // The step of the release has no wind-up any more: the end of the circle.
        let (part, seconds, chain) = match self.rope.hands.now() {
            Some((Winds, part, seconds, chain)) => (part, seconds, chain),
            None => (1.0, real.wind_up, true),
            Some(_) => return None,
        };
        let hand = self.paw(self.throwing_arm()).map_or(body, to_glam);
        let to = self.rope.throws_at.map_or(Vec3::Y, |at| at - hand);
        let to = to.normalize_or(Vec3::Y);
        let up = (Vec3::Y - to * to.y).normalize_or(Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()));
        let (sin, cos) = spin_angle(part, seconds).sin_cos();
        let out = to * cos + up * sin;
        // The first rope comes off the shoulder.
        let long = if chain {
            1.0
        } else {
            (part * seconds / 0.15).min(1.0)
        };
        Some((hand + out * (real.spin * long.max(0.2)), out))
    }

    /// Where the spike is on its way out or back.
    fn stake(&self, body: Vec3) -> Vec3 {
        let p = &self.rope.p;
        let hand = self.paw(self.throwing_arm()).map_or(body, to_glam);
        match &self.rope.rope {
            Rope::Flying { to, left, .. } => {
                let time = if self.rope.arc > 0.0 {
                    self.rope.fly_s
                } else {
                    to.point.distance(self.rope.left_from) / p.throw_speed.max(1.0)
                };
                let t = 1.0 - (left / time.max(1e-3)).clamp(0.0, 1.0);
                on_arc(self.rope.left_from, to.point, self.rope.arc, t)
            }
            Rope::Returning { .. } if self.rope.cord.is_some() => {
                self.rope.cord.as_ref().map_or(hand, Cord::spike)
            }
            Rope::Returning { left } => {
                // Back around the same corners as the rope.
                let mut way = self.rope.way_back.clone();
                way.push(hand);
                let long: f32 = way.windows(2).map(|w| w[0].distance(w[1])).sum();
                let mut gone = (long - left * p.return_speed.max(1.0)).max(0.0);
                for w in way.windows(2) {
                    let piece = w[0].distance(w[1]);
                    if gone < piece {
                        return w[0].lerp(w[1], gone / piece);
                    }
                    gone -= piece;
                }
                hand
            }
            _ => match self.rope.hands.now() {
                Some((Winds, ..)) => self.spinning(body).map_or(hand, |s| s.0),
                Some(_) => self.rope.cord.as_ref().map_or(hand, Cord::spike),
                None => hand,
            },
        }
    }

    /// One step of the drawn rope while the spike flies, comes back, or hangs
    /// from the paw before the next throw (`rope_cord.rs`).
    fn cord_step(&mut self, delta: f32, body: Vec3) {
        let Some(real) = self.rope.real.filter(|real| real.spin > 0.0) else {
            self.rope.cord = None;
            return;
        };
        let hand = self.paw(self.throwing_arm()).map_or(body, to_glam);
        let catches = self.rope.hands.now().is_some_and(|n| n.0 != Winds);
        let (spike, long, line) = match &self.rope.rope {
            Rope::Flying { .. } => {
                self.rope.settles = 0.0;
                let at = self.stake(body);
                let far = at.distance(hand);
                (Some(at), far * 1.04 + 0.3 * far.min(1.0), vec![hand; 2])
            }
            Rope::Planted(planted) if self.rope.cord.is_some() => {
                self.rope.settles += delta;
                if self.rope.settles >= SETTLES_S {
                    self.rope.cord = None;
                    return;
                }
                let at = planted.hit.point;
                let far = at.distance(hand);
                // The bear takes the loose rope in.
                let k = 1.0 - self.rope.settles / SETTLES_S;
                (Some(at), far * (1.0 + 0.04 * k) + 0.3 * k, vec![at, hand])
            }
            Rope::Returning { left } => {
                let speed = self.rope.p.return_speed.max(1.0);
                let mut way = self.rope.way_back.clone();
                way.push(hand);
                if way.len() < 2 {
                    self.rope.cord = None;
                    return;
                }
                let bent: f32 = way
                    .windows(2)
                    .take(way.len().saturating_sub(2))
                    .map(|w| w[0].distance(w[1]))
                    .sum();
                let free = way[way.len() - 2].distance(hand);
                let rest = left * speed;
                // The spike is in the rock, or the rope still goes around a corner.
                if rest > bent + free || (rest > free && way.len() > 2) {
                    self.rope.cord = None;
                    return;
                }
                let line = way.split_off(way.len() - 2);
                (None, rest + IN_THE_PAW_M, line)
            }
            // The spike hangs from the paw that caught it.
            Rope::Coiled if catches && self.rope.cord.is_some() => (None, real.spin, vec![hand; 2]),
            _ => {
                self.rope.cord = None;
                return;
            }
        };
        let Some(mut rock) = self.drawn_rock() else {
            return;
        };
        if self.rope.cord.is_none() {
            let mut cord = Cord::along(&line);
            if let (None, Some(cord), &[from, to]) = (spike, &mut cord, &line[..]) {
                let way = (to - from).normalize_or(-Vec3::Y);
                cord.kick(
                    way * POPS_MS + to_glam(self.base().get_velocity()) * 0.3,
                    delta,
                );
            }
            self.rope.cord = cord;
        }
        if let Some(cord) = &mut self.rope.cord {
            cord.step(&mut rock, spike, hand, long, delta);
        }
    }

    /// What the pose needs of a throw or a yank.
    fn throw_view(&self, body: Vec3) -> Option<ThrowView> {
        use crate::rope_throw::Act;
        let real = self.rope.real?;
        let mut hauled = 0.0;
        let p = &self.rope.p;
        let stake = self.stake(body);
        let ahead = Vec3::new(self.yaw.sin(), 1.2, self.yaw.cos());
        let (act, part, seconds, chain, target) = match &self.rope.rope {
            Rope::Coiled => {
                let (act, part, seconds, chain) = self.rope.hands.now()?;
                let at = self.rope.throws_at.unwrap_or(body + ahead * 4.0);
                (act, part, seconds, chain, at)
            }
            Rope::Flying { to, left, grip } => {
                if *left < PAWS_BEFORE_S && *grip != NOTHING && self.rope.from_air {
                    return None;
                }
                let time = to.point.distance(body) / p.throw_speed.max(1.0);
                let part = 1.0 - (left / time.max(1e-3)).clamp(0.0, 1.0);
                (Act::Fly, part, time, false, to.point)
            }
            Rope::Returning { left } => {
                let from = *self.rope.way_back.first()?;
                let far: f32 = from.distance(body);
                let back = far / p.return_speed.max(1.0);
                if *left > back {
                    let part = 1.0 - ((left - back) / p.yank.max(1e-3)).clamp(0.0, 1.0);
                    (Act::Yank, part, p.yank, false, from)
                } else {
                    let part = 1.0 - (left / back.max(1e-3)).clamp(0.0, 1.0);
                    hauled = far * part;
                    (Act::Back, part, back, false, stake)
                }
            }
            Rope::Planted(planted) => {
                let left = self.rope.yanks?;
                let part = 1.0 - (left / p.yank.max(1e-3)).clamp(0.0, 1.0);
                (Act::Yank, part, p.yank, false, planted.line.pin())
            }
        };
        let spin = match act {
            Act::Wind if real.spin > 0.0 => spin_angle(part, seconds),
            _ => 0.0,
        };
        Some(ThrowView {
            act,
            part,
            seconds,
            chain,
            target,
            stake,
            arm: self.throwing_arm(),
            arms: [self.limbs.has(0), self.limbs.has(1)],
            velocity: to_glam(self.base().get_velocity()),
            air: self.rope_place() != Place::Ground && !self.is_climbing(),
            wall: self.is_climbing(),
            heavy: real.spin > 0.0,
            spin,
            hauled,
        })
    }

    /// The turn of the visible bear on the rope: its head is along the rope.
    /// At a wall, its feet are on the wall and it leans back.
    pub(super) fn hang_turn(&self) -> Quaternion {
        let mut up = Vec3::Y;
        if let Rope::Planted(planted) = &self.rope.rope {
            let along = (planted.line.pin() - self.middle()).normalize_or(Vec3::Y);
            up = Vec3::Y.lerp(along, 0.85 * along.y.clamp(0.0, 1.0));
        }
        let mut ahead = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        if let Some(n) = self.rope.wall {
            // In a rappel, it leans far back over its feet.
            let back = match self.rope.wall_p {
                Some(_) if self.rope.feet.is_bounding() => 0.75,
                Some(_) => 1.15,
                None => 0.55,
            };
            up += n * back;
            ahead = -n;
        }
        let up = up.normalize_or(Vec3::Y);
        let side = up.cross(ahead).normalize_or(Vec3::X);
        let ahead = side.cross(up);
        Basis::from_cols(to_godot(side), to_godot(up), to_godot(ahead)).get_quaternion()
    }

    /// The end of a step: the rope follows the bear, catches it, comes back
    /// to it, and shows.
    pub(super) fn rope_after(&mut self, delta: f32) {
        let p = self.rope.p;
        let tumbles = self.mode == Mode::Tumble;
        let torso = self.ragdoll.as_ref().and_then(|r| r.torso());
        let body = match &torso {
            Some(torso) => to_glam(torso.get_global_position()),
            None => self.middle(),
        };
        let last = self.rope.last.replace(body).unwrap_or(body);
        let flew_to = match &self.rope.rope {
            Rope::Flying { to, .. } => Some(to.point),
            _ => None,
        };
        if let Some(event) = self.rope.rope.fly(body, delta, &p) {
            if let (Rope::Returning { .. }, Some(at)) = (&self.rope.rope, flew_to) {
                self.rope.way_back = vec![at];
            }
            if let (RopeEvent::Back, Some(real), false) = (event, self.rope.real, tumbles) {
                let slow = slow_part(self.limbs.arms());
                self.rope.hands.caught(&real, slow);
            }
            self.rope_event(event, 3.0);
            // A throw in the air goes straight into the swing, also if the
            // bear landed before the spike held.
            if event == RopeEvent::Planted && self.rope.from_air {
                if let (true, Rope::Planted(planted)) = (tumbles, &mut self.rope.rope) {
                    // The rope holds the ragdoll, too.
                    planted.grab(body);
                } else if !matches!(self.mode, Mode::Climb(_) | Mode::Mantle { .. }) {
                    self.take_rope(self.rope_place());
                }
            }
            if event == RopeEvent::Back && std::mem::take(&mut self.rope.again) {
                let place = self.rope_place();
                let can = rope_profile(self.limbs);
                if matches!(place, Place::Air | Place::Water) {
                    self.rope_act(Act::Throw, place, false, &can);
                }
            }
        }

        // A bear that hangs and touches the ground ends its swing in `hang`.
        // In the step that it lets go of a wall, the floor is the old one.
        let climbs = matches!(self.mode, Mode::Climb(_));
        let off_wall = self.rope.climbed && !climbs;
        let mut on_floor = !self.rope.rope.hangs() && !off_wall && self.base().is_on_floor();
        // A bear that slides or falls off the wall rests on its rope, too, but
        // it takes the wall again by itself.
        let slips = off_wall && matches!(self.mode, Mode::Slide(_));
        let falls = off_wall && self.mode == Mode::Walk && self.base().get_velocity().y < 1.5;
        let let_go = off_wall && self.let_go_was_down || slips;
        self.rope.climbed = climbs;
        if let (true, Rope::Planted(planted)) = (let_go && !tumbles, &mut self.rope.rope) {
            if planted.rest(body) {
                self.mode = Mode::Walk;
                self.start_swing();
                self.event("rope_rest");
                on_floor = false;
            }
        }
        if climbs || self.swimming || self.stamina >= p.pants_until {
            self.rope.pants = false;
        } else if off_wall && needs_breath(self.stamina, &p) {
            self.rope.pants = true;
        }
        let pants = self.pants_on_rope();
        if pants != std::mem::replace(&mut self.rope.panted, pants) {
            self.event(if pants { "rope_pants" } else { "rope_rested" });
        }
        if climbs || on_floor || self.swimming {
            self.rope.rests = 0.0;
        } else if let_go || falls {
            let own_wish = self.let_go_was_down;
            self.rope.rests = rest_until(self.stamina, own_wish);
        }
        // A bear that wants to rest hangs, and does not slide down the rock.
        let slides = matches!(self.mode, Mode::Slide(_)) && self.rope.rests > 0.0;
        let firm = !tumbles && !slides && (self.mode != Mode::Walk || on_floor || self.swimming);
        // Hops out of the water don't end the pull.
        let in_water = self.swimming || self.rope.swam_at.is_some();
        self.pull_at_the_end(delta, body, on_floor || in_water);
        self.left_step(delta, body, on_floor);
        if firm || tumbles || self.rope.rope.hangs() {
            self.rope.leapt = None;
        }
        if !self.rope.rope.hangs() {
            self.rope.feet.leave();
        }
        self.rope.off_for = match self.rope.off_for {
            _ if self.rope.rope.hangs() => Some(0.0),
            Some(time) if !firm && !tumbles => Some(time + delta),
            _ => None,
        };
        // A leap out of the water ends in the water: the rope does not catch it.
        self.rope.swam_at = match self.rope.swam_at {
            _ if self.swimming => Some(body.y),
            Some(y) if !firm && !self.rope.rope.hangs() && body.y > y - 0.4 => Some(y),
            _ => None,
        };
        let over_water = self.rope.swam_at.is_some();
        // Not if the bear let go of it, and not if it falls too fast to hold on.
        let fast = self.base().get_velocity().length() > 0.8 * p.grip_speed;
        let takes_left = !firm && !tumbles && !fast && !self.rope.left.let_go;
        let mut caught = None;
        let mut held_at = None;
        if let Some(mut surface) = self.surface() {
            let since = self.rope.since;
            if let Rope::Planted(planted) = &mut self.rope.rope {
                if firm {
                    planted.hanging = false;
                    self.rope.left.let_go = false;
                }
                if !planted.on_bear {
                    // A bear that jumps at its rope, or falls past it, takes it.
                    let stays = planted.left.is_some();
                    let takes = if stays {
                        takes_left && since > TAKE_AGAIN_S && {
                            planted.take_left(&mut surface, body, p.hand_reach, true, &p)
                        }
                    } else {
                        since > TAKE_AGAIN_S && planted.take_again(body, &p)
                    };
                    if takes {
                        let hangs = planted.grab(body) && !firm;
                        caught = hangs.then_some(RopeEvent::Caught);
                    }
                } else if !planted.hanging {
                    planted.line.wrap(&mut surface, last, body, &p);
                    planted.line.slip(&mut surface, body, delta, &p);
                    caught = planted.follow(&mut surface, body, firm || over_water, &p);
                } else if tumbles {
                    planted.line.wrap(&mut surface, last, body, &p);
                }
                // A bear on a wall does not climb past the end of the rope.
                if let Mode::Climb(climb) = &mut self.mode {
                    let far = planted.line.pin().distance(body);
                    if planted.on_bear && far > planted.line.free() + 0.02 {
                        climb.centre = last;
                        held_at = Some(last);
                    }
                }
            }
        }
        // Only the rope moves the bear here. The climb itself takes a bear that
        // just grabbed a wall softly to its place.
        if let Some(centre) = held_at {
            self.set_centre(centre);
            self.rope.last = Some(centre);
        }
        if let Some(event) = caught {
            if slides {
                self.mode = Mode::Walk;
            }
            self.start_swing();
            let pull = self.base().get_velocity().length();
            self.rope_event(event, pull);
        }
        if let (true, Some(torso)) = (tumbles, torso) {
            self.hold_ragdoll(delta, torso);
        }
        if !self.rope.rope.hangs() {
            self.end_yank();
        }
        self.cord_step(delta, body);
        let hold = self.rope_move();
        let throw = self.throw_view(body);
        let knot = self.at_knot();
        if let Some(model) = &mut self.model {
            let mut model = model.bind_mut();
            model.set_rope(hold);
            model.set_throw(throw);
            model.set_knot(knot, [self.limbs.has(0), self.limbs.has(1)]);
        }
        self.show_rope();
    }

    /// A bear on the ground or in the water that pulls at the end of its rope
    /// pulls the spike out after a moment.
    fn pull_at_the_end(&mut self, delta: f32, body: Vec3, stands: bool) {
        let pulls = match &self.rope.rope {
            Rope::Planted(planted) if planted.on_bear && !planted.hanging && stands => {
                let away = body - planted.line.pin();
                let away = Vec2::new(away.x, away.z).normalize_or_zero();
                let wish = Vec2::new(self.last_wish.x, self.last_wish.y);
                planted.line.out() > self.rope.p.length - 0.1 && wish.dot(away) > 0.4
            }
            _ => false,
        };
        self.rope.strain = strain(self.rope.strain, pulls, delta);
        if self.rope.strain > PULL_OUT_S {
            self.rope.strain = 0.0;
            if self.rope_stays() {
                self.rope_falls();
                return;
            }
            self.event("rope_pulled_out");
            self.rope_back();
        }
    }

    /// A ragdoll at the end of the rope: the rope holds its body. After a
    /// moment, the bear holds the rope again.
    fn hold_ragdoll(&mut self, delta: f32, mut torso: Gd<godot::classes::RigidBody3D>) {
        let (out, over) = match &self.rope.rope {
            Rope::Planted(planted) if planted.hanging => {
                let arm = to_glam(torso.get_global_position()) - planted.line.pin();
                (arm.normalize_or_zero(), arm.length() - planted.line.free())
            }
            _ => return,
        };
        let v = to_glam(torso.get_linear_velocity());
        if over > 0.0 {
            // Back to the length of the rope, but not with a jerk.
            let back = (over * 10.0).min(4.0);
            let take = v.dot(out) + back;
            if take > 0.0 {
                torso.set_linear_velocity(to_godot(v - out * take));
            }
        }
        // The seat of the wobble: with no more hits, the bear gets its paws
        // on the rope.
        if self.settle.time > TUMBLE_ON_ROPE_S && delta > 0.0 {
            self.event("rope_from_tumble");
            self.get_up(true);
            self.base_mut().set_velocity(to_godot(v));
            self.rope.last = Some(self.middle());
        }
    }

    /// The rock as it is drawn, for the rope that lies on it.
    fn drawn_rock(&mut self) -> Option<DrawnRock> {
        let terrain = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok());
        let rays = self.surface()?;
        Some(DrawnRock { rays, terrain })
    }

    fn show_rope(&mut self) {
        let p = self.rope.p;
        let body = self.middle();
        let mut show = RopeShow {
            sign: self.rope.shown.now(),
            ..RopeShow::default()
        };
        let mut surface = match self.rope.rope {
            Rope::Planted(_) => self.drawn_rock(),
            _ => None,
        };
        match &self.rope.rope {
            Rope::Coiled => {
                let hangs = self.rope.cord.as_ref().map(|c| (c.spike(), c.spike_way()));
                if let Some((stake, way)) = hangs.or_else(|| {
                    let winds = matches!(self.rope.hands.now(), Some((Winds, ..)));
                    winds.then(|| self.spinning(body)).flatten()
                }) {
                    show.pins = vec![stake];
                    show.out = Some(0.5);
                    show.spike_dir = way;
                } else if self.rope.hands.now().is_some() {
                    show.paw = Some(self.throwing_arm());
                    show.out = Some(0.3);
                    let way = self.model.as_ref().and_then(|m| m.bind().spike_way());
                    show.spike_dir = way.map_or(Vec3::Y, to_glam);
                }
            }
            Rope::Flying { to, .. } if self.rope.real.is_some() => {
                let stake = self.stake(body);
                show.pins = vec![stake];
                show.out = Some(stake.distance(body));
                show.spike_dir = (to.point - self.rope.left_from).normalize_or(Vec3::Y);
                if let Some(cord) = &self.rope.cord {
                    show.pins = cord.points().to_vec();
                    show.laid = true;
                    show.spike_dir = cord.spike_way();
                }
            }
            Rope::Returning { left } if self.rope.real.is_some() => {
                let back = self
                    .rope
                    .way_back
                    .first()
                    .map_or(0.0, |at| at.distance(body))
                    / p.return_speed.max(1.0);
                if *left > back && self.rope.way_back.len() == 1 {
                    let part = 1.0 - (left - back) / p.yank.max(1e-3);
                    show.whip = Some(part.clamp(0.0, 1.0));
                }
                let stake = self.stake(body);
                show.pins = vec![stake];
                show.out = Some(stake.distance(body));
                show.spike_dir = (stake - body).normalize_or(Vec3::Y);
                if let Some(cord) = &self.rope.cord {
                    show.pins = cord.points().to_vec();
                    show.laid = true;
                    show.spike_dir = cord.spike_way();
                } else if self.rope.real.is_some_and(|real| real.spin > 0.0) {
                    // Around the corners of the rock, tight.
                    show.tight = true;
                }
            }
            Rope::Flying { to, left, .. } => {
                let way = to.point - body;
                let far = way.length().max(1e-3);
                let left = (left * p.throw_speed.max(1.0) / far).clamp(0.0, 1.0);
                show.pins = vec![body + way * (1.0 - left)];
                show.out = Some(far * (1.0 - left));
                show.spike_dir = way / far;
            }
            Rope::Returning { left } => {
                let from = self.rope.spike.unwrap_or(body);
                let way = from - body;
                let far = way.length().max(1e-3);
                let part = (left * p.return_speed.max(1.0) / far).clamp(0.0, 1.0);
                show.pins = vec![body + way * part];
                show.out = Some(far * part);
                show.spike_dir = way / far;
            }
            Rope::Planted(planted) => {
                let tight = planted.hanging && self.rope.tight;
                (show.pins, show.laid) = match &mut surface {
                    Some(surface) => self.rope.laid.lay(surface, planted, body, tight),
                    None => (planted.line.pins().collect(), false),
                };
                show.out = Some(if planted.on_bear {
                    planted.line.out()
                } else {
                    p.length
                });
                show.spike_dir = -planted.hit.normal;
                show.tight = planted.hanging && self.rope.tight;
                if let Some(cord) = &self.rope.cord {
                    let mut line = show.pins.clone();
                    line.push(cord.points()[cord.points().len() - 1]);
                    let k = (self.rope.settles / SETTLES_S).powi(2);
                    show.pins = blend(cord, &line, k);
                    show.laid = true;
                    show.tight = false;
                }
                if let Some(left) = self.rope.yanks {
                    show.whip = Some(1.0 - (left / p.yank.max(1e-3)).clamp(0.0, 1.0));
                }
                if let Some((_, low)) = planted.loose.filter(|_| !planted.on_bear) {
                    show.end = RopeEnd::At(low);
                }
                show.loose = planted
                    .holds
                    .map_or(0.0, |h| 1.0 - (h / p.loose_hold_seconds.max(0.1)).min(1.0));
                if let Some(left) = &planted.left {
                    let line = smooth(left.points());
                    if planted.on_bear {
                        show.tail = line;
                    } else {
                        show.end = RopeEnd::At(line[line.len() - 1]);
                        show.pins = line;
                        show.laid = true;
                        show.rests = left.rests();
                    }
                    show.out = Some(p.length);
                }
                self.rope.spike = Some(planted.hit.point);
            }
        }
        if let Some(mut node) = self.rope_node() {
            node.bind_mut().show(show);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rope_goes_around_the_head() {
        let at = Vector3::new(1.0, 2.0, 3.0);
        let head = Transform3D::new(Basis::from_scale(Vector3::splat(0.1)), at);
        let (top, belly) = (at + Vector3::UP * 2.0, at + Vector3::DOWN * 0.3);
        let near = |way: &[Vector3]| {
            way.windows(2)
                .map(|w| {
                    let along = w[1] - w[0];
                    let t = ((at - w[0]).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                    (w[0] + along * t).distance_to(at)
                })
                .fold(f32::MAX, f32::min)
        };
        // Straight through the middle, and with a point of the rope in the head.
        for way in [
            vec![top, belly],
            vec![top, at + Vector3::RIGHT * 0.03, belly],
        ] {
            let past = around_the_head(&way, head);
            assert!(near(&past) > 0.08, "{past:?}");
            assert_eq!((past[0], past[past.len() - 1]), (top, belly));
        }
        // A rope beside the head stays as it is.
        let beside = vec![top + Vector3::RIGHT * 0.2, belly + Vector3::RIGHT * 0.2];
        assert_eq!(around_the_head(&beside, head), beside);
    }

    #[test]
    fn a_swing_into_rock_is_a_step_on_the_ladder() {
        let p = KnockParams::default();
        let hit = |speed: f32, feet| knock_on_rope(Vec3::Z * speed, Vec3::NEG_Z, feet, &p);
        assert_eq!(hit(4.0, false), Knock::Scrape);
        assert!(matches!(hit(6.0, false), Knock::Bonk(_)));
        assert!(matches!(hit(9.0, false), Knock::Slam(_)));
        assert_eq!(hit(12.0, false), Knock::Wreck);
        // Feet that are up in time save the bear.
        assert_eq!(hit(11.0, true), Knock::Scrape);
        // The ground at the lowest place of a swing.
        let down = Vec3::new(9.0, -5.0, 0.0);
        assert_eq!(knock_on_rope(down, Vec3::Y, false, &p), Knock::Scrape);
        let down = Vec3::new(3.0, -12.0, 0.0);
        assert!(matches!(
            knock_on_rope(down, Vec3::Y, false, &p),
            Knock::Slam(_)
        ));
    }
}

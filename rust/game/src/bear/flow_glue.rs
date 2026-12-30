//! The changes between the movements of the bear: the slide on the seat, the
//! roll, the landing, the way out of a tumble and what the animation reads
//! about them. The rules are in `flow.rs` (plain Rust, with tests). This file
//! only reads the world and moves the body.

use super::*;
use crate::flow::{
    along_rock, crack_way, face_rest, landing, leap_from_fall, over_the_lip, sand_slide_ends,
    sand_takes, slide_bend, slide_ends, slide_step, slope_speed, steer, Balance, FlowParams,
    Footing, Landing, MoveState, Path, Rates, Roll, SlideInput, Step as Footstep, Touch,
};
use crate::knock::{self, ground, Knock, Reach};
use godot::classes::{CapsuleShape3D, KinematicCollision3D, PhysicsShapeQueryParameters3D};

/// A bear goes on along a rock for this long after it touched it, in seconds.
const BESIDE_S: f32 = 0.15;

/// The slide of the bear on its seat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slide {
    pub(super) velocity: Vec3,
    pub(super) normal: Vec3,
    /// The time without ground.
    off: f32,
    /// The bear goes over the lip of a face and does not touch it yet.
    lip: bool,
    pub(super) time: f32,
    pub(super) brake: f32,
    pub(super) tuck: bool,
    /// The time without a brake, in seconds.
    loose: f32,
    /// The hit of the ground in this step, in m/s.
    bump: f32,
    /// How long rock on both sides holds the seat, in seconds.
    wedged: f32,
    /// The way along the crack that holds the seat.
    crack: Vec3,
}

/// The steepest ground that a slide stays on. A steeper face is a fall.
pub(super) const SLIDE_MAX_DEGREES: f32 = 80.0;
/// A slide or a roll without ground for this long is in the air, in seconds.
const OFF_GROUND_S: f32 = 0.07;
/// A sliding bear that is this near to the face still brakes and steers, in
/// metres.
const SLIDE_NEAR_M: f32 = 0.35;
/// A sliding bear that is slower than this between rocks sits fast, in m/s.
const WEDGED_SPEED: f32 = 0.15;
/// After this time in a crack, the bear crawls the way of the stick, in
/// seconds.
const WEDGED_S: f32 = 0.25;
/// How far the snap holds a slide on the ground, in metres.
const SLIDE_SNAP_M: f32 = 0.16;
/// The snap of Godot for the other movements, in metres.
const WALK_SNAP_M: f32 = 0.1;

impl BfBear {
    /// Gives the tuning values of the flow from the exported fields.
    pub(super) fn flow_params(&self) -> FlowParams {
        FlowParams {
            carry_fade: self.carry_fade.max(0.0),
            air_idle_brake: self.air_idle_brake.max(0.0),
            land_roll_speed: self.land_roll_speed.max(1.0),
            land_heavy_speed: self.land_heavy_speed.max(1.0),
            land_heavy_keep: self.land_heavy_keep.clamp(0.0, 1.0),
            tuck_save_speed: self.tuck_save_speed.max(0.0),
            run_save_speed: self.run_save_speed.max(0.0),
            land_slide_angle: self.land_slide_degrees.to_radians(),
            slide_friction: self.slide_friction.max(0.0),
            slide_drag: self.slide_drag.max(0.0),
            slide_steer: self.slide_steer_degrees.to_radians(),
            slide_carve: self.slide_carve.max(0.0),
            slide_gain: self.slide_gain.max(0.0),
            slide_gain_most: self.slide_gain_most.max(0.0),
            slide_carve_speed: self.slide_carve_speed.max(0.0),
            slide_hold_speed: self.slide_hold_speed.max(0.5),
            slide_brake: self.slide_brake.max(0.0),
            slide_back_brake: self.slide_back_brake.max(0.0),
            slide_rest_angle: (
                self.slide_rest_degrees.to_radians(),
                self.slide_slip_degrees.to_radians(),
            ),
            slide_creep: self.slide_creep.max(0.0),
            slide_bend_keep: self.slide_bend_keep.clamp(0.0, 1.0),
            roll_length: self.roll_length_m.max(0.1),
            roll_speed: (self.roll_min_speed.max(0.1), self.roll_max_speed.max(0.1)),
            steady_fall: self.steady_fall_degrees.to_radians().sin(),
            rough_cost: self.rough_cost.max(0.0),
            slope_gain_down: self.slope_gain_down.max(0.0),
            slope_loss_up: self.slope_loss_up.clamp(0.0, 1.0),
            ..FlowParams::default()
        }
    }

    /// Reads `--bf-flow-off=air,slide` on the command line: a test turns
    /// parts of the flow off to compare. `all` turns off each part.
    pub(super) fn flow_from_command_line(&mut self) {
        let args = godot::classes::Os::singleton().get_cmdline_user_args();
        for arg in args.as_slice() {
            let arg = arg.to_string();
            let Some(list) = arg.strip_prefix("--bf-flow-off=") else {
                continue;
            };
            let off = |name: &str| list.split(',').any(|p| p == name || p == "all");
            self.flow_turns &= !off("turns");
            self.flow_air &= !off("air");
            self.flow_landings &= !off("landings");
            self.flow_slide &= !off("slide");
            self.flow_roll &= !off("roll");
            self.flow_tumble &= !off("tumble");
            self.flow_climb &= !off("climb");
            self.flow_edges &= !off("edges");
            self.flow_water &= !off("water");
            self.flow_balance &= !off("balance");
            self.flow_slopes &= !off("slopes");
            self.flow_steps &= !off("steps");
            self.flow_fails &= !off("fails");
        }
    }

    /// The speed of the bear on the ground plane after one step (x, z).
    /// `speed` is the speed that the stick asks for, and `run` the speed of
    /// a run, both on this ground.
    pub(super) fn steer_level(
        &self,
        delta: f32,
        velocity: Vector3,
        wish: Vector2,
        speed: f32,
        run: f32,
        on_floor: bool,
    ) -> Vector2 {
        let p = self.flow_params();
        let rates = if on_floor {
            // Soft ground and water take the extra speed away sooner.
            let firm = (run / self.jog_speed.max(0.1)).clamp(0.2, 1.0);
            // A bear that loses its balance has less of the ground.
            let control = self.balance.control() * self.footing();
            Rates {
                accel: self.acceleration * control,
                brake: self.deceleration * control,
                slow: self.acceleration * control,
                fade: p.carry_fade / (firm * firm),
                over: run,
            }
        } else {
            let accel = self.acceleration * self.air_control;
            Rates {
                accel,
                brake: if wish == Vector2::ZERO {
                    p.air_idle_brake
                } else {
                    accel
                },
                // The stick never slows a bear that flies the same way.
                slow: 0.0,
                fade: 0.0,
                over: run,
            }
        };
        // The wind carries the bear, so the speed is the one in the wind.
        let wind = Vec2::new(self.wind.x, self.wind.z);
        let now = Vec2::new(velocity.x, velocity.z) - wind;
        let want = Vec2::new(wish.x, wish.y) * speed;
        let v = steer(now, want, &rates, delta, &p) + wind;
        Vector2::new(v.x, v.y)
    }

    /// The player pressed the tuck button (let go) just now, or holds it.
    fn tucks(&self) -> bool {
        self.dive_down || self.presses.tucked(self.tuck_window)
    }

    /// The part of the speed that the slope below the bear gives or takes.
    pub(super) fn slope_part(&self, wish: Vector2) -> f32 {
        if !self.flow_slopes || !self.base().is_on_floor() || wish == Vector2::ZERO {
            return 1.0;
        }
        let n = self.base().get_floor_normal();
        let way = wish.normalized();
        slope_speed(n.x * way.x + n.z * way.y, &self.flow_params())
    }

    /// The balance after one step on the ground. Gives true if the bear fell
    /// into a slide.
    pub(super) fn keep_balance(&mut self, delta: f32) -> bool {
        if !self.flow_balance || !self.base().is_on_floor() {
            return false;
        }
        let v = self.base().get_velocity();
        let normal = to_glam(self.base().get_floor_normal());
        let last = self.view.velocity;
        let velocity = Vec2::new(v.x, v.z);
        let scale = self.gait_profile().speed_scale;
        let footing = Footing {
            velocity,
            acceleration: (velocity - Vec2::new(last.x, last.z)) / delta.max(1e-4),
            normal,
            walk: self.walk_speed * scale,
            run: self.jog_speed * scale,
            limbs: 0.5 + 0.25 * self.limbs.legs() as f32,
            dt: delta,
        };
        let p = self.flow_params();
        match self.balance.step(&footing, &p) {
            Footstep::Steady => false,
            Footstep::Stumbles => {
                self.event("stumble");
                false
            }
            Footstep::Saved => {
                self.event("stumble_saved");
                false
            }
            Footstep::Falls => {
                self.event("stumble_fall");
                if self.flow_slide {
                    let v = to_glam(v);
                    self.start_slide(v - normal * v.dot(normal), normal, "stumble");
                }
                self.flow_slide
            }
        }
    }

    /// A bear in the air came to the ground with `velocity`. Gives true if
    /// the walk is over: the bear rolls, slides or tumbles on.
    pub(super) fn land(&mut self, velocity: Vector3, wish: Vector2) -> bool {
        let normal = to_glam(self.base().get_floor_normal());
        let into = (-to_glam(velocity).dot(normal)).max(0.0);
        self.view.land_age = 0.0;
        self.view.land_speed = into;
        if self.flow_balance {
            self.balance.land(into);
        }
        if !self.flow_landings {
            return false;
        }
        let deep = matches!(self.water_state, WaterState::Wade | WaterState::Swim);
        let hit = if !self.flow_fails || deep {
            Knock::Scrape
        } else {
            let saves = self.flow_roll && self.presses.tucked(self.tuck_window);
            ground(into, saves, &self.knock_params())
        };
        if matches!(hit, Knock::Slam(_) | Knock::Wreck) {
            self.start_slam(hit, to_glam(velocity), normal, "land");
            return true;
        }
        let touch = Touch {
            velocity: to_glam(velocity),
            normal,
            wish: Vec2::new(wish.x, wish.y),
            // A bear that staggers does not roll.
            tuck: self.tucks() && self.stagger.is_none(),
            tumble_speed: if self.flow_fails {
                f32::INFINITY
            } else {
                self.tumble_params().impact_speed
            },
            can_roll: self.flow_roll && !deep,
            can_slide: self.flow_slide && !deep,
        };
        let on = landing(&touch, &self.flow_params());
        // A steep slope takes the fall. On level ground, the bear staggers.
        if matches!(hit, Knock::Bonk(_)) && !matches!(on, Landing::Slide(_)) {
            return self.knocked(hit, to_glam(velocity), normal, "land");
        }
        if matches!(on, Landing::Slide(_)) && self.falls_on_face(to_glam(velocity), normal) {
            return true;
        }
        match on {
            Landing::Feet(v) => {
                let mut now = self.base().get_velocity();
                now.x = v.x;
                now.z = v.y;
                self.base_mut().set_velocity(now);
                false
            }
            Landing::Roll(v) => {
                self.start_roll(Vec2::new(v.x, v.z), "land");
                true
            }
            Landing::Slide(v) => {
                self.start_slide(v, normal, "land");
                true
            }
            Landing::Tumble => {
                self.start_tumble(velocity, "land");
                true
            }
        }
    }

    /// The bear in the air touches a face that is too steep to stand on: it
    /// sits down on it and slides. The grab comes first, so a bear that
    /// pushes into the face holds it.
    pub(super) fn try_slide(&mut self) {
        if !self.flow_slide || self.mode != Mode::Walk || self.swimming {
            return;
        }
        if self.base().is_on_floor() || !self.base().is_on_wall() {
            return;
        }
        let velocity = to_glam(self.base().get_velocity());
        if velocity.y > 0.5 {
            return;
        }
        let normal = to_glam(self.base().get_wall_normal());
        let degrees = slope_angle(normal).to_degrees();
        if degrees > self.max_slope_degrees && degrees < SLIDE_MAX_DEGREES {
            if self.falls_on_face(self.speed_before, normal) {
                return;
            }
            self.start_slide(velocity, normal, "edge");
        }
    }

    /// The bear walks or runs over an edge with no jump, and a steep face goes
    /// down from there: it sits down over the lip. Gives true if it did.
    pub(super) fn try_lip(&mut self) -> bool {
        if !self.flow_slide || self.water_state != WaterState::Dry {
            return false;
        }
        let v = to_glam(self.base().get_velocity());
        let way = Vec3::new(v.x, 0.0, v.z);
        if v.y > 0.1 || way.length() < 0.2 || way.length() > self.lip_max_speed {
            return false;
        }
        let ahead = way.normalize();
        let feet = to_glam(self.base().get_global_position());
        let steep = self.max_slope_degrees;
        let Some(mut surface) = self.surface() else {
            return false;
        };
        // Two rays down, just past the edge and a little further.
        let mut face = |far: f32| {
            let from = feet + ahead * far + Vec3::Y * 0.1;
            let hit = surface.cast(from, from - Vec3::Y * (0.5 + far * 4.0))?;
            let degrees = slope_angle(hit.normal).to_degrees();
            let away = hit.normal.dot(ahead) > 0.0;
            (away && degrees > steep && degrees < SLIDE_MAX_DEGREES).then_some(hit.normal)
        };
        let (Some(near), Some(_)) = (face(0.08), face(0.3)) else {
            return false;
        };
        self.start_slide(v, near, "lip");
        if let Mode::Slide(slide) = &mut self.mode {
            slide.lip = true;
            slide.off = 1e-3;
        }
        true
    }

    /// How much of the ground at a point is the loose sand of a dune (0 to 1).
    fn sand_at(&self, at: Vec3) -> f32 {
        let terrain = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP);
        let Some(terrain) = terrain.and_then(|t| t.try_cast::<BfTerrain>().ok()) else {
            return 0.0;
        };
        let terrain = terrain.bind();
        let Some(zone) = terrain.zone().filter(|z| !z.dunes.is_empty()) else {
            return 0.0;
        };
        // Not in a cave under the dune.
        if (at.y - zone.heights.sample_world(at.x, at.z)).abs() > 0.6 {
            return 0.0;
        }
        let size = zone.heights.size;
        let index = |w: f32| {
            let i = (w / zone.heights.spacing + size as f32 * 0.5).round();
            (i.max(0.0) as usize).min(size - 1)
        };
        let sand = zone.dunes.get(index(at.z) * size + index(at.x));
        sand.map_or(0.0, |d| f32::from(*d) / 255.0)
    }

    /// A run down a dune turns into a slide that gets faster.
    pub(super) fn try_sand(&mut self, delta: f32) {
        let dry = self.water_state == WaterState::Dry;
        if !self.flow_slide || !self.sand_slides || !dry || !self.base().is_on_floor() {
            return;
        }
        let velocity = to_glam(self.base().get_real_velocity());
        let normal = to_glam(self.base().get_floor_normal());
        let feet = to_glam(self.base().get_global_position());
        let jog = self.jog_speed * self.gait_profile().speed_scale;
        if !sand_takes(velocity, normal, jog) || self.sand_at(feet) < 0.6 {
            self.sand_run = 0.0;
            return;
        }
        self.sand_run += delta;
        if self.sand_run > 0.2 {
            self.sand_run = 0.0;
            self.start_slide(velocity - normal * velocity.dot(normal), normal, "sand");
        }
    }

    /// Sits down and slides. `cause` is a short name for the recorder.
    pub(super) fn start_slide(&mut self, velocity: Vec3, normal: Vec3, cause: &str) {
        self.event(&format!("seat_slide:{cause}:{:.1}m/s", velocity.length()));
        self.mode = Mode::Slide(Slide {
            velocity,
            normal,
            off: 0.0,
            lip: false,
            time: 0.0,
            brake: 0.0,
            tuck: self.dive_down,
            loose: 0.0,
            bump: 0.0,
            wedged: 0.0,
            crack: Vec3::ZERO,
        });
        self.thrown = None;
        self.push_time = 0.0;
        self.air_time = 0.0;
        self.timers = JumpTimers::default();
    }

    /// One step of a slide.
    pub(super) fn slide(&mut self, delta: f32, mut slide: Slide, wish: Vector2) {
        self.mode = Mode::Slide(slide);
        if self.update_water() {
            self.end_slide(slide.velocity, "water");
            return;
        }
        // The jump out of a slide: off the ground, with all the speed.
        let gait = self.gait_profile();
        if gait.can_jump() && self.presses.take_jump(self.jump_buffer_time) {
            let up = jump_speed(self.jump_height * gait.jump_scale, self.fall_acceleration);
            // With no strength left, it is only a hop.
            let steep = slope_angle(slide.normal).to_degrees() > self.max_slope_degrees;
            let up = if self.exhausted && steep {
                up * self.tired_jump_part.clamp(0.0, 1.0)
            } else {
                up
            };
            let mut v = slide.velocity;
            v.y = leap_from_fall(v.y, up);
            let out = Vec3::new(slide.normal.x, 0.0, slide.normal.z) * up * 0.5;
            // From a fast slide on sand, the leap is long.
            if self.sand_slides && self.sand_at(to_glam(self.base().get_global_position())) > 0.6 {
                let more = ((slide.velocity.length() - self.jog_speed) / 5.0).clamp(0.0, 1.0);
                v.y = v.y.max(up) + self.sand_leap.max(0.0) * more;
            }
            self.event("jump");
            self.end_slide(v + out, "jump");
            return;
        }
        let p = self.flow_params();
        let grip = self.grip_below(slide.normal);
        let feet = to_glam(self.base().get_global_position());
        let sand = if self.sand_slides {
            self.sand_at(feet)
        } else {
            0.0
        };
        slide.tuck = self.dive_down;
        let paws = 0.25 * self.limbs.count() as f32;
        // A small hop over a bump is still the slide: the paws reach the face.
        let (gap, below) = if slide.off > 0.0 && !slide.lip {
            self.gap_to(slide.normal)
        } else {
            (0.0, None)
        };
        let near = gap < SLIDE_NEAR_M;
        // The paws bring the seat back to the ground. That is no speed.
        let mut pull = Vec3::ZERO;
        // The ground goes on under the hop, and it can rise again.
        if let Some(below) = below.filter(|n| near && n.dot(slide.normal) > 0.6) {
            slide.velocity = slide_bend(slide.velocity, slide.normal, below, &p);
            slide.normal = below;
        }
        // A face that is too steep for the limbs that are left holds nobody.
        let holds = &gait.climb;
        let can_hold = holds.can_climb
            && holds
                .max_degrees
                .is_none_or(|most| slope_angle(slide.normal).to_degrees() <= most);
        if !slide.lip && near {
            let input = SlideInput {
                velocity: slide.velocity,
                normal: slide.normal,
                grip,
                gravity: self.fall_acceleration,
                wish: Vec2::new(wish.x, wish.y),
                tuck: slide.tuck,
                loose: slide.loose,
                paws,
                tired: self.exhausted || !can_hold,
                sand,
                dt: delta,
            };
            (slide.velocity, slide.brake) = slide_step(&input, &p);
            if slide.brake > 0.5 {
                self.recovers(delta * face_rest(slide.velocity.length(), &p));
            }
            pull = slide.normal * (gap * 12.0).min(4.0);
            let fall = Vec2::new(slide.normal.x, slide.normal.z).normalize_or_zero();
            slide.loose = if input.wish.dot(fall) < -0.3 {
                (slide.loose - 4.0 * delta).max(0.0)
            } else {
                slide.loose + delta
            };
        } else if slide.lip {
            let (gap, _) = self.gap_to(slide.normal);
            let gravity = self.fall_acceleration;
            slide.velocity = over_the_lip(slide.velocity, slide.normal, gap, gravity, delta);
        } else {
            slide.velocity.y =
                (slide.velocity.y - self.fall_acceleration * delta).max(-self.max_fall_speed);
        }
        slide.time += delta;

        // A bear that sits fast in a crack crawls out of it.
        let crawl = if slide.wedged > WEDGED_S {
            slide.velocity = Vec3::ZERO;
            slide.crack * self.walk_speed
        } else {
            Vec3::ZERO
        };
        let before = slide.velocity - pull + crawl;
        {
            let mut base = self.base_mut();
            base.set_floor_max_angle(SLIDE_MAX_DEGREES.to_radians());
            base.set_floor_snap_length(SLIDE_SNAP_M);
            base.set_velocity(to_godot(before));
            base.move_and_slide();
        }
        let after = to_glam(self.base().get_velocity());
        let on_floor = self.base().is_on_floor();
        let normal = to_glam(self.base().get_floor_normal());
        let wall = self
            .base()
            .is_on_wall()
            .then(|| to_glam(self.base().get_wall_normal()));
        self.stay_above_ground();
        let went = to_glam(self.base().get_global_position()).distance(feet);
        let slow = slide.wedged > WEDGED_S || went < WEDGED_SPEED * delta;
        let crack = if slow && on_floor && wish.length() > 0.3 {
            // A low roof counts as a ceiling, thus all the hits.
            let wish = Vec2::new(wish.x, wish.y);
            let base = self.base_mut();
            (0..base.get_slide_collision_count())
                .filter_map(|i| base.get_slide_collision(i))
                .find_map(|c| crack_way(normal, to_glam(c.get_normal()), wish))
        } else {
            None
        };
        slide.wedged = match crack {
            Some(way) => {
                slide.crack = way;
                (slide.wedged + delta).min(2.0 * WEDGED_S)
            }
            None => (slide.wedged - delta).max(0.0),
        };
        // Godot sets the speed down to 0 on a floor, so the hit comes from
        // the normals.
        let hit = |n: Vec3| (-before.dot(n)).max(0.0);
        let hardest = wall
            .map_or(0.0, hit)
            .max(if on_floor { hit(normal) } else { 0.0 });
        if self.flow_fails {
            // The feet come first in a slide, so they take a light hit.
            let p = self.knock_params();
            let at_wall = wall.map_or(Knock::Scrape, |n| knock::wall(before, n, Reach::Runs, &p));
            if self.knocked(at_wall, before, wall.unwrap_or(Vec3::Y), "slide") {
                return;
            }
            let saves = self.presses.tucked(self.tuck_window);
            let below = if on_floor { hit(normal) } else { 0.0 };
            let below = ground(below, saves, &p);
            if matches!(below, Knock::Slam(_) | Knock::Wreck) {
                self.start_slam(below, before, normal, "slide");
                return;
            }
        } else if hardest >= self.tumble_params().impact_speed {
            self.leave_snap();
            self.mode = Mode::Walk;
            self.start_tumble(to_godot(before), "slide");
            return;
        }
        // Face the way of the slide.
        if Vec2::new(before.x, before.z).length() > 0.4 {
            self.turn_to(before.x.atan2(before.z), delta);
        }
        if on_floor {
            slide.off = 0.0;
            slide.lip = false;
            let beside = wall.map_or(before, |n| before + n * hit(n)) + pull - crawl;
            slide.bump = hardest;
            slide.velocity = slide_bend(beside, slide.normal, normal, &p);
            slide.normal = normal;
        } else {
            slide.off += delta;
            slide.bump = 0.0;
            slide.velocity = after + pull;
            let most = if slide.lip || near {
                0.35
            } else {
                OFF_GROUND_S
            };
            if slide.off >= most {
                self.end_slide(after, "air");
                return;
            }
        }
        // Stick up the slope: the paws catch the face again.
        let slope = slope_angle(slide.normal);
        let speed = slide.velocity.length();
        self.mode = Mode::Slide(slide);
        // Slippery ground holds only a bear that is nearly at rest.
        let catch = if grip >= self.firm_grip {
            self.slide_catch_speed
        } else if grip > self.loose_grip {
            self.let_go_slide_speed * 0.6
        } else {
            0.0
        };
        if slope.to_degrees() > self.max_slope_degrees && speed < catch {
            self.base_mut().set_velocity(to_godot(slide.velocity));
            self.try_grab(delta, wish);
            if matches!(self.mode, Mode::Climb(_)) {
                self.leave_snap();
                return;
            }
        }
        let walk = self.max_slope_degrees.to_radians();
        let ends = if sand > 0.6 && slope < walk {
            // The seat rests the legs.
            self.recovers(delta * 0.5);
            // The legs take over a slow slide, but not in its first moment.
            let runs = self.jog_down && !self.exhausted && slide.time > 0.4;
            sand_slide_ends(slide.velocity, runs, self.jog_speed)
        } else {
            slide_ends(speed, slope, walk, slide.tuck, self.jog_speed)
        };
        if on_floor && ends {
            // The bear stands up with the speed that it has.
            let level = Vec3::new(slide.velocity.x, 0.0, slide.velocity.z);
            self.end_slide(level.normalize_or_zero() * speed, "stand");
        }
    }

    /// The turn of the body in a slide: its back along the slope, and its feet
    /// first.
    pub(super) fn slide_turn(&self) -> Quaternion {
        let Mode::Slide(slide) = self.mode else {
            return Quaternion::from_axis_angle(Vector3::UP, self.yaw);
        };
        let up = to_godot(slide.normal);
        let ahead = Vector3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let right = up.cross(ahead);
        if right.length() < 0.05 {
            return Quaternion::from_axis_angle(Vector3::UP, self.yaw);
        }
        let right = right.normalized();
        Basis::from_cols(right, up, right.cross(up)).get_quaternion()
    }

    /// Ends a slide: the bear walks, falls or swims on with this velocity.
    fn end_slide(&mut self, velocity: Vec3, how: &str) {
        self.leave_snap();
        self.event(&format!("seat_slide_end:{how}:{:.1}m/s", velocity.length()));
        self.mode = Mode::Walk;
        self.after_change();
        self.base_mut().set_velocity(to_godot(velocity));
    }

    /// Gives Godot's snap back after a slide.
    pub(super) fn leave_snap(&mut self) {
        let max_slope = self.max_slope_degrees.to_radians();
        let mut base = self.base_mut();
        base.set_floor_max_angle(max_slope);
        base.set_floor_snap_length(WALK_SNAP_M);
    }

    /// The bear stands or falls after another movement: a jump press of the
    /// last moment still counts.
    pub(super) fn after_change(&mut self) {
        self.timers = JumpTimers::default();
        if self.presses.take_jump(self.jump_buffer_time) {
            self.timers.remember(self.jump_buffer_time);
        }
        self.push_time = 0.0;
        self.air_time = 0.0;
    }

    /// The distance between the capsule and the face with this normal, and the
    /// normal of what is there.
    fn gap_to(&mut self, normal: Vec3) -> (f32, Option<Vec3>) {
        let centre = to_glam(self.base().get_global_position()) + Vec3::Y * HALF_HEIGHT;
        let body = RADIUS + (HALF_HEIGHT - RADIUS) * normal.y.abs();
        self.surface()
            .and_then(|mut s| s.cast(centre, centre - normal * (body + 0.6)))
            .map_or((0.3, None), |hit| {
                let gap = (hit.point.distance(centre) - body).max(0.0);
                (gap, Some(hit.normal))
            })
    }

    /// The grip of the ground below the bear, with the normal of it.
    fn grip_below(&mut self, normal: Vec3) -> f32 {
        let Some(mut surface) = self.surface() else {
            return 1.0;
        };
        let centre = to_glam(self.base().get_global_position()) + Vec3::Y * HALF_HEIGHT;
        surface
            .cast(centre, centre - normal * (HALF_HEIGHT + 0.25))
            .map_or(1.0, |hit| surface.grip(&hit))
    }

    /// The tuck button on the ground: a roll, or a slide where the ground goes
    /// down. Gives true if the walk is over.
    pub(super) fn try_tuck(&mut self, wish: Vector2) -> bool {
        let deep = matches!(self.water_state, WaterState::Wade | WaterState::Swim);
        if !self.presses.tucked(0.0) || deep || !self.base().is_on_floor() {
            return false;
        }
        let normal = to_glam(self.base().get_floor_normal());
        let v = to_glam(self.base().get_velocity());
        let along = v - normal * v.dot(normal);
        let slope = slope_angle(normal).to_degrees();
        if self.flow_slide && slope > self.tuck_slide_degrees && along.y < -0.2 * along.length() {
            self.start_slide(along, normal, "tuck");
            return true;
        }
        if !self.flow_roll || self.exhausted {
            return false;
        }
        let level = Vec2::new(v.x, v.z);
        // From a stand or a slow walk, the stick gives the way.
        let level = if level.length() < 0.3 {
            Vec2::new(wish.x, wish.y)
        } else {
            level
        };
        self.stamina = (self.stamina - self.roll_stamina.max(0.0)).max(0.0);
        self.start_roll(level, "tuck");
        true
    }

    /// Starts a roll with this speed on the ground (x, z).
    pub(super) fn start_roll(&mut self, velocity: Vec2, cause: &str) {
        let roll = Roll::start(velocity, self.yaw, &self.flow_params());
        self.presses.take_tuck(1.0);
        self.event(&format!("roll:{cause}:{:.1}m/s", roll.speed));
        self.mode = Mode::Roll(roll);
        self.thrown = None;
        self.air_time = 0.0;
    }

    /// One step of a roll.
    pub(super) fn roll(&mut self, delta: f32, mut roll: Roll, wish: Vector2) {
        if self.update_water() {
            self.mode = Mode::Walk;
            self.after_change();
            return;
        }
        let level = roll.step(Vec2::new(wish.x, wish.y), delta, &self.flow_params());
        let on_floor = self.base().is_on_floor();
        let mut velocity = Vector3::new(level.x, self.base().get_velocity().y, level.y);
        if on_floor {
            velocity.y = velocity.y.max(0.0);
        } else {
            velocity.y = (velocity.y - self.fall_acceleration * delta).max(-self.max_fall_speed);
        }
        // The jump out of a roll.
        let gait = self.gait_profile();
        let jumps = roll.part() > 0.35
            && gait.can_jump()
            && (on_floor || self.air_time < self.coyote_time)
            && self.presses.take_jump(self.jump_buffer_time);
        if jumps {
            let height = self.jump_height * gait.jump_scale * (1.0 - self.ground_slow * 0.8);
            velocity.y = jump_speed(height, self.fall_acceleration);
            self.event("jump");
        }
        self.base_mut().set_velocity(velocity);
        self.base_mut().move_and_slide();
        let after = self.base().get_velocity();
        if self.flow_fails {
            if self.meet_wall(delta, to_glam(velocity), wish, on_floor) {
                return;
            }
        } else if impact(to_glam(velocity), to_glam(after)) >= self.tumble_params().impact_speed {
            self.mode = Mode::Walk;
            self.start_tumble(velocity, "wall");
            return;
        }
        self.stay_above_ground();
        self.turn_to(roll.yaw, delta);
        if self.base().is_on_floor() {
            self.air_time = 0.0;
        } else {
            self.air_time += delta;
        }
        // A wall in the way stops the roll early.
        let moved = Vector2::new(after.x, after.z).length();
        roll.speed = roll.speed.min(moved.max(0.6 * roll.speed));
        let fell = self.air_time > OFF_GROUND_S;
        if !(jumps || fell || roll.is_done() || moved < 0.4) {
            self.mode = Mode::Roll(roll);
            return;
        }
        self.mode = Mode::Walk;
        let air_time = self.air_time;
        self.after_change();
        self.air_time = air_time;
        if jumps || fell {
            return;
        }
        // The player holds the button: the roll goes on as a slide.
        let normal = to_glam(self.base().get_floor_normal());
        let down = slope_angle(normal).to_degrees() > self.tuck_slide_degrees * 0.5;
        if self.flow_slide && self.dive_down && (down || moved > self.walk_speed * 1.5) {
            let v = to_glam(after);
            self.start_slide(v - normal * v.dot(normal), normal, "roll");
        }
    }

    /// Turns the body toward an angle around Y, as fast as in a walk. A belly
    /// on the ground turns slowly.
    pub(super) fn turn_to(&mut self, wanted: f32, delta: f32) {
        let crawls = self.limbs.legs() == 0 && !self.is_ball() && self.base().is_on_floor();
        let part = if crawls { 0.33 } else { 1.0 };
        let step = self.turn_speed_degrees.to_radians() * part * delta;
        self.yaw += angle_difference(self.yaw, wanted).clamp(-step, step);
    }

    /// The way out of a tumble that still moves. The tuck button turns it into
    /// a roll or a slide near the ground, and puts the bear on its feet in the
    /// air. With the stick, a slow tumble ends at once. Gives true if the
    /// tumble is over. `at` is the middle of the body.
    pub(super) fn try_recover(&mut self, at: Vector3, velocity: Vector3) -> bool {
        if !self.flow_tumble || self.settle.time < self.recover_seconds {
            return false;
        }
        let tuck = self.presses.tucked(self.tuck_window * 1.5);
        // The stick alone takes longer than the button.
        let slow = if self.flow_fails { 2.7 } else { 1.5 };
        let wants =
            self.last_wish.length() > 0.3 && self.settle.time >= self.recover_seconds * slow;
        let eager = wants && velocity.length() < self.recover_walk_speed;
        if !tuck && !wants {
            return false;
        }
        let from = to_glam(at) + Vec3::Y * 0.1;
        let below = self
            .surface()
            .and_then(|mut s| s.cast(from, from - Vec3::Y * 0.55));
        let v = to_glam(velocity);
        let Some(hit) = below else {
            if !tuck {
                return false;
            }
            // In the air: the bear turns upright and falls on its feet.
            self.presses.take_tuck(1.0);
            self.get_up(true);
            self.event("recover:air");
            self.base_mut().set_velocity(velocity);
            self.thrown = Some(Vector2::new(velocity.x, velocity.z));
            return true;
        };
        let along = v - hit.normal * v.dot(hit.normal);
        let slope = slope_angle(hit.normal).to_degrees();
        let steep = slope > self.max_slope_degrees;
        // On a long steep face, the stick is enough to sit down and slide.
        // In a fast fall down it, the button does it at once. The stick takes
        // longer.
        let calm = tuck
            || !self.flow_fails
            || velocity.length() < self.recover_walk_speed
            || self.settle.time > self.recover_face_seconds;
        let slides = self.flow_slide && slope < SLIDE_MAX_DEGREES && calm;
        if if steep { !slides } else { !tuck && !eager } {
            return false;
        }
        self.get_up(false);
        let kept = along * self.recover_keep.clamp(0.0, 1.0);
        if kept.length() > 0.5 {
            self.yaw = kept.x.atan2(kept.z);
        }
        self.regrab_left = 0.0;
        if steep || (tuck && self.flow_slide && slope > self.tuck_slide_degrees && along.y < -0.5) {
            self.event("recover:slide");
            // The paws that catch the face take the speed of a long fall.
            let along = along.clamp_length_max(self.knock_sit.max(1.0));
            self.start_slide(along, hit.normal, "tumble");
        } else if tuck && self.flow_roll {
            self.event("recover:roll");
            // A bear that hardly moves rolls the way of the stick.
            let way = Vec2::new(kept.x, kept.z);
            let wish = Vec2::new(self.last_wish.x, self.last_wish.y);
            let way = if way.length() < 0.5 { wish } else { way };
            self.start_roll(way, "tumble");
        } else {
            self.event("recover:walk");
            self.base_mut()
                .set_velocity(Vector3::new(kept.x, 0.0, kept.z));
        }
        true
    }

    /// A step in the way of a bear on its feet. It walks up a low step
    /// without a stop, and it scrambles onto a higher one. Gives true if the
    /// scramble starts.
    pub(super) fn try_step(&mut self, velocity: &mut Vector3, wish: Vector2, delta: f32) -> bool {
        let on_floor = self.base().is_on_floor();
        if !self.flow_steps || wish == Vector2::ZERO || velocity.y > 0.5 {
            return false;
        }
        let way = Vector3::new(wish.x, 0.0, wish.y).normalized();
        let level = Vector3::new(velocity.x, 0.0, velocity.z);
        let reach = (level.dot(way) * delta).max(0.02);
        let from = self.base().get_global_transform();
        let mut hit = KinematicCollision3D::new_gd();
        let blocked = self
            .base_mut()
            .test_move_ex(from.translated(Vector3::UP * 0.015), way * reach)
            .collision(&hit)
            .done();
        if !blocked {
            return false;
        }
        let normal = hit.get_normal();
        let max_slope = self.max_slope_degrees.to_radians();
        if normal.angle_to(Vector3::UP) <= max_slope || normal.dot(way) > -0.3 {
            return false;
        }
        // The feet or the arms lift the bear. With fewer of them, less.
        let limbs = self.limbs;
        let lift = match (limbs.legs(), limbs.arms()) {
            (2, _) => 1.0,
            (1, _) => 0.8,
            (_, 0) => 0.0,
            (_, _) => 0.5,
        };
        let low = self.step_height.max(0.0) * lift;
        let high = if on_floor && limbs.legs() + limbs.arms() >= 2 {
            self.vault_height.max(0.0) * lift
        } else {
            0.0
        };
        let most = low.max(high);
        let feet = to_glam(from.origin);
        let dir = to_glam(way);
        let max_slope = self.max_slope_degrees.to_radians();
        let Some(mut surface) = self.surface() else {
            return false;
        };
        let mut top = |ahead: f32| {
            let at = feet + dir * ahead;
            surface
                .cast(at + Vec3::Y * (most + 0.04), at - Vec3::Y * 0.02)
                .filter(|h| h.normal.angle_between(Vec3::Y) <= max_slope)
                .map(|h| h.point)
        };
        let Some(edge) = top(RADIUS + 0.04) else {
            return false;
        };
        let rise = edge.y - feet.y;
        if rise < 0.01 || rise > most {
            return false;
        }
        let speed = level.length();
        let seconds = 0.12 + rise * 0.8;
        let far = speed * seconds * 0.9;
        let to = if rise <= low {
            feet + Vec3::Y * (rise + 0.004) + dir * 0.06
        } else {
            // A fast bear lands farther on, if the top goes on.
            let near = RADIUS + 0.05;
            top(far.max(near))
                .filter(|p| (p.y - edge.y).abs() < 0.05)
                .unwrap_or(edge + dir * 0.01)
        };
        // The room over the step.
        let up = Vector3::UP * (to.y - feet.y + 0.015);
        let ahead = to_godot(Vec3::new(to.x - feet.x, 0.0, to.z - feet.z));
        hit = KinematicCollision3D::new_gd();
        if self.base_mut().test_move(from, up)
            || self
                .base_mut()
                .test_move_ex(from.translated(up), ahead)
                .collision(&hit)
                .done()
        {
            return false;
        }
        if rise > low {
            self.event(&format!("vault:{rise:.2}m"));
            self.start_mantle(to_godot(to), to_glam(level), seconds);
            return true;
        }
        self.beside = None;
        self.step_gap += feet - to;
        self.base_mut().set_global_position(to_godot(to));
        // The way up costs a little speed.
        let keep = (1.0 - rise * self.step_cost.max(0.0)).clamp(0.3, 1.0);
        velocity.x *= keep;
        velocity.z *= keep;
        velocity.y = 0.0;
        self.event(&format!("step:{rise:.2}m"));
        false
    }

    /// A bear that runs at the foot of an overhang, or up a slope along a wall,
    /// goes on along the rock. Godot stops a body there.
    pub(super) fn go_beside(&mut self, velocity: &mut Vector3, delta: f32) {
        let Some((rock, left)) = self.beside else {
            return;
        };
        self.beside = (left > delta).then_some((rock, left - delta));
        let floor = to_glam(self.base().get_floor_normal());
        let v = to_glam(*velocity);
        if let Some(along) = along_rock(v, floor, rock) {
            velocity.x = along.x;
            velocity.z = along.z;
        }
    }

    /// A bear in a corner stands still, and does not shake.
    pub(super) fn stands_in_corner(&mut self, velocity: &mut Vector3, wish: Vector2) {
        let place = to_glam(self.base().get_global_position());
        if self.corner.stands(Vec2::new(wish.x, wish.y), place) {
            velocity.x = 0.0;
            velocity.z = 0.0;
        }
    }

    /// Finds out if a bear that wants to run at `speed` stays where it is.
    pub(super) fn look_corner(&mut self, from: Vector3, wish: Vector2, speed: f32, delta: f32) {
        let place = self.base().get_global_position();
        let moved = place - from;
        let far = Vec2::new(moved.x, moved.z).length();
        let stuck = far <= 0.1 * speed * delta;
        let wish = Vec2::new(wish.x, wish.y);
        self.corner.push(wish, to_glam(place), stuck, delta);
    }

    /// Finds the rock that took most of the speed of the last move.
    pub(super) fn look_beside(&mut self, before: Vec3) {
        let after = to_glam(self.base().get_velocity());
        let level = |v: Vec3| Vec2::new(v.x, v.z).length();
        if level(before) < 0.05 || level(after) > 0.6 * level(before) {
            return;
        }
        let steep = self.max_slope_degrees.to_radians();
        let mut most = 0.0;
        for i in 0..self.base().get_slide_collision_count() {
            let Some(c) = self.base_mut().get_slide_collision(i) else {
                continue;
            };
            let n = to_glam(c.get_normal());
            let into = -before.dot(n);
            if slope_angle(n) > steep && into > most {
                most = into;
                self.beside = Some((n, BESIDE_S));
            }
        }
        // The part of the speed along the rock stays.
        let floor = to_glam(self.base().get_floor_normal());
        if let Some(along) = self
            .beside
            .filter(|_| most > 0.0)
            .and_then(|(rock, _)| along_rock(before, floor, rock))
        {
            if level(along) > level(after) {
                let y = self.base().get_velocity().y;
                self.base_mut()
                    .set_velocity(Vector3::new(along.x, y, along.z));
            }
        }
    }

    /// Tells if a bear on a wall has no room to stand on the edge above it.
    pub(super) fn no_room_up_there(&mut self, feet: Vec3) -> bool {
        let now = to_glam(self.base().get_global_position());
        feet.y > now.y + 0.05 && !self.fits(feet + Vec3::Y * 0.03)
    }

    /// Tells if the body of the bear has room with its feet at this place.
    fn fits(&mut self, feet: Vec3) -> bool {
        let shape = self
            .fit_shape
            .get_or_insert_with(|| {
                let mut capsule = CapsuleShape3D::new_gd();
                capsule.set_radius(RADIUS - 0.015);
                capsule.set_height(HALF_HEIGHT * 2.0 - 0.03);
                capsule
            })
            .clone();
        let me = self.base().get_rid();
        let mask = self.base().get_collision_mask();
        let Some(mut space) = self
            .base()
            .get_world_3d()
            .and_then(|w| w.get_direct_space_state())
        else {
            return true;
        };
        let mut query = PhysicsShapeQueryParameters3D::new_gd();
        query.set_shape(&shape);
        query.set_collision_mask(mask);
        query.set_exclude(&Array::from(&[me]));
        query.set_transform(Transform3D::new(
            Basis::IDENTITY,
            to_godot(feet + Vec3::Y * HALF_HEIGHT),
        ));
        space
            .intersect_shape_ex(&query)
            .max_results(1)
            .done()
            .is_empty()
    }

    /// Goes over an edge on a smooth way: it starts with the speed that the
    /// bear has and ends with the speed that the stick asks for.
    pub(super) fn start_mantle(&mut self, to: Vector3, start: Vec3, seconds: f32) {
        // The rock that was beside the bear stays below.
        self.beside = None;
        let from = self.base().get_global_position();
        let end = if self.flow_edges {
            self.edge_exit(to_glam(to - from))
        } else {
            Vec3::ZERO
        };
        let start = if self.flow_edges { start } else { Vec3::ZERO };
        self.mantle_path = Path::new(to_glam(from), to_glam(to), start, end, seconds);
        self.base_mut().set_velocity(Vector3::ZERO);
        self.mode = Mode::Mantle { time: 0.0 };
        // It moves in this step, so the bear does not stop for one step.
        if self.flow_edges {
            let delta = self.base().get_physics_process_delta_time() as f32;
            self.mantle(delta, 0.0);
        }
    }

    /// The speed at the end of a mantle: the walk of the stick, if it points
    /// over the edge.
    fn edge_exit(&self, way: Vec3) -> Vec3 {
        let wish = Vec3::new(self.last_wish.x, 0.0, self.last_wish.y);
        let ahead = Vec3::new(way.x, 0.0, way.z).normalize_or_zero();
        if wish.dot(ahead) < 0.2 * wish.length() || wish.length() < 0.1 {
            return Vec3::ZERO;
        }
        let speed = if self.jog_down && !self.exhausted {
            self.jog_speed
        } else {
            self.walk_speed
        };
        wish * speed * self.gait_profile().speed_scale
    }

    /// One step of the way over an edge.
    pub(super) fn mantle(&mut self, delta: f32, time: f32) {
        let time = time + delta;
        let path = self.mantle_path;
        // A small arc lifts the feet above the edge.
        let part = (time / path.seconds).clamp(0.0, 1.0);
        // It starts and ends with no jerk.
        let lift = (part * std::f32::consts::PI).sin().powi(2) * 0.04;
        let position = path.at(time) + Vec3::Y * lift;
        self.base_mut().set_global_position(to_godot(position));
        self.base_mut().set_velocity(Vector3::ZERO);
        if part < 1.0 {
            self.mode = Mode::Mantle { time };
            return;
        }
        self.mode = Mode::Walk;
        self.after_change();
        self.base_mut().set_velocity(to_godot(path.end));
    }

    /// Writes what the animation reads about this step.
    /// The distance to a wall that the bear runs or falls into in the next
    /// 0.3 s, and the normal of the wall.
    fn wall_ahead(&mut self, velocity: Vec3) -> Option<(f32, Vec3)> {
        let level = Vec3::new(velocity.x, 0.0, velocity.z);
        if level.length() < 0.5 || !self.gait_profile().climb.can_climb {
            return None;
        }
        let way = level.normalize();
        let centre = to_glam(self.base().get_global_position()) + Vec3::Y * HALF_HEIGHT;
        let far = RADIUS + level.length() * 0.4;
        let steep = self.max_slope_degrees.to_radians();
        let hit = self.surface()?.cast(centre, centre + way * far)?;
        let faces = slope_angle(hit.normal) > steep && way.dot(hit.normal) < -0.3;
        faces.then(|| ((hit.point - centre).length() - RADIUS, hit.normal))
    }

    pub(super) fn update_view(&mut self, delta: f32) {
        let velocity = match self.mode {
            Mode::Climb(climb) => climb.velocity(),
            Mode::Slide(slide) => slide.velocity,
            Mode::Mantle { time } => {
                let e = delta.max(1e-3);
                (self.mantle_path.at(time) - self.mantle_path.at(time - e)) / e
            }
            _ => to_glam(self.base().get_velocity()),
        };
        let on_floor = self.base().is_on_floor();
        let level = Vec2::new(velocity.x, velocity.z).length();
        let state = match self.mode {
            Mode::Tumble => MoveState::Tumble,
            Mode::Climb(_) => MoveState::Climb,
            Mode::Mantle { .. } => MoveState::Mantle,
            Mode::Slide(_) => MoveState::Slide,
            Mode::Roll(_) => MoveState::Roll,
            Mode::Walk if self.diving => MoveState::Dive,
            Mode::Walk if self.swimming => MoveState::Swim,
            // One step over a bump is not a fall.
            Mode::Walk if !on_floor && (self.air_time > 0.05 || velocity.y > 1.0) => MoveState::Air,
            Mode::Walk => {
                let scale = self.gait_profile().speed_scale;
                if level > (self.walk_speed + self.jog_speed) * 0.5 * scale {
                    MoveState::Run
                } else if level > 0.05 {
                    MoveState::Walk
                } else {
                    MoveState::Stand
                }
            }
        };
        let drop = if state == MoveState::Air {
            let feet = to_glam(self.base().get_global_position()) + Vec3::Y * 0.05;
            self.surface()
                .and_then(|mut s| s.cast(feet, feet - Vec3::Y * 3.05))
                .map_or(3.0, |hit| (feet.y - 0.05 - hit.point.y).max(0.0))
        } else {
            0.0
        };
        let feet_y = self.base().get_global_position().y;
        let water = self
            .water
            .filter(|w| state == MoveState::Air && w.depth > 0.15 && w.level < feet_y)
            .map_or(f32::INFINITY, |w| feet_y - w.level);
        // The paws reach for a wall before the body gets there.
        let wall = if matches!(state, MoveState::Walk | MoveState::Run | MoveState::Air) {
            self.wall_ahead(velocity)
        } else {
            None
        };
        let normal = match self.mode {
            Mode::Climb(climb) => climb.normal,
            Mode::Slide(slide) => slide.normal,
            _ if on_floor => to_glam(self.base().get_floor_normal()),
            _ => Vec3::Y,
        };
        let feet = self.base().get_global_position();
        let relief = match self.mode {
            Mode::Slide(_) => self.relief_under(feet).y,
            _ => 0.0,
        };
        let wish = Vec2::new(self.last_wish.x, self.last_wish.y);
        let yaw = self.yaw;
        let jog = self.jog_down;
        let last_yaw = std::mem::replace(&mut self.view_yaw, yaw);
        let mantle = self.mantle_path.seconds;
        let rise = self.mantle_path.to.y - self.mantle_path.from.y;
        if !matches!(self.mode, Mode::Walk) || self.swimming {
            self.balance = Balance::default();
        }
        let balance = self.balance;
        let mode = self.mode;
        let bonk = self
            .stagger
            .map_or(0.0, |s| 1.0 - s.time / s.seconds.max(0.05));
        // A ball that nearly stands comes upright and looks for its limbs.
        let level = Vec2::new(velocity.x, velocity.z).length();
        let state = match state {
            MoveState::Swim | MoveState::Tumble => state,
            _ if self.is_ball() && level > 0.5 => MoveState::Ball,
            _ => state,
        };
        let limb_near = self.near_limb;
        let flat = self.flat.is_some();
        let last_relief = std::mem::replace(&mut self.last_relief, relief);
        let view = &mut self.view;
        view.enter(state, delta);
        view.acceleration = (velocity - view.velocity) / delta.max(1e-4);
        view.velocity = velocity;
        view.wish = wish;
        view.jog = jog;
        view.turn = angle_difference(last_yaw, yaw) / delta.max(1e-4);
        view.normal = normal;
        view.drop = drop;
        view.water = water;
        (view.wall, view.wall_normal) = wall.unwrap_or((f32::INFINITY, Vec3::Y));
        view.rise = match mode {
            Mode::Mantle { .. } => rise,
            _ => 0.0,
        };
        view.land_age += delta;
        view.hit_age += delta;
        view.bonk = bonk;
        view.flat = flat;
        view.limb_near = limb_near;
        view.scramble = matches!(mode, Mode::Climb(c) if c.scramble > 0.35);
        view.blocked = matches!(mode, Mode::Climb(c) if c.blocked > 0.35);
        view.balance = balance.level;
        view.tip = balance.tip;
        view.stumble = balance.stumble > 0.0;
        // The cups and clefts that the eye sees are bumps too.
        view.bump = match mode {
            Mode::Slide(slide) => {
                slide.bump + ((relief - last_relief).abs() / delta.max(1e-3)).min(2.0)
            }
            _ => 0.0,
        };
        let heading = Vec2::new(velocity.x, velocity.z).normalize_or_zero();
        view.side = match state {
            MoveState::Slide | MoveState::Swim | MoveState::Dive => wish.perp_dot(heading),
            _ => 0.0,
        };
        view.ashore = match (state, view.before) {
            (MoveState::Swim | MoveState::Dive, _) => 1.0,
            (MoveState::Stand | MoveState::Walk | MoveState::Run | MoveState::Air, _) => {
                (view.ashore - delta / 0.3).max(0.0)
            }
            _ => 0.0,
        };
        view.part = match mode {
            Mode::Roll(roll) => roll.part(),
            Mode::Mantle { time } => (time / mantle.max(0.01)).clamp(0.0, 1.0),
            _ => 0.0,
        };
        (view.tuck, view.brake) = match mode {
            Mode::Slide(slide) => (slide.tuck, slide.brake),
            Mode::Walk if on_floor => {
                // The feet brake when the stick points back, or not at all.
                let way = Vec2::new(velocity.x, velocity.z).normalize_or_zero();
                let back = if wish.length() < 0.1 {
                    0.6
                } else {
                    (-wish.dot(way)).max(0.0)
                };
                (false, (back * level / 3.0).clamp(0.0, 1.0))
            }
            _ => (false, 0.0),
        };
    }
}

//! The swim of the bear (S-163): the water at the feet, the float and the
//! paddle, the pull-up onto a bank, the splash and the wet fur. The rules
//! are in `swim.rs` and `wetness.rs` (plain Rust, with tests). This file
//! only reads the world and moves the body.

use super::*;
use crate::anim_swim::SwimMove;
use crate::bear_shape::PartId;
use crate::swim::{plan_bank, swim_step, BankProbe, SwimInput};
use crate::wetness::WetParams;
use godot::classes::base_material_3d::{
    Flags as MaterialFlags, ShadingMode, TextureParam, Transparency,
};
use godot::classes::cpu_particles_3d::EmissionShape;
use godot::classes::image::Format;
use godot::classes::{Curve, Gradient, Image, ImageTexture, PlaneMesh};

/// A stream this fast against the bear makes it reach for the rock, in m/s, and
/// its paws reach this far from the middle of the body, in meters.
const STREAM_SPEED: f32 = 0.2;
const STREAM_REACH_M: f32 = 0.38;
/// A stream this fast takes the bear off its feet, in m/s.
const FAST_STREAM: f32 = 2.0;
/// The bear follows a surface that goes down or up at most this fast, in m/s.
const LEVEL_FALLS: (f32, f32) = (8.0, 2.0);
/// Falling water steeper than this (the down part of its way) dunks a bear.
const PLUNGE: f32 = 0.7;

impl BfBear {
    /// Gives the tuning values of the swim from the exported fields.
    pub(super) fn swim_params(&self) -> SwimParams {
        SwimParams {
            shallow_below_m: self.shallow_depth_m,
            swim_in_m: self.swim_depth_m,
            swim_out_m: self.swim_out_depth_m,
            wade_speed_part: self.wade_speed_part,
            walk_thick_slow: self.walk_thick_slow,
            float_line_m: self.float_line_m,
            soaked_extra_m: self.soaked_extra_m,
            float_spring: self.float_spring,
            float_damping: self.float_damping,
            float_thick_damping: self.float_thick_damping,
            float_max_rise_speed: self.float_max_rise_speed,
            paddle_speed: self.paddle_speed,
            paddle_jog_speed: self.paddle_jog_speed,
            tired_paddle_speed: self.tired_paddle_speed,
            thick_speed_part: self.thick_speed_part,
            paddle_acceleration: self.paddle_acceleration,
            thick_accel_loss: self.thick_accel_loss,
            water_drag: self.water_drag,
            glide_fade: if self.flow_water {
                self.glide_fade
            } else {
                0.0
            },
            glide_fade_under: if self.flow_water {
                self.glide_fade_under
            } else {
                0.0
            },
            glide_turn: self.glide_turn_degrees.to_radians(),
            thick_drag: self.thick_drag,
            thick_paddle_viscosity: self.thick_paddle_viscosity,
            thick_paddle_stamina_seconds: self.thick_paddle_stamina_seconds,
            jog_stamina_seconds: self.jog_stamina_seconds,
            swim_recover_seconds: self.swim_recover_seconds,
            regrab_part: self.regrab_stamina_part,
            bank_max_m: self.bank_max_m,
            bank_min_m: SwimParams::default().bank_min_m,
            bank_pull_seconds: self.bank_pull_seconds,
            bank_thick_extra: self.bank_thick_extra,
            bank_stuck_seconds: self.bank_stuck_seconds,
            dive_min_depth_m: self.dive_min_depth_m,
            dive_speed: self.dive_speed,
            rise_speed: self.rise_speed,
            under_speed: self.under_speed,
            under_jog_speed: self.under_jog_speed,
            drift_up_speed: self.drift_up_speed,
            dive_acceleration: self.dive_acceleration,
            arm_share: self.swim_arm_share,
            leg_share: self.swim_leg_share,
        }
    }

    fn wet_params(&self) -> WetParams {
        WetParams {
            wet_seconds: self.wet_seconds,
            dry_seconds: self.dry_seconds,
            cave_dry_factor: self.cave_dry_factor,
        }
    }

    /// Puts the feet of the bear at the float line of the water, if they
    /// are lower, and stops it there (after a teleport into water). The
    /// next step starts the swim.
    pub(super) fn float_to_surface(&mut self, level: f32, density: f32) {
        let line = swim::float_line(self.wet.mean(), density, &self.swim_params());
        let mut at = self.base().get_global_position();
        at.y = swim::surface_feet_y(at.y, level, line);
        self.base_mut().set_global_position(at);
        self.base_mut().set_velocity(Vector3::ZERO);
        self.read_water();
    }

    /// Reads the water at the feet.
    pub(super) fn read_water(&mut self) {
        let feet = self.base().get_global_position();
        self.water = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|t| t.try_cast::<BfTerrain>().ok())
            .and_then(|t| t.bind().water_at_point(feet.x, feet.y, feet.z, 1.5));
    }

    /// Finds the water state of the feet. Starts or ends the swim.
    /// Gives true if the bear floats now.
    pub(super) fn update_water(&mut self) -> bool {
        let mut p = self.swim_params();
        // In a fast stream, a bear that swims finds no hold for its feet.
        if self
            .water
            .is_some_and(|w| w.flow[0].hypot(w.flow[1]) > FAST_STREAM)
        {
            p.swim_out_m *= 0.55;
        }
        let feet_y = self.base().get_global_position().y;
        let (depth, below, density) = match self.water {
            Some(w) => (Some(w.depth), w.level - feet_y, w.density),
            None => (None, 0.0, 1.0),
        };
        let line = swim::float_line(self.wet.mean(), density, &p);
        let was_swimming = self.swimming;
        // A leap takes the bear out of the water.
        if self.leap_left > 0.0 && self.base().get_velocity().y > 0.0 {
            self.water_state = WaterState::Dry;
            return false;
        }
        let falls_away = self.swimming
            && !self.base().is_on_floor()
            && self.water.is_some_and(|w| w.flow != [0.0; 2]);
        let slack = if falls_away {
            swim::OUT_OF_WATER_M
        } else {
            0.0
        };
        let state = swim::classify(depth, below + slack, self.swimming, line, &p);
        match (self.swimming, state == WaterState::Swim, self.water) {
            (false, true, Some(w)) => {
                // Wade in, or fall in from above.
                self.swimming = true;
                self.swim_level = None;
                self.swim_spin = 0.0;
                let mut velocity = self.base().get_velocity();
                let fastest = if self.flow_water {
                    self.plunge_speed
                } else {
                    self.water_entry_speed
                };
                velocity.y = velocity.y.max(-fastest.max(0.0));
                self.base_mut().set_velocity(velocity);
                self.thrown = None;
                self.event(&format!("swim_start:#{}:{}", w.number, w.kind));
                self.splash_burst();
            }
            (true, false, w) => {
                self.swimming = false;
                self.swim_level = None;
                self.event(if w.is_some() {
                    "swim_end:shallow"
                } else {
                    "swim_end:shore"
                });
            }
            _ => {}
        }
        let diving = self.swimming
            && depth.is_some_and(|depth| {
                swim::is_diving(self.diving, self.dive_down, below, depth, line, &p)
            });
        if diving != self.diving {
            self.diving = diving;
            if diving {
                self.event("dive_start");
            } else {
                self.event("dive_end");
                // A bear that swims up fast with the button held leaps on.
                if self.rise_down && self.base().get_velocity().y > 0.6 && self.leap() {
                    return false;
                }
            }
            self.splash_burst();
        }
        if was_swimming && !self.swimming {
            self.stand_up_from_water();
        }
        self.water_state = state;
        self.splash_update();
        self.swimming
    }

    /// A bear that leaves the water stands up. It lay on its belly, so its
    /// feet can be in the ground.
    fn stand_up_from_water(&mut self) {
        let mut at = self.base().get_global_position();
        if let Some(ground) = self.ground_height(at) {
            let lift = ground - at.y;
            if (0.0..0.3).contains(&lift) {
                at.y = ground;
                self.base_mut().set_global_position(at);
            }
        }
    }

    /// A leap out of the water, with the speed that the bear has. Gives true
    /// if the bear is in the air now.
    fn leap(&mut self) -> bool {
        let limbs = swim::limb_speed(self.limbs.arms(), self.limbs.legs(), &self.swim_params());
        let thin = self.water.is_some_and(|w| w.viscosity < 0.5);
        if !self.flow_water || self.exhausted || !thin || limbs < 0.3 {
            return false;
        }
        let mut velocity = self.base().get_velocity();
        let up = jump_speed(self.water_leap_height * limbs, self.fall_acceleration);
        velocity.y = velocity.y.max(up);
        self.base_mut().set_velocity(velocity);
        self.stamina = (self.stamina - self.water_leap_stamina.max(0.0)).max(0.0);
        self.leap_left = 0.3;
        self.leaps = true;
        self.swimming = false;
        self.diving = false;
        self.water_state = WaterState::Dry;
        self.after_change();
        self.presses.forget_jump();
        self.event("leap_water");
        self.splash_burst();
        true
    }

    /// One step of a bear that floats or dives: the float spring or the push
    /// up and down, the paddle, the viscosity, the current and the stamina
    /// (`swim::swim_step`). At the surface, then the bank: a low bank is a
    /// pull-up, a steep one a climb.
    pub(super) fn swim(&mut self, delta: f32, wish: Vector2, jog: bool) {
        let Some(w) = self.water else {
            return;
        };
        if !self.diving && self.presses.take_jump(self.jump_buffer_time) && self.leap() {
            self.base_mut().move_and_slide();
            return;
        }
        let p = self.swim_params();
        let feet = self.base().get_global_position();
        let mut velocity = self.base().get_velocity();
        let mut push = self.fall_push(delta, velocity);
        // Rapids push along their surface, and the float follows that. Only
        // water that falls from above pushes a bear that floats down.
        if !self.diving && push.y > -PLUNGE * push.length() {
            push.y = push.y.max(0.0);
        }
        velocity += push;
        let vertical = f32::from(self.rise_down) - f32::from(self.dive_down);
        let flow = self.flow_at_paws(delta, wish, &w);
        // The surface of a cascade goes down with the bear. A step to another
        // water is no way down.
        let last = self.swim_level.replace((w.number, w.level));
        let level_speed = last
            .filter(|(number, _)| *number == w.number && w.flow != [0.0; 2])
            .map_or(0.0, |(_, level)| (w.level - level) / delta.max(1e-4))
            .clamp(-LEVEL_FALLS.0, LEVEL_FALLS.1);
        let out = swim_step(
            &SwimInput {
                velocity: [velocity.x, velocity.y, velocity.z],
                feet_y: feet.y,
                level: w.level,
                level_speed,
                density: w.density,
                viscosity: w.viscosity,
                flow,
                wish: [wish.x, wish.y],
                jog,
                dive: self.diving.then_some(vertical),
                // A ball drifts to its limbs a little faster than it wriggles.
                speed_scale: swim::limb_speed(self.limbs.arms(), self.limbs.legs(), &p)
                    .max(if self.is_ball() { 0.5 } else { 0.0 }),
                wind: [self.wind.x, self.wind.z],
                wet: self.wet.mean(),
                stamina: self.stamina,
                exhausted: self.exhausted,
                dt: delta,
            },
            &p,
        );
        self.stamina = out.stamina;
        self.exhausted = out.exhausted;
        if out.became_tired {
            self.event("tired:swim");
        }
        self.paddling = out.paddling;
        self.swim_jog = jog && !self.exhausted;
        let v = out.velocity;
        let velocity = self.rope_tether(Vector3::new(v[0], v[1], v[2]), delta);
        self.base_mut().set_velocity(velocity);
        self.base_mut().move_and_slide();
        self.stay_above_ground();

        if wish != Vector2::ZERO {
            let wanted = wish.x.atan2(wish.y);
            let left = angle_difference(self.yaw, wanted);
            if self.flow_water {
                // The turn starts and ends softly.
                let most = self.swim_turn_degrees.to_radians();
                let ease = self.swim_turn_ease.to_radians().max(0.1) * delta;
                let want = (left * 9.0).clamp(-most, most);
                self.swim_spin += (want - self.swim_spin).clamp(-ease, ease);
                self.yaw += self.swim_spin * delta;
            } else {
                let step = self.turn_speed_degrees.to_radians() * delta;
                self.yaw += left.clamp(-step, step);
            }
        } else {
            self.swim_spin *= (-8.0 * delta).exp();
            self.yaw += self.swim_spin * delta;
        }
        self.air_time = 0.0;
        self.timers = JumpTimers::default();

        // Under water, the bear swims along a wall and does not grab it.
        if wish == Vector2::ZERO || self.diving {
            self.bank_stuck.update(delta, false, p.bank_stuck_seconds);
            return;
        }
        if self.try_bank(delta, wish, &w, &p) {
            return;
        }
        // A steep or high bank: the bear can grab it from the water.
        self.try_grab(delta, wish);
    }

    /// Gives the current that carries the bear. Against a stream, its paws
    /// pull it along the rock beside it or below it. This uses 3 ray casts at
    /// most, and none in still water.
    fn flow_at_paws(&mut self, delta: f32, wish: Vector2, w: &WaterAt) -> [f32; 2] {
        let flow = Vec2::from(w.flow);
        let way = Vec2::new(wish.x, wish.y).normalize_or_zero();
        let against = -way.dot(flow);
        let paws = self.limbs.arms() > 0 && !self.exhausted && self.stream_hold > 0.0;
        let holds = paws && against > STREAM_SPEED.max(0.3 * flow.length()) && {
            let body = to_glam(self.base().get_global_position()) + Vec3::Y * HALF_HEIGHT * 0.5;
            let side = Vec3::new(-way.y, 0.0, way.x) * STREAM_REACH_M;
            let ways = [side, -side, Vec3::NEG_Y * STREAM_REACH_M];
            self.surface().is_some_and(|mut rock| {
                let mut near = |to: Vec3| rock.cast(body, body + to).is_some();
                ways.into_iter().any(&mut near)
            })
        };
        if holds && self.stream_held == 0.0 {
            self.event("stream_hold");
        }
        let step = 4.0 * delta;
        self.stream_held += (f32::from(holds) - self.stream_held).clamp(-step, step);
        (flow * (1.0 - self.stream_hold.clamp(0.0, 1.0) * self.stream_held)).into()
    }

    /// What the strokes need to know (`anim_swim.rs`). The current carries
    /// the bear, so it does not count as a swim.
    pub(super) fn swim_move(&self) -> SwimMove {
        let v = self.base().get_velocity();
        let flow = self.water.map_or([0.0; 2], |w| w.flow);
        let full_speed = match (self.diving, self.swim_jog) {
            (true, true) => self.under_jog_speed,
            (true, false) => self.under_speed,
            (false, true) => self.paddle_jog_speed,
            (false, false) => self.paddle_speed,
        };
        SwimMove {
            under: self.diving,
            paddling: self.paddling,
            jog: self.swim_jog,
            velocity: Vec3::new(v.x - flow[0], v.y, v.z - flow[1]),
            full_speed,
        }
    }

    /// Turns the collision capsule with the body of a swimming bear, so that
    /// its head does not go into a wall. On land it stands.
    pub(super) fn turn_capsule(&mut self) {
        let pitch = self.model.as_ref().map_or(0.0, |m| m.bind().swim_pitch());
        let pitch = if self.swimming { pitch } else { 0.0 };
        let Some(shape) = &mut self.shape else {
            return;
        };
        let turn = if pitch.abs() < 0.01 {
            Basis::IDENTITY
        } else {
            Basis::from_axis_angle(Vector3::UP, self.yaw)
                * Basis::from_axis_angle(Vector3::RIGHT, pitch)
        };
        if shape.get_basis() != turn {
            shape.set_basis(turn);
        }
    }

    /// One step of a tumble in the water (S-170): each part of the ragdoll
    /// floats, and the river carries it. After `tumble_float_seconds` the
    /// bear swims from there. Gives true when the tumble ended.
    pub(super) fn tumble_in_water(&mut self, delta: f32, torso: Vector3) -> bool {
        let Some(w) = self.water else {
            return false;
        };
        let (gravity, drag) = (self.ragdoll_gravity(), self.part_water_drag);
        if let Some(ragdoll) = &mut self.ragdoll {
            ragdoll.water(&w, gravity, drag, delta);
        }
        if !swim::tumble_ends_in_water(torso.y - 0.05, w.level, w.depth, &self.swim_params()) {
            return false;
        }
        if self.float_time == 0.0 {
            self.splash_burst();
        }
        self.float_time += delta;
        if self.float_time < self.tumble_float_seconds.max(0.0) {
            return false;
        }
        self.float_time = 0.0;
        self.event(&format!("tumble_water:#{}", w.number));
        self.get_up(true);
        self.read_water();
        true
    }

    /// Looks for a bank ahead of a swimming bear. A low bank that the bear
    /// can walk on starts a pull-up (a mantle). Gives true if it did.
    /// A bear that pushes at a bank for `bank_stuck_seconds` and does not
    /// get out gives the event `bank_stuck`. This uses 2 ray casts at most.
    fn try_bank(&mut self, delta: f32, wish: Vector2, w: &WaterAt, p: &SwimParams) -> bool {
        let Some(mut surface) = self.surface() else {
            return false;
        };
        let feet = to_glam(self.base().get_global_position());
        let dir = Vec3::new(wish.x, 0.0, wish.y).normalize_or_zero();
        // A ray at the height of the body, below the surface: the face of
        // a bank hits it.
        let from = Vec3::new(feet.x, feet.y + 0.10, feet.z);
        let wall = surface.cast(from, from + dir * self.bank_reach_m.max(RADIUS + 0.02));
        let speed = self.base().get_velocity().length();
        let pushing = wall.is_some() && speed < 0.12;
        if self.bank_stuck.update(delta, pushing, p.bank_stuck_seconds) {
            self.event(&format!("bank_stuck:#{}", w.number));
        }
        let Some(wall) = wall else {
            return false;
        };
        // The top of the bank, just past the wall: a ray down from above.
        let past = wall.point + dir * (RADIUS + 0.03);
        let high = w.level + p.bank_max_m + 0.15;
        let top = surface.cast(
            Vec3::new(past.x, high, past.z),
            Vec3::new(past.x, w.level - 0.25, past.z),
        );
        let probe = BankProbe {
            wall_ahead: true,
            top_y: top.map(|h| h.point.y),
            top_normal_y: top.map_or(0.0, |h| h.normal.y),
        };
        let Some(plan) = plan_bank(&probe, w.level, w.viscosity, self.max_slope_degrees, p) else {
            return false;
        };
        let Some(top) = top else {
            return false;
        };
        if let Some(splash) = &mut self.splash {
            splash.set_emitting(false);
        }
        self.event(&format!("bank_exit:{:.2}m", plan.rise_m));
        self.event("swim_end:bank");
        self.swimming = false;
        self.bank_stuck = StuckTimer::default();
        self.yaw = wish.x.atan2(wish.y);
        let to = Vector3::new(top.point.x, top.point.y + 0.02, top.point.z);
        let speed = self.view.velocity;
        self.start_mantle(to, speed, plan.seconds);
        true
    }

    /// Makes the parts wet and dry, and gives the values to the model.
    /// A part is wet while its centre is below the surface. It dries with
    /// time, slower in a cave.
    pub(super) fn update_wet(&mut self, delta: f32) {
        if self.water.is_none() && self.wet.is_dry() && self.wet_shown == [0.0; PARTS] {
            return;
        }
        self.cave_check_left -= delta;
        if self.cave_check_left <= 0.0 {
            self.cave_check_left = 0.5;
            let c = self.base().get_global_position() + Vector3::new(0.0, HALF_HEIGHT, 0.0);
            self.in_cave = self
                .base()
                .get_tree()
                .get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|t| t.try_cast::<BfTerrain>().ok())
                .is_some_and(|t| t.bind().in_cave(c.x, c.y, c.z));
        }
        let mut below = [false; PARTS];
        let feet_y = self.base().get_global_position().y;
        if let (Some(w), Some(model)) = (self.water, &self.model) {
            // Only a bear near the surface can have a part below it.
            if feet_y < w.level + 0.5 {
                let model = model.bind();
                for (i, id) in PartId::ALL.iter().enumerate() {
                    if let Some(node) = model.part(*id) {
                        let centre = node.get_global_transform() * node.get_aabb().center();
                        below[i] = centre.y < w.level + self.wet_margin_m;
                    }
                }
            }
        }
        self.wet
            .update(&below, self.in_cave, delta, &self.wet_params());
        let changed = self
            .wet
            .parts
            .iter()
            .zip(&self.wet_shown)
            .any(|(a, b)| (a - b).abs() >= 0.02 || ((*a == 0.0) != (*b == 0.0)));
        if !changed {
            return;
        }
        self.wet_shown = self.wet.parts;
        if let Some(model) = &mut self.model {
            let mut model = model.bind_mut();
            for (id, wet) in PartId::ALL.iter().zip(self.wet.parts) {
                model.set_part_wet(GString::from(id.name()), wet);
            }
        }
    }

    /// Makes the splash: small pale drops that spring up from the feet.
    pub(super) fn make_splash(&mut self) -> Gd<CpuParticles3D> {
        let mut p = CpuParticles3D::new_alloc();
        p.set_name("Splash");
        p.set_as_top_level(true);
        p.set_emitting(false);
        p.set_amount(self.splash_amount.max(1));
        p.set_lifetime(0.55);
        p.set_use_local_coordinates(false);
        p.set_direction(Vector3::UP);
        p.set_spread(55.0);
        p.set_gravity(Vector3::new(0.0, -4.5, 0.0));
        p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 0.35);
        p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 0.9);
        p.set_param_min(Parameter::SCALE, 0.7);
        p.set_param_max(Parameter::SCALE, 1.4);
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::new(0.02, 0.02));
        let mut material = StandardMaterial3D::new_gd();
        material.set_billboard_mode(BillboardMode::PARTICLES);
        material.set_albedo(Color::from_rgba(0.9, 0.95, 1.0, 0.9));
        material.set_cull_mode(CullMode::DISABLED);
        // A drop is round and soft, not a square.
        material.set_transparency(Transparency::ALPHA);
        material.set_shading_mode(ShadingMode::UNSHADED);
        if let Some(texture) = drop_texture() {
            material.set_texture(TextureParam::ALBEDO, &texture);
        }
        quad.set_material(&material.upcast::<Material>());
        p.set_mesh(&quad);
        self.base_mut().add_child(&p);
        p
    }

    /// The splash runs while the bear wades or swims and moves.
    fn splash_update(&mut self) {
        let wet_move = {
            let v = self.base().get_velocity();
            Vector2::new(v.x, v.z).length() > 0.15
                && matches!(self.water_state, WaterState::Wade | WaterState::Swim)
                && !self.diving
        };
        let feet = self.base().get_global_position();
        let level = self.water.map(|w| w.level);
        let on = self.splash_amount > 0 && wet_move && level.is_some();
        if let Some(splash) = &mut self.splash {
            if let Some(level) = level {
                splash.set_global_position(Vector3::new(feet.x, level, feet.z));
            }
            if splash.is_emitting() != on {
                splash.set_emitting(on);
            }
        }
        self.trail_update(level);
    }

    /// The rings on the water around a floating bear, and the bubbles behind
    /// a bear that swims under it.
    fn trail_update(&mut self, level: Option<f32>) {
        let at = self.base().get_global_position() + Vector3::new(0.0, HALF_HEIGHT, 0.0);
        let level = level.filter(|_| self.swimming);
        let v = self.base().get_velocity();
        let flow = self.water.map_or([0.0; 2], |w| w.flow);
        let rel = Vector2::new(v.x - flow[0], v.z - flow[1]).length();
        let rings_on = self.ring_amount > 0 && level.is_some() && !self.diving;
        if let (Some(rings), Some(level)) = (&mut self.rings, level) {
            rings.set_global_position(Vector3::new(at.x, level + RING_ABOVE_M, at.z));
            // A bear that rests makes few rings. The river takes them along.
            rings.set_speed_scale(if rel > 0.2 { 1.0 } else { 0.4 });
            let along = Vector3::new(flow[0], 0.0, flow[1]);
            let speed = along.length();
            rings.set_direction(if speed > 0.01 {
                along / speed
            } else {
                Vector3::RIGHT
            });
            rings.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, speed);
            rings.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, speed);
        }
        if let Some(rings) = &mut self.rings {
            if rings.is_emitting() != rings_on {
                rings.set_emitting(rings_on);
            }
        }
        // A bubble must not come out of the water.
        let bubbles_on = self.bubble_amount > 0
            && self.diving
            && self.paddling
            && level.is_some_and(|l| l - at.y > 0.55);
        if let Some(bubbles) = &mut self.bubbles {
            bubbles.set_global_position(at);
            if bubbles.is_emitting() != bubbles_on {
                bubbles.set_emitting(bubbles_on);
            }
        }
    }

    /// Makes the bubbles: small rings of light that go up behind the bear.
    pub(super) fn make_bubbles(&mut self) -> Gd<CpuParticles3D> {
        let mut p = CpuParticles3D::new_alloc();
        p.set_name("Bubbles");
        p.set_as_top_level(true);
        p.set_emitting(false);
        p.set_amount(self.bubble_amount.max(1));
        p.set_lifetime(1.1);
        p.set_randomness_ratio(0.5);
        p.set_use_local_coordinates(false);
        p.set_emission_shape(EmissionShape::SPHERE);
        p.set_emission_sphere_radius(0.09);
        p.set_direction(Vector3::UP);
        p.set_spread(40.0);
        p.set_gravity(Vector3::new(0.0, 0.35, 0.0));
        p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 0.05);
        p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 0.18);
        p.set_param_min(Parameter::SCALE, 0.35);
        p.set_param_max(Parameter::SCALE, 1.0);
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::new(0.026, 0.026));
        let mut material = water_material(ring_texture(0.62, 0.3, 0.18), 0.75);
        material.set_billboard_mode(BillboardMode::PARTICLES);
        material.set_render_priority(crate::under_water::OVER_VIEW_PRIORITY);
        quad.set_material(&material.upcast::<Material>());
        p.set_mesh(&quad);
        self.base_mut().add_child(&p);
        p
    }

    /// Makes the rings on the water: flat, they grow and fade.
    pub(super) fn make_rings(&mut self) -> Gd<CpuParticles3D> {
        let mut p = CpuParticles3D::new_alloc();
        p.set_name("Rings");
        p.set_as_top_level(true);
        p.set_emitting(false);
        p.set_amount(self.ring_amount.max(1));
        p.set_lifetime(1.7);
        p.set_use_local_coordinates(false);
        p.set_emission_shape(EmissionShape::SPHERE);
        p.set_emission_sphere_radius(0.001);
        p.set_gravity(Vector3::ZERO);
        p.set_spread(0.0);
        let mut grow = Curve::new_gd();
        grow.add_point(Vector2::new(0.0, 0.22));
        grow.add_point(Vector2::new(1.0, 1.0));
        p.set_param_curve(Parameter::SCALE, &grow);
        let mut fade = Gradient::new_gd();
        fade.set_color(0, Color::from_rgba(1.0, 1.0, 1.0, 1.0));
        fade.set_color(1, Color::from_rgba(1.0, 1.0, 1.0, 0.0));
        p.set_color_ramp(&fade);
        let mut plane = PlaneMesh::new_gd();
        plane.set_size(Vector2::new(0.85, 0.85));
        let mut material = water_material(ring_texture(0.88, 0.11, 0.0), 0.17);
        material.set_render_priority(1);
        plane.set_material(&material.upcast::<Material>());
        p.set_mesh(&plane);
        self.base_mut().add_child(&p);
        p
    }

    /// One burst of the splash, where the bear falls into the water.
    fn splash_burst(&mut self) {
        let Some(w) = self.water else {
            return;
        };
        let feet = self.base().get_global_position();
        if let Some(splash) = &mut self.splash {
            if self.splash_amount > 0 {
                splash.set_global_position(Vector3::new(feet.x, w.level, feet.z));
                splash.restart();
                splash.set_emitting(true);
            }
        }
    }
}

/// The rings lie this far above the water, in metres.
const RING_ABOVE_M: f32 = 0.012;

/// A pale material with no light of its own, for the rings and the bubbles.
fn water_material(texture: Option<Gd<ImageTexture>>, alpha: f32) -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(Color::from_rgba(0.9, 0.95, 1.0, alpha));
    material.set_cull_mode(CullMode::DISABLED);
    material.set_transparency(Transparency::ALPHA);
    material.set_shading_mode(ShadingMode::UNSHADED);
    material.set_flag(MaterialFlags::ALBEDO_FROM_VERTEX_COLOR, true);
    if let Some(texture) = texture {
        material.set_texture(TextureParam::ALBEDO, &texture);
    }
    material
}

/// A white ring (64 x 64 pixels): its radius and its width as parts of half
/// the picture, and how much the inside shows.
fn ring_texture(radius: f32, width: f32, inside: f32) -> Option<Gd<ImageTexture>> {
    alpha_texture(64, |r| {
        let line = 1.0 - ((r - radius).abs() / width.max(0.01)).min(1.0);
        line.max(if r < radius { inside } else { 0.0 })
    })
}

/// A soft round drop: white, with an alpha that falls from the middle to
/// the edge (16 × 16 pixels).
pub(super) fn drop_texture() -> Option<Gd<ImageTexture>> {
    alpha_texture(16, |r| (1.0 - r).max(0.0).sqrt())
}

/// A white round picture of `n` x `n` pixels. `alpha` gives the alpha from the
/// distance to the middle (1 at the edge).
fn alpha_texture(n: usize, alpha: impl Fn(f32) -> f32) -> Option<Gd<ImageTexture>> {
    let half = n as f32 * 0.5;
    let mut bytes = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let a = alpha((dx * dx + dy * dy).sqrt() / half).clamp(0.0, 1.0);
            bytes.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let image = Image::create_from_data(
        n as i32,
        n as i32,
        false,
        Format::RGBA8,
        &PackedByteArray::from(bytes),
    )?;
    ImageTexture::create_from_image(&image)
}

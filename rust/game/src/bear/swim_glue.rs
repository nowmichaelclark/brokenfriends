//! The swim of the bear (S-163): the water at the feet, the float and the
//! paddle, the pull-up onto a bank, the splash and the wet fur. The rules
//! are in `swim.rs` and `wetness.rs` (plain Rust, with tests). This file
//! only reads the world and moves the body.

use super::*;
use crate::bear_shape::PartId;
use crate::swim::{plan_bank, swim_step, BankProbe, SwimInput};
use crate::wetness::WetParams;
use godot::classes::base_material_3d::{ShadingMode, TextureParam, Transparency};
use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture};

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
    /// are lower, and stops it there (after a tumble or a teleport into
    /// water). The next step starts the swim.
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
        let p = self.swim_params();
        let feet_y = self.base().get_global_position().y;
        let (depth, below, density) = match self.water {
            Some(w) => (Some(w.depth), w.level - feet_y, w.density),
            None => (None, 0.0, 1.0),
        };
        let line = swim::float_line(self.wet.mean(), density, &p);
        let state = swim::classify(depth, below, self.swimming, line, &p);
        match (self.swimming, state == WaterState::Swim, self.water) {
            (false, true, Some(w)) => {
                // Wade in, or fall in from above.
                self.swimming = true;
                let mut velocity = self.base().get_velocity();
                velocity.y = velocity.y.max(-self.water_entry_speed.max(0.0));
                self.base_mut().set_velocity(velocity);
                self.thrown = None;
                self.event(&format!("swim_start:#{}:{}", w.number, w.kind));
                self.splash_burst();
            }
            (true, false, w) => {
                self.swimming = false;
                self.event(if w.is_some() {
                    "swim_end:shallow"
                } else {
                    "swim_end:shore"
                });
            }
            _ => {}
        }
        self.water_state = state;
        self.splash_update();
        self.swimming
    }

    /// One step of a floating bear: the float spring, the paddle, the
    /// viscosity, the current and the stamina (`swim::swim_step`). Then
    /// the bank: a low bank is a pull-up, a steep one a climb.
    pub(super) fn swim(&mut self, delta: f32, wish: Vector2, jog: bool) {
        let Some(w) = self.water else {
            return;
        };
        let p = self.swim_params();
        let feet = self.base().get_global_position();
        let mut velocity = self.base().get_velocity();
        velocity += self.fall_push(delta, velocity);
        let out = swim_step(
            &SwimInput {
                velocity: [velocity.x, velocity.y, velocity.z],
                feet_y: feet.y,
                level: w.level,
                density: w.density,
                viscosity: w.viscosity,
                flow: w.flow,
                wish: [wish.x, wish.y],
                jog,
                speed_scale: self.gait_profile().speed_scale,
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
        let v = out.velocity;
        self.base_mut().set_velocity(Vector3::new(v[0], v[1], v[2]));
        self.base_mut().move_and_slide();
        self.stay_above_ground();

        if wish != Vector2::ZERO {
            let wanted = wish.x.atan2(wish.y);
            let step = self.turn_speed_degrees.to_radians() * delta;
            self.yaw += angle_difference(self.yaw, wanted).clamp(-step, step);
        }
        self.air_time = 0.0;
        self.timers = JumpTimers::default();

        if wish == Vector2::ZERO {
            self.bank_stuck.update(delta, false, p.bank_stuck_seconds);
            return;
        }
        if self.try_bank(delta, wish, &w, &p) {
            return;
        }
        // A steep or high bank: the bear can grab it from the water.
        self.try_grab(delta, wish);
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
        self.mantle_len = plan.seconds;
        self.base_mut().set_velocity(Vector3::ZERO);
        self.mode = Mode::Mantle {
            from: self.base().get_global_position(),
            to: Vector3::new(top.point.x, top.point.y + 0.02, top.point.z),
            time: 0.0,
        };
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

/// A soft round drop: white, with an alpha that falls from the middle to
/// the edge (16 × 16 pixels).
fn drop_texture() -> Option<Gd<ImageTexture>> {
    const N: usize = 16;
    let mut bytes = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (
                x as f32 + 0.5 - N as f32 * 0.5,
                y as f32 + 0.5 - N as f32 * 0.5,
            );
            let r = (dx * dx + dy * dy).sqrt() / (N as f32 * 0.5);
            let alpha = (1.0 - r).clamp(0.0, 1.0).sqrt();
            bytes.extend_from_slice(&[255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    let image = Image::create_from_data(
        N as i32,
        N as i32,
        false,
        Format::RGBA8,
        &PackedByteArray::from(bytes),
    )?;
    ImageTexture::create_from_image(&image)
}

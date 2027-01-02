//! The smog, the sun, the sky and the dust (R7, R15). There is no heat
//! shimmer: Mikey removed it (R19).
//!
//! `BfAtmosphere` makes all of these parts in code. The Mobile renderer
//! has no volumetric fog, so the parts are cheap: depth fog, height
//! fog, a procedural sky and one particle system.

use crate::bear::BEAR_GROUP;
use bf_worldgen::looks::{LookParams, Rgb};
use godot::builtin::{Aabb, Color, Vector2, Vector3};
use godot::classes::directional_light_3d::ShadowMode;
use godot::classes::environment::{AmbientSource, BgMode, FogMode, ReflectionSource, ToneMapper};
use godot::classes::gpu_particles_3d::DrawOrder;
use godot::classes::light_3d::Param;
use godot::classes::particle_process_material::EmissionShape;
use godot::classes::rendering_server::ShadowQuality;
use godot::classes::{
    DirectionalLight3D, Environment, GpuParticles3D, INode3D, Material, Node3D,
    ParticleProcessMaterial, ProceduralSkyMaterial, QuadMesh, RenderingServer, Shader,
    ShaderMaterial, Sky, WorldEnvironment,
};
use godot::prelude::*;

/// The group that holds the `BfAtmosphere` node. Other nodes find it there.
pub const ATMOSPHERE_GROUP: &str = "bf_atmosphere";

/// Gives the flat ambient colour: the mean of the sky top and horizon.
fn flat_ambient(top: Color, horizon: Color) -> Color {
    Color::from_rgb(
        (top.r + horizon.r) * 0.5,
        (top.g + horizon.g) * 0.5,
        (top.b + horizon.b) * 0.5,
    )
}

/// The light in the shade of a land world, against `ambient_energy`.
const SHADE_MORE: f32 = 3.3;

/// How much less of it a side gets that looks away from the sky (0 to 1).
const SKY_SHAPE: f32 = 0.45;

/// The light in the shade of a world of its own. A red sky over red ground gave
/// nearly black: the ground throws light back and the eye gets used to it. So the
/// light is less red than the sky, and it has a floor.
fn shade_light(c: Color) -> Color {
    let grey = 0.3 * c.r + 0.55 * c.g + 0.15 * c.b;
    let gain = (0.66 / grey.max(0.05)).clamp(1.0, 1.5);
    let even = |v: f32| ((v + (grey - v) * 0.4) * gain).min(1.0);
    Color::from_rgb(even(c.r), even(c.g), even(c.b))
}

/// How the fog of the environment glows toward the sun: the direction to the
/// sun, and the linear colour at its middle. The glow falls with the 8th
/// power of the cosine, as in the renderer. A shader that draws its own fog
/// uses it, so that it agrees with the fog on the ground.
pub(crate) fn fog_glow(
    env: &Gd<Environment>,
    sun: Option<&Gd<DirectionalLight3D>>,
) -> (Vector3, Vector3) {
    let scatter = env.get_fog_sun_scatter();
    match sun.filter(|l| l.is_instance_valid() && l.is_visible_in_tree()) {
        Some(l) if scatter > 0.001 => {
            let c = l.get_color().srgb_to_linear();
            // The renderer counts the energy of a sun `PI` times.
            let k = l.get_param(Param::ENERGY) * scatter * std::f32::consts::PI;
            (
                l.get_global_transform().basis.col_c(),
                Vector3::new(c.r * k, c.g * k, c.b * k),
            )
        }
        _ => (Vector3::UP, Vector3::ZERO),
    }
}

/// Sets a light value only when it changes.
fn set_light_param(sun: &mut Gd<DirectionalLight3D>, param: Param, value: f32) {
    if sun.get_param(param) != value {
        sun.set_param(param, value);
    }
}

/// Gives a valid shadow map size: a power of 2 from 512 to 8192.
fn shadow_map_size(wanted: i32) -> i32 {
    let clamped = wanted.clamp(512, 8192) as u32;
    // The nearest power of 2 that is not larger than the wanted size.
    1 << (31 - clamped.leading_zeros())
}

/// The shader for one dust particle: a soft, round, faint dot.
const DUST_SHADER: &str = "
shader_type spatial;
render_mode unshaded, blend_mix, depth_draw_never, cull_disabled, fog_disabled;
uniform vec4 tint : source_color = vec4(0.85, 0.72, 0.5, 1.0);
// The sky visibility at the bear (BfCaves). Deep in a cave the dust is
// faint, so it does not show as bright specks in the dark.
global uniform float bf_cave_sky;
uniform float cave_part = 0.15;
void fragment() {
    float d = length(UV - vec2(0.5)) * 2.0;
    float a = clamp(1.0 - d, 0.0, 1.0);
    ALBEDO = tint.rgb;
    ALPHA = a * a * tint.a * COLOR.a * mix(cave_part, 1.0, clamp(bf_cave_sky, 0.0, 1.0));
}
";

/// Makes the air of the zone: fog, sun, sky and dust. The
/// node makes its parts when the game starts. It reads its values again
/// twice each second, so a change in the Remote Inspector shows soon.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfAtmosphere {
    /// The colour of the smog. Yellow-brown, not grey.
    #[export]
    #[init(val = Color::from_rgb(0.74, 0.60, 0.42))]
    fog_color: Color,

    /// How fast the smog gets thick with distance. At 0.006, an object
    /// 150 m away has 60% smog and one at 500 m has 95%.
    #[export]
    #[init(val = 0.006)]
    fog_density: f32,

    /// The height in metres under which the low smog starts. The smog
    /// gets thicker below this height. The top is never higher than
    /// `smog_drop_m` under the camera: the engine gives low ground its smog
    /// at each distance, so a bear in a valley was pale right at the camera.
    #[export]
    #[init(val = 90.0)]
    smog_height: f32,

    /// How much thicker the low smog is. Zero turns off the low smog.
    #[export]
    #[init(val = 0.004)]
    smog_height_density: f32,

    /// How far under the camera the low smog starts, in metres.
    #[export]
    #[init(val = 10.0)]
    smog_drop_m: f32,

    /// How much of the smog colour goes over the sky near the horizon
    /// (0 to 1). A high value hides the border between land and sky.
    #[export]
    #[init(val = 0.85)]
    fog_sky_affect: f32,

    /// How much the smog glows toward the sun (0 to 1).
    #[export]
    #[init(val = 0.25)]
    fog_sun_scatter: f32,

    /// The colour of the fog inside the smoke at the edge of the zone
    /// (R14). It is dark brown.
    #[export]
    #[init(val = Color::from_rgb(0.10, 0.075, 0.055))]
    smoke_fog_color: Color,

    /// The fog density that the smoke adds when the bear is deep in the
    /// smoke. At 0.05, an object 40 m away is nearly hidden.
    #[export]
    #[init(val = 0.05)]
    smoke_fog_density: f32,

    /// The colour of the sky at the top.
    #[export]
    #[init(val = Color::from_rgb(0.55, 0.50, 0.42))]
    sky_top_color: Color,

    /// The colour of the sky at the horizon. It should be near the
    /// smog colour.
    #[export]
    #[init(val = Color::from_rgb(0.74, 0.60, 0.42))]
    sky_horizon_color: Color,

    /// The colour of the light of the sun and of the sun disc.
    #[export]
    #[init(val = Color::from_rgb(1.0, 0.90, 0.72))]
    sun_color: Color,

    /// The strength of the sun light.
    #[export]
    #[init(val = 0.9)]
    sun_energy: f32,

    /// The height of the sun over the horizon in degrees.
    #[export]
    #[init(val = 38.0)]
    sun_elevation_degrees: f32,

    /// The direction of the sun, in degrees around the vertical axis.
    #[export]
    #[init(val = 215.0)]
    sun_azimuth_degrees: f32,

    /// The size of the sun disc in degrees. A big, pale disc looks
    /// like a sun behind smog.
    #[export]
    #[init(val = 4.0)]
    sun_disc_degrees: f32,

    /// The strength of the ambient light from the sky (0 to 1).
    #[export]
    #[init(val = 0.55)]
    ambient_energy: f32,

    /// If this is on, the ambient light and the reflections come from the
    /// sky map. If it is off, the ambient light is one flat colour: the
    /// mean of the sky top and horizon colours, and there are no sky
    /// reflections. Off is about 2.6 ms cheaper on Intel UHD Graphics.
    #[export]
    #[init(val = false)]
    ambient_from_sky: bool,

    /// If this is on, the shadow edges are soft (more shadow map reads
    /// for each pixel). Off is about 0.9 ms cheaper on Intel UHD Graphics.
    #[export]
    #[init(val = false)]
    soft_shadows: bool,

    /// The shadow distance of the sun in metres. This is a cost: a
    /// longer distance draws more objects into the shadow map.
    #[export]
    #[init(val = 100.0)]
    shadow_distance: f32,

    /// The size of the sun shadow map in pixels (a power of 2). This is a
    /// cost: on Intel UHD Graphics at 1080p, 4096 takes about 5 ms more
    /// than 2048 for each frame (S-139). The two cascades share this map.
    #[export]
    #[init(val = 2048)]
    shadow_map_size: i32,

    /// The number of shadow cascades (1 or 2). One cascade is cheaper,
    /// but the shadows near the camera are less sharp.
    #[export]
    #[init(val = 2)]
    shadow_cascades: i32,

    /// How far the sun shadow test moves along the light, in the unit of
    /// Godot (`light_3d.shadow_bias`). Too small makes stripes on slopes
    /// that the sun only grazes. Too big parts a shadow from its object.
    #[export]
    #[init(val = 0.1)]
    shadow_bias: f32,

    /// How far the sun shadow test moves along the normal of the surface,
    /// in pixels of the shadow map (`light_3d.shadow_normal_bias`). At 2,
    /// the default of Godot, a slope had fine dark stripes: the two
    /// cascades make a pixel twice as long in one direction, and the test
    /// reads 2 x 2 pixels [unverified]. 5 still had some, 9 has none (seed 5, seeded).
    /// Within 10 m a pixel is about 2 cm [unverified], so the shadows near the bear
    /// move only some centimetres.
    #[export]
    #[init(val = 9.0)]
    shadow_normal_bias: f32,

    /// The colour saturation after grading. Below 1 makes the colours
    /// look faded.
    #[export]
    #[init(val = 0.8)]
    grade_saturation: f32,

    /// The contrast after grading. Below 1 makes the picture flat.
    #[export]
    #[init(val = 0.95)]
    grade_contrast: f32,

    /// The brightness after grading.
    #[export]
    #[init(val = 1.0)]
    grade_brightness: f32,

    /// If this is on, dust and ash move past the camera.
    #[export]
    #[init(val = true)]
    dust_enabled: bool,

    /// The number of dust particles. This is a cost, but a small one.
    #[export]
    #[init(val = 300)]
    dust_count: i32,

    /// The half width of the box of dust around the camera, in metres.
    #[export]
    #[init(val = 8.0)]
    dust_radius: f32,

    /// The size of one dust particle in metres.
    #[export]
    #[init(val = 0.025)]
    dust_size: f32,

    /// The speed of the wind that moves the dust, in metres per second.
    #[export]
    #[init(val = 1.2)]
    dust_wind_speed: f32,

    environment: Option<Gd<Environment>>,
    /// The value of `SKY_SHAPE_GLOBAL` now.
    sky_shape: f32,
    sky_material: Option<Gd<ProceduralSkyMaterial>>,
    /// The deep-cave cut is on: the sun makes no shadows (S-166).
    shadows_cut: bool,
    /// The shadow map size that the renderer has now (0: not set yet).
    applied_shadow_map_size: i32,
    /// The shadow filter that the renderer has now (None: not set yet).
    applied_shadow_quality: Option<ShadowQuality>,
    sun: Option<Gd<DirectionalLight3D>>,
    dust: Option<Gd<GpuParticles3D>>,
    dust_process: Option<Gd<ParticleProcessMaterial>>,
    dust_mesh: Option<Gd<QuadMesh>>,
    time_to_refresh: f64,
    /// How much of the smoke at the edge the bear is in, 0 to 1.
    smoke_amount: f32,
    /// The looks of the zone (the recipe, `looks.rs`). `None` or plain
    /// looks: the exports as they are.
    zone_looks: Option<LookParams>,
    /// The height of the camera, for the low smog.
    camera_y: f32,
    base: Base<Node3D>,
}

/// The export colour, moved by the ratio of the zone colour to the colour
/// of today. Thus a tuned export still counts (R10).
fn zone_colour(export: Color, zone: Rgb, today: Rgb) -> Color {
    let ch = |e: f32, z: f32, t: f32| (e * z / t.max(0.01)).clamp(0.0, 1.0);
    Color::from_rgb(
        ch(export.r, zone[0], today[0]),
        ch(export.g, zone[1], today[1]),
        ch(export.b, zone[2], today[2]),
    )
}

#[godot_api]
impl INode3D for BfAtmosphere {
    fn ready(&mut self) {
        self.base_mut().add_to_group(ATMOSPHERE_GROUP);
        self.make_environment();
        self.make_sun();
        self.make_dust();
        self.apply();
    }

    fn process(&mut self, delta: f64) {
        self.follow_camera();
        self.time_to_refresh -= delta;
        if self.time_to_refresh <= 0.0 {
            self.time_to_refresh = 0.5;
            self.apply();
        }
    }
}

#[godot_api]
impl BfAtmosphere {
    /// Reads all exported values again and gives them to the parts.
    #[func]
    pub fn apply(&mut self) {
        self.apply_environment();
        self.apply_sun();
        self.apply_dust();
    }

    /// The smog density of the zone: the export, times the scale of the
    /// zone looks. `BfViewDistance` reads it.
    #[func]
    pub fn zone_fog_density(&self) -> f32 {
        self.fog_density * self.looks().map_or(1.0, |l| l.fog_scale * l.clear)
    }

    /// The name of the palette of the zone, for the report.
    #[func]
    pub fn zone_palette(&self) -> GString {
        GString::from(self.looks().map_or("ochre desert", |l| l.palette_name()))
    }

    /// Turns the sun shadows off (`true`) or on (`false`). The deep-cave
    /// cut of `BfCaves` uses it (S-166).
    #[func]
    pub fn set_shadows_cut(&mut self, cut: bool) {
        self.shadows_cut = cut;
        self.apply_sun();
    }

    /// Sets how thick the smoke of the zone edge is around the bear, from
    /// 0 (none) to 1 (the most). The fog gets darker and thicker.
    #[func]
    pub fn set_smoke_amount(&mut self, amount: f32) {
        let amount = amount.clamp(0.0, 1.0);
        let changed = (amount - self.smoke_amount).abs() >= 0.002
            || (amount == 0.0 && self.smoke_amount != 0.0);
        if !changed {
            return;
        }
        self.smoke_amount = amount;
        self.apply_fog();
    }
}

impl BfAtmosphere {
    fn make_environment(&mut self) {
        let mut sky_material = ProceduralSkyMaterial::new_gd();
        // The ground colours are the smog colour, so the horizon has no line.
        sky_material.set_sun_angle_max(self.sun_disc_degrees);
        sky_material.set_sun_curve(0.08);

        let mut sky = Sky::new_gd();
        sky.set_material(&sky_material);

        let mut env = Environment::new_gd();
        env.set_background(BgMode::SKY);
        env.set_sky(&sky);
        env.set_tonemapper(ToneMapper::FILMIC);
        env.set_fog_enabled(true);
        env.set_fog_mode(FogMode::EXPONENTIAL);
        env.set_adjustment_enabled(true);

        let mut world = WorldEnvironment::new_alloc();
        world.set_environment(&env);
        self.base_mut().add_child(&world);

        self.environment = Some(env);
        self.sky_material = Some(sky_material);
    }

    fn make_sun(&mut self) {
        let mut sun = DirectionalLight3D::new_alloc();
        sun.set_shadow(true);
        // Soft shadows are off. `apply_sun` sets the cascades.
        sun.set_param(godot::classes::light_3d::Param::SHADOW_BLUR, 0.0);
        self.base_mut().add_child(&sun);
        self.sun = Some(sun);
    }

    fn make_dust(&mut self) {
        crate::caves::register_cave_sky_global();
        let mut shader = Shader::new_gd();
        shader.set_code(DUST_SHADER);
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        material.set_render_priority(crate::smoke_edge::AIR_DRAW_ORDER);

        let mut mesh = QuadMesh::new_gd();
        mesh.set_material(&material.upcast::<Material>());

        let process = ParticleProcessMaterial::new_gd();

        let mut particles = GpuParticles3D::new_alloc();
        particles.set_process_material(&process);
        particles.set_draw_pass_mesh(0, &mesh);
        particles.set_draw_order(DrawOrder::INDEX);
        // The particles stay in the world while the camera moves.
        particles.set_use_local_coordinates(false);
        particles.set_lifetime(10.0);
        particles.set_pre_process_time(10.0);
        self.base_mut().add_child(&particles);

        self.dust = Some(particles);
        self.dust_process = Some(process);
        self.dust_mesh = Some(mesh);
    }

    /// Sets the looks of a new zone and applies them.
    pub fn set_zone_looks(&mut self, looks: LookParams) {
        self.zone_looks = Some(looks);
        self.apply();
    }

    /// The zone looks, if they are not the looks of today.
    fn looks(&self) -> Option<&LookParams> {
        self.zone_looks.as_ref().filter(|l| !l.is_plain())
    }

    fn fog_colour_now(&self) -> Color {
        let today = LookParams::default();
        match self.looks() {
            Some(l) => zone_colour(self.fog_color, l.haze, today.haze),
            None => self.fog_color,
        }
    }

    fn sky_top_now(&self) -> Color {
        let today = LookParams::default();
        match self.looks() {
            Some(l) => zone_colour(self.sky_top_color, l.sky_top, today.sky_top),
            None => self.sky_top_color,
        }
    }

    fn sky_horizon_now(&self) -> Color {
        let today = LookParams::default();
        match self.looks() {
            Some(l) => zone_colour(self.sky_horizon_color, l.haze, today.haze),
            None => self.sky_horizon_color,
        }
    }

    /// How the fog glows toward the sun now (see [`fog_glow`]).
    pub(crate) fn sun_glow(&self) -> (Vector3, Vector3) {
        match &self.environment {
            Some(env) => fog_glow(env, self.sun.as_ref()),
            None => (Vector3::UP, Vector3::ZERO),
        }
    }

    fn sun_elevation_now(&self) -> f32 {
        self.sun_angles(self.looks().map_or(0.0, |l| l.sun_shift_deg))
            .1
    }

    /// The azimuth and the height of the sun in degrees, for the sun shift
    /// of a zone. The ground makes its shadow map with it (`sun_map`).
    pub fn sun_angles(&self, shift_deg: f32) -> (f32, f32) {
        let up = (self.sun_elevation_degrees + shift_deg).clamp(12.0, 80.0);
        (self.sun_azimuth_degrees, up)
    }

    fn apply_fog(&mut self) {
        if self.environment.is_none() {
            return;
        }
        let amount = self.smoke_amount;
        let fog = self.fog_colour_now();
        let colour = Color::from_rgb(
            fog.r + (self.smoke_fog_color.r - fog.r) * amount,
            fog.g + (self.smoke_fog_color.g - fog.g) * amount,
            fog.b + (self.smoke_fog_color.b - fog.b) * amount,
        );
        let density = self.zone_fog_density() + self.smoke_fog_density * amount;
        let top = self.smog_height.min(self.camera_y - self.smog_drop_m);
        let Some(env) = &mut self.environment else {
            return;
        };
        env.set_fog_light_color(colour);
        env.set_fog_density(density);
        env.set_fog_height(top);
    }

    fn apply_environment(&mut self) {
        self.apply_fog();
        let fog_colour = self.fog_colour_now();
        let sky_top = self.sky_top_now();
        let sky_horizon = self.sky_horizon_now();
        let low = self.smog_height_density * self.looks().map_or(1.0, |l| l.clear);
        let own_sky = self.looks().is_some();
        let Some(env) = &mut self.environment else {
            return;
        };
        env.set_fog_height_density(low);
        env.set_fog_sky_affect(self.fog_sky_affect);
        env.set_fog_sun_scatter(self.fog_sun_scatter);
        // A flat ambient colour from the sky colours is about 2.6 ms
        // cheaper than the light of the sky map on Intel UHD Graphics
        // (S-139): each pixel then reads no sky map. The sky has no sharp
        // parts, so the look changes only a little.
        if self.ambient_from_sky {
            env.set_ambient_source(AmbientSource::SKY);
            env.set_reflection_source(ReflectionSource::BG);
        } else {
            env.set_ambient_source(AmbientSource::COLOR);
            let light = flat_ambient(sky_top, sky_horizon);
            env.set_ambient_light_color(if own_sky { shade_light(light) } else { light });
            env.set_reflection_source(ReflectionSource::DISABLED);
        }
        // Smog spreads the light of the sun: the shade of a hill is not black. (Its
        // dark side had a thirteenth of the light of its bright side.)
        let spread = if own_sky { SHADE_MORE } else { 1.0 };
        env.set_ambient_light_energy(self.ambient_energy * spread);
        let shape: f32 = if own_sky { SKY_SHAPE } else { 0.0 };
        if self.sky_shape != shape {
            self.sky_shape = shape;
            RenderingServer::singleton().global_shader_parameter_set(
                &StringName::from(crate::caves::SKY_SHAPE_GLOBAL),
                &shape.to_variant(),
            );
        }
        env.set_adjustment_saturation(self.grade_saturation);
        env.set_adjustment_contrast(self.grade_contrast);
        env.set_adjustment_brightness(self.grade_brightness);

        // Set the sky only when a value changes. Each change of the sky
        // material makes the renderer draw the sky light map again. With
        // the refresh each 0.5 s, that cost about 3 ms of GPU time in each
        // frame on Intel UHD Graphics (S-139).
        if let Some(sky) = &mut self.sky_material {
            let ground_bottom = fog_colour.darkened(0.25);
            if sky.get_sky_top_color() != sky_top {
                sky.set_sky_top_color(sky_top);
            }
            if sky.get_sky_horizon_color() != sky_horizon {
                sky.set_sky_horizon_color(sky_horizon);
            }
            if sky.get_ground_horizon_color() != sky_horizon {
                sky.set_ground_horizon_color(sky_horizon);
            }
            if sky.get_ground_bottom_color() != ground_bottom {
                sky.set_ground_bottom_color(ground_bottom);
            }
            if sky.get_sun_angle_max() != self.sun_disc_degrees {
                sky.set_sun_angle_max(self.sun_disc_degrees);
            }
        }
    }

    fn apply_sun(&mut self) {
        let elevation_degrees = self.sun_elevation_now();
        let Some(sun) = &mut self.sun else {
            return;
        };
        // Set the sun only when a value changes. The sky uses the sun, so
        // a change also draws the sky light map again.
        if sun.get_color() != self.sun_color {
            sun.set_color(self.sun_color);
        }
        set_light_param(sun, Param::ENERGY, self.sun_energy);
        set_light_param(sun, Param::SIZE, self.sun_disc_degrees * 0.5);
        if sun.has_shadow() == self.shadows_cut {
            sun.set_shadow(!self.shadows_cut);
        }
        set_light_param(sun, Param::SHADOW_MAX_DISTANCE, self.shadow_distance);
        set_light_param(sun, Param::SHADOW_BIAS, self.shadow_bias);
        set_light_param(sun, Param::SHADOW_NORMAL_BIAS, self.shadow_normal_bias);
        let mode = if self.shadow_cascades <= 1 {
            ShadowMode::ORTHOGONAL
        } else {
            ShadowMode::PARALLEL_2_SPLITS
        };
        if sun.get_shadow_mode() != mode {
            sun.set_shadow_mode(mode);
        }
        let quality = if self.soft_shadows {
            ShadowQuality::SOFT_LOW
        } else {
            ShadowQuality::HARD
        };
        if self.applied_shadow_quality != Some(quality) {
            RenderingServer::singleton().directional_soft_shadow_filter_set_quality(quality);
            self.applied_shadow_quality = Some(quality);
        }
        let size = shadow_map_size(self.shadow_map_size);
        if self.applied_shadow_map_size != size {
            // The map is made again only when the size changes.
            RenderingServer::singleton().directional_shadow_atlas_set_size(size, true);
            self.applied_shadow_map_size = size;
        }
        // The light shines along -Z of the node. Turn the node so that
        // -Z points from the sun to the ground.
        let azimuth = self.sun_azimuth_degrees.to_radians();
        let elevation = elevation_degrees.to_radians();
        let rotation = Vector3::new(-elevation, azimuth, 0.0);
        if (sun.get_rotation() - rotation).length() > 1e-5 {
            sun.set_rotation(rotation);
        }
    }

    fn apply_dust(&mut self) {
        let (Some(particles), Some(process)) = (&mut self.dust, &mut self.dust_process) else {
            return;
        };
        particles.set_emitting(self.dust_enabled);
        particles.set_amount(self.dust_count.max(1));
        let r = self.dust_radius.max(1.0);
        particles.set_visibility_aabb(Aabb::new(
            Vector3::new(-r, -r, -r),
            Vector3::new(2.0 * r, 2.0 * r, 2.0 * r),
        ));
        process.set_emission_shape(EmissionShape::BOX);
        process.set_emission_box_extents(Vector3::new(r, r * 0.5, r));
        // The wind blows along +X and a little up. The dust drifts.
        process.set_direction(Vector3::new(1.0, 0.1, 0.2));
        process.set_spread(25.0);
        process.set_param_min(
            godot::classes::particle_process_material::Parameter::INITIAL_LINEAR_VELOCITY,
            self.dust_wind_speed * 0.5,
        );
        process.set_param_max(
            godot::classes::particle_process_material::Parameter::INITIAL_LINEAR_VELOCITY,
            self.dust_wind_speed * 1.5,
        );
        process.set_gravity(Vector3::new(0.0, -0.02, 0.0));
        process.set_param_min(
            godot::classes::particle_process_material::Parameter::SCALE,
            0.5,
        );
        process.set_param_max(
            godot::classes::particle_process_material::Parameter::SCALE,
            1.5,
        );
        if let Some(mesh) = &mut self.dust_mesh {
            mesh.set_size(Vector2::new(self.dust_size, self.dust_size));
        }
    }

    /// Moves the dust box to the camera, or to the bear if no camera is
    /// current. The dust particles stay in the world.
    fn follow_camera(&mut self) {
        let Some(mut particles) = self.dust.clone() else {
            return;
        };
        if !self.base().is_inside_tree() {
            return;
        }
        let viewport = self.base().get_viewport();
        let position = if let Some(camera) = viewport.and_then(|v| v.get_camera_3d()) {
            Some(camera.get_global_position())
        } else {
            self.base()
                .get_tree()
                .get_first_node_in_group(BEAR_GROUP)
                .and_then(|n| n.try_cast::<Node3D>().ok())
                .map(|n| n.get_global_position())
        };
        if let Some(position) = position {
            particles.set_global_position(position);
            if (position.y - self.camera_y).abs() > 0.2 {
                self.camera_y = position.y;
                self.apply_fog();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{flat_ambient, shade_light, shadow_map_size};
    use godot::builtin::Color;

    #[test]
    fn the_shade_of_a_red_world_is_no_black() {
        let red = Color::from_rgb(0.6, 0.3, 0.2);
        let c = shade_light(red);
        assert!(c.g > 1.3 * red.g && c.b > 1.3 * red.b, "{c:?}");
        assert!(c.r > c.g && c.g > c.b, "it is still a red world");
        // A pale sky gives enough light.
        let pale = Color::from_rgb(0.8, 0.78, 0.76);
        assert!((shade_light(pale).g - pale.g).abs() < 0.02);
    }

    #[test]
    fn the_flat_ambient_is_the_mean_of_the_sky() {
        let c = flat_ambient(
            Color::from_rgb(0.2, 0.4, 0.6),
            Color::from_rgb(0.6, 0.4, 0.2),
        );
        assert!((c.r - 0.4).abs() < 1e-6 && (c.g - 0.4).abs() < 1e-6 && (c.b - 0.4).abs() < 1e-6);
    }

    #[test]
    fn shadow_map_sizes_are_powers_of_two() {
        assert_eq!(shadow_map_size(2048), 2048);
        assert_eq!(shadow_map_size(3000), 2048);
        assert_eq!(shadow_map_size(100), 512);
        assert_eq!(shadow_map_size(100_000), 8192);
    }
}

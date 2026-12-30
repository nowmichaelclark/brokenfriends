//! The view under water (S-170): the colour of the water, how far the eye
//! sees, the surface from below and the light on the bed.
//!
//! `BfUnderWater` holds one quad over the whole picture
//! (`under_water.gdshader`). It shows only while the camera that is on now
//! is in water, so it costs nothing above it. Under water it reads the depth
//! texture once, which makes the renderer copy the depth buffer
//! [the cost is not measured on the Intel GPU].

use crate::atmosphere::ATMOSPHERE_GROUP;
use crate::terrain::{BfTerrain, WaterLook, TERRAIN_GROUP};
use crate::water::ripple_texture;
use godot::classes::base_material_3d::{
    BillboardMode, Flags as MaterialFlags, ShadingMode, TextureParam, Transparency,
};
use godot::classes::cpu_particles_3d::{EmissionShape, Parameter};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{
    CpuParticles3D, Curve, DirectionalLight3D, INode3D, Material, Mesh, MeshInstance3D, Node3D,
    QuadMesh, Shader, ShaderMaterial, StandardMaterial3D, Texture2D,
};
use godot::prelude::*;

/// The group that holds the `BfUnderWater` node.
pub const UNDER_WATER_GROUP: &str = "bf_under_water";

/// The view draws over all other see-through things, but not over the motes
/// and the bubbles near the eye.
const VIEW_PRIORITY: i32 = 100;
pub const OVER_VIEW_PRIORITY: i32 = 110;

/// Shows the water around a camera that is under the surface.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfUnderWater {
    /// If this is off, the view under water has no colour (a test).
    #[export]
    #[init(val = true)]
    show_view: bool,

    /// The eye sees this many clarities of the water far (63% hidden).
    #[export]
    #[init(val = 1.7)]
    see_clarities: f32,

    /// The eye sees at least this far, in metres, also in mud and tar: the
    /// player must find the way back up.
    #[export]
    #[init(val = 2.2)]
    see_least_m: f32,

    /// The eye never sees farther than this, in metres.
    #[export]
    #[init(val = 15.0)]
    see_most_m: f32,

    /// The first part of the way is clear, in metres.
    #[export]
    #[init(val = 1.2)]
    clear_m: f32,

    /// The light of the day falls to 37% at this depth of the camera, plus 3
    /// clarities, in metres.
    #[export]
    #[init(val = 8.0)]
    dark_m: f32,

    /// The least light far down (0 to 1), so that the bear still shows.
    #[export]
    #[init(val = 0.45)]
    light_least: f32,

    /// The water is never darker than this (linear, in full daylight). Tar
    /// would show black, and nobody could see the way.
    #[export]
    #[init(val = 0.035)]
    dimmest: f32,

    /// How much the light plays on the bed.
    #[export]
    #[init(val = 0.2)]
    caustic_strength: f32,

    /// The strength of the shafts of light in clear water.
    #[export]
    #[init(val = 0.16)]
    shaft_strength: f32,

    /// The number of motes that hang in the water around the eye. They show
    /// that the bear moves where nothing else is in sight. 0 turns them off.
    #[export]
    #[init(val = 70)]
    mote_amount: i32,

    /// The light in a cave, as a part of the light of the day.
    #[export]
    #[init(val = 0.35)]
    cave_light: f32,

    quad: Option<Gd<MeshInstance3D>>,
    material: Option<Gd<ShaderMaterial>>,
    sun: Option<Gd<DirectionalLight3D>>,
    motes: Option<Gd<CpuParticles3D>>,
    mote_material: Option<Gd<StandardMaterial3D>>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfUnderWater {
    fn ready(&mut self) {
        self.base_mut().add_to_group(UNDER_WATER_GROUP);
        // After the camera moved.
        self.base_mut().set_process_priority(100);
        self.make_quad();
        self.make_motes();
    }

    fn process(&mut self, _delta: f64) {
        let look = self.show_view.then(|| self.look_at_camera()).flatten();
        let Some(mut quad) = self.quad.clone() else {
            return;
        };
        let Some((look, eye, near)) = look else {
            if quad.is_visible() {
                quad.set_visible(false);
                if let Some(motes) = &mut self.motes {
                    motes.set_visible(false);
                    motes.set_emitting(false);
                }
            }
            return;
        };
        self.set_uniforms(&look, eye, near);
        quad.set_global_position(eye);
        if let Some(motes) = &mut self.motes {
            motes.set_global_position(eye);
        }
        if !quad.is_visible() {
            quad.set_visible(true);
            if let Some(motes) = self.motes.as_mut().filter(|_| self.mote_amount > 0) {
                motes.set_visible(true);
                // `restart` runs the time before the start again, so the water is full
                // of motes at once.
                motes.restart();
                motes.set_emitting(true);
            }
        }
    }
}

#[godot_api]
impl BfUnderWater {
    /// Tells if the camera is under water now.
    #[func]
    pub fn is_shown(&self) -> bool {
        self.quad.as_ref().is_some_and(|q| q.is_visible())
    }
}

impl BfUnderWater {
    fn make_quad(&mut self) {
        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("under_water.gdshader"));
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        // Over all other see-through things.
        material.set_render_priority(VIEW_PRIORITY);
        if let Some(ripples) = ripple_texture() {
            material.set_shader_parameter("ripples", &ripples.upcast::<Texture2D>().to_variant());
        }
        let mut mesh = QuadMesh::new_gd();
        mesh.set_size(Vector2::new(2.0, 2.0));
        let mut quad = MeshInstance3D::new_alloc();
        quad.set_name("View");
        quad.set_mesh(&mesh.upcast::<Mesh>());
        quad.set_material_override(&material.clone().upcast::<Material>());
        quad.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        quad.set_extra_cull_margin(16384.0);
        quad.set_visible(false);
        quad.set_as_top_level(true);
        self.base_mut().add_child(&quad);
        self.material = Some(material);
        self.quad = Some(quad);
    }

    /// Makes the motes: small soft dots that hang in the water.
    fn make_motes(&mut self) {
        let mut p = CpuParticles3D::new_alloc();
        p.set_name("Motes");
        p.set_as_top_level(true);
        p.set_emitting(false);
        p.set_visible(false);
        p.set_amount(self.mote_amount.max(1));
        p.set_lifetime(5.0);
        p.set_pre_process_time(5.0);
        p.set_use_local_coordinates(false);
        p.set_emission_shape(EmissionShape::BOX);
        p.set_emission_box_extents(Vector3::new(4.0, 2.2, 4.0));
        p.set_gravity(Vector3::ZERO);
        p.set_spread(180.0);
        p.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 0.01);
        p.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 0.05);
        p.set_param_min(Parameter::SCALE, 0.4);
        p.set_param_max(Parameter::SCALE, 1.0);
        // They come and go softly.
        let mut size = Curve::new_gd();
        size.add_point(Vector2::new(0.0, 0.0));
        size.add_point(Vector2::new(0.2, 1.0));
        size.add_point(Vector2::new(0.8, 1.0));
        size.add_point(Vector2::new(1.0, 0.0));
        p.set_param_curve(Parameter::SCALE, &size);
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::new(0.02, 0.02));
        let mut material = StandardMaterial3D::new_gd();
        material.set_billboard_mode(BillboardMode::PARTICLES);
        material.set_transparency(Transparency::ALPHA);
        material.set_shading_mode(ShadingMode::UNSHADED);
        material.set_flag(MaterialFlags::DISABLE_FOG, true);
        // The view knows only the depth of solid things, so a mote behind it
        // would get the colour of the far water.
        material.set_render_priority(OVER_VIEW_PRIORITY);
        if let Some(dot) = crate::bear::soft_dot() {
            material.set_texture(TextureParam::ALBEDO, &dot);
        }
        quad.set_material(&material.clone().upcast::<Material>());
        p.set_mesh(&quad);
        self.base_mut().add_child(&p);
        self.motes = Some(p);
        self.mote_material = Some(material);
    }

    /// The water around the camera that is on now, its place and its near
    /// plane. `None` if the camera is above the water.
    fn look_at_camera(&self) -> Option<(WaterLook, Vector3, f32)> {
        let camera = self.base().get_viewport()?.get_camera_3d()?;
        let eye = camera.get_global_position();
        let near = camera.get_near();
        let terrain = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)?
            .try_cast::<BfTerrain>()
            .ok()?;
        let look = terrain.bind().water_look_at(eye.x, eye.y, eye.z)?;
        // The near plane can be in the water while the eye is just above it.
        (eye.y < look.level + 2.0 * near + 0.03).then_some((look, eye, near))
    }

    /// The light over the water, linear: the flat light of the sky and the
    /// sun.
    fn day_light(&mut self) -> Vector3 {
        if self.sun.as_ref().is_none_or(|s| !s.is_instance_valid()) {
            self.sun = self
                .base()
                .get_tree()
                .get_first_node_in_group(ATMOSPHERE_GROUP)
                .and_then(|a| {
                    a.get_children()
                        .iter_shared()
                        .find_map(|c| c.try_cast::<DirectionalLight3D>().ok())
                });
        }
        let env = self
            .base()
            .get_viewport()
            .and_then(|v| v.get_world_3d())
            .and_then(|w| w.get_environment());
        let ambient = env.map_or(Vector3::splat(0.4), |e| {
            let c = e.get_ambient_light_color().srgb_to_linear();
            Vector3::new(c.r, c.g, c.b) * e.get_ambient_light_energy()
        });
        let sun = self.sun.as_ref().map_or(Vector3::splat(0.4), |s| {
            use godot::classes::light_3d::Param;
            let c = s.get_color().srgb_to_linear();
            let high = s.get_global_transform().basis.col_c().y.max(0.0);
            Vector3::new(c.r, c.g, c.b) * s.get_param(Param::ENERGY) * high
        });
        ambient + sun
    }

    fn set_uniforms(&mut self, look: &WaterLook, eye: Vector3, near: f32) {
        let mut light = self.day_light();
        if look.in_cave {
            light *= self.cave_light.clamp(0.0, 1.0);
        }
        let deep = (look.level - eye.y).max(0.0);
        let dark = (-deep / (self.dark_m + 3.0 * look.clarity_m).max(0.5)).exp();
        let dark = dark.max(self.light_least.clamp(0.0, 1.0));
        let c = Color::from_rgb(look.colour[0], look.colour[1], look.colour[2]).srgb_to_linear();
        let body = Vector3::new(c.r, c.g, c.b);
        // Glowing water makes its own light.
        let mut colour = body * light * dark;
        if look.glows {
            colour += body * 0.45;
        }
        let bright = colour.x * 0.21 + colour.y * 0.72 + colour.z * 0.07;
        let lift = (self.dimmest.max(0.0) * light.length() / 1.73 - bright).max(0.0);
        colour += (light * 0.5 + Vector3::new(0.62, 0.5, 0.36)) * lift;
        let see = (look.clarity_m * self.see_clarities)
            .clamp(self.see_least_m.max(0.2), self.see_most_m.max(0.5));
        let caustics = if look.in_cave {
            0.0
        } else {
            // Muddy water scatters the light.
            self.caustic_strength * (look.clarity_m / 2.5).clamp(0.15, 1.0)
        };
        let sun_dir = self
            .sun
            .as_ref()
            .map_or(Vector3::UP, |s| s.get_global_transform().basis.col_c());
        if let Some(m) = &mut self.mote_material {
            let c = colour * 2.2 + light * 0.06;
            let c = Color::from_rgba(c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), 0.55);
            m.set_albedo(c.linear_to_srgb());
        }
        let shafts = if look.in_cave {
            0.0
        } else {
            self.shaft_strength * (look.clarity_m / 2.5).clamp(0.2, 1.0)
        };
        let Some(m) = &mut self.material else {
            return;
        };
        for (name, value) in [
            ("level", look.level.to_variant()),
            ("water_colour", colour.to_variant()),
            ("sky_light", (light * 0.8).to_variant()),
            ("see_m", see.to_variant()),
            ("clear_m", self.clear_m.max(0.0).to_variant()),
            ("caustic_strength", caustics.to_variant()),
            ("near_m", near.to_variant()),
            ("sun_dir", sun_dir.to_variant()),
            ("shaft_strength", (shafts * dark).to_variant()),
        ] {
            m.set_shader_parameter(name, &value);
        }
    }
}

//! `BfRope`: the look of the rope and its spike, and the tuning values of
//! the rope (`plan/rope.md`). The rules are in `rope.rs`. The bear moves by
//! them in `bear/rope_glue.rs` and tells this node what to show.

use crate::rope::RopeParams;
use crate::rope_sign::{self, on_screen, Says, Sign};
use crate::rope_throw::{Style, ThrowParams};
use crate::rope_wall::WallParams;
use crate::worn_rope::{loops_left, WornMesh, WornParams, WornSwing};
use glam::Vec3;
use godot::classes::base_material_3d::{CullMode, Flags, ShadingMode, Transparency};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, INode3D, Material, MeshInstance3D, Node3D, Shader, ShaderMaterial,
    StandardMaterial3D,
};
use godot::prelude::*;
use std::f32::consts::FRAC_PI_2;

/// The group that holds the rope node. The bear finds it there.
pub const ROPE_GROUP: &str = "bf_rope";

/// The rope and its spike, on the bear and in the world.
const ROPE_SHADER: &str = include_str!("rope.gdshader");
/// The loops go on and off the bear this fast, in loops per second.
const WEAR_RATE: f32 = 14.0;
/// The longest straight piece of the drawn rope, in metres.
const PIECE_M: f32 = 0.12;
/// The sign of the aim is drawn after water and haze.
const SIGN_PRIORITY: i32 = 100;
/// The most pieces between two bends.
const MAX_PIECES: usize = 48;

/// What the rope looks like now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RopeShow {
    /// The rope from the spike to the last bend. Empty: the bear has the
    /// spike.
    pub pins: Vec<Vec3>,
    /// The end of the rope: on the bear, or a place in the world.
    pub end: RopeEnd,
    /// The rope below the bear, if it holds a rope that stays: from its knot on.
    pub tail: Vec<Vec3>,
    /// The rope lies in the world and does not move: no new mesh.
    pub rests: bool,
    /// The way that the spike points, into the surface.
    pub spike_dir: Vec3,
    /// The rope pulls: it is a straight line.
    pub tight: bool,
    /// What a throw does now, and how strong the sign is (0 to 1).
    pub sign: Option<(Sign, f32)>,
    /// The points already lie on the ground: no more sag.
    pub laid: bool,
    /// The bear whips the rope to get the spike out: how far it is (0 to 1).
    pub whip: Option<f32>,
    /// How near the spike is to coming out (0 to 1).
    pub loose: f32,
    /// The spike is in this paw of the bear: 0 is the left one.
    pub paw: Option<usize>,
    /// How much rope is in use, in metres. `None`: the bear wears all of it.
    pub out: Option<f32>,
}

/// The place where the drawn rope ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RopeEnd {
    /// At the belly of the bear.
    #[default]
    Bear,
    /// The rope hangs from its last bend to this place.
    At(Vec3),
}

/// The rope of the bear. Each tuning value of the rope is here.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfRope {
    /// The length of the rope in metres.
    #[export]
    #[init(val = RopeParams::default().length)]
    length_m: f32,

    /// The bear can throw the spike. If not, it only plants it by hand.
    #[export]
    #[init(val = true)]
    can_throw: bool,

    /// A bear that hangs still fills its stamina in this time, in seconds.
    /// 0: the stamina does not come back on the rope.
    #[export]
    #[init(val = RopeParams::default().rest_seconds)]
    rest_seconds: f32,

    /// The speed up the rope in m/s.
    #[export]
    #[init(val = RopeParams::default().up_speed)]
    up_speed: f32,

    /// The speed down the rope in m/s.
    #[export]
    #[init(val = RopeParams::default().down_speed)]
    down_speed: f32,

    /// How fast the speed up and down the rope changes, in m/s each second.
    #[export]
    #[init(val = RopeParams::default().reel_accel)]
    reel_accel: f32,

    /// A full stamina lasts this long on the way up the rope, in seconds.
    #[export]
    #[init(val = RopeParams::default().up_stamina_seconds)]
    up_stamina_seconds: f32,

    /// The push of the stick on a swing, in m/s each second.
    #[export]
    #[init(val = RopeParams::default().push)]
    swing_push: f32,

    /// How fast a swing loses its speed, in 1/s.
    #[export]
    #[init(val = RopeParams::default().drag)]
    swing_drag: f32,

    /// The highest speed on the rope in m/s.
    #[export]
    #[init(val = RopeParams::default().max_speed)]
    max_swing_speed: f32,

    /// The rope catches a bear that falls this far below its last step, in
    /// metres. With the spike above the bear, it catches at once.
    #[export]
    #[init(val = RopeParams::default().catch_drop)]
    catch_drop_m: f32,

    /// The rope does not catch a bear with ground this near below it, in metres.
    #[export]
    #[init(val = RopeParams::default().catch_clearance)]
    catch_clearance_m: f32,

    /// The bear pulls itself up at this speed, so that its swing goes over
    /// the ground and not into it, in m/s.
    #[export]
    #[init(val = RopeParams::default().lift_speed)]
    lift_speed: f32,

    /// The middle of the bear stays this far over the ground at the lowest
    /// place of a swing, in metres.
    #[export]
    #[init(val = RopeParams::default().lift_clear)]
    lift_clear_m: f32,

    /// On a slope, one swing pulls the bear up by this part of its rope.
    #[export]
    #[init(val = RopeParams::default().skim_part)]
    skim_part: f32,

    /// The speed of a kick off a wall in m/s.
    #[export]
    #[init(val = RopeParams::default().kick_speed)]
    kick_speed: f32,

    /// The feet of a bear on the rope take a wall up to this speed if the
    /// player pushes the stick to the wall, in m/s.
    #[export]
    #[init(val = RopeParams::default().wall_speed)]
    wall_speed: f32,

    /// The same with no push of the stick to the wall: faster, the bear
    /// tumbles, in m/s.
    #[export]
    #[init(val = RopeParams::default().slack_speed)]
    slack_speed: f32,

    /// A rope that takes away more speed than this at once costs stamina, in
    /// m/s.
    #[export]
    #[init(val = RopeParams::default().soft_catch)]
    soft_catch_speed: f32,

    /// A rope that takes away this speed at once pulls out of the paws, in
    /// m/s.
    #[export]
    #[init(val = RopeParams::default().grip_speed)]
    grip_speed: f32,

    /// The stamina for each m/s over `soft_catch_speed` (1 is all of it).
    #[export]
    #[init(val = RopeParams::default().catch_stamina)]
    catch_stamina: f32,

    /// A leap off the rope adds a jump of this height, in metres.
    #[export]
    #[init(val = RopeParams::default().leap_height)]
    leap_height_m: f32,

    /// The speed of a thrown spike, in m/s.
    #[export]
    #[init(val = RopeParams::default().throw_speed)]
    throw_speed: f32,

    /// The speed of a spike that comes back, in m/s.
    #[export]
    #[init(val = RopeParams::default().return_speed)]
    return_speed: f32,

    /// The bear throws the spike with its arm and has to yank it back before
    /// the next throw. Off: the spike goes and comes at once, as at first.
    #[export]
    #[init(val = true)]
    real_throw: bool,

    /// With `real_throw`: from the press to the release, in seconds.
    #[export]
    #[init(val = ThrowParams::default().wind_up)]
    wind_up_seconds: f32,

    /// The same for a throw straight out of a catch.
    #[export]
    #[init(val = ThrowParams::default().chain_wind_up)]
    chain_wind_up_seconds: f32,

    /// With `real_throw`: the speed of a thrown spike, in m/s.
    #[export]
    #[init(val = ThrowParams::default().throw_speed)]
    real_throw_speed: f32,

    /// The pull before the spike comes out of the rock, in seconds.
    #[export]
    #[init(val = ThrowParams::default().yank)]
    yank_seconds: f32,

    /// With `real_throw`: the speed of a spike that comes back, in m/s.
    #[export]
    #[init(val = ThrowParams::default().back_speed)]
    real_return_speed: f32,

    /// From the spike in the paw to the next wind-up, in seconds.
    #[export]
    #[init(val = ThrowParams::default().catch)]
    catch_seconds: f32,

    /// A press of the button before the spike is back counts for this long,
    /// in seconds.
    #[export]
    #[init(val = ThrowParams::default().keep_press)]
    keep_press_seconds: f32,

    /// How much more rope a bear that falls gets for the catch, in metres. It
    /// pulls this rope in again on its swing.
    #[export]
    #[init(val = ThrowParams::default().spare)]
    spare_rope_m: f32,

    /// On rock this far from its spike, in metres, one press takes the spike
    /// along: it comes back, and the bear plants it where it is. 0: a press only
    /// pulls it back.
    #[export]
    #[init(val = RopeParams::default().replant_far)]
    replant_far_m: f32,

    /// A tired bear that comes off the rock hangs on its rope and pants until it
    /// has this much strength (0 to 1). 0: it goes on at once.
    #[export]
    #[init(val = RopeParams::default().pants_until)]
    pants_until_part: f32,

    /// How far the game looks around the aim for a good place, in degrees.
    #[export]
    #[init(val = RopeParams::default().aim_help.to_degrees())]
    aim_help_degrees: f32,

    /// With no rock in reach, the sign in the air is this far up over the way of the
    /// bear, in degrees.
    #[export]
    #[init(val = RopeParams::default().swing_aim.to_degrees())]
    swing_aim_degrees: f32,

    /// The player holds the rope button this long to aim, in seconds.
    #[export]
    #[init(val = RopeParams::default().hold_to_aim)]
    hold_to_aim_seconds: f32,

    /// With this grip or less, the spike does not hold (0 to 1).
    #[export]
    #[init(val = RopeParams::default().no_hold_grip)]
    no_hold_grip: f32,

    /// With this grip or more, the spike holds for ever (0 to 1).
    #[export]
    #[init(val = RopeParams::default().firm_hold_grip)]
    firm_hold_grip: f32,

    /// Just below `firm_hold_grip`, the spike holds the bear this long, in seconds.
    #[export]
    #[init(val = RopeParams::default().loose_hold_seconds)]
    loose_hold_seconds: f32,

    /// How stiff the rope is when it catches the bear: a rope of 1 m swings on
    /// its stretch with this many radians each second. 0: it does not stretch.
    #[export]
    #[init(val = RopeParams::default().stiff)]
    stiffness: f32,

    /// How much of the bounce goes in the first one (1: no bounce).
    #[export]
    #[init(val = RopeParams::default().stretch_damping)]
    stretch_damping: f32,

    /// A bend slips along an edge if the pull to the side is more than this part
    /// of the push into the rock. 0: it stays where it is.
    #[export]
    #[init(val = RopeParams::default().bend_friction)]
    bend_friction: f32,

    /// In a rappel, the legs hold the middle of the bear this far from the rock,
    /// in metres.
    #[export]
    #[init(val = WallParams::default().stand_off)]
    stand_off_m: f32,

    /// In a rappel, the feet step to the side at this speed, in m/s.
    #[export]
    #[init(val = WallParams::default().side_speed)]
    wall_side_speed: f32,

    /// A bound pushes off the rock at this speed, in m/s.
    #[export]
    #[init(val = WallParams::default().bound_kick)]
    bound_kick: f32,

    /// The rope runs through the paws at this speed in a bound, in m/s.
    #[export]
    #[init(val = WallParams::default().bound_speed)]
    bound_speed: f32,

    /// A bound comes back to the rock this fast, in m/s each second.
    #[export]
    #[init(val = WallParams::default().bound_back)]
    bound_back: f32,

    /// The bear goes over an edge backwards in this time, in seconds.
    #[export]
    #[init(val = WallParams::default().over_seconds)]
    over_edge_seconds: f32,

    /// The thickness of the rope in metres.
    #[export]
    #[init(val = 0.011)]
    thickness_m: f32,

    /// A planted rope is never drawn thinner than this part of its distance
    /// to the camera, thus the player always sees it. 0: its true thickness.
    #[export]
    #[init(val = 0.0075)]
    least_width: f32,

    /// The length of the spike in metres.
    #[export]
    #[init(val = 0.11)]
    spike_length_m: f32,

    /// The colour of the rope.
    #[export]
    #[init(val = Color::from_rgb(0.62, 0.47, 0.27))]
    rope_colour: Color,

    /// The colour of the spike.
    #[export]
    #[init(val = Color::from_rgb(0.42, 0.40, 0.40))]
    spike_colour: Color,

    show: RopeShow,
    /// How strongly the rope shakes after a catch or a plant, in metres.
    shake: f32,
    shake_time: f32,
    /// The line of the drawn rope, for the touch check.
    kept: Option<Vec<Vector3>>,
    /// The rope that rests, as it is drawn now.
    drawn: Option<RopeShow>,
    tube: Option<Gd<MeshInstance3D>>,
    tube_material: Option<Gd<ShaderMaterial>>,
    spike: Option<Gd<MeshInstance3D>>,
    /// The ring for a place in reach, and the one for a place too far away.
    signs: Vec<Gd<MeshInstance3D>>,
    sign_material: Option<Gd<StandardMaterial3D>>,
    /// The rope that the bear wears: on its body part, and on the ragdoll.
    worn: Option<Gd<MeshInstance3D>>,
    worn_on_ragdoll: Option<Gd<MeshInstance3D>>,
    worn_material: Option<Gd<ShaderMaterial>>,
    swing: WornSwing,
    loops: f32,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfRope {
    fn ready(&mut self) {
        self.base_mut().add_to_group(ROPE_GROUP);
        self.base_mut().set_as_top_level(true);
        // After the bear and before the camera takes the frame.
        self.base_mut().set_process_priority(50);
        self.make_nodes();
    }

    fn process(&mut self, delta: f64) {
        self.wear(delta as f32);
        self.draw(delta as f32);
    }
}

impl BfRope {
    /// The tuning values for `rope.rs`. The bear adds what it knows: the
    /// reach of its paws and its gravity.
    pub fn params(&self) -> RopeParams {
        RopeParams {
            length: self.length_m.max(1.0),
            replant_far: self.replant_far_m.max(0.0),
            pants_until: self.pants_until_part.clamp(0.0, 1.0),
            rest_seconds: self.rest_seconds.max(0.0),
            up_speed: self.up_speed.max(0.0),
            down_speed: self.down_speed.max(0.0),
            reel_accel: self.reel_accel.max(0.1),
            up_stamina_seconds: self.up_stamina_seconds,
            push: self.swing_push.max(0.0),
            drag: self.swing_drag.max(0.0),
            max_speed: self.max_swing_speed.max(1.0),
            catch_drop: self.catch_drop_m.max(0.05),
            catch_clearance: self.catch_clearance_m.max(0.25),
            kick_speed: self.kick_speed.max(0.0),
            slack_speed: self.slack_speed.max(1.0),
            wall_speed: self.wall_speed.max(1.0),
            soft_catch: self.soft_catch_speed.max(0.0),
            grip_speed: self.grip_speed.max(self.soft_catch_speed + 1.0),
            catch_stamina: self.catch_stamina.max(0.0),
            lift_speed: self.lift_speed.max(0.0),
            lift_clear: self.lift_clear_m.max(0.2),
            skim_part: self.skim_part.clamp(0.0, 1.0),
            leap_height: self.leap_height_m.max(0.0),
            throw_speed: self.throw_speed,
            return_speed: self.return_speed,
            aim_help: self.aim_help_degrees.clamp(0.0, 60.0).to_radians(),
            swing_aim: self.swing_aim_degrees.clamp(0.0, 90.0).to_radians(),
            hold_to_aim: self.hold_to_aim_seconds.max(0.05),
            no_hold_grip: self.no_hold_grip,
            firm_hold_grip: self.firm_hold_grip.max(self.no_hold_grip + 0.01),
            loose_hold_seconds: self.loose_hold_seconds.max(0.1),
            stiff: self.stiffness.max(0.0),
            stretch_damping: self.stretch_damping.clamp(0.1, 2.0),
            bend_friction: self.bend_friction.max(0.0),
            ..RopeParams::default()
        }
    }

    /// The tuning values of the rappel.
    pub fn wall_params(&self) -> WallParams {
        WallParams {
            stand_off: self.stand_off_m.clamp(0.12, 0.35),
            side_speed: self.wall_side_speed.max(0.0),
            bound_kick: self.bound_kick.max(0.2),
            bound_speed: self.bound_speed.max(0.2),
            bound_back: self.bound_back.max(1.0),
            over_seconds: self.over_edge_seconds.max(0.2),
            ..WallParams::default()
        }
    }

    /// The times of the throw and the yank in this style. `None`: the spike goes
    /// and comes at once. The values of the node are the times of the fast
    /// style. In the other styles, the bear swings the spike around, lobs it, and
    /// hauls the rope in hand over hand (`ThrowParams::of`).
    pub fn throw_params(&self, style: Style) -> Option<ThrowParams> {
        if !self.real_throw {
            return None;
        }
        if style != Style::Fast {
            return Some(ThrowParams::of(style));
        }
        Some(ThrowParams {
            wind_up: self.wind_up_seconds.max(0.0),
            chain_wind_up: self.chain_wind_up_seconds.max(0.0),
            throw_speed: self.real_throw_speed.max(1.0),
            yank: self.yank_seconds.max(0.0),
            back_speed: self.real_return_speed.max(1.0),
            catch: self.catch_seconds.max(0.0),
            keep_press: self.keep_press_seconds.max(0.0),
            spare: self.spare_rope_m.max(0.1),
            ..ThrowParams::of(Style::Fast)
        })
    }

    /// The touch check reads the line that the rope is drawn on.
    pub fn keep_line(&mut self) {
        self.kept.get_or_insert_default();
    }

    pub fn line(&self) -> Vec<Vector3> {
        self.kept.clone().unwrap_or_default()
    }

    /// Tells if the bear can throw the spike.
    pub fn can_throw(&self) -> bool {
        self.can_throw
    }

    /// Sets what the rope looks like, once in each physics step.
    pub fn show(&mut self, show: RopeShow) {
        self.show = show;
    }

    /// Shakes the rope: `amount` is the speed of the pull in m/s.
    pub fn shake(&mut self, amount: f32) {
        self.shake = self.shake.max((amount * 0.012).clamp(0.0, 0.06));
        self.shake_time = 0.0;
    }

    fn make_nodes(&mut self) {
        let mut material = self.rope_material();
        material.set_shader_parameter("least_width", &self.least_width.to_variant());
        let mut tube = MeshInstance3D::new_alloc();
        tube.set_name("Tube");
        tube.set_material_override(&material);
        self.tube_material = Some(material);
        self.base_mut().add_child(&tube);
        self.tube = Some(tube);

        // The spike: `draw` makes its mesh in the world, as that of the rope.
        let mut metal = StandardMaterial3D::new_gd();
        metal.set_albedo(self.spike_colour);
        metal.set_metallic(0.6);
        metal.set_roughness(0.45);
        let mut spike = MeshInstance3D::new_alloc();
        spike.set_name("Spike");
        spike.set_material_override(&metal.upcast::<Material>());
        spike.set_visible(false);
        self.base_mut().add_child(&spike);
        self.spike = Some(spike);

        // The sign of the aim: a whole ring and a broken one.
        let mut glow = StandardMaterial3D::new_gd();
        glow.set_shading_mode(ShadingMode::UNSHADED);
        glow.set_transparency(Transparency::ALPHA);
        glow.set_cull_mode(CullMode::DISABLED);
        glow.set_flag(Flags::DISABLE_DEPTH_TEST, true);
        glow.set_flag(Flags::DISABLE_FOG, true);
        glow.set_render_priority(SIGN_PRIORITY);
        glow.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
        for (name, parts) in [("SignInReach", 1), ("SignTooFar", 4)] {
            let mut sign = MeshInstance3D::new_alloc();
            sign.set_name(name);
            sign.set_mesh(&ring_mesh(parts));
            sign.set_material_override(&glow.clone().upcast::<Material>());
            sign.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            sign.set_visible(false);
            self.base_mut().add_child(&sign);
            self.signs.push(sign);
        }
        self.sign_material = Some(glow);
    }

    fn rope_material(&self) -> Gd<ShaderMaterial> {
        let mut shader = Shader::new_gd();
        shader.set_code(ROPE_SHADER);
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        for (name, value) in [
            ("rope_colour", self.rope_colour.to_variant()),
            ("spike_colour", self.spike_colour.to_variant()),
            ("radius", (0.5 * self.thickness_m).to_variant()),
        ] {
            material.set_shader_parameter(name, &value);
        }
        material
    }

    fn bear(&self) -> Option<Gd<crate::bear::BfBear>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(crate::bear::BEAR_GROUP)?
            .try_cast::<crate::bear::BfBear>()
            .ok()
    }

    /// The rope that the bear wears: loops as a sash, and the spike below
    /// them (`worn_rope.rs`). The mesh is made once. It goes with the body
    /// part, or with the body of the ragdoll.
    fn wear(&mut self, dt: f32) {
        let Some(bear) = self.bear() else {
            return;
        };
        if self.worn.as_ref().is_none_or(|n| !n.is_instance_valid()) {
            let params = WornParams {
                radius: 0.5 * self.thickness_m.max(0.002),
                ..WornParams::default()
            };
            let Some((mut body, mesh)) = bear.bind().worn_rope(&params) else {
                return;
            };
            let material = self.rope_material();
            let mut node = MeshInstance3D::new_alloc();
            node.set_name("WornRope");
            node.set_mesh(&array_mesh(mesh));
            node.set_material_override(&material);
            node.set_layer_mask(body.get_layer_mask());
            body.add_child(&node);
            self.worn = Some(node);
            self.worn_material = Some(material);
            self.swing = WornSwing::default();
            self.loops = loops_left(self.show.out, self.length_m);
        }
        let (Some(node), Some(material)) = (&mut self.worn, &mut self.worn_material) else {
            return;
        };
        let wanted = loops_left(self.show.out, self.length_m);
        let step = WEAR_RATE * dt;
        self.loops += (wanted - self.loops).clamp(-step, step);
        // The ragdoll has its own body: the same rope goes on it.
        let torso = bear.bind().ragdoll_body();
        let has = self
            .worn_on_ragdoll
            .as_ref()
            .is_some_and(|n| n.is_instance_valid());
        if let (Some(mut torso), Some(mesh), false) = (torso, node.get_mesh(), has) {
            let mut copy = MeshInstance3D::new_alloc();
            copy.set_mesh(&mesh);
            copy.set_material_override(&*material);
            copy.set_layer_mask(node.get_layer_mask());
            torso.add_child(&copy);
            self.worn_on_ragdoll = Some(copy);
        }
        let on = bear.bind().visible_body();
        let turn = on.basis.orthonormalized().transposed();
        let middle = Vec3::new(on.origin.x, on.origin.y, on.origin.z);
        let to_body = |w: Vec3| {
            let b = turn * Vector3::new(w.x, w.y, w.z);
            Vec3::new(b.x, b.y, b.z)
        };
        let swing = self.swing.step(middle, to_body, dt);
        material.set_shader_parameter("loops", &self.loops.to_variant());
        let swing = Vector3::new(swing.x, swing.y, swing.z);
        material.set_shader_parameter("swing", &swing.to_variant());
        // The bear fades when the camera is very near: the rope also.
        if let Some(body) = node
            .get_parent()
            .and_then(|p| p.try_cast::<MeshInstance3D>().ok())
        {
            let shown = body.get_instance_shader_parameter("shown");
            if !shown.is_nil() {
                node.set_instance_shader_parameter("shown", &shown);
            }
        }
    }

    fn draw(&mut self, dt: f32) {
        self.shake_time += dt;
        self.shake *= (-3.5 * dt).exp();
        self.draw_sign();
        if self.show.rests && self.drawn.as_ref() == Some(&self.show) {
            return;
        }
        self.drawn = (self.show.rests && self.shake < 1e-4).then(|| self.show.clone());
        let mut pins = self.show.pins.clone();
        let paw = self.show.paw.and_then(|arm| self.bear()?.bind().paw(arm));
        if let Some(paw) = paw {
            pins = vec![Vec3::new(paw.x, paw.y, paw.z)];
        }
        let free = pins.len();
        if let Some(&from) = pins.last() {
            match self.show.end {
                RopeEnd::At(place) => pins.push(place),
                RopeEnd::Bear => {
                    let from = Vector3::new(from.x, from.y, from.z);
                    let way = self.bear().map(|b| b.bind().rope_over_bear(from));
                    pins.extend(way.into_iter().flatten().map(|v| Vec3::new(v.x, v.y, v.z)));
                }
            }
        }
        let out = pins.len() > free;
        if let Some(tube) = &mut self.tube {
            tube.set_visible(out);
        }
        if let Some(spike) = &mut self.spike {
            spike.set_visible(out);
        }
        if !out {
            if let Some(kept) = &mut self.kept {
                kept.clear();
            }
            return;
        }
        let top = pins[0];
        let line = curve(
            &pins,
            free,
            if self.show.tight || self.show.laid {
                0.0
            } else {
                0.06
            },
            self.shake,
            self.shake_time,
            self.show.whip,
        );
        // The rope goes past the head of the bear and not through it.
        let line = match self.bear().filter(|_| self.show.end == RopeEnd::Bear) {
            Some(bear) => {
                let line = line.iter().map(|p| Vector3::new(p.x, p.y, p.z)).collect();
                let line = bear.bind().rope_past_head(line);
                line.iter().map(|p| Vec3::new(p.x, p.y, p.z)).collect()
            }
            None => line,
        };
        let end = line[line.len() - 1];
        let mut line = line;
        line.extend(self.show.tail.iter().skip(1));
        if let Some(kept) = &mut self.kept {
            kept.clear();
            kept.extend(line.iter().map(|p| Vector3::new(p.x, p.y, p.z)));
        }
        let mesh = array_mesh(WornMesh::plain(&line, 0.5 * self.thickness_m.max(0.002)));
        if let Some(tube) = &mut self.tube {
            tube.set_mesh(&mesh);
            if let Some(material) = &mut self.tube_material {
                // All of a rope that lies somewhere comes a little out of the rock.
                let end = if self.show.end == RopeEnd::Bear {
                    end
                } else {
                    Vec3::splat(1.0e6)
                };
                let end = Vector3::new(end.x, end.y, end.z);
                material.set_shader_parameter("bear_at", &end.to_variant());
            }
        }
        // The spike points into the rock. A loose one wiggles.
        // The wave of a whip gets to it at the end.
        let whip = self
            .show
            .whip
            .map_or(0.0, |w| ((w - 0.6) / 0.3).clamp(0.0, 1.0));
        let loose = self.show.loose.max(whip * 1.2);
        let wiggle = loose * loose * 0.25 * (self.shake_time * 31.0).sin();
        let dir = self.show.spike_dir.normalize_or(-Vec3::Y);
        let side = dir.any_orthonormal_vector();
        let dir = (dir + side * wiggle).normalize();
        // With a transform of its own, the spike would be one step behind the end
        // of the rope while the bear swings it around.
        let mesh = array_mesh(cone(top, dir, self.spike_length_m.max(0.02)));
        if let Some(spike) = &mut self.spike {
            spike.set_mesh(&mesh);
        }
    }

    fn draw_sign(&mut self) {
        let sign = self.show.sign;
        for (i, ring) in self.signs.iter_mut().enumerate() {
            let far = i == 1;
            ring.set_visible(sign.is_some_and(|(s, _)| (s.says == Says::TooFar) == far));
        }
        let camera = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        let (Some((sign, strength)), Some(camera)) = (sign, camera) else {
            return;
        };
        let eye = camera.get_global_transform().orthonormalized();
        let mut place = sign.at + sign.normal * 0.02;
        let mut basis = eye.basis * Basis::from_euler(EulerOrder::XYZ, Vector3::RIGHT * FRAC_PI_2);
        if sign.lies {
            let turn = glam::Quat::from_rotation_arc(Vec3::Y, sign.normal.normalize_or(Vec3::Y));
            basis = Basis::from_quaternion(Quaternion::new(turn.x, turn.y, turn.z, turn.w));
        } else if let Some(screen) = camera.get_viewport().map(|v| v.get_visible_rect().size) {
            let high = (0.5 * camera.get_fov().to_radians()).tan();
            let wide = high * screen.x / screen.y.max(1.0);
            let local = eye.affine_inverse() * Vector3::new(place.x, place.y, place.z);
            let (at, _) = on_screen(Vec3::new(local.x, local.y, local.z), (wide, high));
            let at = eye * Vector3::new(at.x, at.y, at.z);
            place = Vec3::new(at.x, at.y, at.z);
        }
        let place = Vector3::new(place.x, place.y, place.z);
        // The same size on the screen at each distance.
        let far = eye.origin.distance_to(place);
        let size = if sign.lies {
            (far * 0.28).clamp(0.6, 5.0)
        } else {
            far * 0.42
        };
        let ring = &mut self.signs[usize::from(sign.says == Says::TooFar)];
        ring.set_global_transform(Transform3D::new(
            basis * Basis::from_scale(Vector3::splat(size)),
            place,
        ));
        if let Some(material) = &mut self.sign_material {
            let colour = match sign.says {
                Says::Holds => Color::from_rgba(1.0, 0.96, 0.78, 0.95),
                Says::ComesLoose | Says::TooFast | Says::FarBelow => {
                    Color::from_rgba(1.0, 0.45, 0.05, 0.95)
                }
                Says::TooFar => Color::from_rgba(1.0, 0.36, 0.24, 0.95),
            };
            material.set_albedo(colour.with_alpha(colour.a * strength));
        }
    }
}

/// The line that the rope is drawn along: through all pins, with a sag in
/// the free part (the one that ends at pin `free`) and a shake that goes
/// away.
///
/// `whip` is how far a wave went that runs up the free part to the spike.
fn curve(
    pins: &[Vec3],
    free: usize,
    sag: f32,
    shake: f32,
    time: f32,
    whip: Option<f32>,
) -> Vec<Vec3> {
    /// How high the wave is, and how long a part of the rope it takes.
    const WAVE_M: f32 = 0.2;
    const WAVE_PART: f32 = 0.13;
    let mut line = vec![pins[0]];
    for (i, w) in pins.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let long = a.distance(b);
        let bent = i + 1 == free && (sag > 0.0 || shake > 1e-4 || whip.is_some());
        let n = if bent {
            ((long / PIECE_M).ceil() as usize).clamp(1, MAX_PIECES)
        } else {
            1
        };
        let along = (b - a).normalize_or(-Vec3::Y);
        let side = along.any_orthonormal_vector();
        // Less sag on a rope that hangs straight down.
        let level = 1.0 - along.y * along.y;
        for k in 1..=n {
            let t = k as f32 / n as f32;
            let mut p = a.lerp(b, t);
            if bent {
                p.y -= 4.0 * t * (1.0 - t) * (sag * long * level).min(0.35);
                let wave = (t * std::f32::consts::PI * 3.0).sin() * (time * 38.0).cos();
                p += side * (shake * wave);
                if let Some(gone) = whip {
                    // The arm goes up and down first, and then the wave is off.
                    let from_wave = (t - (1.1 - 1.2 * gone)) / WAVE_PART;
                    let high = (WAVE_M * long.min(4.0) / 4.0) * (gone * 5.0).min(1.0);
                    let up = (Vec3::Y - along * along.y).normalize_or(side);
                    let up = (up + side).normalize_or(side);
                    p += up * (high * (-from_wave * from_wave).exp() * (t * 12.0).min(1.0));
                }
            }
            line.push(p);
        }
    }
    line
}

/// The spike: a cone with its head at the end of the rope and its point along
/// `dir`.
fn cone(at: Vec3, dir: Vec3, long: f32) -> WornMesh {
    const SIDES: i32 = 6;
    const HEAD_R: f32 = 0.011;
    let (from, to) = (at - dir * (0.32 * long), at + dir * (0.68 * long));
    let a = dir.any_orthonormal_vector();
    let b = dir.cross(a);
    let mut mesh = WornMesh {
        positions: vec![from],
        normals: vec![-dir],
        uvs: Vec::new(),
        colours: Vec::new(),
        indices: Vec::new(),
    };
    for i in 0..SIDES {
        let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        let out = a * cos + b * sin;
        let rim = from + out * HEAD_R;
        // The head, the side at the head, and the side at the point.
        mesh.positions.extend([rim, rim, to + out * 0.001]);
        mesh.normals.extend([-dir, out, out]);
        let (now, next) = (1 + 3 * i, 1 + 3 * ((i + 1) % SIDES));
        mesh.indices.extend([0, now, next]);
        mesh.indices
            .extend([now + 1, now + 2, next + 1, next + 1, now + 2, next + 2]);
    }
    mesh.uvs = vec![glam::Vec2::ZERO; mesh.positions.len()];
    mesh.colours = vec![[1.0; 3]; mesh.positions.len()];
    mesh
}

fn ring_mesh(parts: usize) -> Gd<ArrayMesh> {
    let (points, light, indices) = rope_sign::ring(parts);
    array_mesh(WornMesh {
        normals: vec![Vec3::Y; points.len()],
        uvs: vec![glam::Vec2::ZERO; points.len()],
        colours: light.iter().map(|&l| [l; 3]).collect(),
        positions: points,
        indices,
    })
}

fn array_mesh(mesh: WornMesh) -> Gd<ArrayMesh> {
    let vector = |v: &Vec3| Vector3::new(v.x, v.y, v.z);
    let positions: PackedVector3Array = mesh.positions.iter().map(vector).collect();
    let normals: PackedVector3Array = mesh.normals.iter().map(vector).collect();
    let uvs: PackedVector2Array = mesh.uvs.iter().map(|v| Vector2::new(v.x, v.y)).collect();
    let colours: PackedColorArray = mesh
        .colours
        .iter()
        .map(|c| Color::from_rgb(c[0], c[1], c[2]))
        .collect();
    let indices = PackedInt32Array::from(mesh.indices);
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_rope_goes_through_each_pin() {
        let pins = [
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(1.0, 4.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
        ];
        let line = curve(&pins, 2, 0.06, 0.02, 0.3, None);
        for pin in pins {
            let near = line
                .iter()
                .map(|p| p.distance(pin))
                .fold(f32::MAX, f32::min);
            assert!(near < 1e-3, "{pin}: {near}");
        }
        // A tight rope with no shake is straight.
        assert_eq!(curve(&pins, 2, 0.0, 0.0, 0.3, None).len(), pins.len());
        // A loose rope sags.
        let level = [Vec3::ZERO, Vec3::X * 4.0];
        let low = curve(&level, 1, 0.06, 0.0, 0.0, None)
            .iter()
            .map(|p| p.y)
            .fold(f32::MAX, f32::min);
        assert!((-0.4..-0.1).contains(&low), "{low}");
        // A wave goes from the bear to the spike, and both ends stay.
        let level = [Vec3::X * 6.0, Vec3::ZERO];
        let mut last = f32::MIN;
        for gone in [0.3, 0.5, 0.7, 0.9] {
            let line = curve(&level, 1, 0.0, 0.0, 0.0, Some(gone));
            let top = line.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            assert!(top.y > 0.08 && top.x > last, "{gone}: {top}");
            assert_eq!(line[0], level[0]);
            last = top.x;
        }
    }
}

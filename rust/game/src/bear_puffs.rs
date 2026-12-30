//! What flies off the bear when it fails: dust on a hard hit, and bits of
//! stuffing from a seam that gives. Comic and soft, as a stuffed toy.
//!
//! One pool of [`POOL`] bits and one MultiMesh, so it is 1 draw call while
//! something flies and none at all when nothing does. `Hits` finds the hits
//! from the velocity of the bear, so the movement code calls nothing. The
//! top of the file has no Godot types, and unit tests cover it.

use crate::bear::BfBear;
use crate::flow::{MoveState, MoveView};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use glam::Vec3;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{
    INode3D, Material, Mesh, MultiMesh, MultiMeshInstance3D, Node3D, PhysicsRayQueryParameters3D,
    QuadMesh, Shader, ShaderMaterial,
};
use godot::prelude::*;

/// The most bits in the air at one time.
pub const POOL: usize = 40;
/// The numbers of one instance: the transform, the colour, the extra values.
const STRIDE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Dust,
    /// A bit of stuffing: it goes down slowly, lies there, and goes.
    Fluff,
}

#[derive(Clone, Copy, Debug)]
struct Bit {
    kind: Kind,
    at: Vec3,
    velocity: Vec3,
    /// The size at the start, in metres.
    size: f32,
    age: f32,
    life: f32,
    colour: [f32; 3],
    seed: f32,
    turn: f32,
}

impl Bit {
    /// Dust spreads. Stuffing goes small at its end, so nothing blinks out.
    fn size_now(&self) -> f32 {
        let k = (self.age / self.life).min(1.0);
        match self.kind {
            Kind::Dust => self.size * (1.0 + 2.2 * (1.0 - (1.0 - k) * (1.0 - k))),
            Kind::Fluff => self.size * ((1.0 - k) * 5.0).min(1.0),
        }
    }
}

/// The bits in the air. The oldest goes when the pool is full.
#[derive(Clone, Debug, Default)]
struct Bits {
    bits: Vec<Bit>,
    /// The floor under the last burst.
    floor: f32,
    random: u32,
}

impl Bits {
    /// A number from 0 to 1. It is not the random of the game, so a replay
    /// stays the same.
    fn any(&mut self) -> f32 {
        let mut x = self.random.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        (x >> 8) as f32 / 16_777_216.0
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.any()
    }

    /// A direction in the half space of `out`. `flat` is 1 for a ring along
    /// the surface and 0 for all of the half space.
    fn way(&mut self, out: Vec3, flat: f32) -> Vec3 {
        let turn = self.any() * std::f32::consts::TAU;
        let (a, b) = out.any_orthonormal_pair();
        let along = a * turn.cos() + b * turn.sin();
        let up = self.between(0.1, 1.0) * (1.0 - flat) + 0.12 * flat;
        (along * (1.0 - up * up).max(0.0).sqrt() + out * up).normalize_or(out)
    }

    fn add(&mut self, bit: Bit) {
        if self.bits.len() >= POOL {
            self.bits.remove(0);
        }
        self.bits.push(bit);
    }

    /// Dust that runs out along the surface that the bear hit.
    fn dust(&mut self, at: Vec3, out: Vec3, count: usize, power: f32, colour: [f32; 3]) {
        for _ in 0..count {
            let way = self.way(out, 0.8);
            let speed = self.between(0.5, 1.3) * power;
            let shade = self.between(0.88, 1.12);
            let bit = Bit {
                kind: Kind::Dust,
                at: at + way * 0.05,
                velocity: way * speed + out * 0.15,
                size: self.between(0.07, 0.13) * (0.7 + 0.3 * power),
                age: 0.0,
                life: self.between(0.45, 0.85),
                colour: colour.map(|c| (c * shade).min(1.0)),
                seed: self.any(),
                turn: 0.0,
            };
            self.add(bit);
        }
    }

    /// Bits of stuffing that pop out and float down.
    fn fluff(&mut self, at: Vec3, out: Vec3, count: usize, power: f32, big: f32) {
        for _ in 0..count {
            let way = self.way(out, 0.0);
            let speed = self.between(0.7, 1.9) * power;
            let bit = Bit {
                kind: Kind::Fluff,
                at: at + way * 0.02,
                velocity: way * speed + Vec3::Y * 0.6 * power,
                size: self.between(0.018, 0.040) * big,
                age: 0.0,
                life: self.between(1.6, 3.0),
                colour: STUFFING,
                seed: self.any(),
                turn: self.between(-3.0, 3.0),
            };
            self.add(bit);
        }
    }

    fn step(&mut self, dt: f32) {
        let floor = self.floor;
        for b in &mut self.bits {
            b.age += dt;
            match b.kind {
                Kind::Dust => {
                    b.velocity *= (-3.2 * dt).exp();
                    b.velocity.y += 0.25 * dt;
                }
                Kind::Fluff => {
                    // It is light: the air stops it at once, and it sinks
                    // with a sway.
                    b.velocity *= (-3.0 * dt).exp();
                    b.velocity.y -= 3.2 * dt;
                    let sway = (b.age * 5.0 + b.seed * 6.0).sin() * 0.5 * dt;
                    b.velocity.x += sway;
                }
            }
            b.at += b.velocity * dt;
            let low = floor + b.size_now() * 0.42;
            if b.at.y < low {
                b.at.y = low;
                b.velocity = Vec3::ZERO;
                b.turn = 0.0;
            }
        }
        self.bits.retain(|b| b.age < b.life);
    }

    /// Writes the instances. Gives the number of them.
    fn write(&self, buffer: &mut [f32]) -> usize {
        for (b, out) in self.bits.iter().zip(buffer.chunks_exact_mut(STRIDE)) {
            let k = b.age / b.life;
            let size = b.size_now();
            let alpha = match b.kind {
                Kind::Dust => (1.0 - k) * (1.0 - k) * 0.85,
                Kind::Fluff => 1.0,
            };
            let kind = f32::from(b.kind == Kind::Fluff);
            let [r, g, blue] = b.colour;
            out.copy_from_slice(&[
                size,
                0.0,
                0.0,
                b.at.x,
                0.0,
                size,
                0.0,
                b.at.y,
                0.0,
                0.0,
                size,
                b.at.z, // place
                r,
                g,
                blue,
                alpha, // colour
                kind,
                b.seed,
                b.turn * b.age,
                0.0,
            ]);
        }
        self.bits.len().min(buffer.len() / STRIDE)
    }
}

/// The colour of the stuffing: a warm cotton (sRGB).
pub const STUFFING: [f32; 3] = [0.93, 0.89, 0.80];

/// A hit that the bear feels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HitNow {
    /// The way out of the surface.
    out: Vec3,
    /// How much speed the bear lost, in m/s.
    speed: f32,
}

/// Finds the hits: a speed that goes in one step.
#[derive(Clone, Copy, Debug, Default)]
struct Hits {
    before: Vec3,
    was: MoveState,
    /// No new hit for this time: one hit takes some steps.
    quiet: f32,
    /// `MoveView::hit_age` of the step before.
    age: f32,
}

impl Hits {
    /// A bonk, a slam or a wreck that the rules of the bear just gave
    /// (`knock.rs`). `bonk` and `slam` are the speeds of the small and the
    /// full puff.
    fn told(&mut self, view: &MoveView, bonk: f32, slam: f32) -> Option<HitNow> {
        let new = view.hit_age < self.age;
        self.age = view.hit_age;
        if !new || view.hit_power <= 0.0 {
            return None;
        }
        // The change of the speed in this step is the same hit.
        self.quiet = 0.12;
        Some(HitNow {
            out: view.hit_normal.normalize_or(Vec3::Y),
            speed: bonk + (slam - bonk) * view.hit_power.min(2.0),
        })
    }

    /// `least` is the speed of the softest hit that shows, in m/s.
    fn step(&mut self, velocity: Vec3, state: MoveState, dt: f32, least: f32) -> Option<HitNow> {
        let change = velocity - self.before;
        let was = self.was;
        self.before = velocity;
        self.was = state;
        self.quiet = (self.quiet - dt).max(0.0);
        // Paws that catch a wall and water are no hit. A tumble starts with
        // a push that is no hit too.
        let soft = |s: MoveState| {
            matches!(
                s,
                MoveState::Climb | MoveState::Mantle | MoveState::Swim | MoveState::Dive
            )
        };
        if soft(state) || soft(was) || self.quiet > 0.0 {
            return None;
        }
        let speed = change.length();
        // A hit takes speed away. A throw gives speed, so it is no hit. More
        // than 40 m/s is a jump to a new place.
        let into = (change - velocity).dot(change / speed.max(0.01));
        if speed < least || into < least * 0.8 || speed > 40.0 {
            return None;
        }
        self.quiet = 0.12;
        Some(HitNow {
            out: change / speed,
            speed,
        })
    }
}

/// The shader of the bits: soft dust and lumpy cotton on one card.
const PUFF_SHADER: &str = r"
shader_type spatial;
render_mode blend_mix, cull_disabled, depth_draw_never, specular_disabled;

varying flat vec4 extra;
varying float up_side;

void vertex() {
    extra = INSTANCE_CUSTOM;
    float size = length(MODEL_MATRIX[0].xyz);
    float c = cos(extra.z);
    float s = sin(extra.z);
    vec2 p = mat2(vec2(c, s), vec2(-s, c)) * VERTEX.xy * size;
    vec3 at = MODEL_MATRIX[3].xyz + INV_VIEW_MATRIX[0].xyz * p.x + INV_VIEW_MATRIX[1].xyz * p.y;
    MODELVIEW_MATRIX = VIEW_MATRIX;
    MODELVIEW_NORMAL_MATRIX = mat3(VIEW_MATRIX);
    VERTEX = at;
    // The light of the ground: it comes from above.
    NORMAL = vec3(0.0, 1.0, 0.0);
    up_side = p.y / max(size, 1e-4);
}

float blob(vec2 p, vec2 at, float r) {
    return 1.0 - length(p - at) / r;
}

void fragment() {
    vec2 p = UV * 2.0 - 1.0;
    float a = extra.y * 6.283;
    // Lumps of different sizes, at other places for each bit.
    vec2 q = vec2(cos(a), sin(a)) * 0.30;
    vec2 r = fract(vec2(extra.y * 7.31, extra.y * 13.7));
    float d = blob(p, q * 0.6, 0.72);
    d = max(d, blob(p, vec2(-q.y, q.x) * (1.0 + r.x) - q * 0.3, 0.34 + 0.22 * r.y));
    d = max(d, blob(p, vec2(q.y, -q.x) * (1.4 - 0.5 * r.y) - q * 0.6, 0.52 - 0.20 * r.x));
    d = max(d, blob(p, -q * (1.2 + 0.7 * r.x) + vec2(q.y, -q.x) * (r.y - 0.5), 0.38));
    vec3 colour = pow(COLOR.rgb, vec3(2.2));
    if (extra.x > 0.5) {
        // Cotton: a clear edge, light on top and in the middle of a lump.
        ALPHA = COLOR.a * smoothstep(0.0, 0.14, d);
        ALBEDO = colour * mix(0.62, 1.0, clamp(d * 1.1 + 0.35 + up_side * 0.7, 0.0, 1.0));
    } else {
        ALPHA = COLOR.a * smoothstep(0.0, 0.75, d);
        ALBEDO = colour;
    }
}

void light() {
    // Cotton keeps some of its light in a shadow, as the tuft of a seam does.
    float lit = extra.x > 0.5 ? mix(0.35, 1.0, ATTENUATION) : ATTENUATION;
    DIFFUSE_LIGHT += (0.35 + 0.65 * max(dot(NORMAL, LIGHT), 0.0)) * LIGHT_COLOR / PI * lit;
}
";

/// The shader of the stuffing that looks out of a seam: cotton keeps its
/// light, also on its dark side.
pub const COTTON_SHADER: &str = r"
shader_type spatial;
render_mode specular_disabled;
void fragment() {
    ALBEDO = COLOR.rgb;
    ROUGHNESS = 1.0;
}
void light() {
    float across = clamp(dot(NORMAL, LIGHT) * 0.5 + 0.5, 0.0, 1.0);
    DIFFUSE_LIGHT += (0.25 + 0.75 * across * across) * LIGHT_COLOR / PI
        * mix(0.35, 1.0, ATTENUATION);
}
";

/// The bits around the bear. `BfBear` makes it.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfBearPuffs {
    /// The softest hit that makes dust, in m/s of lost speed.
    #[export]
    #[init(val = 3.0)]
    bonk_speed: f32,

    /// A hit this hard makes the most dust, and stuffing comes out, in m/s.
    #[export]
    #[init(val = 9.0)]
    slam_speed: f32,

    /// A landing on the feet makes dust only above this speed, in m/s.
    #[export]
    #[init(val = 5.0)]
    land_speed: f32,

    /// How many bits fly (1 is normal, 0 none).
    #[export]
    #[init(val = 1.0)]
    amount: f32,

    bits: Bits,
    hits: Hits,
    mesh: Option<Gd<MultiMesh>>,
    node: Option<Gd<MultiMeshInstance3D>>,
    buffer: Vec<f32>,
    /// The time of one step while nothing flies, in microseconds (smoothed).
    idle_us: f32,
    /// The time of one step while bits fly, in microseconds (smoothed).
    busy_us: f32,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfBearPuffs {
    fn physics_process(&mut self, delta: f64) {
        let start = std::time::Instant::now();
        self.look_for_hit(delta as f32);
        let us = start.elapsed().as_secs_f32() * 1e6;
        if self.bits.bits.is_empty() {
            self.idle_us += (us - self.idle_us) * 0.05;
        }
    }

    fn process(&mut self, delta: f64) {
        if self.bits.bits.is_empty() {
            return;
        }
        let start = std::time::Instant::now();
        self.bits.step(delta as f32);
        let n = self.bits.write(&mut self.buffer);
        if let (Some(mesh), Some(node)) = (&mut self.mesh, &mut self.node) {
            node.set_visible(n > 0);
            mesh.set_visible_instance_count(n as i32);
            if n > 0 {
                mesh.set_buffer(&PackedFloat32Array::from(self.buffer.as_slice()));
                let near = self.bits.bits[n - 1].at;
                let box_at = to_godot(near) - Vector3::ONE * 4.0;
                node.set_custom_aabb(Aabb::new(box_at, Vector3::ONE * 8.0));
            }
        }
        let us = start.elapsed().as_secs_f32() * 1e6;
        self.busy_us += (us - self.busy_us) * 0.1;
    }
}

#[godot_api]
impl BfBearPuffs {
    /// The time of one step in microseconds, for the cost check: x while
    /// nothing flies, y while bits fly.
    #[func]
    pub fn microseconds(&self) -> Vector2 {
        Vector2::new(self.idle_us, self.busy_us)
    }

    /// The number of bits in the air.
    #[func]
    pub fn count(&self) -> i64 {
        self.bits.bits.len() as i64
    }
}

impl BfBearPuffs {
    /// Stuffing pops out at a place in the world. `out` is the way that it
    /// goes, and `power` 1 is a limb that comes off.
    pub fn stuffing(&mut self, at: Vector3, out: Vector3, count: i32, power: f32) {
        self.find_floor(at);
        let n = (count.max(0) as f32 * self.amount.max(0.0)).round() as usize;
        let out = to_glam(out).normalize_or(Vec3::Y);
        self.bits
            .fluff(to_glam(at), out, n, power, 0.75 + 0.45 * power);
        self.make_pool();
    }

    fn look_for_hit(&mut self, dt: f32) {
        let Some(bear) = self
            .base()
            .get_parent()
            .and_then(|p| p.try_cast::<BfBear>().ok())
        else {
            return;
        };
        let velocity = to_glam(bear.get_velocity());
        let view = *bear.bind().move_view();
        let least = self.bonk_speed.max(0.5);
        let told = self.hits.told(&view, least, self.slam_speed);
        let seen = self.hits.step(velocity, view.state, dt, least);
        let Some(hit) = told.or(seen) else {
            return;
        };
        let on_feet = view.state != MoveState::Tumble && hit.out.y > 0.7;
        if told.is_none() && on_feet && hit.speed < self.land_speed {
            return;
        }
        let feet = bear.get_global_position();
        // No dust under water.
        let wet = self.terrain().is_some_and(|t| {
            let water = t.bind().water_at_point(feet.x, feet.y + 0.2, feet.z, 0.2);
            water.is_some_and(|w| w.level > feet.y + 0.1)
        });
        if !wet {
            self.hit(feet, hit, on_feet);
        }
    }

    fn hit(&mut self, feet: Vector3, hit: HitNow, on_feet: bool) {
        let hard = ((hit.speed - self.bonk_speed) / (self.slam_speed - self.bonk_speed).max(0.1))
            .clamp(0.0, 1.0);
        // The surface is on the other side of the bear.
        let middle = to_glam(feet) + Vec3::Y * if on_feet { 0.03 } else { 0.2 };
        let at = middle - hit.out * if on_feet { 0.0 } else { 0.13 };
        self.find_floor(to_godot(at));
        let at = at.max(Vec3::new(f32::MIN, self.bits.floor + 0.02, f32::MIN));
        let colour = self.ground_colour(feet);
        let many = self.amount.max(0.0);
        let dust = ((5.0 + 11.0 * hard) * many).round() as usize;
        self.bits.dust(at, hit.out, dust, 0.8 + 0.9 * hard, colour);
        // A toy that is thrown hard loses a little of what is in it.
        let fluff = ((hard - 0.35).max(0.0) * 9.0 * many).round() as usize;
        if !on_feet {
            self.bits.fluff(at, hit.out, fluff, 0.9, 0.75);
        }
        self.make_pool();
    }

    /// The floor under a place, with one ray.
    fn find_floor(&mut self, at: Vector3) {
        let from = at + Vector3::UP * 0.1;
        let mut floor = at.y - 1.5;
        let space = self
            .base()
            .get_world_3d()
            .and_then(|w| w.get_direct_space_state());
        if let Some(mut space) = space {
            if let Some(mut q) =
                PhysicsRayQueryParameters3D::create(from, from + Vector3::DOWN * 1.6)
            {
                q.set_collision_mask(crate::lost_limb::WORLD_LAYER);
                if let Some(p) = space
                    .intersect_ray(&q)
                    .get("position")
                    .and_then(|p| p.try_to::<Vector3>().ok())
                {
                    floor = p.y;
                }
            }
        }
        self.bits.floor = floor;
    }

    fn terrain(&self) -> Option<Gd<BfTerrain>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok())
    }

    /// The colour of the dust: the ground there, a little paler.
    fn ground_colour(&self, at: Vector3) -> [f32; 3] {
        const PLAIN: [f32; 3] = [0.66, 0.54, 0.38];
        let Some(terrain) = self.terrain() else {
            return PLAIN;
        };
        let terrain = terrain.bind();
        let map = terrain.ground_colours();
        // One sample for each metre, with the origin in the middle.
        let n = (map.len() as f32).sqrt() as usize;
        let cell = |v: f32| (v + n as f32 * 0.5).max(0.0) as usize;
        let c = map.get(cell(at.z).min(n.max(1) - 1) * n + cell(at.x).min(n.max(1) - 1));
        c.map_or(PLAIN, |c| {
            c.map(|v| (f32::from(v) / 255.0 * 0.8 + 0.2).min(1.0))
        })
    }

    /// Makes the MultiMesh at the first burst.
    fn make_pool(&mut self) {
        if self.mesh.is_some() {
            return;
        }
        self.buffer = vec![0.0; POOL * STRIDE];
        let mut shader = Shader::new_gd();
        shader.set_code(PUFF_SHADER);
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::ONE);
        quad.set_material(&material.upcast::<Material>());
        let mut mesh = MultiMesh::new_gd();
        mesh.set_transform_format(TransformFormat::TRANSFORM_3D);
        mesh.set_use_colors(true);
        mesh.set_use_custom_data(true);
        mesh.set_mesh(&quad.upcast::<Mesh>());
        mesh.set_instance_count(POOL as i32);
        mesh.set_visible_instance_count(0);
        let mut node = MultiMeshInstance3D::new_alloc();
        node.set_name("Bits");
        node.set_as_top_level(true);
        node.set_multimesh(&mesh);
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        self.base_mut().add_child(&node);
        node.set_global_transform(Transform3D::IDENTITY);
        self.mesh = Some(mesh);
        self.node = Some(node);
    }
}

fn to_glam(v: Vector3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_godot(v: Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn a_wall_that_stops_the_bear_is_a_hit() {
        let mut h = Hits::default();
        let run = Vec3::new(5.0, 0.0, 0.0);
        for _ in 0..60 {
            let part = h.before + (run - h.before) * 0.2;
            assert_eq!(h.step(part, MoveState::Run, DT, 3.0), None, "a start");
        }
        let hit = h.step(Vec3::new(-1.0, 0.0, 0.0), MoveState::Run, DT, 3.0);
        let hit = hit.expect("the wall is a hit");
        assert!(hit.out.x < -0.99 && hit.speed > 5.5);
        // The next steps of the same hit are quiet.
        assert_eq!(h.step(run, MoveState::Run, DT, 3.0), None);
    }

    #[test]
    fn a_bonk_of_the_rules_shows_once() {
        let mut hits = Hits::default();
        let mut view = MoveView::default();
        assert_eq!(hits.told(&view, 3.0, 9.0), None);
        view.hit_age = 0.0;
        view.hit_power = 0.5;
        view.hit_normal = Vec3::X;
        let hit = hits.told(&view, 3.0, 9.0).expect("a bonk");
        assert_eq!(hit.out, Vec3::X);
        assert_eq!(hit.speed, 6.0);
        // The speed that goes in the same step is not a second hit.
        hits.before = Vec3::X * -5.0;
        assert_eq!(hits.step(Vec3::X, MoveState::Run, 0.016, 3.0), None);
        view.hit_age = 0.016;
        assert_eq!(hits.told(&view, 3.0, 9.0), None);
    }

    #[test]
    fn a_catch_and_a_fall_are_no_hit() {
        let mut h = Hits::default();
        assert_eq!(
            h.step(Vec3::X * 7.0, MoveState::Tumble, DT, 3.0),
            None,
            "a throw"
        );
        h.step(Vec3::X * 7.0, MoveState::Air, DT, 3.0);
        assert_eq!(h.step(Vec3::ZERO, MoveState::Climb, DT, 3.0), None);
        let mut v = Vec3::ZERO;
        let mut h = Hits::default();
        for _ in 0..120 {
            v.y -= 19.6 * DT;
            assert_eq!(h.step(v, MoveState::Air, DT, 3.0), None);
        }
    }

    #[test]
    fn the_pool_never_grows_and_the_bits_go() {
        let mut b = Bits::default();
        for _ in 0..10 {
            b.dust(Vec3::ZERO, Vec3::Y, 16, 1.5, STUFFING);
            b.fluff(Vec3::Y, Vec3::X, 24, 1.0, 1.0);
        }
        assert_eq!(b.bits.len(), POOL);
        let mut buffer = vec![0.0; POOL * STRIDE];
        for _ in 0..(4 * 60) {
            b.step(DT);
            assert!(b.bits.iter().all(|b| b.at.is_finite() && b.at.y >= 0.0));
            b.write(&mut buffer);
        }
        assert!(b.bits.is_empty());
        assert_eq!(b.write(&mut buffer), 0);
    }
}

//! A limb that came off the bear (R12). It is a Jolt rigid body that
//! falls and rolls. When it is at rest, it freezes and becomes static,
//! so it stays in the world at almost no cost. The bear sews it on
//! again when it touches it.

use crate::bear::in_the_air;
use crate::bear_shape::PartId;
use crate::swim::{part_push, PartWater};
use crate::terrain::{BfTerrain, WaterAt, TERRAIN_GROUP};
use crate::tumble::{BodyDef, Collider};
use godot::classes::rigid_body_3d::FreezeMode;
use godot::classes::{
    CapsuleShape3D, CollisionShape3D, IRigidBody3D, Material, Mesh, MeshInstance3D,
    PhysicsMaterial, RigidBody3D, Shape3D, SphereShape3D,
};
use godot::prelude::*;

/// The group of all lost limbs. The bear finds them there.
pub const LOST_LIMB_GROUP: &str = "bf_lost_limb";
/// The physics layer of the parts of the bear: the ragdoll and the lost
/// limbs (layer 5). The world is on layer 1.
pub const BEAR_PARTS_LAYER: u32 = 1 << 4;
/// The turn damping of a lost limb (1/s). It stops the limb from rolling
/// down a long slope.
const LOST_ANGULAR_DAMP: f32 = 6.0;
/// The speed damping of a lost limb (1/s).
const LOST_LINEAR_DAMP: f32 = 0.6;
/// A limb hops to its bear in this time, in seconds, and this high.
const HOP_S: f32 = 0.42;
const HOP_HIGH_M: f32 = 0.22;
/// It stays at a bear that sews for this time, in seconds.
const STAYS_S: f32 = 0.6;
/// The physics layer of the world.
pub const WORLD_LAYER: u32 = 1;

/// The hop of a limb to its bear, and how far it is (1: it is there).
#[derive(Clone, Copy)]
struct Hop {
    from: Transform3D,
    to: Transform3D,
    part: f32,
}

/// A limb on the ground. `BfBear` makes it.
#[derive(GodotClass)]
#[class(base = RigidBody3D, init)]
pub struct BfLostLimb {
    /// The limb, in the order of `LIMBS` (0 left arm to 3 right leg).
    limb: usize,
    /// The time that the limb is at rest now.
    rest: f32,
    /// The time since the limb came off.
    age: f32,
    /// How the limb floats (S-170).
    float: Option<FloatShape>,
    /// The drag of the water (1/s) and the gravity on the limb (m/s²).
    #[init(val = 6.0)]
    water_drag: f32,
    #[init(val = 19.6)]
    gravity: f32,
    /// The limb is in water that is deep enough to float in.
    afloat: bool,
    /// The limb hops to its bear.
    hop: Option<Hop>,
    base: Base<RigidBody3D>,
}

#[godot_api]
impl IRigidBody3D for BfLostLimb {
    fn physics_process(&mut self, delta: f64) {
        let dt = delta as f32;
        if self.hop_on(dt) {
            return;
        }
        self.age += dt;
        let speed = self.base().get_linear_velocity().length();
        let spin = self.base().get_angular_velocity().length();
        if speed < 0.05 && spin < 0.5 {
            self.rest += dt;
        } else {
            self.rest = 0.0;
        }
        self.float_in_water(dt);
        let caught = self.catch_under_floor();
        // At rest, or after a long time: the limb becomes static. A river
        // carries it for longer.
        let (rest, age) = if self.afloat {
            (2.0, 120.0)
        } else {
            (0.6, 20.0)
        };
        if caught || self.rest > rest || self.age > age {
            self.base_mut().set_freeze_mode(FreezeMode::STATIC);
            self.base_mut().set_freeze_enabled(true);
            self.base_mut().set_physics_process(false);
        }
    }
}

#[godot_api]
impl BfLostLimb {
    /// The name of the limb, for example "LeftArm".
    #[func]
    pub fn limb_name(&self) -> GString {
        GString::from(crate::tear::Seams::limb_name(self.limb))
    }

    /// Tells if the limb is at rest and static.
    #[func]
    pub fn is_frozen(&self) -> bool {
        self.base().is_freeze_enabled()
    }
}

impl BfLostLimb {
    pub fn limb(&self) -> usize {
        self.limb
    }

    /// The distance from a point to the nearest part of the limb, in metres.
    pub fn distance_to(&self, point: Vector3) -> f32 {
        let at = self.base().get_global_transform();
        let [a, b] = self.float.map_or([Vector3::ZERO; 2], |f| f.ends);
        let (a, b) = (at * a, at * b);
        let along = b - a;
        let part = (point - a).dot(along) / along.length_squared().max(1e-6);
        point.distance_to(a + along * part.clamp(0.0, 1.0))
    }

    /// The limb hops in an arc to `to`, its place at the seam of its bear, and
    /// stays there for a moment. A second call moves the place with the bear.
    /// Gives true for a new hop.
    pub fn hop_to(&mut self, to: Transform3D) -> bool {
        if let Some(hop) = &mut self.hop {
            hop.to = to;
            hop.part = hop.part.min(1.0);
            return false;
        }
        let from = self.base().get_global_transform();
        self.hop = Some(Hop {
            from,
            to,
            part: 0.0,
        });
        self.base_mut().set_freeze_mode(FreezeMode::STATIC);
        self.base_mut().set_freeze_enabled(true);
        self.base_mut().set_physics_process(true);
        true
    }

    /// Tells if the limb hops to its bear or waits there.
    pub fn is_hopping(&self) -> bool {
        self.hop.is_some()
    }

    /// One step of the hop. After it, the limb falls and rolls again. Gives
    /// false if there is none.
    fn hop_on(&mut self, dt: f32) -> bool {
        let Some(mut hop) = self.hop else {
            return false;
        };
        hop.part += dt / HOP_S;
        let part = hop.part;
        let at = if part < 1.0 {
            // It turns once on its way.
            let way = hop.to.origin - hop.from.origin;
            let axis = Vector3::UP.cross(way).try_normalized();
            let spin = std::f32::consts::TAU * part;
            let turn = Basis::from_axis_angle(axis.unwrap_or(Vector3::UP), spin);
            let basis = hop.from.basis.slerp(&hop.to.basis, part);
            let high = HOP_HIGH_M * 4.0 * part * (1.0 - part);
            Transform3D::new(
                turn * basis,
                hop.from.origin + way * part + Vector3::UP * high,
            )
        } else {
            let now = self.base().get_global_transform();
            now.interpolate_with(&hop.to, 1.0 - (-14.0 * dt).exp())
        };
        self.base_mut().set_global_transform(at);
        self.hop = (part < 1.0 + STAYS_S / HOP_S).then_some(hop);
        if self.hop.is_none() {
            (self.rest, self.age) = (0.0, 0.0);
            self.base_mut().set_freeze_enabled(false);
        }
        true
    }

    /// Tells if the limb floats in water.
    pub fn is_afloat(&self) -> bool {
        self.afloat
    }

    /// Sets the drag of the water and the gravity on the limb.
    pub fn set_water_drag(&mut self, drag: f32, gravity: f32) {
        self.water_drag = drag;
        self.gravity = gravity;
    }

    /// The water lifts the limb and carries it. Cost: one look-up of the
    /// water in each step until the limb is at rest.
    fn float_in_water(&mut self, dt: f32) {
        let at = self.base().get_global_position();
        let water = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok())
            .and_then(|t| t.bind().water_at_point(at.x, at.y, at.z, 0.2));
        let (Some(w), Some(float)) = (water, self.float) else {
            self.afloat = false;
            return;
        };
        self.afloat = w.depth > 0.12 && at.y < w.level + 0.1;
        let (gravity, drag) = (self.gravity, self.water_drag);
        let mut body = self.to_gd().upcast::<RigidBody3D>();
        float.push(&mut body, &w, gravity, drag, dt);
    }

    /// Puts a limb that fell through the ground back on it. The terrain
    /// has collision only near the camera, so a limb that still slides
    /// when the bear goes far away falls out of the world. Cost: one or
    /// two floor lookups in each step until the limb is at rest.
    fn catch_under_floor(&mut self) -> bool {
        let at = self.base().get_global_position();
        let floor = {
            let Some(terrain) = self
                .base()
                .get_tree()
                .get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|n| n.try_cast::<BfTerrain>().ok())
            else {
                return false;
            };
            let t = terrain.bind();
            if in_the_air(&t, at) {
                return false;
            }
            t.floor_at(at.x, at.y, at.z) - t.floor_slack_at(at.x, at.y, at.z)
        };
        if !fell_through(at.y, floor) {
            return false;
        }
        let up = Vector3::new(at.x, floor + CAUGHT_ABOVE_M, at.z);
        self.base_mut().set_global_position(up);
        self.base_mut().set_linear_velocity(Vector3::ZERO);
        self.base_mut().set_angular_velocity(Vector3::ZERO);
        true
    }
}

/// How a loose part of the bear floats: its two ends, half its thickness, and
/// how deep it lies in the water. The water lifts each end, so a long limb
/// comes to lie flat.
#[derive(Clone, Copy, Debug)]
pub struct FloatShape {
    ends: [Vector3; 2],
    half_m: f32,
    /// The part of the volume that is under water at rest.
    float_part: f32,
}

/// The water turns a loose part slower by this much, in 1/s.
const WATER_TURN_DRAG: f32 = 4.0;

impl FloatShape {
    pub fn new(id: PartId, def: &BodyDef) -> FloatShape {
        let (ends, half_m) = match def.collider {
            Collider::Capsule { a, b, radius } => ([a, b], radius),
            Collider::Sphere { centre, radius } => ([centre, centre], radius),
        };
        FloatShape {
            ends: ends.map(|p| Vector3::new(p.x, p.y, p.z)),
            half_m,
            // The head floats high, so the face comes out of the water.
            float_part: match id {
                PartId::Head => 0.6,
                PartId::Body => 0.75,
                _ => 0.8,
            },
        }
    }

    /// Gives the lift and the drag of the water to a body for one step.
    pub fn push(&self, node: &mut Gd<RigidBody3D>, w: &WaterAt, gravity: f32, drag: f32, dt: f32) {
        let at = node.get_global_transform();
        let v = node.get_linear_velocity();
        let mut wet = false;
        for end in self.ends {
            let offset = at.basis * end;
            let push = part_push(
                &PartWater {
                    y: at.origin.y + offset.y,
                    half_m: self.half_m,
                    velocity: [v.x, v.y, v.z],
                    level: w.level,
                    density: w.density,
                    viscosity: w.viscosity,
                    flow: w.flow,
                },
                gravity,
                self.float_part,
                drag,
                dt,
            );
            if push != [0.0; 3] {
                wet = true;
                let force = Vector3::new(push[0], push[1], push[2]) * node.get_mass() * 0.5;
                node.apply_force_ex(force).position(offset).done();
            }
        }
        if !wet {
            return;
        }
        let spin = node.get_angular_velocity();
        node.set_angular_velocity(spin * (-WATER_TURN_DRAG * dt).exp());
    }
}

/// The look of a part: its mesh, its material, and the turn and scale
/// of the mesh relative to its body.
pub struct PartLook {
    pub mesh: Gd<Mesh>,
    pub material: Gd<Material>,
    pub local: Transform3D,
}

/// Makes the collision shape of a body.
pub fn collision_shape(collider: &Collider) -> Gd<CollisionShape3D> {
    let mut node = CollisionShape3D::new_alloc();
    let v = |p: glam::Vec3| Vector3::new(p.x, p.y, p.z);
    match *collider {
        Collider::Capsule { a, b, radius } => {
            let mut capsule = CapsuleShape3D::new_gd();
            capsule.set_radius(radius);
            capsule.set_height(a.distance(b) + 2.0 * radius);
            node.set_shape(&capsule.upcast::<Shape3D>());
            // A capsule is along its Y axis.
            let dir = (b - a).normalize_or(glam::Vec3::Y);
            let turn = glam::Quat::from_rotation_arc(glam::Vec3::Y, dir);
            let basis = Basis::from_quaternion(Quaternion::new(turn.x, turn.y, turn.z, turn.w));
            node.set_transform(Transform3D::new(basis, v((a + b) * 0.5)));
        }
        Collider::Sphere { centre, radius } => {
            let mut sphere = SphereShape3D::new_gd();
            sphere.set_radius(radius);
            node.set_shape(&sphere.upcast::<Shape3D>());
            node.set_position(v(centre));
        }
    }
    node
}

/// Gives a rigid body the settings of a part of the bear: the mass,
/// the layers, the material and continuous collision detection (the
/// parts are small and fast).
pub fn setup_body(body: &mut Gd<RigidBody3D>, def: &BodyDef, gravity_scale: f32) {
    body.set_mass(def.mass);
    body.set_gravity_scale(gravity_scale);
    body.set_collision_layer(BEAR_PARTS_LAYER);
    body.set_collision_mask(WORLD_LAYER);
    body.set_use_continuous_collision_detection(true);
    body.set_linear_damp(0.1);
    body.set_angular_damp(1.0);
    let mut material = PhysicsMaterial::new_gd();
    // Plush: much friction and almost no bounce.
    material.set_friction(0.9);
    material.set_bounce(0.05);
    body.set_physics_material_override(&material);
    body.add_child(&collision_shape(&def.collider));
}

/// Adds the meshes of a part to a body.
pub fn add_looks(body: &mut Gd<RigidBody3D>, looks: &[PartLook]) {
    for look in looks {
        let mut mesh = MeshInstance3D::new_alloc();
        mesh.set_mesh(&look.mesh);
        mesh.set_material_override(&look.material);
        mesh.set_transform(look.local);
        body.add_child(&mesh);
    }
}

/// What a new lost limb needs.
pub struct LostLimbSpec {
    pub limb: usize,
    pub id: PartId,
    pub def: BodyDef,
    pub looks: Vec<PartLook>,
    /// The place and turn of the body (no scale).
    pub transform: Transform3D,
    pub linear: Vector3,
    pub angular: Vector3,
    pub gravity_scale: f32,
}

/// The most that `lift_out_of_floor` lifts a limb, in metres: the height
/// of the bear. A larger number is no limb in the ground: the point is in
/// the rock beside a cave, where the "floor" is the ground far above.
const MAX_LIFT_M: f32 = 0.4;
/// A limb this far under the floor fell through it, in metres. A limb that
/// slides can be 0.04 m under the bilinear floor.
const FELL_THROUGH_M: f32 = 0.25;
/// A caught limb lies this far above the floor, in metres: about the
/// radius of an arm.
const CAUGHT_ABOVE_M: f32 = 0.03;
/// The gap between a lifted limb and the floor, in metres.
const LIFT_GAP_M: f32 = 0.01;

/// Tells if a limb at the height `y` fell through a floor. A floor far
/// above is the ground over a cave (see `MAX_LIFT_M`), or the limb fell
/// for so long that nobody can tell where it was: it stays.
fn fell_through(y: f32, floor: f32) -> bool {
    floor.is_finite() && (FELL_THROUGH_M..3.0).contains(&(floor - y))
}

/// How far a body must go up so that its shape is above the floor, in
/// metres. `floor` gives the height of the floor under a point.
///
/// The animation can push an arm or a leg into the ground (a bear that
/// drags itself up a slope). The ground is a thin surface for Jolt, so a
/// limb that comes off with its middle below it falls out of the world,
/// and the bear can never sew it on again.
pub fn lift_out_of_floor(
    collider: &Collider,
    at: &Transform3D,
    floor: impl Fn(Vector3) -> Option<f32>,
) -> f32 {
    let (ends, radius) = match *collider {
        Collider::Capsule { a, b, radius } => ([a, b], radius),
        Collider::Sphere { centre, radius } => ([centre, centre], radius),
    };
    ends.iter()
        .filter_map(|p| {
            let p = *at * Vector3::new(p.x, p.y, p.z);
            let need = floor(p)? + radius + LIFT_GAP_M - p.y;
            (need > 0.0 && need <= MAX_LIFT_M).then_some(need)
        })
        .fold(0.0, f32::max)
}

/// Makes a lost limb in `parent` (the world). The limb ignores the bear
/// `owner`. If there are more than `max_count` lost limbs, the oldest go.
pub fn spawn(
    parent: &mut Gd<Node>,
    owner: &Gd<godot::classes::PhysicsBody3D>,
    spec: LostLimbSpec,
    max_count: usize,
) -> Gd<BfLostLimb> {
    let tree = parent.get_tree();
    let old = tree.get_nodes_in_group(LOST_LIMB_GROUP);
    let extra = (old.len() + 1).saturating_sub(max_count.max(1));
    for mut node in old.iter_shared().take(extra) {
        node.queue_free();
    }

    let mut limb = BfLostLimb::new_alloc();
    limb.bind_mut().limb = spec.limb;
    limb.bind_mut().float = Some(FloatShape::new(spec.id, &spec.def));
    limb.set_name(&format!("Lost{}", spec.id.name()));
    {
        let mut body = limb.clone().upcast::<RigidBody3D>();
        setup_body(&mut body, &spec.def, spec.gravity_scale);
        // A stuffed limb does not roll far.
        body.set_angular_damp(LOST_ANGULAR_DAMP);
        body.set_linear_damp(LOST_LINEAR_DAMP);
        add_looks(&mut body, &spec.looks);
        body.add_collision_exception_with(owner);
    }
    limb.add_to_group(LOST_LIMB_GROUP);
    parent.add_child(&limb);
    limb.set_global_transform(spec.transform);
    limb.set_linear_velocity(spec.linear);
    limb.set_angular_velocity(spec.angular);
    limb
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn arm() -> Collider {
        Collider::Capsule {
            a: Vec3::ZERO,
            b: Vec3::new(0.1, 0.0, 0.0),
            radius: 0.03,
        }
    }

    fn at(y: f32) -> Transform3D {
        Transform3D::new(Basis::IDENTITY, Vector3::new(5.0, y, 0.0))
    }

    #[test]
    fn a_limb_in_the_ground_goes_up_until_it_is_free() {
        // A slope that goes up to +x: the outer end of the arm is deeper.
        let slope = |p: Vector3| Some(10.0 + (p.x - 5.0) * 0.5);
        let lift = lift_out_of_floor(&arm(), &at(10.0), slope);
        assert!((lift - (0.05 + 0.03 + LIFT_GAP_M)).abs() < 1e-5, "{lift}");
        assert_eq!(
            lift_out_of_floor(&arm(), &at(10.0 + lift + 1e-4), slope),
            0.0
        );
    }

    #[test]
    fn only_a_limb_a_little_under_the_floor_fell_through() {
        assert!(fell_through(9.6, 10.0));
        assert!(!fell_through(9.95, 10.0), "a limb that slides");
        assert!(!fell_through(10.5, 10.0), "a limb in the air");
        assert!(!fell_through(10.0, 60.0), "the ground over a cave");
        assert!(!fell_through(10.0, f32::NEG_INFINITY), "no floor");
    }

    #[test]
    fn a_limb_above_the_ground_or_beside_a_cave_stays() {
        assert_eq!(lift_out_of_floor(&arm(), &at(10.2), |_| Some(10.0)), 0.0);
        // In the rock beside a cave, the floor is the ground 50 m above.
        assert_eq!(lift_out_of_floor(&arm(), &at(10.0), |_| Some(60.0)), 0.0);
        assert_eq!(lift_out_of_floor(&arm(), &at(10.0), |_| None), 0.0);
    }
}

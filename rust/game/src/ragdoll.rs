//! The ragdoll of a tumbling bear (R11): one Jolt rigid body for the
//! body, the head and each limb (6 bodies), with joints between them.
//! The ears stay on the head. The rules are in `tumble.rs`.
//!
//! `BfBear` makes the ragdoll when a tumble starts and removes it when
//! the bear gets up. While it exists, the visible bear is hidden and
//! the ragdoll shows the same meshes.

use crate::anim::LIMBS;
use crate::bear_shape::PartId;
use crate::lost_limb::{add_looks, setup_body, FloatShape, PartLook, WORLD_LAYER};
use crate::terrain::WaterAt;
use crate::tumble::{joint_limits, BodyDef, Collider};
use godot::classes::cone_twist_joint_3d::Param;
use godot::classes::{
    ConeTwistJoint3D, Joint3D, MeshInstance3D, Node3D, PhysicsBody3D, PhysicsRayQueryParameters3D,
    PinJoint3D, RigidBody3D,
};
use godot::prelude::*;

/// One part for a new ragdoll.
pub struct RagdollPart {
    pub id: PartId,
    pub def: BodyDef,
    /// The place and the turn of the part in the world. It can have a
    /// scale; the body gets none, and the mesh keeps it.
    pub global: Transform3D,
    /// The meshes of the part, relative to the transform of the part.
    pub looks: Vec<PartLook>,
    /// How loose the seam is (0 to 1). For the body, 0.
    pub looseness: f32,
    /// A limb that dangles on a thread: its socket on the body, in the
    /// world. The joint is a free pin there.
    pub dangling_socket: Option<Vector3>,
}

/// A bear that comes off a wall flat stays flat for this time, in seconds.
const FLAT_S: f32 = 0.16;
/// Then it pops back into its shape: how fast that ends, and how often it
/// wobbles in a second.
const POP_S: f32 = 0.11;
const POP_HZ: f32 = 4.2;

/// How much of the shape at the hit still shows after `t` seconds: 1 at
/// first, and below 0 for a moment (too round) on the way to 0.
fn pop(t: f32) -> f32 {
    let t = (t - FLAT_S).max(0.0);
    if t > 7.0 * POP_S {
        return 0.0;
    }
    (-t / POP_S).exp() * (std::f32::consts::TAU * POP_HZ * t).cos()
}

/// The middle of the bear over its feet, in metres.
const MIDDLE_M: f32 = 0.20;
/// A new ragdoll moves out of the rock at most this far, in metres.
const OUT_M: f32 = 0.4;

/// How far a ball with its middle at `c` is in the rock behind a surface
/// through `p` with the normal `n`.
fn depth_in_rock(c: Vector3, radius: f32, p: Vector3, n: Vector3) -> f32 {
    (p - c).dot(n) + radius
}

/// The way out of the rock for the parts of a new ragdoll. A bear that is
/// flat on a wall has the middle of its body in the rock. The ground has
/// one side only, so a body that starts behind it falls through the hill.
fn way_out(owner: &Gd<PhysicsBody3D>, parts: &[RagdollPart]) -> Vector3 {
    let Some(mut space) = owner
        .get_world_3d()
        .and_then(|w| w.get_direct_space_state())
    else {
        return Vector3::ZERO;
    };
    let from = owner.get_global_position() + Vector3::new(0.0, MIDDLE_M, 0.0);
    let mut query = PhysicsRayQueryParameters3D::new_gd();
    query.set_collision_mask(WORLD_LAYER);
    query.set_hit_back_faces(false);
    query.set_from(from);
    let mut balls: Vec<(Vector3, f32)> = Vec::new();
    for part in parts {
        let mut ball = |c: glam::Vec3, r: f32| {
            balls.push((part.global * Vector3::new(c.x, c.y, c.z), r));
        };
        match part.def.collider {
            Collider::Capsule { a, b, radius } => {
                ball(a, radius);
                ball(b, radius);
            }
            Collider::Sphere { centre, radius } => ball(centre, radius),
        }
    }
    let mut out = Vector3::ZERO;
    // In a corner, one wall comes after the other.
    for _ in 0..4 {
        let mut worst = (0.005, Vector3::ZERO);
        for &(c, r) in &balls {
            let c = c + out;
            let way = (c - from).try_normalized().unwrap_or(Vector3::DOWN);
            query.set_to(c + way * r);
            let hit = space.intersect_ray(&query);
            let (Some(p), Some(n)) = (hit.get("position"), hit.get("normal")) else {
                continue;
            };
            let (p, n) = (p.to::<Vector3>(), n.to::<Vector3>());
            let deep = depth_in_rock(c, r, p, n);
            if deep > worst.0 {
                worst = (deep, n * deep);
            }
        }
        if worst.1 == Vector3::ZERO || (out + worst.1).length() > OUT_M {
            break;
        }
        out += worst.1;
    }
    out
}

/// A mesh with a scale, and its place with no scale.
struct Shape {
    mesh: Gd<MeshInstance3D>,
    scale: Basis,
    local: Transform3D,
}

struct Body {
    id: PartId,
    node: Gd<RigidBody3D>,
    joint: Option<Gd<Joint3D>>,
    last_velocity: Vector3,
    float: FloatShape,
    /// The meshes that come back to their shape.
    shapes: Vec<Shape>,
}

/// The bodies and the joints of a tumble.
pub struct Ragdoll {
    root: Gd<Node3D>,
    bodies: Vec<Body>,
    /// The time since the start, in seconds.
    age: f32,
}

/// Gives an orthonormal basis with its X axis along `dir`.
fn basis_along_x(dir: Vector3) -> Basis {
    let x = dir.try_normalized().unwrap_or(Vector3::RIGHT);
    let helper = if x.y.abs() > 0.9 {
        Vector3::FORWARD
    } else {
        Vector3::UP
    };
    let z = x.cross(helper).normalized();
    let y = z.cross(x);
    Basis::from_cols(x, y, z)
}

impl Ragdoll {
    /// Makes the ragdoll as a child of `owner` (the bear). Each body
    /// gets `velocity` and turns at `spin` around the body.
    pub fn build(
        owner: &mut Gd<PhysicsBody3D>,
        mut parts: Vec<RagdollPart>,
        velocity: Vector3,
        spin: Vector3,
        gravity_scale: f32,
    ) -> Ragdoll {
        let out = way_out(owner, &parts);
        for part in &mut parts {
            part.global.origin += out;
            if let Some(socket) = &mut part.dangling_socket {
                *socket += out;
            }
        }
        // The root does not move with the bear.
        let mut root = Node3D::new_alloc();
        root.set_name("Ragdoll");
        root.set_as_top_level(true);
        owner.add_child(&root);
        root.set_global_transform(Transform3D::IDENTITY);

        let centre = parts
            .iter()
            .find(|p| p.id == PartId::Body)
            .map_or(Vector3::ZERO, |p| p.global.origin);
        let mut bodies = Vec::new();
        for part in &parts {
            let mut node = RigidBody3D::new_alloc();
            node.set_name(part.id.name());
            setup_body(&mut node, &part.def, gravity_scale);
            // The mesh keeps the scale of the part; the body has none.
            let basis = part.global.basis.orthonormalized();
            let scale = basis.inverse() * part.global.basis;
            let looks: Vec<PartLook> = part
                .looks
                .iter()
                .map(|l| PartLook {
                    mesh: l.mesh.clone(),
                    material: l.material.clone(),
                    local: Transform3D::new(scale, Vector3::ZERO) * l.local,
                })
                .collect();
            add_looks(&mut node, &looks);
            let shapes = node
                .get_children()
                .iter_shared()
                .filter_map(|c| c.try_cast::<MeshInstance3D>().ok())
                .zip(&part.looks)
                .map(|(mesh, look)| Shape {
                    mesh,
                    scale,
                    local: look.local,
                })
                .collect();
            node.add_collision_exception_with(&*owner);
            root.add_child(&node);
            node.set_global_transform(Transform3D::new(basis, part.global.origin));
            let v = velocity + spin.cross(part.global.origin - centre);
            node.set_linear_velocity(v);
            node.set_angular_velocity(spin);
            bodies.push(Body {
                id: part.id,
                node,
                joint: None,
                last_velocity: v,
                float: FloatShape::new(part.id, &part.def),
                shapes,
            });
        }

        // The joints: each part on the body.
        let mut ragdoll = Ragdoll {
            root,
            bodies,
            age: 0.0,
        };
        for part in &parts {
            if part.id == PartId::Body {
                continue;
            }
            let joint = match part.dangling_socket {
                Some(socket) => {
                    let mut pin = PinJoint3D::new_alloc();
                    ragdoll.root.add_child(&pin);
                    pin.set_global_position(socket);
                    pin.upcast::<Joint3D>()
                }
                None => {
                    let mut cone = ConeTwistJoint3D::new_alloc();
                    ragdoll.root.add_child(&cone);
                    // The twist axis is the X axis of the joint: along
                    // the limb, or up the neck for the head.
                    let rest = match LIMBS.iter().position(|&l| l == part.id) {
                        Some(_) => part.def_tip_dir(),
                        None => Vector3::UP,
                    };
                    let dir = part.global.basis * rest;
                    let basis = basis_along_x(dir);
                    cone.set_global_transform(Transform3D::new(basis, part.global.origin));
                    let (swing, twist) = joint_limits(part.id, part.looseness);
                    cone.set_param(Param::SWING_SPAN, swing);
                    cone.set_param(Param::TWIST_SPAN, twist);
                    cone.upcast::<Joint3D>()
                }
            };
            let mut joint = joint;
            joint.set_name(&format!("Joint{}", part.id.name()));
            // The bodies must be in place before the joint reads them.
            joint.set_node_a(&NodePath::from("../Body"));
            joint.set_node_b(&NodePath::from(format!("../{}", part.id.name()).as_str()));
            if let Some(body) = ragdoll.bodies.iter_mut().find(|b| b.id == part.id) {
                body.joint = Some(joint);
            }
        }
        ragdoll
    }

    fn body(&self, id: PartId) -> Option<&Body> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// The parts as they are drawn now, each with its mesh.
    pub fn seen(&self) -> Vec<(PartId, Gd<MeshInstance3D>)> {
        self.bodies
            .iter()
            .filter_map(|b| b.shapes.first().map(|s| (b.id, s.mesh.clone())))
            .collect()
    }

    /// The body of the bear, if it is there.
    pub fn torso(&self) -> Option<Gd<RigidBody3D>> {
        self.body(PartId::Body).map(|b| b.node.clone())
    }

    /// One physics step. Gives the hits on the limbs: the limb (in the
    /// order of `LIMBS`) and the speed of the hit in m/s. A hit is a
    /// change of velocity that gravity did not make.
    pub fn step(&mut self, dt: f32, gravity: Vector3) -> Vec<(usize, f32)> {
        let mut hits = Vec::new();
        let was = pop(self.age);
        self.age += dt;
        let k = pop(self.age);
        for body in &mut self.bodies {
            if k != was {
                for shape in &mut body.shapes {
                    let part =
                        |i: usize| Vector3::from_array(std::array::from_fn(|j| f32::from(i == j)));
                    let mix = |i: usize, to: Vector3| part(i) + (to - part(i)) * k;
                    let scale = Basis::from_cols(
                        mix(0, shape.scale.col_a()),
                        mix(1, shape.scale.col_b()),
                        mix(2, shape.scale.col_c()),
                    );
                    shape
                        .mesh
                        .set_transform(Transform3D::new(scale, Vector3::ZERO) * shape.local);
                }
            }
            let v = body.node.get_linear_velocity();
            let change = v - body.last_velocity - gravity * dt;
            body.last_velocity = v;
            if let Some(limb) = LIMBS.iter().position(|&l| l == body.id) {
                hits.push((limb, change.length()));
            }
        }
        hits
    }

    /// Adds a velocity to all bodies (an obstacle hits the bear).
    pub fn push(&mut self, velocity: Vector3) {
        for body in &mut self.bodies {
            let v = body.node.get_linear_velocity() + velocity;
            body.node.set_linear_velocity(v);
            body.last_velocity = v;
        }
    }

    /// The wind carries the body: a force toward the wind speed.
    pub fn wind(&mut self, wind: Vector3, drag: f32) {
        if wind.length_squared() < 1e-6 {
            return;
        }
        for body in &mut self.bodies {
            let v = body.node.get_linear_velocity();
            let mass = body.node.get_mass();
            body.node.apply_central_force((wind - v) * drag * mass);
        }
    }

    /// The water lifts and slows each part that is in it (S-170).
    pub fn water(&mut self, w: &WaterAt, gravity: f32, drag: f32, dt: f32) {
        for body in &mut self.bodies {
            body.float.push(&mut body.node, w, gravity, drag, dt);
        }
    }

    /// Makes the joint of a limb looser (0 to 1).
    pub fn loosen(&mut self, limb: usize, looseness: f32) {
        let Some(&id) = LIMBS.get(limb) else {
            return;
        };
        let Some(body) = self.bodies.iter_mut().find(|b| b.id == id) else {
            return;
        };
        if let Some(Ok(mut cone)) = body.joint.clone().map(|j| j.try_cast::<ConeTwistJoint3D>()) {
            let (swing, twist) = joint_limits(id, looseness);
            cone.set_param(Param::SWING_SPAN, swing);
            cone.set_param(Param::TWIST_SPAN, twist);
        }
    }

    /// Takes a limb off the ragdoll. Gives its transform (no scale),
    /// its velocity and its turn rate, for a lost limb.
    pub fn detach(&mut self, limb: usize) -> Option<(Transform3D, Vector3, Vector3)> {
        let id = *LIMBS.get(limb)?;
        let index = self.bodies.iter().position(|b| b.id == id)?;
        let mut body = self.bodies.remove(index);
        if let Some(mut joint) = body.joint.take() {
            joint.queue_free();
        }
        let state = (
            body.node.get_global_transform(),
            body.node.get_linear_velocity(),
            body.node.get_angular_velocity(),
        );
        body.node.queue_free();
        Some(state)
    }

    /// The transform of each part's mesh in the world (with its scale),
    /// for the move back to the animation.
    pub fn transforms(&self) -> Vec<(PartId, Transform3D)> {
        self.bodies
            .iter()
            .filter_map(|b| {
                // The first mesh is the part; the ears of the head come after.
                let mesh = b
                    .node
                    .get_children()
                    .iter_shared()
                    .find_map(|c| c.try_cast::<MeshInstance3D>().ok())?;
                Some((b.id, mesh.get_global_transform()))
            })
            .collect()
    }

    /// The place of the joint of a limb in the world.
    pub fn limb_position(&self, limb: usize) -> Option<Vector3> {
        let id = *LIMBS.get(limb)?;
        self.body(id).map(|b| b.node.get_global_position())
    }

    /// Sets how much of the parts shows (0 to 1), as `BfBearModel::set_shown`.
    pub fn set_shown(&self, shown: f32) {
        for body in &self.bodies {
            for child in body.node.get_children().iter_shared() {
                if let Ok(mut mesh) = child.try_cast::<MeshInstance3D>() {
                    mesh.set_instance_shader_parameter("shown", &shown.to_variant());
                }
            }
        }
    }

    /// Removes the ragdoll.
    pub fn free(mut self) {
        self.root.queue_free();
    }
}

impl RagdollPart {
    /// The direction from the joint to the tip of a limb, in the space
    /// of the part.
    fn def_tip_dir(&self) -> Vector3 {
        let dir = match self.def.collider {
            Collider::Capsule { a, b, .. } => (b - a).normalize_or(glam::Vec3::NEG_Y),
            Collider::Sphere { centre, .. } => centre.normalize_or(glam::Vec3::NEG_Y),
        };
        Vector3::new(dir.x, dir.y, dir.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_behind_a_wall_knows_how_deep_it_is() {
        let wall = (Vector3::ZERO, Vector3::RIGHT);
        let deep = |x: f32| depth_in_rock(Vector3::new(x, 0.3, 0.2), 0.05, wall.0, wall.1);
        assert!((deep(-0.1) - 0.15).abs() < 1e-5);
        assert!((deep(0.02) - 0.03).abs() < 1e-5);
        assert!(deep(0.06) < 0.0);
    }

    #[test]
    fn a_flat_bear_stays_flat_for_a_moment_and_pops_back() {
        assert_eq!(pop(0.0), 1.0);
        assert_eq!(pop(FLAT_S), 1.0);
        let least = (0..60).map(|i| pop(i as f32 / 60.0)).fold(1.0, f32::min);
        assert!((-0.5..-0.1).contains(&least), "{least}");
        assert_eq!(pop(1.0), 0.0);
    }
}

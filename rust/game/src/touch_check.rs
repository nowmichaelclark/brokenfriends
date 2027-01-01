//! The touch check (Mikey, 2027-01-01: "do a pass checking collision of various
//! things like the bear, it's limbs, the rope itself"). It runs beside any other
//! test or play, and measures in each physics step:
//!
//! - **Parts:** how deep each drawn part of the bear (or of its ragdoll) is in the
//!   rock. It looks from the middle of the bear to points of the mesh. A rock
//!   between the two is in front of the point, and the point is behind its
//!   surface.
//! - **The rope:** how deep the drawn rope is under the drawn ground or in a body,
//!   and if it goes through the head or the body of the bear.
//!
//! `--bf-touch=FILE` switches it on and names the table that it writes:
//! one line for each time that something is too deep (what, the state of the bear,
//! when, how long, how deep, where). `tools/touch-table.py` adds them up.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::bear_shape::PartId;
use crate::lost_limb::BEAR_PARTS_LAYER;
use crate::rope_look::{BfRope, ROPE_GROUP};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::mesh::ArrayType;
use godot::classes::{
    INode, MeshInstance3D, Node, Os, PhysicsPointQueryParameters3D, PhysicsRayQueryParameters3D,
};
use godot::prelude::*;
use std::collections::HashMap;
use std::io::Write as _;

/// A part that is less deep than this only touches, in metres.
const TOUCHES_M: f32 = 0.02;
/// The rope is so near to the middle of the head or the body: it goes through it.
const THROUGH_M: f32 = 0.055;
/// The ends of the rope: the spike is in the rock, and the paws hold the rope.
const ENDS_M: f32 = 0.3;

/// One time that something was too deep.
struct Deep {
    state: String,
    case: String,
    start: f64,
    steps: u32,
    gone: u32,
    most: f32,
    at: Vector3,
}

#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfTouchCheck {
    file: Option<std::fs::File>,
    /// Points on the mesh of each part, in its own space.
    points: HashMap<PartId, Vec<Vector3>>,
    deep: HashMap<&'static str, Deep>,
    time: f64,
    /// The middle of the head, in the last frame.
    head: Option<Vector3>,
    /// What the last part is in.
    on: String,
    steps: u64,
    base: Base<Node>,
}

#[godot_api]
impl INode for BfTouchCheck {
    fn ready(&mut self) {
        let path = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .find_map(|a| {
                a.to_string()
                    .strip_prefix("--bf-touch=")
                    .map(str::to_string)
            });
        let file = path.and_then(|p| std::fs::File::create(p).ok());
        self.base_mut().set_physics_process(file.is_some());
        self.base_mut().set_physics_process_priority(500);
        self.base_mut().set_process(file.is_some());
        self.base_mut().set_process_priority(500);
        self.file = file;
    }

    /// The rope is drawn in the frame, so the head of the same frame counts.
    fn process(&mut self, _delta: f64) {
        self.head = self
            .base()
            .get_tree()
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|n| n.try_cast::<BfBear>().ok())
            .and_then(|b| {
                let parts = b.bind().seen_parts();
                parts.into_iter().find(|(id, _)| *id == PartId::Head)
            })
            .map(|(_, mut m)| m.get_global_transform_interpolated() * m.get_aabb().center());
    }

    fn physics_process(&mut self, delta: f64) {
        self.time += delta;
        self.steps += 1;
        let tree = self.base().get_tree();
        let Some(bear) = tree
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|n| n.try_cast::<BfBear>().ok())
        else {
            return;
        };
        let state = bear.bind().tape_state();
        // The course writes the name of its case there.
        let case = if bear.has_meta("case") {
            bear.get_meta("case").to_string()
        } else {
            String::new()
        };
        let mut found: HashMap<&'static str, (f32, Vector3)> = HashMap::new();
        self.look_at_parts(&bear, &mut found);
        self.look_at_rope(&bear, &mut found);
        self.keep(state, &case, found);
        // The last number is the length of the check.
        if self.steps.is_multiple_of(600) {
            self.write(&format!("steps\t{}", self.steps));
        }
    }

    fn exit_tree(&mut self) {
        let all: Vec<_> = self.deep.drain().collect();
        for (what, d) in all {
            self.end(what, &d);
        }
        self.write(&format!("steps\t{}", self.steps));
    }
}

/// The points of a mesh that are farthest out, in directions all around.
fn far_points(mesh: &Gd<MeshInstance3D>) -> Vec<Vector3> {
    let Some(mesh) = mesh.get_mesh() else {
        return Vec::new();
    };
    let mut all: Vec<Vector3> = Vec::new();
    for i in 0..mesh.get_surface_count() {
        let arrays = mesh.surface_get_arrays(i);
        if let Some(points) = arrays
            .get(ArrayType::VERTEX.ord() as usize)
            .and_then(|a| a.try_to::<PackedVector3Array>().ok())
        {
            all.extend(points.as_slice());
        }
    }
    let mut out: Vec<Vector3> = Vec::new();
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let dir = Vector3::new(x as f32, y as f32, z as f32);
                let far = all
                    .iter()
                    .max_by(|a, b| a.dot(dir).total_cmp(&b.dot(dir)))
                    .copied();
                if let Some(p) = far.filter(|p| dir != Vector3::ZERO && !out.contains(p)) {
                    out.push(p);
                }
            }
        }
    }
    out
}

impl BfTouchCheck {
    fn look_at_parts(
        &mut self,
        bear: &Gd<BfBear>,
        found: &mut HashMap<&'static str, (f32, Vector3)>,
    ) {
        let (middle, parts, sink) = {
            let b = bear.bind();
            (b.middle_now(), b.seen_parts(), b.sinks_by())
        };
        let Some(mut space) = bear.get_world_3d().and_then(|w| w.get_direct_space_state()) else {
            return;
        };
        let mut leave = Array::<Rid>::new();
        leave.push(bear.get_rid());
        for (id, mesh) in parts {
            let points = self
                .points
                .entry(id)
                .or_insert_with(|| far_points(&mesh))
                .clone();
            let place = mesh.get_global_transform();
            for p in points {
                // The drawn ground has cups that the collision does not have, and
                // the drawn bear goes down into them (`BfBear::sinks_by`).
                let p = place * p - sink;
                let Some(mut q) = PhysicsRayQueryParameters3D::create(middle, p) else {
                    continue;
                };
                q.set_collision_mask(!BEAR_PARTS_LAYER);
                q.set_exclude(&leave);
                q.set_hit_back_faces(false);
                q.set_hit_from_inside(false);
                let hit = space.intersect_ray(&q);
                let (Some(at), Some(n)) = (
                    hit.get("position").and_then(|v| v.try_to::<Vector3>().ok()),
                    hit.get("normal").and_then(|v| v.try_to::<Vector3>().ok()),
                ) else {
                    continue;
                };
                let depth = (at - p).dot(n);
                if depth > TOUCHES_M && found.get(id.name()).is_none_or(|(d, _)| depth > *d) {
                    found.insert(id.name(), (depth, at));
                    self.on = hit
                        .get("collider")
                        .and_then(|c| c.try_to::<Gd<Node>>().ok())
                        .map(|n| format!("{}/{}", n.get_name(), n.get_class()))
                        .unwrap_or_default();
                }
            }
        }
    }

    fn look_at_rope(
        &mut self,
        bear: &Gd<BfBear>,
        found: &mut HashMap<&'static str, (f32, Vector3)>,
    ) {
        let tree = self.base().get_tree();
        let Some(mut rope) = tree
            .get_first_node_in_group(ROPE_GROUP)
            .and_then(|n| n.try_cast::<BfRope>().ok())
        else {
            return;
        };
        rope.bind_mut().keep_line();
        let line = rope.bind().line();
        let (Some(first), Some(last)) = (line.first().copied(), line.last().copied()) else {
            return;
        };
        let terrain = tree
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok());
        let Some(mut space) = bear.get_world_3d().and_then(|w| w.get_direct_space_state()) else {
            return;
        };
        let head = self.head;
        let body = bear.bind().middle_now();
        let mut note = |what: &'static str, depth: f32, at: Vector3| {
            if found.get(what).is_none_or(|(d, _)| depth > *d) {
                found.insert(what, (depth, at));
            }
        };
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            // Through the head: the line, not only its points.
            if let Some(head) = head {
                let way = b - a;
                let t = ((head - a).dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0);
                let near = (a + way * t).distance_to(head);
                if near < THROUGH_M {
                    note("rope in head", THROUGH_M - near, head);
                }
            }
            if a.distance_to(first) < ENDS_M || a.distance_to(last) < ENDS_M {
                continue;
            }
            if a.distance_to(body) < ENDS_M {
                continue;
            }
            if let Some(t) = &terrain {
                let t = t.bind();
                if !t.near_cave(a.x, a.y, a.z) {
                    let under = t.height_at(a.x, a.z) - a.y;
                    if under > TOUCHES_M {
                        note("rope in ground", under, a);
                    }
                }
            }
            let mut q = PhysicsPointQueryParameters3D::new_gd();
            q.set_position(a);
            q.set_collision_mask(!BEAR_PARTS_LAYER);
            let mut leave = Array::<Rid>::new();
            leave.push(bear.get_rid());
            q.set_exclude(&leave);
            if !space
                .intersect_point_ex(&q)
                .max_results(1)
                .done()
                .is_empty()
            {
                note("rope in body", TOUCHES_M, a);
            }
        }
    }

    /// Joins the steps of one fault.
    fn keep(&mut self, state: &str, case: &str, found: HashMap<&'static str, (f32, Vector3)>) {
        for (what, (depth, at)) in &found {
            let time = self.time;
            let d = self.deep.entry(what).or_insert_with(|| Deep {
                state: state.to_string(),
                case: format!("{case} {}", self.on),
                start: time,
                steps: 0,
                gone: 0,
                most: 0.0,
                at: *at,
            });
            d.steps += 1;
            d.gone = 0;
            if *depth > d.most {
                d.most = *depth;
                d.at = *at;
                d.state = state.to_string();
            }
        }
        let mut over = Vec::new();
        for (what, d) in &mut self.deep {
            if !found.contains_key(what) {
                d.gone += 1;
                if d.gone > 6 {
                    over.push(*what);
                }
            }
        }
        for what in over {
            if let Some(d) = self.deep.remove(what) {
                self.end(what, &d);
            }
        }
    }

    fn end(&mut self, what: &str, d: &Deep) {
        self.write(&format!(
            "{what}\t{}\t{:.2}\t{:.2}\t{:.3}\t{:.2},{:.2},{:.2} {}",
            d.state,
            d.start,
            f64::from(d.steps) / 60.0,
            d.most,
            d.at.x,
            d.at.y,
            d.at.z,
            d.case
        ));
    }

    fn write(&mut self, line: &str) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "{line}");
        }
    }
}

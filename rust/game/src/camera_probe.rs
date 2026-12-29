//! The camera probes: the Godot part (S-213).
//!
//! `CameraProbe` reads the follow camera, the terrain and the physics
//! world, and gives the numbers of one frame to the detector in
//! `crate::playtest::camera`. The recorder and the autoplay bot each
//! own one probe.
//!
//! Cost in each call: one `floor_at` (the heightmap, or the cave
//! field), nine more only when the camera is within about 0.1 m of the
//! ground, one ray cast from the bear to the camera, and one box
//! overlap query at the camera. The Speed session can measure it: the
//! recorder shows its own time in `recorder_ms` of each sample, and
//! `camera_probe = false` on the recorder turns it off.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::follow_camera::FOLLOW_CAMERA_GROUP;
use crate::lost_limb::BEAR_PARTS_LAYER;
use crate::playtest::camera::{
    bear_clip, ground_clip, CameraDetector, CameraFound, CameraFrame, CameraParams, CameraView,
    ClipKind, ClipSample,
};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{
    BoxShape3D, Node3D, Object, PhysicsRayQueryParameters3D, PhysicsShapeQueryParameters3D,
    SceneTree,
};
use godot::prelude::*;

/// The line of sight stops this far before the camera, in metres. A
/// camera that touches a wall by its clearance does not count as blocked.
const SIGHT_MARGIN_M: f32 = 0.06;

/// The box of the near plane is this much deeper than the near
/// distance, in metres.
const NEAR_BOX_MARGIN_M: f32 = 0.01;

/// The most results of the shape query.
const MAX_SHAPE_RESULTS: i32 = 4;

/// The probe of one owner.
pub struct CameraProbe {
    pub detector: CameraDetector,
    ray: Gd<PhysicsRayQueryParameters3D>,
    shape: Gd<PhysicsShapeQueryParameters3D>,
    near_box: Gd<BoxShape3D>,
}

impl CameraProbe {
    pub fn new(params: CameraParams) -> Self {
        let mut ray = PhysicsRayQueryParameters3D::new_gd();
        // The rays do not see the parts of the bear. A ray that starts
        // in a shape does not hit it from inside.
        ray.set_collision_mask(!BEAR_PARTS_LAYER);
        ray.set_hit_back_faces(false);
        let near_box = BoxShape3D::new_gd();
        let mut shape = PhysicsShapeQueryParameters3D::new_gd();
        shape.set_shape(&near_box);
        shape.set_collision_mask(!BEAR_PARTS_LAYER);
        shape.set_collide_with_areas(false);
        Self {
            detector: CameraDetector::new(params),
            ray,
            shape,
            near_box,
        }
    }

    /// Looks at the camera now. `t` is a clock in seconds that does not
    /// stop. `skip` is true while the world is not ready (a zone is in
    /// work, or a teleport just happened): the probe then sees no clip.
    /// Gives the starts and the ends of clips.
    pub fn check(
        &mut self,
        tree: &Gd<SceneTree>,
        t: f64,
        skip: bool,
        tolerance_m: f32,
    ) -> Vec<CameraFound> {
        let Some(frame) = (!skip).then(|| self.read(tree, t, tolerance_m)).flatten() else {
            // Nothing to see: the clips that ran are over.
            return self.detector.frame(&CameraFrame {
                t,
                ..Default::default()
            });
        };
        self.detector.frame(&frame)
    }

    fn read(&mut self, tree: &Gd<SceneTree>, t: f64, tolerance_m: f32) -> Option<CameraFrame> {
        let camera = tree.get_root().get_camera_3d()?;
        // The fly camera and the test cameras go through everything.
        if !camera.is_in_group(FOLLOW_CAMERA_GROUP) {
            return None;
        }
        let terrain = tree
            .get_first_node_in_group(TERRAIN_GROUP)?
            .try_cast::<BfTerrain>()
            .ok()?;
        let bear = tree
            .get_first_node_in_group(BEAR_GROUP)?
            .try_cast::<BfBear>()
            .ok()?;
        let mut space = camera.get_world_3d()?.get_direct_space_state()?;

        let transform = camera.get_global_transform();
        let pos = transform.origin;
        let size = camera.get_viewport()?.get_visible_rect().size;
        let view = CameraView {
            pos: [pos.x, pos.y, pos.z],
            forward: v3(-transform.basis.col_c()),
            up: v3(transform.basis.col_b()),
            fov_y_deg: camera.get_fov(),
            aspect: if size.y > 0.0 { size.x / size.y } else { 1.78 },
            near: camera.get_near(),
        };
        let feet = bear.get_global_position();
        let mut frame = CameraFrame {
            t,
            camera: view.pos,
            bear: Some([feet.x, feet.y, feet.z]),
            clips: Vec::new(),
        };

        // 1. The camera or its near plane is below the ground.
        let found = {
            let terrain = terrain.bind();
            ground_clip(&view, tolerance_m, |x, y, z| {
                terrain.drawn_floor_at(x, y, z)
            })
        };
        if let Some(g) = found {
            frame.clips.push(ClipSample {
                kind: g.kind,
                depth: g.depth,
                what: String::new(),
            });
        }

        // 2. The camera is in the bear: the shape test leaves the bear out.
        // A bear that the camera faded hides little (2026-12-23).
        let near = bear_clip(
            view.pos,
            [feet.x, feet.y, feet.z],
            self.detector.params.bear_near_m,
        );
        if let Some(d) = near.filter(|_| bear.bind().shown() > 0.5) {
            frame.clips.push(ClipSample {
                kind: ClipKind::InBear,
                depth: 0.0,
                what: format!("{d:.2} m from the middle of the bear"),
            });
        }

        let exclude = exclude_list(&bear);
        // 3. A shape touches the box from the camera to the near plane.
        let (half_w, half_h) = view.near_half_size();
        let depth = view.near + NEAR_BOX_MARGIN_M;
        self.near_box
            .set_size(Vector3::new(half_w * 2.0, half_h * 2.0, depth));
        let centre = pos + transform.basis.col_c() * (-view.near * 0.5);
        self.shape
            .set_transform(Transform3D::new(transform.basis, centre));
        self.shape.set_exclude(&exclude);
        let hits = space
            .intersect_shape_ex(&self.shape)
            .max_results(MAX_SHAPE_RESULTS)
            .done();
        if let Some(first) = hits.iter_shared().next() {
            // The height above the Rust floor tells if the collision of
            // Terrain3D and the heightmap agree here.
            let above = pos.y - terrain.bind().floor_at(pos.x, pos.y, pos.z);
            frame.clips.push(ClipSample {
                kind: ClipKind::InShape,
                depth: 0.0,
                what: format!(
                    "{} (camera {above:.2} m above the floor)",
                    collider_name(&first)
                ),
            });
        }

        // 4. A shape is between the bear and the camera.
        let look_height = camera.get("look_height").try_to::<f32>().unwrap_or(0.38);
        let target = feet + Vector3::new(0.0, look_height, 0.0);
        let to_camera = pos - target;
        let length = to_camera.length();
        if length > SIGHT_MARGIN_M + 0.05 {
            let end = pos - to_camera / length * SIGHT_MARGIN_M;
            self.ray.set_from(target);
            self.ray.set_to(end);
            self.ray.set_exclude(&exclude);
            let hit = space.intersect_ray(&self.ray);
            if !hit.is_empty() {
                let at = hit
                    .get("position")
                    .and_then(|v| v.try_to::<Vector3>().ok())
                    .map_or(0.0, |p| (p - target).length());
                frame.clips.push(ClipSample {
                    kind: ClipKind::Blocked,
                    depth: 0.0,
                    what: format!("{} at {at:.2} of {length:.2} m", collider_name(&hit)),
                });
            }
        }
        Some(frame)
    }
}

fn v3(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn exclude_list(bear: &Gd<BfBear>) -> Array<Rid> {
    let mut exclude = Array::<Rid>::new();
    exclude.push(bear.get_rid());
    exclude
}

/// A short name of the thing that a query found: its class and name.
fn collider_name(hit: &VarDictionary) -> String {
    let Some(object) = hit
        .get("collider")
        .and_then(|v| v.try_to::<Gd<Object>>().ok())
    else {
        return "a shape with no node".into();
    };
    let class = object.get_class().to_string();
    match object.try_cast::<Node3D>() {
        Ok(node) => format!("{class} {}", node.get_name()),
        Err(_) => class,
    }
}

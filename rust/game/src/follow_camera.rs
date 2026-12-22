//! The third-person camera.

use crate::bear::BEAR_GROUP;
use crate::lost_limb::BEAR_PARTS_LAYER;
use crate::motion::{body_room, clear_distance, follow_lift, out_of_ground, room_pitch, swing_yaw};
use crate::terrain::TERRAIN_GROUP;
use godot::classes::input::MouseMode;
use godot::classes::{
    Camera3D, CollisionObject3D, ICamera3D, Input, InputEvent, InputEventKey,
    InputEventMouseMotion, Object, PhysicsDirectSpaceState3D, PhysicsRayQueryParameters3D,
    PhysicsShapeQueryParameters3D, SphereShape3D,
};
use godot::global::{JoyAxis, Key, MouseButton};
use godot::prelude::*;

/// The group that holds the follow camera. The bear finds it there.
pub const FOLLOW_CAMERA_GROUP: &str = "bf_follow_camera";

/// A camera that turns around the bear. The mouse or the right stick
/// turns it. It does not go into the terrain. Push Esc to release the
/// mouse. Click the window to hold the mouse again.
#[derive(GodotClass)]
#[class(base = Camera3D, init)]
pub struct BfFollowCamera {
    /// The distance from the bear in metres.
    #[export]
    #[init(val = 1.8)]
    distance: f32,

    /// The height of the point that the camera looks at, above the feet
    /// of the bear, in metres.
    #[export]
    #[init(val = 0.38)]
    look_height: f32,

    /// The least height of the camera above the ground in metres.
    #[export]
    #[init(val = 0.15)]
    ground_clearance: f32,

    /// The least distance from the ground to the point that the camera
    /// looks at, in metres. It matters only on a very steep wall.
    #[export]
    #[init(val = 0.1)]
    look_clearance_m: f32,

    /// The least height of the camera above a lake or a pond, in metres.
    #[export]
    #[init(val = 0.2)]
    water_clearance_m: f32,

    /// Near a cave, the camera stays this far from the rock along its
    /// ray, in metres (S-164).
    #[export]
    #[init(val = 0.2)]
    cave_clearance_m: f32,

    /// The turn for each pixel of mouse movement, in degrees.
    #[export]
    #[init(val = 0.12)]
    mouse_sensitivity: f32,

    /// The turn speed with the right stick, in degrees per second.
    #[export]
    #[init(val = 150.0)]
    stick_speed_degrees: f32,

    /// The lowest angle of the camera in degrees (looks up at the bear).
    #[export]
    #[init(val = -35.0)]
    min_pitch_degrees: f32,

    /// The highest angle of the camera in degrees (looks down at the bear).
    #[export]
    #[init(val = 75.0)]
    max_pitch_degrees: f32,

    /// How fast the camera goes back to its full distance, in metres
    /// per second. It comes nearer without delay.
    #[export]
    #[init(val = 4.0)]
    zoom_out_speed: f32,

    /// If the ground leaves less room than this between the camera and
    /// the point that it looks at, the camera goes up over the bear, in
    /// metres (Mikey's mark 5, 2026-11-29: the camera went into the bear).
    #[export]
    #[init(val = 0.7)]
    min_distance_m: f32,

    /// The number of higher pitches that the camera tries when it has no
    /// room.
    #[export]
    #[init(val = 6)]
    lift_steps: u32,

    /// The highest pitch that the camera goes up to when the ground or a
    /// body leaves no room, in degrees. It can be above the highest pitch
    /// of the player: between stepping stones that stand above the bear,
    /// only a view from nearly straight above has room (S-247).
    #[export]
    #[init(val = 85.0)]
    lift_max_degrees: f32,

    /// How fast the camera comes back down to the pitch of the player
    /// after it went up, in degrees per second. It goes up without delay.
    #[export]
    #[init(val = 60.0)]
    lift_return_degrees: f32,

    /// The camera stays this far from a body of the world (a rock, an
    /// ash crust, sinking sand, a stepping stone), in metres, beyond the
    /// corners of its near plane (S-247).
    #[export]
    #[init(val = 0.05)]
    body_clearance_m: f32,

    /// A body of the world never pushes the camera nearer to the look
    /// point than this, in metres (S-247). If no turn and no pitch has
    /// room (the bear in a tight place between stepping stones), the
    /// camera goes into the body and not into the bear.
    #[export]
    #[init(val = 0.5)]
    body_min_distance_m: f32,

    /// How fast the camera turns back behind the player's angle after a
    /// wall turned it away, in degrees per second (S-247). It turns away
    /// without delay.
    #[export]
    #[init(val = 90.0)]
    swing_return_degrees: f32,

    /// The angle around the bear in radians.
    yaw: f32,
    /// The extra turn around the bear that a wall needs now, in radians
    /// (S-247: on a climb, no pitch had room behind the bear).
    swing: f32,
    /// The physics queries of the camera (S-247). Made in `ready`.
    cast: Option<Gd<PhysicsShapeQueryParameters3D>>,
    sphere: Option<Gd<SphereShape3D>>,
    ray: Option<Gd<PhysicsRayQueryParameters3D>>,
    /// The extra pitch that the ground or a body needs now, in radians:
    /// up, or down (S-247).
    lift: f32,
    /// The angle above the bear in radians.
    #[init(val = 0.35)]
    pitch: f32,
    current_distance: f32,
    base: Base<Camera3D>,
}

#[godot_api]
impl ICamera3D for BfFollowCamera {
    fn ready(&mut self) {
        self.base_mut().add_to_group(FOLLOW_CAMERA_GROUP);
        self.base_mut()
            .add_to_group(crate::view_distance::VIEW_CAMERA_GROUP);
        // The camera sets its own position in the world.
        self.base_mut().set_as_top_level(true);
        self.current_distance = self.distance;
        // The camera queries do not see the parts of the bear or areas.
        let sphere = SphereShape3D::new_gd();
        let mut cast = PhysicsShapeQueryParameters3D::new_gd();
        cast.set_shape(&sphere);
        cast.set_collision_mask(!BEAR_PARTS_LAYER);
        cast.set_collide_with_areas(false);
        let mut ray = PhysicsRayQueryParameters3D::new_gd();
        ray.set_collision_mask(!BEAR_PARTS_LAYER);
        ray.set_hit_back_faces(false);
        self.cast = Some(cast);
        self.sphere = Some(sphere);
        self.ray = Some(ray);
        Input::singleton().set_mouse_mode(MouseMode::CAPTURED);
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        if !self.base().is_current() || crate::dev_menu::is_open() {
            return;
        }
        let mut input = Input::singleton();
        if let Ok(key) = event.clone().try_cast::<InputEventKey>() {
            if key.is_pressed() && key.get_keycode() == Key::ESCAPE {
                input.set_mouse_mode(MouseMode::VISIBLE);
            }
            return;
        }
        if input.get_mouse_mode() != MouseMode::CAPTURED {
            if input.is_mouse_button_pressed(MouseButton::LEFT) {
                input.set_mouse_mode(MouseMode::CAPTURED);
            }
            return;
        }
        if let Ok(motion) = event.try_cast::<InputEventMouseMotion>() {
            let relative = motion.get_relative();
            let k = self.mouse_sensitivity.to_radians();
            self.turn(-relative.x * k, relative.y * k);
        }
    }

    fn process(&mut self, delta: f64) {
        let delta = delta as f32;
        let tree = self.base().get_tree();
        let Some(bear) = tree.get_first_node_in_group(BEAR_GROUP) else {
            return;
        };
        let Ok(bear) = bear.try_cast::<Node3D>() else {
            return;
        };

        let input = Input::singleton();
        let stick = Vector2::new(
            input.get_joy_axis(0, JoyAxis::RIGHT_X),
            input.get_joy_axis(0, JoyAxis::RIGHT_Y),
        );
        if stick.length() > 0.2 && self.base().is_current() && !crate::dev_menu::is_open() {
            let k = self.stick_speed_degrees.to_radians() * delta;
            self.turn(-stick.x * k, stick.y * k);
        }

        let target = bear.get_global_position() + Vector3::new(0.0, self.look_height, 0.0);
        // The direction from the target to the camera at a yaw and a pitch.
        let direction = |yaw: f32, pitch: f32| {
            let (sin_yaw, cos_yaw) = yaw.sin_cos();
            let (sin_pitch, cos_pitch) = pitch.sin_cos();
            Vector3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch)
        };

        // Come nearer if the ground is in the way. Near a cave, a ray
        // through the cave field finds the walls and the roof (S-164).
        let mut in_cave = false;
        let terrain_node = tree.get_first_node_in_group(TERRAIN_GROUP);
        let near_cave = terrain_node
            .clone()
            .map(|mut t| {
                let at = [
                    target.x.to_variant(),
                    target.y.to_variant(),
                    target.z.to_variant(),
                ];
                in_cave = t.call("in_cave", &at).booleanize();
                t.call("near_cave", &at).booleanize()
            })
            .unwrap_or(false);
        // On a very steep wall, the look point can be in the ground.
        let mut target = target;
        if let Some(t) = terrain_node.as_ref().filter(|_| !near_cave) {
            let t = std::cell::RefCell::new(t.clone());
            let [x, y, z] = out_of_ground(
                [target.x, target.y, target.z],
                self.look_clearance_m,
                |x, z| {
                    t.borrow_mut()
                        .call("height_at", &[x.to_variant(), z.to_variant()])
                        .to::<f32>()
                },
            );
            target = Vector3::new(x, y, z);
        }
        let bodies = self.body_query(&bear, terrain_node.as_ref());
        let terrain = std::cell::RefCell::new(terrain_node);
        let ground_room = |dir: Vector3| -> f32 {
            let mut terrain = terrain.borrow_mut();
            let Some(terrain) = terrain.as_mut() else {
                return self.distance;
            };
            if near_cave {
                let hit = terrain
                    .call(
                        "cave_ray",
                        &[
                            target.to_variant(),
                            dir.to_variant(),
                            self.distance.to_variant(),
                        ],
                    )
                    .to::<f32>();
                if hit < self.distance {
                    (hit - self.cave_clearance_m).max(0.05)
                } else {
                    self.distance
                }
            } else {
                // `clear_distance` wants `Fn`: keep the node in a cell.
                let terrain = std::cell::RefCell::new(terrain);
                clear_distance(
                    [target.x, target.y, target.z],
                    [dir.x, dir.y, dir.z],
                    self.distance,
                    self.ground_clearance,
                    |x, z| {
                        let h = terrain
                            .borrow_mut()
                            .call("camera_heights_at", &[x.to_variant(), z.to_variant()])
                            .to::<Vector2>();
                        (h.x, h.y)
                    },
                )
            }
        };
        // The ground, and then the bodies of the world on the part of
        // the line that the ground leaves (S-247).
        let room = |yaw: f32, pitch: f32| -> f32 {
            let dir = direction(yaw, pitch);
            let ground = ground_room(dir);
            match &bodies {
                Some(b) if ground > 0.0 => {
                    let floor = self.body_min_distance_m.clamp(0.0, ground);
                    b.room(target, dir, ground).0.max(floor)
                }
                _ => ground,
            }
        };
        // Go up over the bear if the ground leaves no room behind it.
        let hi = self
            .lift_max_degrees
            .max(self.max_pitch_degrees)
            .to_radians()
            .min(1.55);
        let lo = self.min_pitch_degrees.to_radians().min(self.pitch);
        let lifted = |yaw: f32| {
            room_pitch(
                self.pitch,
                hi,
                lo,
                self.lift_steps,
                self.min_distance_m,
                |p| room(yaw, p),
            )
        };
        // If no pitch has room (a wall on a climb), turn around the bear
        // to the open side (S-247). Turn back to the player's angle when
        // there is room on the way back.
        let back = {
            let step = self.swing_return_degrees.to_radians() * delta;
            if self.swing.abs() <= step {
                0.0
            } else {
                self.swing - step * self.swing.signum()
            }
        };
        let mut found = lifted(self.yaw + back);
        if found.1 >= self.min_distance_m {
            self.swing = back;
        } else if back != self.swing && lifted(self.yaw + self.swing).1 >= self.min_distance_m {
            found = lifted(self.yaw + self.swing);
        } else {
            let offsets = SWING_OFFSETS_DEGREES.map(f32::to_radians);
            let base = self.yaw;
            if let Some(o) = swing_yaw(&offsets, self.min_distance_m, |o| lifted(base + o).1) {
                self.swing = o;
                found = lifted(base + o);
            } else {
                self.swing = back;
            }
        }
        let yaw = self.yaw + self.swing;
        let needed = found.0 - self.pitch;
        self.lift = follow_lift(
            self.lift,
            needed,
            self.lift_return_degrees.to_radians() * delta,
        );
        let pitch = (self.pitch + self.lift).clamp(lo, hi.max(self.pitch));
        let dir = direction(yaw, pitch);
        let wanted = room(yaw, pitch);
        self.current_distance = if wanted < self.current_distance {
            wanted
        } else {
            (self.current_distance + self.zoom_out_speed * delta).min(wanted)
        };

        let mut position = target + dir * self.current_distance.max(0.05);
        // Stay above a lake or a pond (S-160): the water has no under side.
        // In a cave, a lake far above is not in the way.
        if let Some(mut terrain) = tree
            .get_first_node_in_group(TERRAIN_GROUP)
            .filter(|_| !in_cave)
        {
            let level = terrain
                .call(
                    "water_level_at",
                    &[position.x.to_variant(), position.z.to_variant()],
                )
                .to::<f32>();
            if level.is_finite() {
                position.y = position.y.max(level + self.water_clearance_m);
            }
        }
        self.base_mut().set_global_position(position);
        self.base_mut().look_at(target);
    }
}

/// The turns around the bear that the camera tries when a wall leaves no
/// room at any pitch, in degrees, small ones first (S-247).
const SWING_OFFSETS_DEGREES: [f32; 9] = [
    45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0, 157.5, -157.5,
];

/// The physics queries of one frame: the bodies of the world, without
/// the bear and without the terrain (the heightmap test covers it).
struct BodyQuery {
    space: Gd<PhysicsDirectSpaceState3D>,
    cast: Gd<PhysicsShapeQueryParameters3D>,
    ray: Gd<PhysicsRayQueryParameters3D>,
    radius: f32,
}

impl BodyQuery {
    /// The room along `dir` from `target`, up to `wanted` metres, and
    /// whether the first body in the way is a cave mesh. Cost: one sphere
    /// cast; one more query to name the body that it hits; one ray only
    /// if the sphere starts in a body.
    ///
    /// The cave meshes count (2026-12-20). Before, they were left out: the
    /// cave ray covers the cave field, and the meshes come from a thread
    /// (S-250). But a mesh is not exactly the field (its voxels, the rock
    /// forms), and on seed 2 the camera went into the cave rock about 60
    /// times in Mikey's play. The autoplay waits for the cave chunks
    /// (`wait_for_world`), so the bot runs stay the same on each computer.
    fn room(&self, target: Vector3, dir: Vector3, wanted: f32) -> (f32, bool) {
        let mut cast = self.cast.clone();
        let mut space = self.space.clone();
        let exclude = cast.get_exclude();
        cast.set_transform(Transform3D::new(Basis::IDENTITY, target));
        cast.set_motion(dir * wanted);
        let result = space.cast_motion(&cast);
        let safe = result.get(0).unwrap_or(1.0);
        let hit_at = result.get(1).unwrap_or(1.0);
        if safe >= 1.0 {
            return (wanted, false);
        }
        // The body at the hit.
        cast.set_transform(Transform3D::new(
            Basis::IDENTITY,
            target + dir * wanted * hit_at,
        ));
        cast.set_motion(Vector3::ZERO);
        let cave = is_cave_body(&space.get_rest_info(&cast));
        if hit_at > 0.0 {
            return (body_room(Some(safe), None, wanted, self.radius), cave);
        }
        let mut ray = self.ray.clone();
        ray.set_from(target);
        ray.set_to(target + dir * wanted);
        ray.set_exclude(&exclude);
        let hit = space.intersect_ray(&ray);
        let ray_hit = hit
            .get("position")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .map(|p| (p - target).length());
        (body_room(None, ray_hit, wanted, self.radius), cave)
    }
}

/// The name of the body in a rest info, for the debug lines.
fn body_name(rest: &VarDictionary) -> String {
    rest.get("collider_id")
        .and_then(|v| v.try_to::<i64>().ok())
        .and_then(|id| Gd::<Node>::try_from_instance_id(InstanceId::from_i64(id)).ok())
        .map_or_else(|| "?".into(), |n| n.get_name().to_string())
}

/// Tells if a rest info names a cave mesh (`CaveBody_...`, `caves.rs`).
fn is_cave_body(rest: &VarDictionary) -> bool {
    body_name(rest).starts_with("CaveBody")
}

impl BfFollowCamera {
    /// Makes the physics queries of this frame, or `None` before `ready`
    /// or outside a world.
    fn body_query(&mut self, bear: &Gd<Node3D>, terrain: Option<&Gd<Node>>) -> Option<BodyQuery> {
        let space = self.base().get_world_3d()?.get_direct_space_state()?;
        // The sphere holds the near plane of the camera.
        let near = self.base().get_near();
        let half_h = near * (self.base().get_fov().to_radians() * 0.5).tan();
        let size = self.base().get_viewport()?.get_visible_rect().size;
        let aspect = if size.y > 0.0 { size.x / size.y } else { 1.78 };
        let radius = (near * near + half_h * half_h * (1.0 + aspect * aspect)).sqrt()
            + self.body_clearance_m;
        let mut sphere = self.sphere.clone()?;
        sphere.set_radius(radius);
        let mut exclude = Array::<Rid>::new();
        if let Ok(body) = bear.clone().try_cast::<CollisionObject3D>() {
            exclude.push(body.get_rid());
        }
        if let Some(rid) = terrain.and_then(terrain_collision_rid) {
            exclude.push(rid);
        }
        let mut cast = self.cast.clone()?;
        cast.set_exclude(&exclude);
        Some(BodyQuery {
            space,
            cast,
            ray: self.ray.clone()?,
            radius,
        })
    }

    fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw += yaw;
        let lo = self.min_pitch_degrees.to_radians();
        let hi = self.max_pitch_degrees.to_radians().max(lo);
        self.pitch = (self.pitch + pitch).clamp(lo, hi.min(1.55));
    }
}

/// The hook of the replay tape (S-124): the tape records the look of the
/// player, and a replay gives it back, so the camera (and what it
/// loads near it) is the same as in the play.
impl BfFollowCamera {
    /// The look of the player: the yaw and the pitch, in radians.
    pub fn look(&self) -> (f32, f32) {
        (self.yaw, self.pitch)
    }

    /// Sets the look of the player (a replay).
    pub fn set_look(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch;
    }
}

/// The physics body of the Terrain3D collision, a child of the terrain
/// node. The camera leaves it out: the heightmap test is made for it.
fn terrain_collision_rid(terrain: &Gd<Node>) -> Option<Rid> {
    let node = terrain.get_node_or_null("Terrain3D")?;
    let mut collision = node.get("collision").try_to::<Gd<Object>>().ok()?;
    let rid = collision.call("get_rid", &[]).try_to::<Rid>().ok()?;
    rid.is_valid().then_some(rid)
}

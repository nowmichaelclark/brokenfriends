//! The third-person camera.

use crate::bear::{in_the_air, BfBear, BEAR_GROUP};
use crate::lost_limb::BEAR_PARTS_LAYER;
use crate::motion::{
    arm_pitch, bear_distance, body_room, clear_distance, fade_at, follow_lift, out_of_ground,
    room_past_a_wall, room_pitch, swing_yaw, Boom,
};
use crate::rope_view::RopeView;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::input::MouseMode;
use godot::classes::{
    Camera3D, CollisionObject3D, ICamera3D, Input, InputEvent, InputEventKey,
    InputEventMouseMotion, Object, PhysicsDirectSpaceState3D, PhysicsRayQueryParameters3D,
    PhysicsShapeQueryParameters3D, SphereShape3D,
};
use godot::global::{JoyAxis, Key, MouseButton};
use godot::prelude::*;
use std::cell::Cell;

/// The group that holds the follow camera. The bear finds it there.
pub const FOLLOW_CAMERA_GROUP: &str = "bf_follow_camera";

/// A camera that turns around the bear. The mouse or the right stick
/// turns it. It does not go into the terrain. Push Esc to release the
/// mouse. Click the window to hold the mouse again.
///
/// **The look belongs to the player** (Mikey, 2026-12-23). If a hill, a
/// wall or a rock leaves no room behind the bear, the camera comes nearer
/// and rises over the head of the bear, and the bear fades. The camera
/// does not turn the look away. Only if there is no free place at all (the
/// bear in a tight place between bodies), it goes up or turns around the
/// bear.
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
    #[init(val = 0.12)]
    water_clearance_m: f32,

    /// The camera goes under water with a bear whose middle is this deep, in
    /// metres. Before that it looks down at the bear through the surface.
    #[export]
    #[init(val = 0.32)]
    under_from_m: f32,

    /// The way of the camera through the surface takes this time, in
    /// seconds. It is short: half in the water, the view shows nothing well.
    #[export]
    #[init(val = 0.35)]
    under_seconds: f32,

    /// Under water, the camera stays this far below the surface, in metres.
    #[export]
    #[init(val = 0.14)]
    under_clearance_m: f32,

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

    /// The lowest angle of the look in degrees (negative looks up).
    #[export]
    #[init(val = -70.0)]
    min_pitch_degrees: f32,

    /// The highest angle of the camera in degrees (looks down at the bear).
    #[export]
    #[init(val = 75.0)]
    max_pitch_degrees: f32,

    /// Down to this angle, the camera goes down as the player looks up, in
    /// degrees. Below it, the camera goes down less and less, and tilts up.
    #[export]
    #[init(val = 10.0)]
    arm_soft_degrees: f32,

    /// The camera never goes lower around the bear than this angle, in
    /// degrees, however far up the player looks.
    #[export]
    #[init(val = 25.0)]
    arm_limit_degrees: f32,

    /// Nearer to the bear than this, the camera rises over its head, in
    /// metres.
    #[export]
    #[init(val = 0.9)]
    close_distance_m: f32,

    /// How far over the look point the camera is when it has no room at
    /// all behind the bear, in metres.
    #[export]
    #[init(val = 0.2)]
    close_rise_m: f32,

    /// The least height of the camera above the ground when it is close to
    /// the bear, in metres. It must hold the near plane.
    #[export]
    #[init(val = 0.08)]
    close_clearance_m: f32,

    /// The bear starts to fade when the camera is this near to it, in
    /// metres from the middle of its head or its body.
    #[export]
    #[init(val = 0.38)]
    fade_start_m: f32,

    /// The bear does not show at all from this distance, in metres.
    #[export]
    #[init(val = 0.2)]
    fade_end_m: f32,

    /// How fast the camera comes nearer when only the open ground is in the
    /// way, in parts of the way per second. It uses the clearance above the
    /// ground for this, and never goes below `close_clearance_m`. For a
    /// body or in a cave, it comes nearer without delay.
    #[export]
    #[init(val = 14.0)]
    ease_in_rate: f32,

    /// How fast the camera goes back to its full distance, in metres
    /// per second.
    #[export]
    #[init(val = 4.0)]
    zoom_out_speed: f32,

    /// If the camera has no free place at all, not even over the head of
    /// the bear, it looks for a turn with at least this much room, in
    /// metres.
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

    /// How fast the camera turns back behind the player's angle after a
    /// wall turned it away, in degrees per second (S-247). It turns away
    /// without delay.
    #[export]
    #[init(val = 90.0)]
    swing_return_degrees: f32,

    /// The camera looks over a face that the bear slides down with at least
    /// this angle to the face, in degrees.
    #[export]
    #[init(val = 16.0)]
    slide_over_degrees: f32,

    /// The camera goes up over the bear in a slide down a steep face.
    #[export]
    #[init(val = true)]
    slide_camera: bool,

    /// A bear that hangs or climbs with rock behind the camera: the camera
    /// turns softly to the open side of the rock.
    #[export]
    #[init(val = true)]
    open_camera: bool,

    /// It turns if it has less room than this, in parts of `distance`.
    #[export]
    #[init(val = 0.5)]
    open_below: f32,

    /// How fast this turn starts and ends (a higher number is faster).
    #[export]
    #[init(val = 5.0)]
    open_rate: f32,

    /// How far a hard hit shakes the camera, in metres.
    #[export]
    #[init(val = 0.03)]
    hit_shake_m: f32,

    /// The turn to the open side now, and its speed, in radians.
    open: Eased,
    /// Where that turn goes to, or `None` if it has room.
    open_goal: Option<f32>,
    /// How long the bear holds on with no room behind the camera, in seconds.
    open_wait: f32,
    /// How long an edge hid the bear in this hold, in seconds.
    over_edge: f32,
    /// How far the look point is lower for a bear that holds on, in metres.
    hold_low: f32,
    /// The turn of the camera on the rope (a switch, `rope_view.rs`).
    rope_view: RopeView,
    /// The player turned the look since the bear holds on.
    open_hands_off: bool,
    /// The time since the player turned the look, in seconds.
    look_idle: f32,
    /// All that the camera turned by itself since the start, in radians
    /// (`turned_alone`).
    alone: f32,
    /// The player turned the look in this slide.
    slide_hands_off: bool,
    /// The extra pitch for a slide now, in radians.
    slide_lift: f32,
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
    /// How far the end of the way is over the look point now, in metres: a
    /// roof makes it lower at once, and it goes back slowly.
    rise: f32,
    /// The camera goes under water with the bear.
    under: bool,
    /// How far it is on its way through the surface: 0 above, 1 under.
    under_part: f32,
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
        self.rise = self.close_rise_m;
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

        let mut target = bear.get_global_position() + Vector3::new(0.0, self.look_height, 0.0);
        // Of a bear that holds on, the camera looks at the middle: over its
        // head can be the top of an edge that hides it.
        let holds = bear
            .clone()
            .try_cast::<BfBear>()
            .is_ok_and(|b| b.bind().holds_on());
        // On the rope, the rock behind the camera changes all the time. A look
        // that the player turned a moment ago stays; then the bear must show.
        let on_rope = bear
            .clone()
            .try_cast::<BfBear>()
            .is_ok_and(|b| b.bind().on_its_rope());
        self.look_idle += delta;
        let low = if holds { HOLD_LOWER_M } else { 0.0 };
        self.hold_low += (low - self.hold_low) * (1.0 - (-10.0 * delta).exp());
        target.y -= self.hold_low;
        // A bear that is deep in the water takes the camera under water, also
        // in a tumble (S-170).
        let swim = bear
            .clone()
            .try_cast::<BfBear>()
            .ok()
            .and_then(|b| b.bind().swim_level());
        // The camera goes up a step with the drawn bear, not with its body.
        let mut duck = 0.0;
        if let Ok(b) = bear.clone().try_cast::<BfBear>() {
            let b = b.bind();
            // The camera is down before the bear is.
            duck = 1.0 - (1.0 - b.duck_part()).powi(3);
            // Of a bear that ducks, it looks at the back, not into the roof.
            target.y += b.drawn_height() - DUCK_LOWER_M * duck;
        }
        let bear_y = bear.get_global_position().y + BEAR_MIDDLE_M;
        self.under = swim.is_some_and(|level| {
            // Nobody sees the bear below a surface of mud: go down sooner.
            let clarity = tree
                .get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|n| n.try_cast::<BfTerrain>().ok())
                .and_then(|t| t.bind().water_look_at(target.x, bear_y, target.z))
                .map_or(2.0, |l| l.clarity_m);
            let from = self.under_from_m * (clarity / 2.0).clamp(0.55, 1.0);
            level - bear_y > from * if self.under { 0.6 } else { 1.0 }
        });
        let step = delta / self.under_seconds.max(0.02);
        self.under_part = if self.under {
            (self.under_part + step).min(1.0)
        } else {
            (self.under_part - step).max(0.0)
        };
        let under = smooth(self.under_part);
        // A bear that lies along its way is lower than one that stands.
        target.y -= under * 0.06;
        // The heights that the camera keeps to while the bear swims: a floor
        // that goes away on the way down, and a roof that comes.
        let sink = if under >= 1.0 {
            f32::INFINITY
        } else {
            UNDER_DROP_M * under
        };
        let roof_y = swim
            .filter(|_| under > 0.0)
            .map(|l| l + 1.4 * (1.0 - under) - self.under_clearance_m * under);
        // Behind a bear that slides down a steep face is only the face. The
        // camera goes up over it and looks down the way, until the player
        // turns the look: the look belongs to the player.
        let slide = bear.clone().try_cast::<BfBear>().ok().and_then(|b| {
            let b = b.bind();
            // The paws that catch the face do not end the view.
            let held = b.held_wall().filter(|_| self.slide_lift > 0.02);
            b.slide_normal().or(held)
        });
        if slide.is_none() {
            self.slide_hands_off = false;
        }
        let slide = slide.filter(|_| self.slide_camera && !self.slide_hands_off);
        let wanted = slide.map_or(0.0, |n| {
            let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
            let rise = -(n.x * sin_yaw + n.z * cos_yaw) / n.y.max(0.05);
            let least = rise.atan() + self.slide_over_degrees.to_radians();
            (least.min(self.lift_max_degrees.to_radians()) - self.pitch).max(0.0)
        });
        let rate = if wanted > self.slide_lift { 6.0 } else { 2.0 };
        self.slide_lift += (wanted - self.slide_lift) * (1.0 - (-rate * delta).exp());
        // On the rope, it shows the wall below and the way of the swing.
        let hang = bear
            .clone()
            .try_cast::<BfBear>()
            .ok()
            .and_then(|b| b.bind().rope_hang());
        let before = self.rope_view.turn;
        self.rope_view
            .step(hang, self.yaw + self.open.at, self.pitch, delta);
        self.alone += self.rope_view.turn - before;
        let tilt = self.pitch + self.slide_lift.max(self.rope_view.lift);
        // Under a low roof, the camera follows close to the floor.
        let flat = tilt.min(DUCK_TILT);
        let tilt = if self.open_camera {
            tilt + (flat - tilt) * duck
        } else {
            tilt
        };
        // The direction from the target to the camera at a yaw and a pitch.
        let direction = |yaw: f32, pitch: f32| {
            let (sin_yaw, cos_yaw) = yaw.sin_cos();
            let (sin_pitch, cos_pitch) = pitch.sin_cos();
            Vector3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch)
        };

        // Come nearer if the ground is in the way. Near a cave, a ray
        // through the cave field finds the walls and the roof (S-164).
        let mut in_cave = false;
        // One look asks the terrain hundreds of times when there is no
        // room, so the camera reads the Rust type and not the node.
        let terrain_node = tree
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok());
        let terrain = terrain_node.as_ref().map(|t| t.bind());
        let near_cave = terrain.as_ref().is_some_and(|t| {
            in_cave = t.in_cave(target.x, target.y, target.z);
            t.near_cave(target.x, target.y, target.z)
        });
        // A lake or a pond is a floor for the camera (S-160): the water
        // has no under side. In a cave, a lake far above is not in the way.
        let water_at = |x: f32, z: f32| {
            terrain
                .as_ref()
                .filter(|_| !in_cave)
                .map(|t| t.water_level_at(x, z))
                .filter(|l| l.is_finite())
                .map_or(f32::NEG_INFINITY, |l| l - sink)
        };
        // In a cave, only the pool that the bear floats in is a floor.
        let cave_floor_y = swim
            .filter(|_| in_cave && under < 1.0)
            .map(|l| l + self.water_clearance_m - sink);
        // On a very steep wall, the look point can be in the ground.
        if let Some(t) = terrain.as_ref().filter(|_| !near_cave) {
            let [x, y, z] = out_of_ground(
                [target.x, target.y, target.z],
                self.look_clearance_m,
                |x, z| t.height_at(x, z),
            );
            target = Vector3::new(x, y, z);
        }
        // Near a cave, the test of the heightmap does not run, so the
        // sphere must see the terrain too: a ray that goes along the
        // slope of a mouth left the camera 0.03 m from the ground.
        let covered = terrain_node.as_ref().filter(|_| !near_cave);
        let bodies = self.body_query(&bear, covered);
        let near_radius = bodies.as_ref().map_or(0.06, |b| b.slim) + 0.01;
        // How far over the water the "top" is for the ground test, so that
        // the clearance above the ground gives the one above the water.
        let over_water = (self.water_clearance_m - self.ground_clearance)
            .max(near_radius - self.close_clearance_m);
        // A bear that floats is lower than the camera can go. A level look
        // must still have its full distance.
        let water_floor = water_at(target.x, target.z) + over_water + self.ground_clearance;
        target.y = target.y.max(water_floor + 0.02);
        if let Some(roof) = roof_y {
            target.y = target.y.min(roof - 0.02);
        }
        // The lowest and the highest pitch of the way to the camera that the
        // surface of the water allows.
        let to_height = |y: f32| {
            ((y - target.y) / self.distance.max(0.1))
                .clamp(-1.0, 1.0)
                .asin()
        };
        let arm_least = cave_floor_y.map_or(-1.6, to_height);
        let arm_most = roof_y.map_or(1.6, to_height).max(arm_least);

        // In some cracks, the cave field is off from the cave mesh, and the
        // head of the bear is in the rock of the field. The mesh is what the
        // player sees, so there only the sphere counts.
        let field = near_cave
            && !terrain.as_ref().is_some_and(|t| {
                in_the_rock(t, target)
                    && bodies
                        .as_ref()
                        .is_some_and(|b| b.sweep(target, Vector3::UP, 0.0).is_some())
            });

        // The end of the way over the head of the bear. A roof makes it lower.
        let mut rise = self.close_rise_m;
        if let Some(t) = terrain.as_ref().filter(|_| field) {
            let hit = t.cave_ray(target, Vector3::UP, rise + near_radius);
            rise = rise.min(hit - near_radius);
        }
        if let Some(b) = &bodies {
            rise = b.sweep(target, Vector3::UP, rise.max(0.0)).unwrap_or(rise);
        }
        if let Some(roof) = roof_y {
            rise = rise.min(roof - target.y);
        }
        self.rise = rise
            .max(0.0)
            .min(self.rise + self.zoom_out_speed * 0.25 * delta);
        let mut close = target + Vector3::UP * self.rise;
        if let Some(t) = terrain.as_ref().filter(|_| !near_cave) {
            let [x, y, z] = out_of_ground(
                [close.x, close.y, close.z],
                near_radius + self.close_clearance_m,
                |x, z| t.height_at(x, z),
            );
            close = Vector3::new(x, y, z);
        }
        let blend = self.close_distance_m.clamp(0.1, self.distance.max(0.1));
        let (soft, limit) = (
            self.arm_soft_degrees.to_radians(),
            self.arm_limit_degrees.to_radians(),
        );
        let boom = |yaw: f32, pitch: f32| {
            let arm = arm_pitch(pitch, soft, limit).clamp(arm_least, arm_most);
            let dir = direction(yaw, arm);
            Boom {
                look: to_array(target),
                close: to_array(close),
                dir: to_array(dir),
                blend,
            }
        };

        // The free part of the way of the camera (from, to), or `None` if no
        // place on the way is free. A camera that is close now is on the bend over
        // the head, so the straight line alone is not enough. If only the
        // line is free (a low roof behind the bear), the bend goes lower.
        let on_bend = self.current_distance < blend;
        let too_high = Cell::new(false);
        let reach = |yaw: f32, pitch: f32| -> Option<(f32, f32)> {
            let boom = boom(yaw, pitch);
            let dir = to_vector(boom.dir);
            let ground = match &terrain {
                None => self.distance,
                Some(_) if near_cave && !field => self.distance,
                Some(t) if near_cave => {
                    let hit = t.cave_ray(target, dir, self.distance);
                    let line = if hit >= self.distance {
                        self.distance
                    } else {
                        hit - self.cave_clearance_m
                    };
                    if line >= blend && !on_bend {
                        line
                    } else {
                        let bend =
                            cave_room(&boom, self.distance, self.cave_clearance_m, |a, dir, m| {
                                t.cave_ray(a, dir, m)
                            });
                        if line >= blend && bend < blend {
                            too_high.set(true);
                        }
                        bend
                    }
                }
                Some(t) => boom.ground_room(
                    self.distance,
                    self.ground_clearance,
                    self.close_clearance_m,
                    |x, z| {
                        let h = t.camera_heights_at(x, z, near_radius);
                        let water = water_at(x, z);
                        (h.x.max(water), h.y.max(water + over_water))
                    },
                ),
            };
            let free = match &bodies {
                Some(b) => {
                    let line = b.line(&boom, ground).map(|d| (0.0, d));
                    if line.is_some() && !on_bend {
                        line
                    } else {
                        let bend = b.reach(&boom, ground);
                        if line.is_some() && bend.is_none_or(|(_, d)| d < blend) {
                            too_high.set(true);
                            bend.or(Some((0.0, 0.0)))
                        } else {
                            bend
                        }
                    }
                }
                None => Some((0.0, ground)),
            };
            // In a crack of a cave, a part of the way can be in the rock.
            let in_rock = |d: f32| {
                terrain.as_ref().filter(|_| field).is_some_and(|t| {
                    let p = boom.at(d);
                    in_the_rock(t, to_vector(p))
                })
            };
            let (from, to) = free?;
            if in_rock(to) {
                return None;
            }
            let now = self.current_distance.clamp(from, to);
            Some((if in_rock(now) { to } else { from }, to))
        };
        // The camera itself is not in the ground or in a body, at the distance
        // that it has now.
        let in_the_open = |yaw: f32, pitch: f32| -> bool {
            let p = boom(yaw, pitch).at(self.current_distance);
            let ground = terrain.as_ref().is_none_or(|t| {
                if near_cave {
                    !in_the_rock(t, to_vector(p))
                } else {
                    let top = t.camera_heights_at(p[0], p[2], near_radius).y;
                    p[1] >= top + self.close_clearance_m
                }
            });
            let up = Vector3::UP;
            ground
                && bodies
                    .as_ref()
                    .is_none_or(|b| b.sweep(to_vector(p), up, 0.0).is_some())
        };
        // Only for a bear with no free place for the camera: the room on
        // the straight line from the look point, cheap, for many looks.
        let line_room = |yaw: f32, pitch: f32| -> f32 {
            let dir = direction(yaw, pitch.clamp(arm_least, arm_most));
            let ground = match &terrain {
                None => self.distance,
                Some(_) if near_cave && !field => self.distance,
                Some(t) if near_cave => {
                    let hit = t.cave_ray(target, dir, self.distance);
                    if hit < self.distance {
                        (hit - self.cave_clearance_m).max(0.0)
                    } else {
                        self.distance
                    }
                }
                Some(t) => clear_distance(
                    to_array(target),
                    to_array(dir),
                    self.distance,
                    self.ground_clearance,
                    |x, z| {
                        let h = t.camera_heights_at(x, z, near_radius);
                        let water = water_at(x, z);
                        (h.x.max(water), h.y.max(water + over_water))
                    },
                ),
            };
            match &bodies {
                Some(b) if ground > 0.0 => b.room(target, dir, ground),
                _ => ground,
            }
        };

        // Under an edge, the rock is behind the camera of a bear that hangs or
        // climbs. The camera turns to the open side and stays there. It stops
        // for the rest of the hold when the player turns the look.
        // A swing that ends at the wall behind the camera: it is out of the way
        // before the bear is there. If not, it goes through the bear.
        let meets = bear
            .clone()
            .try_cast::<BfBear>()
            .ok()
            .and_then(|b| b.bind().rope_meets());
        if !holds && meets.is_none() {
            self.open_hands_off = false;
            self.open_goal = None;
            self.open_wait = 0.0;
        }
        if holds && self.open_camera && !self.open_hands_off {
            let least = self.distance * self.open_below.clamp(0.0, 0.8);
            let room = |turn: f32| line_room(self.yaw + self.rope_view.turn + turn, tilt);
            let tight = room(self.open_goal.unwrap_or(self.open.at)) < least;
            self.open_wait = if tight { self.open_wait + delta } else { 0.0 };
            if self.open_wait > OPEN_WAIT_S {
                self.open_goal = open_side(self.open.at, self.distance * 0.9, least, room);
                self.open_wait = 0.0;
            }
        }
        let mut rate = self.open_rate.max(0.5);
        if let Some((normal, time)) =
            meets.filter(|_| self.open_camera && self.look_idle > LOOK_REST_S)
        {
            let now = self.open.at;
            let yaw = self.yaw + self.rope_view.turn;
            if let Some(goal) = out_of_the_way(normal, yaw, now, self.open_goal) {
                self.open_goal = Some(goal);
                rate = rate.max(OUT_IN_TIME / time.max(0.12)).min(MOST_RATE);
            }
        }
        let before = self.open.at;
        let goal = self.open_goal.unwrap_or(before);
        self.open.step(goal, rate, delta);
        self.alone += self.open.at - before;
        let base = self.yaw + self.open.at + self.rope_view.turn;

        // The turn and the lift of a tight place go back slowly.
        let swing_back = toward_zero(self.swing, self.swing_return_degrees.to_radians() * delta);
        let lift_back = follow_lift(
            self.lift,
            0.0,
            self.lift_return_degrees.to_radians() * delta,
        );
        let (mut straight, mut over) = (false, false);
        // Until the camera is on the open side, and at a wall that a swing
        // ends at, it goes up or around to a place with room, so the bear
        // stays in view.
        let least = if holds && (!self.open_hands_off || (on_rope && self.look_idle > LOOK_REST_S))
        {
            self.min_distance_m
        } else {
            0.0
        };
        let roomy = |d: &(f32, f32)| d.1 >= least;
        let (from, wanted) = if let Some(d) =
            reach(base + swing_back, tilt + lift_back).filter(roomy)
        {
            self.swing = swing_back;
            self.lift = lift_back;
            d
        } else if let Some(d) = (self.swing != 0.0 || self.lift != 0.0)
            .then(|| reach(base + self.swing, tilt + self.lift))
            .flatten()
            .filter(roomy)
        {
            d
        } else {
            // No free place, not even over the head: go up, or down, or
            // turn around the bear to a place with room (S-247).
            let hi = self
                .lift_max_degrees
                .max(self.max_pitch_degrees)
                .to_radians()
                .min(1.55);
            let lo = -limit;
            let lifted = |yaw: f32| {
                room_pitch(
                    tilt.max(lo),
                    hi,
                    lo,
                    self.lift_steps,
                    self.min_distance_m,
                    |p| line_room(yaw, p),
                )
            };
            let mut swing = 0.0;
            let mut found = lifted(base);
            if found.1 < self.min_distance_m {
                let offsets = SWING_OFFSETS_DEGREES.map(f32::to_radians);
                if let Some(o) = swing_yaw(&offsets, self.min_distance_m, |o| lifted(base + o).1) {
                    swing = o;
                    found = lifted(base + o);
                }
            }
            // A soft step there, or if that is in the rock, more of the way.
            let turned = [1.0 - (-HOLD_TURN_RATE * delta).exp(), 0.5, 1.0]
                .into_iter()
                .filter(|_| least > 0.0)
                .map(|part| {
                    let swing = self.swing + (swing - self.swing) * part;
                    (swing, self.lift + (found.0 - tilt - self.lift) * part)
                })
                .enumerate()
                .find_map(|(i, (swing, lift))| {
                    let (yaw, pitch) = (base + swing, tilt + lift);
                    let d = reach(yaw, pitch);
                    if let Some(d) = d.filter(roomy) {
                        return Some((swing, lift, d));
                    }
                    // An edge between the bear and a camera in the open: the
                    // camera goes on over it, and does not cut to the bear.
                    if i == 0 && self.over_edge < OVER_EDGE_S && in_the_open(yaw, pitch) {
                        over = true;
                        return Some((swing, lift, (0.0, self.current_distance)));
                    }
                    d.filter(|_| i == 0).map(|d| (swing, lift, d))
                });
            match turned {
                Some((swing, lift, d)) => {
                    self.swing = swing;
                    self.lift = lift;
                    d
                }
                None => {
                    self.swing = swing;
                    self.lift = found.0 - tilt;
                    straight = true;
                    // The line can start in a body: go to its free part at once.
                    (found.1, found.1)
                }
            }
        };
        if too_high.get() {
            self.rise *= 0.5;
        }
        self.over_edge = match (over, holds) {
            (true, _) => self.over_edge + delta,
            (false, true) => self.over_edge,
            (false, false) => 0.0,
        };
        let yaw = base + self.swing;
        let pitch = tilt + self.lift;
        let mut boom = boom(yaw, pitch);
        if straight {
            // The place came from the straight line.
            boom.close = boom.look;
            boom.dir = to_array(direction(yaw, pitch.clamp(arm_least, arm_most)));
        }
        self.current_distance = if wanted >= self.current_distance {
            (self.current_distance + self.zoom_out_speed * delta).min(wanted)
        } else {
            let k = 1.0 - (-self.ease_in_rate * delta).exp();
            let eased = self.current_distance + (wanted - self.current_distance) * k;
            // Free of the ground and of all bodies on the way there.
            let free = terrain.as_ref().is_some_and(|t| {
                let low = self.close_clearance_m;
                !near_cave
                    && !straight
                    && boom.ground_room(eased, low, low, |x, z| {
                        let h = t.camera_heights_at(x, z, near_radius);
                        let water = water_at(x, z);
                        (h.x.max(water), h.y.max(water + over_water))
                    }) >= eased - 1e-3
                    && bodies.as_ref().is_none_or(|b| {
                        b.reach(&boom, eased)
                            .is_some_and(|(_, d)| d >= eased - 1e-3)
                    })
            });
            if free {
                eased
            } else {
                wanted
            }
        }
        .max(from);
        let mut position = to_vector(boom.at(self.current_distance));
        // On its way out, the camera can pass a place that is too near to the
        // ground (a bump). It goes over it, and the look stays.
        if let Some(t) = terrain.as_ref().filter(|_| !near_cave) {
            let top = t.camera_heights_at(position.x, position.z, near_radius).y;
            position.y = position.y.max(top + self.close_clearance_m);
        }
        // Never in the water, also where the way did not see it (a mouth).
        position.y = position
            .y
            .max(water_at(position.x, position.z) + near_radius);
        drop(terrain);
        // In a tight place, the end of the way can be at the bear: the camera
        // goes up off it, if there is room.
        let feet = bear.get_global_position();
        if let Some(up) = off_the_bear(to_array(position), to_array(feet)) {
            let free = bodies
                .as_ref()
                .and_then(|b| b.sweep(position, Vector3::UP, up));
            if free.is_some_and(|d| d >= up - 1e-3) {
                position.y += up;
            }
        }
        // A hit shakes the place of the camera, never the look.
        if let Ok(b) = bear.clone().try_cast::<BfBear>() {
            position += to_vector(b.bind().hit_shake().to_array()) * self.hit_shake_m;
        }
        self.base_mut().set_global_position(position);
        // The look is the look of the player, wherever the camera is. Only
        // just under the surface, where the camera cannot go up, a look
        // straight down would lose the bear.
        let look_pitch = match roof_y {
            Some(_) => pitch.min(arm_most + UNDER_LOOK_DOWN),
            None => pitch,
        };
        let ahead = position - direction(yaw, look_pitch);
        self.base_mut().look_at(ahead);

        // A bear that is too close to the camera fades. All of it shows for
        // the fly camera, a cutscene and the look tour.
        if let Ok(mut bear) = bear.try_cast::<BfBear>() {
            let shown = if self.base().is_current() {
                let feet = bear.get_global_position();
                let far = bear_distance(to_array(position), to_array(feet));
                let shown = fade_at(far, self.fade_end_m, self.fade_start_m);
                shown.max(if holds { HOLD_LEAST_SHOWN } else { 0.0 })
            } else {
                1.0
            };
            bear.bind_mut().set_shown(shown);
        }
    }
}

/// How fast the camera goes up or around for a bear that holds on and has no
/// room behind it, in parts of the way for each second.
const HOLD_TURN_RATE: f32 = 14.0;
/// This much of a bear that holds on shows also with the camera at its head.
const HOLD_LEAST_SHOWN: f32 = 0.35;
/// In one hold, an edge can hide the bear for this long while the camera goes
/// over it, in seconds.
const OVER_EDGE_S: f32 = 0.5;
/// The look point of a bear that holds on is this much lower, in metres.
const HOLD_LOWER_M: f32 = 0.12;
/// The camera has no room for this long before it turns to the open side.
const OPEN_WAIT_S: f32 = 0.1;
/// A look that the player turned stays for this long, also with the bear on
/// its rope out of view, in seconds.
const LOOK_REST_S: f32 = 0.7;

/// A value that starts and stops softly on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Eased {
    at: f32,
    speed: f32,
}

impl Eased {
    /// One step to `goal`, as a spring that does not go past it.
    fn step(&mut self, goal: f32, rate: f32, dt: f32) {
        let off = self.at - goal;
        let push = self.speed + rate * off;
        let fade = (-rate * dt).exp();
        self.at = goal + (off + push * dt) * fade;
        self.speed = (self.speed - rate * push * dt) * fade;
    }
}

/// The camera stays this far from the middle of the bear, in metres.
const OFF_THE_BEAR_M: f32 = 0.33;

/// How far a camera that is at the bear goes up to be off it. `None`: it is off
/// it, or it is below the middle of the bear.
fn off_the_bear(camera: [f32; 3], feet: [f32; 3]) -> Option<f32> {
    let side = (camera[0] - feet[0]).hypot(camera[2] - feet[2]);
    let over = camera[1] - feet[1] - BEAR_MIDDLE_M;
    let least = (OFF_THE_BEAR_M * OFF_THE_BEAR_M - side * side)
        .max(0.0)
        .sqrt();
    (over >= 0.0 && over < least).then_some(least - over)
}

/// The camera stands at most this far to the side of a wall that the bear swings
/// to, in radians from straight out of it.
const BESIDE_WALL: f32 = 1.05;
/// The turn is nearly done after this many parts of its rate.
const OUT_IN_TIME: f32 = 4.0;
const MOST_RATE: f32 = 12.0;

/// The turn that takes the camera from between the bear and a wall with this
/// normal to the side. `yaw + now` is the way from the bear to the camera, and
/// `goal` is the turn that it makes already: it does not change its side.
/// `None`: it is not in the way.
fn out_of_the_way(normal: glam::Vec3, yaw: f32, now: f32, goal: Option<f32>) -> Option<f32> {
    if normal.x.hypot(normal.z) < 0.3 {
        return None;
    }
    let wrapped = |a: f32| {
        use std::f32::consts::{PI, TAU};
        (a + PI).rem_euclid(TAU) - PI
    };
    let out = normal.x.atan2(normal.z);
    let off = wrapped(yaw + now - out);
    if off.abs() <= BESIDE_WALL {
        return None;
    }
    // Both sides, as turns from `now`.
    let to = |side: f32| {
        let turn = wrapped(side * BESIDE_WALL - off);
        // The short way around, never through the wall.
        now + turn
    };
    let (a, b) = (to(1.0), to(-1.0));
    let from = goal.unwrap_or(now);
    Some(if (a - from).abs() <= (b - from).abs() {
        a
    } else {
        b
    })
}

/// Finds the turn to the open side of a rock: the smallest one from `now`
/// with the room `full`, and a little more if there is room too. If no turn
/// has it, the one with the most room, if that is more than `least`.
fn open_side(now: f32, full: f32, least: f32, room: impl Fn(f32) -> f32) -> Option<f32> {
    let step = 30f32.to_radians();
    let mut best: Option<(f32, f32)> = None;
    for i in 1..=6 {
        for side in [1.0, -1.0] {
            let turn = now + side * step * i as f32;
            let r = room(turn);
            if r >= full {
                let more = turn + side * step * 0.7;
                return Some(if room(more) >= full { more } else { turn });
            }
            if r > least && best.is_none_or(|(_, b)| r > b) {
                best = Some((turn, r));
            }
        }
    }
    best.map(|(turn, _)| turn)
}

/// Tells if a point is under the floor of the terrain or in the rock of a cave.
fn in_the_rock(t: &BfTerrain, p: Vector3) -> bool {
    !in_the_air(t, p) && t.floor_at(p.x, p.y, p.z) > p.y
}

/// How far down the camera looks at a bear that ducks, in metres.
const DUCK_LOWER_M: f32 = 0.2;
/// The most that it then looks down, in radians.
const DUCK_TILT: f32 = 0.0;

/// The height of the middle of the bear above its feet, in metres.
const BEAR_MIDDLE_M: f32 = 0.2;
/// While the camera goes under water, the surface stops to be its floor: the
/// floor goes down this far, in metres, and then it is gone.
const UNDER_DROP_M: f32 = 2.5;
/// Under the surface, the look goes at most this far below the line from the
/// camera to the bear, in radians.
const UNDER_LOOK_DOWN: f32 = 0.38;

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn to_array(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn to_vector(v: [f32; 3]) -> Vector3 {
    Vector3::new(v[0], v[1], v[2])
}

/// Moves an angle toward zero, at most `step`.
fn toward_zero(angle: f32, step: f32) -> f32 {
    if angle.abs() <= step {
        0.0
    } else {
        angle - step * angle.signum()
    }
}

/// The distances along the way of the camera where a part of its test
/// starts and ends, as parts of `Boom::blend`. The way bends there.
const WAY_PARTS: [f32; 7] = [0.0, 0.17, 0.33, 0.5, 0.67, 0.83, 1.0];

/// The parts of the way up to `end` metres: (start, end) of each.
fn way_parts(boom: &Boom, end: f32) -> impl Iterator<Item = (f32, f32)> + '_ {
    let blend = boom.blend;
    WAY_PARTS
        .windows(2)
        .map(move |w| (w[0] * blend, w[1] * blend))
        .chain(std::iter::once((blend, f32::INFINITY)))
        .map(move |(a, b)| (a, b.min(end)))
        .filter(|(a, b)| b > a)
}

/// The room along the way in a cave, from rays through the cave field.
/// `ray(from, dir, max)` gives the distance to the rock.
fn cave_room(
    boom: &Boom,
    wanted: f32,
    clearance: f32,
    ray: impl Fn(Vector3, Vector3, f32) -> f32,
) -> f32 {
    for (a, b) in way_parts(boom, wanted) {
        let (from, to) = (to_vector(boom.at(a)), to_vector(boom.at(b)));
        let length = (to - from).length();
        // Close to the bear, the camera can come closer to the rock.
        let margin = clearance * (0.5 + 0.5 * (b / boom.blend).min(1.0));
        if length < 1e-4 {
            continue;
        }
        let hit = ray(from, (to - from) / length, length + margin);
        if hit < length + margin {
            return (a + (hit - margin) / length * (b - a)).clamp(0.0, b);
        }
    }
    wanted
}

/// The turns around the bear that the camera tries when a wall leaves no
/// room at any pitch, in degrees, small ones first (S-247).
const SWING_OFFSETS_DEGREES: [f32; 9] = [
    45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0, 157.5, -157.5,
];

/// The distance between two starts of the sphere along a line that
/// starts in a body, in metres.
const START_STEP_M: f32 = 0.2;

/// The physics queries of one frame: the bodies of the world, without
/// the bear. Not near a cave, they are also without the terrain (the
/// heightmap test covers it).
struct BodyQuery {
    space: Gd<PhysicsDirectSpaceState3D>,
    cast: Gd<PhysicsShapeQueryParameters3D>,
    ray: Gd<PhysicsRayQueryParameters3D>,
    sphere: Gd<SphereShape3D>,
    /// The radius that holds the near plane, with `body_clearance_m`.
    radius: f32,
    /// The radius that only just holds the near plane.
    slim: f32,
}

impl BodyQuery {
    /// The room on the straight line from the look point, if it goes past
    /// the bend of the way. Most frames need only this test.
    fn line(&self, boom: &Boom, wanted: f32) -> Option<f32> {
        if wanted < boom.blend {
            return None;
        }
        self.sphere_room(to_vector(boom.look), to_vector(boom.dir), wanted)
            .filter(|d| *d >= boom.blend)
    }

    /// The free part of the way of the camera (from, to), up to `wanted`
    /// metres, or `None` if no place on the way is free. A camera with no
    /// room for its clearance goes close to a body, but never into it.
    fn reach(&self, boom: &Boom, wanted: f32) -> Option<(f32, f32)> {
        let look = to_vector(boom.look);
        // The first free place on the way can be a little away from the
        // bear (the bear hangs on a wall).
        let mut room: Option<(f32, f32)> = None;
        for (a, b) in way_parts(boom, wanted.max(1e-3)) {
            let (from, to) = (to_vector(boom.at(a)), to_vector(boom.at(b)));
            let length = (to - from).length().max(1e-5);
            let step = (to - from) / length;
            if room.is_none() && a > 0.0 && self.ray_blocked(look, from) {
                // A wall is between the bear and all that follows.
                return None;
            }
            match self.sweep(from, step, length) {
                Some(d) => {
                    let start = room.map_or(a, |(start, _)| start);
                    room = Some((start, a + d / length * (b - a)));
                    if d < length - 1e-4 {
                        break;
                    }
                }
                None if room.is_some() => break,
                None => {}
            }
        }
        // A sweep does not see the back of a cave mesh. Go back a little if
        // the end touches one.
        let (start, mut end) = room?;
        for _ in 0..5 {
            if end <= start
                || self
                    .sweep(to_vector(boom.at(end)), Vector3::UP, 0.0)
                    .is_some()
            {
                break;
            }
            end = (end - 0.04).max(start);
        }
        Some((start, end))
    }

    /// Moves the sphere of the camera from `from` along `dir`. If the
    /// sphere with its clearance touches a body at the start, the slim
    /// sphere moves. `None` if that one touches a body too.
    fn sweep(&self, from: Vector3, dir: Vector3, length: f32) -> Option<f32> {
        self.sphere_room(from, dir, length).or_else(|| {
            let mut sphere = self.sphere.clone();
            sphere.set_radius(self.slim);
            let room = self.sphere_room(from, dir, length);
            sphere.set_radius(self.radius);
            room
        })
    }

    /// Tells if a body is on the line between two points.
    fn ray_blocked(&self, from: Vector3, to: Vector3) -> bool {
        let mut ray = self.ray.clone();
        let mut space = self.space.clone();
        ray.set_from(from);
        ray.set_to(to);
        ray.set_exclude(&self.cast.get_exclude());
        !space.intersect_ray(&ray).is_empty()
    }

    /// The room along `dir` from `target`, up to `wanted` metres. Cost:
    /// one overlap test and one sphere cast; one ray and a few more tests
    /// only if the sphere starts in a body.
    ///
    /// The cave meshes count (2026-12-20). Before, they were left out: the
    /// cave ray covers the cave field, and the meshes come from a thread
    /// (S-250). But a mesh is not exactly the field (its voxels, the rock
    /// forms), and on seed 2 the camera went into the cave rock about 60
    /// times in Mikey's play. The autoplay waits for the cave chunks
    /// (`wait_for_world`), so the bot runs stay the same on each computer.
    fn room(&self, target: Vector3, dir: Vector3, wanted: f32) -> f32 {
        if let Some(room) = self.sphere_room(target, dir, wanted) {
            return room;
        }
        let mut ray = self.ray.clone();
        let mut space = self.space.clone();
        ray.set_from(target);
        ray.set_to(target + dir * wanted);
        ray.set_exclude(&self.cast.get_exclude());
        let hit = space.intersect_ray(&ray);
        let ray_hit = hit
            .get("position")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .map(|p| (p - target).length());
        let ray_room = body_room(None, ray_hit, wanted, self.radius);
        room_past_a_wall(ray_room, START_STEP_M, |d| {
            self.sphere_room(target + dir * d, dir, ray_room - d)
                .map(|room| d + room)
        })
    }

    /// The way that the sphere can move from `from` along `dir`, up to
    /// `wanted` metres, or `None` if it starts in a body. The start needs
    /// its own test: `cast_motion` does not see a body that the sphere
    /// touches at the start. It said that the full line was free, and the
    /// camera went through the wall that the bear hung on.
    fn sphere_room(&self, from: Vector3, dir: Vector3, wanted: f32) -> Option<f32> {
        let mut cast = self.cast.clone();
        let mut space = self.space.clone();
        cast.set_transform(Transform3D::new(Basis::IDENTITY, from));
        cast.set_motion(Vector3::ZERO);
        let touches = space.intersect_shape_ex(&cast).max_results(1).done();
        if !touches.is_empty() {
            return None;
        }
        cast.set_motion(dir * wanted);
        let safe = space.cast_motion(&cast).get(0).unwrap_or(1.0);
        Some(body_room(Some(safe), None, wanted, self.radius))
    }
}

impl BfFollowCamera {
    /// Makes the physics queries of this frame, or `None` before `ready`
    /// or outside a world.
    fn body_query(
        &mut self,
        bear: &Gd<Node3D>,
        terrain: Option<&Gd<BfTerrain>>,
    ) -> Option<BodyQuery> {
        let space = self.base().get_world_3d()?.get_direct_space_state()?;
        // The sphere holds the near plane of the camera.
        let near = self.base().get_near();
        let half_h = near * (self.base().get_fov().to_radians() * 0.5).tan();
        let size = self.base().get_viewport()?.get_visible_rect().size;
        let aspect = if size.y > 0.0 { size.x / size.y } else { 1.78 };
        let slim = (near * near + half_h * half_h * (1.0 + aspect * aspect)).sqrt() + 0.02;
        let radius = slim + self.body_clearance_m;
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
            sphere,
            radius,
            slim,
        })
    }

    fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw += yaw;
        // The look goes on from where it is.
        if yaw.abs() + pitch.abs() > 1e-3 {
            let (rope_turn, rope_lift) = self.rope_view.take();
            self.yaw += rope_turn;
            self.pitch += std::mem::take(&mut self.slide_lift).max(rope_lift);
            self.slide_hands_off = true;
            self.yaw += std::mem::take(&mut self.open).at;
            self.open_goal = None;
            self.open_hands_off = true;
            self.look_idle = 0.0;
        }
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

    /// The look of the player as the picture shows it, with the turn to the
    /// open side: the way that an aim goes.
    pub fn aim(&self) -> (f32, f32) {
        (self.yaw + self.open.at + self.rope_view.turn, self.pitch)
    }

    /// All that the camera turned around the bear by itself, in radians. A
    /// stick that the player holds keeps its way in the world during a turn.
    pub fn turned_alone(&self) -> f32 {
        self.alone
    }

    /// Sets the look of the player (a replay).
    pub fn set_look(&mut self, yaw: f32, pitch: f32) {
        if (self.yaw - yaw).abs() + (self.pitch - pitch).abs() > 1e-3 {
            self.slide_lift = 0.0;
            self.rope_view.take();
            self.slide_hands_off = true;
            self.open = Eased::default();
            self.open_goal = None;
            self.open_hands_off = true;
            self.look_idle = 0.0;
        }
        self.yaw = yaw;
        self.pitch = pitch;
    }
}

/// The physics body of the Terrain3D collision, a child of the terrain
/// node. The camera leaves it out: the heightmap test is made for it.
fn terrain_collision_rid(terrain: &Gd<BfTerrain>) -> Option<Rid> {
    let node = terrain.get_node_or_null("Terrain3D")?;
    let mut collision = node.get("collision").try_to::<Gd<Object>>().ok()?;
    let rid = collision.call("get_rid", &[]).try_to::<Rid>().ok()?;
    rid.is_valid().then_some(rid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_at_the_bear_goes_up_off_it() {
        let feet = [5.0, 2.0, -3.0];
        // The places of the tour of 2027-01-01 (seeds 1 and 42).
        for (x, y) in [(0.18, 0.22), (0.25, 0.1), (0.3, 0.0)] {
            let up = off_the_bear([5.0 + x, 2.2 + y, -3.0], feet).unwrap();
            assert!((x.hypot(y + up) - OFF_THE_BEAR_M).abs() < 1e-4);
        }
        assert_eq!(off_the_bear([5.4, 2.2, -3.0], feet), None);
        assert_eq!(off_the_bear([5.1, 2.0, -3.0], feet), None);
    }

    #[test]
    fn the_camera_gets_out_of_the_way_of_a_swing() {
        let wall = glam::Vec3::X;
        // The camera in front of the wall stays.
        assert_eq!(out_of_the_way(wall, 1.5, 0.0, None), None);
        for yaw in [-3.0f32, -2.0, 2.9, 3.1, 4.5] {
            let to = out_of_the_way(wall, yaw, 0.2, None).unwrap();
            let way = (yaw + to).sin();
            assert!((way - BESIDE_WALL.cos()).abs() < 1e-3, "{yaw}: {way}");
            // On its way, it keeps its side.
            let half = 0.2 + (to - 0.2) * 0.5;
            let again = out_of_the_way(wall, yaw, half, Some(to)).unwrap();
            assert!((again - to).abs() < 1e-3);
        }
        assert_eq!(out_of_the_way(glam::Vec3::Y, 3.0, 0.0, None), None);
    }

    #[test]
    fn the_turn_to_the_open_side_is_soft_and_ends_there() {
        let mut e = Eased::default();
        let (goal, dt) = (2.0f32, 1.0 / 60.0);
        let (mut fastest, mut speed) = (0.0f32, 0.0f32);
        for i in 0..120 {
            let before = e.at;
            e.step(goal, 5.0, dt);
            let now = (e.at - before) / dt;
            // No jerk at the start, and never past the goal.
            assert!((now - speed).abs() < 1.0, "step {i}: {speed} to {now}");
            assert!(e.at <= goal + 1e-3);
            (speed, fastest) = (now, fastest.max(now));
        }
        assert!((e.at - goal).abs() < 0.01, "{}", e.at);
        assert!(fastest < 4.0, "{fastest}");
        // The same way at another frame rate.
        let mut slow = Eased::default();
        (0..30).for_each(|_| slow.step(goal, 5.0, 1.0 / 30.0));
        let mut fast = Eased::default();
        (0..120).for_each(|_| fast.step(goal, 5.0, 1.0 / 120.0));
        assert!((slow.at - fast.at).abs() < 1e-3);
    }

    #[test]
    fn the_open_side_is_the_nearest_turn_with_room() {
        // Rock behind the camera, open to the right from 75 degrees on.
        let room = |turn: f32| if turn > 75f32.to_radians() { 1.9 } else { 0.4 };
        let turn = open_side(0.0, 1.7, 0.9, room).unwrap();
        assert!((turn.to_degrees() - 111.0).abs() < 0.1, "{turn}");
        // No room at all: no turn.
        assert_eq!(open_side(0.0, 1.7, 0.9, |_| 0.5), None);
        // Some room is better than none.
        let some = open_side(0.0, 1.7, 0.9, |t| if t < -1.5 { 1.2 } else { 0.3 });
        assert!((some.unwrap().to_degrees() + 90.0).abs() < 0.1);
    }
}

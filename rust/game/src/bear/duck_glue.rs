//! The bear ducks: it goes on low under a roof that is a little too low for
//! its head, and it stands up again as soon as there is room.

use super::*;
use crate::flow::Corner;
use godot::classes::PhysicsShapeQueryParameters3D;

/// The height of a bear that ducks, in metres. The upright one has 0.40 m.
const LOW_M: f32 = 0.27;
/// The bear looks this far ahead for a way under the roof, in metres.
const STEP_M: f32 = 0.12;
/// It stands up after it had room for this time, in seconds.
const ROOM_S: f32 = 0.12;

/// The state of the duck.
#[derive(Default)]
pub(super) struct Duck {
    pub(super) on: bool,
    /// How long there is room over the head, in seconds.
    room: f32,
    /// For the animation: 1 is low.
    pub(super) part: f32,
    shape: Option<Gd<CapsuleShape3D>>,
}

impl BfBear {
    /// How far down a bear is that goes under a low roof: 1 is low.
    pub fn duck_part(&self) -> f32 {
        self.duck.part
    }

    /// The height of the body now.
    fn body_height(&self) -> f32 {
        if self.duck.on {
            LOW_M
        } else {
            HALF_HEIGHT * 2.0
        }
    }

    /// Tells if the body of the bear has room with its feet at this place.
    pub(super) fn fits(&mut self, feet: Vec3) -> bool {
        self.has_room(feet, self.body_height())
    }

    /// Tells if a body of this height has room with its feet at this place.
    fn has_room(&mut self, feet: Vec3, height: f32) -> bool {
        let mut shape = self
            .duck
            .shape
            .get_or_insert_with(CapsuleShape3D::new_gd)
            .clone();
        shape.set_radius(RADIUS - 0.015);
        shape.set_height(height - 0.03);
        let me = self.base().get_rid();
        let mask = self.base().get_collision_mask();
        let Some(mut space) = self
            .base()
            .get_world_3d()
            .and_then(|w| w.get_direct_space_state())
        else {
            return true;
        };
        let mut query = PhysicsShapeQueryParameters3D::new_gd();
        query.set_shape(&shape);
        query.set_collision_mask(mask);
        query.set_exclude(&Array::from(&[me]));
        query.set_transform(Transform3D::new(
            Basis::IDENTITY,
            to_godot(feet + Vec3::Y * height * 0.5),
        ));
        space
            .intersect_shape_ex(&query)
            .max_results(1)
            .done()
            .is_empty()
    }

    /// A bear on the ground that pushes and does not come on: a low body can
    /// go under the roof in its way.
    pub(super) fn try_duck(&mut self, wish: Vector2) {
        if !self.ducks || self.duck.on || wish.length() < 0.3 {
            return;
        }
        let place = to_glam(self.base().get_global_position());
        if !self.corner.pushes(place) {
            return;
        }
        let floor = to_glam(self.base().get_floor_normal());
        let way = Vec3::new(wish.x, 0.0, wish.y).normalize();
        let along = (way - floor * way.dot(floor)).normalize_or(way);
        let there = place + along * STEP_M + floor * 0.03;
        if self.has_room(there, HALF_HEIGHT * 2.0) || !self.goes_on_low(place, way) {
            return;
        }
        self.event("duck");
        self.duck.on = true;
        self.duck.room = 0.0;
        self.corner = Corner::default();
        self.set_height(LOW_M);
    }

    /// Tells if a low body has room one step this way.
    fn goes_on_low(&mut self, from: Vec3, way: Vec3) -> bool {
        let over = from + way * STEP_M + Vec3::Y * 0.2;
        let floor = self
            .surface()
            .and_then(|mut s| s.cast(over, over - Vec3::Y * 0.45))
            .filter(|h| slope_angle(h.normal).to_degrees() < self.max_slope_degrees);
        let Some(floor) = floor else {
            return false;
        };
        // On a slope, a capsule stands a little over the point below it.
        let lift = RADIUS * (1.0 / floor.normal.y.max(0.5) - 1.0) + 0.03;
        self.has_room(floor.point + Vec3::Y * lift, LOW_M)
    }

    /// The bear stands up when there is room.
    pub(super) fn update_duck(&mut self, delta: f32) {
        let goal = if self.duck.on { 1.0 } else { 0.0 };
        self.duck.part += (goal - self.duck.part) * (1.0 - (-14.0 * delta).exp());
        if !self.duck.on {
            return;
        }
        let place = to_glam(self.base().get_global_position());
        if self.has_room(place + Vec3::Y * 0.02, HALF_HEIGHT * 2.0) {
            self.duck.room += delta;
        } else {
            self.duck.room = 0.0;
        }
        // The other movements have their own checks for room.
        let elsewhere = matches!(
            self.mode,
            Mode::Climb(_) | Mode::Mantle { .. } | Mode::Tumble
        ) || self.swimming
            || self.hangs_on_rope();
        if self.duck.room > ROOM_S || elsewhere {
            self.duck.on = false;
            self.set_height(HALF_HEIGHT * 2.0);
            self.event("duck_end");
        }
    }

    /// Sets the height of the collision capsule. The feet stay where they are.
    fn set_height(&mut self, height: f32) {
        let Some(node) = &mut self.shape else {
            return;
        };
        if let Some(mut capsule) = node
            .get_shape()
            .and_then(|s| s.try_cast::<CapsuleShape3D>().ok())
        {
            capsule.set_height(height);
        }
        node.set_position(Vector3::new(0.0, height * 0.5, 0.0));
    }
}

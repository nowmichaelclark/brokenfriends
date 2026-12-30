//! The bear with no limbs, as a ball (`ball.rs`).

use super::*;
use crate::ball::{off_wall, roll_step, BallParams};
use crate::knock::Knock;

/// The ground under a ball can be this steep, in degrees.
const BALL_FLOOR_DEGREES: f32 = 75.0;

impl BfBear {
    fn ball_params(&self) -> BallParams {
        BallParams {
            speed: self.ball_speed.max(0.1),
            hop: self.ball_hop.max(0.0),
            ..BallParams::default()
        }
    }

    /// Tells if the bear has no limb left, so that it rolls.
    pub(super) fn is_ball(&self) -> bool {
        self.ball_rolls && self.limbs.count() == 0
    }

    /// One step of the ball on the ground or in the air.
    pub(super) fn roll_as_ball(&mut self, delta: f32, wish: Vector2, jump: bool) {
        let p = self.ball_params();
        let on_floor = self.base().is_on_floor();
        self.base_mut()
            .set_floor_max_angle(BALL_FLOOR_DEGREES.to_radians());
        let floor = on_floor.then(|| to_glam(self.base().get_floor_normal()));
        let now = to_glam(self.base().get_velocity());
        let gravity = self.fall_acceleration;
        let wish = Vec2::new(wish.x, wish.y);
        let level = roll_step(Vec2::new(now.x, now.z), wish, floor, gravity, delta, &p);
        let mut v = Vec3::new(level.x, now.y, level.y);
        if on_floor {
            v.y = v.y.max(0.0);
        } else {
            v.y = (v.y - gravity * delta).max(-self.max_fall_speed);
        }
        let hops = self.timers.update(
            delta,
            on_floor,
            jump,
            self.coyote_time,
            self.jump_buffer_time,
        );
        if hops {
            v.y = jump_speed(self.jump_height * p.hop, gravity);
            self.presses.forget_jump();
            self.event("jump");
        }
        self.base_mut().set_velocity(to_godot(v));
        self.base_mut().move_and_slide();
        self.bounce_ball(v, on_floor, &p);
        self.stay_above_ground();
        if level.length() > 0.3 {
            self.turn_to(level.x.atan2(level.y), delta);
        }
        if self.base().is_on_floor() {
            self.air_time = 0.0;
            self.recovers(delta);
        } else {
            self.air_time += delta;
        }
    }

    /// The ball bounces off the ground after a fall, and off a wall.
    fn bounce_ball(&mut self, before: Vec3, was_on_floor: bool, p: &BallParams) {
        let mut v = before;
        let mut worst = (0.0, Vec3::Y);
        for i in 0..self.base().get_slide_collision_count() {
            let Some(c) = self.base_mut().get_slide_collision(i) else {
                continue;
            };
            let n = to_glam(c.get_normal());
            let ground = slope_angle(n) < BALL_FLOOR_DEGREES.to_radians();
            if ground && was_on_floor {
                continue;
            }
            let (after, hit) = off_wall(v, n, p);
            v = after;
            if hit > worst.0 {
                worst = (hit, n);
            }
        }
        let (hit, n) = worst;
        if hit > 1.0 {
            self.base_mut().set_velocity(to_godot(v));
        } else if hit == 0.0 && self.base().is_on_floor() {
            // Godot takes a part of the speed over the ground on each slope.
            // The ball gets that from the slope (`roll_step`).
            let y = self.base().get_velocity().y;
            self.base_mut()
                .set_velocity(Vector3::new(before.x, y, before.z));
        }
        if hit > 2.5 {
            self.event(&format!("bonk:ball:{hit:.1}m/s"));
            self.show_hit(Knock::Bonk(((hit - 2.5) / 8.0).min(1.0)), n);
        }
    }
}

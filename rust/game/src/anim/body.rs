//! The body: how it leans, gives and turns, and where the head looks.

use super::*;

/// The body for the limbs of this step.
#[derive(Clone, Copy, Debug)]
pub(super) struct BodyNow {
    /// The body relative to the model (with the squash).
    pub place: Affine3A,
    /// The turn from model space into the space of the body.
    pub to_local: Quat,
    /// How far the body tips forward and rolls, in radians.
    pub pitch: f32,
    pub roll: f32,
    /// 1 when the bear walks or runs on its legs.
    pub walk: f32,
    /// 1 when the bear stands and has calmed down.
    pub calm: f32,
}

/// Smooth noise from -1 to 1. It never repeats and has no jump. `seed` gives
/// other noise.
pub(super) fn smooth_noise(x: f32, seed: f32) -> f32 {
    let at = |i: f32| {
        let v = (i * 127.1 + seed * 311.7).sin() * 43_758.547;
        2.0 * v.rem_euclid(1.0) - 1.0
    };
    let i = x.floor();
    let u = x - i;
    let k = u * u * u * (u * (6.0 * u - 15.0) + 10.0);
    at(i) + (at(i + 1.0) - at(i)) * k
}

/// The height at `v` of a slope with the normal `n` through the origin.
pub(super) fn slope_height(n: Vec3, v: Vec3) -> f32 {
    -(n.x * v.x + n.z * v.z) / n.y.max(0.2)
}

impl BearAnim {
    /// The lean that the body goes to, as (pitch, roll).
    pub(super) fn lean_goal(&self, p: &AnimParams, now: &Now, wall_roll: f32) -> Vec2 {
        let f = &self.flow;
        match now.mode {
            AnimMode::Ground if self.grounded => {
                let pull = now.accel_m.clamp_length_max(34.0);
                // The rise of the ground ahead and to the left side.
                let n = now.normal_m;
                let ahead = (-n.z / n.y.max(0.3)).atan();
                let aside = (-n.x / n.y.max(0.3)).atan();
                let into = p.slope_lean * (1.0 - self.lie);
                Vec2::new(
                    p.idle_slump * (1.0 - self.moving)
                        + p.speed_lean * f.speed_lean * now.velocity_m.z
                        + p.accel_tilt * f.accel_lean * pull.z
                        + into * ahead
                        + 0.45 * self.wall.near * -0.2,
                    -p.accel_tilt * f.turn_lean * pull.x - 0.7 * into * aside,
                )
            }
            // In the air, the bear opens up on the way up and curls forward
            // over the top. It lands with its chest over its feet.
            AnimMode::Ground => {
                let a = &self.air;
                let leap = 0.10 * a.leap;
                Vec2::new(
                    -0.14 * a.rise + 0.20 * (1.0 - a.rise - a.fall).max(0.0) + leap - 0.06 * a.fall
                        + 0.16 * a.brace,
                    0.0,
                )
            }
            AnimMode::Climb { .. } => {
                let away = (now.velocity_m.y / 1.4).clamp(-0.5, 1.0);
                Vec2::new(0.05 - 0.10 * away, wall_roll)
            }
            AnimMode::Mantle => {
                let t = (self.edge_time / 0.33).min(1.0);
                Vec2::new(0.75 * (1.0 - t) + 0.12, 0.0)
            }
            AnimMode::Swim(_) => Vec2::ZERO,
        }
    }

    /// The life in a bear that stands: it breathes, moves its weight from
    /// one foot to the other, and looks around. Gives the shift of the body
    /// to the left, its breath (a squash) and the look as (up, left).
    pub(super) fn idle(&mut self, dt: f32) -> (f32, f32, Vec2) {
        let quiet = self.grounded && self.moving < 0.1 && self.balance < 0.2 && self.lie < 0.1;
        let target = f32::from(quiet);
        self.calm += (target - self.calm) * blend(if quiet { 1.6 } else { 9.0 }, dt);
        let calm = self.calm;
        self.glance_left -= dt;
        if self.glance_left <= 0.0 {
            self.glance_count += 1;
            let n = self.glance_count as f32;
            let pick = |seed: f32| smooth_noise(n, seed);
            self.glance_left = 1.7 + 1.5 * (1.0 + pick(2.0));
            // Each second look goes back to the way ahead.
            self.glance = if self.glance_count.is_multiple_of(2) {
                Vec2::new(0.10 * pick(3.0), 0.15 * pick(4.0))
            } else {
                Vec2::new(0.22 * pick(5.0) - 0.05, 0.75 * pick(6.0))
            };
            if calm > 0.5 && pick(7.0) > 0.1 {
                // An ear moves on its own.
                let ear = usize::from(pick(8.0) > 0.0);
                self.ears[ear].kick(Vec2::new(5.0, 3.0));
            }
        }
        let shift = calm * self.flow.weight_shift * smooth_noise(self.time * 0.27, 40.0);
        let breath = calm * 0.014 * (TAU * 0.33 * self.time).sin();
        (shift, breath, self.glance * calm)
    }

    /// Where the head goes, relative to the body: pitch, yaw and roll.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn head_goal(
        &self,
        p: &AnimParams,
        now: &Now,
        body: &BodyNow,
        look: Vec2,
        wall: Option<Vec3>,
    ) -> Vec3 {
        // The eyes stay on the way: the head takes back a part of the lean.
        let mut head = Vec3::new(
            -p.head_level * body.pitch,
            // It turns into a turn before the body does.
            (self.turn_rate * p.head_turn * self.flow.head_lead).clamp(-0.7, 0.7) - 0.6 * self.yaw,
            -p.head_level * body.roll,
        );
        head.x -= look.x;
        head.y += look.y;
        head.z += 0.15 * look.y;
        let air = &self.air;
        if air.weight > 0.0 {
            // Up with the jump, then down to the place to land.
            head.x += -0.16 * air.rise + 0.30 * air.fall.max(air.brace);
        }
        if now.mode_ground {
            // A look up at a wall, and down at bad ground.
            head.x += -0.35 * self.wall.near + 0.18 * self.balance;
        }
        match now.mode {
            AnimMode::Climb { .. } => {
                head.x -= 0.22 + 0.25 * (now.velocity_m.y / 0.7).clamp(-1.4, 1.0);
                head.y += 0.45 * (now.velocity_m.x / 0.7).clamp(-1.0, 1.0);
                if let Some(at) = wall {
                    head.y += (at.x * 2.2).clamp(-0.3, 0.3);
                }
            }
            AnimMode::Mantle => head.x -= 0.15,
            _ => {}
        }
        head.x -= self.lie * p.lie_angle * p.lie_head;
        head.x = head.x.clamp(-0.65 - self.lie, 0.6);
        head
    }
}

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
    /// The life in a bear that does nothing.
    pub life: Life,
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

/// Nearly the same value while it is small, and never more than `most`.
fn soft(value: f32, most: f32) -> f32 {
    most * (value / most).tanh()
}

/// How a bear on its belly works to come ahead, in model space.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pull {
    /// How far it is ahead of its even way, and up, in metres.
    pub ahead: f32,
    pub up: f32,
    /// How much shorter the body is.
    pub squash: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl BearAnim {
    /// A bear on its belly comes ahead in pulls: it gets long as a paw goes
    /// out, and short as the paw pulls. `weight` is 1 in a full crawl.
    pub(super) fn pull(&self, weight: f32) -> Pull {
        if weight < 0.01 {
            return Pull::default();
        }
        // 0 in the middle of a pull of the left paw (or of the one paw).
        let mid = TAU * (self.phase - 0.5 * self.duty);
        let (each, ahead, squash, yaw) = match self.gait {
            Gait::ArmCrawl => (2.0 * mid, 0.018, 0.12, 0.36),
            Gait::OneArmDrag { arm } => (mid - PI * arm as f32, 0.032, 0.17, 0.0),
            Gait::Wriggle => (2.0 * mid, 0.016, 0.17, 0.0),
            _ => return Pull::default(),
        };
        Pull {
            ahead: weight * ahead * each.sin(),
            // The chest comes up with the weight on the paw.
            up: weight * 0.40 * ahead * (1.0 + each.cos()),
            squash: weight * squash * (each - 0.5).sin(),
            // The shoulder of the paw that goes out leads.
            yaw: weight * yaw * mid.sin(),
            pitch: weight * -0.17 * each.cos(),
        }
    }

    /// The lean that the body goes to, as (pitch, roll).
    pub(super) fn lean_goal(&self, p: &AnimParams, now: &Now, on_wall: &OnWall) -> Vec2 {
        let f = &self.flow;
        match now.mode {
            AnimMode::Ground if now.slides => self.seat_lean(now) * (1.0 - self.lie),
            // A ball does not lean, and it comes up with its weight ahead.
            AnimMode::Ground if self.roll.angle != 0.0 => {
                let up = smooth((self.roll.angle - 0.6 * TAU) / (0.3 * TAU));
                Vec2::new(0.10 + 0.45 * up, 0.0)
            }
            AnimMode::Ground if self.grounded => {
                let pull = now.accel_m.clamp_length_max(34.0);
                // The rise of the ground ahead and to the left side.
                let n = now.normal_m;
                let ahead = (-n.z / n.y.max(0.3)).atan();
                let aside = (-n.x / n.y.max(0.3)).atan();
                let into = p.slope_lean * (1.0 - self.lie);
                // A bear that is about to fall over tips that way.
                let v = &now.view;
                let tip = now.to_model * Vec3::new(v.tip.x, 0.0, v.tip.y);
                let tip = tip * (0.7 * (1.0 - v.balance.clamp(0.0, 1.0)).max(self.trips));
                // In a stumble, the feet run after the weight.
                let tip = tip + now.velocity_m.normalize_or_zero() * (0.30 * self.trips);
                Vec2::new(
                    tip.z
                        + p.idle_slump * (1.0 - self.moving)
                        + p.speed_lean * f.speed_lean * now.velocity_m.z
                        + soft(p.accel_tilt * f.accel_lean * pull.z, 0.42)
                        + into * ahead
                        + 0.45 * self.wall.near * -0.2,
                    -tip.x - p.accel_tilt * f.turn_lean * pull.x - 0.7 * into * aside,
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
                Vec2::new(
                    0.06 - 0.10 * away - 0.16 * on_wall.back + on_wall.rock,
                    on_wall.roll,
                )
            }
            AnimMode::Mantle => {
                // Over the edge with the chest first, then up onto the feet.
                let t = self.edge_part(now);
                let over = smooth(t / 0.25) * (1.0 - smooth((t - 0.35) / 0.65));
                let deep = if Self::vaults(now) { 0.30 } else { 0.95 };
                Vec2::new(deep * over + 0.12, 0.0)
            }
            AnimMode::Swim(_) => Vec2::ZERO,
        }
    }

    /// Moves the bear up from the ground: the hips come up first, on its
    /// hands and knees, and then the chest. A bear that wants to go is quicker.
    pub(super) fn get_up(&mut self, dt: f32, now: &Now) {
        let eager = 1.0 + 0.8 * now.view.wish.length().min(1.0);
        let on = self.grounded && now.mode_ground;
        let rate = if on { eager } else { 4.0 };
        self.rise = (self.rise - rate * dt / self.flow.rise_time.max(0.05)).max(0.0);
    }

    /// How low the hips of a bear are that gets up (0 to 1).
    pub(super) fn rise_low(&self) -> f32 {
        smooth((self.rise - 0.25) / 0.75)
    }

    /// How far its chest is still down (0 to 1).
    pub(super) fn rise_pitch(&self) -> f32 {
        smooth(self.rise / 0.62)
    }

    /// Where the head goes, relative to the body: pitch, yaw and roll.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn head_goal(
        &self,
        p: &AnimParams,
        now: &Now,
        body: &BodyNow,
        life: &Life,
        wall: Option<Vec3>,
    ) -> Vec3 {
        // The eyes stay on the way: the head takes back a part of the lean.
        let mut head = Vec3::new(
            -(p.head_level + 0.35 * smooth((body.pitch.abs() - 0.15) / 0.35)) * body.pitch,
            // It turns into a turn before the body does, and not further than
            // the bear can look with its face still in view.
            ((self.turn_rate * p.head_turn * self.flow.head_lead).clamp(-0.45, 0.45)
                - 0.5 * self.yaw)
                .clamp(-0.65, 0.65),
            -p.head_level * body.roll,
        );
        head += life.head;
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
        // The chin goes to the chest in a roll, and up again to look ahead.
        head = head.lerp(Vec3::new(0.60, 0.0, 0.0), self.roll.ball);
        if now.slides {
            head.y += 0.35 * self.seat_turn(now);
            if !now.view.tuck {
                // It looks around on a long way down.
                head.y += 0.45 * smooth_noise(self.time * 0.7, 82.0);
                head.x += 0.16 * smooth_noise(self.time * 1.0, 83.0) + 0.05;
            }
        }
        head.x = head.x.clamp(-0.65 - self.lie, 0.6);
        self.ball_head(now, body.pitch, head)
    }
}

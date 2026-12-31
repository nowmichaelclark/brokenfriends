//! A bear with no limbs rolls head over seat, like an egg. The way over the
//! ground turns it. When it gets slow, it swings up on its seat like a toy
//! that can't fall over, and it looks around for its limbs.

use super::*;

/// How much a bear that is slow still rolls on to come upright, in seconds.
const RUNS_OUT_S: f32 = 0.22;
/// How long it then sits and looks around, in seconds.
const SITS_S: f32 = 2.6;

#[derive(Clone, Copy, Debug)]
pub(super) struct Ball {
    /// How far the body is around, in radians: 0 is the bear on its belly.
    pub angle: f32,
    /// 1 for a ball, 0 for a bear that lies.
    pub weight: f32,
    /// The swing of the egg to the side, in radians.
    pub sway: f32,
    /// 1 while the bear looks for its limbs.
    pub looks: f32,
    looks_for: f32,
    speed: f32,
    rolled: bool,
    /// The bear is in the water.
    wet: bool,
    settle: SecondOrder<f32>,
}

impl Default for Ball {
    fn default() -> Ball {
        Ball {
            angle: 0.0,
            weight: 0.0,
            sway: 0.0,
            looks: 0.0,
            looks_for: 100.0,
            speed: 0.0,
            rolled: false,
            wet: false,
            settle: SecondOrder::new(0.95, 0.30, 0.0, 0.0),
        }
    }
}

impl Ball {
    /// One step. `rolls` tells that the movement rolls the bear, `way` is how
    /// far it came ahead on the ground, in metres, and `lie` how far the body
    /// tips forward when the bear lies on its belly. A bear that `creeps`
    /// does not sit.
    fn step(&mut self, dt: f32, rolls: bool, creeps: bool, way: Option<f32>, lie: f32, f: &Flow) {
        if rolls {
            // The long side comes over slowly, and the short one quickly.
            let round = f.ball_radius + f.ball_length * (lie + self.angle).cos().abs();
            let turn = way.map_or(self.speed * dt, |way| way / round.max(0.02));
            self.angle += turn * self.weight.max(0.1);
            self.speed = turn / dt;
            if self.angle.abs() > TAU {
                self.angle -= TAU * self.angle.signum();
            }
            self.looks_for = 0.0;
        } else {
            if self.rolled {
                // On to the next time that the bear is upright, or back.
                let goal = ((self.angle + lie + self.speed * RUNS_OUT_S) / TAU).round() * TAU;
                self.angle -= goal;
                self.settle.reset(self.angle);
                self.settle.kick(self.speed);
            }
            self.looks_for += dt;
            if creeps && self.looks_for > 0.15 {
                self.looks_for = self.looks_for.max(SITS_S);
            }
            // It sits like a toy that can't fall over, and then it goes down
            // on its belly.
            let sits = self.looks_for < SITS_S;
            // Water slows it down and never turns it faster.
            let (often, damping) = match (self.wet, sits) {
                (true, _) => (0.75, 0.6),
                (_, true) => (1.15, 0.20),
                _ => (1.5, 0.62),
            };
            self.settle.tune(often, damping, 0.0);
            self.angle = self.settle.update(dt, if sits { -lie } else { 0.0 });
            self.speed = self.settle.speed();
        }
        self.rolled = rolls;
        let swings = 0.12 * self.speed.abs() + 1.6 * self.angle.abs();
        let sits = self.looks_for < SITS_S;
        let to = if rolls || sits { 1.0 } else { smooth(swings) };
        self.weight += (to - self.weight) * blend(if to > self.weight { 15.0 } else { 5.0 }, dt);
        if self.weight < 1e-3 {
            self.weight = 0.0;
            self.angle = 0.0;
            self.settle.reset(0.0);
        }
        // An egg does not roll straight.
        self.sway = 0.24 * self.weight * (0.5 * (lie + self.angle)).sin();
    }
}

impl Ball {
    /// The soft body gives as it comes over its long side: how much shorter
    /// it is. `lie` as in `step`.
    pub fn squash(&self, lie: f32) -> f32 {
        let fast = (self.speed.abs() / 12.0).min(1.0) * self.weight;
        fast * 0.13 * ((lie + self.angle).cos().powi(2) - 0.35)
    }
}

impl BearAnim {
    /// Rolls a bear that has no limbs.
    pub(super) fn roll_ball(&mut self, now: &Now, lie: f32) {
        let v = &now.view;
        let rolls = v.state == MoveState::Ball && now.mode_ground;
        // The way along the ground, up and down too. In the air there is no
        // ground, so the ball keeps its turn.
        let v_m = now.velocity_m;
        let way = if self.air_time == 0.0 {
            Some(Vec2::new(v_m.z, v_m.y).length().copysign(v_m.z) * now.dt)
        } else {
            None
        };
        // A bear that moves on, swims or has a limb again does not sit.
        let creeps = now.speed > 0.08 && v.wish.length() > 0.1
            || !now.mode_ground
            || self.gait != Gait::Wriggle;
        self.ball.wet = self.swim.weight() > 0.0;
        self.ball.step(now.dt, rolls, creeps, way, lie, &self.flow);
        // It looks as soon as it is slow, and for a while after it stopped.
        let slow = 1.0 - smooth((now.speed - 0.7) / 0.5);
        let looks = if v.limb_near.is_some() && self.gait == Gait::Wriggle && now.mode_ground {
            slow * (1.0 - smooth((self.ball.looks_for - SITS_S - 0.4) / 0.6))
        } else {
            0.0
        };
        self.ball.looks += (looks - self.ball.looks) * blend(9.0, now.dt);
    }

    /// The head of a bear that rolls or looks for its limbs, over `head`.
    pub(super) fn ball_head(&self, now: &Now, pitch: f32, head: Vec3) -> Vec3 {
        let b = &self.ball;
        // `pitch` is the lean of the body without the roll.
        // The chin is on the chest as it rolls.
        let head = head.lerp(Vec3::new(0.55, 0.0, 0.0), b.weight * (1.0 - 0.8 * b.looks));
        let Some(limb) = now.view.limb_near.filter(|_| b.looks > 0.01) else {
            return head;
        };
        // To the limb, and a little past it on both sides: is that one mine?
        let to = now.to_model * (limb - now.origin);
        let yaw = to.x.atan2(to.z).clamp(-1.1, 1.1);
        let round = (TAU * 0.62 * b.looks_for).sin();
        let search = 0.85 * round * (1.0 - smooth((b.looks_for - 1.3) / 0.5));
        // The head takes back a part of the swing of the body.
        let level = -0.6 * (pitch + b.angle);
        let at = Vec3::new(level.clamp(-1.2, 0.4) + 0.12, yaw + search, 0.22 * search);
        head.lerp(at, b.looks)
    }
}

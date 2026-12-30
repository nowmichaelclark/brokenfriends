//! The life in a bear that does nothing: it breathes, moves its weight from
//! one foot to the other, takes a small step, looks around, and now and then
//! it does something with its paws. All of it goes away at once when the bear
//! moves, and nothing here waits for anything.

use super::*;

/// Something that a bear does when it stands around.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fidget {
    /// It holds a paw up and looks at it.
    LookAtPaw,
    /// It scratches its ear.
    ScratchEar,
    /// It rubs its belly.
    RubBelly,
    /// It stretches both arms up.
    Stretch,
    /// It rocks on its feet.
    Rock,
    /// It shakes itself.
    Shake,
}

/// The state of a bear that does nothing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rest {
    /// 1 when the bear is still and has calmed down.
    pub calm: f32,
    /// How long it has been calm, in seconds.
    time: f32,
    /// How hard it worked (0 to 1). It breathes faster after a run.
    pub effort: f32,
    breath: f32,
    /// The side that carries the weight, from -1 to 1 (left).
    weight: SecondOrder<f32>,
    weight_goal: f32,
    weight_left: f32,
    /// How far each foot stands from its place, in model space.
    pub stance: [Vec2; 2],
    /// Where the bear looks (up, left), and where the look goes.
    look: SecondOrder<Vec2>,
    glance: Vec2,
    glance_left: f32,
    count: u32,
    /// What the bear does with itself, how long it does it and with which paw.
    fidget: Option<(Fidget, usize)>,
    fidget_time: f32,
    fidget_left: f32,
}

impl Default for Rest {
    fn default() -> Rest {
        Rest {
            calm: 0.0,
            time: 0.0,
            effort: 0.0,
            breath: 0.0,
            weight: SecondOrder::new(0.85, 0.85, 0.0, 0.0),
            weight_goal: 0.0,
            weight_left: 1.2,
            stance: [Vec2::ZERO; 2],
            look: SecondOrder::new(1.6, 0.8, 0.0, Vec2::ZERO),
            glance: Vec2::ZERO,
            glance_left: 1.0,
            count: 0,
            fidget: None,
            fidget_time: 0.0,
            fidget_left: 5.0,
        }
    }
}

/// What the life of a still bear adds to its pose in one step.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Life {
    /// The shift of the body to the left, in metres.
    pub shift: f32,
    /// The breath, as a squash of the body.
    pub breath: f32,
    /// The pitch, the roll and the turn of the body.
    pub pitch: f32,
    pub roll: f32,
    pub turn: f32,
    /// The head: pitch, turn and roll.
    pub head: Vec3,
    /// For each arm: a pose (ahead, out, length) and how much of it.
    pub arms: [(Vec3, f32); 2],
}

impl BearAnim {
    /// Moves the life of the bear one step.
    pub(super) fn live(&mut self, dt: f32, now: &Now) -> Life {
        let works = match now.mode {
            AnimMode::Climb { .. } => 0.12 * (now.velocity.length() / 0.7).min(1.5),
            AnimMode::Swim(_) => 0.08 * now.speed.min(1.5),
            _ => 0.10 * smooth((now.speed - 1.6) / 1.5),
        };
        let r = &mut self.rest;
        r.effort =
            (r.effort + (works - if works > 0.01 { 0.0 } else { 0.16 }) * dt).clamp(0.0, 1.0);
        let still = self.grounded && self.moving < 0.1 && self.balance < 0.2;
        r.calm += (f32::from(still) - r.calm) * blend(if still { 1.8 } else { 9.0 }, dt);
        r.time = if still { r.time + dt } else { 0.0 };
        let calm = r.calm;
        let stands = calm * (1.0 - self.lie);
        let pick = |count: u32, seed: f32| smooth_noise(count as f32, seed);

        // The breath. It goes in faster than it comes out.
        r.breath = (r.breath + dt * (0.30 + 0.85 * r.effort)).fract();
        let air = {
            let t = r.breath;
            let t = if t < 0.4 {
                t / 0.8
            } else {
                0.5 + (t - 0.4) / 1.2
            };
            0.5 - 0.5 * (TAU * t).cos()
        };
        let deep = calm * (0.022 + 0.022 * r.effort);
        let mut life = Life {
            breath: -deep * (air - 0.4),
            pitch: stands * r.effort * (0.12 - 0.07 * air) - 0.5 * deep * air
                + stands * 0.085 * smooth_noise(self.time * 0.42, 84.0),
            ..Life::default()
        };

        // The weight goes to one foot, and the other one moves a little.
        r.weight_left -= dt * calm;
        if r.weight_left <= 0.0 {
            r.count += 1;
            r.weight_left = 2.4 + 1.2 * pick(r.count, 1.0);
            let side = if r.weight_goal > 0.0 { -1.0 } else { 1.0 };
            r.weight_goal = side * (0.7 + 0.3 * pick(r.count, 2.0));
            let free = usize::from(side > 0.0);
            r.stance[free] = Vec2::new(
                SIDE[free] * (0.007 + 0.010 * pick(r.count, 3.0)),
                0.034 * pick(r.count, 4.0),
            );
        }
        if calm < 0.05 {
            r.stance = [Vec2::ZERO; 2];
            r.weight_left = r.weight_left.max(1.1);
            // The first small thing comes soon after a stop.
            r.fidget_left = r.fidget_left.min(0.9);
        }
        let weight = r.weight.update(dt, r.weight_goal * stands);
        life.shift = self.flow.weight_shift * weight;
        life.roll = -0.075 * weight;
        life.turn = 0.13 * weight;

        // The bear looks around. The body follows the head a little.
        r.glance_left -= dt;
        if r.glance_left <= 0.0 {
            r.count += 1;
            r.glance_left = 1.7 + 1.1 * pick(r.count, 5.0);
            // Each third look goes back to the way ahead.
            r.glance = if r.count.is_multiple_of(3) {
                Vec2::new(0.08 * pick(r.count, 6.0), 0.12 * pick(r.count, 7.0))
            } else {
                Vec2::new(0.26 * pick(r.count, 8.0) - 0.04, 0.95 * pick(r.count, 9.0))
            };
            if calm > 0.5 && pick(r.count, 10.0) > 0.0 {
                // An ear moves on its own.
                let ear = usize::from(pick(r.count, 11.0) > 0.0);
                self.ears[ear].kick(Vec2::new(5.0, 3.0));
            }
        }
        let look = r.look.update(dt, r.glance) * calm;
        life.head = Vec3::new(
            -look.x + 1.2 * deep * air,
            look.y,
            0.24 * look.y + 0.05 * weight,
        );
        life.turn += 0.22 * look.y * (1.0 - self.lie);

        self.fidget(dt, now, stands, &mut life);
        life
    }

    /// Now and then, a bear that waits does something with its paws.
    fn fidget(&mut self, dt: f32, now: &Now, stands: f32, life: &mut Life) {
        let r = &mut self.rest;
        let pick = |count: u32, seed: f32| 0.5 + 0.5 * smooth_noise(count as f32, seed);
        let Some((what, arm)) = r.fidget else {
            if stands < 0.9 || r.time < 2.2 {
                return;
            }
            r.fidget_left -= dt;
            if r.fidget_left > 0.0 {
                return;
            }
            r.count += 1;
            r.fidget_left = 2.6 + 4.0 * pick(r.count, 20.0);
            r.fidget_time = 0.0;
            // The paw that does it: one that the bear has.
            let arm = usize::from(pick(r.count, 21.0) > 0.5);
            let arm = if now.limbs.has(arm) { arm } else { 1 - arm };
            let all = [
                Fidget::LookAtPaw,
                Fidget::RubBelly,
                Fidget::Rock,
                Fidget::ScratchEar,
                Fidget::Shake,
                Fidget::Stretch,
            ];
            let n = (pick(r.count, 22.0) * all.len() as f32) as usize;
            let what = all[n.min(all.len() - 1)];
            let what = if now.limbs.has(arm) {
                what
            } else {
                Fidget::Shake
            };
            r.fidget = Some((what, arm));
            return;
        };
        r.fidget_time += dt;
        let t = r.fidget_time;
        let long = match what {
            Fidget::LookAtPaw => 2.3,
            Fidget::ScratchEar => 1.7,
            Fidget::RubBelly => 2.0,
            Fidget::Stretch => 2.2,
            Fidget::Rock => 1.8,
            Fidget::Shake => 0.75,
        };
        if t >= long || stands < 0.05 {
            r.fidget = None;
            return;
        }
        let k = smooth(t / 0.35) * smooth((long - t) / 0.35) * stands;
        let side = SIDE[arm];
        let wave = |hz: f32| (TAU * hz * t).sin();
        // The eyes go to what the paws do.
        let mut look = |goal: Vec3| life.head = life.head.lerp(goal, k);
        match what {
            Fidget::LookAtPaw => {
                let turn = 0.25 * wave(0.8);
                life.arms[arm] = (Vec3::new(1.35 + 0.1 * turn, -0.10 + turn, 0.80), k);
                look(Vec3::new(0.18, 0.40 * side, 0.20 * side * wave(0.45)));
            }
            Fidget::ScratchEar => {
                let up = Vec3::new(0.10, 2.50 + 0.16 * wave(5.5), 0.85);
                life.arms[arm] = (up, k);
                look(Vec3::new(0.12, -0.15 * side, -0.32 * side));
                life.roll += 0.05 * side * k;
            }
            Fidget::RubBelly => {
                let circle = Vec3::new(
                    0.80 + 0.14 * wave(1.3),
                    -0.42 + 0.16 * (TAU * 1.3 * t).cos(),
                    0.80,
                );
                life.arms[arm] = (circle, k);
                look(Vec3::new(0.35, 0.10 * side, 0.0));
            }
            Fidget::Stretch => {
                for i in 0..2 {
                    let sway = 0.10 * wave(0.5) * SIDE[i];
                    life.arms[i] = (Vec3::new(0.15, 2.65 + sway, 1.05), k);
                }
                look(Vec3::new(-0.35, 0.0, 0.10 * wave(0.5)));
                life.pitch -= 0.13 * k;
                life.breath -= 0.05 * k;
            }
            Fidget::Rock => {
                life.pitch += 0.10 * k * wave(1.1);
                for i in 0..2 {
                    life.arms[i] = (Vec3::new(-0.25, -0.05, 0.95), 0.8 * k);
                }
            }
            Fidget::Shake => {
                life.roll += 0.10 * k * wave(6.0);
                life.turn += 0.16 * k * wave(6.0);
                look(Vec3::new(0.05, -0.30 * wave(6.0), 0.12 * wave(6.0)));
            }
        }
    }
}

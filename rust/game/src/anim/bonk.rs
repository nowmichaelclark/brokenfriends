//! The bear hits a wall. It is a stuffed toy, so this is funny and does not
//! look like pain: the part that hits is squashed, the head snaps back and
//! wobbles, the arms fly up, the feet stagger, and the bear shakes its head.
//! In a slam it is flat on the wall for a moment (`MoveView::flat`), and then
//! it is a ragdoll (`tumble.rs`). A bear that lost a limb looks at the place
//! where the limb was.
//!
//! Nothing here holds the bear. The movement gives the control back with
//! `MoveView::bonk`, and then the arms and the feet are free; only the head
//! wobbles on for a moment.

use super::*;

/// The part of the bear that hits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Hit {
    /// The face and the belly.
    #[default]
    Front,
    /// A shoulder.
    Side,
    Back,
    /// The top of the head: a roof.
    Top,
    /// The shins: something low, and the chest goes on over it.
    Low,
    /// The feet and the seat: a landing that was too hard.
    Ground,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Bonk {
    /// The time since the hit, in seconds.
    age: f32,
    /// How hard it was, from 0 to 1.
    hard: f32,
    hit: Hit,
    /// The way out of the wall, in model space.
    out: Vec3,
    /// How flat the bear is along that way.
    press: SecondOrder<f32>,
    /// 1 while the arms and the feet do what the hit makes them do.
    pub loose: f32,
    /// 1 when the bear is flat on the wall in a slam.
    flat: f32,
    /// Which cheek is on the wall, or which way the head goes first.
    cheek: f32,
    count: u32,
    /// The limbs of the last step, and the one that is just gone.
    had: Option<LimbSet>,
    lost: Option<usize>,
    lost_time: f32,
    /// How much the bear looks for it now.
    looks: f32,
}

impl Default for Bonk {
    fn default() -> Bonk {
        Bonk {
            age: 100.0,
            hard: 0.0,
            hit: Hit::Front,
            out: -Vec3::Z,
            press: SecondOrder::new(5.5, 0.38, 0.0, 0.0),
            loose: 0.0,
            flat: 0.0,
            cheek: 1.0,
            count: 0,
            had: None,
            lost: None,
            lost_time: 0.0,
            looks: 0.0,
        }
    }
}

/// How long a bear looks for a lost limb, in seconds.
const LOOKS_S: f32 = 1.9;

/// A value that goes up, stays and goes down again.
fn between(t: f32, from: f32, to: f32, soft: f32) -> f32 {
    smooth((t - from) / soft) * smooth((to - t) / soft)
}

impl Bonk {
    fn hit_of(out: Vec3, low: bool) -> Hit {
        if out.y < -0.6 {
            Hit::Top
        } else if out.y > 0.7 {
            Hit::Ground
        } else if out.z < -0.72 && low {
            Hit::Low
        } else if out.x.abs() > out.z.abs() {
            Hit::Side
        } else if out.z > 0.0 {
            Hit::Back
        } else {
            Hit::Front
        }
    }

    /// The squash along the way of the wall, in model space, and how far the
    /// body goes to the wall for it.
    pub fn flatten(&self) -> (Mat3, Vec3) {
        let k = self.press.value().clamp(-0.15, 0.48);
        let n = self.out;
        let along = Mat3::from_cols(n * n.x, n * n.y, n * n.z);
        let scale = Mat3::IDENTITY * (1.0 + 0.4 * k) + along * (-1.4 * k);
        // The belly goes to the wall. A landing has its own way down.
        let near = if self.hit == Hit::Ground { 0.0 } else { 0.055 };
        (scale, n * (-near * k.max(0.0) - 0.045 * self.flat))
    }

    /// The turn of the head that comes on top of its spring: it wobbles, and
    /// then the bear shakes it.
    pub fn head(&self) -> Quat {
        let t = self.age;
        let long = 0.5 + 0.6 * self.hard;
        if t > 1.5 * long || self.flat > 0.9 {
            return Quat::IDENTITY;
        }
        let dizzy = self.hard * between(t, 0.06, long, 0.22) * (1.0 - self.flat);
        let round = TAU * 1.9 * t;
        let shake = (0.35 + 0.65 * self.hard) * between(t, 0.55 * long, 1.4 * long, 0.12);
        let shakes = self.cheek * (TAU * 6.2 * t).sin();
        // The snap back: quick, and far.
        let snap = (0.35 + 0.65 * self.hard) * (1.0 - self.flat);
        let snap = snap * smooth((t - 0.03) / 0.07) * (-(t - 0.10).max(0.0) / 0.13).exp();
        let snap = match self.hit {
            Hit::Top => Vec2::ZERO,
            Hit::Low | Hit::Ground => Vec2::new(0.35, 0.0) * snap,
            _ => Vec2::new(self.out.z, -self.out.x) * (0.75 * snap),
        };
        Quat::from_rotation_y(0.42 * shake * shakes)
            * Quat::from_rotation_x(0.26 * dizzy * round.cos() + snap.x)
            * Quat::from_rotation_z(
                self.cheek * 0.42 * dizzy * round.sin() - 0.12 * shake * shakes + snap.y,
            )
    }

    /// How much the arms are busy with the hit: they do not reach for the
    /// wall (0 to 1).
    pub fn busy(&self) -> f32 {
        self.loose.max(self.flat)
    }

    /// How wide the feet stand, and how much they stagger (0 to 1).
    pub fn staggers(&self) -> f32 {
        self.loose * (0.35 + 0.65 * self.hard) * (1.0 - self.flat)
    }

    /// Over something low, the bear goes on with its chest first.
    pub fn trip_lean(&self) -> Vec2 {
        let low = f32::from(self.hit == Hit::Low) * self.loose;
        Vec2::new(0.85 * low * (0.4 + 0.6 * self.hard), 0.0)
    }
}

impl BearAnim {
    /// Looks for a hit or a lost limb in this step.
    pub(super) fn bonk(&mut self, now: &Now, ground: &mut dyn Ground) {
        let dt = now.dt;
        let v = &now.view;
        let out = (now.to_model * v.hit_normal).normalize_or(-Vec3::Z);
        let new = v.hit_age < self.bonk.age && v.hit_age < 0.1 && (v.bonk > 0.0 || v.flat);
        self.bonk.age = v.hit_age;
        if new {
            // Nothing at the height of the chest: the wall is low.
            let chest = now.origin + now.turn * (0.24 * Vec3::Y);
            let low = out.z < -0.7
                && ground
                    .cast(chest, chest - v.hit_normal * (2.0 * BODY_RADIUS))
                    .is_none();
            self.hit_a_wall(out, v.hit_power, low && !v.flat, v.flat);
        }
        let b = &mut self.bonk;
        // The arms and the feet are free as soon as the player has control.
        // A player that waits sees all of it.
        let waits = (1.0 - v.wish.length().min(1.0)) * (1.0 - smooth(b.age / (0.3 + 0.7 * b.hard)));
        let loose = if b.age < 0.05 {
            1.0
        } else {
            v.bonk.clamp(0.0, 1.0).sqrt().max(waits)
        };
        let rate = if loose > b.loose { 40.0 } else { 13.0 };
        b.loose += (loose - b.loose) * blend(rate, dt);

        let flat = f32::from(v.flat);
        b.flat += (flat - b.flat) * blend(if v.flat { 38.0 } else { 9.0 }, dt);
        b.press.update(dt, 0.55 * flat);

        // The bear sees that a limb is gone when it is on its feet again.
        if let Some(had) = b.had {
            if let Some(gone) = (0..4).find(|&i| had.has(i) && !now.limbs.has(i)) {
                b.lost = Some(gone);
                b.lost_time = 0.0;
            } else if b.lost.is_some_and(|i| now.limbs.has(i)) {
                b.lost = None;
            }
        }
        b.had = Some(now.limbs);
        let sees = b.lost.is_some() && now.mode_ground && self.grounded && self.rise < 0.12;
        if sees {
            b.lost_time += dt;
            if b.lost_time > LOOKS_S {
                b.lost = None;
            }
            let was = b.lost_time - dt;
            if was < 0.95 && b.lost_time >= 0.95 && self.moving < 0.3 {
                // "Oh!"
                self.give.kick(-0.5);
                self.squash.kick(-1.6);
                for ear in &mut self.ears {
                    ear.kick(Vec2::new(-7.0, 0.0));
                }
            }
        }
        let b = &mut self.bonk;
        let looks = f32::from(sees && b.lost.is_some()) * (1.0 - 0.7 * self.moving);
        b.looks += (looks - b.looks) * blend(9.0, dt);
    }

    /// The push of a hit goes into the springs of the whole bear.
    fn hit_a_wall(&mut self, out: Vec3, power: f32, low: bool, flat: bool) {
        // A light bonk shows too.
        let hard = 0.65 + 0.35 * power.clamp(0.0, 1.0);
        let b = &mut self.bonk;
        b.count += 1;
        b.hard = hard;
        b.out = out;
        b.hit = Bonk::hit_of(out, low);
        b.cheek = if out.x.abs() > 0.15 {
            -out.x.signum()
        } else if b.count.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let k = 0.35 + 0.65 * hard;
        b.press
            .kick(if b.hit == Hit::Ground { 8.0 } else { 19.0 } * k);
        let (hit, cheek) = (b.hit, b.cheek);
        // The body goes on into the wall, and the wall gives it back.
        if hit != Hit::Ground {
            self.hang.kick(out * (-0.45 * k));
        }
        let back = match hit {
            Hit::Low => 6.5,
            Hit::Top | Hit::Ground => 0.0,
            _ => 9.0,
        };
        let back = if hit == Hit::Low { -back } else { back };
        self.tilt.kick(Vec2::new(out.z, -out.x) * (back * k));
        // The head is late: it goes to the wall first, and then it snaps back.
        self.head.kick(Vec3::new(
            -out.z * 7.0 * k,
            cheek * 4.0 * k,
            out.x * 7.0 * k,
        ));
        for (i, ear) in self.ears.iter_mut().enumerate() {
            ear.kick(Vec2::new(-out.z * 11.0, out.x * 9.0 - SIDE[i] * 4.0) * k);
        }
        match hit {
            Hit::Side => self.yaw_spring.kick(-out.x * 7.0 * k),
            Hit::Top => {
                self.give.kick(1.1 * k);
                self.head.kick(Vec3::new(7.0 * k, 0.0, 0.0));
            }
            Hit::Ground => {
                self.head.kick(Vec3::new(7.0 * k, 0.0, 0.0));
            }
            _ => self.give.kick(0.35 * k),
        }
        for arm in 0..2 {
            // The arms fly up, or behind the bear when its back hits.
            let up = match hit {
                // Out along the wall at once.
                _ if flat => Vec2::new(-14.0, 26.0),
                Hit::Back => Vec2::new(13.0, 8.0),
                Hit::Low => Vec2::new(15.0, 3.0),
                Hit::Top => Vec2::new(4.0, 14.0),
                Hit::Ground => Vec2::new(3.0, 3.0),
                _ => Vec2::new(9.0, 12.0),
            };
            self.limbs[arm].kick(up * k);
        }
    }

    /// What a hit or a lost limb does to the pose of a bear that is on its
    /// feet or in the air: on top of its life.
    pub(super) fn bonk_life(&self, life: &mut Life) {
        let b = &self.bonk;
        let t = b.age;
        let mut arm_to = |arm: usize, pose: Vec3, k: f32| {
            let (old, much) = life.arms[arm];
            let k = k.clamp(0.0, 1.0);
            let all = much + (1.0 - much) * k;
            if all > 1e-3 {
                life.arms[arm] = (old.lerp(pose, k / all.max(k)), all);
            }
        };
        let loose = b.loose * (0.3 + 0.7 * b.hard) * (1.0 - b.flat);
        if loose > 0.01 {
            let side = if b.out.x > 0.0 { 1 } else { 0 };
            for arm in 0..2 {
                let round = TAU * 2.6 * t + 2.4 * arm as f32;
                let star = 1.0 - smooth((t - 0.05) / 0.09);
                let pose = match b.hit {
                    Hit::Front => Vec3::new(1.15, 1.25, 1.05).lerp(
                        Vec3::new(0.9 + 0.95 * round.sin(), 1.35 + 0.4 * round.cos(), 1.05),
                        1.0 - star,
                    ),
                    Hit::Side if arm == side => {
                        Vec3::new(0.15, 2.3, 0.85).lerp(Vec3::new(0.2, 0.5, 1.0), 1.0 - star)
                    }
                    Hit::Side => Vec3::new(0.6 + 0.6 * round.sin(), 1.6 + 0.35 * round.cos(), 1.08),
                    Hit::Back => Vec3::new(1.9, 0.5, 1.1).lerp(
                        Vec3::new(1.0 + 0.8 * round.sin(), 0.9 + 0.3 * round.cos(), 1.05),
                        1.0 - star,
                    ),
                    // Both paws go to the sore head.
                    Hit::Top => Vec3::new(0.45, 2.45 + 0.08 * (TAU * 5.0 * t).sin(), 0.88),
                    // The arms fly out to the sides for the balance.
                    Hit::Ground => {
                        Vec3::new(0.35 + 0.5 * round.sin(), 1.45 + 0.3 * round.cos(), 1.05)
                    }
                    Hit::Low => Vec3::new(1.75 + 0.35 * round.sin(), 0.45, 1.1),
                };
                arm_to(arm, pose, 1.15 * loose);
            }
        }
        if b.flat > 0.01 {
            for arm in 0..2 {
                // A star on the wall. One arm is a little higher.
                let high = if SIDE[arm] == b.cheek { 2.15 } else { 1.75 };
                arm_to(arm, Vec3::new(0.35 * -b.out.z, high, 1.12), b.flat);
            }
            life.head = life.head.lerp(
                Vec3::new(-0.08, 0.95 * b.cheek * -b.out.z.signum(), 0.16 * b.cheek),
                b.flat,
            );
        }
        let Some(lost) = b.lost.filter(|_| b.looks > 0.01) else {
            return;
        };
        let t = b.lost_time;
        let side = SIDE[lost];
        let there = between(t, 0.0, 0.95, 0.16) * b.looks;
        let around = between(t, 0.98, LOOKS_S, 0.14) * b.looks;
        // It looks at the place, feels for the limb, and looks around for it.
        let place = if lost < 2 {
            Vec3::new(0.34, 0.95 * side, 0.12 * side)
        } else {
            Vec3::new(0.60, 0.40 * side, 0.10 * side)
        };
        life.head = life.head.lerp(place, there);
        let wave = (TAU * 0.95 * (t - 0.98)).sin();
        life.head = life
            .head
            .lerp(Vec3::new(-0.05, 0.85 * side * wave, 0.0), around);
        life.turn += 0.22 * side * wave * around;
        let pat = 0.10 * (TAU * 4.5 * t).sin();
        let feels = between(t, 0.22, 1.0, 0.14) * b.looks;
        let other = if lost < 2 { 1 - lost } else { lost - 2 };
        let to = if lost < 2 {
            Vec3::new(1.40 + pat, -0.95, 0.95)
        } else {
            Vec3::new(0.25 + pat, 0.05, 1.05)
        };
        let mut arm_to = |arm: usize, pose: Vec3, k: f32| {
            let (old, much) = life.arms[arm];
            let all = much + (1.0 - much) * k;
            if all > 1e-3 {
                life.arms[arm] = (old.lerp(pose, k / all.max(k)), all);
            }
        };
        arm_to(other, to, feels);
        for arm in 0..2 {
            // "Where is it?"
            arm_to(arm, Vec3::new(0.75, 1.15, 1.0), 0.8 * around);
        }
    }

    /// The legs of a bear that is flat on a wall.
    pub(super) fn slam_leg(&self, leg: usize, goal: (Vec2, f32)) -> (Vec2, f32) {
        let b = &self.bonk;
        let high = if SIDE[leg] == b.cheek { 0.60 } else { 0.95 };
        let wide = Vec2::new(0.15 * -b.out.z, high);
        (goal.0.lerp(wide, b.flat), goal.1 + (1.08 - goal.1) * b.flat)
    }

    /// The lean of the body with the hit: (pitch, roll).
    pub(super) fn slam_lean(&self, lean: Vec2) -> Vec2 {
        let b = &self.bonk;
        (lean + b.trip_lean()).lerp(Vec2::new(0.0, 0.10 * b.cheek), b.flat)
    }
}

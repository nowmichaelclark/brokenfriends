//! A bear that slides on its seat down a slope, and a bear that rolls over
//! its head. In both, no foot holds a place on the ground: springs move all
//! limbs, and the ground carries the body.

use super::arms::over_head;
use super::*;
use crate::flow::MoveState;

/// A bear dives head first only into water of this depth, in metres.
const DIVE_DEPTH: f32 = 0.45;
/// The neck, from the joint of the body, and how thick the bear is there.
const NECK_M: f32 = 0.17;
const NECK_ROUND_M: f32 = 0.022;

/// A somersault. The turn belongs to the animation: it always ends, also when
/// the bear jumps out of the roll or falls off an edge in the middle of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Somersault {
    /// How far the body is around, in radians, from 0 to a full turn. A new
    /// roll in the middle of an old one starts below 0.
    pub angle: f32,
    /// How fast it turns, in radians for each second.
    pub speed: f32,
    /// 1 when the bear is a ball, 0 when it is not.
    pub ball: f32,
    /// The shoulder that goes down first (1 is left, -1 is right).
    pub side: f32,
    /// What was left of the last roll at the start of this one.
    from: f32,
    part: f32,
    active: bool,
}

impl Default for Somersault {
    fn default() -> Somersault {
        Somersault {
            angle: 0.0,
            speed: 0.0,
            ball: 0.0,
            side: 1.0,
            from: 0.0,
            part: 0.0,
            active: false,
        }
    }
}

impl Somersault {
    /// Moves the roll one step. `part` is how far the movement is through its
    /// roll, or `None` when it does not roll (any more).
    pub fn update(&mut self, dt: f32, part: Option<f32>, side: f32) {
        let last = self.angle;
        if let Some(part) = part {
            if !self.active || part < self.part - 0.3 {
                self.side = side;
                // The end of an old roll goes on into the new one.
                self.from = if self.angle > PI {
                    self.angle - TAU
                } else {
                    self.angle
                };
                self.angle = self.from;
            }
            self.part = part;
            // Quick at the start and in the middle, slower onto the feet.
            let turned = TAU * (0.45 * part + 0.55 * smooth(part));
            let rest = self.from * (1.0 - smooth(part / 0.6));
            self.angle = (turned + rest).max(self.angle.min(turned));
            self.speed = (self.angle - last).max(0.0) / dt;
        } else if self.angle != 0.0 {
            // The movement went on: the turn ends by itself.
            self.angle += self.speed.max(16.0) * dt;
        }
        self.active = part.is_some();
        if self.angle >= TAU - 1e-3 || (part.is_none() && self.angle.abs() < 1e-3) {
            self.angle = 0.0;
            self.from = 0.0;
        }
        let ball = if self.angle == 0.0 {
            0.0
        } else {
            smooth(self.angle.max(0.0) / 0.8) * smooth((TAU - self.angle) / 1.1)
        };
        // Quick, but never a jump.
        self.ball += (ball - self.ball) * blend(30.0, dt);
        if self.ball < 1e-3 {
            self.ball = 0.0;
        }
    }

    /// The bear is so far over that its feet can not carry it.
    pub fn is_over(&self) -> bool {
        self.angle > 0.0 && self.angle < TAU - 0.30
    }
}

impl BearAnim {
    /// How high the ground is in the model of a bear that slides: the round
    /// end of its collision shape does not lie on a slope.
    pub(super) fn seat_ground(now: &Now) -> f32 {
        (SWIM_MIDDLE_M - BODY_RADIUS) * (1.0 - now.view.normal.y.clamp(0.0, 1.0))
    }

    /// The height of the hips of a bear that slides, over the origin of the
    /// model. The bear lies on the slope, and the round end of its collision
    /// shape stands off it.
    pub(super) fn seat_height(&self, now: &Now) -> f32 {
        let off = Self::seat_ground(now);
        // Bumps come through, more at speed.
        let bumps = 0.005 * (now.velocity.length() / 4.0).min(1.5);
        self.flow.seat_height + off + bumps * smooth_noise(self.time * 9.0, 70.0)
    }

    /// The lean of a bear on its seat: back against the speed, over to the
    /// side of a turn, and small in a tuck.
    pub(super) fn seat_lean(&self, now: &Now) -> Vec2 {
        let v = &now.view;
        let speed = (now.velocity.length() / 4.0).min(1.5);
        let back = if v.tuck {
            0.30
        } else {
            // On a steep face it nearly lies on its back.
            let steep = v.normal.y.clamp(0.0, 1.0).acos() - 0.65;
            -0.30 - 0.10 * speed - 0.18 * v.brake - 1.45 * steep.max(0.0)
        };
        let shake = 0.07 * speed * smooth_noise(self.time * 7.0, 71.0);
        // It looks for its balance, back and forth.
        let shake = shake + 0.10 * smooth_noise(self.time * 1.1, 79.0) * f32::from(!v.tuck);
        let turn = self.seat_turn(now);
        // A steep face throws it from one side to the other.
        let face = (0.8 - v.normal.y).clamp(0.0, 0.4);
        let sway = (0.06 + 0.5 * face) * speed * smooth_noise(self.time * 2.3, 72.0)
            + 0.16 * smooth_noise(self.time * 0.9, 78.0);
        Vec2::new(back + shake, -0.42 * turn + sway)
    }

    /// How hard the bear steers its slide: 1 is full left, -1 is full right.
    pub(super) fn seat_turn(&self, now: &Now) -> f32 {
        let wish = now.to_model * Vec3::new(now.view.wish.x, 0.0, now.view.wish.y);
        (0.6 * wish.x + 0.25 * self.turn_rate).clamp(-1.0, 1.0)
    }

    /// The arms of a bear that slides: out for the balance, one paw on the
    /// ground in a turn, both behind to brake, around the knees in a tuck.
    pub(super) fn seat_arm(&self, arm: usize, now: &Now, body: &BodyNow) -> (Vec2, f32) {
        let side = SIDE[arm];
        let v = &now.view;
        let speed = (now.velocity.length() / 4.0).min(1.5);
        let noise = |rate: f32, seed: f32| smooth_noise(self.time * rate, seed + 9.0 * arm as f32);
        if self.lie > 0.5 {
            // On its belly, with the arms ahead like a penguin's beak.
            let spread = 0.35 + 0.9 * v.brake + 0.1 * noise(3.0, 73.0);
            return (over_head(Vec2::new(PI - 0.5 - 0.5 * v.brake, spread)), 1.0);
        }
        if v.tuck {
            return (Vec2::new(1.25 + body.pitch, -0.10), 0.85);
        }
        // Up and out: the bear enjoys it.
        let mut a = Vec2::new(
            0.45 + 0.35 * noise(2.1, 74.0) * speed,
            1.05 + 0.25 * speed + 0.30 * noise(2.7, 75.0),
        );
        let mut length = 1.0;
        // The paw on the inner side drags on the ground. On a straight way,
        // now one paw and then the other one touches it.
        let touch = smooth(1.8 * side * smooth_noise(self.time * 0.8, 80.0) - 0.25);
        let inner = (side * self.seat_turn(now)).max(0.8 * touch);
        a = a.lerp(Vec2::new(-0.45, 0.70), smooth(inner));
        a.y += 0.35 * (-side * self.seat_turn(now)).max(0.0);
        // Both paws push into the ground behind the hips.
        let k = smooth(v.brake * 1.5);
        // A bear that lies on its back on a steep face has the ground right
        // behind it: its arms go out to the sides and take turns to grab.
        let flat = (-body.pitch / 0.85).clamp(0.0, 1.0);
        // The faster it goes, the faster they try.
        let grab = 1.5 * noise(2.4 + 0.8 * speed, 85.0);
        let behind = Vec2::new(-0.85, 0.42).lerp(Vec2::new(0.25, 1.25), flat)
            + Vec2::new(0.65 * grab.max(0.0), 0.45 * grab) * (0.35 + 0.65 * flat);
        a = a.lerp(behind - Vec2::new(0.8 * body.pitch, 0.0), k);
        a.x += 0.05 * k * noise(8.0, 76.0);
        length += 0.10 * k.max(inner) * (1.0 - flat);
        a.x += 0.8 * body.pitch;
        a.y -= 0.5 * side * body.roll;
        (a, length)
    }

    /// The legs of a bear that slides: ahead, on the heels.
    pub(super) fn seat_leg(&self, leg: usize, now: &Now, body: &BodyNow) -> (Vec2, f32) {
        let side = SIDE[2 + leg];
        let v = &now.view;
        let speed = (now.velocity.length() / 4.0).min(1.5);
        let bump = smooth_noise(self.time * 8.0, 77.0 + 5.0 * leg as f32) * speed;
        if v.tuck {
            return (Vec2::new(2.05, 0.05), 0.68);
        }
        let turn = side * self.seat_turn(now);
        // A leg comes up now and then, and its heel finds the ground again.
        let kick = smooth(2.2 * smooth_noise(self.time * 1.3, 81.0 + 6.0 * leg as f32) - 0.6);
        let ahead = 1.42 + 0.16 * bump + 0.34 * kick * (1.0 - v.brake) - 0.17 * v.brake;
        let out = 0.22 + 0.25 * v.brake + 0.25 * turn.max(0.0);
        let length = 0.94 + 0.05 * bump + 0.12 * v.brake;
        // On its back on a steep face, it kicks with bent legs.
        let flat = smooth((-body.pitch - 0.45) / 0.5);
        let rate = 2.4 + 0.8 * speed;
        let pedal = 1.4 * smooth_noise(self.time * rate, 86.0 + 5.0 * leg as f32);
        let ahead = ahead + flat * (0.50 + 0.45 * pedal);
        let (out, length) = (out + 0.12 * flat, length - flat * (0.16 + 0.10 * pedal));
        (Vec2::new(ahead + body.pitch, out), length)
    }

    /// The limbs in a roll: the paws reach for the ground, then the bear is a
    /// ball, and then the feet come out below it.
    pub(super) fn ball_arm(&self, arm: usize) -> (Vec2, f32) {
        let t = self.roll.angle / TAU;
        let first = SIDE[arm] == self.roll.side;
        let reach = Vec2::new(if first { 2.0 } else { 1.7 }, 0.15);
        let hug = Vec2::new(1.0, -0.05);
        let open = Vec2::new(0.9, 0.75);
        let a = reach.lerp(hug, smooth((t - 0.10) / 0.18));
        // The elbows bend while the bear lies on its arms.
        let bent = smooth(t / 0.15) * smooth((0.75 - t) / 0.3);
        (a.lerp(open, smooth((t - 0.72) / 0.2)), 0.95 - 0.28 * bent)
    }

    pub(super) fn ball_leg(&self, leg: usize) -> (Vec2, f32) {
        let t = self.roll.angle / TAU;
        let first = SIDE[2 + leg] == self.roll.side;
        // The last push off the ground, the tuck, and the reach for it.
        let push = (Vec2::new(if first { 0.1 } else { -0.35 }, 0.08), 1.0);
        let tuck = (Vec2::new(1.75, 0.08), 0.68);
        // One foot takes the ground, and the other one is still tucked in.
        let out = if first {
            (Vec2::new(0.25, 0.10), 0.98)
        } else {
            (Vec2::new(0.95, 0.10), 0.78)
        };
        let mix =
            |a: (Vec2, f32), b: (Vec2, f32), k: f32| (a.0.lerp(b.0, k), a.1 + (b.1 - a.1) * k);
        let g = mix(push, tuck, smooth((t - 0.03) / 0.22));
        mix(g, out, smooth((t - 0.70) / 0.2))
    }

    /// Moves the body of a bear that rolls so that the ball lies on the
    /// ground (or turns around the middle of a bear in the air).
    pub(super) fn ball_place(&self, rig: &Rig, place: Vec3, turn: Quat, tip: f32) -> Vec3 {
        // The middle between the seat and the top of the head, from the hips.
        let middle = Vec3::new(0.0, self.flow.ball_middle, 0.0) - rig.hip_pivot;
        let now = place + rig.hip_pivot + turn * middle;
        let round = self.flow.ball_radius + self.flow.ball_length * tip.cos().abs();
        let high = round + (SWIM_MIDDLE_M + 0.02 - round).max(0.0) * self.air.weight;
        let goal = Vec3::new(0.0, high, 0.0);
        let place = place + (goal - now) * self.roll.ball.max(self.ball.weight);
        // The head of a bear that starts to roll does not go into the ground.
        let head = place + rig.hip_pivot + turn * (Vec3::Y * NECK_M - rig.hip_pivot);
        let low = (NECK_ROUND_M - head.y).max(0.0) * (8.0 * self.ball.weight).min(1.0);
        place + Vec3::Y * low
    }

    /// The velocity of a bear in the air that goes into deep water with some
    /// speed: it dives in head first. A slow bear goes in with its feet, and
    /// so does one that comes down on something in the water.
    pub(super) fn plunge(
        &self,
        view: &MoveView,
        in_air: bool,
        feet: Vec3,
        ground: &mut dyn Ground,
    ) -> Option<Vec3> {
        let v = view.velocity;
        if !in_air || !view.water.is_finite() || flat(v).length() < 1.5 {
            return None;
        }
        // The leap comes first, and the bear turns over near its top.
        let g = 18.0;
        let fall = view.water.max(0.0);
        let time = (v.y + (v.y * v.y + 2.0 * g * fall).sqrt()) / g;
        if v.y > 1.6 || time > 0.6 {
            return None;
        }
        let level = feet.y - fall;
        // The way down, and a bit more: the arms come first.
        let clear = [0.35, 0.7, 1.0, 1.25].iter().all(|k| {
            let at = feet + flat(v) * (time * k);
            let from = Vec3::new(at.x, feet.y.max(level) + 0.25, at.z);
            let to = Vec3::new(at.x, level - DIVE_DEPTH, at.z);
            ground.cast(from, to).is_none()
        });
        clear.then_some(v)
    }

    /// What carries the bear now: its seat, its rolled up body, or nothing.
    pub(super) fn slides(view: &MoveView, mode_ground: bool) -> bool {
        mode_ground && view.state == MoveState::Slide
    }
}

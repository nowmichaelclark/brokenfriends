//! "I can't go on": the bear climbs to an overhang or to an edge with no way
//! on (`MoveView::blocked`). It looks up at the rock, shakes its head and
//! looks back over its shoulder at the player. Only the head and the ears do
//! this, and it ends as soon as the climb goes on.

use super::*;

/// The times of the parts, in seconds: up at the rock, the shake, and the
/// look back. Then the bear looks up again.
const UP_S: f32 = 0.5;
const SHAKE_S: f32 = 1.35;
const BACK_S: f32 = 2.3;
const AGAIN_S: f32 = 3.4;

#[derive(Clone, Copy, Debug)]
pub(super) struct Blocked {
    /// How much of it shows, from 0 to 1.
    shows: f32,
    time: f32,
    /// The shoulder that it looks over.
    side: f32,
}

impl Default for Blocked {
    fn default() -> Blocked {
        Blocked {
            shows: 0.0,
            time: 0.0,
            side: 1.0,
        }
    }
}

/// Where the head looks after `t` seconds: pitch, turn and roll.
fn look_at(t: f32, side: f32) -> Vec3 {
    if !(UP_S..=BACK_S).contains(&t) {
        Vec3::new(-0.70, 0.18 * side, 0.10 * side)
    } else if t < SHAKE_S {
        let u = (t - UP_S) / (SHAKE_S - UP_S);
        let far = 0.75 * (PI * u).sin().sqrt();
        Vec3::new(-0.05, far * (TAU * 2.0 * u).sin() * side, 0.0)
    } else {
        Vec3::new(0.12, 1.15 * side, 0.16 * side)
    }
}

impl BearAnim {
    /// The goal of the head, with the look of a bear that can't go on.
    pub(super) fn blocked_look(&mut self, now: &Now, look: Vec3) -> Vec3 {
        let on = now.view.blocked && matches!(now.mode, AnimMode::Climb { .. });
        let b = &mut self.blocked;
        b.shows += (f32::from(on) - b.shows) * blend(if on { 9.0 } else { 14.0 }, now.dt);
        if !on && b.shows < 0.02 {
            if b.time > 0.0 {
                // The other shoulder at the next place.
                b.side = -b.side;
            }
            b.shows = 0.0;
            b.time = 0.0;
            return look;
        }
        let was = b.time;
        b.time += now.dt;
        if b.time > AGAIN_S {
            b.time = 0.0;
            b.side = -b.side;
        }
        let (time, shows, side) = (b.time, b.shows, b.side);
        if on && was < UP_S && time >= UP_S {
            // "Hmm": a small sag, and the ears hang.
            self.hang.kick(Vec3::new(0.0, -0.05, 0.0));
            for ear in &mut self.ears {
                ear.kick(Vec2::new(-5.0, 0.0));
            }
        }
        look.lerp(look_at(time, side), shows)
    }
}

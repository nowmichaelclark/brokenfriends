//! The camera of a bear on its rope (S-272), with no Godot types. It is a switch
//! of the dev menu ("camera"), and it is off at the start, because the look
//! belongs to the player (`game/systems/bear.md`).
//!
//! - **In a rappel** the camera goes beside the wall and up, so the wall below
//!   the feet and the ground show.
//! - **In a swing** it goes behind one end of the swing, the end that the player
//!   looks at most. It does not turn around with each swing.
//!
//! A turn of the look stops it, until the bear is off the rope.

use glam::{Vec2, Vec3};

/// What the camera must know of a bear that hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hang {
    /// The wall at the feet.
    pub wall: Option<Vec3>,
    pub velocity: Vec3,
}

/// The camera is this far to the side of a wall, in radians from straight out.
/// Nearer, only the wall shows. Farther, the wall is in its way.
const BESIDE: (f32, f32) = (0.85, 1.25);
/// It looks down a wall at least this steep, in radians.
const LOOKS_DOWN: f32 = 0.6;
/// A swing slower than this shows no way, in m/s.
const SWINGS_MS: f32 = 1.5;
/// The most that it turns in one second, in radians.
const TURN_S: f32 = 1.5;
/// How fast it follows, in 1/s.
const FOLLOWS: f32 = 2.2;

/// The turn and the lift that the camera adds to the look of the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RopeView {
    /// The extra yaw and pitch, in radians.
    pub turn: f32,
    pub lift: f32,
    speed: f32,
    /// The player turned the look on this rope.
    hands_off: bool,
}

fn wrapped(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// The nearest way from `now` to one of two yaws.
fn nearest(now: f32, a: f32, b: f32) -> f32 {
    let (a, b) = (wrapped(a - now), wrapped(b - now));
    if a.abs() <= b.abs() {
        a
    } else {
        b
    }
}

/// How far the camera at `yaw` (the way from the bear to the camera) must turn.
/// `None`: it stays.
fn turn_to(hang: &Hang, yaw: f32) -> Option<f32> {
    if let Some(n) = hang.wall {
        let flat = Vec2::new(n.x, n.z);
        if flat.length() < 0.2 {
            return None;
        }
        let out = flat.x.atan2(flat.y);
        let off = wrapped(yaw - out);
        return Some(off.abs().clamp(BESIDE.0, BESIDE.1).copysign(off) - off);
    }
    let v = Vec2::new(hang.velocity.x, hang.velocity.z);
    if v.length() < SWINGS_MS {
        return None;
    }
    let way = v.x.atan2(v.y);
    Some(nearest(yaw, way, way + std::f32::consts::PI))
}

impl RopeView {
    /// One step. `yaw` is where the camera is without this turn, and `pitch` is
    /// the look of the player. `None`: the bear is not on its rope, or the switch
    /// is off.
    pub fn step(&mut self, hang: Option<Hang>, yaw: f32, pitch: f32, dt: f32) {
        let Some(hang) = hang else {
            // The turn stays, so the picture does not swing back. The lift goes.
            self.hands_off = false;
            self.speed = 0.0;
            self.lift *= (-2.0 * dt).exp();
            return;
        };
        let (mut speed, mut lift) = (0.0, 0.0);
        if !self.hands_off {
            if let Some(turn) = turn_to(&hang, yaw + self.turn) {
                speed = (turn * FOLLOWS).clamp(-TURN_S, TURN_S);
            }
            if hang.wall.is_some() {
                lift = (LOOKS_DOWN - pitch).max(0.0);
            }
        }
        // It starts and stops softly.
        self.speed += (speed - self.speed) * (1.0 - (-6.0 * dt).exp());
        self.turn += self.speed * dt;
        self.lift += (lift - self.lift) * (1.0 - (-2.0 * dt).exp());
    }

    /// The player turns the look. It goes on from where the camera is: gives the
    /// yaw and the pitch that become a part of the look.
    pub fn take(&mut self) -> (f32, f32) {
        let part = (self.turn, self.lift);
        *self = RopeView {
            hands_off: true,
            ..RopeView::default()
        };
        part
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(view: &mut RopeView, seconds: f32, yaw: f32, hang: impl Fn(f32) -> Hang) -> f32 {
        let mut most = 0.0f32;
        for i in 0..(seconds / DT) as usize {
            let was = view.turn;
            view.step(Some(hang(i as f32 * DT)), yaw, 0.3, DT);
            most = most.max((view.turn - was).abs() / DT);
        }
        most
    }

    #[test]
    fn in_a_rappel_it_goes_beside_the_wall_and_looks_down() {
        let hang = Hang {
            wall: Some(Vec3::X),
            velocity: Vec3::NEG_Y,
        };
        for yaw in [-2.0, 0.0, 1.0, 3.0] {
            let mut view = RopeView::default();
            let fastest = run(&mut view, 5.0, yaw, |_| hang);
            assert!(fastest < 1.6, "{fastest}");
            // The side of the bear that is open, and not straight behind it.
            let at = yaw + view.turn;
            let out = Vec2::new(at.sin(), at.cos()).dot(Vec2::X);
            let good = BESIDE.1.cos() - 0.02..BESIDE.0.cos() + 0.02;
            assert!(good.contains(&out), "{out}");
            assert!((0.3 + view.lift - LOOKS_DOWN).abs() < 0.01);
        }
    }

    #[test]
    fn a_swing_to_and_fro_does_not_turn_it_around() {
        // A swing along x, and the player looks a little to its side.
        let mut view = RopeView::default();
        let swing = |t: f32| Hang {
            wall: None,
            velocity: Vec3::new(6.0 * (t * 1.8).cos(), 0.0, 0.3),
        };
        run(&mut view, 3.0, 1.0, swing);
        let early = view.turn;
        run(&mut view, 6.0, 1.0, swing);
        assert!((1.0 + view.turn).sin() > 0.98, "{}", view.turn);
        assert!((view.turn - early).abs() < 0.25);
    }

    #[test]
    fn a_turn_of_the_look_stops_it_until_the_next_rope() {
        let hang = Hang {
            wall: Some(Vec3::X),
            velocity: Vec3::ZERO,
        };
        let mut view = RopeView::default();
        run(&mut view, 1.0, 0.0, |_| hang);
        let (turn, lift) = view.take();
        assert!(turn.abs() > 0.05 && lift > 0.1);
        run(&mut view, 1.0, turn, |_| hang);
        assert_eq!((view.turn, view.lift), (0.0, 0.0));
        // Off the rope and on it again.
        view.step(None, turn, 0.3, DT);
        run(&mut view, 1.0, turn, |_| hang);
        assert!(view.lift > 0.1);
    }
}

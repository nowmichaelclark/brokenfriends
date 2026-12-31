//! The sign of the aim: a whole ring where the spike will hold, and a broken
//! ring where the rock is too far away. The bear throws where the sign says,
//! so a miss is a mistake of the player (`plan/rope.md`, "The sign").
//! Plain rules. `bear/rope_glue.rs` finds the place, and `rope_look.rs` draws
//! it.

use crate::climb::{Hit, Surface};
use glam::Vec3;

/// The sign is looked up again after this time in the air, in seconds.
pub const LOOK_AGAIN_S: f32 = 0.1;
/// The ground is nearer than this below the bear: it lands, and needs no broken
/// ring.
pub const LANDS_M: f32 = 2.5;
/// How far past its reach the bear looks for rock.
pub const TOO_FAR_M: f32 = 40.0;
/// The sign stays inside this part of the screen.
const EDGE: f32 = 0.84;

/// A bear in the air waits so long before it shows the sign, in seconds. Thus a
/// small hop shows nothing.
const WAIT_S: f32 = 0.2;
/// A bear that falls faster than this shows it at once, in m/s.
const FALLS_MS: f32 = 2.0;
/// The look is up to 0.1 s old, and a fall gets faster. The sign warns so many
/// m/s before the rope tears out of the paws.
pub const EARLY_MS: f32 = 2.0;
/// The time to fade in and to fade out, in seconds.
const FADE_IN_S: f32 = 0.1;
const FADE_OUT_S: f32 = 0.2;

/// What a throw does there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    /// The spike holds.
    Holds,
    /// The spike goes in, but it comes out after a while.
    ComesLoose,
    /// The spike holds, but the bear falls so fast that the rope tears out of
    /// its paws.
    TooFast,
    /// The rope does not get there.
    TooFar,
    /// The bear is on a wall and gets tired, and its spike is far below it.
    FarBelow,
}

/// The sign in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign {
    pub at: Vec3,
    pub normal: Vec3,
    pub says: Says,
    /// It lies on the rock. If not, it faces the camera, and it stays at the
    /// edge of the screen if its place is out of view.
    pub lies: bool,
}

/// The sign as the player sees it: it comes and goes softly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// The time in the air, in seconds.
    flies: f32,
    sign: Option<Sign>,
    /// 0 to 1.
    strength: f32,
}

/// The sign for a spike that is this far below a bear on a wall, in m. The
/// bear falls about two times as far.
const FAR_BELOW_M: f32 = 4.0;
/// It shows with less strength than this, and goes with more than `RESTED`.
const TIRED: f32 = 0.5;
const RESTED: f32 = 0.65;

/// Tells if a climber should see that its spike is far below. `shows`: the
/// sign is there now.
pub fn far_below(below: f32, stamina: f32, shows: bool) -> bool {
    below >= FAR_BELOW_M && stamina < if shows { RESTED } else { TIRED }
}

impl Shown {
    /// One step in the air. `up` is the speed up. `at_once`: the player throws,
    /// or the bear comes off its rope. Tells if the bear needs the sign now.
    pub fn flies(&mut self, up: f32, at_once: bool, dt: f32) -> bool {
        self.flies += dt;
        if at_once || up < -FALLS_MS {
            self.flies = self.flies.max(WAIT_S);
        }
        self.flies >= WAIT_S
    }

    /// The bear is not in the air, or it has no throw.
    pub fn lands(&mut self) {
        self.flies = 0.0;
    }

    /// One step of the look. `sign`: what a throw does now, or `None` for a
    /// sign that goes. `pressed`: the player waits for it, so it does not fade
    /// in.
    pub fn step(&mut self, sign: Option<Sign>, pressed: bool, dt: f32) {
        match sign {
            Some(_) => {
                self.sign = sign;
                let more = if pressed { 1.0 } else { dt / FADE_IN_S };
                self.strength = (self.strength + more).min(1.0);
            }
            None => {
                self.strength = (self.strength - dt / FADE_OUT_S).max(0.0);
                if self.strength == 0.0 {
                    self.sign = None;
                }
            }
        }
    }

    /// The sign, and how strong it is (0 to 1).
    pub fn now(&self) -> Option<(Sign, f32)> {
        self.sign.map(|sign| (sign, self.strength))
    }

    /// What the sign said, if the player had the time to see it.
    pub fn said(&self) -> Option<Says> {
        self.sign
            .filter(|_| self.strength >= 0.5)
            .map(|sign| sign.says)
    }
}

/// The way of a bear that flies, from now to the moment that the spike is at
/// its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// Where the bear is when the spike leaves its paw, and its velocity.
    pub from: Vec3,
    pub velocity: Vec3,
    /// The pull down, in m/s², and the fastest fall, in m/s.
    pub gravity: f32,
    pub fastest: f32,
    /// The length of the rope, and the speed of the spike.
    pub length: f32,
    pub speed: f32,
}

impl Flight {
    /// The same way, but `wait` seconds later.
    pub fn later(self, wait: f32) -> Flight {
        Flight {
            from: self.at(wait),
            velocity: self.velocity_at(wait),
            ..self
        }
    }

    fn at(&self, time: f32) -> Vec3 {
        // The fall gets faster only for this time.
        let faster = ((self.velocity.y + self.fastest) / self.gravity.max(0.1)).clamp(0.0, time);
        let less = self.gravity * faster * (time - 0.5 * faster);
        self.from + self.velocity * time - Vec3::Y * less
    }

    fn velocity_at(&self, time: f32) -> Vec3 {
        let y = (self.velocity.y - self.gravity * time).max(self.velocity.y.min(-self.fastest));
        Vec3::new(self.velocity.x, y, self.velocity.z)
    }

    /// The bear when the spike gets to this place: where it is, and its
    /// velocity.
    pub fn arrives(&self, place: Vec3) -> (Vec3, Vec3) {
        let time = place.distance(self.from) / self.speed.max(1.0);
        (self.at(time), self.velocity_at(time))
    }

    /// How fast the rope runs out of the paws when the spike holds at this
    /// place, in m/s.
    pub fn pull(&self, place: Vec3) -> f32 {
        let (body, velocity) = self.arrives(place);
        velocity.dot((body - place).normalize_or_zero()).max(0.0)
    }

    /// Tells if the rope still reaches this place when the spike gets there.
    pub fn reaches(&self, place: Vec3) -> bool {
        /// The bear steers a little in the air.
        const SPARE_M: f32 = 0.3;
        self.arrives(place).0.distance(place) <= self.length - SPARE_M
    }
}

/// The rock that the bear reaches in its flight. The rest is not there.
pub struct InReach<'a, S> {
    pub rock: &'a mut S,
    pub flight: Flight,
}

impl<S: Surface> Surface for InReach<'_, S> {
    fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
        self.rock
            .cast(from, to)
            .filter(|hit| self.flight.reaches(hit.point))
    }

    fn grip(&mut self, hit: &Hit) -> f32 {
        self.rock.grip(hit)
    }
}

/// Puts a place inside the screen. `local` is the place for the camera: x to
/// the right, y up, -z ahead. `half` is half of the width and of the height of
/// the picture at 1 m. The new place is near the camera, in front of all haze.
/// Also tells if the sign moved to the edge.
pub fn on_screen(local: Vec3, half: (f32, f32)) -> (Vec3, bool) {
    const NEAR_M: f32 = 0.2;
    /// So far ahead of the camera is the sign.
    const AHEAD_M: f32 = 2.0;
    let ahead = -local.z;
    let deep = ahead.max(NEAR_M);
    let (x, y) = (local.x / (deep * half.0), local.y / (deep * half.1));
    let out = x.abs().max(y.abs());
    if ahead > NEAR_M && out <= EDGE {
        return (local * (AHEAD_M / ahead), false);
    }
    // Behind the camera, the way to turn is still the same side.
    let (x, y) = if out < 1e-3 {
        (0.0, -EDGE)
    } else {
        let k = if ahead > NEAR_M {
            (EDGE / out).min(1.0)
        } else {
            EDGE / out
        };
        (x * k, y * k)
    };
    let place = Vec3::new(x * half.0 * AHEAD_M, y * half.1 * AHEAD_M, -AHEAD_M);
    (place, true)
}

/// A flat ring around Y: points, brightness (0 is the dark edge) and
/// triangles. `parts` is 1 for a whole ring with a dot in it.
pub fn ring(parts: usize) -> (Vec<Vec3>, Vec<f32>, Vec<i32>) {
    let gap = if parts > 1 { 0.42 } else { 0.0 };
    let (mut points, mut light, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
    let mut band = |inner: f32, outer: f32, bright: f32, wider: f32| {
        const STEPS: usize = 32;
        let steps = STEPS / parts;
        for part in 0..parts {
            let turn = std::f32::consts::TAU / parts as f32;
            let start = turn * (part as f32 + 0.5 * gap) - wider;
            let long = turn * (1.0 - gap) + 2.0 * wider;
            let first = points.len() as i32;
            for i in 0..=steps {
                let (sin, cos) = (start + long * i as f32 / steps as f32).sin_cos();
                points.push(Vec3::new(cos, 0.0, sin) * inner);
                points.push(Vec3::new(cos, 0.0, sin) * outer);
                light.extend([bright; 2]);
            }
            for i in 0..steps as i32 {
                let a = first + 2 * i;
                triangles.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
            }
        }
    };
    let wider = if parts > 1 { 0.12 } else { 0.0 };
    band(0.066, 0.110, 0.0, wider);
    if parts == 1 {
        band(0.0, 0.030, 0.0, 0.0);
    }
    band(0.076, 0.100, 1.0, 0.0);
    if parts == 1 {
        band(0.0, 0.020, 1.0, 0.0);
    }
    (points, light, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: (f32, f32) = (1.36, 0.77);

    const DT: f32 = 1.0 / 60.0;

    /// The most strength of the sign in a flight of `steps` steps that starts
    /// with the speed `up`, and the step at which half of it shows.
    fn flight(up: f32, steps: usize, press_at: usize) -> (f32, Option<usize>) {
        let sign = Sign {
            at: Vec3::Y,
            normal: Vec3::Y,
            says: Says::TooFar,
            lies: false,
        };
        let mut shown = Shown::default();
        let (mut most, mut half) = (0.0f32, None);
        for i in 0..steps {
            let pressed = i >= press_at;
            let needs = shown.flies(up - 20.0 * DT * i as f32, pressed, DT);
            shown.step(needs.then_some(sign), pressed, DT);
            most = most.max(shown.now().map_or(0.0, |n| n.1));
            if shown.said().is_some() {
                half = half.or(Some(i));
            }
        }
        (most, half)
    }

    #[test]
    fn a_small_hop_shows_no_sign_and_a_fall_does() {
        // Up and onto a ledge in 0.18 s.
        assert_eq!(flight(3.5, 11, usize::MAX).0, 0.0);
        // Over an edge: the sign is there after 0.15 s.
        let (most, half) = flight(0.0, 30, usize::MAX);
        assert!(most == 1.0 && half.is_some_and(|i| i <= 10), "{half:?}");
        // A high leap: after 0.25 s, on the way up.
        let (_, half) = flight(8.0, 60, usize::MAX);
        assert!(half.is_some_and(|i| (12..=17).contains(&i)), "{half:?}");
        // A press does not wait.
        assert_eq!(flight(3.5, 11, 4), (1.0, Some(4)));
    }

    #[test]
    fn the_sign_goes_softly() {
        let sign = Sign {
            at: Vec3::Y,
            normal: Vec3::Y,
            says: Says::Holds,
            lies: false,
        };
        let mut shown = Shown::default();
        shown.step(Some(sign), true, DT);
        let mut before = 1.0;
        let mut steps = 0;
        while let Some((_, strength)) = shown.now() {
            assert!(before - strength < 0.1, "{before} to {strength}");
            before = strength;
            shown.step(None, false, DT);
            steps += 1;
        }
        assert!((10..16).contains(&steps), "{steps}");
        assert_eq!(shown.said(), None);
    }

    #[test]
    fn a_sign_in_view_stays_at_its_place() {
        let place = Vec3::new(1.0, 2.0, -10.0);
        let (at, moved) = on_screen(place, HALF);
        assert!(!moved && at.normalize().dot(place.normalize()) > 0.9999);
    }

    #[test]
    fn a_sign_out_of_view_goes_to_the_edge_on_its_side() {
        for place in [
            Vec3::new(0.5, 30.0, -10.0),
            Vec3::new(0.5, 8.0, 5.0),
            Vec3::new(-40.0, 1.0, -3.0),
            Vec3::new(-3.0, 0.2, 9.0),
            Vec3::new(0.0, 0.0, 6.0),
        ] {
            let (at, moved) = on_screen(place, HALF);
            assert!(moved && at.z < 0.0, "{place}: {at}");
            let (x, y) = (at.x / (-at.z * HALF.0), at.y / (-at.z * HALF.1));
            assert!(
                (x.abs().max(y.abs()) - EDGE).abs() < 1e-3,
                "{place}: {x} {y}"
            );
            assert!(x * place.x >= 0.0 && y * place.y >= 0.0, "{place}: {x} {y}");
        }
    }

    #[test]
    fn the_sign_knows_how_far_a_falling_bear_reaches() {
        let still = Flight {
            from: Vec3::ZERO,
            velocity: Vec3::ZERO,
            gravity: 20.0,
            fastest: 25.0,
            length: 19.0,
            speed: 44.0,
        };
        let falls = Flight {
            velocity: Vec3::NEG_Y * 20.0,
            ..still
        };
        let up = |d: f32| Vec3::new(0.0, 0.77, 0.64) * d;
        assert!(still.reaches(up(15.0)) && !still.reaches(up(19.0)));
        assert!(falls.reaches(up(9.0)) && !falls.reaches(up(15.0)));
        // Rock below a bear that falls comes nearer.
        assert!(falls.reaches(Vec3::new(0.0, -14.0, 12.0)));
        // The rope of a bear that falls fast tears out of the paws, but only if
        // the spike is above it.
        assert!(falls.pull(up(9.0)) > 17.0 && still.pull(up(9.0)) < 5.0);
        let aside = falls.pull(Vec3::X * 9.0);
        assert!(aside < 17.0 - EARLY_MS, "{aside}");
        // It never falls faster than the fastest fall.
        let long = falls.later(1.0);
        assert!((long.velocity.y + 25.0).abs() < 1e-3);
        assert!((long.from.y + 24.4).abs() < 0.1, "{}", long.from.y);
        // The wind-up costs reach, too.
        assert!(!falls.later(0.16).reaches(up(11.5)) && falls.reaches(up(11.5)));
    }

    #[test]
    fn a_tired_climber_sees_that_its_spike_is_far_below() {
        assert!(!far_below(12.0, 0.9, false) && far_below(12.0, 0.45, false));
        assert!(!far_below(2.0, 0.1, false));
        // It does not blink while the strength goes up and down a little.
        assert!(far_below(12.0, 0.6, true) && !far_below(12.0, 0.6, false));
        assert!(!far_below(12.0, 0.7, true));
    }

    #[test]
    fn the_two_rings_have_another_shape() {
        let (whole, light, triangles) = ring(1);
        assert_eq!(whole.len(), light.len());
        assert!(triangles.iter().all(|&i| (i as usize) < whole.len()));
        let (broken, _, _) = ring(4);
        let at = |points: &[Vec3], angle: f32| {
            let way = Vec3::new(angle.cos(), 0.0, angle.sin());
            points
                .iter()
                .any(|p| p.length() > 0.09 && p.normalize().dot(way) > 0.99)
        };
        assert!(at(&whole, 0.0) && !at(&broken, 0.0) && at(&broken, 0.785));
    }
}

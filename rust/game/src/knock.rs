//! How the bear fails (Mikey, 2026-12-30: "it's no fun if the bear can't fail
//! and lose its limbs"), with no Godot types. Unit tests cover this module.
//!
//! A hit is a step on a ladder: the bear scrapes along, it bonks (a short
//! recoil), it slams (it bounces off and tumbles), or it wrecks (a limb comes
//! off). The speed into the surface gives the step. A good move at the right
//! moment saves the bear: the paws catch a wall, and a roll takes a landing.
//! All limits are here, in [`KnockParams`].

use glam::{Vec2, Vec3};

/// The limits of the ladder. The bear copies them from its exported fields
/// (`knock_*`). All speeds are into the surface, in m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnockParams {
    /// A wall at this speed is a bonk, if the paws do not reach for it.
    pub bonk: f32,
    /// The same for a bear on its feet with the stick to a wall that it can
    /// climb. A normal run goes up the wall.
    pub run_bonk: f32,
    /// The paws catch a wall in the air up to this speed, with the stick to it.
    pub catch: f32,
    /// With the jump button just before the wall, they catch it up to this
    /// speed.
    pub timed_catch: f32,
    /// How long before the wall that press counts, in seconds.
    pub catch_window: f32,
    /// A wall at this speed is a slam.
    pub slam: f32,
    /// A wall at this speed is a wreck.
    pub wreck: f32,
    /// A hit less straight than this (the sine of the angle to the wall) only
    /// scrapes, up to the speed of a slam.
    pub scrape: f32,
    /// A roof over the head at this speed is a bonk.
    pub head: f32,
    /// A landing at this speed with no roll is a bonk, a slam or a wreck.
    pub land_bonk: f32,
    pub land_slam: f32,
    pub land_wreck: f32,
    /// A roll that the player starts just before the ground saves the bear up
    /// to this speed.
    pub land_save: f32,
    /// A bear that falls onto a steep face faster than this does not sit down
    /// and slide by itself.
    pub sit: f32,
    /// A light touch, slower into the face than this, never makes it fall: a
    /// slide that hops over a bump goes on.
    pub sit_touch: f32,
    /// A bonk takes the control away for this long, in seconds.
    pub bonk_seconds: f32,
    /// The bear stands still for this long at the start of a bonk, in seconds.
    pub bonk_stop: f32,
    /// How fast it goes back from the wall.
    pub recoil: f32,
    /// The part of the speed along the wall that a bonk keeps.
    pub bonk_keep: f32,
    /// The part of the speed into the surface that a slam gives back.
    pub bounce: f32,
    /// The part of a seam that a slam costs, at its lowest and highest speed.
    pub harm: (f32, f32),
}

impl Default for KnockParams {
    fn default() -> Self {
        Self {
            bonk: 2.7,
            run_bonk: 4.0,
            catch: 5.0,
            timed_catch: 12.0,
            catch_window: 0.25,
            slam: 7.0,
            wreck: 11.0,
            scrape: 0.5,
            head: 2.4,
            land_bonk: 7.6,
            land_slam: 9.6,
            land_wreck: 14.0,
            land_save: 13.0,
            sit: 10.5,
            sit_touch: 2.0,
            bonk_seconds: 0.45,
            bonk_stop: 0.05,
            recoil: 1.6,
            bonk_keep: 0.3,
            bounce: 0.42,
            harm: (0.35, 0.85),
        }
    }
}

/// How hard a hit is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Knock {
    /// The bear goes on along the surface.
    Scrape,
    /// A recoil and a stagger. The number is from 0 (light) to 1.
    Bonk(f32),
    /// The bear bounces off and tumbles. The number is from 0 to 1.
    Slam(f32),
    /// A slam, and a limb comes off.
    Wreck,
}

impl Knock {
    /// The strength for the animation: 0 to 1 is a bonk, 1 to 2 a slam, and 2
    /// a wreck.
    pub fn power(self) -> f32 {
        match self {
            Knock::Scrape => 0.0,
            Knock::Bonk(part) => part,
            Knock::Slam(part) => 1.0 + part,
            Knock::Wreck => 2.0,
        }
    }

    /// The part of a seam that this hit costs. A wreck takes a whole one.
    pub fn harm(self, p: &KnockParams) -> f32 {
        match self {
            Knock::Scrape | Knock::Bonk(_) => 0.0,
            Knock::Slam(part) => p.harm.0 + (p.harm.1 - p.harm.0) * part,
            Knock::Wreck => 1.0,
        }
    }
}

/// How the bear meets a wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The paws do not reach for it: no stick to it, no arms, no stamina.
    None,
    /// The bear runs to it on its feet.
    Runs,
    /// The bear flies to it with the stick to it.
    Flies,
    /// The player pressed the button for the catch just before it.
    Timed,
}

fn part(speed: f32, from: f32, to: f32) -> f32 {
    ((speed - from) / (to - from).max(0.1)).clamp(0.0, 1.0)
}

/// The speed that the paws can take, for a bear that meets a wall like this.
pub fn holds_up_to(reach: Reach, p: &KnockParams) -> f32 {
    match reach {
        Reach::None => 0.0,
        Reach::Runs => p.run_bonk,
        Reach::Flies => p.catch,
        Reach::Timed => p.timed_catch,
    }
}

/// A hit on a wall or a rock with the normal `n`.
pub fn wall(v: Vec3, n: Vec3, reach: Reach, p: &KnockParams) -> Knock {
    let into = (-v.dot(n)).max(0.0);
    let light = p.bonk.max(holds_up_to(reach, p));
    let straight = into / v.length().max(1e-3);
    if into < light || (straight < p.scrape && into < p.slam) {
        Knock::Scrape
    } else if into >= p.wreck {
        Knock::Wreck
    } else if into >= p.slam {
        Knock::Slam(part(into, p.slam, p.wreck))
    } else {
        Knock::Bonk(part(into, p.bonk, p.slam))
    }
}

/// A landing at this speed into the ground. `saves` tells that the player
/// started a roll at the right moment.
pub fn ground(into: f32, saves: bool, p: &KnockParams) -> Knock {
    if into < p.land_bonk || (saves && into <= p.land_save) {
        Knock::Scrape
    } else if into >= p.land_wreck {
        Knock::Wreck
    } else if into >= p.land_slam {
        Knock::Slam(part(into, p.land_slam, p.land_wreck))
    } else {
        Knock::Bonk(part(into, p.land_bonk, p.land_slam))
    }
}

/// A bear made of cloth does not bounce faster than this, in m/s.
const MOST_BOUNCE: f32 = 3.6;

/// The velocity after a slam or a wreck: the bear bounces off.
pub fn bounce(v: Vec3, n: Vec3, p: &KnockParams) -> Vec3 {
    let into = (-v.dot(n)).max(0.0);
    let along = v + n * into;
    // Off a wall, the bear goes up a little, so it falls and not only stops.
    let up = Vec3::Y * (1.4 * (1.0 - n.y.abs()));
    along * 0.75 + n * (into * p.bounce).min(MOST_BOUNCE) + up
}

/// A bonk that goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stagger {
    pub time: f32,
    pub seconds: f32,
    pub stop: f32,
    /// The velocity after the stop.
    pub go: Vec3,
}

impl Stagger {
    /// Starts a bonk: `v` is the velocity before the hit, and `power` how
    /// hard it is (0 to 1).
    pub fn start(v: Vec3, n: Vec3, power: f32, p: &KnockParams) -> Stagger {
        let into = (-v.dot(n)).max(0.0);
        let along = (v + n * into) * p.bonk_keep.clamp(0.0, 1.0);
        let back = n * p.recoil * (0.7 + 0.6 * power);
        let mut go = along + back;
        // A fall goes on. A hard bonk lifts the bear off its feet a little.
        go.y = if n.y < -0.5 {
            back.y
        } else {
            go.y.clamp(-2.0, 1.0) + 0.9 * power
        };
        Stagger {
            time: 0.0,
            seconds: p.bonk_seconds.max(0.05) * (0.7 + 0.3 * power),
            stop: p.bonk_stop.max(0.0),
            go,
        }
    }

    /// How much of the control the player has, from 0 to 1. It comes back
    /// softly in the second half.
    pub fn control(&self) -> f32 {
        let part = (self.time / self.seconds.max(0.05)).clamp(0.0, 1.0);
        let u = ((part - 0.4) / 0.6).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    }

    pub fn is_done(&self) -> bool {
        self.time >= self.seconds
    }
}

/// The limb that a hit lands on, in the order of `limbs::LIMBS` (left arm,
/// right arm, left leg, right leg). `from` is the way that the hit comes from,
/// seen from the bear: x is to its left, y up, z ahead. `health` is the health
/// of the seams: a limb that is off cannot take the hit.
pub fn limb_hit(from: Vec3, health: [f32; 4]) -> Option<usize> {
    let from = from.normalize_or(Vec3::Z);
    // Where the limbs are.
    let at = [
        Vec3::new(0.7, 0.35, 0.5),
        Vec3::new(-0.7, 0.35, 0.5),
        Vec3::new(0.45, -0.85, 0.2),
        Vec3::new(-0.45, -0.85, 0.2),
    ];
    (0..4)
        .filter(|&i| health[i] > 0.0)
        // Of two that are equally near, the weaker one gives way.
        .map(|i| (i, at[i].normalize().dot(from) - 0.25 * health[i]))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Turns a direction in the world to one that the bear sees: x to its left,
/// z ahead. `yaw` is the angle of the bear around Y.
pub fn seen_from(yaw: f32, d: Vec3) -> Vec3 {
    let (sin, cos) = yaw.sin_cos();
    let ahead = Vec2::new(sin, cos);
    let left = Vec2::new(cos, -sin);
    let level = Vec2::new(d.x, d.z);
    Vec3::new(level.dot(left), d.y, level.dot(ahead))
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: Vec3 = Vec3::new(0.0, 0.0, -1.0);

    fn hit(speed: f32, degrees: f32, reach: Reach) -> Knock {
        // 90 degrees is straight into the wall.
        let a = degrees.to_radians();
        let v = Vec3::new(a.cos(), 0.0, a.sin()) * speed;
        wall(v, N, reach, &KnockParams::default())
    }

    #[test]
    fn a_wall_is_a_ladder_of_speed() {
        assert_eq!(hit(1.4, 90.0, Reach::None), Knock::Scrape);
        assert!(matches!(hit(3.2, 90.0, Reach::None), Knock::Bonk(_)));
        assert!(matches!(hit(8.0, 90.0, Reach::None), Knock::Slam(_)));
        assert_eq!(hit(12.0, 90.0, Reach::None), Knock::Wreck);
    }

    #[test]
    fn a_normal_run_goes_up_a_wall_and_a_glancing_hit_scrapes() {
        assert_eq!(hit(3.2, 90.0, Reach::Runs), Knock::Scrape);
        assert!(matches!(hit(4.6, 90.0, Reach::Runs), Knock::Bonk(_)));
        assert_eq!(hit(6.0, 25.0, Reach::None), Knock::Scrape);
        assert_eq!(hit(10.0, 28.0, Reach::None), Knock::Scrape);
    }

    #[test]
    fn the_right_moment_saves_a_fast_bear_and_the_stick_alone_does_not() {
        assert_eq!(hit(4.5, 90.0, Reach::Flies), Knock::Scrape);
        assert!(matches!(hit(9.0, 90.0, Reach::Flies), Knock::Slam(_)));
        assert_eq!(hit(9.0, 90.0, Reach::Timed), Knock::Scrape);
        assert_eq!(hit(12.5, 90.0, Reach::Timed), Knock::Wreck);
    }

    #[test]
    fn a_high_fall_needs_a_roll() {
        let p = KnockParams::default();
        // The gravity of a fall is 19.6 m/s each second.
        let fall = |m: f32| (2.0 * 19.6 * m).sqrt();
        assert_eq!(ground(fall(1.2), false, &p), Knock::Scrape);
        assert!(matches!(ground(fall(2.0), false, &p), Knock::Bonk(_)));
        assert!(matches!(ground(fall(3.0), false, &p), Knock::Slam(_)));
        assert_eq!(ground(fall(5.5), false, &p), Knock::Wreck);
        assert_eq!(ground(fall(4.0), true, &p), Knock::Scrape);
        assert_eq!(ground(fall(5.5), true, &p), Knock::Wreck);
    }

    #[test]
    fn harm_grows_with_the_speed_and_two_or_three_slams_cost_a_limb() {
        let p = KnockParams::default();
        assert_eq!(Knock::Bonk(1.0).harm(&p), 0.0);
        assert!(Knock::Slam(0.0).harm(&p) < Knock::Slam(1.0).harm(&p));
        assert!(Knock::Slam(0.5).harm(&p) * 3.0 > 1.0);
        assert_eq!(Knock::Wreck.harm(&p), 1.0);
    }

    #[test]
    fn a_bonk_goes_back_from_the_wall_and_gives_the_control_back() {
        let p = KnockParams::default();
        let mut s = Stagger::start(Vec3::new(1.0, 0.0, 4.0), N, 0.5, &p);
        assert!(s.go.z < -1.0 && s.go.x < 0.5, "{}", s.go);
        assert_eq!(s.control(), 0.0);
        s.time = s.seconds;
        assert!(s.is_done() && s.control() == 1.0);
        assert!(s.seconds <= 0.5);
        // From a roof, the bear goes down.
        let s = Stagger::start(Vec3::new(1.0, 4.0, 0.0), Vec3::NEG_Y, 0.5, &p);
        assert!(s.go.y < -1.0);
    }

    #[test]
    fn a_slam_bounces_off() {
        let p = KnockParams::default();
        let v = bounce(Vec3::new(2.0, -3.0, 9.0), N, &p);
        assert!(v.z < -2.0 && v.x > 1.0 && v.y < 0.5, "{v}");
    }

    #[test]
    fn the_hit_lands_on_the_near_limb() {
        let whole = [1.0; 4];
        // The bear looks along +Z. Its left is +X.
        let left_ahead = seen_from(0.0, Vec3::new(0.6, 0.0, 1.0));
        assert_eq!(limb_hit(left_ahead, whole), Some(0));
        let below_right = seen_from(0.0, Vec3::new(-0.3, -1.0, 0.0));
        assert_eq!(limb_hit(below_right, whole), Some(3));
        // The leg is off: the other one takes it. With no limb, nothing.
        assert_eq!(limb_hit(below_right, [1.0, 1.0, 1.0, 0.0]), Some(2));
        assert_eq!(limb_hit(Vec3::Z, [0.0; 4]), None);
        // The weaker of two arms gives way.
        assert_eq!(limb_hit(Vec3::Z, [0.4, 1.0, 1.0, 1.0]), Some(0));
    }
}

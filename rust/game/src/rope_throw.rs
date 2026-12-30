//! The throw and the yank of the spike, with no Godot types (`plan/rope.md`).
//! The bear winds up, throws, and has to pull the spike back to its paw
//! before it can throw again. The rules of the rope itself are in `rope.rs`.

use glam::Vec3;

/// The times of the throw and the yank, in seconds, and the speeds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowParams {
    /// From the press to the release.
    pub wind_up: f32,
    /// The same for a throw that comes straight out of a catch.
    pub chain_wind_up: f32,
    /// The speed of a thrown spike in m/s.
    pub throw_speed: f32,
    /// The pull before the spike comes out of the rock.
    pub yank: f32,
    /// The speed of a spike that comes back in m/s.
    pub back_speed: f32,
    /// From the spike in the paw to the next wind-up.
    pub catch: f32,
    /// A press of the button before the spike is back counts for this long.
    pub keep_press: f32,
    /// How much more rope a bear that falls gets for the catch, in metres.
    /// It pulls this rope in again on its swing.
    pub spare: f32,
}

impl Default for ThrowParams {
    fn default() -> ThrowParams {
        ThrowParams {
            wind_up: 0.16,
            chain_wind_up: 0.13,
            throw_speed: 44.0,
            yank: 0.12,
            back_speed: 50.0,
            catch: 0.05,
            keep_press: 0.45,
            spare: 4.0,
        }
    }
}

/// What the arms do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// The arm goes back for the throw.
    Wind,
    /// The spike flies to its place.
    Fly,
    /// The paws pull, and the spike is still in the rock.
    Yank,
    /// The spike flies back to the bear.
    Back,
    /// The spike is in the paw again.
    Catch,
}

/// What the pose reads of a throw or a yank.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowView {
    pub act: Act,
    /// 0 to 1 through this act, and how long the act takes.
    pub part: f32,
    pub seconds: f32,
    /// The wind-up comes straight out of a catch.
    pub chain: bool,
    /// Where the spike goes to or comes from, in the world.
    pub target: Vec3,
    /// Where the spike is now, in the world.
    pub stake: Vec3,
    /// The arm that throws and catches: 0 is the left one.
    pub arm: usize,
    /// The arms that the bear has: left, right.
    pub arms: [bool; 2],
    /// The velocity of the bear, in the world.
    pub velocity: Vec3,
    /// Nothing holds the legs: they swing with the throw.
    pub air: bool,
    /// The bear holds a wall: the other paw stays there.
    pub wall: bool,
}

/// What the bear must do in this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    Nothing,
    /// The spike leaves the paw.
    Release,
    /// The spike is back, and a press waited for it, but the bear is not in
    /// the air: the press does what it does there.
    Press,
}

/// The hands of the bear between two throws.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    /// The act that these rules time: a wind-up or a catch.
    act: Option<(Act, f32, f32)>,
    chain: bool,
    /// The player looked for the place of this throw.
    pub aimed: bool,
    /// A press that waits, and how long it still counts.
    waits: f32,
}

impl Hands {
    /// The player wants to throw. `slow` is a factor on the times: more than
    /// 1 for a bear with one arm. Gives false if the hands are not free: then
    /// the press waits.
    pub fn throw(&mut self, aimed: bool, p: &ThrowParams, slow: f32) -> bool {
        match self.act {
            None => {
                self.wind(p.wind_up * slow, false, aimed);
                true
            }
            Some((Act::Catch, ..)) => {
                self.press(p);
                false
            }
            Some(_) => false,
        }
    }

    /// A press while the spike is not in the paw. It is not lost, and it does
    /// not make anything faster.
    pub fn press(&mut self, p: &ThrowParams) {
        self.waits = p.keep_press;
    }

    /// The spike is back in the paw.
    pub fn caught(&mut self, p: &ThrowParams, slow: f32) {
        let time = p.catch * slow;
        self.act = Some((Act::Catch, time, time));
    }

    /// The bear needs its paws for something else, or it tumbles.
    pub fn stop(&mut self) {
        *self = Hands::default();
    }

    /// One step. `ready`: the spike is with the bear, and it can throw.
    pub fn step(&mut self, dt: f32, ready: bool, p: &ThrowParams, slow: f32) -> Now {
        let waited = self.waits;
        self.waits = (self.waits - dt).max(0.0);
        let Some((act, left, _)) = &mut self.act else {
            return Now::Nothing;
        };
        *left -= dt;
        if *left > 0.0 {
            return Now::Nothing;
        }
        let act = *act;
        self.act = None;
        match act {
            Act::Wind => Now::Release,
            _ => {
                if waited <= 0.0 {
                    return Now::Nothing;
                }
                self.waits = 0.0;
                if !ready {
                    return Now::Press;
                }
                self.wind(p.chain_wind_up * slow, true, false);
                Now::Nothing
            }
        }
    }

    /// The act now: how far it is, its time, and if it is a chain.
    pub fn now(&self) -> Option<(Act, f32, f32, bool)> {
        let (act, left, time) = self.act?;
        let part = 1.0 - (left / time.max(1e-3)).clamp(0.0, 1.0);
        Some((act, part, time, self.chain))
    }

    fn wind(&mut self, time: f32, chain: bool, aimed: bool) {
        self.act = Some((Act::Wind, time, time));
        self.chain = chain;
        self.aimed = aimed;
    }
}

/// How far away a place can be, so that the rope still reaches it when the
/// spike gets there. The bear falls while it winds up (`wait`) and while the
/// spike flies. `up` is its speed up now, and `gravity` pulls it down.
pub fn reach(length: f32, up: f32, gravity: f32, wait: f32, p: &ThrowParams) -> f32 {
    let falls = |t: f32| (0.5 * gravity * t * t - up * t).max(0.0);
    // The sum grows with the distance: halve the way to the answer.
    let (mut near, mut far) = (0.0, length);
    for _ in 0..12 {
        let mid = 0.5 * (near + far);
        if mid + falls(wait + mid / p.throw_speed) <= length {
            near = mid;
        } else {
            far = mid;
        }
    }
    near
}

/// How much longer the hands take with these arms.
pub fn slow_part(arms: usize) -> f32 {
    if arms >= 2 {
        1.0
    } else {
        1.5
    }
}

/// The shortest time between the yank and the moment that the spike holds
/// again, for these two distances. Nothing that the player presses makes it
/// shorter.
#[cfg(test)]
pub fn least_time(back: f32, out: f32, p: &ThrowParams) -> f32 {
    p.yank + back / p.back_speed + p.catch + p.chain_wind_up + out / p.throw_speed
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// A chain from the yank to the release of the next throw. `presses` tells
    /// if the player presses in a step. Gives the time, or `None` if the bear
    /// does not throw in 3 s.
    fn chain(back_s: f32, presses: impl Fn(usize) -> bool) -> Option<f32> {
        let p = ThrowParams::default();
        let mut hands = Hands::default();
        let mut back = Some(p.yank + back_s);
        for i in 0..180 {
            if presses(i) {
                if back.is_some() {
                    hands.press(&p);
                } else {
                    hands.throw(false, &p, 1.0);
                }
            }
            if hands.step(DT, back.is_none(), &p, 1.0) == Now::Release {
                return Some((i + 1) as f32 * DT);
            }
            if let Some(left) = &mut back {
                *left -= DT;
                if *left <= 0.0 {
                    back = None;
                    hands.caught(&p, 1.0);
                }
            }
        }
        None
    }

    #[test]
    fn a_press_before_the_catch_is_kept_and_skips_nothing() {
        let p = ThrowParams::default();
        let least = p.yank + 0.25 + p.catch + p.chain_wind_up;
        let one = chain(0.25, |i| i == 12).unwrap();
        assert!((one - least).abs() < 0.07, "{one}, {least}");
        // A press that came much too early does not count.
        assert_eq!(chain(1.0, |i| i == 2), None);
    }

    #[test]
    fn a_press_that_waits_is_not_lost_on_the_ground() {
        let p = ThrowParams::default();
        let mut hands = Hands::default();
        hands.press(&p);
        hands.caught(&p, 1.0);
        let got: Vec<Now> = (0..10).map(|_| hands.step(DT, false, &p, 1.0)).collect();
        assert_eq!(got.iter().filter(|n| **n == Now::Press).count(), 1);
        assert_eq!(hands.now(), None);
    }

    #[test]
    fn mashing_the_button_is_never_faster() {
        let one = chain(0.25, |i| i == 12).unwrap();
        for every in 1..9 {
            let mash = chain(0.25, |i| i % every == 0).unwrap();
            assert!(mash >= one - 1e-4, "every {every}: {mash}, {one}");
        }
    }

    #[test]
    fn a_first_throw_has_its_wind_up_and_presses_do_not_restart_it() {
        let p = ThrowParams::default();
        let mut hands = Hands::default();
        assert!(hands.throw(true, &p, 1.0));
        let mut steps = 1;
        while hands.step(DT, true, &p, 1.0) != Now::Release {
            assert!(!hands.throw(false, &p, 1.0));
            steps += 1;
            assert!(steps < 60);
        }
        assert!((steps as f32 * DT - p.wind_up).abs() < 0.02, "{steps}");
        assert!(hands.aimed);
        assert_eq!(hands.now(), None);
    }

    #[test]
    fn a_bear_that_falls_fast_reaches_less_far() {
        let p = ThrowParams::default();
        let still = reach(15.0, 0.0, 20.0, 0.0, &p);
        let fast = reach(15.0, -10.0, 20.0, 0.0, &p);
        assert!(still > 12.0 && still < 14.0, "{still}");
        assert!(fast < still - 1.5 && fast > 6.0, "{fast}");
        assert!(reach(15.0, 5.0, 20.0, 0.0, &p) > still);
        assert!(reach(15.0, -10.0, 20.0, 0.2, &p) < fast);
    }

    #[test]
    fn one_arm_takes_longer() {
        assert!(slow_part(1) > slow_part(2));
        assert!(least_time(8.0, 10.0, &ThrowParams::default()) > 0.5);
    }
}

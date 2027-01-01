//! The throw and the yank of the spike, with no Godot types (`plan/rope.md`).
//! The bear winds up, throws, and has to pull the spike back to its paw
//! before it can throw again. The rules of the rope itself are in `rope.rs`.

use crate::climb::Surface;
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
    /// A wind-up in a fast fall takes this long: no time for a whole swing.
    pub fall_wind_up: f32,
    /// The shortest wind-up of a bear that lands soon, in seconds.
    pub quick: f32,
    /// The bear swings the spike around on this much rope before it throws, in
    /// metres. 0: it throws from the paw.
    pub spin: f32,
    /// The bear hangs on until the yank has the spike out, and pulls itself up
    /// the rope at this speed meanwhile, in m/s. 0: it flies off at once.
    pub heave: f32,
    /// The gravity on a bear that throws in the air, and on the spike, in m/s
    /// each second. 0: the bear falls as always, and the spike flies straight.
    pub gravity: f32,
    /// The bear throws the spike at most this far, in metres.
    pub reach: f32,
}

/// How slow the throw and the yank are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// The first real throw: the spike flies straight and comes back at once.
    Fast,
    /// The bear swings the spike around, lobs it, and hauls the rope in.
    #[default]
    Slow,
    /// The same with a heavier rope.
    Slower,
}

impl Style {
    /// The style with this number, as the game's settings have it.
    pub fn of(number: i32) -> Style {
        match number {
            i32::MIN..=0 => Style::Fast,
            1 => Style::Slow,
            _ => Style::Slower,
        }
    }
}

impl ThrowParams {
    /// The times of a style.
    pub fn of(style: Style) -> ThrowParams {
        match style {
            Style::Fast => ThrowParams::default(),
            Style::Slow => ThrowParams {
                wind_up: 0.55,
                chain_wind_up: 0.36,
                throw_speed: 17.0,
                yank: 0.42,
                back_speed: 15.0,
                catch: 0.08,
                keep_press: 1.3,
                fall_wind_up: 0.3,
                quick: 0.22,
                spin: 0.22,
                heave: 2.5,
                gravity: 9.8,
                reach: 13.0,
                spare: 2.0,
            },
            Style::Slower => ThrowParams {
                wind_up: 0.95,
                chain_wind_up: 0.6,
                throw_speed: 12.5,
                yank: 0.65,
                back_speed: 10.0,
                catch: 0.1,
                keep_press: 1.8,
                fall_wind_up: 0.42,
                quick: 0.3,
                spin: 0.25,
                heave: 3.0,
                gravity: 9.8,
                reach: 11.0,
                spare: 2.0,
            },
        }
    }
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
            fall_wind_up: 0.16,
            quick: 0.1,
            spin: 0.0,
            heave: 0.0,
            gravity: 0.0,
            reach: f32::INFINITY,
        }
    }
}

/// A turn of the spike on its rope takes about this many radians a second.
const SPIN_RATE: f32 = 14.0;

/// The angle of the spike that the bear swings around on its rope: 0 points at
/// the target, a quarter turn is over the paw. There it leaves, on its way to
/// the target. It starts below the paw, so a spike that comes back swings on
/// through. The turns get faster to the end.
pub fn spin_angle(part: f32, seconds: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let turns = ((seconds * SPIN_RATE - PI) / TAU).round().clamp(0.0, 3.0);
    let left = 1.0 - part.clamp(0.0, 1.0);
    FRAC_PI_2 + (PI + turns * TAU) * left * (1.55 - 0.55 * left)
}

/// How high the way of a thrown spike goes over the straight line, in metres.
/// A thing that flies for `time` falls away from its first direction, so the
/// bear throws it higher. It always goes into the rock from the front, so
/// under a roof the way is flatter.
pub fn arc_height(way: Vec3, normal: Vec3, time: f32, gravity: f32) -> f32 {
    let free = 0.125 * gravity * time * time;
    // The last direction is `way - up * 4 * height`.
    let into = -way.dot(normal) - 0.35 * way.length();
    if normal.y < -0.05 {
        free.min((into / (-4.0 * normal.y)).max(0.0))
    } else {
        free
    }
}

/// Makes the way lower until no rock is in it. The straight line is free: the
/// bear looked along it.
pub fn clear_arc(surface: &mut impl Surface, from: Vec3, to: Vec3, height: f32) -> f32 {
    const PIECES: usize = 6;
    let mut height = height;
    for _ in 0..3 {
        let at = |i: usize| on_arc(from, to, height, i as f32 / PIECES as f32);
        // The last piece goes into the rock at the target.
        if (0..PIECES - 1).all(|i| surface.cast(at(i), at(i + 1)).is_none()) {
            return height;
        }
        height *= 0.45;
    }
    0.0
}

/// The place on such a way, for the part `t` of the time.
pub fn on_arc(from: Vec3, to: Vec3, height: f32, t: f32) -> Vec3 {
    from.lerp(to, t) + Vec3::Y * (4.0 * height * t * (1.0 - t))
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
    /// The bear swings the spike around on its rope before it throws, and hauls
    /// the rope in hand over hand after a yank.
    pub heavy: bool,
    /// The angle of the spike that the bear swings around (`spin_angle`).
    pub spin: f32,
    /// The rope that came in since the spike is out of the rock, in metres.
    pub hauled: f32,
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
    /// `falls`: the bear falls fast, so it takes less time for the wind-up.
    /// `lands`: the time until it is on the ground.
    pub fn throw(
        &mut self,
        aimed: bool,
        falls: bool,
        lands: Option<f32>,
        p: &ThrowParams,
        slow: f32,
    ) -> bool {
        match self.act {
            None => {
                self.wind(p.winds_up(false, falls, lands, slow), false, aimed);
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

    /// The press that waits does not count any more.
    pub fn forget(&mut self) {
        self.waits = 0.0;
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

    /// How many times as fast a wind-up goes. In a fast fall: without this, a
    /// press just before the fall would throw later than a press in the fall.
    /// Just over the ground: the spike leaves the paw before the feet land.
    pub fn hurry(&self, falls: bool, lands: Option<f32>, p: &ThrowParams, slow: f32) -> f32 {
        let Some((Act::Wind, left, time)) = self.act else {
            return 1.0;
        };
        let fall = if falls {
            (time / (p.fall_wind_up * slow).max(1e-3)).max(1.0)
        } else {
            1.0
        };
        let needs = lands.map_or(1.0, |t| left / (t - LANDS_AFTER_S).max(1e-3));
        // More than this is no swing of the arm any more: it throws from the ground.
        if (1.0..=MOST_HURRY).contains(&needs) {
            fall.max(needs)
        } else {
            fall
        }
    }

    /// One step. `ready`: the spike is with the bear, and it can throw. `lands`:
    /// the time until a bear in the air is on the ground.
    pub fn step(
        &mut self,
        dt: f32,
        ready: bool,
        lands: Option<f32>,
        p: &ThrowParams,
        slow: f32,
    ) -> Now {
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
                self.wind(p.winds_up(true, false, lands, slow), true, false);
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

/// How much longer the hands take with these arms.
pub fn slow_part(arms: usize) -> f32 {
    if arms >= 2 {
        1.0
    } else {
        1.5
    }
}

/// The spike leaves the paw this long before the feet are on the ground, in
/// seconds.
const LANDS_AFTER_S: f32 = 0.05;
/// A wind-up gets at most this many times as fast for the ground.
const MOST_HURRY: f32 = 1.6;

impl ThrowParams {
    /// The time of a wind-up that starts now. A bear that lands soon swings the
    /// spike around less often, if that gets it out of the paw in time. High
    /// over the ground, each throw has its full weight.
    pub fn winds_up(&self, chain: bool, falls: bool, lands: Option<f32>, slow: f32) -> f32 {
        let full = if chain {
            self.chain_wind_up
        } else if falls {
            self.fall_wind_up.min(self.wind_up)
        } else {
            self.wind_up
        };
        let (full, quick) = (full * slow, self.quick * slow);
        match lands.map(|t| t - LANDS_AFTER_S) {
            Some(room) if (quick..full).contains(&room) => room,
            _ => full,
        }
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
                    hands.throw(false, false, None, &p, 1.0);
                }
            }
            if hands.step(DT, back.is_none(), None, &p, 1.0) == Now::Release {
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
        let got: Vec<Now> = (0..10)
            .map(|_| hands.step(DT, false, None, &p, 1.0))
            .collect();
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
        assert!(hands.throw(true, false, None, &p, 1.0));
        let mut steps = 1;
        while hands.step(DT, true, None, &p, 1.0) != Now::Release {
            assert!(!hands.throw(false, false, None, &p, 1.0));
            steps += 1;
            assert!(steps < 60);
        }
        assert!((steps as f32 * DT - p.wind_up).abs() < 0.02, "{steps}");
        assert!(hands.aimed);
        assert_eq!(hands.now(), None);
    }

    #[test]
    fn an_early_press_in_a_fall_is_not_the_later_throw() {
        for n in [0, 1, 2] {
            let p = ThrowParams::of(Style::of(n));
            // The fall gets fast at 0.5 s. When does the spike leave the paw?
            let leaves = |press: f32| {
                let mut hands = Hands::default();
                let mut t = press;
                hands.throw(false, t >= 0.5, None, &p, 1.0);
                loop {
                    let hurry = hands.hurry(t >= 0.5, None, &p, 1.0);
                    t += DT;
                    if hands.step(DT * hurry, true, None, &p, 1.0) == Now::Release {
                        return t;
                    }
                }
            };
            for early in [0.0, 0.1, 0.2, 0.3, 0.4] {
                let (soon, late) = (leaves(early), leaves(0.5));
                assert!(soon <= late + DT, "style {n}, {early} s: {soon}, {late}");
            }
        }
    }

    #[test]
    fn a_throw_from_a_jump_leaves_the_paw_before_the_bear_lands() {
        for n in [0, 1, 2] {
            let p = ThrowParams::of(Style::of(n));
            // A jump on flat ground takes 0.7 s.
            let leaves = |press: f32, lands: f32| {
                let mut hands = Hands::default();
                let mut t = press;
                hands.throw(false, false, Some(lands - t), &p, 1.0);
                loop {
                    let room = (t < lands).then_some(lands - t);
                    let hurry = hands.hurry(false, room, &p, 1.0);
                    t += DT;
                    if hands.step(DT * hurry, true, room, &p, 1.0) == Now::Release {
                        return t;
                    }
                }
            };
            for press in [0.05, 0.15, 0.25, 0.34] {
                let t = leaves(press, 0.7);
                assert!(t < 0.7, "style {n}, a press at {press} s: {t}");
            }
            // High over the ground, it keeps its weight.
            assert!(leaves(0.15, 3.0) > 0.15 + p.wind_up - 2.0 * DT);
        }
    }

    #[test]
    fn a_slower_style_is_slower_in_each_part() {
        let [fast, slow, slower] = [0, 1, 2].map(|n| ThrowParams::of(Style::of(n)));
        let time = |p: &ThrowParams| least_time(6.0, 6.0, p);
        assert!(time(&slow) > 1.8 * time(&fast), "{}", time(&slow));
        assert!(time(&slower) > 1.3 * time(&slow), "{}", time(&slower));
        assert!(slow.wind_up > slow.chain_wind_up && slow.chain_wind_up > slow.fall_wind_up);
        // A press right after the yank still counts when the spike is back, also
        // from the far end of the rope.
        for p in [&fast, &slow, &slower] {
            let back = p.yank + p.reach.min(15.0) / p.back_speed + p.catch;
            assert!(p.keep_press > back - 0.1, "{back}");
        }
        // A throw never needs more rope than there is, with what the bear pays out.
        assert!(slow.reach <= 15.0 && slower.reach < slow.reach);
    }

    #[test]
    fn the_spike_leaves_its_circle_on_the_way_to_the_target() {
        for seconds in [0.3, 0.36, 0.55, 0.95] {
            // It starts straight below the paw and only goes one way round.
            let start = spin_angle(0.0, seconds);
            assert!((start.sin() + 1.0).abs() < 1e-3, "{start}");
            let mut last = start;
            for i in 1..=60 {
                let now = spin_angle(i as f32 / 60.0, seconds);
                assert!(now < last + 1e-4);
                last = now;
            }
            // Over the paw, it moves toward the target.
            assert!((last - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        }
    }

    #[test]
    fn a_lob_goes_over_the_line_and_into_the_rock_from_the_front() {
        let (from, to) = (Vec3::ZERO, Vec3::new(6.0, 4.0, 0.0));
        let wall = arc_height(to - from, -Vec3::X, 0.5, 9.8);
        assert!((0.25..0.4).contains(&wall), "{wall}");
        assert_eq!(on_arc(from, to, wall, 0.0), from);
        assert_eq!(on_arc(from, to, wall, 1.0), to);
        // Under a roof, the end of the way still goes up.
        let up = Vec3::new(2.0, 6.0, 0.0);
        let roof = arc_height(up, -Vec3::Y, 0.8, 9.8);
        let end = up - on_arc(Vec3::ZERO, up, roof, 0.98);
        assert!(end.y > 0.0, "{end}");
        // With no gravity it is the straight line of the first throw.
        assert_eq!(arc_height(to, -Vec3::X, 0.5, 0.0), 0.0);
    }

    #[test]
    fn one_arm_takes_longer() {
        assert!(slow_part(1) > slow_part(2));
        assert!(least_time(8.0, 10.0, &ThrowParams::default()) > 0.5);
    }
}

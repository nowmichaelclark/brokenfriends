//! The physics checks of the autoplay bot.
//!
//! The detectors in `detect.rs` look for a stuck bear and a bear below
//! the ground. These checks look for broken physics and slow places:
//!
//! - **Not finite:** the position or the velocity of the bear or of a
//!   body is NaN or infinite.
//! - **Too fast:** the bear or a body moves faster than a limit. A
//!   fall from 50 m gives about 31 m/s, so the limits are above that.
//! - **Body below the floor:** a rigid body (a ragdoll part or a lost
//!   limb) is below the terrain or the cave floor: it fell through.
//! - **No progress:** the stick is held for a long time, and the bear
//!   moves a long path, but it stays in a small circle. "Stuck" in
//!   `detect.rs` finds a bear that does not move at all. This finds a
//!   bear that shakes, slides back or walks into a wall again and again.
//!   A slow wander (a paddle at 0.3 m/s that turns every second) also
//!   stays in a small circle, so the path must be long too (S-254).
//!
//! The checks give `Spot`s: what, where and when. The node
//! (`autoplay.rs`) adds the task and keeps the first spots of each
//! seed for the report.

use serde::Serialize;
use std::collections::HashSet;

/// The limits of the checks.
#[derive(Clone, Debug)]
pub struct PhysicsParams {
    /// The bear is "too fast" above this speed, in m/s.
    pub bear_max_speed: f32,
    /// A body is "too fast" above this speed, in m/s.
    pub body_max_speed: f32,
    /// A body is "below the floor" this far below it, in metres. A
    /// small limb can sink some centimetres into the collision.
    pub body_floor_tolerance: f32,
    /// The stick must be held this long for "no progress", in seconds.
    pub no_progress_seconds: f64,
    /// The bear must stay this near to one place for "no progress", in metres.
    pub no_progress_radius: f32,
    /// The bear must move a path this long in the circle for "no
    /// progress", in metres.
    pub no_progress_path: f32,
}

impl Default for PhysicsParams {
    fn default() -> Self {
        Self {
            bear_max_speed: 50.0,
            body_max_speed: 60.0,
            body_floor_tolerance: 0.5,
            no_progress_seconds: 10.0,
            no_progress_radius: 1.0,
            no_progress_path: 5.0,
        }
    }
}

/// The kinds of finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum SpotKind {
    BearNotFinite,
    BearTooFast,
    NoProgress,
    BodyNotFinite,
    BodyTooFast,
    BodyBelowFloor,
}

impl SpotKind {
    /// The name in the report and the log.
    pub fn name(self) -> &'static str {
        match self {
            SpotKind::BearNotFinite => "bear_not_finite",
            SpotKind::BearTooFast => "bear_too_fast",
            SpotKind::NoProgress => "no_progress",
            SpotKind::BodyNotFinite => "body_not_finite",
            SpotKind::BodyTooFast => "body_too_fast",
            SpotKind::BodyBelowFloor => "body_below_floor",
        }
    }
}

/// One find: what, where and when.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Spot {
    pub kind: SpotKind,
    /// The game time of the seed, in seconds.
    pub t: f64,
    /// The place (the bear or the body). Can be NaN for "not finite".
    pub pos: [f32; 3],
    /// A number for the kind: the speed in m/s, the depth in metres or
    /// the time without progress in seconds.
    pub value: f32,
    /// The body name, or the state of the bear.
    pub what: String,
    /// The task of the bot. The node fills it.
    pub task: String,
}

/// What the checks know about the bear in one physics step.
#[derive(Clone, Debug, Default)]
pub struct BearSample {
    pub t: f64,
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub stick_held: bool,
    /// The bear state (walk, climb, ...), for the report.
    pub state: String,
    /// The time after a teleport: the speed check and "no progress" wait.
    pub teleported: bool,
}

/// One rigid body in one check.
#[derive(Clone, Debug, Default)]
pub struct BodySample {
    /// A number that stays the same for the body (the instance id).
    pub id: i64,
    pub name: String,
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    /// The terrain or the cave floor below the body, if known.
    pub floor: Option<f32>,
}

fn finite(v: [f32; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    length([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// The checks and their memory for one seed.
#[derive(Clone, Debug, Default)]
pub struct PhysicsChecks {
    pub params: PhysicsParams,
    /// The place and time where the bear came into the circle of "no progress".
    anchor: Option<(f64, [f32; 3])>,
    /// The length of the path since the anchor, and the last place.
    path: f32,
    last: Option<[f32; 3]>,
    no_progress_reported: bool,
    bear_bad_reported: HashSet<SpotKind>,
    /// The bodies that already gave a find of a kind (one spot each).
    bodies_reported: HashSet<(i64, SpotKind)>,
}

impl PhysicsChecks {
    /// New checks with these limits.
    pub fn new(params: PhysicsParams) -> Self {
        Self {
            params,
            ..Default::default()
        }
    }

    /// Looks at the bear in one physics step.
    pub fn bear(&mut self, b: &BearSample) -> Vec<Spot> {
        let mut out = Vec::new();
        let spot = |kind, value| Spot {
            kind,
            t: b.t,
            pos: b.pos,
            value,
            what: b.state.clone(),
            task: String::new(),
        };
        if !finite(b.pos) || !finite(b.velocity) {
            // One spot for each seed: the run after it means little.
            if self.bear_bad_reported.insert(SpotKind::BearNotFinite) {
                out.push(spot(SpotKind::BearNotFinite, f32::NAN));
            }
            self.anchor = None;
            return out;
        }
        let speed = length(b.velocity);
        if speed > self.params.bear_max_speed {
            if !b.teleported && self.bear_bad_reported.insert(SpotKind::BearTooFast) {
                out.push(spot(SpotKind::BearTooFast, speed));
            }
        } else {
            // A new spike after a calm time is a new spot.
            self.bear_bad_reported.remove(&SpotKind::BearTooFast);
        }

        if !b.stick_held || b.teleported {
            self.anchor = None;
            self.last = None;
            self.no_progress_reported = false;
            return out;
        }
        if let Some(last) = self.last {
            self.path += distance(last, b.pos);
        }
        self.last = Some(b.pos);
        let (since, at) = *self.anchor.get_or_insert_with(|| {
            self.path = 0.0;
            (b.t, b.pos)
        });
        if distance(at, b.pos) > self.params.no_progress_radius {
            self.anchor = Some((b.t, b.pos));
            self.path = 0.0;
            self.no_progress_reported = false;
        } else if !self.no_progress_reported
            && b.t - since >= self.params.no_progress_seconds
            && self.path >= self.params.no_progress_path
        {
            self.no_progress_reported = true;
            out.push(Spot {
                pos: at,
                ..spot(SpotKind::NoProgress, (b.t - since) as f32)
            });
        }
        out
    }

    /// Looks at the rigid bodies. Each body gives at most one spot of
    /// each kind in a seed.
    pub fn bodies(&mut self, t: f64, bodies: &[BodySample]) -> Vec<Spot> {
        let mut out = Vec::new();
        for b in bodies {
            let mut find = |kind, value: f32| {
                if self.bodies_reported.insert((b.id, kind)) {
                    out.push(Spot {
                        kind,
                        t,
                        pos: b.pos,
                        value,
                        what: b.name.clone(),
                        task: String::new(),
                    });
                }
            };
            if !finite(b.pos) || !finite(b.velocity) {
                find(SpotKind::BodyNotFinite, f32::NAN);
                continue;
            }
            let speed = length(b.velocity);
            if speed > self.params.body_max_speed {
                find(SpotKind::BodyTooFast, speed);
            }
            if let Some(floor) = b.floor {
                let depth = floor - b.pos[1];
                if depth > self.params.body_floor_tolerance {
                    find(SpotKind::BodyBelowFloor, depth);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bear(t: f64, pos: [f32; 3], held: bool) -> BearSample {
        BearSample {
            t,
            pos,
            velocity: [0.0, 0.0, 0.0],
            stick_held: held,
            state: "walk".into(),
            teleported: false,
        }
    }

    #[test]
    fn nan_is_found_once() {
        let mut c = PhysicsChecks::default();
        let mut b = bear(1.0, [f32::NAN, 0.0, 0.0], true);
        let found = c.bear(&b);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, SpotKind::BearNotFinite);
        b.t = 2.0;
        assert!(c.bear(&b).is_empty());
    }

    #[test]
    fn a_fast_bear_is_found_but_not_after_a_teleport() {
        let mut c = PhysicsChecks::default();
        let mut b = bear(1.0, [0.0; 3], false);
        b.velocity = [0.0, -80.0, 0.0];
        b.teleported = true;
        assert!(c.bear(&b).is_empty());
        b.teleported = false;
        let found = c.bear(&b);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, SpotKind::BearTooFast);
        assert!((found[0].value - 80.0).abs() < 1e-3);
        // The same spike gives no second spot.
        assert!(c.bear(&b).is_empty());
        // A fall at 31 m/s is normal.
        let mut c = PhysicsChecks::default();
        b.velocity = [0.0, -31.0, 0.0];
        assert!(c.bear(&b).is_empty());
    }

    #[test]
    fn no_progress_in_a_small_circle() {
        let mut c = PhysicsChecks::default();
        let mut found = Vec::new();
        // The bear shakes 0.5 m back and forth for 12 s with the stick held.
        for i in 0..(12 * 60) {
            let t = f64::from(i) / 60.0;
            let x = if (i / 30) % 2 == 0 { 0.0 } else { 0.5 };
            found.extend(c.bear(&bear(t, [x, 0.0, 0.0], true)));
        }
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, SpotKind::NoProgress);
        assert!(found[0].value >= 10.0);
    }

    #[test]
    fn a_slow_wander_is_not_no_progress() {
        // The trace of seed 2 (S-254): a paddle at 0.3 m/s, and the bot
        // turns the stick every second. The bear stays in a 1 m circle.
        let mut c = PhysicsChecks::default();
        let dirs = [[1.0, 0.0], [-0.6, 0.8], [-0.6, -0.8], [0.8, 0.6]];
        let mut p = [0.0f32, 0.0, 0.0];
        for i in 0..(20 * 60u32) {
            let t = f64::from(i) / 60.0;
            let d = dirs[(i as usize / 60) % dirs.len()];
            p[0] += d[0] * 0.3 / 60.0;
            p[2] += d[1] * 0.3 / 60.0;
            assert!(c.bear(&bear(t, p, true)).is_empty());
        }
    }

    #[test]
    fn a_walking_bear_makes_progress() {
        let mut c = PhysicsChecks::default();
        for i in 0..(30 * 60) {
            let t = f64::from(i) / 60.0;
            assert!(c
                .bear(&bear(t, [t as f32 * 1.4, 0.0, 0.0], true))
                .is_empty());
        }
        // No stick: a bear that stands still is not "no progress".
        let mut c = PhysicsChecks::default();
        for i in 0..(30 * 60) {
            let t = f64::from(i) / 60.0;
            assert!(c.bear(&bear(t, [0.0; 3], false)).is_empty());
        }
    }

    #[test]
    fn bodies() {
        let mut c = PhysicsChecks::default();
        let body = |id, pos, vel, floor| BodySample {
            id,
            name: format!("body{id}"),
            pos,
            velocity: vel,
            floor,
        };
        let list = vec![
            body(1, [0.0, 5.0, 0.0], [0.0; 3], Some(5.0)),
            body(2, [0.0, 3.0, 0.0], [0.0; 3], Some(5.0)),
            body(3, [0.0, 9.0, 0.0], [100.0, 0.0, 0.0], Some(5.0)),
            body(4, [f32::NAN, 9.0, 0.0], [0.0; 3], None),
            body(5, [0.0, 4.8, 0.0], [0.0; 3], Some(5.0)),
        ];
        let found = c.bodies(1.0, &list);
        let kinds: Vec<_> = found.iter().map(|s| (s.what.as_str(), s.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                ("body2", SpotKind::BodyBelowFloor),
                ("body3", SpotKind::BodyTooFast),
                ("body4", SpotKind::BodyNotFinite),
            ]
        );
        // The same bodies give no new spots.
        assert!(c.bodies(2.0, &list).is_empty());
    }
}

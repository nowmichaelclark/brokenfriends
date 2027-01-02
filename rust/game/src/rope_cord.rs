//! The drawn rope while the spike flies and while it comes back, with no Godot
//! types (`plan/rope.md`). It is a line of points with weight: it trails behind
//! the spike, falls, lies on the ground, and the bear hauls it in with the spike
//! at its end. It is only the look. The rules of `rope.rs` say when the spike
//! holds and when it is back, so this line never moves the bear and never
//! changes a time.
//!
//! The method is a chain of Verlet points in small steps. Each point also stays
//! as near to the fixed ends as its piece of rope lets it (hub wiki,
//! `Background/Rope simulation`, "Long range attachments"), so a light rope with
//! a heavy spike does not stretch.

use crate::climb::Surface;
use glam::Vec3;

/// The number of points of a rope between the bear and its spike.
pub const POINTS: usize = 26;
/// The small steps in one physics step.
const SMALL_STEPS: usize = 6;
/// The passes over all pieces in each small step.
const PASSES: usize = 4;
/// The spike moves this part of the way that a point of the rope moves when the
/// two pull at each other: it is heavier.
const SPIKE_GIVES: f32 = 0.12;
/// The gravity on the rope, in m/s each second.
const GRAVITY: f32 = 9.8;
/// The part of its speed that a point keeps in 1/60 s: the drag of the air.
const KEEPS: f32 = 0.985;
/// The part of its speed that a point keeps in 1/60 s on the ground.
const KEEPS_ON_GROUND: f32 = 0.6;
/// A free point never goes faster than the paws haul the rope in and a little
/// more, or than this, in m/s. Without the limit, each pull adds to the one
/// before, and the spike shoots past the bear.
const HAULED_PART: f32 = 1.1;
const FREE_MS: f32 = 6.0;
/// The same for a rope that hangs from its spike, with a free end.
const FALLS_MS: f32 = 9.0;
/// It flies up no faster than this by itself, in m/s: a heavy rope that a bear
/// pulls up over an edge stops with the bear, and does not go on over its head.
const FLIES_UP_MS: f32 = 1.5;
/// The rope lies this far over the rock, in metres.
const LIES_AT: f32 = 0.02;

/// The rope from the spike (the first point) to the paw (the last point).
#[derive(Clone, Debug, PartialEq)]
pub struct Cord {
    points: Vec<Vec3>,
    last: Vec<Vec3>,
    /// The length of the rope in the last step.
    long: Option<f32>,
}

impl Cord {
    /// A rope at rest along this line, from the spike to the paw.
    pub fn along(line: &[Vec3]) -> Option<Cord> {
        Cord::of(line, POINTS)
    }

    /// The same with this number of points.
    pub fn of(line: &[Vec3], points: usize) -> Option<Cord> {
        let points = resample(line, points.max(2))?;
        Some(Cord {
            last: points.clone(),
            points,
            long: None,
        })
    }

    /// The points of the rope, from the spike to the paw.
    pub fn points(&self) -> &[Vec3] {
        &self.points
    }

    /// Where the spike is.
    pub fn spike(&self) -> Vec3 {
        self.points[0]
    }

    /// The way that the spike points: away from its rope.
    pub fn spike_way(&self) -> Vec3 {
        (self.points[0] - self.points[2]).normalize_or(-Vec3::Y)
    }

    /// Gives the spike this velocity, and the rope behind it less and less of
    /// it. `dt` is the length of a step.
    pub fn kick(&mut self, velocity: Vec3, dt: f32) {
        let n = self.points.len() - 1;
        self.push(dt, |i| velocity * (1.0 - i as f32 / n as f32));
    }

    /// Gives each point the velocity that `of` says.
    pub fn push(&mut self, dt: f32, of: impl Fn(usize) -> Vec3) {
        let small = dt / SMALL_STEPS as f32;
        for (i, last) in self.last.iter_mut().enumerate() {
            *last = self.points[i] - of(i) * small;
        }
    }

    /// The farthest that a point goes in one step of this length, in metres.
    pub fn moves(&self) -> f32 {
        let far = self
            .points
            .iter()
            .zip(&self.last)
            .map(|(a, b)| a.distance(*b));
        far.fold(0.0, f32::max) * SMALL_STEPS as f32
    }

    /// One step. `spike` is the place of the spike, or `None` if it falls and
    /// hangs free. `paw` is the other end, or `None` if nobody holds it. `long` is
    /// the rope between the two.
    pub fn step(
        &mut self,
        surface: &mut impl Surface,
        spike: Option<Vec3>,
        paw: impl Into<Option<Vec3>>,
        long: f32,
        dt: f32,
    ) {
        let paw = paw.into();
        let n = self.points.len() - 1;
        let piece = long.max(0.05) / n as f32;
        let small = dt / SMALL_STEPS as f32;
        let keeps = KEEPS.powf(60.0 * small);
        let hauls = self.long.map_or(0.0, |was| (was - long) / dt.max(1e-4));
        self.long = Some(long);
        let fastest = match spike {
            // A rope that nobody holds only falls. Its own pull never shoots it away.
            Some(_) if paw.is_none() => FALLS_MS * small,
            Some(_) => f32::INFINITY,
            None => (HAULED_PART * hauls).max(FREE_MS) * small,
        };
        let up = match (spike, paw) {
            (Some(_), None) => FLIES_UP_MS * small,
            _ => f32::INFINITY,
        };
        let before = self.points.clone();
        let (spike_from, paw_from) = (self.points[0], self.points[n]);
        for s in 1..=SMALL_STEPS {
            let part = s as f32 / SMALL_STEPS as f32;
            for i in 0..=n {
                let now = self.points[i];
                let mut goes = (now - self.last[i]) * keeps - Vec3::Y * (GRAVITY * small * small);
                goes.y = goes.y.min(up);
                self.points[i] += goes.clamp_length_max(fastest);
                self.last[i] = now;
            }
            if let Some(paw) = paw {
                self.points[n] = paw_from.lerp(paw, part);
            }
            if let Some(at) = spike {
                self.points[0] = spike_from.lerp(at, part);
            }
            for _ in 0..PASSES {
                for i in 0..n {
                    let way = self.points[i + 1] - self.points[i];
                    let far = way.length();
                    // A rope does not push.
                    if far <= piece {
                        continue;
                    }
                    let back = way * ((far - piece) / far);
                    let gives = |k: usize| match k {
                        0 if spike.is_some() => 0.0,
                        0 => SPIKE_GIVES,
                        k if k == n && paw.is_some() => 0.0,
                        _ => 1.0,
                    };
                    let (a, b) = (gives(i), gives(i + 1));
                    let all = (a + b).max(1e-6);
                    self.points[i] += back * (a / all);
                    self.points[i + 1] -= back * (b / all);
                }
            }
            for i in 0..=n {
                if paw.is_some() {
                    let end = self.points[n];
                    self.points[i] = near(self.points[i], end, piece * (n - i) as f32);
                }
                if let (Some(_), true) = (spike, i > 0 && (i < n || paw.is_none())) {
                    self.points[i] = near(self.points[i], self.points[0], piece * i as f32);
                }
            }
            let free = match (spike, paw) {
                (None, _) => 0..1,
                (Some(_), None) => 1..n + 1,
                _ => 0..0,
            };
            for i in free {
                let goes = self.points[i] - self.last[i];
                self.points[i] = self.last[i] + goes.clamp_length_max(fastest);
            }
        }
        // The rock stops each point that went into it in this step.
        for (i, &from) in before.iter().enumerate() {
            if i == 0 && spike.is_some() || i == n && paw.is_some() {
                continue;
            }
            let to = self.points[i];
            let way = to - from;
            let long = way.length();
            if long < 1e-5 {
                continue;
            }
            let Some(hit) = surface.cast(from, to + way * (LIES_AT / long)) else {
                continue;
            };
            let speed = to - self.last[i];
            let place = hit.point + hit.normal * LIES_AT;
            // What is left of the way goes along the rock.
            let rest = to - place;
            let along = rest - hit.normal * rest.dot(hit.normal);
            let at = place + along * 0.8;
            let slides = (speed - hit.normal * speed.dot(hit.normal))
                * KEEPS_ON_GROUND.powf(1.0 / SMALL_STEPS as f32);
            self.points[i] = at;
            self.last[i] = at - slides;
        }
    }
}

/// `at`, but at most `far` from `end`.
fn near(at: Vec3, end: Vec3, far: f32) -> Vec3 {
    let way = at - end;
    let long = way.length();
    if long > far {
        end + way * (far / long)
    } else {
        at
    }
}

/// Puts the points at equal distances along a line.
pub fn resample(line: &[Vec3], points: usize) -> Option<Vec<Vec3>> {
    let (&first, &end) = (line.first()?, line.last()?);
    let long: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut out = vec![first; points];
    if long < 1e-4 {
        return Some(out);
    }
    let (mut k, mut gone) = (0, 0.0);
    for (i, point) in out.iter_mut().enumerate() {
        let want = long * i as f32 / (points - 1) as f32;
        while k + 2 < line.len() && gone + line[k].distance(line[k + 1]) < want {
            gone += line[k].distance(line[k + 1]);
            k += 1;
        }
        let piece = line[k].distance(line[k + 1]).max(1e-6);
        *point = line[k].lerp(line[k + 1], ((want - gone) / piece).clamp(0.0, 1.0));
    }
    out[points - 1] = end;
    Some(out)
}

/// Goes from the line of a cord to a different line: `k` is 0 for the cord and 1
/// for the other line. Both go from the spike to the bear.
pub fn blend(cord: &Cord, line: &[Vec3], k: f32) -> Vec<Vec3> {
    match resample(line, cord.points.len()) {
        Some(to) => cord
            .points
            .iter()
            .zip(to)
            .map(|(a, b)| a.lerp(b, k.clamp(0.0, 1.0)))
            .collect(),
        None => cord.points.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rope::tests::Rock;

    const DT: f32 = 1.0 / 60.0;

    fn length(cord: &Cord) -> f32 {
        cord.points()
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum::<f32>()
    }

    fn air() -> Rock<impl Fn(Vec3) -> f32> {
        Rock::new(|_: Vec3| -1.0)
    }

    #[test]
    fn a_rope_behind_a_spike_that_flies_is_not_a_straight_line() {
        let paw = Vec3::new(0.0, 1.0, 0.0);
        let mut cord = Cord::along(&[paw, paw]).unwrap();
        let mut rock = air();
        for i in 1..=30 {
            let far = i as f32 / 30.0 * 8.0;
            let spike = paw + Vec3::new(far, 0.6 * far, 0.0);
            cord.step(&mut rock, Some(spike), paw, spike.distance(paw) * 1.08, DT);
        }
        let (a, b) = (cord.points()[0], cord.points()[POINTS - 1]);
        let low = cord
            .points()
            .iter()
            .enumerate()
            .map(|(i, p)| a.lerp(b, i as f32 / (POINTS - 1) as f32).y - p.y)
            .fold(f32::MIN, f32::max);
        assert!((0.15..2.0).contains(&low), "it hangs {low} m low");
        assert!((length(&cord) - a.distance(b) * 1.08).abs() < 0.6);
    }

    #[test]
    fn a_heavy_spike_does_not_stretch_the_rope_and_comes_to_the_paw() {
        let paw = Vec3::ZERO;
        let mut cord = Cord::along(&[Vec3::new(4.0, 7.0, 0.0), paw]).unwrap();
        let mut rock = air();
        let start = cord.spike().length();
        cord.kick(Vec3::new(-3.0, -2.0, 0.0), DT);
        let steps = 60;
        let mut before = cord.spike();
        for i in 1..=steps {
            let long = start * (1.0 - i as f32 / steps as f32) + 0.2;
            cord.step(&mut rock, None, paw, long, DT);
            let now = length(&cord);
            assert!(now < long * 1.12 + 0.2, "step {i}: {now} of {long} m");
            assert!(cord.spike().distance(paw) < long + 0.01);
            assert!(cord.spike().distance(before) < 0.5, "a jump in step {i}");
            before = cord.spike();
        }
        assert!(cord.spike().distance(paw) < 0.25, "{}", cord.spike());
    }

    #[test]
    fn a_hanging_rope_does_not_fly_over_the_bear_that_jumps_up_with_it() {
        let mut rock = air();
        let start = Vec3::ZERO;
        let mut cord = Cord::of(&[start, Vec3::new(0.0, -9.0, 0.0)], 90).unwrap();
        for i in 1..=60 {
            // Up 1 m in 0.2 s, and then the bear stands.
            let at = start + Vec3::Y * (i as f32 / 12.0).min(1.0);
            cord.step(&mut rock, Some(at), None, 9.0, DT);
            let high = cord.points().iter().map(|v| v.y - at.y).fold(0.0, f32::max);
            assert!(high < 0.25, "step {i}: {high} m over the paws");
        }
    }

    #[test]
    fn the_spike_comes_no_faster_than_the_paws_haul_it_in() {
        // On the ground: a spike high in a wall, and the paw low.
        let paw = Vec3::new(0.0, 0.3, 0.0);
        let mut rock = Rock::new(|v: Vec3| -v.y);
        for speed in [8.0, 14.0, 20.0] {
            let mut cord = Cord::along(&[Vec3::new(5.0, 4.7, 0.0), paw]).unwrap();
            cord.kick(Vec3::new(-3.0, -2.0, 0.0), DT);
            let mut long = cord.spike().distance(paw) + 0.2;
            let mut before = cord.spike();
            while long > 0.4 {
                long -= speed * DT;
                cord.step(&mut rock, None, paw, long, DT);
                let now = before.distance(cord.spike()) / DT;
                assert!(now < 1.2 * speed + 1.0, "{now} m/s at {speed} m/s");
                before = cord.spike();
            }
            assert!(before.distance(paw) < 0.45);
        }
    }

    #[test]
    fn a_rope_that_falls_lies_on_the_ground() {
        let mut rock = Rock::new(|v: Vec3| -v.y);
        let paw = Vec3::new(0.0, 0.3, 0.0);
        let mut cord = Cord::along(&[Vec3::new(5.0, 2.0, 0.0), paw]).unwrap();
        for _ in 0..150 {
            cord.step(&mut rock, None, paw, 5.6, DT);
        }
        for p in cord.points() {
            assert!(p.y > -0.01, "{p} is in the ground");
        }
        assert!(cord.spike().y < 0.06, "{}", cord.spike());
        // It lies still.
        let was = cord.clone();
        cord.step(&mut rock, None, paw, 5.6, DT);
        for (a, b) in was.points().iter().zip(cord.points()) {
            assert!(a.distance(*b) < 0.02, "{a} {b}");
        }
    }

    #[test]
    fn a_cord_goes_softly_into_another_line() {
        let cord = Cord::along(&[Vec3::ZERO, Vec3::X * 3.0]).unwrap();
        let line = [Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0), Vec3::X * 3.0];
        assert_eq!(blend(&cord, &line, 0.0), cord.points());
        let end = blend(&cord, &line, 1.0);
        assert!(end.iter().any(|p| p.y > 0.9));
        assert_eq!(end[POINTS - 1], Vec3::X * 3.0);
    }
}

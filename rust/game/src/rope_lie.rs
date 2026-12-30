//! How the drawn rope lies on the rock, with no Godot types. The rules of
//! `rope.rs` only know the bends. Between two bends, the drawn rope is tight
//! over all that sticks out, thus it goes softly over an edge. A loose rope
//! lies on the ground.

use crate::climb::Surface;
use crate::rope::Planted;
use glam::{Vec2, Vec3};

/// The distance between two looks at the rock, in metres.
const LOOK_EVERY: f32 = 0.3;
/// The most looks for one piece of rope.
const MOST_LOOKS: usize = 40;
/// How far a look goes out of the rock and into it, in metres.
const LOOK_OUT: f32 = 1.2;
const LOOK_IN: f32 = 0.9;

/// A fixed place of the rope and the way out of the rock there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pin {
    pub at: Vec3,
    pub out: Vec3,
}

/// The height of the rock over `p`, along `out`. `None`: no rock is near.
fn rock_over(surface: &mut impl Surface, p: Vec3, out: Vec3, radius: f32) -> Option<f32> {
    let hit = surface.cast(p + out * LOOK_OUT, p - out * LOOK_IN)?;
    Some((hit.point - p).dot(out) + radius)
}

/// A pin that stands off the rock comes down onto it.
pub fn settle(surface: &mut impl Surface, pin: Pin, radius: f32) -> Pin {
    let down = rock_over(surface, pin.at, pin.out, radius).unwrap_or(0.0);
    Pin {
        at: pin.at + pin.out * down.clamp(-0.6, 0.1),
        ..pin
    }
}

/// The tight rope from `a` to `b` over the rock between them. Gives the
/// points after `a`, with `b` as the last one.
pub fn tight(surface: &mut impl Surface, a: Pin, b: Pin, radius: f32) -> Vec<Vec3> {
    let way = b.at - a.at;
    let long = way.length();
    let along = way.normalize_or(Vec3::X);
    let n = ((long / LOOK_EVERY).ceil() as usize).clamp(1, MOST_LOOKS);
    let out = a.out + b.out;
    let out = (out - along * out.dot(along)).normalize_or(along.any_orthonormal_vector());
    // The highest places so far, as (way along, height): the upper hull.
    let mut hull: Vec<(Vec2, Vec3)> = vec![(Vec2::ZERO, a.at)];
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let p = a.at + way * t;
        let next = if i == n {
            (Vec2::new(long, 0.0), b.at)
        } else {
            let Some(high) = rock_over(surface, p, out, radius) else {
                continue;
            };
            (Vec2::new(t * long, high), p + out * high)
        };
        while hull.len() > 1 {
            let (o, q) = (hull[hull.len() - 2].0, hull[hull.len() - 1].0);
            // The last place is below the line: the rope does not touch it.
            if (q - o).perp_dot(next.0 - o) < 0.0 {
                break;
            }
            hull.pop();
        }
        hull.push(next);
    }
    hull.into_iter().skip(1).map(|(_, at)| at).collect()
}

/// Makes each corner of the line round, as a thick rope is.
fn round(line: &[Vec3]) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(line.len() * 3);
    out.extend(line.first());
    for w in line.windows(3) {
        let (a, at, b) = (w[0], w[1], w[2]);
        let (back, on) = (a - at, b - at);
        if back.angle_between(-on) < 0.1 {
            out.push(at);
            continue;
        }
        let from = at + back * (ROUND_M / back.length().max(1e-3)).min(0.45);
        let to = at + on * (ROUND_M / on.length().max(1e-3)).min(0.45);
        for t in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            out.push(from.lerp(at, t).lerp(at.lerp(to, t), t));
        }
    }
    if line.len() > 1 {
        out.extend(line.last());
    }
    out
}

/// A loose rope from `a` to `b`: it hangs down in the middle, and it lies on
/// the ground where it comes to it. Gives the points after `a`, without `b`.
pub fn loose(surface: &mut impl Surface, a: Vec3, b: Vec3, radius: f32) -> Vec<Vec3> {
    let long = a.distance(b);
    let n = ((long / LOOK_EVERY).ceil() as usize).clamp(1, MOST_LOOKS);
    (1..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let p = a.lerp(b, t);
            let low = p.y - (t * (1.0 - t) * long).min(1.2);
            let from = p + Vec3::Y * 0.6;
            let ground = surface
                .cast(from, Vec3::new(p.x, low - 0.1, p.z))
                .map_or(f32::MIN, |hit| hit.point.y + radius);
            Vec3::new(p.x, low.max(ground), p.z)
        })
        .collect()
}

/// The drawn rope from the spike to the bear. The part between the bends is
/// made again only when a bend changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    bends: Vec<Vec3>,
    line: Vec<Vec3>,
    last: Option<Pin>,
}

/// How far the middle of the rope is over the rock, in metres: more than half
/// its thickness, because the rope is drawn wider at a distance.
const LIES_AT: f32 = 0.022;
/// The rope looks for rock this far after its last bend, in metres.
const AFTER_BEND: f32 = 1.5;
/// A corner of the rope starts to turn this far before it, in metres.
const ROUND_M: f32 = 0.16;

impl Laid {
    /// Gives the points of the rope up to the last one before the bear, and
    /// true if a loose rope lies on the ground.
    pub fn lay(
        &mut self,
        surface: &mut impl Surface,
        planted: &Planted,
        body: Vec3,
        tight_now: bool,
    ) -> (Vec<Vec3>, bool) {
        let bends: Vec<Vec3> = planted.line.pins().collect();
        if bends != self.bends || self.last.is_none() {
            let mut last = Pin {
                at: bends[0],
                out: planted.hit.normal,
            };
            self.line = vec![last.at];
            for (at, out) in bends.iter().skip(1).zip(planted.line.outs()) {
                let next = settle(surface, Pin { at: *at, out }, LIES_AT);
                self.line.extend(tight(surface, last, next, LIES_AT));
                last = next;
            }
            self.last = Some(last);
            self.bends = bends;
        }
        let mut line = self.line.clone();
        let Some(last) = self.last else {
            return (line, false);
        };
        if !planted.on_bear {
            return (line, false);
        }
        if !tight_now && !planted.hanging {
            line.extend(loose(surface, last.at, body, LIES_AT));
            return (line, true);
        }
        if self.bends.len() > 1 {
            let way = body - last.at;
            let far = way.length().min(AFTER_BEND);
            let end = Pin {
                at: last.at + way.normalize_or(-Vec3::Y) * far,
                out: last.out,
            };
            // The end of this part shows which way the last corner turns.
            line.extend(tight(surface, last, end, LIES_AT));
        }
        (round(&line), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rope::tests::Rock;

    fn pin(x: f32, y: f32, out: Vec3) -> Pin {
        Pin {
            at: Vec3::new(x, y, 0.0),
            out,
        }
    }

    #[test]
    fn a_tight_rope_lies_softly_on_a_round_hill() {
        // A round hill with its top at 0, and pins at both sides of it.
        let hill = |v: Vec3| 4.0 - (v - Vec3::new(0.0, -4.0, 0.0)).length();
        let mut rock = Rock::new(hill);
        let side = |x: f32| (16.0f32 - x * x).sqrt() - 4.0;
        let a = pin(-2.5, side(-2.5) + 0.01, Vec3::new(-0.6, 0.8, 0.0));
        let b = pin(2.5, side(2.5) + 0.01, Vec3::new(0.6, 0.8, 0.0));
        let line = tight(&mut rock, a, b, 0.01);
        assert!(line.len() > 8, "{}", line.len());
        let mut last = a.at;
        let mut way = b.at - a.at;
        for (i, p) in line.iter().enumerate() {
            let deep = hill(*p);
            assert!((-0.06..0.02).contains(&deep), "{p} is {deep} in the rock");
            let next = *p - last;
            if i > 0 {
                assert!(way.angle_between(next) < 0.3, "a sharp corner at {p}");
            }
            (way, last) = (next, *p);
        }
    }

    #[test]
    fn a_tight_rope_is_straight_over_a_hollow() {
        let mut rock = Rock::new(|v: Vec3| 0.3 * v.x.abs().min(1.0) - 0.3 - v.y);
        let (a, b) = (pin(-2.0, 0.01, Vec3::Y), pin(2.0, 0.01, Vec3::Y));
        let line = tight(&mut rock, a, b, 0.01);
        assert!(line.iter().all(|p| p.y.abs() < 0.05), "{line:?}");
    }

    #[test]
    fn a_corner_of_the_rope_is_round() {
        let line = round(&[Vec3::NEG_X, Vec3::ZERO, Vec3::NEG_Y]);
        for w in line.windows(3) {
            let turn = (w[1] - w[0]).angle_between(w[2] - w[1]);
            assert!(turn < 0.7, "{turn} at {}", w[1]);
        }
        assert_eq!((line[0], line[line.len() - 1]), (Vec3::NEG_X, Vec3::NEG_Y));
    }

    #[test]
    fn a_bend_in_the_air_comes_down_onto_the_rock() {
        let mut rock = Rock::new(|v: Vec3| -v.y);
        let low = settle(&mut rock, pin(0.0, 0.4, Vec3::Y), 0.01);
        assert!((low.at.y - 0.01).abs() < 0.01, "{low:?}");
    }

    #[test]
    fn a_loose_rope_lies_on_the_ground() {
        let mut rock = Rock::new(|v: Vec3| -v.y);
        let line = loose(&mut rock, Vec3::Y * 0.02, Vec3::new(8.0, 0.2, 0.0), 0.01);
        assert!(line.iter().all(|p| p.y > 0.0), "{line:?}");
        let on = line.iter().filter(|p| p.y < 0.03).count();
        assert!(on > line.len() / 2, "{on} of {}", line.len());
    }
}

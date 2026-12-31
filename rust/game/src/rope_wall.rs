//! The rappel: a bear on its rope with its feet on a wall, with no Godot types
//! (`plan/rope.md`, "Down a wall"). The legs hold the body off the rock, the feet
//! walk, and a bound pushes off while the rope runs through the paws. The rope
//! itself is in `rope.rs`, and `bear/rope_glue.rs` moves the body.

use crate::climb::{Hit, Surface};
use glam::{Vec2, Vec3};

/// The tuning values of the rappel. Lengths are in metres, times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallParams {
    /// The legs hold the middle of the bear this far from the rock.
    pub stand_off: f32,
    /// How hard the legs push, in m/s each second for each metre, and how much
    /// they brake, in 1/s.
    pub legs: f32,
    pub legs_brake: f32,
    /// The feet step to the side at this speed, in m/s.
    pub side_speed: f32,
    /// The most that the feet push along the rock, in m/s each second. A bear
    /// that stands well beside its rope slides back below it.
    pub grip: f32,
    /// A bound pushes off the rock at this speed, in m/s.
    pub bound_kick: f32,
    /// The rope runs through the paws at this speed in a bound, in m/s.
    pub bound_speed: f32,
    /// A bound comes back to the rock this fast, in m/s each second. A long rope
    /// alone would take seconds.
    pub bound_back: f32,
    /// The feet are on the rock this long between two bounds.
    pub bound_rest: f32,
    /// The bear goes over an edge backwards in this time.
    pub over_seconds: f32,
}

impl Default for WallParams {
    fn default() -> WallParams {
        WallParams {
            stand_off: 0.23,
            legs: 160.0,
            legs_brake: 18.0,
            side_speed: 0.8,
            grip: 6.0,
            bound_kick: 2.1,
            bound_speed: 3.4,
            bound_back: 6.5,
            bound_rest: 0.16,
            over_seconds: 0.85,
        }
    }
}

/// The feet look for the rock this much farther than they stand, in metres.
const LOOKS_M: f32 = 0.14;
/// A bound that finds no rock again ends after this time.
const BOUND_ENDS_S: f32 = 1.3;

/// The feet of a bear that hangs at a wall.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallFeet {
    /// The time since the bear pushed off, or `None` if its feet are on the
    /// rock.
    bound: Option<f32>,
    /// The time that the feet are on the rock.
    stands: f32,
}

/// What the wall does in one step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallStep {
    /// The push of the legs and the feet, in m/s each second.
    pub push: Vec3,
    /// The speed that a bound adds at once, in m/s.
    pub kick: Vec3,
    /// The speed down the rope that the bound asks for, in m/s.
    pub runs: Option<f32>,
    /// The feet came back to the rock in this step.
    pub lands: bool,
}

impl WallFeet {
    /// Tells if the bear is in the air between two steps on the rock.
    pub fn is_bounding(&self) -> bool {
        self.bound.is_some()
    }

    /// The bear is off the wall, or off the rope.
    pub fn leave(&mut self) {
        *self = WallFeet::default();
    }

    /// One step of a bear that hangs. `rock` is the normal of the wall at the
    /// feet and how far the middle of the bear is from it, or `None` with no wall
    /// near. `wish` is the stick, in the world (x, z). `down`: the player lets the
    /// rope out. `bounds`: the player wants to go in bounds.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        rock: Option<(Vec3, f32)>,
        velocity: Vec3,
        wish: Vec2,
        down: bool,
        bounds: bool,
        dt: f32,
        p: &WallParams,
    ) -> WallStep {
        let mut out = WallStep::default();
        let Some((n, far)) = rock else {
            self.stands = 0.0;
            if let Some(time) = &mut self.bound {
                *time += dt;
                if *time > BOUND_ENDS_S {
                    self.bound = None;
                } else if down {
                    out.runs = Some(p.bound_speed);
                }
            }
            return out;
        };
        let flat = Vec3::new(n.x, 0.0, n.z).normalize_or(n);
        let into = velocity.dot(n);
        if let Some(time) = &mut self.bound {
            *time += dt;
            // The way out has no rock at the feet. On the way back, they take it.
            if into > 0.05 || (*time < 0.12 && far > 0.8 * p.stand_off) {
                out.push = -flat * p.bound_back;
                out.runs = down.then_some(p.bound_speed);
                return out;
            }
            if far > p.stand_off + 0.03 {
                out.push = -flat * p.bound_back;
                out.runs = down.then_some(p.bound_speed);
                return out;
            }
            self.bound = None;
            self.stands = 0.0;
            out.lands = true;
        }
        self.stands += dt;
        if down && bounds && self.stands > p.bound_rest {
            self.bound = Some(0.0);
            out.kick = flat * (p.bound_kick - into).max(0.0);
            out.runs = Some(p.bound_speed);
            return out;
        }
        // The legs push only, and they are soft at the end of their way.
        let push = p.legs * (p.stand_off - far) - p.legs_brake * into;
        out.push = n * push.clamp(0.0, 60.0);
        // The feet step to the side, or hold the bear where it is.
        let side = Vec3::new(flat.z, 0.0, -flat.x);
        let asks = (wish.x * side.x + wish.y * side.z) * p.side_speed;
        let more = (asks - velocity.dot(side)) / dt.max(1e-3);
        out.push += side * (0.35 * more).clamp(-p.grip, p.grip);
        out
    }

    /// The pull back to the rock while the bear flies out of its reach. `n` is
    /// the last wall.
    pub fn comes_back(&self, n: Vec3, p: &WallParams) -> Vec3 {
        if self.bound.is_some() {
            -Vec3::new(n.x, 0.0, n.z).normalize_or_zero() * p.bound_back
        } else {
            Vec3::ZERO
        }
    }
}

/// Finds the wall at the feet: straight ahead of the last normal, or around the
/// bear if it has none. Gives the normal and the distance. This uses 1 to 5 ray
/// casts.
pub fn find_wall(
    surface: &mut impl Surface,
    body: Vec3,
    last: Option<Vec3>,
    ahead: Vec3,
    p: &WallParams,
) -> Option<(Vec3, f32)> {
    let far = p.stand_off + LOOKS_M;
    let mut look = |way: Vec3| -> Option<(Vec3, f32)> {
        let way = Vec3::new(way.x, 0.0, way.z).normalize_or_zero();
        if way == Vec3::ZERO {
            return None;
        }
        // The feet are a little lower than the middle.
        let from = body - Vec3::Y * 0.05;
        let hit = surface.cast(from, from + way * far)?;
        (hit.normal.y.abs() < 0.75).then(|| {
            let off = (from - hit.point).dot(hit.normal);
            (hit.normal, off.max(0.0))
        })
    };
    match last {
        Some(n) => look(-n),
        None => {
            let side = ahead.cross(Vec3::Y);
            [ahead, side, -side, -ahead].into_iter().find_map(look)
        }
    }
}

/// The way over an edge, backwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Over {
    /// The middle of the bear at the end: at the wall below the edge.
    pub to: Vec3,
    /// The normal of the wall.
    pub wall: Vec3,
    /// The way out over the edge.
    pub out: Vec3,
}

/// Looks for an edge near a bear that stands: a place where the ground ends, with
/// a wall below. `feet` is where it stands. `ways` are the directions to look in,
/// the best one first. This uses at most 6 ray casts for each way.
pub fn find_edge(
    surface: &mut impl Surface,
    feet: Vec3,
    ways: impl IntoIterator<Item = Vec3>,
    max_slope: f32,
    p: &WallParams,
) -> Option<Over> {
    /// The drop must be this deep, in metres.
    const DEEP_M: f32 = 1.0;
    /// The middle of the bear ends this far below the edge.
    const LOW_M: f32 = 0.42;
    let up = feet + Vec3::Y * 0.2;
    for way in ways {
        let way = Vec3::new(way.x, 0.0, way.z).normalize_or_zero();
        if way == Vec3::ZERO {
            continue;
        }
        for far in [0.22, 0.42, 0.62, 0.82, 1.02] {
            let out = up + way * far;
            // No rock on the way out.
            if surface.cast(up, out).is_some() {
                break;
            }
            let ground = surface.cast(out, out - Vec3::Y * (0.2 + DEEP_M));
            if ground.is_some_and(|hit: Hit| hit.normal.y >= max_slope.cos()) {
                continue;
            }
            // Back to the wall, from out in the air.
            let low = feet + way * (far + 0.25) - Vec3::Y * LOW_M;
            let Some(wall) = surface.cast(low, low - way * (far + 0.8)) else {
                continue;
            };
            if wall.normal.y.abs() > 0.75 || wall.normal.dot(way) < 0.3 {
                continue;
            }
            let flat = Vec3::new(wall.normal.x, 0.0, wall.normal.z).normalize_or(way);
            return Some(Over {
                to: wall.point + flat * p.stand_off,
                wall: wall.normal,
                out: way,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rope::tests::Rock;
    use crate::rope::{Line, RopeParams};

    const DT: f32 = 1.0 / 60.0;

    /// A bear on a rope of `long` metres down a wall at x = 0, with the air at
    /// x > 0. Gives the places of its middle and the number of landings.
    fn goes(long: f32, down: bool, bounds: bool, wish: Vec2, seconds: f32) -> (Vec<Vec3>, usize) {
        let p = WallParams::default();
        let rope = RopeParams::default();
        let mut rock = Rock::new(|v: Vec3| -v.x);
        let hit = Hit {
            point: Vec3::ZERO,
            normal: Vec3::X,
            id: 0,
        };
        let mut body = Vec3::new(p.stand_off, -long, 0.0);
        let mut line = Line::new(&hit, body, &rope);
        let (mut v, mut reel) = (Vec3::ZERO, 0.0f32);
        let mut feet = WallFeet::default();
        let mut wall = Some(Vec3::X);
        let (mut way, mut lands) = (Vec::new(), 0);
        for _ in 0..(seconds / DT) as usize {
            let at = find_wall(&mut rock, body, wall, -Vec3::X, &p);
            let s = feet.step(at, v, wish, down, bounds, DT, &p);
            let mut push = s.push;
            if at.is_none() {
                push += feet.comes_back(Vec3::X, &p);
            }
            wall = Some(Vec3::X);
            lands += usize::from(s.lands);
            let asks = s.runs.unwrap_or(if down { rope.down_speed } else { 0.0 });
            reel += (-asks - reel).clamp(-14.0 * DT, 14.0 * DT);
            let swing = line.swing(body, v + s.kick, reel, push, DT, &rope);
            body += swing.travel * DT;
            v = swing.after;
            if body.x < 0.11 {
                body.x = 0.11;
                v.x = v.x.max(0.0);
            }
            way.push(body);
        }
        (way, lands)
    }

    #[test]
    fn the_legs_hold_the_bear_off_the_wall() {
        let (way, _) = goes(5.0, false, false, Vec2::ZERO, 3.0);
        let end = way[way.len() - 1];
        assert!((0.17..0.27).contains(&end.x), "{end}");
        let still = way[way.len() - 2].distance(end);
        assert!(still < 0.002, "it shakes: {still}");
    }

    #[test]
    fn the_bear_walks_down_with_its_feet_on_the_wall() {
        let (way, lands) = goes(1.0, true, false, Vec2::ZERO, 4.0);
        let end = way[way.len() - 1];
        assert!((-7.6..-6.8).contains(&end.y), "{end}");
        assert!(way.iter().all(|b| (0.1..0.3).contains(&b.x)));
        assert_eq!(lands, 0);
    }

    #[test]
    fn bounds_go_faster_and_come_back_to_the_wall() {
        for long in [1.0, 4.0, 8.0] {
            let (way, lands) = goes(long, true, true, Vec2::ZERO, 2.8);
            let end = way[way.len() - 1];
            let down = -end.y - long;
            assert!(down > 1.4 * 1.6 * 2.8, "{long} m: {down} m down");
            let most = way.iter().map(|b| b.x).fold(0.0, f32::max);
            assert!((0.4..1.1).contains(&most), "{long} m: {most} m out");
            assert!((2..=5).contains(&lands), "{long} m: {lands} landings");
            // The paws hold the rope all the way: it is no fall.
            let fastest = way.windows(2).map(|w| (w[0].y - w[1].y) / DT);
            let fastest = fastest.fold(0.0, f32::max);
            assert!(fastest < 4.6, "{long} m: {fastest} m/s down");
        }
    }

    #[test]
    fn the_stick_steps_to_the_side_and_the_feet_hold_there() {
        // The side of a wall that looks to +x is z.
        let (way, _) = goes(6.0, false, false, Vec2::new(0.0, 1.0), 3.0);
        let end = way[way.len() - 1];
        assert!(end.z.abs() > 0.9, "{end}");
        // It does not go round for ever: the rope pulls it back below the spike.
        let (way, _) = goes(6.0, false, false, Vec2::new(0.0, 1.0), 12.0);
        let far = way.iter().map(|b| b.z.abs()).fold(0.0, f32::max);
        assert!(far < 5.0, "{far}");
    }

    #[test]
    fn an_edge_is_found_with_the_wall_below_it() {
        let p = WallParams::default();
        let slope = 50f32.to_radians();
        // Ground at y = 0 for x < 0, a face down to -8.
        let mut rock = Rock::new(|v: Vec3| (-v.x).min(-v.y).max(-8.0 - v.y));
        let feet = Vec3::new(-0.3, 0.0, 0.0);
        let over = find_edge(&mut rock, feet, [Vec3::X], slope, &p).unwrap();
        assert!((over.to.x - p.stand_off).abs() < 0.02, "{}", over.to);
        assert!((-0.5..-0.3).contains(&over.to.y));
        assert!(over.wall.x > 0.9);
        // Not from the middle of the ground, and not over a small step.
        let far = Vec3::new(-2.0, 0.0, 0.0);
        assert_eq!(
            find_edge(&mut rock, far, [Vec3::X, Vec3::Z], slope, &p),
            None
        );
        let mut step = Rock::new(|v: Vec3| (-v.x).min(-v.y).max(-0.5 - v.y));
        assert_eq!(find_edge(&mut step, feet, [Vec3::X], slope, &p), None);
    }
}

//! The best place for a throw that the player does not aim (Mikey, 2027-01-01:
//! "rt without using lt just aims the rope at the best location"), with no Godot
//! types. The bear looks along many lines, up and around, and each rock gets
//! points:
//!
//! - It is ahead on the way of the bear, and near the middle of the look.
//! - It is well up, so the bear can swing below it or climb to it. Half the
//!   reach of the rope is best.
//! - The spike holds there, and does not work loose.
//! - In a fall, the catch is soft: a place that tears the rope out of the paws
//!   is the last one that it takes.
//! - In the air, the lowest part of the swing is over the ground.

use crate::climb::{Hit, Surface};
use crate::rope::{hold_of, Hold, RopeParams};
use crate::rope_sign::{Flight, EARLY_MS};
use glam::{Vec2, Vec3};

/// The bear at the throw.
#[derive(Clone, Copy, Debug)]
pub struct From {
    pub body: Vec3,
    /// Its way over the ground, and the look of the player.
    pub way: Vec2,
    pub look: Vec3,
    pub range: f32,
    /// A bear in the air. `None`: it stands, floats or holds a wall.
    pub flight: Option<Flight>,
}

/// The lines, from the way of the bear: to the sides, in degrees.
const SIDES: [f32; 13] = [
    0.0, 20.0, -20.0, 45.0, -45.0, 70.0, -70.0, 100.0, -100.0, 135.0, -135.0, 165.0, 180.0,
];
/// And up. Nearly straight up, only some of the sides.
const UPS: [f32; 4] = [25.0, 42.0, 58.0, 72.0];
const STEEP_UPS: [f32; 2] = [80.0, 86.0];

/// The best rock that is well over the bear, or `None`.
pub fn best_target(surface: &mut impl Surface, from: &From, p: &RopeParams) -> Option<Hit> {
    let way = from.way.normalize_or(Vec2::X);
    let mut best: Option<(f32, Hit)> = None;
    let mut look = |side: f32, up: f32| {
        let flat = Vec2::from_angle(side.to_radians()).rotate(way);
        let (rise, ahead) = up.to_radians().sin_cos();
        let dir = Vec3::new(flat.x * ahead, rise, flat.y * ahead);
        let Some(hit) = surface.cast(from.body, from.body + dir * from.range) else {
            return;
        };
        let Some(points) = points(surface, from, &hit, dir, p) else {
            return;
        };
        if best.is_none_or(|(most, _)| points > most) {
            best = Some((points, hit));
        }
    };
    for side in SIDES {
        for up in UPS {
            look(side, up);
        }
    }
    for side in [0.0, 90.0, -90.0, 180.0] {
        for up in STEEP_UPS {
            look(side, up);
        }
    }
    best.map(|(_, hit)| hit)
}

/// The points of a place. `None`: the spike does not hold there, or it is not
/// over the bear.
fn points(
    surface: &mut impl Surface,
    from: &From,
    hit: &Hit,
    dir: Vec3,
    p: &RopeParams,
) -> Option<f32> {
    let far = hit.point.distance(from.body);
    let over = hit.point.y - from.body.y;
    let least = if from.flight.is_some() { 0.5 } else { 1.2 };
    if over < least || far < p.shortest.max(1.5) {
        return None;
    }
    let mut points = match hold_of(surface.grip(hit), p) {
        Hold::None => return None,
        Hold::Loose(_) => -1.5,
        Hold::Firm => 0.0,
    };
    // Ahead, and where the player looks.
    let flat = Vec2::new(dir.x, dir.z).normalize_or_zero();
    let steep = dir.y.abs();
    points -= 1.2 * (1.0 - flat.dot(from.way.normalize_or_zero())) * (1.0 - steep * steep);
    points += 0.8 * dir.dot(from.look.normalize_or_zero());
    // Well up, and at half of the reach.
    let up = (over / far.max(0.1)).asin().to_degrees();
    points -= 0.6 * ((up - 52.0) / 40.0).powi(2);
    points -= 0.6 * ((far / from.range.max(1.0) - 0.5) / 0.5).powi(2);
    // Under a roof, nothing is in the way of a swing.
    if hit.normal.y < -0.3 {
        points += 0.4;
    }
    if let Some(flight) = from.flight {
        let pull = flight.pull(hit.point);
        points -= 0.25 * (pull - 6.0).max(0.0);
        if pull + EARLY_MS >= p.grip_speed {
            points -= 4.0;
        }
        // The lowest part of the swing.
        let hang = flight.arrives(hit.point).0.distance(hit.point);
        let start = hit.point + hit.normal * 0.1;
        let low = start - Vec3::Y * (hang + 0.5);
        if surface.cast(start, low).is_some() {
            points -= 0.8;
        }
    }
    Some(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A floor at 0, a roof at `roof`, and a wall at `wall` along x.
    struct Room {
        roof: f32,
        wall: f32,
        grip: f32,
    }

    impl Surface for Room {
        fn cast(&mut self, from: Vec3, to: Vec3) -> Option<Hit> {
            let way = to - from;
            let mut best: Option<(f32, Vec3)> = None;
            for (normal, at) in [
                (Vec3::Y, 0.0),
                (-Vec3::Y, -self.roof),
                (-Vec3::X, -self.wall),
            ] {
                let speed = way.dot(normal);
                if speed < -1e-6 {
                    let t = (at - from.dot(normal)) / speed;
                    if (0.0..=1.0).contains(&t) && best.is_none_or(|(b, _)| t < b) {
                        best = Some((t, normal));
                    }
                }
            }
            best.map(|(t, normal)| Hit {
                point: from + way * t,
                normal,
                id: 1,
            })
        }

        fn grip(&mut self, _: &Hit) -> f32 {
            self.grip
        }
    }

    fn stands(way: Vec2) -> From {
        From {
            body: Vec3::new(0.0, 0.2, 0.0),
            way,
            look: Vec3::new(way.x, -0.2, way.y),
            range: 11.0,
            flight: None,
        }
    }

    fn falls(speed: f32, body: Vec3) -> From {
        let way = Vec2::new(-1.0, 0.0);
        From {
            body,
            way,
            look: Vec3::new(-1.0, -0.2, 0.0),
            range: 11.0,
            flight: Some(Flight {
                from: body,
                velocity: Vec3::new(-2.0, -speed, 0.0),
                gravity: 9.8,
                fastest: 25.0,
                length: 17.0,
                speed: 12.5,
            }),
        }
    }

    #[test]
    fn on_the_ground_it_takes_the_roof_ahead() {
        let mut room = Room {
            roof: 5.0,
            wall: 50.0,
            grip: 1.0,
        };
        let hit = best_target(&mut room, &stands(Vec2::X), &RopeParams::default()).unwrap();
        assert_eq!(hit.normal, -Vec3::Y);
        assert!(hit.point.x > 1.0 && hit.point.z.abs() < 2.5, "{hit:?}");
    }

    #[test]
    fn nothing_over_the_bear_gives_no_place() {
        let mut open = Room {
            roof: 90.0,
            wall: 90.0,
            grip: 1.0,
        };
        let p = RopeParams::default();
        assert_eq!(best_target(&mut open, &stands(Vec2::X), &p), None);
        let mut ice = Room {
            roof: 5.0,
            wall: 50.0,
            grip: 0.0,
        };
        assert_eq!(best_target(&mut ice, &stands(Vec2::X), &p), None);
    }

    #[test]
    fn a_falling_bear_finds_the_wall_behind_it() {
        let mut cliff = Room {
            roof: 900.0,
            wall: 3.0,
            grip: 1.0,
        };
        let from = falls(8.0, Vec3::new(0.0, 60.0, 0.0));
        let hit = best_target(&mut cliff, &from, &RopeParams::default()).unwrap();
        assert_eq!(hit.normal, -Vec3::X);
        assert!(hit.point.y > 60.5, "{hit:?}");
    }

    #[test]
    fn a_fast_fall_takes_a_softer_catch() {
        let p = RopeParams::default();
        let mut cliff = Room {
            roof: 900.0,
            wall: 3.0,
            grip: 1.0,
        };
        let from = falls(12.0, Vec3::new(0.0, 90.0, 0.0));
        let flight = from.flight.unwrap();
        let hit = best_target(&mut cliff, &from, &p).unwrap();
        let steep = cliff
            .cast(from.body, from.body + Vec3::new(3.1, 10.0, 0.0))
            .unwrap();
        assert!(flight.pull(hit.point) <= flight.pull(steep.point) + 1e-3);
    }
}

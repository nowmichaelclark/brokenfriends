//! A bear with no limbs is a round body, so it rolls like a ball back to its
//! limbs (a draft for Mikey, 2026-12-30). No Godot types. Unit tests cover this
//! module; `bear/ball_glue.rs` moves the bear with it.

use glam::{Vec2, Vec3};

/// The bear copies the values from its exported fields (`ball_*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallParams {
    /// The speed that the stick gives on level ground, in m/s.
    pub speed: f32,
    /// How fast the stick changes the speed, in m/s each second.
    pub push: f32,
    /// The part of `push` in the air.
    pub air: f32,
    /// How fast a ball with no stick gets slower, in m/s each second.
    pub drag: f32,
    /// The part of the gravity that a slope gives.
    pub slope: f32,
    /// No slope makes the ball faster than this, in m/s.
    pub top: f32,
    /// The part of the speed that a wall and the ground give back.
    pub bounce: f32,
    /// The part of the jump of the bear that a hop of the ball has.
    pub hop: f32,
}

impl Default for BallParams {
    fn default() -> Self {
        Self {
            speed: 3.2,
            push: 8.0,
            air: 0.3,
            drag: 2.5,
            slope: 0.8,
            top: 9.0,
            bounce: 0.4,
            hop: 0.45,
        }
    }
}

/// One step of the roll. `level` is the speed over the ground, `floor` the
/// normal of the ground (`None` in the air).
pub fn roll_step(
    level: Vec2,
    wish: Vec2,
    floor: Option<Vec3>,
    gravity: f32,
    dt: f32,
    p: &BallParams,
) -> Vec2 {
    let mut v = level;
    let pull = floor.map_or(Vec2::ZERO, |n| {
        Vec2::new(n.x, n.z) * n.y * gravity * p.slope
    });
    if wish.length() > 0.1 {
        let way = wish.normalize();
        // A ball that is faster than the stick asks for keeps its speed.
        let want = way * (p.speed * wish.length().min(1.0)).max(v.dot(way));
        let push = p.push * if floor.is_some() { 1.0 } else { p.air };
        v += (want - v).clamp_length_max(push * dt);
        v += pull * dt;
    } else if floor.is_some() {
        // On a gentle slope, a ball made of cloth stays where it is.
        if pull.length() < p.drag && v.length() < p.drag * dt * 2.0 {
            return Vec2::ZERO;
        }
        v += pull * dt;
        v -= v.clamp_length_max(p.drag * dt);
    }
    v.clamp_length_max(p.top.max(level.length() - p.drag * dt))
}

/// The speed after a wall or a rock with the normal `n`, and how hard the hit
/// is, in m/s.
pub fn off_wall(v: Vec3, n: Vec3, p: &BallParams) -> (Vec3, f32) {
    let into = (-v.dot(n)).max(0.0);
    let back = if into > 1.0 { p.bounce } else { 0.0 };
    (v + n * into * (1.0 + back), into)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn roll(degrees: f32, wish: Vec2, start: Vec2, seconds: f32) -> Vec2 {
        // The ground goes down to +Y of the level plane.
        let a = degrees.to_radians();
        let n = Vec3::new(0.0, a.cos(), a.sin());
        let p = BallParams::default();
        (0..(seconds / DT) as usize).fold(start, |v, _| roll_step(v, wish, Some(n), 14.0, DT, &p))
    }

    #[test]
    fn the_stick_rolls_it_at_the_speed_of_a_jog() {
        let v = roll(0.0, Vec2::X, Vec2::ZERO, 1.0);
        assert!((v.x - 3.2).abs() < 0.05, "{v}");
        // It stops by itself, and stays on a gentle slope.
        assert_eq!(roll(4.0, Vec2::ZERO, v, 3.0), Vec2::ZERO);
    }

    #[test]
    fn a_hill_makes_it_faster_and_it_can_go_up_one() {
        let down = roll(25.0, Vec2::Y, Vec2::ZERO, 2.0).y;
        assert!(down > 6.0 && down <= 9.0, "{down}");
        assert!(roll(25.0, Vec2::ZERO, Vec2::ZERO, 1.0).y > 1.0);
        assert!(roll(25.0, Vec2::NEG_Y, Vec2::ZERO, 2.0).y < -1.0);
    }

    #[test]
    fn it_bounces_off_a_wall() {
        let p = BallParams::default();
        let (v, hit) = off_wall(Vec3::new(1.0, 0.0, 3.0), Vec3::NEG_Z, &p);
        assert!(v.z < -1.0 && v.x == 1.0 && hit == 3.0, "{v}");
        let (soft, _) = off_wall(Vec3::new(0.0, 0.0, 0.5), Vec3::NEG_Z, &p);
        assert!(soft.z.abs() < 1e-6);
    }
}

//! Movement maths with no Godot types. Unit tests cover this module.

/// The timers that make a jump easy to time.
///
/// Coyote time lets the bear jump a short time after it leaves an edge.
/// The jump buffer keeps a jump press that comes a short time before
/// the landing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JumpTimers {
    /// The time that is left to jump after the bear left the floor.
    coyote_left: f32,
    /// The time that is left for a jump press to start a jump.
    buffer_left: f32,
}

impl JumpTimers {
    /// Updates the timers for one physics step. Returns `true` if the
    /// bear must start a jump now.
    pub fn update(
        &mut self,
        delta: f32,
        on_floor: bool,
        jump_pressed: bool,
        coyote_time: f32,
        buffer_time: f32,
    ) -> bool {
        self.coyote_left = if on_floor {
            coyote_time
        } else {
            (self.coyote_left - delta).max(0.0)
        };
        self.buffer_left = if jump_pressed {
            buffer_time
        } else {
            (self.buffer_left - delta).max(0.0)
        };
        // A press on the floor always jumps, also with timers of 0.
        let can_jump = on_floor || self.coyote_left > 0.0;
        let wants_jump = jump_pressed || self.buffer_left > 0.0;
        if can_jump && wants_jump {
            self.coyote_left = 0.0;
            self.buffer_left = 0.0;
            return true;
        }
        false
    }

    /// A jump press from another movement (a climb, a roll) counts for
    /// `seconds` more.
    pub fn remember(&mut self, seconds: f32) {
        self.buffer_left = self.buffer_left.max(seconds);
    }

    /// The bear can jump for `seconds` more, as after an edge.
    pub fn forgive(&mut self, seconds: f32) {
        self.coyote_left = self.coyote_left.max(seconds);
    }
}

/// Gives the start speed of a jump that goes `height` metres up.
pub fn jump_speed(height: f32, gravity: f32) -> f32 {
    (2.0 * gravity.max(0.0) * height.max(0.0)).sqrt()
}

/// Moves a 2D velocity toward a target velocity. The change is
/// `max_change` at most.
pub fn approach(current: (f32, f32), target: (f32, f32), max_change: f32) -> (f32, f32) {
    let (dx, dy) = (target.0 - current.0, target.1 - current.1);
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= max_change || dist == 0.0 {
        return target;
    }
    let k = max_change / dist;
    (current.0 + dx * k, current.1 + dy * k)
}

/// Gives the shortest way from angle `from` to angle `to`, in radians.
pub fn angle_difference(from: f32, to: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let d = (to - from).rem_euclid(tau);
    if d > std::f32::consts::PI {
        d - tau
    } else {
        d
    }
}

/// Gives the distance from the target to the camera, such that the
/// camera and the line of sight stay above the ground.
///
/// `target` is the point that the camera looks at. `dir` is the unit
/// direction from the target to the camera. `wanted` is the distance
/// without ground. `clearance` is the least height above the ground.
/// `height` gives two ground heights at a position (x, z): the surface
/// (where the bear stands) and the top (no triangle of the mesh near the
/// position is above it; at or above the surface).
///
/// The line may come nearer to the surface near the target (the bear
/// stands on it), but the camera itself always keeps the full
/// `clearance` above the top (S-212, bug 3: a camera pushed in to 0.4 m
/// kept only 0.03 m and went into the Terrain3D mesh). The line is
/// tested against the surface, not the top: on a steep slope the top of
/// the bear's own cell is above its head, and the camera went into the
/// bear (Mikey's marks 5 and 6, 2026-11-29).
pub fn clear_distance(
    target: [f32; 3],
    dir: [f32; 3],
    wanted: f32,
    clearance: f32,
    height: impl Fn(f32, f32) -> (f32, f32),
) -> f32 {
    const STEPS: usize = 24;
    let mut clear = 0.0;
    for i in 1..=STEPS {
        let t = wanted * i as f32 / STEPS as f32;
        // Near the target, the line can be near the ground: the bear
        // stands on it. The full clearance applies at the camera.
        let need = clearance * (t / wanted).min(1.0);
        let p = [
            target[0] + dir[0] * t,
            target[1] + dir[1] * t,
            target[2] + dir[2] * t,
        ];
        let (surface, top) = height(p[0], p[2]);
        if p[1] < surface + need {
            break;
        }
        if p[1] >= top + clearance {
            clear = t;
        }
    }
    clear
}

/// Gives a look point that is at least `margin` out of the ground.
///
/// The ground height is smooth over a cell of 1 m, but the collision cuts
/// each cell into two triangles. On a very steep wall the triangles can
/// be nearly a metre below the smooth height, so a bear on such a wall
/// is "under the ground", and `clear_distance` finds no room in any
/// direction. Then the camera goes into the bear. This function moves
/// the point out along the normal of the ground. It does not change a
/// point that is out of the ground already.
pub fn out_of_ground(point: [f32; 3], margin: f32, height: impl Fn(f32, f32) -> f32) -> [f32; 3] {
    const E: f32 = 0.05;
    let mut p = point;
    // Each step goes to the plane of the ground at the point. The ground
    // is not a plane, so it takes a few steps.
    for _ in 0..6 {
        let h = height(p[0], p[2]);
        let gx = (height(p[0] + E, p[2]) - height(p[0] - E, p[2])) / (2.0 * E);
        let gz = (height(p[0], p[2] + E) - height(p[0], p[2] - E)) / (2.0 * E);
        let len = (1.0 + gx * gx + gz * gz).sqrt();
        let need = margin - (p[1] - h) / len;
        if need <= 0.001 {
            break;
        }
        p[0] -= gx / len * need;
        p[1] += need / len;
        p[2] -= gz / len * need;
    }
    p
}

/// Finds the pitch at which the camera has room (Mikey's mark 5,
/// 2026-11-29: a steep slope behind the bear blocked the whole line, and
/// the camera went into the bear). `distance_at(pitch)` gives the clear
/// distance at a pitch. If the clear distance at `pitch` is less than
/// `min_distance`, the camera goes up in `steps` steps to `max_pitch`
/// and takes the first pitch with room. If no pitch has room, it takes
/// the pitch with the longest distance. Gives (pitch, distance).
pub fn lift_pitch(
    pitch: f32,
    max_pitch: f32,
    steps: u32,
    min_distance: f32,
    distance_at: impl Fn(f32) -> f32,
) -> (f32, f32) {
    let mut best = (pitch, distance_at(pitch));
    if best.1 >= min_distance || max_pitch <= pitch {
        return best;
    }
    for i in 1..=steps.max(1) {
        let p = pitch + (max_pitch - pitch) * i as f32 / steps.max(1) as f32;
        let d = distance_at(p);
        if d >= min_distance {
            return (p, d);
        }
        if d > best.1 {
            best = (p, d);
        }
    }
    best
}

/// Finds the pitch with room: first up from `pitch` to `max_pitch`, as
/// `lift_pitch` does, then down to `min_pitch` (S-247: a stepping stone
/// over the bear in the water left room only below the player's pitch).
/// If no pitch has room, it gives the pitch with the most room.
pub fn room_pitch(
    pitch: f32,
    max_pitch: f32,
    min_pitch: f32,
    steps: u32,
    min_distance: f32,
    distance_at: impl Fn(f32) -> f32,
) -> (f32, f32) {
    let up = lift_pitch(pitch, max_pitch, steps, min_distance, &distance_at);
    if up.1 >= min_distance || min_pitch >= pitch {
        return up;
    }
    let mut best = up;
    for i in 1..=steps.max(1) {
        let p = pitch + (min_pitch - pitch) * i as f32 / steps.max(1) as f32;
        let d = distance_at(p);
        if d >= min_distance {
            return (p, d);
        }
        if d > best.1 {
            best = (p, d);
        }
    }
    best
}

/// Moves the extra pitch of the camera (`lift`, up or down) toward the
/// `needed` extra pitch. It goes away from the player's pitch without
/// delay, and comes back at most `step` radians.
pub fn follow_lift(lift: f32, needed: f32, step: f32) -> f32 {
    let further = needed.abs() >= lift.abs() && (needed * lift >= 0.0);
    if further || (needed * lift < 0.0 && needed != 0.0) {
        return needed;
    }
    if lift > needed {
        (lift - step).max(needed)
    } else {
        (lift + step).min(needed)
    }
}

/// Gives the room for the camera along a line, from a physics cast
/// against the bodies of the world (S-247: rocks, ash crusts, sinking
/// sand and stepping stones; the heightmap does not see them).
///
/// `cast` is the safe part (0 to 1) of a sphere moved from the target
/// to the camera, or `None` if the sphere starts inside a body. A
/// sphere that starts inside a body cannot move at all, so a thin ray
/// gives the room then: `ray_hit` is the distance to its first hit.
/// `radius` is the radius of the sphere, which holds the near plane.
pub fn body_room(cast: Option<f32>, ray_hit: Option<f32>, wanted: f32, radius: f32) -> f32 {
    match cast {
        Some(safe) => wanted * safe.clamp(0.0, 1.0),
        None => ray_hit.map_or(wanted, |hit| (hit - radius).clamp(0.0, wanted)),
    }
}

/// Gives the room for the camera when its sphere starts in a body (the
/// bear stands or hangs at a wall). The thin ray of [`body_room`] goes
/// along a wall that leans over the bear, and the camera at its end was
/// in the rock (seed 7 of the tour, 2026-12-23). So the sphere starts
/// again each `step` metres along the line, up to the room of the ray
/// (`ray_room`). `cast_from(d)` casts the sphere from the distance `d`
/// and gives the distance where it stops, or `None` if it starts in a
/// body there. The first free start gives the room. No free start is no
/// room.
pub fn room_past_a_wall(
    ray_room: f32,
    step: f32,
    mut cast_from: impl FnMut(f32) -> Option<f32>,
) -> f32 {
    let mut d = step;
    while d < ray_room {
        if let Some(room) = cast_from(d) {
            return room.min(ray_room);
        }
        d += step;
    }
    0.0
}

/// Finds a turn around the bear that gives the camera room, when no
/// pitch has room (S-247: on a climb, the wall fills the whole view
/// behind the bear, and the camera went into the bear). `offsets` are
/// the yaw turns to try, in order (the small ones first).
/// `room_at(offset)` gives the best clear distance at that turn. Gives
/// the first turn with at least `min_distance`, else the turn with the
/// most room, or `None` if no turn is better than no turn.
pub fn swing_yaw(offsets: &[f32], min_distance: f32, room_at: impl Fn(f32) -> f32) -> Option<f32> {
    let mut best: Option<(f32, f32)> = None;
    let here = room_at(0.0);
    for &o in offsets {
        let d = room_at(o);
        if d >= min_distance {
            return Some(o);
        }
        if d > here && best.is_none_or(|(_, b)| d > b) {
            best = Some((o, d));
        }
    }
    best.map(|(o, _)| o)
}

/// Gives the pitch of the arm of the camera for a look at `pitch`
/// (radians, negative looks up). Down to `-soft` the two are the same.
/// Below that, the arm goes down less and less and stays above `-limit`,
/// so the camera stays behind the bear near the ground and tilts up. (An
/// arm that follows a steep look up puts the camera under the bear.)
pub fn arm_pitch(pitch: f32, soft: f32, limit: f32) -> f32 {
    let rest = (limit - soft).max(1e-3);
    let past = -pitch - soft;
    if past <= 0.0 {
        return pitch;
    }
    -(soft + rest * (1.0 - (-past / rest).exp()))
}

/// The way that the camera takes to the bear when the ground, a wall or a
/// rock leaves no room behind it (Mikey, 2026-12-23: with a steep hill
/// behind the bear, the camera could not come close and look up).
///
/// Far from the bear, the camera is on the line from the look point along
/// `dir`. Nearer than `blend` metres, the way bends up to `close`, a point
/// over the head of the bear. So a camera with no room looks over the
/// bear and not into it, and it keeps the look of the player.
#[derive(Clone, Copy, Debug)]
pub struct Boom {
    /// The look point.
    pub look: [f32; 3],
    /// The end of the way (distance 0), over the head of the bear.
    pub close: [f32; 3],
    /// The unit direction from the look point to the camera.
    pub dir: [f32; 3],
    /// The distance where the way leaves the line, in metres.
    pub blend: f32,
}

impl Boom {
    /// The camera at a distance `d` along the way, in metres.
    pub fn at(&self, d: f32) -> [f32; 3] {
        let k = 1.0 - smooth(d / self.blend.max(1e-3));
        std::array::from_fn(|i| self.look[i] + (self.close[i] - self.look[i]) * k + self.dir[i] * d)
    }

    /// The room along the way over the ground, up to `wanted` metres.
    /// `height` gives the surface and the top, as for [`clear_distance`].
    /// The camera keeps `clearance` above the top, and `near_clearance`
    /// at the end of the way.
    pub fn ground_room(
        &self,
        wanted: f32,
        clearance: f32,
        near_clearance: f32,
        height: impl Fn(f32, f32) -> (f32, f32),
    ) -> f32 {
        const STEP: f32 = 0.06;
        // (the line can pass, the camera can stay)
        let test = |d: f32| {
            let p = self.at(d);
            let (surface, top) = height(p[0], p[2]);
            let k = (d / self.blend.max(1e-3)).min(1.0);
            let need = near_clearance + (clearance - near_clearance) * k;
            (p[1] >= surface, p[1] >= top + need)
        };
        let mut good = 0.0;
        let mut bad = None;
        let steps = (wanted / STEP).ceil().max(1.0) as usize;
        for i in 1..=steps {
            let d = wanted * i as f32 / steps as f32;
            let (pass, stay) = test(d);
            if !pass {
                bad = bad.or(Some(d));
                break;
            }
            if stay {
                good = d;
                bad = None;
            } else {
                bad = bad.or(Some(d));
            }
        }
        // The exact place between the last good step and the next one: the
        // camera moves smoothly when the look or the ground changes.
        let Some(mut bad) = bad else {
            return good;
        };
        for _ in 0..7 {
            let mid = (good + bad) * 0.5;
            if test(mid).1 {
                good = mid;
            } else {
                bad = mid;
            }
        }
        good
    }
}

/// The part of the bear that shows (0 to 1) with the camera at a distance
/// from it: all of it from `full` metres, nothing from `gone` metres.
pub fn fade_at(distance: f32, gone: f32, full: f32) -> f32 {
    smooth((distance - gone) / (full - gone).max(1e-3))
}

/// A smooth step from 0 to 1.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The distance from a point to the axis of the bear that stands at `feet`:
/// the line from its belly to the middle of its head.
pub fn bear_distance(point: [f32; 3], feet: [f32; 3]) -> f32 {
    let y = (point[1] - feet[1]).clamp(0.1, 0.32);
    let d = [
        point[0] - feet[0],
        point[1] - feet[1] - y,
        point[2] - feet[2],
    ];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn a_look_point_in_a_wall_comes_out() {
        // A wall that rises 5 m for each metre in x.
        let wall = |x: f32, _z: f32| (x * 5.0).max(0.0);
        // The distance from the wall, along its normal.
        let out = |p: [f32; 3]| (p[1] - wall(p[0], p[2])) / 26.0f32.sqrt();
        let deep = [1.0, 4.5, 0.0];
        assert!(out(deep) < 0.0);
        let p = out_of_ground(deep, 0.1, wall);
        assert!((out(p) - 0.1).abs() < 0.01, "{}", out(p));
        // It moves to the side, not up over the wall.
        assert!((p[1] - deep[1]).abs() < 0.1 && p[0] < deep[0]);
        // Before, the camera had no room in any direction. Now it has.
        let both = |x: f32, z: f32| (wall(x, z), wall(x, z));
        let away = [-1.0, 0.0, 0.0];
        assert_eq!(clear_distance(deep, away, 1.8, 0.15, both), 0.0);
        assert!(clear_distance(p, away, 1.8, 0.15, both) > 1.7);
        // A point in the air stays where it is.
        let air = [0.2, 3.0, 0.0];
        assert_eq!(out_of_ground(air, 0.1, wall), air);
    }

    #[test]
    fn jump_on_the_floor() {
        let mut t = JumpTimers::default();
        assert!(!t.update(DT, true, false, 0.1, 0.1));
        assert!(t.update(DT, true, true, 0.1, 0.1));
    }

    #[test]
    fn coyote_time_lets_the_bear_jump_after_an_edge() {
        let mut t = JumpTimers::default();
        t.update(DT, true, false, 0.1, 0.1);
        // 3 frames in the air (0.05 s): the jump is permitted.
        for _ in 0..3 {
            assert!(!t.update(DT, false, false, 0.1, 0.1));
        }
        assert!(t.update(DT, false, true, 0.1, 0.1));
        // One jump only.
        assert!(!t.update(DT, false, true, 0.1, 0.1));
    }

    #[test]
    fn no_jump_after_the_coyote_time() {
        let mut t = JumpTimers::default();
        t.update(DT, true, false, 0.1, 0.1);
        for _ in 0..10 {
            t.update(DT, false, false, 0.1, 0.1);
        }
        assert!(!t.update(DT, false, true, 0.1, 0.0));
    }

    #[test]
    fn the_buffer_keeps_a_press_before_the_landing() {
        let mut t = JumpTimers::default();
        for _ in 0..30 {
            t.update(DT, false, false, 0.1, 0.12);
        }
        assert!(!t.update(DT, false, true, 0.1, 0.12));
        for _ in 0..4 {
            assert!(!t.update(DT, false, false, 0.1, 0.12));
        }
        assert!(
            t.update(DT, true, false, 0.1, 0.12),
            "the jump starts on the landing"
        );
    }

    #[test]
    fn jump_speed_reaches_the_height() {
        let v = jump_speed(0.5, 12.0);
        assert!((v * v / (2.0 * 12.0) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn approach_does_not_go_past_the_target() {
        assert_eq!(approach((0.0, 0.0), (3.0, 4.0), 10.0), (3.0, 4.0));
        let (x, y) = approach((0.0, 0.0), (3.0, 4.0), 1.0);
        assert!((x - 0.6).abs() < 1e-6 && (y - 0.8).abs() < 1e-6);
    }

    #[test]
    fn angle_difference_uses_the_short_way() {
        assert!((angle_difference(0.1, -0.1) + 0.2).abs() < 1e-6);
        assert!((angle_difference(3.0, -3.0) - 0.283_185).abs() < 1e-4);
    }

    #[test]
    fn the_camera_stops_before_a_hill() {
        // Flat ground, and a wall of 10 m that starts 2 m behind the bear.
        let ground = |x: f32, _z: f32| {
            let h = if x > 2.0 { 10.0 } else { 0.0 };
            (h, h)
        };
        let d = clear_distance([0.0, 0.4, 0.0], [1.0, 0.0, 0.0], 4.0, 0.2, ground);
        assert!(d <= 2.0 && d > 1.5, "distance {d}");
        // With no wall, the camera gets the full distance.
        let d = clear_distance([0.0, 0.4, 0.0], [-1.0, 0.0, 0.0], 4.0, 0.2, ground);
        assert_eq!(d, 4.0);
    }

    #[test]
    fn a_camera_pushed_in_keeps_its_full_clearance() {
        // S-212, bug 3: the camera looks up at the bear from a low angle,
        // and the ground rises behind the bear. The camera stops nearer,
        // but never less than the clearance above the ground.
        let ground = |x: f32, _z: f32| (x - 0.5).max(0.0) * 0.45;
        let target = [0.0, 0.38, 0.0];
        let dir = [0.97, -0.24, 0.0];
        let d = clear_distance(target, dir, 1.8, 0.15, |x, z| (ground(x, z), ground(x, z)));
        assert!(d > 0.0 && d < 1.8, "distance {d}");
        let p = [target[0] + dir[0] * d, target[1] + dir[1] * d];
        assert!(
            p[1] >= ground(p[0], 0.0) + 0.15 - 1e-5,
            "camera {p:?} at {d}"
        );
    }

    #[test]
    fn the_camera_goes_up_when_a_slope_behind_the_bear_blocks_it() {
        // Mikey's mark 5 (2026-11-29, seed 12): the bear goes up a slope
        // of 50 degrees, the camera is behind it at a low pitch. The line
        // goes into the slope at once: the camera had 0 m, in the bear.
        let k = 50f32.to_radians().tan();
        // The bear looks to -x; the camera is behind it at +x, uphill.
        let surface = |x: f32| x.max(0.0) * k;
        let target = [0.0, 0.38, 0.0];
        let at = |pitch: f32| {
            let dir = [pitch.cos(), pitch.sin(), 0.0];
            clear_distance(target, dir, 1.8, 0.15, |x, _| (surface(x), surface(x)))
        };
        let low = 0.35;
        assert!(
            at(low) < 0.3,
            "the slope blocks the low camera: {}",
            at(low)
        );
        let (p, d) = lift_pitch(low, 75f32.to_radians(), 6, 0.7, at);
        assert!(p > low && d >= 0.7, "pitch {p}, distance {d}");
    }

    #[test]
    fn the_camera_keeps_its_pitch_when_it_has_room() {
        let (p, d) = lift_pitch(0.35, 1.3, 6, 0.7, |_| 1.8);
        assert_eq!((p, d), (0.35, 1.8));
    }

    #[test]
    fn the_camera_does_not_go_into_the_bear_on_a_steep_slope() {
        // Mikey's marks 5 and 6 (2026-11-29, seed 12): the bear stands on
        // a slope of 45 degrees with cells of 1 m. The top of its own cell
        // is 0.9 m above its feet, above the look point. The camera looks
        // down from above and must keep its full distance. The old test
        // against the top stopped at the first step (0 m: in the bear).
        let surface = |x: f32| x;
        let top = |x: f32| x.floor() + 1.0;
        let feet = [0.1, surface(0.1), 0.0];
        let target = [feet[0], feet[1] + 0.38, 0.0];
        let pitch = 75f32.to_radians();
        let dir = [-pitch.cos(), pitch.sin(), 0.0];
        let d = clear_distance(target, dir, 1.8, 0.15, |x, _| (surface(x), top(x)));
        assert!((d - 1.8).abs() < 1e-4, "distance {d}");
        let x = target[0] + dir[0] * d;
        assert!(target[1] + dir[1] * d >= top(x) + 0.15);
    }

    #[test]
    fn a_body_stops_the_camera() {
        // A rock 1.0 m behind the bear: the sphere moves 55% of 1.8 m.
        assert!((body_room(Some(0.55), None, 1.8, 0.12) - 0.99).abs() < 1e-5);
        // Nothing in the way.
        assert_eq!(body_room(Some(1.0), None, 1.8, 0.12), 1.8);
        // The sphere starts in a crust lid: the ray gives the room.
        assert!((body_room(None, Some(0.8), 1.8, 0.12) - 0.68).abs() < 1e-5);
        assert_eq!(body_room(None, None, 1.8, 0.12), 1.8);
        assert_eq!(body_room(None, Some(0.05), 1.8, 0.12), 0.0);
    }

    #[test]
    fn a_wall_along_the_line_leaves_no_room() {
        // The bear hangs at a wall (the sphere is free from 0.3 m), and
        // a rock stops the sphere at 1.1 m. The ray misses the rock.
        let cast = |d: f32| (d >= 0.3).then_some(1.1);
        assert!((room_past_a_wall(1.8, 0.2, cast) - 1.1).abs() < 1e-5);
        // The wall leans over the bear along the full line.
        assert_eq!(room_past_a_wall(1.8, 0.2, |_| None), 0.0);
        // The ray stops before the first free start.
        assert_eq!(room_past_a_wall(0.25, 0.2, cast), 0.0);
        // The room is never past the end of the ray.
        assert_eq!(room_past_a_wall(0.9, 0.2, cast), 0.9);
    }

    #[test]
    fn the_camera_turns_away_from_a_wall_on_a_climb() {
        // The bear climbs a wall at +x. Behind the bear (offset 0, the
        // camera at +x) there is no room. Room grows as the camera turns
        // to -x, away from the wall.
        let room = |o: f32| (1.8 * (1.0 - o.cos()) * 0.5).max(0.0);
        let offsets = [0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.2, -2.2, 3.0];
        let o = swing_yaw(&offsets, 0.7, room).expect("a turn");
        assert!(room(o) >= 0.7, "offset {o}");
        // The smallest turn with room comes first.
        assert!(o.abs() < 1.7, "offset {o}");
        // A pit with walls on all sides: no turn helps.
        assert_eq!(swing_yaw(&offsets, 0.7, |_| 0.1), None);
    }

    #[test]
    fn the_camera_goes_down_when_only_a_low_view_has_room() {
        // A stone above the bear blocks all pitches above 0.3 rad.
        let at = |p: f32| if p <= 0.3 { 1.8 } else { 0.5 };
        let (p, d) = room_pitch(0.96, 1.48, -0.6, 6, 0.7, at);
        assert!(p <= 0.3 && d == 1.8, "pitch {p}, distance {d}");
        // Room above: it goes up first.
        let at = |p: f32| if p >= 1.2 || p <= 0.3 { 1.8 } else { 0.5 };
        let (p, _) = room_pitch(0.96, 1.48, -0.6, 6, 0.7, at);
        assert!(p >= 1.2, "pitch {p}");
    }

    /// The camera behind a bear at the origin, with ground that rises
    /// behind it (+x) at `slope` degrees. `up` is the look up in degrees.
    /// Gives the camera and its distance along the way.
    fn camera_on_a_hill(slope: f32, up: f32) -> ([f32; 3], f32) {
        let k = slope.to_radians().tan();
        let arm = arm_pitch(-up.to_radians(), 10f32.to_radians(), 25f32.to_radians());
        let boom = Boom {
            look: [0.0, 0.38, 0.0],
            close: [0.0, 0.58, 0.0],
            dir: [arm.cos(), arm.sin(), 0.0],
            blend: 0.9,
        };
        // The mesh top 0.07 m to each side.
        let d = boom.ground_room(1.8, 0.15, 0.08, |x, _| (x * k, (x + 0.07) * k));
        (boom.at(d), d)
    }

    #[test]
    fn the_camera_comes_close_on_a_hill_and_the_look_stays() {
        // Mikey, 2026-12-23. The old camera went up over the bear and
        // looked down 45 degrees for each of these looks.
        for slope in [30.0, 40.0, 50.0, 60.0] {
            for up in [0.0, 20.0, 40.0, 60.0, 70.0] {
                let (p, d) = camera_on_a_hill(slope, up);
                let ground = (p[0] + 0.07) * f32::to_radians(slope).tan();
                assert!(p[1] >= ground + 0.079, "slope {slope}, up {up}: {p:?}");
                // Behind the bear, and not in it.
                assert!(d > 0.15 && p[0] > 0.14, "slope {slope}, up {up}: {p:?}");
                assert!(bear_distance(p, [0.0; 3]) > 0.2, "slope {slope}, up {up}");
            }
        }
    }

    #[test]
    fn the_camera_does_not_jump_when_the_look_goes_up() {
        for slope in [0.0, 20.0, 35.0, 50.0] {
            let mut last = camera_on_a_hill(slope, -30.0).0;
            for i in -299..=700 {
                let p = camera_on_a_hill(slope, i as f32 * 0.1).0;
                let step = (p[0] - last[0]).hypot(p[1] - last[1]);
                // The largest steps are where the line goes along the slope:
                // a small turn there moves the free place far.
                assert!(step < 0.06, "slope {slope}, up {}: {step}", i as f32 * 0.1);
                last = p;
            }
        }
    }

    #[test]
    fn the_arm_of_the_camera_stays_behind_the_bear() {
        let at = |deg: f32| {
            arm_pitch(deg.to_radians(), 10f32.to_radians(), 25f32.to_radians()).to_degrees()
        };
        assert!((at(40.0) - 40.0).abs() < 1e-3);
        assert!((at(-10.0) + 10.0).abs() < 1e-3);
        assert!(at(-20.0) > -20.0 && at(-20.0) < -15.0);
        assert!(at(-70.0) > -25.0 && at(-70.0) < -24.0);
    }

    #[test]
    fn the_bear_fades_only_when_the_camera_is_close() {
        assert_eq!(fade_at(1.8, 0.2, 0.4), 1.0);
        assert_eq!(fade_at(0.1, 0.2, 0.4), 0.0);
        assert!((fade_at(0.3, 0.2, 0.4) - 0.5).abs() < 1e-5);
        // Over the head: 0.26 m from the middle of the head.
        assert!((bear_distance([0.0, 0.58, 0.0], [0.0; 3]) - 0.26).abs() < 1e-5);
    }

    #[test]
    fn the_lift_goes_out_at_once_and_back_slowly() {
        assert_eq!(follow_lift(0.0, 0.5, 0.1), 0.5);
        assert_eq!(follow_lift(0.0, -0.5, 0.1), -0.5);
        assert!((follow_lift(0.5, 0.0, 0.1) - 0.4).abs() < 1e-6);
        assert!((follow_lift(-0.5, 0.0, 0.1) + 0.4).abs() < 1e-6);
        // From up to down: at once.
        assert_eq!(follow_lift(0.3, -0.2, 0.1), -0.2);
    }
}

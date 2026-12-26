//! The crystal hall: in a large room of a cave, beams grow from wall to wall at
//! many heights. They are the bridges and the ramps of the room.
//!
//! Each beam is a chord of the room: from a place in the air it goes both ways
//! until it is in the rock. So it is held at both ends, in a cave of any kind.

use super::solid::{Frame, Solid};
use super::{kinds, Kind};
use crate::caves::Caves;
use crate::detmath::sin_cos;
use crate::rocks::sdf::{add, scale, V3};
use crate::rocks::Rng;
use std::f32::consts::{PI, TAU};

/// A room must be this wide (half of its width), in metres.
const ROOM_M: f32 = 11.0;
/// The shortest and the longest beam, in metres.
const BEAM_M: (f32, f32) = (13.0, 80.0);
/// The beam goes this far into the rock, in metres.
const HOLD_M: f32 = 1.2;

/// The free way from a place, in metres, to where it is `HOLD_M` in the rock.
/// `None`: farther than `most`.
fn to_rock(caves: &Caves, from: V3, axis: V3, most: f32) -> Option<f32> {
    let mut d = 0.0;
    while d < most {
        let v = caves.cave_value(add(from, scale(axis, d)));
        if v > HOLD_M {
            return Some(d);
        }
        d += if v < 0.0 { (-v * 0.7).max(0.6) } else { 0.5 };
    }
    None
}

/// The beams of one hall, and its middle. `None`: no room of the zone is wide
/// enough. `under` tells if a place is deep enough in the ground.
pub(crate) fn hall(
    kind: Kind,
    caves: &Caves,
    under: &dyn Fn(V3) -> bool,
    r: &mut Rng,
) -> Option<(V3, Vec<Solid>)> {
    let mut rooms: Vec<(f32, V3, f32)> = caves
        .systems
        .iter()
        .flat_map(|s| &s.nodes)
        .filter(|n| n.radius_m > ROOM_M && under([n.pos[0], n.pos[1] + n.half_height_m, n.pos[2]]))
        .map(|n| {
            // Large, and not too far from a mouth.
            let worth = n.radius_m.min(45.0) + n.half_height_m.min(25.0) - 0.05 * n.mouth_path_m;
            (worth, n.pos, n.radius_m)
        })
        .collect();
    rooms.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, at, wide) in rooms.into_iter().take(6) {
        let mut out: Vec<Solid> = Vec::new();
        for i in 0..46 {
            let (s, c) = sin_cos(r.range(0.0, TAU));
            let far = wide * 0.75 * r.f().sqrt();
            let from = [
                at[0] + c * far,
                at[1] + r.range(-6.0, 14.0),
                at[2] + s * far,
            ];
            // Low ones to walk on, steep ones to climb.
            let lean = if i % 3 == 0 {
                r.range(32.0, 62.0)
            } else {
                r.range(4.0, 26.0)
            };
            let way = sin_cos(r.range(0.0, TAU));
            let f = Frame::new(
                [way.1, way.0],
                sin_cos(lean * (PI / 180.0)),
                sin_cos(r.range(-0.2, 0.2)),
            );
            let thick = r.range(0.55, 1.5);
            let end = r.range(0.7, 0.95);
            let tint = r.f();
            if out.len() >= 11 || caves.cave_value(from) > -2.2 {
                continue;
            }
            let half = BEAM_M.1 * 0.5;
            let (Some(a), Some(b)) = (
                to_rock(caves, from, scale(f.axis, -1.0), half),
                to_rock(caves, from, f.axis, half),
            ) else {
                continue;
            };
            let long = a + b;
            if long < BEAM_M.0 {
                continue;
            }
            // A long one is thick, but it does not fill the room.
            let t = thick * (0.7 + long / 60.0);
            out.push(kinds::beam(kind, &f, from, -a, b, t, end, tint));
        }
        if out.len() >= 5 {
            return Some((at, out));
        }
    }
    None
}

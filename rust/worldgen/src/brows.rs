//! Brows over the cave mouths (2026-12-28).
//!
//! A mouth in a smooth slope looks like a hole that a drill made. A real one
//! opens at the foot of a low cliff: water or a crack ate the rock back, and the
//! roof broke off in a steep face with a shelf on it. This takes the hill
//! over a mouth and moves it forward, so its own shape stands over the way in.
//! The cliff runs on to both sides, uneven, and ends at nothing.
//!
//! It only adds rock over a cave, never in front of its mouth, so no way closes.

use crate::caves::{wet_near, Caves, MouthFront};
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01};

/// The hill comes forward by this much, in metres.
const MOVE_M: (f32, f32) = (5.0, 14.0);
/// The face starts this far behind the middle of the mouth. The samples before
/// it stay low, or the door would have no hole.
const FACE_M: f32 = 1.6;
/// The most that the ground goes up. A higher step on a steep slope is a spike.
const RISE_MAX_M: f32 = 7.0;
/// No brow this near to water: the shore and the falls keep their form.
const WATER_M: f32 = 14.0;
/// Another mouth this near to the brow stays open.
const MOUTH_M: f32 = 5.0;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Raises the brows of all mouths in the side of a hill. Gives how many.
pub fn raise(zone: &mut Zone, caves: &Caves) -> usize {
    let old = zone.heights.clone();
    let mouths: Vec<_> = caves.mouths().collect();
    let mut made = 0;
    for (k, m) in mouths.iter().enumerate() {
        let hill = m.facing[0].abs() + m.facing[1].abs() > 0.5;
        if !hill || m.front != MouthFront::Ground {
            continue;
        }
        let key = zone.seed ^ (k as u32).wrapping_mul(0x9E37_79B9) ^ 0xB207;
        let wide = 2.2 * m.radius_m + 4.0 + 7.0 * hash01(k as i32, 1, key);
        let far = MOVE_M.0 + (MOVE_M.1 - MOVE_M.0) * hash01(k as i32, 2, key);
        // How far up the hill the move fades out.
        let back = 2.6 * far + 8.0;
        let near = |q: [f32; 2]| (q[0] - m.pos[0]).hypot(q[1] - m.pos[2]);
        if wet_near(zone, m.pos[0], m.pos[2], wide + WATER_M) {
            continue;
        }
        let others: Vec<[f32; 3]> = mouths
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != k && near([o.pos[0], o.pos[2]]) < wide + back + 20.0)
            .map(|(_, o)| [o.pos[0], o.pos[2], o.radius_m + MOUTH_M])
            .collect();
        brow(
            &mut zone.heights,
            &old,
            m.pos,
            m.facing,
            wide,
            far,
            back,
            &others,
            key,
        );
        made += 1;
    }
    made
}

/// Moves the hill behind `at` forward, against the direction `into`.
#[allow(clippy::too_many_arguments)]
fn brow(
    heights: &mut HeightMap,
    old: &HeightMap,
    at: [f32; 3],
    into: [f32; 2],
    wide: f32,
    far: f32,
    back: f32,
    others: &[[f32; 3]],
    key: u32,
) {
    let (size, spacing) = (heights.size, heights.spacing);
    let mid = size as f32 * 0.5;
    let reach = wide.max(back) + 4.0;
    let index = |w: f32| ((w / spacing + mid).round().max(0.0) as usize).min(size - 1);
    for z in index(at[2] - reach)..=index(at[2] + reach) {
        for x in index(at[0] - reach)..=index(at[0] + reach) {
            let (wx, wz) = ((x as f32 - mid) * spacing, (z as f32 - mid) * spacing);
            let (dx, dz) = (wx - at[0], wz - at[2]);
            let u = dx * into[0] + dz * into[1];
            let v = dz * into[0] - dx * into[1];
            // The face is broken: it goes in and out along the cliff, and the
            // sides stand a little in front, so the mouth is in a niche.
            let crag = gradient_noise(v / 8.0, 3.5, key).value;
            let slow = gradient_noise(v / 13.0, 9.5, key).value;
            let side = v.abs() / wide;
            let face = FACE_M + 1.2 * crag.abs() - 2.6 * smooth(0.35, 0.8, side);
            // Beside the opening the face can stand in front, over it never.
            let face = if v.abs() < 0.5 * wide {
                face.max(FACE_M)
            } else {
                face
            };
            if u < face || side >= 1.0 {
                continue;
            }
            let part = (1.0 - side * side).max(0.0) * (1.0 - smooth(0.0, back, u - face));
            let go = far * part * (0.95 + 0.5 * slow);
            // Up in two steps of the grid: in one, the face was a row of spikes.
            let go = go * smooth(-0.4, 3.4, u - face);
            if go < 0.2 {
                continue;
            }
            let gap = others
                .iter()
                .map(|o| (wx - o[0]).hypot(wz - o[1]) - o[2])
                .fold(f32::MAX, f32::min);
            let i = z * size + x;
            let h = old.data[i];
            let up = old.sample_world(wx + into[0] * go, wz + into[1] * go) - h;
            let up = up.clamp(0.0, RISE_MAX_M) * smooth(0.0, 4.0, gap);
            heights.data[i] = heights.data[i].max(h + up);
        }
    }
}

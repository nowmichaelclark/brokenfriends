//! The dev menu line "go to the nearest mouth" (S-187): which mouth is
//! the nearest, and where on dry, flat ground in front of it the bear
//! lands. Plain Rust with tests; the game only asks the water question.

use super::{Caves, Mouth, MouthKind};
use crate::detmath::sin_cos;
use crate::heightmap::HeightMap;

/// The steepest ground that the bear lands on, rise over run.
pub const LANDING_MAX_SLOPE: f32 = 0.6;
/// The ground spots in front of a mouth are this far (m) beyond its
/// radius, nearest first.
const STEPS_M: [f32; 6] = [3.0, 5.0, 8.0, 12.0, 18.0, 26.0];
/// The eye of the view from a landing is this high over the ground, in
/// metres: about the follow camera of the bear.
const EYE_M: f32 = 1.4;
/// The probe distance for the slope check, in metres.
const PROBE_M: f32 = 1.5;

/// A place for the bear in front of a mouth.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    /// The mouth.
    pub mouth: Mouth,
    /// The ground point (x, y, z) where the bear lands.
    pub pos: [f32; 3],
    /// The unit direction from the landing to the mouth (x, z): the
    /// bear looks this way.
    pub look: [f32; 2],
}

/// Gives the indices (in the order of `Caves::mouths`) of the mouths,
/// the nearest to (x, z) first. A tie goes to the lower index.
pub fn mouths_by_distance(mouths: &[&Mouth], x: f32, z: f32) -> Vec<usize> {
    let d2 = |m: &Mouth| (m.pos[0] - x).powi(2) + (m.pos[2] - z).powi(2);
    let mut order: Vec<usize> = (0..mouths.len()).collect();
    order.sort_by(|&a, &b| d2(mouths[a]).total_cmp(&d2(mouths[b])).then(a.cmp(&b)));
    order
}

/// Gives the unit directions (x, z) from a mouth in which a landing is
/// tried, the best first: out of the tunnel, then up to 60 degrees to each
/// side. A shaft has no direction, so all eight points of the compass.
fn directions(m: &Mouth) -> Vec<[f32; 2]> {
    let f = m.facing;
    if m.kind == MouthKind::Sinkhole || f[0].hypot(f[1]) < 0.5 {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        return vec![
            [1.0, 0.0],
            [0.0, 1.0],
            [-1.0, 0.0],
            [0.0, -1.0],
            [s, s],
            [-s, s],
            [-s, -s],
            [s, -s],
        ];
    }
    // Out of the tunnel first, then more and more to the sides.
    [0.0_f32, 20.0, -20.0, 40.0, -40.0, 60.0, -60.0]
        .iter()
        .map(|a| {
            let (s, c) = sin_cos(a.to_radians());
            [-f[0] * c + f[1] * s, -f[0] * s - f[1] * c]
        })
        .collect()
}

impl Caves {
    /// Gives the landing in front of the nearest mouth to (x, z) that
    /// has one. A spot counts when it is not in a hole or the band of a
    /// hole (`mask`, from `Caves::hole_mask`), the ground is not steeper
    /// than `LANDING_MAX_SLOPE` and `wet(x, z)` is false at the spot
    /// and at four points around it. The nearest spot with the mouth in view
    /// (`sees_mouth`) and no water on the way wins. If the mouth has no such
    /// spot, the nearest spot counts. `None` if no mouth has a spot.
    pub fn nearest_landing(
        &self,
        ground: &HeightMap,
        mask: &[u8],
        x: f32,
        z: f32,
        wet: impl Fn(f32, f32) -> bool,
    ) -> Option<Landing> {
        let mouths: Vec<&Mouth> = self.mouths().collect();
        for i in mouths_by_distance(&mouths, x, z) {
            let m = mouths[i];
            let mut hidden = None;
            for step in STEPS_M {
                for d in directions(m) {
                    let reach = m.radius_m + step;
                    let (px, pz) = (m.pos[0] + d[0] * reach, m.pos[2] + d[1] * reach);
                    if !spot_ok(ground, mask, px, pz, &wet) {
                        continue;
                    }
                    let landing = Landing {
                        mouth: m.clone(),
                        pos: [px, ground.sample_world(px, pz), pz],
                        look: [-d[0], -d[1]],
                    };
                    if sees_mouth(ground, m, landing.pos, &wet) {
                        return Some(landing);
                    }
                    hidden = hidden.or(Some(landing));
                }
            }
            if hidden.is_some() {
                return hidden;
            }
        }
        None
    }
}

/// Tells if a mouth is in view from a landing: the ground does not cover it,
/// and no water is between the two.
pub fn sees_mouth(
    ground: &HeightMap,
    m: &Mouth,
    pos: [f32; 3],
    wet: &impl Fn(f32, f32) -> bool,
) -> bool {
    let eye = [pos[0], pos[1] + EYE_M, pos[2]];
    let to = [m.pos[0] - eye[0], m.pos[1] - eye[1], m.pos[2] - eye[2]];
    let flat = to[0].hypot(to[2]);
    // From the eye to the near side of the hole.
    let end = (flat - m.radius_m).max(0.0);
    // A hole in flat ground shows its far wall over its near rim. A mouth in
    // a hill shows its upper half.
    let up = if m.kind == MouthKind::Sinkhole {
        0.2
    } else {
        0.5 * m.radius_m
    };
    let steps = end.ceil().max(1.0) as i32;
    (1..=steps).all(|k| {
        let t = k as f32 / steps as f32 * end / flat.max(1e-3);
        let (x, z) = (eye[0] + to[0] * t, eye[2] + to[2] * t);
        eye[1] + (to[1] + up) * t >= ground.sample_world(x, z) && !wet(x, z)
    })
}

/// Tells if the bear can stand at (x, z): no hole, flat enough, dry.
fn spot_ok(
    ground: &HeightMap,
    mask: &[u8],
    x: f32,
    z: f32,
    wet: &impl Fn(f32, f32) -> bool,
) -> bool {
    let half = ground.size as f32 * 0.5;
    let at = |wx: f32, wz: f32| {
        let ix = ((wx / ground.spacing + half).round() as isize).clamp(0, ground.size as isize - 1);
        let iz = ((wz / ground.spacing + half).round() as isize).clamp(0, ground.size as isize - 1);
        mask[iz as usize * ground.size + ix as usize]
    };
    let h = ground.sample_world(x, z);
    for (dx, dz) in [
        (0.0, 0.0),
        (PROBE_M, 0.0),
        (-PROBE_M, 0.0),
        (0.0, PROBE_M),
        (0.0, -PROBE_M),
    ] {
        let (qx, qz) = (x + dx, z + dz);
        if at(qx, qz) != 0 || wet(qx, qz) {
            return false;
        }
        if (ground.sample_world(qx, qz) - h).abs() > PROBE_M * LANDING_MAX_SLOPE {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouth(x: f32, z: f32, facing: [f32; 2], kind: MouthKind) -> Mouth {
        Mouth {
            pos: [x, 0.0, z],
            kind,
            radius_m: 2.0,
            node: 0,
            facing,
            exempt_radius_m: 4.0,
            front: Default::default(),
        }
    }

    #[test]
    fn the_nearest_mouth_wins_and_a_tie_goes_to_the_first() {
        let a = mouth(100.0, 0.0, [1.0, 0.0], MouthKind::Hillside);
        let b = mouth(-30.0, 40.0, [1.0, 0.0], MouthKind::Hillside);
        let c = mouth(30.0, -40.0, [1.0, 0.0], MouthKind::Hillside);
        let list = [&a, &b, &c];
        assert_eq!(mouths_by_distance(&list, 0.0, 0.0), vec![1, 2, 0]);
        assert_eq!(mouths_by_distance(&list, 90.0, 0.0), vec![0, 2, 1]);
        assert!(mouths_by_distance(&[], 0.0, 0.0).is_empty());
    }

    #[test]
    fn a_hillside_landing_is_out_of_the_tunnel_and_a_shaft_has_eight_ways() {
        let h = mouth(0.0, 0.0, [1.0, 0.0], MouthKind::Hillside);
        let d = directions(&h);
        assert_eq!(d[0], [-1.0, 0.0]);
        assert_eq!(d.len(), 7);
        assert!(d.iter().all(|d| (d[0].hypot(d[1]) - 1.0).abs() < 1e-5));
        let s = mouth(0.0, 0.0, [0.0, 0.0], MouthKind::Sinkhole);
        assert_eq!(directions(&s).len(), 8);
    }

    #[test]
    fn a_ridge_or_a_river_before_the_mouth_hides_it() {
        let mut g = HeightMap::new(64, 1.0);
        let m = mouth(0.0, 0.0, [1.0, 0.0], MouthKind::Sinkhole);
        let dry = |_: f32, _: f32| false;
        assert!(sees_mouth(&g, &m, [-12.0, 0.0, 0.0], &dry));
        let river = |x: f32, _: f32| (-8.0..-6.0).contains(&x);
        assert!(!sees_mouth(&g, &m, [-12.0, 0.0, 0.0], &river));
        for iz in 0..64 {
            g.data[iz * 64 + 32 - 7] = 3.0;
        }
        assert!(!sees_mouth(&g, &m, [-12.0, 0.0, 0.0], &dry));
        assert!(sees_mouth(&g, &m, [-4.0, 0.0, 0.0], &dry));
    }

    #[test]
    fn a_wet_or_hole_spot_is_refused() {
        let g = HeightMap::new(64, 4.0);
        let mask = vec![0u8; 64 * 64];
        assert!(spot_ok(&g, &mask, 0.0, 0.0, &|_, _| false));
        assert!(!spot_ok(&g, &mask, 0.0, 0.0, &|x, _| x > 1.0));
        let mut holed = mask.clone();
        holed[32 * 64 + 32] = 1;
        assert!(!spot_ok(&g, &holed, 0.0, 0.0, &|_, _| false));
    }
}

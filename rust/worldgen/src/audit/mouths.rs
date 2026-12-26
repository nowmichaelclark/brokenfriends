//! The rules on the seam of a cave mouth: the line where the terrain is
//! cut (`caves::mouths::EdgeMap`) and the rim mesh meets it. They read the
//! data that the terrain shader reads, at each size of the terrain rings.

use super::{Acc, Finding, Place};
use crate::cave_mesh::{CaveMeshParams, CaveWorld};
use crate::caves::mouths::{CUT_M, EDGE_RANGE_M};
use crate::heightmap::HeightMap;

/// The sides of the triangles in the far rings of the terrain, in metres.
const RINGS_M: [f32; 3] = [2.0, 4.0, 8.0];
/// A ring starts about this many of its triangle sides from the camera
/// (`mesh_size` of the terrain node).
const RING_START: f32 = 48.0;
/// The pixels of one metre at a distance of one metre: 1080 lines, a field
/// of view of 75 degrees.
const PIXELS: f32 = 704.0;
/// A mouth narrower than this counts as this wide for the length of its open
/// top, in metres: the notch of a slit in a slope of 45 degrees is as long as
/// the one of a wider mouth.
const OPEN_UNIT_M: f32 = 5.0;
/// The circle around a point of the outline that tells how even it is.
const JAG_M: f32 = 1.0;

/// Runs the rules on all mouths of a zone.
pub(super) fn run(world: &CaveWorld) -> Vec<(&'static str, Finding)> {
    let mut jag = Acc::new("mouth_outline_jag");
    let mut gap = Acc::new("mouth_ring_gap");
    let mut top = Acc::new("mouth_open_top");
    let at = |x: f32, z: f32| world.edge.at(x, z);
    let p = CaveMeshParams::default();
    for (i, m) in world.caves.mouths().enumerate() {
        let reach = m.exempt_radius_m + CUT_M + EDGE_RANGE_M;
        if m.facing != [0.0, 0.0] {
            let long = open_top(&at, [m.pos[0], m.pos[2]], m.facing, reach);
            top.see(long / (2.0 * m.radius_m).max(OPEN_UNIT_M), || Place {
                x: m.pos[0],
                z: m.pos[2],
                note: format!("mouth {i}, {long:.0} m open"),
            });
        }
        for [x, z] in outline(&at, [m.pos[0], m.pos[2]], reach) {
            jag.see(jag_at(&at, x, z), || Place {
                x,
                z,
                note: format!("mouth {i}"),
            });
            for s in RINGS_M {
                gap.see(gap_px(&world.ground, &p, x, z, s), || Place {
                    x,
                    z,
                    note: format!("mouth {i}, triangles of {s:.0} m"),
                });
            }
        }
    }
    vec![jag.finish(), gap.finish(), top.finish()]
}

/// The points where the outline (value 0) crosses the lines of the 1 m grid.
fn outline(at: &impl Fn(f32, f32) -> f32, c: [f32; 2], reach: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let n = reach.ceil() as i32;
    let o = c.map(f32::round);
    for j in -n..=n {
        for i in -n..=n {
            let (x, z) = (o[0] + i as f32, o[1] + j as f32);
            let a = at(x, z);
            for [dx, dz] in [[1.0, 0.0], [0.0, 1.0]] {
                let b = at(x + dx, z + dz);
                if (a < 0.0) != (b < 0.0) {
                    let t = a / (a - b);
                    out.push([x + dx * t, z + dz * t]);
                }
            }
        }
    }
    out
}

/// How long the ground is open on the line into a mouth, in metres. A mouth
/// in a steep face has a short opening: the rock comes over the way in at
/// once. A long one reads as a trench or a pit in the slope.
fn open_top(at: &impl Fn(f32, f32) -> f32, c: [f32; 2], facing: [f32; 2], reach: f32) -> f32 {
    const STEP: f32 = 0.25;
    let n = (reach / STEP) as i32;
    let open = |k: i32| {
        let s = k as f32 * STEP;
        k.abs() <= n && at(c[0] + facing[0] * s, c[1] + facing[1] * s) < 0.0
    };
    // Only the opening of this mouth: the open part nearest to its middle.
    // Another mouth can lie on the same line.
    let Some(near) = (0..=n).flat_map(|k| [k, -k]).find(|&k| open(k)) else {
        return 0.0;
    };
    let up = (near..).take_while(|&k| open(k)).count();
    let down = (1..).take_while(|&k| open(near - k)).count();
    (up + down) as f32 * STEP
}

/// How far the outline is from an even line at a point, in metres: the mean
/// value on a small circle. An even line has 0, a corner has much.
fn jag_at(at: &impl Fn(f32, f32) -> f32, x: f32, z: f32) -> f32 {
    let sum: f32 = (0..8)
        .map(|k| {
            let (s, c) = crate::detmath::sin_cos(k as f32 * std::f32::consts::FRAC_PI_4);
            at(x + c * JAG_M, z + s * JAG_M)
        })
        .sum();
    (sum / 8.0).abs()
}

/// The open slit between the terrain with triangles of `s` metres and the
/// rim mesh, in pixels from the nearest place that shows this ring. The
/// skirt closes the slit where the terrain is lower than the rim.
fn gap_px(ground: &HeightMap, p: &CaveMeshParams, x: f32, z: f32, s: f32) -> f32 {
    let (gx, gz) = ((x / s).floor() * s, (z / s).floor() * s);
    let (tx, tz) = ((x - gx) / s, (z - gz) / s);
    let h = |i: f32, j: f32| ground.sample_world(gx + i * s, gz + j * s);
    let far = (h(0.0, 0.0) * (1.0 - tx) + h(1.0, 0.0) * tx) * (1.0 - tz)
        + (h(0.0, 1.0) * (1.0 - tx) + h(1.0, 1.0) * tx) * tz;
    let over = far - ground.sample_world(x, z);
    let slit = over.max(-over - p.rim_sink_m - p.skirt_m).max(0.0);
    // The distance between the two surfaces, not the height: on a cliff, a
    // triangle that is a metre off to the side is many metres off in height.
    let d = |i: f32, j: f32| {
        (ground.sample_world(x + i, z + j) - ground.sample_world(x - i, z - j)) * 0.5
    };
    let (sx, sz) = (d(1.0, 0.0), d(0.0, 1.0));
    slit / (1.0 + sx * sx + sz * sz).sqrt() * PIXELS / (RING_START * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trench_has_a_longer_open_top_than_a_mouth_in_a_wall() {
        // The ground is open between two values of x.
        let slot = |a: f32, b: f32| move |x: f32, _z: f32| (a - x).max(x - b);
        let wall = open_top(&slot(-1.0, 2.0), [0.0, 0.0], [1.0, 0.0], 20.0);
        let trench = open_top(&slot(-12.0, 6.0), [0.0, 0.0], [1.0, 0.0], 20.0);
        assert!((wall - 3.0).abs() < 0.5, "{wall}");
        assert!((trench - 18.0).abs() < 0.5, "{trench}");
        // A second opening farther on the line does not count.
        let two = |x: f32, z: f32| slot(-1.0, 2.0)(x, z).min(slot(10.0, 15.0)(x, z));
        let one = open_top(&two, [0.0, 0.0], [1.0, 0.0], 20.0);
        assert!((one - 3.0).abs() < 0.5, "{one}");
        // Across the slot, all of the line is open.
        assert!(open_top(&slot(-1.0, 2.0), [0.0, 0.0], [0.0, 1.0], 20.0) > 39.0);
    }

    /// A round hole of radius 6 m: the true distance has an even outline,
    /// a mask of 1 m squares (the hole bits before) does not.
    #[test]
    fn a_mask_is_jagged_and_a_distance_is_not() {
        let round = |x: f32, z: f32| x.hypot(z) - 6.0;
        let mask = |x: f32, z: f32| {
            if round(x.round(), z.round()) < 0.0 {
                -1.0
            } else {
                1.0
            }
        };
        let worst = |at: &dyn Fn(f32, f32) -> f32| {
            let f = |x: f32, z: f32| at(x, z);
            outline(&f, [0.0, 0.0], 9.0)
                .iter()
                .map(|p| jag_at(&f, p[0], p[1]))
                .fold(0.0, f32::max)
        };
        assert!(worst(&round) < 0.1, "{}", worst(&round));
        assert!(worst(&mask) > 0.3, "{}", worst(&mask));
    }

    #[test]
    fn even_ground_has_no_slit() {
        let g = HeightMap {
            size: 64,
            spacing: 1.0,
            data: vec![10.0; 64 * 64],
        };
        for s in RINGS_M {
            assert_eq!(gap_px(&g, &CaveMeshParams::default(), 3.3, 4.1, s), 0.0);
        }
    }
}

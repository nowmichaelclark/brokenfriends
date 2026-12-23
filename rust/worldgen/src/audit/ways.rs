//! The ways through the caves (S-259): the bear must fit through each
//! tunnel. No meshes, so it is quick (`--only ways`).

use super::{Acc, Finding, Place};
use crate::caves::EdgeKind;
use crate::fingerprint::GameZone;

/// The places beside the middle of a tunnel that must have some air: this
/// part of its radius.
const RING_PART: f32 = 0.6;
/// The step along a tunnel.
const STEP_M: f32 = 0.5;

pub(super) fn run(
    g: &GameZone,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let mut closed = Acc::new("cave_way_closed");
    let (h, caves) = (&g.zone.heights, &g.caves);
    let (mut tunnels, mut shut) = (0, 0);
    for sys in &caves.systems {
        for (ei, e) in sys.edges.iter().enumerate() {
            if e.kind != EdgeKind::Tunnel {
                continue;
            }
            tunnels += 1;
            // The longest part with no air near the middle.
            let (mut best, mut run) = ((0, [0.0; 3]), 0);
            for (w, r) in e.path.windows(2).zip(e.radii.windows(2)) {
                let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
                let flat = d[0].hypot(d[2]).max(1e-3);
                let side = [-d[2] / flat, d[0] / flat];
                let n = (flat.hypot(d[1]) / STEP_M).ceil().max(1.0) as i32;
                for k in 0..n {
                    let t = k as f32 / n as f32;
                    let p: [f32; 3] = std::array::from_fn(|i| w[0][i] + d[i] * t);
                    let ring = (r[0] + (r[1] - r[0]) * t) * RING_PART;
                    let open = (-1..=1).any(|s| {
                        (-1..=1).any(|u| {
                            let a = s as f32 * ring;
                            let q = [
                                p[0] + side[0] * a,
                                p[1] + u as f32 * ring,
                                p[2] + side[1] * a,
                            ];
                            q[1] >= h.sample_world(q[0], q[2]) || caves.cave_value(q) < 0.0
                        })
                    });
                    run = if open { 0 } else { run + 1 };
                    if run > best.0 {
                        best = (run, p);
                    }
                }
            }
            let long = best.0 as f32 * STEP_M;
            shut += (long > 0.0) as i32;
            let q = if best.0 > 0 { best.1 } else { e.path[0] };
            closed.see(long, || Place {
                x: q[0],
                z: q[2],
                note: format!(
                    "tunnel {ei} of system {}, {:.1} m wide, at y {:.1}",
                    sys.index,
                    e.radius_start_m.min(e.radius_end_m) * 2.0,
                    q[1]
                ),
            });
        }
    }
    facts.push(("ways", format!("{shut} of {tunnels} tunnels closed")));
    vec![closed.finish()]
}

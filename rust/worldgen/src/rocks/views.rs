//! Camera views of the rock forms, for the look tour and the example
//! `rocks`: the whole form, its foot with the bear, and the form from far.
//!
//! A view is a pure function of the zone and the forms. The line from the
//! eye to the form is checked against the ground and the other forms.

use super::{Form, Kind, Rocks};
use crate::detmath::sin_cos;
use crate::highlands::Zone;

/// The parts of a form to look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The whole form fills the picture.
    Whole,
    /// The foot, from the height of a low follow camera, with the bear.
    Foot,
    /// From about 200 m, where the near and the far mesh change.
    Far,
}

/// One camera view (world metres).
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// The feet of the bear, for a foot view.
    pub bear: Option<[f32; 3]>,
    /// No eye had a free line to the form.
    pub hidden: bool,
}

/// The distance of a far view, in metres.
const FAR_M: f32 = 200.0;

/// Tells if a point is in the rock of a form, or within `pad` of it.
fn in_other(rocks: &Rocks, but: usize, p: [f32; 3], pad: f32) -> bool {
    rocks.forms.iter().enumerate().any(|(i, f)| {
        i != but
            && (f.origin[0] - p[0]).hypot(f.origin[2] - p[2]) < f.reach_m + pad
            && p[1] < f.origin[1] + f.top_m + pad
            && f.shape(&rocks.style.look, p, 0.0) < pad
    })
}

/// The part of the line from the eye to the target that is free (0 to 1).
fn free_part(zone: &Zone, rocks: &Rocks, i: usize, eye: [f32; 3], to: [f32; 3], end: f32) -> f32 {
    let n = 48;
    let mut free = 0;
    for s in 1..=n {
        let t = s as f32 / n as f32 * end;
        let p = [
            eye[0] + (to[0] - eye[0]) * t,
            eye[1] + (to[1] - eye[1]) * t,
            eye[2] + (to[2] - eye[2]) * t,
        ];
        if p[1] < zone.heights.sample_world(p[0], p[2]) + 0.25 || in_other(rocks, i, p, 0.3) {
            break;
        }
        free = s;
    }
    free as f32 / n as f32
}

/// The best view of a form.
pub fn view(zone: &Zone, rocks: &Rocks, i: usize, which: Which) -> View {
    let f: &Form = &rocks.forms[i];
    let look = &rocks.style.look;
    let g = |x: f32, z: f32| zone.heights.sample_world(x, z);
    let r = f.parts_radius().max(2.0);
    let c = f.origin;
    let high = (c[1] + f.top_m - g(c[0], c[2])).max(1.5);
    let mut best: Option<(f32, View)> = None;
    let lifts: &[f32] = match which {
        Which::Whole => &[1.6, 4.0, 8.0, 14.0],
        Which::Foot => &[1.3],
        Which::Far => &[3.0, 12.0, 25.0, 40.0],
    };
    for k in 0..24 {
        let (s, co) = sin_cos(k as f32 * std::f32::consts::TAU / 24.0);
        // The picture is 1.78 times wider than high (75 degrees high).
        let (dist, target) = match which {
            Which::Whole => {
                let d = (r * 1.05 + 3.0).max(high * 1.1 + r * 0.6 + 2.0);
                (d, [c[0], g(c[0], c[2]) + high * 0.42, c[2]])
            }
            Which::Far => (FAR_M, [c[0], g(c[0], c[2]) + high * 0.4, c[2]]),
            Which::Foot => {
                // Walk in along this direction to the first rock over the
                // ground, and stand 3.5 m from it.
                let mut at = None;
                let mut d = f.reach_m + 2.0;
                while d > 0.0 {
                    let (x, z) = (c[0] + co * d, c[2] + s * d);
                    let y = g(x, z);
                    if f.shape(look, [x, y + 0.35, z], 0.0) < 0.0 {
                        at = Some((d, [x, y + 0.5, z]));
                        break;
                    }
                    d -= 0.3;
                }
                let Some((d, t)) = at else {
                    continue;
                };
                (d + 3.5, t)
            }
        };
        let (ex, ez) = (c[0] + co * dist, c[2] + s * dist);
        let edge = zone.heights.world_size() * 0.5 - 10.0;
        if ex.abs() > edge || ez.abs() > edge || zone.water.body_at(ex, ez).is_some() {
            continue;
        }
        for (li, lift) in lifts.iter().enumerate() {
            let eye = [ex, g(ex, ez) + lift, ez];
            if in_other(rocks, i, eye, 1.0) || f.shape(look, eye, 0.0) < 0.8 {
                continue;
            }
            // The last part of the line is in the form itself.
            let end = if which == Which::Foot { 0.7 } else { 0.55 };
            let free = free_part(zone, rocks, i, eye, target, end);
            // The sun stands toward -x -z (`sun_azimuth_degrees` 215):
            // prefer it behind the camera.
            let sun = co * 0.57 + s * 0.82;
            let tilt = ((eye[1] - target[1]) / dist).abs();
            // The side that shows the form: across an arch, up a slope.
            let [tc, ts] = f.turn;
            let face = match f.kind {
                Kind::Amphitheatre => co * tc + s * ts,
                Kind::Shelf | Kind::Ledges => co * ts - s * tc,
                Kind::Arch | Kind::Bridge | Kind::Knot | Kind::Dyke => (co * ts - s * tc).abs(),
                _ => 0.0,
            };
            let score = free * 10.0 - (sun + 1.0) * 1.2 - li as f32 * 0.4 - tilt * 2.0
                + if which == Which::Foot {
                    0.0
                } else {
                    face * 2.5
                };
            if best.as_ref().is_none_or(|b| score > b.0) {
                let bear = (which == Which::Foot).then(|| {
                    let (bx, bz) = (
                        target[0] + (ex - target[0]) * 0.33 - s * 0.6,
                        target[2] + (ez - target[2]) * 0.33 + co * 0.6,
                    );
                    [bx, g(bx, bz) + 0.05, bz]
                });
                best = Some((
                    score,
                    View {
                        eye,
                        target,
                        bear,
                        hidden: free < 0.99,
                    },
                ));
            }
        }
    }
    best.map_or(
        View {
            eye: [c[0] + r + 5.0, c[1] + high + 5.0, c[2]],
            target: c,
            bear: None,
            hidden: true,
        },
        |b| b.1,
    )
}

/// The form of a kind with the most to see: the biggest one. Prefers one
/// that a view can see.
pub fn best_of(
    rocks: &Rocks,
    zone: &Zone,
    kind: super::Kind,
    which: Which,
) -> Option<(usize, View)> {
    let mut order: Vec<usize> = (0..rocks.forms.len())
        .filter(|&i| rocks.forms[i].kind == kind)
        .collect();
    let score = |i: usize| rocks.forms[i].top_m * rocks.forms[i].reach_m;
    order.sort_by(|a, b| score(*b).total_cmp(&score(*a)).then(a.cmp(b)));
    let mut first = None;
    for i in order {
        let v = view(zone, rocks, i, which);
        if !v.hidden {
            return Some((i, v));
        }
        first.get_or_insert((i, v));
    }
    first
}

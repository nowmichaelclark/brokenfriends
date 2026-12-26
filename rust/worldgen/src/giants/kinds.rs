//! How each kind of giant grows. All sizes are in metres, before the size of
//! the world (`Ctx::size`). The first solid is the main one.

use super::solid::{Frame, Solid};
use super::{Ctx, Kind};
use crate::detmath::sin_cos;
use crate::noise::{fbm, hash01};
use crate::rocks::sdf::{add, cross, normalize, scale, sub, V3};
use crate::rocks::Rng;
use std::f32::consts::{PI, TAU};

/// The end of a prism.
#[derive(Clone, Copy)]
enum End {
    /// Cut off, with a lean to the side and up (rise for each metre).
    Cut([f32; 2]),
    /// A point this long, with its tip off the middle.
    Point(f32, [f32; 2]),
    /// The head gets thin over this length, as a chisel.
    Chisel(f32),
}

/// A section with `n` corners, `rx` to the side and `ry` up.
fn ngon(n: usize, rx: f32, ry: f32) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let (s, c) = sin_cos(i as f32 / n as f32 * TAU);
            [c * rx, s * ry]
        })
        .collect()
}

/// The section of a blade of selenite: flat over and under, with sharp sides.
fn blade(w: f32, t: f32) -> Vec<[f32; 2]> {
    let k = 0.74 * w;
    vec![[w, 0.0], [k, t], [-k, t], [-w, 0.0], [-k, -t], [k, -t]]
}

fn rect(w: f32, t: f32) -> Vec<[f32; 2]> {
    vec![[w, -t], [w, t], [-w, t], [-w, -t]]
}

/// A prism from `from` to `to` along the frame. `taper` is the size of the
/// head next to the foot.
#[allow(clippy::too_many_arguments)]
fn prism(
    f: &Frame,
    foot: V3,
    section: &[[f32; 2]],
    from: f32,
    to: f32,
    taper: f32,
    end: End,
    tint: f32,
) -> Solid {
    let ring = |along: f32, k: f32| -> Vec<V3> {
        section
            .iter()
            .map(|s| f.at(foot, along, [s[0] * k, s[1] * k]))
            .collect()
    };
    let base = ring(from, 1.0);
    match end {
        End::Cut(lean) => {
            let head = section
                .iter()
                .map(|s| {
                    let slide = s[0] * lean[0] + s[1] * lean[1];
                    let k = 1.0 + (taper - 1.0) * ((to + slide - from) / (to - from));
                    f.at(foot, to + slide, [s[0] * k, s[1] * k])
                })
                .collect();
            Solid::new(vec![base, head], None, tint)
        }
        End::Point(long, off) => {
            // The six faces of a point are not the same size.
            let head: Vec<V3> = section
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let slide = long * 0.22 * if i % 2 == 0 { 1.0 } else { -0.6 }
                        + s[0] * off[0] * 0.5
                        + s[1] * off[1] * 0.5;
                    let k = 1.0 + (taper - 1.0) * ((to - long + slide - from) / (to - from));
                    f.at(foot, to - long + slide, [s[0] * k, s[1] * k])
                })
                .collect();
            let r = section[0][0].abs().max(section[1][1].abs());
            let tip = f.at(foot, to, [off[0] * r * taper, off[1] * r * taper]);
            Solid::new(vec![base, head], Some(tip), tint)
        }
        End::Chisel(long) => {
            let head = section
                .iter()
                .map(|s| f.at(foot, to, [s[0] * taper * 0.8, s[1] * 0.12]))
                .collect();
            Solid::new(vec![base, ring(to - long, taper), head], None, tint)
        }
    }
}

/// How far back along the frame the foot goes until all of it is in the
/// ground.
fn root(cx: &Ctx, f: &Frame, foot: V3, section: &[[f32; 2]]) -> f32 {
    let mut back = 0.0;
    for _ in 0..40 {
        let under = section.iter().all(|s| {
            let p = f.at(foot, -back, *s);
            p[1] < cx.ground(p[0], p[2]) - 0.9
        });
        if under {
            break;
        }
        back += 1.5;
    }
    -back
}

/// A prism that stands in the ground at a place.
#[allow(clippy::too_many_arguments)]
fn rooted(
    cx: &Ctx,
    f: &Frame,
    at: [f32; 2],
    section: &[[f32; 2]],
    len: f32,
    taper: f32,
    end: End,
    tint: f32,
) -> Solid {
    let foot = [at[0], cx.ground(at[0], at[1]), at[1]];
    let from = root(cx, f, foot, section);
    prism(f, foot, section, from, len, taper, end, tint)
}

fn turn(way: [f32; 2], a: f32) -> [f32; 2] {
    let (s, c) = sin_cos(a);
    [way[0] * c - way[1] * s, way[0] * s + way[1] * c]
}

fn deg(a: f32) -> f32 {
    a * (PI / 180.0)
}

/// An upright block: a frame on the ground with the long side along `way`.
fn upright(way: [f32; 2]) -> Frame {
    // `side` is along `way`, `up` is across it.
    Frame::new([-way[1], way[0]], (1.0, 0.0), (0.0, 1.0))
}

pub(crate) fn make(kind: Kind, cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    match kind {
        Kind::Beams => beams(cx, r),
        Kind::Quartz => quartz(cx, r),
        Kind::Cubes => cubes(cx, r),
        Kind::Veins => veins(cx, r),
        Kind::Columns => columns(cx, r),
        Kind::Boxwork => boxwork(cx, r),
        Kind::Tufa => tufa(cx, r),
        Kind::Slabs => slabs(cx, r),
        Kind::Rose => rose(cx, r),
    }
}

/// A long crystal over a gorge, from rim to rim. Its top is a road.
pub(crate) fn bridge(kind: Kind, ends: [V3; 2], r: &mut Rng) -> Vec<Solid> {
    let axis = normalize(sub(ends[1], ends[0]));
    let f = Frame::along(axis);
    let len = crate::rocks::sdf::length(sub(ends[1], ends[0]));
    let w = (0.055 * len).clamp(1.6, 3.6);
    let section = match kind {
        Kind::Beams | Kind::Slabs | Kind::Rose | Kind::Tufa => blade(1.5 * w, 0.8 * w),
        Kind::Veins | Kind::Boxwork | Kind::Cubes => rect(0.9 * w, w),
        Kind::Quartz | Kind::Columns => ngon(6, 1.15 * w, 1.15 * w),
    };
    // The road is a little over the rims, so the ends are steps.
    let drop = |p: V3| [p[0], p[1] - 0.55 * w, p[2]];
    let (a, b) = (drop(ends[0]), drop(ends[1]));
    // It goes past the rims into the rock.
    let more = 7.0 + 1.5 * w;
    let mut out = vec![prism(
        &f,
        a,
        &section,
        -more,
        len + more,
        1.0,
        End::Cut([r.range(-0.3, 0.3), 0.2]),
        r.range(0.1, 0.4),
    )];
    // A second one leans on it.
    let k = r.range(0.35, 0.65);
    let mid = add(a, scale(sub(b, a), k));
    let way = turn([axis[0], axis[2]], deg(r.range(16.0, 30.0)));
    let l = (way[0] * way[0] + way[1] * way[1]).sqrt().max(1e-3);
    let (s, c) = sin_cos(deg(r.range(9.0, 18.0)));
    let g = Frame::new([way[0] / l, way[1] / l], (s, c), (0.0, 1.0));
    let thin: Vec<[f32; 2]> = section.iter().map(|q| [q[0] * 0.62, q[1] * 0.62]).collect();
    out.push(
        prism(
            &g,
            add(mid, [0.0, 0.7 * w, 0.0]),
            &thin,
            -0.62 * len,
            0.5 * len,
            0.8,
            End::Cut([0.3, 0.2]),
            r.range(0.4, 0.9),
        )
        .resting(),
    );
    out
}

/// A crystal from wall to wall of a cave (`hall.rs`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn beam(
    kind: Kind,
    f: &Frame,
    foot: V3,
    from: f32,
    to: f32,
    thick: f32,
    taper: f32,
    tint: f32,
) -> Solid {
    let section = match kind {
        Kind::Quartz => ngon(6, 1.2 * thick, 1.2 * thick),
        Kind::Cubes => rect(1.1 * thick, thick),
        _ => blade(1.9 * thick, 0.9 * thick),
    };
    prism(
        f,
        foot,
        &section,
        from,
        to,
        taper,
        End::Cut([0.0, 0.0]),
        tint,
    )
}

/// Gypsum in warm still water: few huge blades with no order. Each next one
/// crosses one that is there, so the field is a climb from blade to blade.
fn beams(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    // The first is the ramp: long, broad and not steep.
    let len = r.range(52.0, 78.0) * k;
    let (w, t) = (r.range(3.4, 4.8) * k, r.range(1.5, 2.3) * k);
    let way = turn(cx.way, r.range(-0.3, 0.3));
    let (s, c) = sin_cos(deg(r.range(17.0, 27.0)));
    let f = Frame::new(way, (s, c), (0.0, 1.0));
    let at = [
        cx.at[0] - way[0] * 0.38 * len,
        cx.at[1] - way[1] * 0.38 * len,
    ];
    out.push(rooted(
        cx,
        &f,
        at,
        &blade(w, t),
        len,
        r.range(0.7, 0.9),
        End::Chisel(1.6 * w),
        r.range(0.0, 0.3),
    ));
    let mut axes = vec![(at, cx.ground(at[0], at[1]), f, len, t, way)];
    let more = r.int(5, 7);
    for i in 0..more {
        // Which blade it crosses, and where.
        let on = if i < 2 {
            0
        } else {
            r.int(0, axes.len() as u32 - 1) as usize
        };
        let (a, y, g, l, th, on_way) = axes[on];
        let e = if i == 0 {
            r.range(0.62, 0.78)
        } else {
            r.range(0.35, 0.85)
        };
        let x = g.at([a[0], y, a[1]], e * l, [0.0, 0.0]);
        let steep = if i % 3 == 1 {
            r.range(48.0, 66.0)
        } else {
            r.range(24.0, 42.0)
        };
        let (s, c) = sin_cos(deg(steep));
        let side = if r.f() < 0.5 { 1.0 } else { -1.0 };
        let way = turn(on_way, side * deg(r.range(55.0, 140.0)));
        let tt = r.range(1.0, 2.0) * k;
        let ww = tt * r.range(1.7, 2.4);
        let f = Frame::new(way, (s, c), sin_cos(deg(r.range(-16.0, 16.0))));
        // It lies on the other blade.
        let through = add(x, [0.0, 0.75 * (th + tt), 0.0]);
        // Down from there to the ground.
        let mut d = 0.0;
        while d < 90.0 {
            let p = f.at(through, -d, [0.0, 0.0]);
            if p[1] < cx.ground(p[0], p[2]) {
                break;
            }
            d += 0.5;
        }
        let foot = f.at(through, -d, [0.0, 0.0]);
        let len = (d + r.range(9.0, 26.0) * k).clamp(16.0, 85.0);
        let section = blade(ww, tt);
        let from = root(cx, &f, foot, &section);
        out.push(prism(
            &f,
            foot,
            &section,
            from,
            len,
            r.range(0.65, 0.95),
            End::Chisel(1.5 * ww),
            r.f(),
        ));
        axes.push(([foot[0], foot[2]], foot[1], f, len, tt, way));
    }
    // Short swords round the feet: steps up, and a thicket.
    for (a, ..) in axes.clone() {
        for _ in 0..r.int(2, 3) {
            let q = r.range(0.0, TAU);
            let (s, c) = sin_cos(q);
            let d = r.range(3.0, 9.0) * k;
            let (ls, lc) = sin_cos(deg(r.range(12.0, 70.0)));
            let way = turn([c, s], r.range(-0.6, 0.6));
            let f = Frame::new(way, (ls, lc), sin_cos(deg(r.range(-30.0, 30.0))));
            let tt = r.range(0.35, 0.9) * k;
            out.push(rooted(
                cx,
                &f,
                [a[0] + c * d, a[1] + s * d],
                &blade(tt * 2.0, tt),
                r.range(5.0, 13.0) * k,
                0.8,
                End::Chisel(2.5 * tt),
                r.f(),
            ));
        }
    }
    out
}

/// Quartz from a cleft: many six-sided columns fan out of one root. The low
/// ones lie near the ground and are the way up. Some broke off: a flat top.
fn quartz(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    let lean = r.range(0.0, TAU);
    let big = r.range(4.2, 6.8) * k;
    let tall = big * r.range(6.0, 8.0);
    let many = r.int(17, 23);
    // Long points or short ones: one habit for the cluster.
    let sharp = r.range(1.3, 2.4);
    // The ways up: columns that fell lean from the ground on the root. The
    // first one ends at the side where the middle column leans away from the
    // bear, so it can climb on to the top. The fan has a gap over each of
    // them, because its columns hang over a bear that stands under them.
    let ways: Vec<[f32; 2]> = [PI, PI - 2.0, PI + 2.0][..r.int(2, 3) as usize]
        .iter()
        .map(|a| {
            let (s, c) = sin_cos(lean + a + r.range(-0.2, 0.2));
            [c, s]
        })
        .collect();
    for i in 0..many {
        let u = i as f32 / (many - 1) as f32;
        // The golden angle spreads them.
        let a = lean + i as f32 * 2.4 + r.range(-0.25, 0.25);
        let (s, c) = sin_cos(a);
        if i > 0 && ways.iter().any(|w| c * w[0] + s * w[1] > 0.83) {
            continue;
        }
        let tilt = if i == 0 {
            r.range(4.0, 14.0)
        } else {
            14.0 + 62.0 * u + r.range(-7.0, 7.0)
        };
        let radius = if i == 0 {
            big
        } else {
            big * (0.72 - 0.42 * u) * r.range(0.75, 1.15)
        };
        let len = if i == 0 {
            tall
        } else {
            tall * (0.86 - 0.5 * u) * r.range(0.7, 1.05)
        };
        let (ls, lc) = sin_cos(deg(90.0 - tilt));
        let f = Frame::new([c, s], (ls, lc), sin_cos(deg(r.range(-9.0, 9.0))));
        let d = if i == 0 { 0.0 } else { big * (0.55 + 1.15 * u) };
        let section = ngon(6, radius, radius * r.range(0.8, 1.0));
        let end = if i > 1 && r.f() < 0.24 {
            End::Cut([r.range(-0.35, 0.35), r.range(-0.5, 0.1)])
        } else {
            End::Point(radius * sharp, [r.range(-0.35, 0.35), r.range(-0.35, 0.35)])
        };
        let len = if matches!(end, End::Cut(_)) {
            len * 0.6
        } else {
            len
        };
        out.push(rooted(
            cx,
            &f,
            [cx.at[0] + c * d, cx.at[1] + s * d],
            &section,
            len.max(radius * (sharp + 1.2)),
            r.range(0.82, 0.98),
            end,
            r.f(),
        ));
    }
    for [c, s] in ways {
        let q = big * r.range(0.26, 0.36);
        let high = big * r.range(0.9, 1.5);
        let (ls, lc) = sin_cos(deg(r.range(14.0, 24.0)));
        let long = high / ls;
        let at = [
            cx.at[0] + c * (long * lc + 0.4 * big),
            cx.at[1] + s * (long * lc + 0.4 * big),
        ];
        // Down the slope it is longer.
        let drop = cx.ground(cx.at[0], cx.at[1]) - cx.ground(at[0], at[1]);
        let long = (long + drop / ls).clamp(0.6 * long, 1.6 * long);
        let f = Frame::new([-c, -s], (ls, lc), (0.0, 1.0));
        out.push(rooted(
            cx,
            &f,
            at,
            &ngon(6, q, q),
            long,
            0.96,
            End::Cut([0.1, 0.2]),
            r.f(),
        ));
    }
    // Small ones on the ground round the root.
    for _ in 0..r.int(9, 14) {
        let (s, c) = sin_cos(r.range(0.0, TAU));
        let d = big * r.range(2.0, 4.6);
        let (ls, lc) = sin_cos(deg(r.range(35.0, 85.0)));
        let f = Frame::new([c, s], (ls, lc), sin_cos(r.range(0.0, 1.0)));
        let q = r.range(0.35, 1.1) * k;
        out.push(rooted(
            cx,
            &f,
            [cx.at[0] + c * d, cx.at[1] + s * d],
            &ngon(6, q, q),
            q * r.range(4.0, 7.0),
            0.92,
            End::Point(q * sharp, [0.1, 0.2]),
            r.f(),
        ));
    }
    out
}

/// Salt grows as cubes, one into the corner of the other. A cube that grows
/// fast at its edges is hollow, with stairs down to its middle.
fn cubes(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    let way = turn(cx.way, r.range(-0.2, 0.2));
    let block = |at: [f32; 2], half: [f32; 2], y0: f32, y1: f32, way: [f32; 2], tint: f32| {
        prism(
            &upright(way),
            [at[0], y0, at[1]],
            &rect(half[0], half[1]),
            0.0,
            y1 - y0,
            1.0,
            End::Cut([0.0, 0.0]),
            tint,
        )
    };
    let local = |a: f32, b: f32| {
        [
            cx.at[0] + way[0] * a - way[1] * b,
            cx.at[1] + way[1] * a + way[0] * b,
        ]
    };
    let low = |at: [f32; 2], h: f32| {
        let mut y = cx.ground(at[0], at[1]);
        for (a, b) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            y = y.min(cx.ground(at[0] + a * h * 1.45, at[1] + b * h * 1.45));
            y = y.min(cx.ground(at[0] + a * h, at[1] + b * h));
        }
        y - 1.2
    };
    let y = cx.level(cx.at[0], cx.at[1]);
    // The hollow cube: square rings, each lower than the one round it.
    let half = r.range(9.0, 13.0) * k;
    let high = half * r.range(1.4, 1.8);
    let steps = (half / 1.7).floor().max(3.0) as i32;
    let step = half / (steps as f32 + 0.8);
    let base = low(cx.at, half);
    let rise = high / (steps as f32 + 1.0);
    for i in 0..steps {
        let out_r = half - i as f32 * step;
        let mid = out_r - 0.5 * step;
        let top = y + high - i as f32 * rise * r.range(0.96, 1.04);
        let tint = 0.15 + 0.6 * i as f32 / steps as f32;
        // Four walls round, each from a corner to the next, no overlap.
        for q in 0..4 {
            let (a, b, h) = match q {
                0 => (0.5 * step, mid, [out_r - 0.5 * step, 0.5 * step]),
                1 => (-mid, 0.5 * step, [0.5 * step, out_r - 0.5 * step]),
                2 => (-0.5 * step, -mid, [out_r - 0.5 * step, 0.5 * step]),
                _ => (mid, -0.5 * step, [0.5 * step, out_r - 0.5 * step]),
            };
            // One wall of the outer rings is broken: the way in.
            let cut = if q == 2 && i < 3 { 0.42 } else { 1.0 };
            out.push(block(
                local(a, b),
                h,
                base,
                y + (top - y) * cut + 0.05 * q as f32,
                way,
                tint,
            ));
        }
    }
    let core = half - steps as f32 * step;
    out.push(block(
        cx.at,
        [core, core],
        base,
        y + high - steps as f32 * rise,
        way,
        0.9,
    ));
    // Solid cubes grown into it, each with smaller ones on its corners.
    let mut grown: Vec<([f32; 2], f32, f32)> = vec![([0.0, 0.0], half, y + high)];
    for i in 0..r.int(18, 25) {
        let on = if i < 5 {
            0
        } else {
            r.int(0, grown.len() as u32 - 1) as usize
        };
        let (c, h, top) = grown[on];
        let u = r.range(0.36, 0.74);
        let own = (h * u).max(0.9 * k);
        let q = r.int(0, 3) as usize;
        let (sa, sb) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][q];
        let slide = r.range(-0.6, 1.0);
        let d = h + own * r.range(0.15, 0.6);
        let p = if r.f() < 0.5 {
            [c[0] + sa * d, c[1] + sb * h * slide]
        } else {
            [c[0] + sa * h * slide, c[1] + sb * d]
        };
        let at = local(p[0], p[1]);
        let g = cx.level(at[0], at[1]);
        // Its top is a step under the top that it grew on, or in the ground.
        // Some grow over it: the heap is a stair to a high top.
        let over = if i % 3 == 0 {
            own * r.range(0.5, 1.3)
        } else {
            -own * r.range(0.3, 1.3)
        };
        let t = (top + over).min(g + own * 3.4).max(g + own * 0.7);
        // It leans a little out of the order of the others.
        let w = if r.f() < 0.3 {
            turn(way, r.range(0.25, 0.8))
        } else {
            way
        };
        out.push(block(
            at,
            [own, own * r.range(0.86, 1.14)],
            low(at, own),
            t,
            w,
            r.f(),
        ));
        if own > 1.6 {
            grown.push((p, own, t));
        }
    }
    // One great cube stands on its corner in the heap.
    let own = half * r.range(0.55, 0.72);
    let (ls, lc) = sin_cos(deg(r.range(48.0, 66.0)));
    let f = Frame::new(turn(way, 0.7), (ls, lc), sin_cos(deg(r.range(12.0, 24.0))));
    let at = local(-half - own * 0.9, half * r.range(-0.5, 0.5));
    let foot = [at[0], cx.ground(at[0], at[1]) + 0.35 * own, at[1]];
    let sec = rect(own, own);
    let from = root(cx, &f, foot, &sec).min(-0.9 * own);
    out.push(prism(
        &f,
        foot,
        &sec,
        from,
        1.1 * own,
        1.0,
        End::Cut([0.0, 0.0]),
        0.3,
    ));
    out
}

/// A vein that stays when the rock round it goes: a wall across the land with
/// gaps, and cross walls along the other cracks.
fn veins(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    let seed = r.u32();
    let high = r.range(19.0, 33.0) * k;
    let long = r.range(95.0, 170.0);
    // One wall: pieces that stand edge to edge, with a ragged top. The pieces
    // share the line of the top, so they read as one sheet of quartz.
    let wall = |out: &mut Vec<Solid>,
                at: [f32; 2],
                way: [f32; 2],
                long: f32,
                high: f32,
                thick: f32,
                s: u32| {
        let shape = |d: f32| {
            // The ends are low, so the bear walks up on the top.
            let ends = ((1.0 - (2.0 * d / long).abs()) * 2.4).clamp(0.0, 1.0);
            let n = fbm(d / 26.0, 0.5, s, 3, 2.0, 0.55).value;
            (high * ends * (0.74 + 0.75 * n)).clamp(0.6, high * 1.15)
        };
        // The line of the wall is a little bent.
        let point = |d: f32, off: f32| {
            let w = off + 5.0 * fbm(d / 60.0, 7.5, s, 1, 2.0, 0.5).value;
            [
                at[0] + way[0] * d - way[1] * w,
                at[1] + way[1] * d + way[0] * w,
            ]
        };
        let mut d = -0.5 * long;
        let mut i = 0;
        while d < 0.5 * long {
            let u = |q: i32| hash01(i, q, s);
            let l = 3.6 + 5.4 * u(1);
            let e = d + l;
            // Where the vein was thin it broke out: a gap to squeeze through,
            // or a window with a bridge over it.
            let thin_at = |d: f32| fbm(d / 21.0, 3.5, s, 2, 2.0, 0.5).value < -0.2;
            // Teeth: each piece broke at its own height.
            let tooth = 0.82 + 0.3 * u(2);
            let (h0, h1) = (shape(d) * tooth, shape(e) * tooth * (0.92 + 0.16 * u(6)));
            let piece =
                |a: f32, b: f32, off: f32, th: f32, y: Option<f32>, h: [f32; 2], tint: f32| {
                    let (p, q) = (point(a, off), point(b, off));
                    let ring = |k: f32, y: [f32; 2]| {
                        let t = th * k;
                        let n = [-way[1] * t, way[0] * t];
                        vec![
                            [p[0] - n[0], y[0], p[1] - n[1]],
                            [p[0] + n[0], y[0], p[1] + n[1]],
                            [q[0] + n[0], y[1], q[1] + n[1]],
                            [q[0] - n[0], y[1], q[1] - n[1]],
                        ]
                    };
                    let (gp, gq) = (cx.ground(p[0], p[1]), cx.ground(q[0], q[1]));
                    let mut low = f32::MAX;
                    for c in ring(1.0, [0.0, 0.0]) {
                        low = low.min(cx.ground(c[0], c[2]));
                    }
                    let foot = y.map_or([low - 1.5; 2], |y| [gp + y, gq + y]);
                    let head = [gp + h[0], gq + h[1]];
                    outward(Solid::new(
                        vec![ring(1.0, foot), ring(0.62, head)],
                        None,
                        tint,
                    ))
                };
            let th = thick * (0.85 + 0.3 * u(3));
            if thin_at(d) && i > 0 && e < 0.45 * long {
                if h0.min(h1) > 9.0 && u(4) < 0.7 && !thin_at(e) {
                    let y = h0.min(h1) * (0.45 + 0.2 * u(5));
                    out.push(
                        piece(d - 0.4, e + 0.4, 0.0, 0.8 * th, Some(y), [h0, h1], u(8)).bridging(),
                    );
                }
            } else {
                // A thin overlap, so no light comes through.
                let off = 0.7 * th * (u(7) - 0.5);
                out.push(piece(
                    d - 0.25,
                    e + 0.25,
                    off,
                    th,
                    None,
                    [h0, h1],
                    0.7 * u(8),
                ));
                // Points of quartz that grew into the open crack: pegs to climb.
                if u(14) < 0.24 && h0.min(h1) > 5.0 {
                    // One druse: they fan out of one place.
                    let c = point(d + l * (0.3 + 0.4 * u(16)), 0.0);
                    let y = cx.ground(c[0], c[1]) + h0.min(h1) * (0.15 + 0.5 * u(17));
                    for q in 0..5 {
                        let v = |k: i32| hash01(i * 8 + q, k, s ^ 0x51);
                        let side = if u(15) < 0.5 { 1.0 } else { -1.0 };
                        let out_way = turn([-way[1] * side, way[0] * side], 1.9 * (v(2) - 0.5));
                        let f = Frame::new(out_way, sin_cos(deg(-8.0 + 62.0 * v(3))), (0.0, 1.0));
                        let rad = (0.45 + 0.75 * v(4)) * k;
                        out.push(
                            prism(
                                &f,
                                [c[0], y, c[1]],
                                &ngon(6, rad, rad),
                                0.0,
                                th + rad * (3.0 + 3.5 * v(5)),
                                0.95,
                                End::Point(1.4 * rad, [0.2, 0.2]),
                                0.2 + 0.8 * v(6),
                            )
                            .resting(),
                        );
                    }
                }
                // A ledge where a slab came off.
                if u(9) < 0.65 && h0.min(h1) > 4.0 {
                    let side = if u(10) < 0.5 { 1.0 } else { -1.0 };
                    let h = h0.min(h1) * (0.25 + 0.45 * u(11));
                    let (a, b) = (d + 0.12 * l, e - 0.2 * l * u(12));
                    let off = side * th * 1.45;
                    out.push(piece(a, b, off, 0.75 * th, None, [h, h * 0.9], u(13)));
                }
            }
            d = e;
            i += 1;
        }
    };
    let thick = r.range(1.1, 1.9) * k;
    // The main solid must stand: start with a pillar at the middle.
    out.push(rooted(
        cx,
        &upright(cx.way),
        cx.at,
        &ngon(6, 5.0 * k, 1.9 * thick),
        high * 0.8,
        0.7,
        End::Cut([0.25, 0.1]),
        0.2,
    ));
    wall(&mut out, cx.at, cx.way, long, high, thick, seed);
    for i in 0..r.int(2, 3) {
        let d = (i as f32 - 0.9 + r.range(-0.2, 0.2)) * long * 0.27;
        let at = [cx.at[0] + cx.way[0] * d, cx.at[1] + cx.way[1] * d];
        let l = r.range(34.0, 70.0);
        let h = high * r.range(0.4, 0.72);
        wall(&mut out, at, cx.cross, l, h, thick * 0.7, seed ^ (77 + i));
    }
    out
}

/// Lava that cooled slowly: six-sided columns, broken at different heights.
/// The heights wind up round the middle as a stair, and end at a cliff.
fn columns(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let col = r.range(2.1, 2.9) * k;
    let (rx, rz) = (r.range(23.0, 33.0) * k, r.range(18.0, 25.0) * k);
    let high = r.range(27.0, 44.0) * k;
    let from = r.range(0.0, TAU);
    let turns = r.range(0.85, 1.25);
    let seed = r.u32();
    let fan = r.range(0.0, 0.32);
    // The columns stand close: the width between two flat sides.
    let (ix, iz) = (1.5 * col, 1.732 * col);
    let (nx, nz) = ((rx / ix) as i32 + 1, (rz / iz) as i32 + 1);
    let mut out = Vec::new();
    for i in -nx..=nx {
        for j in -nz..=nz {
            let px = i as f32 * ix;
            let pz = (j as f32 + if i % 2 == 0 { 0.0 } else { 0.5 }) * iz;
            let e = (px / rx) * (px / rx) + (pz / rz) * (pz / rz);
            let u = |q: i32| hash01(i * 64 + j, q, seed);
            if e > 0.86 + 0.3 * u(0) {
                continue;
            }
            let e = e.min(1.0).sqrt();
            // 0 to 1 round the middle (a turn from the foot to the top).
            let a = atan2_turn(pz, px) - from / TAU;
            let a = a - a.floor();
            let stair = (a * turns).min(1.0);
            // The middle is a high stack, the outside is the stair.
            let core = ((0.30 - e) / 0.12).clamp(0.0, 1.0);
            // The stair is lower at its outer edge: two ways up.
            let edge = 1.0 - 0.42 * ((e - 0.55) / 0.45).clamp(0.0, 1.0) * (1.0 - stair);
            let h = high * (0.04 + 0.86 * stair * edge);
            let mut h = h + (high - h) * core;
            // They break at beds of one height, with a loose one here and there.
            let bed = 1.35 * k;
            h = (h / bed).round() * bed + bed * 0.6 * (u(1) - 0.5);
            if u(2) < 0.07 {
                h *= 0.55;
            }
            let at = [
                cx.at[0] + cx.way[0] * px - cx.way[1] * pz,
                cx.at[1] + cx.way[1] * px + cx.way[0] * pz,
            ];
            let out_way = [
                (cx.way[0] * px - cx.way[1] * pz) / rx,
                (cx.way[1] * px + cx.way[0] * pz) / rx,
            ];
            let up = upright(cx.way);
            let axis = normalize([out_way[0] * fan, 1.0, out_way[1] * fan]);
            let f = Frame { axis, ..up };
            out.push(rooted(
                cx,
                &f,
                at,
                &ngon(6, col * 0.985, col * 0.985),
                h.max(0.8),
                1.0,
                End::Cut([0.12 * (u(3) - 0.5), 0.12 * (u(4) - 0.5)]),
                u(5) * 0.8 + 0.2 * stair,
            ));
        }
    }
    // Drums that fell off the cliff.
    for _ in 0..r.int(5, 9) {
        let (s, c) = sin_cos(r.range(0.0, TAU));
        let d = r.range(1.12, 1.5);
        let at = [cx.at[0] + c * d * rx, cx.at[1] + s * d * rx];
        let (ls, lc) = sin_cos(deg(r.range(-6.0, 16.0)));
        let f = Frame::new(turn([c, s], r.range(-1.0, 1.0)), (ls, lc), (0.0, 1.0));
        let foot = [at[0], cx.ground(at[0], at[1]) + 0.35 * col, at[1]];
        let l = r.range(2.0, 7.0) * k;
        let mut s = prism(
            &f,
            foot,
            &ngon(6, col, col),
            -l,
            l,
            1.0,
            End::Cut([0.1, 0.0]),
            r.f(),
        );
        // One end is in the ground, so it does not hang on a slope.
        let deep = s.rings[0]
            .iter()
            .map(|p| p[1] - cx.ground(p[0], p[2]) + 0.5)
            .fold(0.0, f32::max);
        if deep > 0.0 {
            s = s.shifted([0.0, -deep, 0.0]);
        }
        out.push(s);
    }
    // The highest first: it is the main one.
    out.sort_by(|a, b| b.hi[1].total_cmp(&a.hi[1]));
    out
}

/// The way of a point round the middle, 0 to 1, with no `atan2` of the C
/// library (about: good enough for a stair).
fn atan2_turn(y: f32, x: f32) -> f32 {
    let s = x.abs() + y.abs();
    if s < 1e-6 {
        return 0.0;
    }
    let d = 0.25 * (1.0 - x / s);
    if y < 0.0 {
        1.0 - d
    } else {
        d
    }
}

/// Mineral filled the cracks, and the rock between them went away: a ridge of
/// open boxes with thin walls. The boxes are shelves and a ladder.
fn boxwork(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let seed = r.u32();
    let cell = r.range(5.0, 7.0) * k;
    let long = r.range(44.0, 68.0) * k;
    let rows = r.int(4, 6) as i32;
    let cols = (long / cell).round() as i32;
    let depth = r.range(4.0, 5.5) * k;
    let thin = r.range(0.32, 0.5) * k;
    let shear = r.range(-0.55, 0.55);
    let mut out = Vec::new();
    let base = cx.ground(cx.at[0], cx.at[1]);
    // The outline: a ridge that is high in the middle.
    let top = |c: f32| {
        let u = (2.0 * (c / cols as f32) - 1.0).abs();
        rows as f32 * (1.0 - u * u * 0.8) + 1.1 * fbm(c / 2.6, 3.5, seed, 2, 2.0, 0.5).value
    };
    let mut bones: Vec<Solid> = Vec::new();
    for layer in 0..2 {
        let s = seed ^ (layer as u32 * 991);
        let back = (layer as f32 - 0.5) * 1.7 * depth;
        // A corner of the net in the plane of the ridge.
        let node = |i: i32, j: i32| -> [f32; 2] {
            let jx = 0.62 * (hash01(i, j, s) - 0.5);
            let jy = 0.5 * (hash01(i, j, s ^ 5) - 0.5);
            let x = i as f32 + jx + shear * (j as f32 * 0.6) + 0.5 * layer as f32;
            [
                (x - 0.5 * cols as f32) * cell,
                (j as f32 + jy - 0.55 * layer as f32) * cell * 0.88,
            ]
        };
        let bend = |x: f32| 0.16 * long * fbm(x / (0.8 * long), 9.5, seed, 1, 2.0, 0.5).value;
        let place = |p: [f32; 2], z: f32| -> V3 {
            let z = z + bend(p[0]);
            [
                cx.at[0] + cx.way[0] * p[0] - cx.way[1] * z,
                base + p[1],
                cx.at[1] + cx.way[1] * p[0] + cx.way[0] * z,
            ]
        };
        let mut wall = |a: [f32; 2], b: [f32; 2], u: f32, tint: f32| {
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(0.1);
            let n = [-d[1] / l * thin, d[0] / l * thin];
            let e = [d[0] / l * thin * 0.8, d[1] / l * thin * 0.8];
            let (a, b) = ([a[0] - e[0], a[1] - e[1]], [b[0] + e[0], b[1] + e[1]]);
            // The front edge comes out more or less.
            let (z0, z1) = (
                back - depth * (0.75 + 0.5 * u),
                back + depth * (0.75 + 0.4 * (1.0 - u)),
            );
            let q = |p: [f32; 2], s: f32| [p[0] + n[0] * s, p[1] + n[1] * s];
            let ring = |z: f32| {
                vec![
                    place(q(a, -1.0), z),
                    place(q(a, 1.0), z),
                    place(q(b, 1.0), z),
                    place(q(b, -1.0), z),
                ]
            };
            bones.push(Solid::new(vec![ring(z0), ring(z1)], None, tint));
        };
        for j in -2..=rows {
            for i in 0..=cols {
                let u = |q: i32| hash01(i * 32 + j, q, s ^ 21);
                let inside = |i: i32, j: i32| (j as f32) <= top(i as f32) && i >= 0 && i <= cols;
                if !inside(i, j) {
                    continue;
                }
                // Up, and to the side. Some are broken out.
                if inside(i, j + 1) && u(0) > 0.12 {
                    wall(node(i, j), node(i, j + 1), u(1), u(2));
                }
                if inside(i + 1, j) && u(3) > 0.2 {
                    wall(node(i, j), node(i + 1, j), u(4), u(5));
                }
                // A cross wall makes boxes with three corners.
                if inside(i + 1, j + 1) && u(6) < 0.3 {
                    wall(node(i, j), node(i + 1, j + 1), u(7), u(8));
                }
            }
        }
    }
    // The rib in the middle: the rock that is left, low, and in the ground.
    let f = upright(cx.way);
    out.push(rooted(
        cx,
        &f,
        cx.at,
        &ngon(8, 0.30 * long, 0.55 * depth),
        0.30 * rows as f32 * cell,
        0.6,
        End::Cut([0.06, 0.1]),
        1.0,
    ));
    // Turn each wall the right way round (the way of the net is free).
    out.extend(bones.into_iter().map(|b| outward(b).resting()));
    out
}

/// A solid whose rings turn the wrong way gets them the other way round.
fn outward(s: Solid) -> Solid {
    let m = scale(add(s.middle(0), s.middle(s.rings.len() - 1)), 0.5);
    if s.distance(m) <= 0.0 {
        return s;
    }
    let back = |r: &Vec<V3>| r.iter().rev().copied().collect();
    Solid::new(s.rings.iter().map(back).collect(), s.apex, s.tint)
}

/// A spring under a lake builds a tower of lime round its water. When the
/// water goes, the tower is hollow: a way in at the foot, a way up inside.
fn tufa(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    let many = r.int(3, 5);
    for n in 0..many {
        let scale_ = if n == 0 { 1.0 } else { r.range(0.4, 0.75) };
        let rad = r.range(6.5, 9.0) * k * scale_;
        let high = r.range(27.0, 42.0) * k * scale_ * if n == 0 { 1.0 } else { r.range(0.8, 1.1) };
        let (d, side) = if n == 0 {
            (0.0, 0.0)
        } else {
            let s = if n % 2 == 0 { 1.0 } else { -1.0 };
            (
                s * (n as f32 * 0.5 + 0.7) * 13.0 * k,
                r.range(-8.0, 8.0) * k,
            )
        };
        let at = [
            cx.at[0] + cx.way[0] * d + cx.cross[0] * side,
            cx.at[1] + cx.way[1] * d + cx.cross[1] * side,
        ];
        tower(cx, r, at, rad, high, &mut out);
    }
    out
}

fn tower(cx: &Ctx, r: &mut Rng, at: [f32; 2], rad: f32, high: f32, out: &mut Vec<Solid>) {
    const N: usize = 9;
    let seed = r.u32();
    let y = cx.level(at[0], at[1]);
    let mut low = cx.ground(at[0], at[1]);
    for i in 0..8 {
        let (s, c) = sin_cos(i as f32 / 8.0 * TAU);
        low = low.min(cx.ground(at[0] + c * rad * 1.3, at[1] + s * rad * 1.3));
    }
    let floors = (high / (0.62 * rad).clamp(2.6, 5.0)).round().max(3.0) as i32;
    let lean = [r.range(-0.12, 0.12), r.range(-0.12, 0.12)];
    let wall = (0.24 * rad).clamp(0.6, 1.8);
    // The corners of the shell: level `j` of the tower, corner `i`.
    let corner = |j: i32, i: usize, inner: bool| -> V3 {
        let u = j as f32 / floors as f32;
        let i = i % N;
        let bulge = 1.12 - 0.62 * u + 0.16 * (hash01(j, 77, seed) - 0.5);
        let n = 1.0 + 0.26 * (hash01(i as i32, j, seed) - 0.5);
        let q = if inner {
            (rad * bulge - wall).max(0.7)
        } else {
            rad * bulge * n
        };
        let (s, c) = sin_cos((i as f32 + 0.35 * hash01(i as i32, 5, seed)) / N as f32 * TAU);
        let h = if j == 0 {
            low - 1.5
        } else {
            y + high * u + 0.9 * (hash01(i as i32, j, seed ^ 3) - 0.5)
        };
        [
            at[0] + c * q + lean[0] * high * u * u,
            h,
            at[1] + s * q + lean[1] * high * u * u,
        ]
    };
    let door = r.int(0, N as u32 - 1) as usize;
    let first = out.len();
    for j in 0..floors {
        for i in 0..N {
            // The doors: one at the foot over two floors, and windows.
            let gone = j < 2 && (i == door || j == 0 && i == (door + 4) % N)
                || j > 0 && j + 1 < floors && hash01(i as i32, j, seed ^ 9) < 0.09
                || j + 1 == floors && hash01(i as i32, j, seed ^ 9) < 0.45;
            if gone {
                continue;
            }
            let ring = |j: i32| {
                vec![
                    corner(j, i, true),
                    corner(j, i + 1, true),
                    corner(j, i + 1, false),
                    corner(j, i, false),
                ]
            };
            let tint = 0.7 * hash01(i as i32, j, seed ^ 11) + 0.3 * (j % 2) as f32;
            let s = outward(Solid::new(vec![ring(j), ring(j + 1)], None, tint));
            out.push(if j == 0 { s } else { s.resting() });
        }
        // The stair inside: a shelf at the wall, further round at each floor.
        for q in 0..2 {
            let i = (door + 2 + 2 * j as usize + q) % N;
            let step = |c: V3, up: f32| [c[0], c[1] + up, c[2]];
            let (a, b) = (corner(j + 1, i, true), corner(j + 1, i + 1, true));
            let mid = [
                at[0] + lean[0] * high * 0.2,
                a[1],
                at[1] + lean[1] * high * 0.2,
            ];
            let toward = |p: V3| {
                let v = sub(mid, p);
                let l = (v[0] * v[0] + v[2] * v[2]).sqrt().max(0.1);
                let w = (0.42 * l).min(2.2) / l;
                [p[0] + v[0] * w, p[1], p[2] + v[2] * w]
            };
            let away = |p: V3| {
                let v = sub(p, mid);
                let l = (v[0] * v[0] + v[2] * v[2]).sqrt().max(0.1);
                [p[0] + v[0] / l * 0.5, p[1], p[2] + v[2] / l * 0.5]
            };
            let hgt = -(high / floors as f32) * (0.75 - 0.5 * q as f32);
            let (a, b) = ([a[0], b[1].min(a[1]), a[2]], [b[0], b[1].min(a[1]), b[2]]);
            let ring = |up: f32| {
                vec![
                    step(toward(a), up),
                    step(toward(b), up),
                    step(away(b), up),
                    step(away(a), up),
                ]
            };
            let shelf = Solid::new(vec![ring(hgt - 0.6), ring(hgt)], None, 0.9);
            out.push(outward(shelf).resting());
        }
    }
    // The part of the foot opposite the door is the main solid.
    if first == 0 && out.len() > 3 {
        out.swap(0, 3);
    }
}

/// Ice that was pushed: slabs lie on each other like fallen cards, with rooms
/// under them, and blades stand up between them.
fn slabs(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    let long = r.range(46.0, 78.0) * k;
    let n = r.int(8, 11);
    for i in 0..n {
        let u = i as f32 / (n - 1) as f32 - 0.5;
        // From the middle out, so the first is the highest.
        let u = if i == 0 { 0.0 } else { u };
        let big = 1.0 - 1.1 * u.abs();
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let half = r.range(7.0, 11.0) * k * (0.6 + 0.4 * big);
        let len = r.range(26.0, 42.0) * k * (0.45 + 0.55 * big);
        let thick = r.range(0.8, 1.5) * k;
        let way = turn(cx.cross, r.range(-0.35, 0.35));
        let way = [way[0] * side, way[1] * side];
        let (s, c) = sin_cos(deg(r.range(24.0, 52.0)));
        let f = Frame::new(way, (s, c), sin_cos(deg(r.range(-12.0, 12.0))));
        let d = u * long;
        let at = [
            cx.at[0] + cx.way[0] * d - way[0] * 0.30 * len,
            cx.at[1] + cx.way[1] * d - way[1] * 0.30 * len,
        ];
        // A broken plate: five corners.
        let e = r.range(0.55, 0.85);
        let sec = [
            [half, -thick],
            [half, thick],
            [-half * e, thick],
            [-half, 0.2 * thick],
            [-half * e, -thick],
        ];
        out.push(rooted(
            cx,
            &f,
            at,
            &sec,
            len,
            r.range(0.7, 0.95),
            End::Cut([r.range(-0.6, 0.6), 0.0]),
            r.f(),
        ));
    }
    // Needles: ice that the sun cut (penitentes).
    for _ in 0..r.int(12, 18) {
        let a = r.range(-0.6, 0.6) * long;
        let b = r.range(-1.0, 1.0) * 17.0 * k;
        let at = [
            cx.at[0] + cx.way[0] * a + cx.cross[0] * b,
            cx.at[1] + cx.way[1] * a + cx.cross[1] * b,
        ];
        let q = r.range(0.7, 2.0) * k;
        let way = turn(cx.way, r.range(-0.3, 0.3));
        let (s, c) = sin_cos(deg(r.range(72.0, 88.0)));
        out.push(rooted(
            cx,
            &Frame::new(way, (s, c), (0.0, 1.0)),
            at,
            &ngon(5, q * 1.7, q * 0.8),
            q * r.range(6.0, 11.0),
            0.5,
            End::Point(q * 3.0, [0.2, 0.1]),
            r.f(),
        ));
    }
    out
}

/// Plates that grew through each other from one middle, like a rose: gypsum or
/// barite with sand in it, or scales of iron ore.
fn rose(cx: &Ctx, r: &mut Rng) -> Vec<Solid> {
    let k = cx.size;
    let mut out = Vec::new();
    let big = r.range(13.0, 19.0) * k;
    let y = cx.ground(cx.at[0], cx.at[1]);
    let n = r.int(12, 17);
    let from = r.range(0.0, TAU);
    for i in 0..n {
        let u = i as f32 / (n - 1) as f32;
        // The petals: upright in the middle, lower and flatter outside.
        let a = from + i as f32 * 2.4 + r.range(-0.3, 0.3);
        let (s, c) = sin_cos(a);
        let (ns, nc) = sin_cos(deg(4.0 + 58.0 * u + r.range(-8.0, 8.0)));
        let normal = [c * nc, ns, s * nc];
        let side = normalize(cross([0.0, 1.0, 0.0], normal));
        let f = Frame {
            axis: normal,
            side,
            up: cross(normal, side),
        };
        let rad = big * (0.78 - 0.24 * u) * r.range(0.85, 1.12);
        let t = (0.05 * rad).max(0.45);
        let d = big * (0.06 + 0.82 * u);
        let mid = [
            cx.at[0] + c * d,
            y + big * (0.62 - 0.42 * u),
            cx.at[1] + s * d,
        ];
        // A lens: thin at its edge, with two broad faces.
        let sec: Vec<[f32; 2]> = ngon(10, rad, rad * r.range(0.82, 1.0));
        let ring = |along: f32, q: f32| -> Vec<V3> {
            sec.iter()
                .map(|s| f.at(mid, along, [s[0] * q, s[1] * q]))
                .collect()
        };
        let rings = vec![
            ring(-t, 0.74),
            ring(-0.2 * t, 1.0),
            ring(0.2 * t, 1.0),
            ring(t, 0.74),
        ];
        out.push(Solid::new(rings, None, r.f()).resting());
    }
    // The root that holds the plates.
    out.push(rooted(
        cx,
        &upright(cx.way),
        cx.at,
        &ngon(7, 0.42 * big, 0.36 * big),
        0.3 * big,
        0.6,
        End::Point(0.2 * big, [0.1, 0.1]),
        0.5,
    ));
    let last = out.len() - 1;
    out.swap(0, last);
    // Small ones round it.
    for _ in 0..r.int(5, 8) {
        let (s, c) = sin_cos(r.range(0.0, TAU));
        let d = big * r.range(1.0, 1.7);
        let at = [cx.at[0] + c * d, cx.at[1] + s * d];
        let rad = r.range(2.0, 4.5) * k;
        let (ls, lc) = sin_cos(deg(r.range(15.0, 75.0)));
        let f = Frame::new([c, s], (ls, lc), sin_cos(r.range(0.0, 1.0)));
        // On its edge: the plate stands along its axis.
        out.push(rooted(
            cx,
            &f,
            at,
            &blade(rad, 0.13 * rad),
            rad * 1.6,
            0.75,
            End::Chisel(0.5 * rad),
            r.f(),
        ));
    }
    out
}

//! The builders of the second set of rock forms (the nature wave,
//! 2026-12-21). Real ones: basalt columns, an amphitheatre of columns, a
//! maze of fins, yardangs, a stone forest, a peeling dome, a dyke or
//! hogback, concretions, a stone circle. Strange ones: a minimal surface
//! (gyroid), a lattice shell, giant ribs, a helix spire, knots and rings.
//!
//! Each builder gives a [`Draft`] or `None` when the ground does not suit
//! the form. Lengths are in metres, in the local frame: the origin is on
//! the ground at the middle, `g(x, z)` is the ground over the origin.

use super::columns::{lloyd, trim, voronoi, Column, Columns};
use super::logs::{Drum, Logs};
use super::sdf::{length, normalize, Fabric, Part, V3};
use super::shapes::{Block, Minimal, Shape};
use super::Own;
use super::{chipped, dir, ground_local, site, Kind, Rng, RockStyle, SKIRT_M};
use crate::detmath::{pow, sin_cos};
use crate::highlands::Zone;
use std::f32::consts::{PI, TAU};

/// A form before it gets its place in the list.
pub struct Draft {
    /// The height of the local origin (world).
    pub y: f32,
    pub turn: [f32; 2],
    pub parts: Vec<Part>,
    pub holes: Vec<Part>,
    pub blend: f32,
    pub fillet: f32,
    pub plan_warp: f32,
    pub reach: f32,
    pub top: f32,
    pub size: f32,
    /// Half of the thinnest part that must stay whole.
    pub thin: f32,
    pub fabric: Fabric,
    /// Places (local X and Z) where the rock must stand in the ground.
    pub feet: Vec<[f32; 2]>,
    pub route: Option<Route>,
    pub own: Option<Own>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            y: 0.0,
            turn: [1.0, 0.0],
            parts: Vec::new(),
            holes: Vec::new(),
            blend: 0.5,
            fillet: 1.0,
            plan_warp: 0.0,
            reach: 0.0,
            top: 0.0,
            size: 5.0,
            thin: 1.0,
            fabric: Fabric::ALL,
            feet: Vec::new(),
            route: None,
            own: None,
        }
    }
}

/// A bench that winds up round a tower, so the bear can walk or climb to
/// the top. It is a recess: flat below, and it closes upwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    /// The axis (local X and Z).
    pub c: [f32; 2],
    /// The climb of one turn, in metres.
    pub pitch: f32,
    pub width: f32,
    /// 1 or -1: the way it turns.
    pub side: f32,
    pub phase: f32,
    /// The bench stops near this height (local).
    pub end: f32,
    /// No bench farther than this from the axis.
    pub out: f32,
}

impl Route {
    /// The recess at a local point, in metres.
    pub fn recess(&self, l: V3) -> f32 {
        let from = super::flat(l[0] - self.c[0], l[2] - self.c[1]);
        if from > self.out + 1.0 {
            return 0.0;
        }
        let near = (self.out + 1.0 - from).min(1.0);
        let a = super::shapes::angle(l[2] - self.c[1], l[0] - self.c[0]);
        let t = l[1] / self.pitch - (a * self.side + self.phase) / TAU;
        // The part of a turn over the bench under this point.
        let f = t - t.floor();
        // Room for the bear (0.40 m) and the camera: 1.6 m or more, then
        // the wall comes out again.
        let head = (1.7 / self.pitch).min(0.45);
        let up = 1.0 - super::sdf::smoothstep(head, head * 1.9, f);
        let floor = super::sdf::smoothstep(0.0, 0.05, f);
        let last = if self.end.is_finite() {
            1.0 - super::sdf::smoothstep(self.end * 0.85, self.end * 1.1, l[1])
        } else {
            1.0
        };
        self.width * up * floor * last * near
    }
}

/// The world, the style and the place of a new form.
pub struct Ctx<'a> {
    pub zone: &'a Zone,
    pub style: &'a RockStyle,
    pub x: f32,
    pub z: f32,
    /// The free radius here. A form with more reach finds no place, so a
    /// slow builder can stop early.
    pub room: f32,
}

impl Ctx<'_> {
    /// The ground at a local place, over the world height `y`.
    fn g(&self, turn: [f32; 2], y: f32, px: f32, pz: f32) -> f32 {
        ground_local(self.zone, self.x, self.z, turn, px, pz) - y
    }
}

/// Builds a form of the second set, or `None`.
pub(crate) fn build(kind: Kind, cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    match kind {
        Kind::Columns => columns(cx, r),
        Kind::Amphitheatre => amphitheatre(cx, r),
        Kind::Fins => fins(cx, r),
        Kind::Yardangs => yardangs(cx, r),
        Kind::StoneForest => stone_forest(cx, r),
        Kind::Dome => dome(cx, r),
        Kind::Dyke => dyke(cx, r),
        Kind::Concretions => concretions(cx, r),
        Kind::StoneCircle => stone_circle(cx, r),
        Kind::Gyroid => gyroid(cx, r),
        Kind::Lattice => lattice(cx, r),
        Kind::Ribs => ribs(cx, r),
        Kind::Helix => helix(cx, r),
        Kind::Knot => knot(cx, r),
        Kind::Chimneys => chimneys(cx, r),
        Kind::Blades => blades(cx, r),
        Kind::Logs => logs(cx, r),
        Kind::Towers => towers(cx, r),
        _ => None,
    }
}

/// Real columns are 0.3 to 2 m wide; these are at the wide end, so the
/// tops are steps for the bear.
fn columns(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale;
    let radius = r.range(8.0, 15.0) * k.min(1.5);
    let s = site(cx.zone, cx.x, cx.z, radius);
    if s.slope > 0.5 || s.high - s.low > radius * 0.8 || cx.room < radius * 0.7 {
        return None;
    }
    // Downhill is the low side of the causeway.
    let turn = [-s.down[0], -s.down[1]];
    let y = s.centre;
    let wide = r.range(1.0, 1.5) * k.sqrt();
    let count = ((PI * radius * radius * 1.35) / (0.866 * wide * wide)).min(460.0);
    let wide = (PI * radius * radius * 1.35 / (0.866 * count)).sqrt();
    let half = radius * 1.03 + wide;
    let mut sites: Vec<[f32; 2]> = (0..(count * 4.0 * half * half / (PI * radius * radius * 1.35))
        as usize)
        .map(|_| [r.range(-half, half), r.range(-half, half)])
        .collect();
    lloyd(&mut sites, half, 5);
    let cells = voronoi(&sites, half);
    let high = radius * r.range(0.45, 0.95);
    let step = r.range(0.35, 0.6);
    let edge_seed = r.u32();
    let mut out = Vec::new();
    for (p, poly) in sites.iter().zip(&cells) {
        let d = (p[0] * p[0] + p[1] * p[1]).sqrt();
        let a = super::shapes::angle(p[1], p[0]);
        let (sa, ca) = sin_cos(a);
        let edge = radius
            * (0.86 + 0.24 * crate::noise::gradient_noise(ca * 1.4, sa * 1.4, edge_seed).value);
        if d > edge {
            continue;
        }
        // From a pavement at the low side up to a cliff at the high side.
        let u = (p[0] / radius * 0.5 + 0.5).clamp(0.0, 1.0);
        let bump = crate::noise::gradient_noise(p[0] / 5.0, p[1] / 5.0, edge_seed ^ 5).value;
        let side = (p[1] / edge).abs();
        let h = high * pow(u, 1.5) * (1.0 - 0.75 * side * side * side) + bump * 1.1;
        let h = (h / step).round() * step + step * (r.f() - 0.5) * 0.5;
        // Some columns broke off lower.
        let h = if r.f() < 0.07 {
            h * r.range(0.4, 0.8)
        } else {
            h
        };
        let top = cx.g(turn, y, p[0], p[1]) + h.max(r.range(0.04, 0.22));
        out.push(Column {
            site: *p,
            poly: trim(poly, *p, 0.12, 0.022),
            top,
            tilt: [r.range(-0.07, 0.07), r.range(-0.07, 0.07)],
        });
    }
    if out.len() < 20 {
        return None;
    }
    let bend = if r.f() < 0.5 {
        // The tops move at most a third of the height.
        let b = r.range(0.1, 0.33) / high;
        let d = dir(r.range(0.0, TAU));
        [d[0] * b, d[1] * b]
    } else {
        [0.0; 2]
    };
    Some(column_draft(out, bend, turn, y))
}

/// A patch of a petrified forest: trunks that a flood laid down, broken into
/// drums, and one or two stumps.
fn logs(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.clamp(0.8, 1.4);
    let area = r.range(10.0, 17.0) * k;
    let s = site(cx.zone, cx.x, cx.z, area);
    // A flood leaves its wood on flat land.
    if s.slope > 0.26 || s.high - s.low > 0.55 * area {
        return None;
    }
    let y = s.centre;
    // The local X axis is the way of the flood.
    let turn = dir(r.range(0.0, TAU));
    let mut out = Logs::default();
    let trees = r.int(3, 6);
    for tree in 0..trees {
        let base = r.range(0.6, 1.15) * k * if tree == 0 { 1.25 } else { 1.0 };
        let long = base * r.range(9.0, 17.0);
        let yaw = r.range(-0.45, 0.45) + if r.f() < 0.15 { 1.2 } else { 0.0 };
        let (sn, cs) = sin_cos(yaw);
        let side = (tree as f32 + 0.5) / trees as f32 * 2.0 - 1.0;
        let from = [r.range(-0.95, -0.35) * area, side * area * 0.8];
        let mut at = 0.0;
        let placed = out.drums.len();
        while at < long {
            let step = (base * r.range(1.3, 3.4)).min(long - at).max(0.7 * base);
            let gap = if r.f() < 0.7 {
                r.range(0.03, 0.14)
            } else {
                r.range(0.3, 1.1)
            };
            let turned = yaw + r.range(-0.05, 0.05);
            let (sn2, cs2) = sin_cos(turned);
            let off = r.range(-0.12, 0.12) * base;
            let p = [from[0] + cs * at - sn * off, from[1] + sn * at + cs * off];
            let q = [p[0] + cs2 * step, p[1] + sn2 * step];
            let wide = |t: f32| base * (1.0 - 0.45 * (t / long).clamp(0.0, 1.0));
            let radius = [wide(at), wide(at + step)];
            let sunk = r.range(-0.4, 0.6);
            let end = |c: [f32; 2], w: f32| [c[0], cx.g(turn, y, c[0], c[1]) + w * sunk, c[1]];
            let ends = [end(p, radius[0]), end(q, radius[1])];
            let mid = [0, 1, 2].map(|i| 0.5 * (ends[0][i] + ends[1][i]));
            at += step + gap;
            // No drum in the drum of another tree, and here and there one is
            // lost.
            let free = [ends[0], mid, ends[1]].iter().all(|e| {
                out.drums[..placed]
                    .iter()
                    .all(|d| Logs { drums: vec![*d] }.distance(*e) > radius[0] + 0.1)
            });
            let lies = (ends[1][1] - ends[0][1]).abs() < 0.4 * step;
            if free && lies && super::flat(q[0], q[1]) < area * 1.15 && r.f() > 0.08 {
                out.drums.push(Drum { ends, radius, tree });
            }
        }
    }
    for tree in trees..trees + r.int(0, 2) {
        let p = [r.range(-0.8, 0.8) * area, r.range(-0.8, 0.8) * area];
        let g = cx.g(turn, y, p[0], p[1]);
        let w = r.range(0.7, 1.2) * k;
        let e = [p[0], g + 0.3, p[1]];
        if Logs::distance(&out, e) < w + 0.5 {
            continue;
        }
        let lean = [r.range(-0.12, 0.12), r.range(-0.12, 0.12)];
        let h = r.range(0.5, 1.5) * k;
        out.drums.push(Drum {
            ends: [
                [p[0], g - 1.0, p[1]],
                [p[0] + lean[0] * h, g + h, p[1] + lean[1] * h],
            ],
            radius: [w * 1.25, w * 0.9],
            tree,
        });
    }
    if out.drums.len() < 6 {
        return None;
    }
    let (reach, top) = (out.radius(), out.top());
    Some(Draft {
        y,
        turn,
        // One box part, for the bounds.
        parts: vec![Part::RoundBox {
            c: [0.0, top * 0.5 - 1.0, 0.0],
            h: [reach * 0.708, top * 0.5 + 1.0, reach * 0.708],
            round: 0.0,
        }],
        reach: reach + 0.5,
        top,
        size: 3.0,
        thin: 0.6,
        fillet: 0.3,
        own: Some(Own::Logs(out)),
        ..Draft::default()
    })
}

fn column_draft(cells: Vec<Column>, bend: [f32; 2], turn: [f32; 2], y: f32) -> Draft {
    let c = Columns { cells, bend };
    let (reach, top) = (c.radius(), c.top());
    // One box part, for the bounds.
    let parts = vec![Part::RoundBox {
        c: [0.0, top * 0.5 - 1.0, 0.0],
        h: [reach * 0.708, top * 0.5 + 1.0, reach * 0.708],
        round: 0.0,
    }];
    Draft {
        y,
        turn,
        parts,
        reach: reach + 0.5,
        top,
        size: reach,
        fillet: 0.3,
        own: Some(Own::Columns(c)),
        ..Draft::default()
    }
}

/// A bowl of columns in the pattern of a sunflower (Vogel 1979: the
/// radius is the root of the number, the angle grows by the golden
/// angle), open to the valley. The rows are seats and steps.
fn amphitheatre(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale;
    let radius = r.range(10.0, 14.0) * k.min(1.35);
    let s = site(cx.zone, cx.x, cx.z, radius);
    if s.slope > 0.32 || s.high - s.low > radius * 0.5 || cx.room < radius * 0.7 {
        return None;
    }
    let turn = [s.down[0], s.down[1]];
    let y = s.centre;
    let count = 430;
    let c = radius / (count as f32).sqrt();
    let golden = PI * (3.0 - 5.0f32.sqrt());
    let side = if r.f() < 0.5 { 1.0 } else { -1.0 };
    let sites: Vec<[f32; 2]> = (0..count + 60)
        .map(|n| {
            let (s, co) = sin_cos(n as f32 * golden * side);
            let d = c * (n as f32 + 0.5).sqrt();
            [d * co, d * s]
        })
        .collect();
    let cells = voronoi(&sites, radius * 1.4);
    let stage = r.range(0.25, 0.34);
    let high = radius * r.range(0.32, 0.5);
    let open = r.range(0.42, 0.62);
    let crown = r.f() < 0.7;
    let mut out = Vec::new();
    for (n, (p, poly)) in sites.iter().zip(&cells).enumerate().take(count) {
        let d = (p[0] * p[0] + p[1] * p[1]).sqrt() / radius;
        let a = super::shapes::angle(p[1], p[0]).abs();
        // The opening at local +X: the rows go down to the ground there.
        let gate = super::sdf::smoothstep(open, open + 0.55, a);
        let row = ((d - stage) / (1.0 - stage)).clamp(0.0, 1.0);
        let step = 0.38;
        let mut h = (high * pow(row, 1.25) * gate / step).round() * step;
        if crown && d > 0.93 && gate > 0.9 {
            h += r.range(0.3, 2.8);
        }
        if h <= 0.0 && gate < 0.5 && d > stage * 1.3 && r.f() < 0.35 {
            continue;
        }
        let top = cx
            .g(turn, y, p[0], p[1])
            .max(if row <= 0.0 { 0.0 } else { -9.0 })
            + h
            + 0.12
            + r.range(0.0, 0.08);
        out.push(Column {
            site: *p,
            poly: trim(poly, *p, 0.12, if n < 3 { 0.0 } else { 0.022 }),
            top,
            tilt: [r.range(-0.03, 0.03), r.range(-0.03, 0.03)],
        });
    }
    Some(column_draft(out, [0.0; 2], turn, y))
}

/// Fins and slots along the joints of the zone (the Needles, a slot
/// canyon): a maze to walk through.
fn fins(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let half = [r.range(12.0, 20.0) * k, r.range(9.0, 14.0) * k];
    let h = r.range(6.5, 12.0) * k;
    let turn = cx.style.look.joint_dir;
    let s = site(cx.zone, cx.x, cx.z, half[0]);
    if s.slope > 0.45 || s.high - s.low > h * 0.9 {
        return None;
    }
    let slot = r.range(1.7, 2.6);
    let pitch = slot + r.range(2.2, 3.8) * k.sqrt();
    let cross = [
        half[0] * r.range(-0.55, -0.2),
        half[0] * r.range(0.15, 0.55),
    ];
    let top = h + (s.high - s.centre) * 0.6;
    Some(Draft {
        y: s.centre,
        turn,
        parts: vec![Part::Shape(Shape::Fins {
            half,
            low: s.low - s.centre - 2.0 * super::SKIRT_M,
            h: top,
            pitch,
            slot,
            cross,
            seed: r.u32(),
        })],
        blend: 0.5,
        fillet: 0.7,
        reach: super::flat(half[0], half[1] + 0.5 * pitch) * 0.92,
        top,
        size: 9.0,
        thin: 0.9,
        fabric: Fabric {
            warp: 0.35,
            rough: 0.7,
            flute: 0.3,
            strata: 1.0,
            joints: 0.5,
        },
        ..Draft::default()
    })
}

/// Hills that the wind cut. All of the zone point along one wind, near 4
/// times longer than wide (Ward and Greeley 1984).
fn yardangs(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let turn = cx.style.look.wind_dir;
    let area = r.range(14.0, 24.0) * k;
    let s = site(cx.zone, cx.x, cx.z, area);
    if s.slope > 0.42 || s.high - s.low > area * 0.6 {
        return None;
    }
    let y = s.centre;
    let mut parts = Vec::new();
    let mut spots: Vec<[f32; 3]> = Vec::new();
    let want = r.int(4, 8);
    let mut top: f32 = 0.0;
    let mut feet = Vec::new();
    for i in 0..60 {
        if spots.len() as u32 >= want {
            break;
        }
        let len = r.range(9.0, 21.0) * k * if i == 0 { 1.25 } else { 1.0 };
        let half = len * r.range(0.115, 0.15);
        let (px, pz) = if i == 0 {
            (0.0, 0.0)
        } else {
            (r.range(-area, area) * 0.75, r.range(-area, area) * 0.8)
        };
        // A free lane of 1.5 m or more between two hills.
        if spots.iter().any(|q| {
            (q[1] - pz).abs() < (q[2] * 0.13 + half) + 1.6
                && (q[0] - px).abs() < (q[2] + len) * 0.5 + 1.0
        }) {
            continue;
        }
        spots.push([px, pz, len]);
        let at = |f: f32| cx.g(turn, y, px + len * f, pz);
        let (a, b, c) = (at(-0.4), at(0.0), at(0.4));
        let low = a.min(b).min(c);
        if a.max(b).max(c) - low > len * 0.3 {
            continue;
        }
        let h = half * r.range(1.2, 1.9) + (b - low) * 0.6;
        parts.push(Part::Shape(Shape::Yardang {
            c: [px, low - 0.1, pz],
            len,
            half,
            h,
        }));
        feet.push([px - len * 0.15, pz]);
        top = top.max(low + h);
    }
    if parts.len() < 3 {
        return None;
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.3,
        fillet: 0.9,
        reach: area,
        top,
        size: 6.0,
        thin: 0.9,
        fabric: Fabric {
            warp: 0.3,
            rough: 0.45,
            flute: 0.0,
            strata: 0.7,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// Needles of karst with lanes between them. Rain and still water make
/// the sharp tips (Huang and others 2020) and the flutes.
fn stone_forest(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let area = r.range(8.0, 15.0) * k;
    let s = site(cx.zone, cx.x, cx.z, area);
    if s.slope > 0.6 || s.high - s.low > area * 0.9 {
        return None;
    }
    let turn = cx.style.look.joint_dir;
    let y = s.centre;
    let tall = r.range(7.0, 14.0) * k;
    let gap = r.range(3.2, 4.4) * k.sqrt();
    let mut spots: Vec<[f32; 2]> = Vec::new();
    let mut parts = Vec::new();
    let mut feet = Vec::new();
    let mut top: f32 = 0.0;
    for i in 0..260 {
        if spots.len() >= 26 {
            break;
        }
        let d = dir(r.range(0.0, TAU));
        let a = if i == 0 { 0.0 } else { r.f().sqrt() * area };
        let p = [d[0] * a, d[1] * a];
        if spots
            .iter()
            .any(|q| super::flat(q[0] - p[0], q[1] - p[1]) < gap)
        {
            continue;
        }
        spots.push(p);
        let mid = 1.0 - 0.6 * (a / area) * (a / area);
        let h = tall * mid * r.range(0.6, 1.0);
        let rx = r.range(1.15, 1.75) * k.sqrt() * (0.75 + 0.25 * mid);
        let g = cx.g(turn, y, p[0], p[1]);
        let low = g
            .min(cx.g(turn, y, p[0] + rx, p[1]))
            .min(cx.g(turn, y, p[0] - rx, p[1]));
        let t = dir(r.range(-0.3, 0.3));
        parts.push(Part::Shape(Shape::Needle {
            c: [p[0], low, p[1]],
            rx,
            rz: (rx * r.range(0.6, 0.85)).max(0.75),
            h: h + g - low,
            t,
            lean: [r.range(-0.06, 0.06) * h, r.range(-0.06, 0.06) * h],
            flutes: r.int(5, 9) as f32,
        }));
        feet.push(p);
        top = top.max(g + h);
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.45,
        fillet: 0.8,
        reach: area + 2.0,
        top,
        size: 5.0,
        thin: 0.55,
        fabric: Fabric {
            warp: 0.25,
            rough: 0.45,
            flute: 0.0,
            strata: 0.7,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// A granite dome that peels in sheets: thin ones outside, thicker ones
/// below. The edges of the sheets are the way up.
fn dome(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let rad = r.range(12.0, 24.0) * k;
    let s = site(cx.zone, cx.x, cx.z, rad);
    let high = rad * r.range(0.5, 0.85);
    if s.slope > 0.6 || s.high - s.low > high {
        return None;
    }
    let h = high + (s.high - s.low) * 0.7;
    let sheets = [
        r.range(0.5, 0.8) * k.sqrt(),
        r.range(0.8, 1.3) * k.sqrt(),
        r.range(1.4, 2.2) * k.sqrt(),
    ];
    let rx = rad * r.range(0.85, 1.0);
    // Half of the domes have one steep face (Half Dome).
    let cut = (r.f() < 0.5).then(|| {
        let d = dir(r.range(0.0, TAU));
        [d[0], d[1], rad * r.range(0.3, 0.5)]
    });
    Some(Draft {
        y: s.low,
        turn: dir(r.range(0.0, TAU)),
        parts: vec![Part::Shape(Shape::Dome {
            c: [0.0; 3],
            r: [rx, h, rad * r.range(0.7, 0.95)],
            sheets,
            cut,
            seed: r.u32(),
        })],
        fillet: 1.6,
        reach: rad + 2.0,
        top: h,
        size: rad * 0.42,
        thin: 4.0,
        fabric: Fabric {
            warp: 0.6,
            rough: 0.3,
            flute: 0.0,
            strata: 0.0,
            joints: 0.0,
        },
        ..Draft::default()
    })
}

/// A wall of hard rock: a dyke (straight up, along the joints) or a
/// hogback (it leans along the dip of the layers). The blocks at the ends
/// are stairs, and there are gates to walk through.
fn dyke(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let look = &cx.style.look;
    let hogback = r.f() < 0.5;
    let turn = if hogback {
        // Along the strike: across the dip of the layers.
        let d = look.strata.dip;
        let n = normalize([d[1], 0.0, -d[0]]);
        if n[1] > 0.5 {
            look.joint_dir
        } else {
            [n[0], n[2]]
        }
    } else {
        look.joint_dir
    };
    let half_len = r.range(12.0, 25.0) * k;
    let s = site(cx.zone, cx.x, cx.z, half_len);
    if s.high - s.low > half_len * 1.1 {
        return None;
    }
    let y = s.centre;
    let tall = r.range(4.0, 8.0) * k;
    let half = r.range(0.9, 1.5) * k.sqrt();
    let lean = if hogback { r.range(-0.45, 0.45) } else { 0.0 };
    let bow = r.range(-0.1, 0.1) * half_len;
    let mut blocks = Vec::new();
    let mut feet = Vec::new();
    let mut top: f32 = 0.0;
    let mut x = -half_len;
    let mut now = 0.9;
    let gate = r.range(-0.4, 0.4) * half_len;
    let mut gate_done = false;
    while x < half_len {
        let len = r.range(1.8, 3.8);
        let x1 = x + len;
        let mid = 0.5 * (x + x1);
        if !gate_done && x1 > gate {
            // A gate of 2 to 3 m; the wall is lower beside it.
            x += r.range(2.0, 3.0);
            now = (now * 0.75f32).max(1.2);
            gate_done = true;
            continue;
        }
        let u = 1.0 - (mid / half_len).abs();
        let goal = tall * (u * 1.9).min(1.0) * r.range(0.75, 1.05);
        // One block to the next is a step that the bear can climb.
        now += (goal - now).clamp(-1.3, 1.3);
        let b = mid / half_len;
        let z = bow * (1.0 - b * b) + r.range(-0.18, 0.18);
        let (g0, g1) = (cx.g(turn, y, x, z), cx.g(turn, y, x1, z));
        let ground = g0.min(g1);
        if (g1 - g0).abs() > len * 1.2 {
            return None;
        }
        blocks.push(Block {
            x0: x - 0.15,
            x1: x1 + 0.15,
            z,
            ground,
            top: g0.max(g1) + now.max(0.6),
            half: half * r.range(0.8, 1.1),
        });
        feet.push([mid, z]);
        top = top.max(g0.max(g1) + now);
        x = x1;
    }
    Some(Draft {
        y,
        turn,
        parts: vec![Part::Shape(Shape::Wall { blocks, lean })],
        blend: 0.2,
        fillet: 0.7,
        reach: half_len + 2.0,
        top,
        size: 5.0,
        thin: half * 0.7,
        fabric: Fabric {
            warp: 0.35,
            rough: 0.6,
            flute: 0.0,
            strata: if hogback { 0.6 } else { 0.15 },
            joints: 1.0,
        },
        feet,
        ..Draft::default()
    })
}

/// Round stones that grew in a soft layer (Moeraki): in a loose row along
/// the layer, some split in two halves.
fn concretions(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let area = r.range(7.0, 15.0) * k;
    let s = site(cx.zone, cx.x, cx.z, area);
    if s.slope > 0.6 {
        return None;
    }
    // Along the contour, as the layer comes out of the slope.
    let turn = [-s.down[1], s.down[0]];
    let y = s.centre;
    let mut parts = Vec::new();
    let mut done: Vec<[f32; 3]> = Vec::new();
    let mut feet = Vec::new();
    let mut top: f32 = 0.0;
    let want = r.int(7, 16);
    for i in 0..90 {
        if done.len() as u32 >= want {
            break;
        }
        let rad = if i == 0 {
            r.range(1.7, 2.6)
        } else {
            r.range(0.78, 1.0) + 1.3 * pow(r.f(), 2.5)
        } * k;
        let p = [
            r.range(-1.0, 1.0) * area,
            r.range(-1.0, 1.0) * r.f() * area * 0.45,
        ];
        if done
            .iter()
            .any(|q| super::flat(q[0] - p[0], q[1] - p[1]) < q[2] + rad + 0.5)
        {
            continue;
        }
        done.push([p[0], p[1], rad]);
        let g = cx.g(turn, y, p[0], p[1]);
        let up = r.range(0.1, 0.36);
        let egg = [rad, rad * r.range(0.88, 1.0), rad * r.range(0.92, 1.05)];
        // At least 0.65 m deep: a small one stood on the slope.
        let cy = g + (rad * up).min(egg[1] - 0.65);
        if rad > 1.2 && r.f() < 0.35 {
            // Two halves of a split stone, a little apart.
            let d = dir(r.range(0.0, TAU));
            for side in [-1.0f32, 1.0] {
                let off = side * rad * 0.22;
                // Each half lies on the ground under its own middle.
                let out = side * rad * 0.6;
                let under = cx.g(turn, y, p[0] + d[0] * out, p[1] + d[1] * out);
                parts.push(Part::Chipped {
                    c: [
                        p[0] + d[0] * off,
                        cy + (under - g).min(0.0),
                        p[1] + d[1] * off,
                    ],
                    r: [egg[0] * 0.92, egg[1], egg[2] * 0.92],
                    planes: vec![[-side * d[0], 0.12 * side, -side * d[1], 0.0]],
                });
            }
        } else {
            parts.push(Part::Ellipsoid {
                c: [p[0], cy, p[1]],
                r: egg,
            });
            feet.push(p);
        }
        top = top.max(cy + rad);
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.1,
        fillet: 0.35,
        reach: area + 2.0,
        top,
        size: 2.5,
        thin: 0.65,
        fabric: Fabric {
            warp: 0.25,
            rough: 0.25,
            flute: 0.0,
            strata: 0.3,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// A ring of tall stones on a flat place, some with a lintel, open to the
/// valley, with a low flat stone in the middle.
fn stone_circle(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let rad = r.range(7.5, 13.0) * k;
    let s = site(cx.zone, cx.x, cx.z, rad * 1.15);
    if s.slope > 0.28 || s.high - s.low > rad * 0.45 {
        return None;
    }
    let turn = [s.down[0], s.down[1]];
    let y = s.centre;
    let n = r.int(9, 13);
    let tall = r.range(3.2, 5.2) * k;
    let mut parts = Vec::new();
    let mut feet = Vec::new();
    let mut top: f32 = 0.0;
    let half_w = (rad * TAU / n as f32 * 0.26).min(1.5);
    let mut tops: Vec<Option<(V3, f32)>> = Vec::new();
    let step = TAU / n as f32;
    for i in 0..n {
        // The gate looks down the valley (local +X).
        let a = (i as f32 + 0.5) * step;
        let d = dir(a);
        let p = [d[0] * rad, d[1] * rad];
        let g = cx.g(turn, y, p[0], p[1]);
        let fallen = r.f() < 0.12;
        let broken = !fallen && r.f() < 0.15;
        let h = tall
            * if broken {
                r.range(0.4, 0.6)
            } else {
                r.range(0.94, 1.06)
            };
        let tip = r.range(-0.05, 0.05);
        let (up, h) = if fallen {
            (normalize([d[0], 0.12, d[1]]), tall)
        } else {
            (normalize([tip * d[0], 1.0, tip * d[1]]), h)
        };
        let side = normalize([-d[1], 0.0, d[0]]);
        let deep = super::sdf::cross(side, up);
        let thick = half_w * r.range(0.55, 0.75);
        let (mid, half_h) = if fallen {
            // It lies outwards, half sunk.
            let q = h * 0.5;
            (
                [
                    p[0] + d[0] * q,
                    0.5 * (g + cx.g(turn, y, p[0] + d[0] * h, p[1] + d[1] * h)) + thick * 0.35,
                    p[1] + d[1] * q,
                ],
                h * 0.5,
            )
        } else {
            ([p[0], g + (h - SKIRT_M) * 0.5, p[1]], (h + SKIRT_M) * 0.5)
        };
        parts.push(Part::TurnedBox {
            c: mid,
            axes: [side, up, deep],
            h: [half_w * r.range(0.85, 1.1), half_h, thick],
            round: 0.28,
        });
        if !fallen {
            feet.push(p);
        }
        tops.push((!fallen && !broken).then_some(([p[0], g + h, p[1]], thick)));
        top = top.max(g + h);
    }
    // Lintels over two whole neighbours, not over the gate.
    for i in 0..n as usize - 1 {
        if let (Some(Some((a, t))), Some(Some((b, _)))) = (tops.get(i), tops.get(i + 1)) {
            if r.f() > 0.45 || (a[1] - b[1]).abs() > 0.9 {
                continue;
            }
            let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let l = length(v);
            let along = normalize(v);
            let deep = normalize([-along[2], 0.0, along[0]]);
            let up = super::sdf::cross(deep, along);
            let up = if up[1] < 0.0 {
                [-up[0], -up[1], -up[2]]
            } else {
                up
            };
            parts.push(Part::TurnedBox {
                c: [
                    0.5 * (a[0] + b[0]),
                    0.5 * (a[1] + b[1]) + 0.45,
                    0.5 * (a[2] + b[2]),
                ],
                axes: [along, up, deep],
                h: [l * 0.5 + half_w * 0.9, 0.75, t * 1.05],
                round: 0.28,
            });
            top = top.max(a[1].max(b[1]) + 1.2);
        }
    }
    let g0 = cx.g(turn, y, 0.0, 0.0);
    parts.push(chipped([0.0, g0 - 0.2, 0.0], [2.0, 1.1, 1.5], r));
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.12,
        fillet: 0.45,
        reach: rad + tall + 1.0,
        top,
        size: 4.0,
        thin: 0.7,
        fabric: Fabric {
            warp: 0.25,
            rough: 0.5,
            flute: 0.0,
            strata: 0.35,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// A rock that is a minimal surface (a gyroid or a Schwarz P surface):
/// two mazes of round tunnels that never meet, with one wall between.
fn gyroid(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let rad = r.range(8.5, 13.0) * k;
    let s = site(cx.zone, cx.x, cx.z, rad);
    if s.slope > 0.6 || s.high - s.low > rad {
        return None;
    }
    let ry = rad * r.range(0.75, 1.15);
    let which = if r.f() < 0.65 {
        Minimal::Gyroid
    } else {
        Minimal::SchwarzP
    };
    // Tunnels near half a cell wide: room for the bear and the camera.
    let cell = r.range(7.0, 9.5) * k.sqrt();
    let sheet = if r.f() < 0.6 {
        r.range(0.8, 1.05) * k.sqrt()
    } else {
        0.0
    };
    let cy = ry * r.range(0.3, 0.55);
    Some(Draft {
        y: s.centre,
        turn: dir(r.range(0.0, TAU)),
        parts: vec![Part::Shape(Shape::Minimal {
            which,
            c: [0.0, cy, 0.0],
            r: [rad, ry, rad * r.range(0.75, 1.0)],
            cell,
            sheet,
            phase: [r.range(0.0, TAU), r.range(0.0, TAU), r.range(0.0, TAU)],
        })],
        fillet: 0.7,
        reach: rad + 1.0,
        top: cy + ry,
        size: cell * 1.3,
        thin: if sheet > 0.0 { sheet } else { 1.2 },
        fabric: Fabric {
            warp: 0.6,
            rough: 0.25,
            flute: 0.0,
            strata: 0.35,
            joints: 0.0,
        },
        ..Draft::default()
    })
}

/// A hollow shell of rock with windows: honeycomb weathering (tafoni) at
/// the size of a house. The windows are the cells of points that spread
/// evenly over the shell. The low ones are doors.
fn lattice(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let rad = r.range(7.0, 12.0) * k;
    let s = site(cx.zone, cx.x, cx.z, rad);
    if s.slope > 0.45 || s.high - s.low > rad * 0.8 {
        return None;
    }
    let ry = rad * r.range(0.8, 1.3);
    let n = r.int(24, 40);
    let golden = PI * (3.0 - 5.0f32.sqrt());
    let turn0 = r.range(0.0, TAU);
    let sites: Vec<V3> = (0..n)
        .map(|i| {
            let v = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let q = (1.0 - v * v).max(0.0).sqrt();
            let (s, c) = sin_cos(i as f32 * golden + turn0);
            normalize([
                c * q + r.range(-0.16, 0.16),
                v + r.range(-0.16, 0.16),
                s * q + r.range(-0.16, 0.16),
            ])
        })
        .collect();
    let half_thick = r.range(0.6, 0.85) * k.sqrt();
    let cy = ry * r.range(0.1, 0.4);
    Some(Draft {
        y: s.centre,
        turn: dir(r.range(0.0, TAU)),
        parts: vec![Part::Shape(Shape::Lattice {
            c: [0.0, cy, 0.0],
            r: [rad, ry, rad * r.range(0.85, 1.0)],
            half_thick,
            strut: r.range(0.65, 0.9) * k.sqrt(),
            sites,
        })],
        fillet: 0.8,
        reach: rad + 2.0,
        top: cy + ry + half_thick,
        size: 7.0,
        thin: half_thick,
        fabric: Fabric {
            warp: 0.7,
            rough: 0.3,
            flute: 0.0,
            strata: 0.4,
            joints: 0.0,
        },
        ..Draft::default()
    })
}

/// Giant ribs along a bent line, like the bones of a whale: a colonnade to
/// walk through. On some, a spine joins the tops and is a path.
fn ribs(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let pairs = r.int(5, 9);
    let gap = r.range(3.2, 4.6) * k.sqrt();
    let half_len = gap * (pairs as f32 - 1.0) * 0.5;
    let wide = r.range(3.6, 5.6) * k;
    let tall = wide * r.range(1.2, 1.7);
    let s = site(cx.zone, cx.x, cx.z, half_len + 2.0);
    if s.high - s.low > half_len * 0.9 || s.slope > 0.5 {
        return None;
    }
    // Along the contour, so both feet of a pair are near the same height.
    let turn = [-s.down[1], s.down[0]];
    let y = s.centre;
    let spine = r.f() < 0.55;
    let bow = r.range(-0.18, 0.18) * half_len;
    let rake = r.range(-0.35, 0.35) * gap;
    let mut parts = Vec::new();
    let mut feet = Vec::new();
    let mut back: Vec<[f32; 4]> = Vec::new();
    let mut top: f32 = 0.0;
    for i in 0..pairs {
        let u = i as f32 / (pairs - 1) as f32;
        let x = (u * 2.0 - 1.0) * half_len;
        let (e, _) = sin_cos(PI * (0.14 + 0.72 * pow(u, 0.8)));
        let zc = bow * (1.0 - (u * 2.0 - 1.0) * (u * 2.0 - 1.0));
        let (w, h) = (wide * (0.55 + 0.45 * e), tall * (0.5 + 0.5 * e));
        let g = cx.g(turn, y, x, zc);
        for side in [-1.0f32, 1.0] {
            let gz = zc + side * w * 0.92;
            let gf = cx.g(turn, y, x, gz);
            // Out, up and back in: an arc of the angle phi.
            let end = if spine {
                0.5
            } else {
                0.41 + r.range(-0.03, 0.03)
            };
            let n = 9;
            let mut pts = vec![[x, gf - 1.6, gz, 1.05 * k.sqrt()]];
            for j in 0..=n {
                let t = j as f32 / n as f32;
                let (sn, cs) = sin_cos(PI * (-0.06 + (end + 0.06) * t));
                let r0 = 0.95 * k.sqrt();
                let rad = r0 * (1.0 - 0.45 * t);
                let base = gf + (g - gf) * t;
                pts.push([
                    x + rake * t * t,
                    base + 0.17 * h + (h * 0.83) * sn,
                    zc + side * w * (cs * 0.98).max(0.0),
                    rad,
                ]);
            }
            for p in &pts {
                top = top.max(p[1] + p[3]);
            }
            feet.push([x, gz]);
            parts.push(Part::Shape(Shape::Tube { pts, wide: 1.0 }));
        }
        back.push([x + rake, g + h, zc, 0.95 * k.sqrt() * (0.7 + 0.3 * e)]);
        // The vertebrae: in the spine, or half sunk in the ground.
        let v = 1.15 * k.sqrt() * (0.7 + 0.35 * e);
        let c = if spine {
            [x + rake, g + h + 0.35, zc]
        } else {
            [x, g + v * 0.15, zc]
        };
        parts.push(Part::Ellipsoid {
            c,
            r: [v * 0.85, v, v * 1.15],
        });
        top = top.max(c[1] + v);
    }
    if spine {
        parts.push(Part::Shape(Shape::Tube {
            pts: back,
            wide: 1.0,
        }));
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.5,
        fillet: 0.8,
        reach: super::flat(half_len, wide) + 2.0,
        top,
        size: 5.0,
        thin: 0.52 * k.sqrt(),
        fabric: Fabric {
            warp: 0.3,
            rough: 0.25,
            flute: 0.0,
            strata: 0.3,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// A spire with a ramp that winds up to a flat top.
fn helix(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let h = r.range(13.0, 24.0) * k;
    let (r0, r1) = (r.range(2.6, 4.2) * k.sqrt(), r.range(1.5, 2.2) * k.sqrt());
    let width = r.range(1.6, 2.3) * k.sqrt();
    let s = site(cx.zone, cx.x, cx.z, r0 + width);
    if s.slope > 0.65 {
        return None;
    }
    let pitch = r.range(4.2, 6.0) * k.sqrt();
    let low = s.low - s.centre;
    let mut parts = vec![
        Part::Cone {
            c: [0.0, low - SKIRT_M, 0.0],
            h: h - low + SKIRT_M,
            r0: r0 * 1.05,
            r1,
        },
        Part::Shape(Shape::Helix {
            c: [0.0, low, 0.0],
            h: h - low,
            r0,
            r1,
            width,
            thick: r.range(0.9, 1.3),
            pitch,
            side: if r.f() < 0.5 { 1.0 } else { -1.0 },
            phase: r.range(0.0, TAU),
        }),
    ];
    // The top: a flat stone to stand on.
    parts.push(Part::Column {
        c: [0.0, h - 1.4, 0.0],
        rx: r1 + width * 0.7,
        rz: r1 + width * 0.6,
        h: 1.4,
        taper: -0.12,
        square: 0.1,
    });
    Some(Draft {
        y: s.centre,
        turn: dir(r.range(0.0, TAU)),
        parts,
        blend: 0.5,
        fillet: 1.0,
        reach: r0 + width + 2.0,
        top: h,
        size: 7.0,
        thin: 0.8,
        fabric: Fabric {
            warp: 0.6,
            rough: 0.35,
            flute: 0.0,
            strata: 0.25,
            joints: 0.0,
        },
        feet: vec![[0.0, 0.0]],
        ..Draft::default()
    })
}

/// The chimneys of a hot spring at the floor of a sea that dried. Real ones
/// of white carbonate are up to 60 m high, with pinnacles that grow out of
/// their walls like fingers, and flat ledges (flanges) where the water ran
/// out (the Lost City field, Kelley 2005).
fn chimneys(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let area = r.range(6.0, 10.0) * k;
    let s = site(cx.zone, cx.x, cx.z, area);
    if s.slope > 0.55 {
        return None;
    }
    let y = s.centre;
    let turn = dir(r.range(0.0, TAU));
    let big = r.range(12.0, 22.0) * k;
    let (mut parts, mut feet) = (Vec::new(), Vec::new());
    let mut spots: Vec<[f32; 3]> = Vec::new();
    let mut top: f32 = 0.0;
    for i in 0..r.int(3, 6) {
        // The first one is the giant, the others stand round it.
        let h = if i == 0 {
            big
        } else {
            big * r.range(0.22, 0.6)
        };
        let r0 = (h * r.range(0.13, 0.19)).clamp(1.1, 3.6);
        let (px, pz) = if i == 0 {
            (0.0, 0.0)
        } else {
            let d = dir(r.range(0.0, TAU));
            let far = area * r.range(0.45, 0.85);
            (d[0] * far, d[1] * far)
        };
        // They grow into each other, or the bear can go between them.
        if spots.iter().any(|q| {
            let gap = super::flat(q[0] - px, q[1] - pz) - q[2] - r0;
            (-0.4..1.2).contains(&gap)
        }) {
            continue;
        }
        spots.push([px, pz, r0]);
        feet.push([px, pz]);
        let g = cx.g(turn, y, px, pz);
        let r1 = (r0 * r.range(0.22, 0.36)).max(0.55);
        parts.push(Part::Cone {
            c: [px, g - SKIRT_M, pz],
            h: h + SKIRT_M,
            r0,
            r1,
        });
        top = top.max(g + h);
        // The fingers: they start on the wall and go straight up.
        let wall = |t: f32| r0 + (r1 - r0) * t;
        for _ in 0..r.int(2, 5) {
            let t = r.range(0.05, 0.7);
            let d = dir(r.range(0.0, TAU));
            let tall = h * r.range(0.16, 0.34);
            let wide = (tall * r.range(0.12, 0.2)).clamp(0.5, 1.4);
            let from = wall(t) + wide * 0.35;
            parts.push(Part::Cone {
                c: [px + d[0] * from, g + h * t - wide * 1.5, pz + d[1] * from],
                h: tall + wide * 1.5,
                r0: wide,
                r1: wide * 0.55,
            });
            top = top.max(g + h * t + tall);
        }
        // The flanges: flat ledges that the bear can stand on.
        for _ in 0..r.int(1, 4) {
            let t = r.range(0.12, 0.8);
            let d = dir(r.range(0.0, TAU));
            let wide = r.range(1.0, 1.7) * k.sqrt();
            parts.push(Part::Column {
                c: [
                    px + d[0] * wall(t) * 0.8,
                    g + h * t - 0.7,
                    pz + d[1] * wall(t) * 0.8,
                ],
                rx: wide,
                rz: wide * 0.8,
                h: 0.7,
                taper: -0.35,
                square: 0.0,
            });
        }
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.7,
        fillet: 1.2,
        reach: area + 2.5,
        top,
        size: 5.0,
        thin: 0.5,
        fabric: Fabric {
            warp: 0.8,
            rough: 0.9,
            flute: 0.35,
            strata: 0.0,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// The depth where a group of towers stands, in metres.
const TOWER_DEPTH_M: (f32, f32) = (0.4, 2.8);

/// How deep the lake is at a place where towers can grow: still water that is
/// not hot and not oil.
fn lake_depth(zone: &Zone, x: f32, z: f32) -> Option<f32> {
    use crate::water::{Look, WaterKind};
    let here = zone.water.at(&zone.heights, x, z)?;
    let b = here.body;
    let still = b.kind != WaterKind::River && b.area_m2 > 250.0;
    // Lime needs water that is full of it.
    let lime = matches!(
        b.look,
        Look::MilkyAlkaline
            | Look::PinkBrine
            | Look::CopperBlue
            | Look::Solution(_)
            | Look::Cloud(_)
    );
    let depth = here.level - zone.heights.sample_world(x, z);
    (still && lime && b.temperature < 0.6 && (TOWER_DEPTH_M.0..TOWER_DEPTH_M.1).contains(&depth))
        .then_some(depth)
}

/// The radius of a place with springs, in metres.
const SPRING_M: f32 = 32.0;

/// The places in the shallow part of the lakes where springs come up, on a grid
/// of 5 m.
pub(super) fn shallows(zone: &Zone, span: f32) -> Vec<(f32, f32)> {
    let n = (span / 5.0) as i32;
    let all: Vec<(f32, f32)> = (-n..=n)
        .flat_map(|j| (-n..=n).map(move |i| (i as f32 * 5.0, j as f32 * 5.0)))
        .filter(|(x, z)| lake_depth(zone, *x, *z).is_some())
        .collect();
    if all.is_empty() {
        return all;
    }
    // The springs come up in a few places.
    let mut r = Rng::new(zone.seed, 0x7FA5);
    let springs: Vec<(f32, f32)> = (0..3)
        .map(|_| all[r.int(0, all.len() as u32 - 1) as usize])
        .collect();
    let near = |p: &(f32, f32)| {
        springs
            .iter()
            .any(|s| super::flat(p.0 - s.0, p.1 - s.1) < SPRING_M)
    };
    all.into_iter().filter(near).collect()
}

/// Towers of lime that stand in a lake, as the tufa of Mono Lake: a spring with
/// calcium comes up through a salt lake that is full of carbonate, and lime
/// falls out where they meet. They grow only under water, so they show that the
/// lake was higher. The real ones are to 9 m high and knobbly, not smooth.
fn towers(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let depth = lake_depth(cx.zone, cx.x, cx.z)?;
    let k = cx.style.size_scale.clamp(0.8, 1.4);
    let area = r.range(2.5, 5.0) * k;
    if cx.room < area + 1.0 {
        return None;
    }
    let y = site(cx.zone, cx.x, cx.z, area).centre;
    let turn = dir(r.range(0.0, TAU));
    let big = r.range(3.0, 7.5) * k;
    let (mut parts, mut feet) = (Vec::new(), Vec::new());
    let mut top: f32 = 0.0;
    for i in 0..r.int(3, 7) {
        let over = if i == 0 {
            big
        } else {
            big * r.range(0.25, 0.8)
        };
        let h = depth + over;
        let r0 = (h * r.range(0.17, 0.25)).clamp(0.7, 2.1);
        let far = if i == 0 {
            0.0
        } else {
            area * r.range(0.35, 1.0)
        };
        let d = dir(r.range(0.0, TAU));
        let (px, pz) = (d[0] * far, d[1] * far);
        let g = cx.g(turn, y, px, pz);
        let r1 = (r0 * r.range(0.2, 0.35)).max(0.4);
        feet.push([px, pz]);
        parts.push(Part::Cone {
            c: [px, g - SKIRT_M, pz],
            h: h + SKIRT_M,
            r0,
            r1,
        });
        // The knobs: lime grows out in lumps, one over the other.
        for _ in 0..(4.0 + 2.2 * h).min(16.0) as usize {
            let t = r.range(0.0, 0.95);
            let d = dir(r.range(0.0, TAU));
            let wall = r0 + (r1 - r0) * t;
            let lump = (wall * r.range(0.3, 0.6)).clamp(0.3, 0.8);
            let tall = lump * r.range(1.1, 2.6);
            parts.push(Part::Ellipsoid {
                c: [px + d[0] * wall * 0.9, g + h * t, pz + d[1] * wall * 0.9],
                r: [lump, tall, lump],
            });
            top = top.max(g + h * t + tall);
        }
        top = top.max(g + h);
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.16,
        fillet: 0.8,
        reach: area + 2.4,
        top,
        size: 2.5,
        thin: 0.36,
        fabric: Fabric {
            warp: 0.5,
            rough: 1.0,
            flute: 0.0,
            strata: 0.0,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// Rows of tall thin blades, all in one direction. The sun cuts them out of a
/// solid that goes into the air: snow penitentes in the Andes are to 5 m
/// high, and the methane blades of Pluto are hundreds of metres high (Moores
/// 2017). Here they are of sulphur or salt. All of a world point along the way
/// of the sun, from east to west.
fn blades(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.6);
    let half = [r.range(9.0, 14.0) * k, r.range(6.0, 9.5) * k];
    let s = site(cx.zone, cx.x, cx.z, half[0]);
    if s.slope > 0.5 {
        return None;
    }
    let y = s.centre;
    // East to west, with a small part from the wind of the world.
    let turn = {
        let w = cx.style.look.wind_dir;
        let l = super::flat(1.0, 0.25 * w[1]).max(1e-3);
        [1.0 / l, 0.25 * w[1] / l]
    };
    let high = r.range(7.0, 12.5) * k;
    let lane = r.range(1.9, 2.6);
    let (mut parts, mut feet) = (Vec::new(), Vec::new());
    let mut top: f32 = 0.0;
    let mut pz = -half[1];
    while pz < half[1] {
        let across = pz / half[1];
        let long = half[0] * (1.0 - 0.6 * across * across);
        let mut px = -long + r.range(0.0, 3.0);
        while px < long {
            let edge = 1.0 - 0.55 * super::flat(px / half[0], across).min(1.0);
            let h = high * edge * r.range(0.6, 1.15);
            let rx = h * r.range(0.3, 0.48);
            let rz = (h * 0.11).clamp(0.75, 1.3);
            let (x, z) = (px + rx, pz + r.range(-0.35, 0.35));
            let g = cx.g(turn, y, x, z);
            // They all lean to the noon sun.
            parts.push(Part::Shape(Shape::Needle {
                c: [x, g - SKIRT_M, z],
                rx,
                rz,
                h: h + SKIRT_M,
                t: [1.0, 0.0],
                lean: [0.0, -0.2 * h],
                flutes: 2.0,
            }));
            feet.push([x, z]);
            top = top.max(g + h);
            // Blades of a row touch, or leave a gate for the bear.
            px += rx * 1.5 + if r.f() < 0.3 { lane } else { 0.0 };
        }
        pz += lane + high * 0.26;
    }
    if parts.len() < 6 {
        return None;
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.3,
        fillet: 0.8,
        reach: super::flat(half[0], half[1]) + 1.5,
        top,
        size: 6.0,
        thin: 0.45,
        fabric: Fabric {
            warp: 0.15,
            rough: 0.12,
            flute: 0.0,
            strata: 0.0,
            joints: 0.0,
        },
        feet,
        ..Draft::default()
    })
}

/// Knots, linked rings and a Mobius band that stand half in the ground.
fn knot(cx: &Ctx, r: &mut Rng) -> Option<Draft> {
    let k = cx.style.size_scale.min(1.7);
    let big = r.range(5.5, 9.0) * k;
    let s = site(cx.zone, cx.x, cx.z, big);
    if s.slope > 0.5 || s.high - s.low > big * 0.8 {
        return None;
    }
    let y = s.centre;
    // Along the contour.
    let turn = [-s.down[1], s.down[0]];
    let tube = r.range(1.0, 1.35) * k.sqrt();
    let mut parts = Vec::new();
    let top;
    let mut reach = big + tube + 1.0;
    let pick = r.f();
    let mut thin = tube * 0.9;
    if pick < 0.4 {
        // A trefoil knot: (2 + cos 3t) cos 2t, (2 + cos 3t) sin 2t, sin 3t.
        let q = big / 2.6;
        let turn0 = r.range(0.0, TAU);
        let cy = big * 0.55;
        let n = 60;
        let pts: Vec<[f32; 4]> = (0..=n)
            .map(|i| {
                let t = (i % n) as f32 / n as f32 * TAU;
                let (s3, c3) = sin_cos(3.0 * t);
                let (s2, c2) = sin_cos(2.0 * t + turn0);
                let m = (2.0 + c3) * q;
                [m * c2, cy + m * s2, s3 * q * 1.15, tube]
            })
            .collect();
        parts.push(Part::Shape(Shape::Tube { pts, wide: 1.0 }));
        reach += big * 0.15;
        top = cy + 3.0 * q + tube;
    } else if pick < 0.75 {
        let cy = big * r.range(0.35, 0.6);
        let (a, b) = (r.range(1.9, 2.6) * k.sqrt(), r.range(0.75, 0.95) * k.sqrt());
        thin = b;
        parts.push(Part::Shape(Shape::Band {
            c: [0.0, cy, 0.0],
            big,
            a,
            b,
            half_turns: [1.0, 1.0, 3.0][r.int(0, 2) as usize],
            phase: r.range(0.0, TAU),
        }));
        top = cy + big + a;
        reach += a;
    } else {
        // Two or three rings through each other, like a chain.
        let n = r.int(2, 3);
        let mut t = 0.0f32;
        for i in 0..n {
            let q = big * r.range(0.62, 0.8);
            let x0 = (i as f32 - (n - 1) as f32 * 0.5) * q * 1.15;
            let (sn, cs) = sin_cos((i % 2) as f32 * PI * 0.5 + 0.5 + r.range(-0.2, 0.2));
            let g = cx.g(turn, y, x0, 0.0);
            let cy = g + q * 0.62;
            let m = 40;
            let pts = (0..=m)
                .map(|j| {
                    let (s, c) = sin_cos((j % m) as f32 / m as f32 * TAU);
                    [x0 + c * q * cs, cy + s * q, c * q * sn, tube * 0.9]
                })
                .collect();
            parts.push(Part::Shape(Shape::Tube { pts, wide: 1.0 }));
            t = t.max(cy + q + tube);
            reach = reach.max(x0.abs() + q + tube + 1.0);
        }
        top = t;
    }
    Some(Draft {
        y,
        turn,
        parts,
        blend: 0.2,
        fillet: 0.9,
        reach,
        top,
        size: 6.0,
        thin,
        fabric: Fabric {
            warp: 0.35,
            rough: 0.25,
            flute: 0.0,
            strata: 0.3,
            joints: 0.0,
        },
        ..Draft::default()
    })
}

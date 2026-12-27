//! The shapes with their own distance functions: fins, yardangs, karst
//! needles, peeling domes, walls, benches, curved tubes, and the strange
//! ones (minimal surfaces, a lattice shell, a helix, a Mobius band).
//!
//! All are in the local frame of the form (metres, Y up, the origin on the
//! ground). A distance is about right near the surface; the mesher needs
//! the sign and a smooth slope there. Only the maths of `detmath` is used.

use super::sdf::{add, dot, length, round_box, scale, smax, smin, smoothstep, sub, V3};
use crate::caves::noise3::noise3;
use crate::detmath::{pow, sin_cos};
use crate::noise::{gradient_noise, hash01};
use std::f32::consts::{PI, TAU};

/// The angle of (x, z) from -pi to pi. A polynomial, so it gives the same
/// bits on all computers (`f32::atan2` does not promise that). The error
/// is under 0.0003 rad.
pub fn angle(z: f32, x: f32) -> f32 {
    let (ax, az) = (x.abs(), z.abs());
    let big = ax.max(az);
    if big < 1e-9 {
        return 0.0;
    }
    let t = ax.min(az) / big;
    let t2 = t * t;
    let mut a = t
        * (0.999_866
            + t2 * (-0.330_299_5 + t2 * (0.180_141 + t2 * (-0.085_156_3 + t2 * 0.020_845_1))));
    if az > ax {
        a = PI * 0.5 - a;
    }
    if x < 0.0 {
        a = PI - a;
    }
    if z < 0.0 {
        -a
    } else {
        a
    }
}

/// The minimal surfaces of the strange rocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Minimal {
    Gyroid,
    SchwarzP,
}

/// One block of a wall that follows the ground (`Shape::Wall`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    /// The start and the end along the local X axis.
    pub x0: f32,
    pub x1: f32,
    /// The side shift, the ground and the top.
    pub z: f32,
    pub ground: f32,
    pub top: f32,
    pub half: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A block of rock with a rounded footprint, cut into fins by slots
    /// along the local X axis (a slot canyon maze). The slots go down
    /// through the ground, so the floor of a slot is the ground.
    Fins {
        half: [f32; 2],
        /// The bottom: the ground can be far under the middle.
        low: f32,
        h: f32,
        /// The distance from slot to slot, and the width of a slot.
        pitch: f32,
        slot: f32,
        /// Two cross cuts, at these places along X.
        cross: [f32; 2],
        seed: u32,
    },
    /// A streamlined hill along the local X axis: the blunt end at -X
    /// takes the wind, the tail goes to +X. `c` is on the ground.
    Yardang { c: V3, len: f32, half: f32, h: f32 },
    /// A sharp karst needle with flutes: base centre `c`, half sizes at
    /// the foot, turned by (cos, sin) `t`. It leans by `lean` at the tip.
    Needle {
        c: V3,
        rx: f32,
        rz: f32,
        h: f32,
        t: [f32; 2],
        lean: [f32; 2],
        flutes: f32,
    },
    /// A bare dome of granite. Its outer sheets (`sheets`, metres from the
    /// surface) are gone in some places, so their edges are low steps. A
    /// cut plane (`cut`: normal X and Z, distance) can make one steep face.
    Dome {
        c: V3,
        r: V3,
        sheets: [f32; 3],
        cut: Option<[f32; 3]>,
        seed: u32,
    },
    /// A wall of blocks along the local X axis (a dyke or a hogback). It
    /// leans by `lean` (Z for each metre of height).
    Wall { blocks: Vec<Block>, lean: f32 },
    /// A shelf that grows out of a slope: a flat top, a sloping underside.
    /// The local -Z is downhill. `half` is half the length along X, `out`
    /// how far it stands out, `thick` the thickness of its lip.
    Bench {
        c: V3,
        half: f32,
        out: f32,
        thick: f32,
    },
    /// A round tube along a path: (x, y, z, radius) for each point. The
    /// tube is `wide` times wider along the local Z axis.
    Tube { pts: Vec<[f32; 4]>, wide: f32 },
    /// A minimal surface in an egg: `sheet` is half the thickness of the
    /// sheet (metres), or 0 for the solid on one side of the surface.
    Minimal {
        which: Minimal,
        c: V3,
        r: V3,
        cell: f32,
        sheet: f32,
        phase: V3,
    },
    /// A hollow shell with windows: struts of `strut` half width run
    /// between the cells of the points `sites` (unit vectors).
    Lattice {
        c: V3,
        r: V3,
        half_thick: f32,
        strut: f32,
        sites: Vec<V3>,
    },
    /// A ramp that winds up round the Y axis at `c`: from the foot to
    /// `h`, `width` wide outside the core radius (`r0` to `r1`), one turn
    /// each `pitch` metres. `side` is 1 or -1 (the way it turns).
    Helix {
        c: V3,
        h: f32,
        r0: f32,
        r1: f32,
        width: f32,
        thick: f32,
        pitch: f32,
        side: f32,
        phase: f32,
    },
    /// A standing band with half turns (1: a Mobius band). Ring radius
    /// `big`, half sizes `a` (across) and `b` (thickness).
    Band {
        c: V3,
        big: f32,
        a: f32,
        b: f32,
        half_turns: f32,
        phase: f32,
    },
}

/// The slot field of [`Shape::Fins`]: (the distance to the nearest slot
/// side, positive in rock, and the number of the fin).
fn fin_slots(
    p: V3,
    half: [f32; 2],
    pitch: f32,
    slot: f32,
    cross: [f32; 2],
    seed: u32,
) -> (f32, i32) {
    // The slots bend a little along X, all together, so the fins keep
    // their thickness.
    let (s1, _) = sin_cos(p[0] / (half[0] * 0.55) + hash01(1, 2, seed) * TAU);
    let (s2, _) = sin_cos(p[0] / (half[0] * 0.21) + p[1] * 0.05 + hash01(2, 2, seed) * TAU);
    let z = p[2] + s1 * pitch * 0.28 + s2 * pitch * 0.09;
    let q = z / pitch + 0.5;
    let i = q.floor();
    // The distance to the slot middles at both sides of this fin.
    let f = (q - i - 0.5).abs() * pitch;
    let to_slot = pitch * 0.5 - f;
    // The water made the slots wider and thinner along the way.
    let wide = 1.0 + 0.3 * gradient_noise(p[0] / 5.0, p[1] / 3.5 + i * 7.0, seed ^ 0x51).value;
    let mut d = to_slot - slot * 0.5 * wide;
    for (n, cx) in cross.iter().enumerate() {
        let (s, _) = sin_cos(p[2] / 4.0 + n as f32 * 2.0);
        d = smin(d, (p[0] - cx + s * 0.8).abs() - slot * 0.55, 0.8);
    }
    (d, i as i32)
}

impl Shape {
    pub fn aabb(&self) -> (V3, V3) {
        let around = |c: &V3, h: V3| (sub(*c, h), add(*c, h));
        match self {
            Shape::Fins {
                half,
                low,
                h,
                pitch,
                ..
            } => (
                [-half[0], *low, -half[1] - pitch],
                [half[0], *h, half[1] + pitch],
            ),
            Shape::Yardang { c, len, half, h } => (
                [c[0] - len * 0.5, c[1] - 2.0, c[2] - half],
                [c[0] + len * 0.5, c[1] + h, c[2] + half],
            ),
            Shape::Needle {
                c, rx, rz, h, lean, ..
            } => {
                let r = rx.max(*rz) + lean[0].abs().max(lean[1].abs());
                (
                    [c[0] - r, c[1] - 2.0, c[2] - r],
                    [c[0] + r, c[1] + h, c[2] + r],
                )
            }
            Shape::Dome { c, r, .. } => (
                [c[0] - r[0], c[1] - 2.0, c[2] - r[2]],
                [c[0] + r[0], c[1] + r[1], c[2] + r[2]],
            ),
            Shape::Wall { blocks, lean } => {
                let mut lo = [f32::INFINITY; 3];
                let mut hi = [f32::NEG_INFINITY; 3];
                for b in blocks {
                    let l = lean * (b.top - b.ground);
                    lo[0] = lo[0].min(b.x0);
                    hi[0] = hi[0].max(b.x1);
                    lo[1] = lo[1].min(b.ground - 2.0);
                    hi[1] = hi[1].max(b.top);
                    lo[2] = lo[2].min(b.z - b.half + l.min(0.0));
                    hi[2] = hi[2].max(b.z + b.half + l.max(0.0));
                }
                (lo, hi)
            }
            Shape::Bench {
                c,
                half,
                out,
                thick,
            } => (
                [c[0] - half, c[1] - thick - out * 2.0 - 3.0, c[2] - out],
                [c[0] + half, c[1], c[2] + out + 2.0],
            ),
            Shape::Tube { pts, wide } => {
                let mut lo = [f32::INFINITY; 3];
                let mut hi = [f32::NEG_INFINITY; 3];
                for p in pts {
                    let r = [p[3], p[3], p[3] * wide.max(1.0)];
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k] - r[k]);
                        hi[k] = hi[k].max(p[k] + r[k]);
                    }
                }
                (lo, hi)
            }
            Shape::Minimal { c, r, .. } | Shape::Lattice { c, r, .. } => around(c, *r),
            Shape::Helix {
                c,
                h,
                r0,
                r1,
                width,
                ..
            } => {
                let r = r0.max(*r1) + width;
                (
                    [c[0] - r, c[1] - 2.0, c[2] - r],
                    [c[0] + r, c[1] + h, c[2] + r],
                )
            }
            Shape::Band { c, big, a, b, .. } => {
                let t = a.max(*b);
                around(c, [big + t, big + t, t])
            }
        }
    }

    pub fn distance(&self, p: V3) -> f32 {
        match self {
            Shape::Fins {
                half,
                h,
                pitch,
                slot,
                cross,
                seed,
                ..
            } => {
                let (s, i) = fin_slots(p, *half, *pitch, *slot, *cross, *seed);
                // Each fin has its own height. The rim is lower, and the
                // crest of a fin goes up and down.
                let (x, z) = (p[0] / half[0], i as f32 * *pitch / half[1]);
                let own = 0.68 + 0.32 * hash01(i, 5, *seed);
                let crest = 0.12 * gradient_noise(p[0] / 7.0, i as f32 * 3.7, seed ^ 0x77).value;
                let top = h * (own + crest) * (1.0 - 0.45 * (x * x).min(1.2));
                // The outline is a rounded square. It takes the middle line
                // of a fin, without its bends, so a fin is whole or it is not
                // there: no slivers. A fin with less than half of the length goes.
                let long = (1.0 - z * z * z * z).max(0.0).sqrt().sqrt();
                let foot = if long < 0.5 {
                    2.0
                } else {
                    (x.abs() - long) * half[0]
                };
                // The ends lean in a little.
                let foot = foot + (p[1].max(0.0)) * 0.12;
                smax(smax(foot, p[1] - top, 1.2), -s, 0.7)
            }
            Shape::Yardang { c, len, half, h } => {
                let q = sub(p, *c);
                let t = q[0] / len + 0.5;
                let u = t.clamp(0.02, 0.98);
                // The blunt end rises fast; the tail gets thin slowly.
                let form = pow(u, 0.42) * pow(1.0 - u, 0.8) * 1.75;
                let form = form.clamp(0.16, 1.0);
                let ht = h * form;
                // The wind with its sand cuts the foot back.
                let y = (q[1] / ht).max(0.0);
                let under = 1.0 - 0.2 * (1.0 - smoothstep(0.05, 0.4, y)) * (1.0 - u);
                let w = half * form * under;
                let (a, b) = (q[2] / w, y);
                let k = (a * a + b * b * b.max(0.3)).sqrt();
                let side = (k - 1.0) * w.min(ht);
                let past = (t - 0.5).abs() * len - len * 0.48;
                smax(side, past, 0.6)
            }
            Shape::Needle {
                c,
                rx,
                rz,
                h,
                t,
                lean,
                flutes,
            } => {
                let mut q = sub(p, *c);
                let v = (q[1] / h).clamp(0.0, 1.0);
                q[0] -= lean[0] * v * v;
                q[2] -= lean[1] * v * v;
                let l = [t[0] * q[0] + t[1] * q[2], -t[1] * q[0] + t[0] * q[2]];
                // A tip as sharp as the mesh can hold: the profile of
                // dissolved needles is steep at the top.
                let r = pow((1.0 - v).max(0.0), 0.45) * 0.94 + 0.06;
                let a = angle(l[1], l[0]);
                let (s, _) = sin_cos(a * flutes * 0.5);
                // Round valleys and sharp ribs between them.
                let g = 1.0 - 0.2 * (1.0 - s.abs()) * smoothstep(0.05, 0.3, v);
                let (ax, az) = (rx * r * g, rz * r * g);
                let k = ((l[0] / ax) * (l[0] / ax) + (l[1] / az) * (l[1] / az)).sqrt();
                let side = (k - 1.0) * ax.min(az) * 0.9;
                side.max(q[1] - h)
            }
            Shape::Dome {
                c,
                r,
                sheets,
                cut,
                seed,
            } => {
                let q = sub(p, *c);
                let e = [q[0] / r[0], q[1].max(0.0) / r[1], q[2] / r[2]];
                // Flatter on the top than an egg: power 2.5 on the plan.
                let k = length(e);
                let m = r[0].min(r[1]).min(r[2]);
                let mut d = (k - 1.0) * m;
                for (i, t) in sheets.iter().enumerate() {
                    let s = seed ^ (i as u32 * 0x9E1);
                    let n = noise3(
                        // On the shell only: with the depth in it, a sheet
                        // could hang out over the air.
                        e[0] / k.max(0.1) * 1.3 + 3.1 * i as f32,
                        e[1] / k.max(0.1) * 1.6,
                        e[2] / k.max(0.1) * 1.3,
                        s,
                    );
                    // The sheet is there where the noise is low.
                    d += t * smoothstep(-0.06, 0.06, n - 0.16 + 0.14 * i as f32);
                }
                if let Some([nx, nz, off]) = cut {
                    let w = noise3(q[0] / 9.0, q[1] / 14.0, q[2] / 9.0, seed ^ 0xC7) * 1.2;
                    d = smax(d, q[0] * nx + q[2] * nz - off + w - q[1] * 0.08, 1.0);
                }
                d
            }
            Shape::Wall { blocks, lean } => {
                let mut d = f32::MAX;
                for b in blocks {
                    let mid = 0.5 * (b.x0 + b.x1);
                    let hx = 0.5 * (b.x1 - b.x0);
                    let hy = 0.5 * (b.top - b.ground) + 1.0;
                    let y = p[1] - (b.top - hy);
                    let z = p[2] - b.z - lean * (p[1] - b.ground);
                    d = d.min(round_box([p[0] - mid, y, z], [hx, hy, b.half], 0.3));
                }
                d
            }
            Shape::Bench {
                c,
                half,
                out,
                thick,
            } => {
                let q = sub(p, *c);
                let x = (q[0] / half).abs().min(1.3);
                // The lip is round in plan: it goes back into the slope at
                // both ends.
                let lip = out * (1.0 - x * x * x * x).max(-1.0);
                let front = -q[2] - lip;
                // The underside goes down to the slope at 50 degrees.
                let under = (-q[1] - thick - (q[2] + lip).max(0.0) * 1.2) * 0.64;
                let side = q[0].abs() - half;
                smax(smax(q[1], front, 0.4), smax(under, side, 0.4), 0.4)
            }
            Shape::Tube { pts, wide } => {
                let p = [p[0], p[1], p[2] / wide];
                let mut d = f32::MAX;
                for w in pts.windows(2) {
                    let (a, b) = (
                        [w[0][0], w[0][1], w[0][2] / wide],
                        [w[1][0], w[1][1], w[1][2] / wide],
                    );
                    let ab = sub(b, a);
                    let ap = sub(p, a);
                    let t = (dot(ap, ab) / dot(ab, ab).max(1e-6)).clamp(0.0, 1.0);
                    let r = w[0][3] + (w[1][3] - w[0][3]) * t;
                    d = d.min(length(sub(ap, scale(ab, t))) - r);
                }
                d
            }
            Shape::Minimal {
                which,
                c,
                r,
                cell,
                sheet,
                phase,
            } => {
                let q = sub(p, *c);
                let e = [q[0] / r[0], q[1] / r[1], q[2] / r[2]];
                let egg = (length(e) - 1.0) * r[0].min(r[1]).min(r[2]);
                if egg > 3.0 {
                    return egg;
                }
                let k = TAU / cell;
                let (sx, cx) = sin_cos(q[0] * k + phase[0]);
                let (sy, cy) = sin_cos(q[1] * k + phase[1]);
                let (sz, cz) = sin_cos(q[2] * k + phase[2]);
                // The value over its mean slope is about a distance.
                let v = match which {
                    Minimal::Gyroid => (sx * cy + sy * cz + sz * cx) / (1.35 * k),
                    Minimal::SchwarzP => (cx + cy + cz) / (1.25 * k),
                };
                let wall = if *sheet > 0.0 {
                    v.abs() - sheet
                } else {
                    v - 0.08 * cell
                };
                smax(egg, wall, 0.6)
            }
            Shape::Lattice {
                c,
                r,
                half_thick,
                strut,
                sites,
            } => {
                let q = sub(p, *c);
                let e = [q[0] / r[0], q[1] / r[1], q[2] / r[2]];
                let k = length(e);
                let m = r[0].min(r[1]).min(r[2]);
                let shell = ((k - 1.0) * m).abs() - half_thick;
                if shell > 3.0 || k < 1e-3 {
                    return shell.max(1.0);
                }
                let n = scale(e, 1.0 / k);
                let (mut a, mut b) = (-2.0f32, -2.0f32);
                let (mut ia, mut ib) = (0, 0);
                for (i, s) in sites.iter().enumerate() {
                    let v = dot(n, *s);
                    if v > a {
                        (b, ib) = (a, ia);
                        (a, ia) = (v, i);
                    } else if v > b {
                        (b, ib) = (v, i);
                    }
                }
                // The distance to the plane between the two nearest cells.
                let gap = length(sub(sites[ia], sites[ib])).max(1e-3);
                let edge = (a - b) / gap * m;
                smax(shell, edge - strut, 0.8)
            }
            Shape::Helix {
                c,
                h,
                r0,
                r1,
                width,
                thick,
                pitch,
                side,
                phase,
            } => {
                let q = sub(p, *c);
                let rad = (q[0] * q[0] + q[2] * q[2]).sqrt();
                let turn = (angle(q[2], q[0]) * side + phase) / TAU;
                // The two turns of the ramp nearest in height.
                let n = (q[1] / pitch - turn).round();
                let mut d = f32::MAX;
                for i in [n - 1.0, n, n + 1.0] {
                    let y = (i + turn) * pitch;
                    // It starts under the ground and ends at the top.
                    let over = (y - h).max(-y - 2.0);
                    let core = r0 + (r1 - r0) * (y / h).clamp(0.0, 1.0);
                    let out = rad - (core + width);
                    // A flat top; the underside goes back to the core.
                    let depth = (core + width - rad).max(0.0);
                    let under = (y - q[1] - thick - depth * 0.8) * 0.75;
                    let s = smax(smax(q[1] - y, out, 0.35), under, 0.35);
                    d = d.min(s.max(over));
                }
                d
            }
            Shape::Band {
                c,
                big,
                a,
                b,
                half_turns,
                phase,
            } => {
                let q = sub(p, *c);
                let rad = (q[0] * q[0] + q[1] * q[1]).sqrt();
                let (s, co) = sin_cos((angle(q[1], q[0]) + phase) * half_turns * 0.5);
                let (u, v) = (rad - big, q[2]);
                let l = [u * co + v * s, -u * s + v * co];
                round_box([l[0], l[1], 0.0], [*b, *a, 10.0], b * 0.8)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_angle_agrees_with_atan2() {
        for i in 0..360 {
            let t = i as f32 * 0.0174 - 3.1;
            let a = angle(t.sin() * 3.0, t.cos() * 3.0);
            // PI and -PI are the same angle.
            let d = (a - t).abs();
            assert!(d.min((d - TAU).abs()) < 1e-3, "{t} {a}");
        }
    }

    #[test]
    fn a_mobius_band_has_no_seam() {
        // At the angle where the turn wraps, both sides agree.
        let b = Shape::Band {
            c: [0.0; 3],
            big: 10.0,
            a: 3.0,
            b: 1.0,
            half_turns: 1.0,
            phase: 0.0,
        };
        for (u, v) in [(0.5, 1.0), (1.2, -2.0), (0.0, 2.9)] {
            let p = b.distance([-10.0 - u, 0.001, v]);
            let q = b.distance([-10.0 - u, -0.001, v]);
            assert!((p - q).abs() < 0.02, "{p} {q}");
        }
    }
}

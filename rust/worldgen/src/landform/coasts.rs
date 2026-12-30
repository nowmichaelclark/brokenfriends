//! Four lands that came later (2026-12-29, `plan/places.md`): a broken coast
//! (the Twelve Apostles, Moher), slopes of stone spires (Bryce Canyon), white
//! steps of pools (Pamukkale, Huanglong) and an impact crater (Tycho, Victoria).
//!
//! **Broken coast.** Waves cut a slot at the foot of a high plain, and the rock
//! over it falls. The cracks give way first: they become long narrow inlets.
//! What stands between them is a headland, then a stack with the height of the
//! plain, then a stump under the water. Loose stuff collects in the quiet bays.
//!
//! **Spires.** Rain runs down the edge of a high plain and cuts it in fins. Frost
//! breaks the fins across, and each piece becomes a spire. The hard beds stop
//! many of them at one height.
//!
//! **White steps.** Warm water comes out of the ground full of lime. Where it runs
//! over an edge it loses gas, and the lime grows there: the edge becomes a dam
//! with a pool behind it, round toward the valley.
//!
//! **Crater.** A stone from space makes a bowl. Its walls slide down in steps, the
//! melted floor is flat, and the ground under the middle springs back as peaks.

use super::forms::{Form, Land};
use super::tools::{crack, poly, profile, Grid};
use super::Kind;
use crate::detmath::{exp, sin_cos, smoothstep};
use crate::noise::{fbm, gradient_noise, hash01};
use std::f32::consts::TAU;

/// The rise of a wall of rock, in metres for each metre.
const WALL: f32 = 3.7;
/// The level of the sea of the broken coast.
const SEA: f32 = 30.0;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl<'a> Land<'a> {
    pub(super) fn broken_coast(&'a self) -> Form<'a> {
        let k = Kind::Coast;
        let w = self.down;
        let seed = self.seed ^ 0x1F0;
        let high = (34.0 + 46.0 * self.u(k, 1)) * self.tall;
        let front = (-0.05 + 0.2 * self.u(k, 2)) * self.half;
        // How far a place is behind the line of the coast, and how much it lies in
        // a bay (over 0) or on a headland.
        let line = |b: f32| {
            let bay = fbm(b / 330.0, 1.7, seed, 3, 2.0, 0.5).value;
            (front - 330.0 * bay, bay)
        };
        let behind = Grid::new(self.half, |x, z| {
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            line(b).0 + 26.0 * gradient_noise(x / 74.0, z / 74.0, seed ^ 2).value - a
        });
        let bays = Grid::new(self.half, |x, z| line(w[0] * z - w[1] * x).1);
        let top = Grid::new(self.half, |x, z| {
            let n = fbm(x / 260.0, z / 260.0, seed ^ 3, 3, 2.0, 0.5).value;
            SEA + high * (1.0 + 0.5 * n)
        });
        let _ = self.sea.set(SEA);
        let js = self.geo.joints;
        let deep_in = 90.0 + 120.0 * self.u(k, 3);
        Box::new(move |p| {
            let d = behind.at(p.x, p.z) + 0.8 * (p.wx - p.x);
            let bay = bays.at(p.x, p.z);
            // The inlets follow the two directions of the cracks.
            let (u, v) = (
                js[0][0] * p.wx + js[0][1] * p.wz,
                js[1][0] * p.wx + js[1][1] * p.wz,
            );
            let near = 1.0 - smoothstep(0.35 * deep_in, deep_in, d);
            let a = crack(u, 71.0, seed ^ 5, |r| 1.0 + 11.0 * r * r * near);
            let b = crack(v, 97.0, seed ^ 6, |r| 0.6 + 8.0 * r * r * near);
            let wall = a.wall.min(b.wall);
            // The floor of the sea: a bench of rock at the foot of the cliff that
            // the waves cut, and then down. A quiet bay has sand.
            let out = (-d).max(0.0);
            let bench = 0.9 - 1.7 * smoothstep(4.0, 26.0, out);
            let floor = bench - 0.085 * (out - 22.0).max(0.0) - 5.0 * smoothstep(20.0, 60.0, out);
            let sand = 5.5 * smoothstep(0.04, 0.2, bay) * smoothstep(46.0, 0.0, out);
            let floor = SEA + (floor + sand).max(-21.0);
            // The land, cut by the inlets. An inlet gets shallow at its end.
            let head = SEA - 3.5 + 7.0 * smoothstep(0.1 * deep_in, 0.75 * deep_in, d);
            let mut land = top.at(p.x, p.z) + 0.02 * d.max(0.0);
            // The rim falls off in blocks: it steps down to the sea.
            let block = hash01(a.block * 977 + b.block, 7, seed);
            land -= 0.3 * high * block * block * (1.0 - smoothstep(10.0, 60.0, d));
            let cut = head
                + WALL * wall.max(0.0)
                + 3.0 * high * smoothstep(0.6 * deep_in, 1.3 * deep_in, d);
            let mut h = floor.max((floor + WALL * d).min(land));
            if d > 0.0 {
                h = h.min(cut.max(floor));
            }
            // Stacks: pieces of the plain that the sea went round.
            if d < 6.0 {
                let c = poly(p.wx / 64.0, p.wz / 64.0, 0.9, seed ^ 8);
                let u = |s: i32| hash01(c.id.0 * 5701 + c.id.1, s, seed ^ 9);
                let far = exp(-out / 120.0) * (1.25 - 1.6 * bay.max(0.0));
                if u(1) < 0.7 * far {
                    let in_m = (c.edge - 0.04 - 0.15 * u(2)) * 64.0;
                    // A stump, or a stack as high as the plain was.
                    let part = if u(3) < 0.3 { 0.12 } else { 0.55 + 0.45 * u(4) };
                    let lean = 5.0 * (c.from[0] * (u(5) - 0.5) + c.from[1] * (u(6) - 0.5));
                    let stack = (floor + WALL * in_m).min(mix(SEA, land, part) + lean);
                    h = h.max(stack);
                }
            }
            [h, 0.25 * smoothstep(60.0, 220.0, d)]
        })
    }

    pub(super) fn spires(&'a self) -> Form<'a> {
        let k = Kind::Spires;
        let w = self.down;
        let seed = self.seed ^ 0x200;
        let high = (96.0 + 50.0 * self.u(k, 1)) * self.tall;
        let long = high * (2.0 + 0.9 * self.u(k, 2));
        let front = -0.24 * self.half;
        // How far a place is under the edge of the high plain. The edge has bowls.
        let under = Grid::new(self.half, |x, z| {
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            let bowl = (gradient_noise(b / 270.0, 2.3, seed).value * 2.2).clamp(-1.0, 1.0);
            a - front
                + 95.0 * (1.0 - bowl * bowl)
                + 22.0 * gradient_noise(x / 61.0, z / 61.0, seed ^ 1).value
        });
        let rich = Grid::new(self.half, |x, z| {
            smoothstep(
                -0.22,
                0.1,
                fbm(x / 170.0, z / 170.0, seed ^ 2, 3, 2.0, 0.5).value,
            )
        });
        // Steeper than the other walls: with their slope each spire was a cone.
        const SHEER: f32 = 6.6;
        let apart = 19.0 + 8.0 * self.u(k, 3);
        let bed_m = 5.0 + 4.0 * self.u(k, 4);
        Box::new(move |p| {
            let d = under.at(p.x, p.z);
            let b = w[0] * p.wz - w[1] * p.wx;
            let ground = self.plain.at(p.x, p.z);
            // The slope under the edge: a cliff, steep rubble, and a soft foot.
            let base = ground
                + high
                    * profile(
                        &[
                            (-6.0, 1.0),
                            (3.0, 0.8),
                            (0.3 * long, 0.42),
                            (0.65 * long, 0.13),
                            (1.05 * long, 0.0),
                        ],
                        d,
                    );
            if d <= 0.0 || d > 1.2 * long {
                return [base, 0.3 * smoothstep(-30.0, -120.0, d)];
            }
            // The fins run down the slope, and frost broke them in spires.
            let bend = 13.0 * gradient_noise(d / 66.0, b / 90.0, seed ^ 3).value;
            let fin = crack(b + bend, apart, seed ^ 4, |r| 4.5 + 4.0 * r);
            let gap = crack(
                d + 41.0 * hash01(fin.block, 1, seed),
                16.0,
                seed ^ 5 ^ fin.block as u32,
                |r| 2.4 + 2.2 * r,
            );
            let own = hash01(fin.block * 613 + gap.block, 2, seed);
            // They reach up to one level: that of the hard bed over them.
            let t = d / long;
            let most = high * 0.5 * smoothstep(0.0, 0.1, t) * smoothstep(1.12, 0.35, t);
            let most = most * rich.at(p.x, p.z);
            let tall = most * (0.4 + 0.7 * own);
            // The gap between two spires of a fin does not go to the ground.
            let neck = most * (0.06 + 0.26 * hash01(gap.line, 3, seed));
            let wall = fin.wall.min(neck.max(0.0) / SHEER + gap.wall.max(0.0));
            let up = (SHEER * wall).clamp(0.0, tall.max(0.0));
            // Hard beds stand out as ledges and soft beds lie back: without them a
            // spire was a smooth cone close by. The beds go through all spires.
            let q = (base + up) / bed_m;
            let t = q - q.floor();
            let ledge = (smoothstep(0.32, 0.68, t) - t) * bed_m;
            let up = up + ledge * smoothstep(0.0, 0.5 * bed_m, up);
            [base + up, 0.0]
        })
    }

    pub(super) fn pools(&'a self) -> Form<'a> {
        let k = Kind::Pools;
        let w = self.down;
        let seed = self.seed ^ 0x210;
        let high = (74.0 + 40.0 * self.u(k, 1)) * self.tall;
        let long = 0.62 * self.half;
        let side = 0.3 * self.half * (self.u(k, 2) - 0.5);
        // A fan of lime comes out of the hill, and the hill has low swells.
        let hill = Grid::new(self.half, |x, z| {
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            let n = fbm(x / 240.0, z / 240.0, seed, 3, 2.0, 0.5).value;
            let slope = high * smoothstep(0.55 * long, -0.55 * long, a + 60.0 * n);
            let fan = 9.0 * exp(-((b - side) / 230.0) * ((b - side) / 230.0));
            self.plain.at(x, z) + slope + fan + 6.0 * n
        });
        let white = Grid::new(self.half, |x, z| {
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            let n = gradient_noise(x / 120.0, z / 120.0, seed ^ 1).value;
            ((b - side) / 280.0).hypot(a / (0.55 * long)) + 0.4 * n
        });
        // One step for the whole fan: with a step that changed from place to place
        // the rims were rings and spirals.
        let step = 3.4 + 3.4 * self.u(k, 3);
        Box::new(move |p| {
            let h = hill.at(p.x, p.z);
            let far = white.at(p.x, p.z);
            let on = 1.0 - smoothstep(0.75, 1.0, far);
            if on <= 0.0 {
                // The rain cuts no gullies near the lime: it lay in a trench.
                return [h, 0.3 * smoothstep(1.1, 1.9, far)];
            }
            let b = w[0] * p.z - w[1] * p.x;
            // Each dam is a row of round arches toward the valley.
            let level = h / step;
            let k = level.floor();
            let row = hash01(k as i32, 3, seed) * 97.0;
            let cell = 30.0 + 7.0 * step;
            let arch = crack(b + row, cell, seed ^ 4 ^ (k as i32) as u32, |_| 0.0);
            let round = (arch.wall / (0.5 * cell)).clamp(0.0, 1.0);
            let q = level + 0.34 * (1.0 - (1.0 - round) * (1.0 - round));
            let k = q.floor();
            let t = q - k;
            let y = k * step;
            let own = hash01(arch.block, k as i32, seed ^ 5);
            // From the valley side: the wall of the dam, its rim, the pool, and the
            // foot of the next dam.
            let deep = 1.1 + 1.6 * own;
            let shape = profile(
                &[
                    (0.0, 0.45),
                    (0.09, 0.35),
                    (0.2, -deep),
                    (0.62, -0.8 * deep),
                    (0.74, 0.5),
                    (1.0, step + 0.45),
                ],
                t,
            );
            // Between two arches the dam runs up to the next one.
            let rib = 0.5 - 0.55 * (arch.wall - 1.2).max(0.0);
            let shape = shape.max(rib.min(shape.max(0.5)));
            [mix(h, y + shape, smoothstep(0.0, 0.35, on)), 0.0]
        })
    }

    pub(super) fn crater(&'a self) -> Form<'a> {
        let k = Kind::Crater;
        let seed = self.seed ^ 0x220;
        let r0 = 440.0 + 70.0 * self.u(k, 1);
        // The zone starts between the middle and the wall.
        let (s, c) = sin_cos(self.u(k, 2) * TAU);
        let mid = [0.45 * r0 * c, 0.45 * r0 * s];
        let deep = (120.0 + 70.0 * self.u(k, 3)) * self.tall;
        let rim = 0.3 * deep;
        let ground = Grid::new(self.half, |x, z| {
            deep + self.plain.at(x, z) + 8.0 * fbm(x / 210.0, z / 210.0, seed, 3, 2.0, 0.5).value
        });
        let peaks: Vec<([f32; 2], f32)> = (0..4)
            .map(|i| {
                let u = |s: i32| hash01(i, s, seed ^ 1);
                let (s, c) = sin_cos(TAU * (i as f32 + 0.6 * u(1)) / 4.0);
                let r = (22.0 + 40.0 * u(2)) * if i == 0 { 0.2 } else { 1.0 };
                let high = deep * (0.3 + 0.26 * u(3)) * if i == 0 { 1.3 } else { 0.8 };
                ([mid[0] + r * c, mid[1] + r * s], high)
            })
            .collect();
        // The wall slid down in steps. Each step goes round a part of the way.
        let steps = 3;
        Box::new(move |p| {
            let (dx, dz) = (p.x - mid[0], p.z - mid[1]);
            let r = dx.hypot(dz);
            let (ex, ez) = (dx / r.max(1.0), dz / r.max(1.0));
            // A crater has corners, because the cracks of the rock were there.
            let turn = |f: f32, s: u32| gradient_noise(ex * f + 7.1, ez * f + 3.3, seed ^ s).value;
            let edge = r0 * (1.0 + 0.09 * turn(1.4, 2) + 0.05 * turn(4.0, 3));
            let d = edge - r + 0.7 * (p.wx - p.x);
            let out = ground.at(p.x, p.z);
            if d <= 0.0 {
                // The blanket that it threw out: a rim, rays and hollows.
                let q = 1.0 + (-d) / (0.34 * edge);
                let ray = 1.0 + 0.55 * turn(9.0, 4);
                let up = rim * ray / (q * q * q);
                let pits = poly(p.wx / 83.0, p.wz / 83.0, 0.9, seed ^ 5);
                let own = hash01(pits.id.0 * 911 + pits.id.1, 1, seed);
                let hole = if own < 0.22 && -d > 60.0 {
                    let q = pits.from[0].hypot(pits.from[1]) / (0.14 + 0.5 * own);
                    -9.0 * (1.0 - q * q).max(0.0) + 2.2 * exp(-(q - 1.1) * (q - 1.1) * 14.0)
                } else {
                    0.0
                };
                return [out + up + hole, 0.12 * smoothstep(40.0, 200.0, -d)];
            }
            let top = out + rim * (1.0 + 0.55 * turn(9.0, 4) * exp(-d / 30.0));
            let floor = out - deep;
            // From the rim: a cliff, then the steps, then the flat floor.
            let wide = (0.42 + 0.1 * turn(2.1, 6)) * edge;
            let mut h = top
                - 1.25 * 30.0f32.min(d)
                - 0.9 * (deep + rim - 36.0) * ((d - 30.0) / wide).clamp(0.0, 1.0);
            for i in 0..steps {
                let at = wide * (0.16 + 0.27 * i as f32 + 0.1 * turn(2.6, 10 + i));
                let part = smoothstep(-0.25, 0.15, turn(1.9, 20 + i));
                let long = 34.0 + 22.0 * hash01(i as i32, 4, seed);
                // The top of a slid block is flat and leans back to the wall.
                let on = d - at;
                if on > 0.0 && on < long + 30.0 {
                    let level = top
                        - 1.25 * 30.0f32.min(at)
                        - 0.9 * (deep + rim - 36.0) * ((at - 30.0) / wide).clamp(0.0, 1.0);
                    let block = level + 0.1 * on - WALL * (on - long).max(0.0);
                    h = mix(h, h.max(block), part);
                }
            }
            let n = fbm(p.x / 58.0, p.z / 58.0, seed ^ 7, 3, 2.0, 0.5).value;
            h = h.max(floor + 4.5 * n + 0.02 * r);
            // The peaks in the middle.
            for (at, high) in &peaks {
                let m = (p.wx - at[0]).hypot(p.wz - at[1]);
                let side = 1.0 + 0.35 * gradient_noise(p.x / 23.0, p.z / 23.0, seed ^ 8).value;
                h = h.max(floor + high * 1.12 - 0.95 * m * side);
            }
            [
                h,
                0.55 * smoothstep(8.0, 40.0, d) * smoothstep(0.0, 0.3, (h - floor) / deep),
            ]
        })
    }
}

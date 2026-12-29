//! Two lands that are not rock: a sea of dunes, and a glacier that ends in a
//! lake (2026-12-29, `plan/places.md`: Lençóis, White Sands, Perito Moreno).
//!
//! **Dunes.** One wind piles the sand in long ridges across it: a soft slope on
//! the windy side, a sharp crest, and a slip face of 31 degrees behind. Where
//! the ground water is high, a clear lagoon lies between each two ridges. Where
//! sand is rare, the ridges break up into crescents on bare ground. Winds from
//! three sides build stars: a high peak with crests that run out from it.
//!
//! **Ice front.** A glacier flows into a lake. It bends over its bed and tears:
//! cracks across it and along it, deep and dense at the front, thin far behind.
//! Between them stand towers of ice. The front is a wall, and the blocks that
//! fell off it lie in the lake.

use super::forms::{Form, Land};
use super::tools::{crack, poly, Grid};
use super::Kind;
use crate::detmath::{exp, sin_cos, smoothstep};
use crate::geology::Geology;
use crate::noise::{fbm, gradient_noise, hash01};
use std::f32::consts::TAU;

/// The slope of a face of loose sand (rise by run).
const SLIP: f32 = 0.6;
/// The rise of a wall of ice, in metres for each metre.
const WALL: f32 = 3.7;

/// How the sand lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sand {
    /// Long ridges with lagoons between them.
    Lagoons,
    /// Crescents on bare ground.
    Crescents,
    /// High peaks with three or four crests.
    Stars,
}

/// The way that the sand lies in this world.
pub fn sand_of(geo: &Geology) -> Sand {
    let u = hash01(1, 0xD0E5, geo.seed);
    if u < 0.2 + 0.75 * geo.wet {
        Sand::Lagoons
    } else if u < 0.62 + 0.5 * geo.wet {
        Sand::Stars
    } else {
        Sand::Crescents
    }
}

/// The height of ridges across the wind at `a` metres down it and `b` across,
/// for ridges `apart` metres from each other.
fn ridges(a: f32, b: f32, apart: f32, high: impl Fn(i32) -> f32, seed: u32) -> f32 {
    let bend = 0.42 * gradient_noise(b / (1.15 * apart), a / (3.0 * apart), seed).value
        + 0.13 * gradient_noise(b / (0.41 * apart), a / (1.6 * apart), seed ^ 1).value;
    let q = a / apart + bend;
    let k = q.floor();
    let t = q - k;
    let high = high(k as i32).max(0.0);
    // The slip face ends on flat ground, and the next ridge starts there.
    let slip = high / (SLIP * apart);
    let crest = 0.93 - slip;
    // Sand slides off a knife edge: the crest is a little round.
    let off = (t - crest) * apart / 2.2;
    let worn = 0.09 * high.min(6.0) * exp(-off * off);
    let up = if t < crest {
        let s = t / crest;
        high * s * (1.55 - 0.55 * s) * smoothstep(0.0, 0.16, s)
    } else {
        high - (t - crest) * SLIP * apart
    };
    (up - worn).max(0.0)
}

impl<'a> Land<'a> {
    pub(super) fn dunes(&'a self) -> Form<'a> {
        let k = Kind::Dunes;
        let w = self.wind;
        let how = sand_of(self.geo);
        let apart = match how {
            Sand::Lagoons => 118.0 + 70.0 * self.u(k, 2),
            Sand::Crescents => 95.0 + 60.0 * self.u(k, 2),
            Sand::Stars => 330.0 + 120.0 * self.u(k, 2),
        };
        // Weak gravity: the wind lifts the sand higher.
        let tall = self.tall.min(1.25);
        let ground = Grid::new(self.half, |x, z| {
            let n = fbm(x / 420.0, z / 420.0, self.seed ^ 0x1D0, 3, 2.0, 0.5).value;
            self.plain.at(x, z) + 7.0 * n
        });
        // Under the sand is flat ground, and the wind can blow it bare.
        let _ = self.floor.set(Grid::new(self.half, |x, z| {
            ground.at(x, z) - if how == Sand::Crescents { 0.0 } else { 2.0 }
        }));
        let seed = self.seed ^ 0x1D1;
        Box::new(move |p| {
            let (x, z) = (p.x, p.z);
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            // The flats between the ridges have hollows. On a true plane the shore
            // of a lagoon was a line with no place of its own.
            let base = ground.at(x, z) + 1.5 * fbm(x / 47.0, z / 47.0, seed ^ 9, 2, 2.0, 0.5).value;
            let up = match how {
                Sand::Stars => {
                    let (iu, iv) = ((x / apart).floor() as i32, (z / apart).floor() as i32);
                    let mut best = 0.0f32;
                    for c in 0..9 {
                        let (i, j) = (iu + c % 3 - 1, iv + c / 3 - 1);
                        let u = |s: i32| hash01(i * 7919 + j, s, seed);
                        let at = [
                            (i as f32 + 0.5 + 0.55 * (u(1) - 0.5)) * apart,
                            (j as f32 + 0.5 + 0.55 * (u(2) - 0.5)) * apart,
                        ];
                        let peak = (38.0 + 58.0 * u(3)) * tall;
                        let (dx, dz) = (x - at[0], z - at[1]);
                        let r = dx.hypot(dz);
                        if r > peak / 0.24 {
                            continue;
                        }
                        let arms = if u(4) < 0.6 { 3 } else { 4 };
                        for m in 0..arms {
                            // The crests wind, each its own way.
                            let wind = 1.5
                                * gradient_noise(r / 62.0, u(20 + m) * 90.0, seed).value
                                * (r / 60.0).min(1.0);
                            let turn = TAU * (m as f32 + 0.6 * (u(10 + m) - 0.5)) / arms as f32
                                + TAU * u(5)
                                + 1.6 * (u(6) - 0.5) * r / apart
                                + 0.45 * wind;
                            let (s, c) = sin_cos(turn);
                            let on = dx * c + dz * s;
                            let off = (dx * s - dz * c).hypot(1.8) - 1.0;
                            // Behind the peak an arm goes down like a face.
                            let fall = 0.24 + 0.2 * u(30 + m);
                            let along = if on > 0.0 { fall * on } else { -SLIP * on };
                            let sag = 0.09 * on.max(0.0) * (1.0 - on.max(0.0) * 0.3 / peak);
                            best = best.max(peak - along - sag - SLIP * off);
                        }
                    }
                    // Low ridges run over the flanks and the flats.
                    let low = ridges(a, b, 46.0, |_| 3.2, seed ^ 7);
                    best.max(0.0) + low * smoothstep(26.0, 6.0, best)
                }
                _ => {
                    let rich = 0.5 + gradient_noise(b / 360.0, a / 520.0, seed ^ 3).value;
                    let part = if how == Sand::Lagoons {
                        0.72 + 0.4 * rich
                    } else {
                        smoothstep(0.34, 0.72, rich)
                    };
                    let high = |i: i32| {
                        let own =
                            gradient_noise(b / (1.7 * apart), i as f32 * 5.37, seed ^ 4).value;
                        0.145 * apart * tall * part * (0.85 + 0.75 * own)
                    };
                    let big = ridges(a, b, apart, high, seed);
                    let low = ridges(a + 0.35 * b, b, 24.0, |_| 1.1, seed ^ 5);
                    big + low * part.min(1.0) * smoothstep(0.02, 0.4, big / (0.1 * apart))
                }
            };
            [base + up, 0.0]
        })
    }

    pub(super) fn ice_front(&'a self) -> Form<'a> {
        let k = Kind::IceFront;
        let w = self.down;
        let seed = self.seed ^ 0x1E0;
        let front = (-0.08 + 0.16 * self.u(k, 1)) * self.half;
        let wall = (40.0 + 34.0 * self.u(k, 2)) * self.tall;
        // About the level of the water (`sea.rs` finds the true one).
        let lake = 26.0;
        // How far a place is behind the front.
        let behind = Grid::new(self.half, |x, z| {
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            let n = 150.0 * gradient_noise(b / 520.0, 3.1, seed ^ 1).value
                + 34.0 * gradient_noise(b / 110.0, 7.7, seed ^ 2).value;
            front + n - a
        });
        // The ground of the bay rises to hills of rubble at its far side.
        let far_side = Grid::new(self.half, |x, z| {
            let (a, b) = (w[0] * x + w[1] * z, w[0] * z - w[1] * x);
            let n = fbm(x / 150.0, z / 150.0, seed ^ 3, 4, 2.0, 0.5).value;
            let far = (a - front) / (0.95 * self.half - front);
            let side = (b.abs() / self.half - 0.72).max(0.0);
            lake - 27.0 + 62.0 * smoothstep(0.1, 1.05, far + side + 0.35 * n) + 14.0 * n
        });
        Box::new(move |p| {
            let floor = far_side.at(p.x, p.z);
            let (a, b) = (w[0] * p.wx + w[1] * p.wz, w[0] * p.wz - w[1] * p.wx);
            let d = behind.at(p.x, p.z) + 0.6 * (p.wx - p.x);
            let along = crack(b + 0.2 * d.max(0.0), 26.0, seed ^ 8, |u| {
                0.6 + 6.0 * u * (1.0 - smoothstep(0.0, 430.0, d))
            });
            // The wall breaks tower by tower: no two stand in one line.
            let d = d - 17.0 * hash01(along.block, 3, seed ^ 9);
            if d <= 0.0 {
                // The blocks that fell off lie on the ground of the lake: many
                // small ones near the wall, and some wide flat ones.
                // (A block of 34 m had no top left between its walls: it was a cone.)
                let near = smoothstep(-420.0, -30.0, d);
                let block = |cell: f32, share: f32, high: f32, tilt: f32, salt: u32| {
                    let c = poly(a / cell, b / cell, 0.8, seed ^ salt);
                    let u = |s: i32| hash01(c.id.0 * 5701 + c.id.1, s, seed ^ salt ^ 5);
                    if u(1) > share {
                        return 0.0;
                    }
                    // It turned over as it fell: its top is a slope that goes
                    // down into the water on one side.
                    let (s, k) = sin_cos(TAU * u(3));
                    let lean = tilt * (0.25 + 0.75 * u(4)) * cell;
                    let top = lake - floor
                        + high * (0.2 + 0.8 * u(2) * u(2)) * (0.6 + 0.5 * near)
                        + lean * (c.from[0] * k + c.from[1] * s);
                    let in_m = c.edge * cell - cell * (0.05 + 0.2 * u(5));
                    (WALL * in_m).min(top).max(0.0)
                };
                let small = block(54.0, 0.1 + 0.42 * near, 24.0, 0.5, 4);
                let wide = block(118.0, 0.3, 17.0, 0.22, 0x40);
                return [floor + small.max(wide), 0.0];
            }
            // The ice bends round the front: its cracks do too.
            let close = 1.0 - smoothstep(0.0, 430.0, d);
            let bent = d
                + 13.0 * gradient_noise(b / 90.0, d / 200.0, seed ^ 6).value
                + 5.0 * gradient_noise(b / 31.0, d / 70.0, seed ^ 12).value;
            let mut across = crack(bent, 27.0, seed ^ 7, |u| 1.4 + (2.0 + 6.0 * close) * u * u);
            // A crack ends somewhere, and there is a way round it.
            let line = across.line as f32 * 7.13;
            let there = gradient_noise(b / 130.0, line, seed ^ 11).value;
            across.wall += 9.0 * smoothstep(-0.02, 0.22, there);
            let cut = |wall_m: f32, most: f32| (-WALL * wall_m + 0.6).clamp(0.0, most);
            let deep = cut(across.wall, 5.0 + 25.0 * close)
                .max(cut(along.wall, 30.0 * smoothstep(0.35, 0.95, close)));
            // Each tower sank and leaned its own way.
            let own = hash01(across.block, along.block, seed ^ 9) - 0.6;
            let sunk = 15.0 * close * close * own;
            let wave = 2.2 * gradient_noise(d / 38.0, b / 260.0, seed ^ 10).value;
            let top = lake + wall + 0.085 * d.min(900.0) + sunk + wave - deep;
            [
                top.min(floor.min(lake) + WALL * 1.2 * d)
                    .max(floor.min(lake - 2.0)),
                0.0,
            ]
        })
    }
}

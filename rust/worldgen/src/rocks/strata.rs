//! The layers of the rock: one field for the whole zone.
//!
//! Each world point has a **layer height** (`Strata::coord`): the world
//! height, plus the tilt of the layers, plus one or two folds (long
//! waves). A table along that height says how soft the rock is and how
//! light it is. Every form reads the same table at the same layer height,
//! so a dark band in one form goes on in the next one, up and down the
//! folds, as in real folded rock.
//!
//! The mesh cuts the soft layers back. A mesh with big voxels cannot show
//! a thin layer, so [`Strata::soft`] gives the mean over a width (a box
//! filter from prefix sums). The shader reads the same table as a
//! texture, so the thin layers show as colour.

use super::sdf::V3;
use super::Rng;
use crate::detmath::{pow, sin_cos};

/// The samples of the table.
pub const TABLE_N: usize = 512;

/// One long wave of the layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// The wave vector (radians for each metre along X and Z).
    pub k: [f32; 2],
    /// Half of the height from trough to crest, in metres.
    pub amp_m: f32,
    pub phase: f32,
}

/// The layers of a zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Strata {
    /// The rise of the layers for each metre along X and Z.
    pub dip: [f32; 2],
    pub folds: Vec<Fold>,
    /// The table repeats after this layer height, in metres.
    pub period_m: f32,
    /// The softness of each sample (0 hard, 1 soft).
    pub soft: Vec<f32>,
    /// The tone of each sample (-1 dark to 1 light).
    pub tone: Vec<f32>,
    /// A number for the mineral of the layer of each sample (0 to 1).
    pub mineral: Vec<f32>,
    /// The sums of `soft` from the start (`TABLE_N + 1` values).
    sums: Vec<f32>,
}

impl Strata {
    /// Makes the layers. `layer_m` is a middle thickness. `wild` (0 to 1)
    /// makes the folds higher.
    pub fn new(seed: u32, layer_m: f32, dip: [f32; 2], wild: f32) -> Self {
        let mut r = Rng::new(seed, 0x57A7);
        // Layers of many thicknesses: a few thick, many thin.
        let mut layers = Vec::new();
        let mut total = 0.0;
        for i in 0..22 {
            let t = layer_m * (0.35 + 1.9 * pow(r.f().max(1e-4), 1.6));
            // Hard and soft take turns, with a few of the same kind.
            let soft = if (i % 2 == 0) != (r.f() < 0.15) {
                r.range(0.0, 0.25)
            } else {
                r.range(0.55, 1.0)
            };
            layers.push((t, soft, r.range(-1.0, 1.0)));
            total += t;
        }
        let mut soft = Vec::with_capacity(TABLE_N);
        let mut tone = Vec::with_capacity(TABLE_N);
        let mut mineral = Vec::with_capacity(TABLE_N);
        let (mut i, mut end) = (0usize, layers[0].0);
        for n in 0..TABLE_N {
            let y = (n as f32 + 0.5) / TABLE_N as f32 * total;
            while y > end && i + 1 < layers.len() {
                i += 1;
                end += layers[i].0;
            }
            let (t, s, v) = layers[i];
            // A thin dark line at the foot of each layer (the bedding).
            let from_foot = y - (end - t);
            let line = if from_foot < 0.1 { -0.8 } else { 0.0 };
            soft.push(s);
            mineral.push(crate::water::rand(seed ^ i as u32, 0x5EA4, 1));
            tone.push((v * 0.7 + line + r.range(-0.12, 0.12)).clamp(-1.0, 1.0));
        }
        let mut sums = vec![0.0; TABLE_N + 1];
        for n in 0..TABLE_N {
            sums[n + 1] = sums[n] + soft[n];
        }
        let mut folds = Vec::new();
        for (long, part) in [(1.0f32, 1.0f32), (0.43, 0.35)] {
            let (s, c) = sin_cos(r.range(0.0, std::f32::consts::TAU));
            let wave = r.range(180.0, 340.0) * long;
            let k = std::f32::consts::TAU / wave;
            folds.push(Fold {
                k: [c * k, s * k],
                amp_m: wave * (0.012 + 0.075 * wild * r.f()) * part,
                phase: r.range(0.0, std::f32::consts::TAU),
            });
        }
        Self {
            dip,
            folds,
            period_m: total,
            soft,
            tone,
            mineral,
            sums,
        }
    }

    /// The layer height of a world point, in metres.
    #[inline]
    pub fn coord(&self, w: V3) -> f32 {
        let mut y = w[1] + self.dip[0] * w[0] + self.dip[1] * w[2];
        for f in &self.folds {
            y += f.amp_m * sin_cos(f.k[0] * w[0] + f.k[1] * w[2] + f.phase).0;
        }
        y
    }

    /// The sum of the softness from 0 to the table place `x` (samples; any
    /// number of turns).
    fn sum_to(&self, x: f32) -> f32 {
        let n = TABLE_N as f32;
        let turns = (x / n).floor();
        let u = (x - turns * n).clamp(0.0, n);
        let i = (u as usize).min(TABLE_N - 1);
        turns * self.sums[TABLE_N] + self.sums[i] + (u - i as f32) * self.soft[i]
    }

    /// The mean softness (0 to 1) over `width_m` around a layer height.
    pub fn soft(&self, coord: f32, width_m: f32) -> f32 {
        let k = TABLE_N as f32 / self.period_m;
        // Turns taken out first, so far points keep their precision.
        let c = (coord / self.period_m - (coord / self.period_m).floor()) * TABLE_N as f32;
        let half = (width_m * k * 0.5).max(0.5);
        ((self.sum_to(c + half) - self.sum_to(c - half)) / (2.0 * half)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_filter_gives_the_mean_and_the_table_repeats() {
        let s = Strata::new(7, 2.0, [0.02, -0.01], 0.5);
        let mean = s.soft.iter().sum::<f32>() / TABLE_N as f32;
        assert!((s.soft(13.0, s.period_m) - mean).abs() < 0.01);
        for y in [0.3f32, 5.0, 11.7] {
            let (a, b) = (s.soft(y, 0.3), s.soft(y + 3.0 * s.period_m, 0.3));
            assert!((a - b).abs() < 0.05, "{a} {b}");
        }
        // A narrow filter shows both hard and soft layers.
        let v: Vec<f32> = (0..200).map(|i| s.soft(i as f32 * 0.2, 0.2)).collect();
        assert!(v.iter().any(|x| *x < 0.3) && v.iter().any(|x| *x > 0.5));
    }
}

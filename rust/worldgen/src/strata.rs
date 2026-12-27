//! The colours of the rock layers (2026-12-27).
//!
//! In a place with layered rock, each layer has its own colour, and it keeps
//! its height in the whole zone: the eye reads the shape of the land from it.
//! The layers are 8 to 110 m thick, never of one thickness. A land that has a
//! stack of its own (`landform/great.rs`) says where its layers end.

use crate::detmath::smoothstep;
use crate::geology::Geology;
use crate::looks::GroundPalette;
use crate::noise::hash01;

/// The edge between two layers is this soft, in metres.
const SOFT_M: f32 = 1.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Strata {
    /// The height where each layer ends, from low to high.
    ends: Vec<f32>,
    /// What each layer is: 0 is the rock, 1 the band, then a pale one and a dark
    /// one. The second number changes its tone a little.
    kinds: Vec<(u8, f32)>,
    lean: [f32; 2],
}

impl Strata {
    /// The layers of a world that lean like this (x, z), or `None` where the rock has none.
    pub fn of(
        geo: &Geology,
        breaks: Option<&[f32]>,
        lean: [f32; 2],
        (low, high): (f32, f32),
    ) -> Option<Self> {
        if !geo.rock.bedded() {
            return None;
        }
        let u = |i: i32, s: i32| hash01(i, 0x57A0 + s, geo.seed);
        let mut ends: Vec<f32> = Vec::new();
        match breaks {
            Some(b) => {
                // A thick layer of the stack has parts.
                let mut last = low;
                for (i, h) in b.iter().enumerate() {
                    let parts = ((h - last) / 95.0).ceil().max(1.0) as i32;
                    for k in 1..=parts {
                        let odd = if k < parts {
                            0.5 * (u(i as i32 * 8 + k, 1) - 0.5)
                        } else {
                            0.0
                        };
                        ends.push(last + (h - last) * (k as f32 + odd) / parts as f32);
                    }
                    last = *h;
                }
            }
            None => {
                let mut h = low - 40.0 * u(0, 0);
                let mut i = 0;
                while h < high && i < 400 {
                    i += 1;
                    let v = u(i, 0);
                    h += geo.bed_m.clamp(6.0, 26.0) * (0.5 + 4.0 * v * v * v);
                    ends.push(h);
                }
            }
        }
        // Two layers that touch are never the same.
        let mut kinds: Vec<(u8, f32)> = Vec::new();
        for i in 0..=ends.len() {
            let v = u(i as i32, 2);
            let mut k = match v {
                v if v < 0.4 => 0,
                v if v < 0.68 => 1,
                v if v < 0.86 => 2,
                _ => 3,
            };
            if kinds.last().is_some_and(|l| l.0 == k) {
                k = if k == 0 { 1 } else { 0 };
            }
            kinds.push((k, 0.9 + 0.2 * u(i as i32, 3)));
        }
        Some(Self { ends, kinds, lean })
    }

    fn colour(&self, i: usize, p: &GroundPalette) -> [f32; 3] {
        let (kind, tone) = self.kinds[i];
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t);
        let pale = [0.86, 0.79, 0.68];
        match kind {
            0 => p.rock,
            1 => p.band,
            2 => mix(mix(p.rock, p.sand, 0.45), pale, 0.4),
            _ => mix(p.rock, [0.1, 0.07, 0.07], 0.42),
        }
        .map(|v| (v * tone).min(1.0))
    }

    /// The colour of the rock at a place.
    pub fn at(&self, h: f32, x: f32, z: f32, p: &GroundPalette) -> [f32; 3] {
        let v = h - self.lean[0] * x - self.lean[1] * z;
        let i = self.ends.partition_point(|e| *e <= v);
        let own = self.colour(i, p);
        if i == 0 {
            return own;
        }
        let t = smoothstep(0.0, SOFT_M, v - self.ends[i - 1]);
        let under = self.colour(i - 1, p);
        [0, 1, 2].map(|c| under[c] + (own[c] - under[c]) * t)
    }
}

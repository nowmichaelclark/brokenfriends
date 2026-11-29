//! The wet fur of the bear, one value for each part, with no Godot types
//! (S-163). Unit tests cover this module.
//!
//! A part below the water surface gets wet. A wet part dries with time:
//! about 60 s in the sun, three times slower in a cave (`demo-2.md`).

/// The number of parts of the bear model (`PartId::ALL`).
pub const PARTS: usize = 8;

/// The tuning values of the wet fur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WetParams {
    /// A part below the surface gets fully wet in this time, in seconds.
    pub wet_seconds: f32,
    /// A wet part dries in this time in the sun, in seconds.
    pub dry_seconds: f32,
    /// In a cave, the drying takes this many times more time.
    pub cave_dry_factor: f32,
}

impl Default for WetParams {
    fn default() -> Self {
        Self {
            wet_seconds: 0.3,
            dry_seconds: 60.0,
            cave_dry_factor: 3.0,
        }
    }
}

/// The wet value of each part, from 0 (dry) to 1 (soaked).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wetness {
    pub parts: [f32; PARTS],
}

impl Wetness {
    /// One physics step. `below` tells for each part if it is below the
    /// water surface. `in_cave` slows the drying.
    pub fn update(&mut self, below: &[bool; PARTS], in_cave: bool, dt: f32, p: &WetParams) {
        let up = dt / p.wet_seconds.max(0.01);
        let factor = if in_cave {
            p.cave_dry_factor.max(1.0)
        } else {
            1.0
        };
        let down = dt / (p.dry_seconds.max(0.1) * factor);
        for (wet, &under) in self.parts.iter_mut().zip(below) {
            *wet = if under {
                (*wet + up).min(1.0)
            } else {
                (*wet - down).max(0.0)
            };
        }
    }

    /// Makes every part at least this wet (a splash from an obstacle).
    pub fn soak(&mut self, wet: f32) {
        let wet = wet.clamp(0.0, 1.0);
        for part in &mut self.parts {
            *part = part.max(wet);
        }
    }

    /// The average wet value of the parts.
    pub fn mean(&self) -> f32 {
        self.parts.iter().sum::<f32>() / PARTS as f32
    }

    /// Tells if no part is wet.
    pub fn is_dry(&self) -> bool {
        self.parts.iter().all(|&w| w <= 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOAKED: [bool; PARTS] = [true; PARTS];
    const OUT: [bool; PARTS] = [false; PARTS];

    #[test]
    fn a_part_below_the_surface_gets_wet() {
        let p = WetParams::default();
        let mut w = Wetness::default();
        let mut below = OUT;
        below[6] = true; // one leg
        for _ in 0..30 {
            w.update(&below, false, 1.0 / 60.0, &p);
        }
        assert_eq!(w.parts[6], 1.0);
        assert_eq!(w.parts[0], 0.0);
        assert!((w.mean() - 1.0 / 8.0).abs() < 1e-6);
    }

    #[test]
    fn wet_fur_dries_in_a_minute_in_the_sun() {
        let p = WetParams::default();
        let mut w = Wetness::default();
        w.soak(1.0);
        for _ in 0..(30 * 60) {
            w.update(&OUT, false, 1.0 / 60.0, &p);
        }
        assert!(
            (w.mean() - 0.5).abs() < 0.01,
            "half after 30 s: {}",
            w.mean()
        );
        for _ in 0..(30 * 60 + 5) {
            w.update(&OUT, false, 1.0 / 60.0, &p);
        }
        assert!(w.is_dry());
    }

    #[test]
    fn a_cave_dries_three_times_slower() {
        let p = WetParams::default();
        let mut w = Wetness::default();
        w.soak(1.0);
        for _ in 0..(60 * 60) {
            w.update(&OUT, true, 1.0 / 60.0, &p);
        }
        assert!((w.mean() - (1.0 - 1.0 / 3.0)).abs() < 0.01, "{}", w.mean());
    }

    #[test]
    fn a_soak_does_not_make_wet_fur_drier() {
        let mut w = Wetness::default();
        w.parts[1] = 0.9;
        w.soak(0.5);
        assert_eq!(w.parts[1], 0.9);
        assert_eq!(w.parts[2], 0.5);
    }

    #[test]
    fn a_swim_soaks_all_parts_in_a_moment() {
        let p = WetParams::default();
        let mut w = Wetness::default();
        w.update(&SOAKED, false, 0.3, &p);
        assert!((w.mean() - 1.0).abs() < 1e-5);
    }
}

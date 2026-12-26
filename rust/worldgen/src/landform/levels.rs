//! The levels of a land: scarps that cross the whole zone.
//!
//! Many landforms were flat from edge to edge: 50 m of relief and nowhere to
//! go up. Here the crust moved, or a hard bed ends, and the land stands on two
//! or three floors. A scarp crosses the way of the water, so the rivers fall
//! over it, and each river cut a gorge back into it. Between the cliffs the
//! scarp lies down to a ramp here and there: the ways up are of several kinds.

use super::tools::{profile, Grid};
use super::Kind;
use crate::detmath::smoothstep;
use crate::noise::{fbm, gradient_noise, hash01};

/// The rise of the cliffs, in metres for each metre: a mesh of 1 m shows it
/// with a clean edge.
const CLIFF: f32 = 3.6;

/// One scarp: how high it is, and how far in from its foot each place is.
struct Scarp {
    high: f32,
    d: Grid,
    /// The way along the scarp stretches the slope: 1 is a cliff.
    soft: Grid,
}

/// The scarps of a zone.
pub struct Levels {
    scarps: Vec<Scarp>,
}

impl Kind {
    /// The most scarps that this land gets, and how high they are.
    fn scarps(self) -> (usize, f32, f32) {
        match self {
            Kind::Fins | Kind::Yardangs | Kind::Rims | Kind::Chaos => (2, 30.0, 58.0),
            Kind::Maze => (1, 34.0, 52.0),
            Kind::Badlands | Kind::Inverted | Kind::Blades | Kind::Ridges => (2, 26.0, 48.0),
            Kind::Towers | Kind::Domes | Kind::Cockpit => (1, 30.0, 55.0),
            Kind::Grabens => (1, 40.0, 60.0),
            _ => (0, 0.0, 0.0),
        }
    }
}

impl Levels {
    /// `down` is the way that the land goes down, `river_d` how far a place is
    /// from the large river.
    pub fn new(
        kind: Kind,
        half: f32,
        down: [f32; 2],
        tall: f32,
        seed: u32,
        river_d: &(dyn Fn(f32, f32) -> f32 + Sync),
    ) -> Self {
        let (most, low, high) = kind.scarps();
        let seed = seed ^ 0x5CA2_9000;
        let u = |k: i32| hash01(k, 0x1E7, seed);
        let two = most > 1 && u(0) < 0.75;
        let count = if two { 2 } else { most.min(1) };
        let scarps = (0..count)
            .map(|i| {
                let k = 10 * (i as i32 + 1);
                // With one scarp it is near the middle, with two of them the
                // middle bench is between.
                let at = match (count, i) {
                    (1, _) => -160.0 + 320.0 * u(k),
                    (_, 0) => -420.0 + 200.0 * u(k),
                    _ => 150.0 + 240.0 * u(k),
                };
                let own = seed ^ (0x77 << i);
                let line = Grid::new(half, |x, z| {
                    let f = down[0] * x + down[1] * z;
                    let l = x * down[1] - z * down[0];
                    let wave = 210.0 * gradient_noise(l / 420.0, f / 1500.0, own).value;
                    let bays = 62.0 * fbm(x / 150.0, z / 150.0, own ^ 5, 2, 2.0, 0.45).value;
                    // The river cut its way back.
                    let gorge = 150.0 * smoothstep(75.0, 14.0, river_d(x, z));
                    at + wave + bays - gorge - f
                });
                // The value over its own slope is the true way to the foot.
                let d = Grid::new(half, |x, z| {
                    let v = line.at(x, z);
                    let e = 6.0;
                    let gx = (line.at(x + e, z) - line.at(x - e, z)) / (2.0 * e);
                    let gz = (line.at(x, z + e) - line.at(x, z - e)) / (2.0 * e);
                    v / gx.hypot(gz).clamp(0.8, 3.0)
                });
                let soft = Grid::new(half, |x, z| {
                    let l = x * down[1] - z * down[0];
                    let n = gradient_noise(l / 170.0, 3.5, own ^ 9).value;
                    1.0 + 4.5 * smoothstep(0.2, 0.42, n)
                });
                Scarp {
                    high: (low + (high - low) * u(k + 1)) * tall.min(1.35),
                    d,
                    soft,
                }
            })
            .collect();
        Self { scarps }
    }

    /// How much the levels lift a place.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        self.scarps
            .iter()
            .map(|s| {
                let d = s.d.at(x, z);
                let h = s.high;
                if d <= -1.2 * h {
                    return 0.0;
                }
                // Loose rock, a wall, a ledge to walk on, a wall.
                let d = d / s.soft.at(x, z);
                let (a, b) = (0.2 * h, 0.56 * h);
                let w = (b - a) / CLIFF;
                profile(
                    &[
                        (-0.36 * h, 0.0),
                        (0.0, a),
                        (w, b),
                        (w + 6.0, b + 1.0),
                        (w + 6.0 + (h - b) / CLIFF, h - 0.6),
                        (w + 14.0 + (h - b) / CLIFF, h),
                    ],
                    d,
                )
            })
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.scarps.is_empty()
    }
}

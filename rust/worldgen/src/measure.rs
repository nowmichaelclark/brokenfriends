//! What a land looks like, in a few numbers (2026-12-27).
//!
//! Mikey wants to show a picture of any landscape and get a seed that already
//! made something like it. A picture has no seed in it, but it has a relief, a
//! height of its walls, a share of flat ground and of water, a width of its
//! falls. The same numbers come out of a zone here, on a grid of 4 m and with
//! no caves, so a thousand seeds take a few minutes
//! (`tools/find-place.py`, `--example find_place`).

use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::water::WaterKind;

/// The names of the numbers, in the order of [`Measures::list`], and how far a
/// number has to be off to count as one whole step: a factor, or a difference
/// for the parts.
pub const NAMES: [(&str, Step); 12] = [
    ("relief", Step::Times(1.5)),
    ("wall", Step::Times(1.6)),
    ("steep", Step::Part(0.12)),
    ("flat", Step::Part(0.18)),
    ("benches", Step::Part(0.12)),
    ("tops", Step::Part(0.18)),
    ("spacing", Step::Times(1.7)),
    ("water", Step::Part(0.12)),
    ("lake", Step::Times(2.5)),
    ("fall", Step::Times(1.6)),
    ("fall_width", Step::Times(2.0)),
    ("river_width", Step::Times(2.0)),
];

/// How a difference counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Times(f32),
    Part(f32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measures {
    /// The height from the low ground to the high ground (2% to 98%), in
    /// metres.
    pub relief: f32,
    /// The tallest walls: how far the ground falls with no gentle place.
    pub wall: f32,
    /// The share of the ground that is steeper than 45 degrees, and the share
    /// under 7 degrees.
    pub steep: f32,
    pub flat: f32,
    /// The share of the ground that is even and has a steep place both over it
    /// and under it.
    pub benches: f32,
    /// How well the high tops stand at one height: 1 if all do.
    pub tops: f32,
    /// From one high place to the next, in metres.
    pub spacing: f32,
    /// The share of the zone that is under water.
    pub water: f32,
    /// The side of the largest lake as a square, in metres.
    pub lake: f32,
    pub fall: f32,
    pub fall_width: f32,
    pub river_width: f32,
}

impl Measures {
    pub fn list(&self) -> [f32; 12] {
        [
            self.relief,
            self.wall,
            self.steep,
            self.flat,
            self.benches,
            self.tops,
            self.spacing,
            self.water,
            self.lake,
            self.fall,
            self.fall_width,
            self.river_width,
        ]
    }

    /// The numbers of a whole zone.
    pub fn of(z: &Zone) -> Self {
        let mut out = Self::of_land(&z.heights);
        let water = &z.water;
        let wet = water.owner.iter().filter(|o| **o != 0).count();
        let lake = water
            .bodies
            .iter()
            .filter(|b| b.kind == WaterKind::Lake)
            .map(|b| b.area_m2)
            .fold(0.0, f32::max);
        // Falls side by side are one fall.
        let mut best = (0.0f32, 0.0f32);
        for f in &water.falls {
            let t = f.top();
            let near = |g: &&crate::waterfalls::Waterfall| {
                let o = g.top();
                (g.height_m - f.height_m).abs() < 0.02 * f.height_m
                    && (o[1] - t[1]).abs() < 0.1
                    && (o[0] - t[0]).hypot(o[2] - t[2]) < 900.0
            };
            let wide: f32 = water.falls.iter().filter(near).map(|g| g.width_m).sum();
            if wide * f.height_m > best.0 * best.1 {
                best = (f.height_m, wide);
            }
        }
        out.water = wet as f32 / z.heights.data.len() as f32;
        out.lake = lake.sqrt();
        (out.fall, out.fall_width) = best;
        out.river_width = water
            .river_cells
            .iter()
            .map(|c| c.width_m)
            .fold(0.0, f32::max);
        out
    }

    /// The numbers of bare ground. The ones of the water stay 0.
    pub fn of_land(h: &HeightMap) -> Self {
        let (n, m) = (h.size, h.spacing);
        let mut sorted = h.data.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        let part = |p: f32| sorted[((sorted.len() - 1) as f32 * p) as usize];
        let relief = part(0.98) - part(0.02);
        // The slope of each sample, over two steps.
        let slope = |x: usize, y: usize| {
            let g = |a: isize, b: isize| h.get(x as isize + a, y as isize + b);
            (g(1, 0) - g(-1, 0)).hypot(g(0, 1) - g(0, -1)) / (2.0 * m)
        };
        let slopes: Vec<f32> = (0..n * n).map(|i| slope(i % n, i / n)).collect();
        let share = |f: &dyn Fn(f32) -> bool| {
            slopes.iter().filter(|s| f(**s)).count() as f32 / slopes.len() as f32
        };
        // Down the steepest way from many places.
        let mut falls = Vec::new();
        for y in (2..n - 2).step_by(3) {
            for x in (2..n - 2).step_by(3) {
                if slopes[y * n + x] < 1.0 {
                    continue;
                }
                let (mut a, mut b) = (x, y);
                let top = h.data[y * n + x];
                loop {
                    let here = h.data[b * n + a];
                    let mut next = (here, a, b);
                    for (dx, dy) in [
                        (1i32, 0),
                        (-1, 0),
                        (0, 1),
                        (0, -1),
                        (1, 1),
                        (1, -1),
                        (-1, 1),
                        (-1, -1),
                    ] {
                        let (c, d) = ((a as i32 + dx) as usize, (b as i32 + dy) as usize);
                        if c >= n || d >= n {
                            continue;
                        }
                        let v = h.data[d * n + c];
                        if v < next.0 {
                            next = (v, c, d);
                        }
                    }
                    let run = m * if next.1 != a && next.2 != b {
                        1.414
                    } else {
                        1.0
                    };
                    if (here - next.0) / run < 0.9 {
                        falls.push(top - here);
                        break;
                    }
                    (a, b) = (next.1, next.2);
                }
            }
        }
        falls.sort_unstable_by(f32::total_cmp);
        let wall = if falls.is_empty() {
            0.0
        } else {
            falls[(falls.len() - 1) * 98 / 100]
        };
        // Even ground with a wall over it and one under it, in 250 m.
        let far = (60.0 / m) as isize;
        let (mut benches, mut seen) = (0usize, 0usize);
        for y in (0..n).step_by(5) {
            for x in (0..n).step_by(5) {
                seen += 1;
                if slopes[y * n + x] > 0.3 {
                    continue;
                }
                let here = h.data[y * n + x];
                let (mut up, mut down) = (false, false);
                for (dx, dy) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (1, -1),
                    (-1, 1),
                    (-1, -1),
                ] {
                    for k in 1..=4 {
                        let r = k * far;
                        let d = h.get(x as isize + dx * r, y as isize + dy * r) - here;
                        // Steeper than 27 degrees on the whole way.
                        let least = 0.5 * r as f32 * m;
                        up |= d > least.max(40.0);
                        down |= d < -least.max(40.0);
                    }
                }
                benches += usize::from(up && down);
            }
        }
        // The tops: places that are the highest within 60 m, in the upper half.
        let mid = part(0.02) + 0.5 * relief;
        let mut tops = Vec::new();
        for y in (far as usize..n - far as usize).step_by(2) {
            for x in (far as usize..n - far as usize).step_by(2) {
                let here = h.data[y * n + x];
                if here < mid {
                    continue;
                }
                let high = (-4..=4).all(|a: isize| {
                    (-4..=4).all(|b: isize| {
                        h.get(x as isize + a * far / 4, y as isize + b * far / 4) <= here + 0.01
                    })
                });
                if high {
                    tops.push(here);
                }
            }
        }
        let mean = tops.iter().sum::<f32>() / tops.len().max(1) as f32;
        let var = tops.iter().map(|t| (t - mean).powi(2)).sum::<f32>() / tops.len().max(1) as f32;
        let area = (n as f32 * m).powi(2);
        Self {
            relief,
            wall,
            steep: share(&|s| s > 1.0),
            flat: share(&|s| s < 0.125),
            benches: benches as f32 / seen as f32,
            tops: if tops.len() < 2 {
                1.0
            } else {
                1.0 - (var.sqrt() / (0.25 * relief).max(1.0)).min(1.0)
            },
            spacing: (area / tops.len().max(1) as f32).sqrt(),
            ..Self::default()
        }
    }

    /// How far two lands are from each other, and the part of each number.
    /// `None` in `want` is a number that the picture does not tell.
    pub fn off(&self, want: &[Option<f32>; 12]) -> (f32, [f32; 12]) {
        let mut parts = [0.0; 12];
        let (mut sum, mut count) = (0.0, 0.0f32);
        for (k, (have, want)) in self.list().into_iter().zip(want).enumerate() {
            let Some(want) = want else {
                continue;
            };
            let d = match NAMES[k].1 {
                Step::Times(f) => ((have.max(1.0) / want.max(1.0)).ln() / f.ln()).abs(),
                Step::Part(s) => ((have - want) / s).abs(),
            };
            parts[k] = d;
            // One number that is far off does not hide the others.
            sum += d.min(4.0).powi(2);
            count += 1.0;
        }
        ((sum / count.max(1.0)).sqrt(), parts)
    }
}

/// The names of the colours of a land, with a middle colour for each (sRGB).
pub const COLOURS: [(&str, [f32; 3]); 9] = [
    ("red", [150.0, 72.0, 48.0]),
    ("orange", [196.0, 124.0, 66.0]),
    ("tan", [206.0, 176.0, 130.0]),
    ("yellow", [206.0, 182.0, 74.0]),
    ("green", [98.0, 120.0, 58.0]),
    ("white", [224.0, 222.0, 214.0]),
    ("grey", [140.0, 138.0, 132.0]),
    ("dark", [62.0, 56.0, 54.0]),
    ("blue", [96.0, 124.0, 150.0]),
];

/// How far the ground of a zone is from a colour name: 0 is the same, 1 is
/// another colour. `None` for a name that is not in the list.
pub fn colour_off(colours: &[[u8; 3]], name: &str) -> Option<f32> {
    let want = COLOURS.iter().find(|c| c.0 == name)?.1;
    let mut sum = [0.0f64; 3];
    for c in colours {
        for k in 0..3 {
            sum[k] += f64::from(c[k]);
        }
    }
    let n = colours.len().max(1) as f64;
    let mean = sum.map(|v| (v / n) as f32);
    // The hue counts more than how light it is.
    let light = |c: [f32; 3]| (c[0] + c[1] + c[2]) / 3.0;
    let (a, b) = (light(mean), light(want));
    let hue: f32 = (0..3)
        .map(|k| (mean[k] / a.max(1.0) - want[k] / b).powi(2))
        .sum::<f32>()
        .sqrt();
    Some((2.2 * hue + 0.4 * ((a - b) / 90.0).abs()).min(1.5))
}

//! The looks of a zone that the seed chooses: the ground palette, the
//! haze and the sky, the thickness of the smog and the height of the sun
//! (`plan/recipe.md`, `plan/variety.md`).
//!
//! This file is the "system file" of the looks. It has its own knob
//! table, `seeded` and `fix`, so the rows of the other systems never
//! change it.
//!
//! A palette is a family of colours that agree with each other: the
//! flat ground, the steep rock, the bands in the rock, the dry beds, and
//! the haze and the sky that go with them ("derive, do not roll again",
//! `recipe.md`). The seed picks one family from a weight table. `wet`
//! makes green families more likely. `strange` makes the mineral
//! worlds more likely.

use crate::recipe::{biased_weight, value, Dial, Dials, Draw, Knob};

/// A colour as red, green and blue from 0 to 1.
pub type Rgb = [f32; 3];

/// The colours of the ground of a zone (`Zone::ground_colours_in`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundPalette {
    /// Flat ground, the first of the two patch colours.
    pub flat: Rgb,
    /// Flat ground, the second patch colour.
    pub flat2: Rgb,
    /// Steep rock.
    pub rock: Rgb,
    /// The bands in the steep rock.
    pub band: Rgb,
    /// The sand of a dry riverbed.
    pub sand: Rgb,
    /// A dry lake bed.
    pub lake: Rgb,
    /// The minerals that colour some layers of the rock, each for one kind
    /// of layer (`Minerals`).
    pub seams: [Rgb; 3],
    /// The part of the layers with a mineral, 0 (none) to 1.
    pub seam_part: f32,
    /// What lies on the highest and in the lowest ground (a frost, a crust of
    /// salt, black sand), and how much of it, 0 (none) to 1.
    pub high: (Rgb, f32),
    pub low: (Rgb, f32),
}

impl GroundPalette {
    /// Lava is dark, but in its own shade a dark ground was a black sheet with no
    /// shape. Even fresh basalt gives back a tenth of the light in the open.
    pub fn not_black(&mut self) {
        const LEAST: f32 = 0.3;
        let all = [
            &mut self.flat,
            &mut self.flat2,
            &mut self.rock,
            &mut self.band,
            &mut self.sand,
            &mut self.lake,
        ];
        for c in all {
            let tone = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            if tone < LEAST {
                // A part of the way, so the dark ones stay the dark ones.
                let more = 0.7 * (LEAST - tone);
                *c = c.map(|v| (v * (1.0 + 0.6 * more / tone.max(0.05)) + 0.4 * more).min(1.0));
            }
        }
    }

    /// The colours of a land of ice, for a number of the world from 0 to 1.
    /// Snow lies on the flat ground, and a broken face is clear old ice. Water
    /// ice takes the red out of the light. Methane tints frozen nitrogen pink,
    /// as on Pluto, and sulphur makes the frost of Io yellow.
    pub fn of_ice(&mut self, u: f32) {
        let (flat, flat2, rock, band) = if u < 0.62 {
            // Water ice.
            (
                [0.84, 0.89, 0.92],
                [0.70, 0.80, 0.87],
                [0.34, 0.60, 0.76],
                [0.62, 0.81, 0.89],
            )
        } else if u < 0.84 {
            // Nitrogen with a little methane.
            (
                [0.90, 0.84, 0.78],
                [0.82, 0.70, 0.64],
                [0.62, 0.46, 0.46],
                [0.86, 0.74, 0.68],
            )
        } else {
            // Sulphur dioxide.
            (
                [0.92, 0.91, 0.78],
                [0.84, 0.82, 0.58],
                [0.58, 0.66, 0.46],
                [0.86, 0.86, 0.66],
            )
        };
        (self.flat, self.flat2, self.rock, self.band) = (flat, flat2, rock, band);
        // Rubble that the ice ground off its bed, and thin bands of it.
        (self.sand, self.lake) = ([0.42, 0.42, 0.42], [0.36, 0.38, 0.40]);
        self.seams = [[0.40, 0.42, 0.44], [0.24, 0.48, 0.68], [0.86, 0.92, 0.94]];
        self.seam_part = 0.3;
        self.high.1 = 0.0;
        self.low.1 = 0.0;
    }

    /// The colours of steps of fresh lime (`landform/coasts.rs`), for a number of
    /// the world from 0 to 1. Clean lime is white, a little iron makes it honey,
    /// and small living things in warm water make it orange or green.
    pub fn of_lime(&mut self, u: f32) {
        let (flat, flat2, rock, band) = if u < 0.5 {
            (
                [0.88, 0.87, 0.83],
                [0.80, 0.80, 0.77],
                [0.86, 0.84, 0.78],
                [0.72, 0.68, 0.58],
            )
        } else if u < 0.8 {
            (
                [0.86, 0.74, 0.52],
                [0.88, 0.82, 0.68],
                [0.82, 0.66, 0.42],
                [0.90, 0.84, 0.70],
            )
        } else {
            (
                [0.78, 0.82, 0.70],
                [0.86, 0.72, 0.46],
                [0.80, 0.62, 0.36],
                [0.88, 0.88, 0.80],
            )
        };
        (self.flat, self.flat2, self.rock, self.band) = (flat, flat2, rock, band);
        (self.sand, self.lake) = ([0.84, 0.83, 0.78], [0.80, 0.82, 0.78]);
        self.high.1 = 0.0;
        self.low.1 = 0.0;
    }
}

/// The minerals in the layers of the bare ground.
pub struct Minerals {
    /// The sums from the first bed up to each bed: how many beds have a
    /// mineral, and their colours.
    sums: Vec<[f32; 4]>,
}

impl Minerals {
    /// How many beds there are before they repeat.
    const BEDS: usize = 256;

    /// `None` for a zone with no minerals in its layers.
    pub fn new(ground: &GroundPalette, seed: u32) -> Option<Self> {
        if ground.seam_part <= 0.0 {
            return None;
        }
        let mut sums = vec![[0.0f32; 4]];
        let mut k = 0u32;
        while sums.len() <= Self::BEDS {
            let r = |salt: u32| crate::water::rand(seed ^ k.wrapping_mul(7919), 0x5EA3, salt);
            let own = r(1) < ground.seam_part;
            let c = ground.seams[(r(2) * 2.999) as usize];
            // A layer is 1 to 5 beds thick; most are thin.
            for _ in 0..1 + (r(3) * r(3) * 4.99) as usize {
                let mut s = sums[sums.len() - 1];
                if own {
                    s = [s[0] + 1.0, s[1] + c[0], s[2] + c[1], s[3] + c[2]];
                }
                sums.push(s);
            }
            k += 1;
        }
        sums.truncate(Self::BEDS + 1);
        Some(Self { sums })
    }

    /// The sums up to a place in the first turn of the table.
    fn up_to(&self, u: f32) -> [f32; 4] {
        let i = (u as usize).min(Self::BEDS - 1);
        let t = u - i as f32;
        std::array::from_fn(|k| self.sums[i][k] + (self.sums[i + 1][k] - self.sums[i][k]) * t)
    }

    /// The mean mineral over `wide` beds round the place `u` (in beds), and
    /// the part of them that has one. A steep sample of the ground covers more
    /// than one bed: without the mean, the edge of a layer had teeth.
    pub fn at(&self, u: f32, wide: f32) -> (Rgb, f32) {
        let n = Self::BEDS as f32;
        let wide = wide.clamp(0.05, 0.25 * n);
        let from = (u - 0.5 * wide).rem_euclid(n).min(n - 1e-3);
        let to = from + wide;
        let mut s = self.up_to(to.min(n));
        if to > n {
            let more = self.up_to(to - n);
            s = std::array::from_fn(|k| s[k] + more[k]);
        }
        let first = self.up_to(from);
        let d: [f32; 4] = std::array::from_fn(|k| s[k] - first[k]);
        if d[0] <= 1e-4 {
            return ([0.0; 3], 0.0);
        }
        ([d[1] / d[0], d[2] / d[0], d[3] / d[0]], d[0] / wide)
    }
}

/// One family of colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub name: &'static str,
    pub ground: GroundPalette,
    /// The colour of the smog and the sky at the horizon.
    pub haze: Rgb,
    /// The colour of the sky overhead.
    pub sky_top: Rgb,
    /// The weight in a natural zone.
    pub weight: f32,
    /// The weight at `strange` 1 (it grows with `strange`).
    pub strange_weight: f32,
    /// How much `wet` (+1) changes the weight: `weight * (1 + wet_bias * wet)`.
    pub wet_bias: f32,
}

const fn g(flat: Rgb, flat2: Rgb, rock: Rgb, band: Rgb, sand: Rgb, lake: Rgb) -> GroundPalette {
    GroundPalette {
        flat,
        flat2,
        rock,
        band,
        sand,
        lake,
        seams: [[0.0; 3]; 3],
        seam_part: 0.0,
        high: ([0.0; 3], 0.0),
        low: ([0.0; 3], 0.0),
    }
}

/// The same colours, with something on the highest and in the lowest ground.
const fn ends(ground: GroundPalette, high: (Rgb, f32), low: (Rgb, f32)) -> GroundPalette {
    GroundPalette {
        high,
        low,
        ..ground
    }
}

/// The same colours, with minerals in this part of the layers.
const fn seams(ground: GroundPalette, part: f32, seams: [Rgb; 3]) -> GroundPalette {
    GroundPalette {
        seams,
        seam_part: part,
        ..ground
    }
}

/// The families of colours. Entry 0 is the zone of today (the plain
/// recipe). The colours are a first guess [unverified]; Mikey looks at
/// the pictures of the PR.
pub const PALETTES: &[Palette] = &[
    Palette {
        name: "ochre desert",
        ground: g(
            [0.70, 0.56, 0.36],
            [0.78, 0.68, 0.50],
            [0.50, 0.31, 0.20],
            [0.50, 0.42, 0.36],
            [0.82, 0.76, 0.62],
            [0.87, 0.83, 0.72],
        ),
        haze: [0.74, 0.60, 0.42],
        sky_top: [0.55, 0.50, 0.42],
        weight: 3.0,
        strange_weight: 0.0,
        wet_bias: -0.5,
    },
    Palette {
        name: "grey basalt",
        ground: g(
            [0.45, 0.44, 0.40],
            [0.56, 0.54, 0.48],
            [0.27, 0.26, 0.26],
            [0.42, 0.40, 0.38],
            [0.64, 0.61, 0.55],
            [0.72, 0.70, 0.64],
        ),
        haze: [0.62, 0.62, 0.60],
        sky_top: [0.48, 0.50, 0.53],
        weight: 2.0,
        strange_weight: 0.0,
        wet_bias: 0.0,
    },
    Palette {
        name: "red canyon",
        ground: g(
            [0.66, 0.38, 0.24],
            [0.77, 0.53, 0.35],
            [0.52, 0.22, 0.14],
            [0.72, 0.52, 0.40],
            [0.83, 0.67, 0.50],
            [0.87, 0.77, 0.65],
        ),
        haze: [0.78, 0.52, 0.38],
        sky_top: [0.60, 0.45, 0.37],
        weight: 2.0,
        strange_weight: 0.0,
        wet_bias: -0.5,
    },
    Palette {
        name: "green moss",
        ground: g(
            [0.36, 0.45, 0.24],
            [0.49, 0.53, 0.31],
            [0.38, 0.36, 0.30],
            [0.30, 0.34, 0.30],
            [0.66, 0.62, 0.48],
            [0.60, 0.62, 0.50],
        ),
        haze: [0.60, 0.66, 0.56],
        sky_top: [0.48, 0.56, 0.55],
        weight: 1.2,
        strange_weight: 0.0,
        wet_bias: 2.0,
    },
    Palette {
        name: "chalk",
        ground: g(
            [0.80, 0.78, 0.70],
            [0.89, 0.87, 0.79],
            [0.68, 0.66, 0.60],
            [0.56, 0.54, 0.50],
            [0.90, 0.86, 0.76],
            [0.94, 0.92, 0.86],
        ),
        haze: [0.82, 0.80, 0.74],
        sky_top: [0.64, 0.66, 0.67],
        weight: 1.0,
        strange_weight: 0.0,
        wet_bias: -0.3,
    },
    Palette {
        name: "ash plain",
        ground: g(
            [0.25, 0.23, 0.22],
            [0.35, 0.32, 0.30],
            [0.15, 0.14, 0.14],
            [0.44, 0.37, 0.32],
            [0.52, 0.48, 0.42],
            [0.60, 0.56, 0.50],
        ),
        haze: [0.52, 0.45, 0.40],
        sky_top: [0.35, 0.31, 0.31],
        weight: 1.0,
        strange_weight: 0.5,
        wet_bias: 0.0,
    },
    Palette {
        name: "dry grass",
        ground: g(
            [0.66, 0.60, 0.34],
            [0.57, 0.56, 0.30],
            [0.46, 0.38, 0.28],
            [0.55, 0.49, 0.41],
            [0.80, 0.74, 0.58],
            [0.83, 0.79, 0.67],
        ),
        haze: [0.76, 0.70, 0.52],
        sky_top: [0.56, 0.58, 0.55],
        weight: 1.5,
        strange_weight: 0.0,
        wet_bias: 0.5,
    },
    Palette {
        name: "violet",
        ground: seams(
            g(
                [0.46, 0.34, 0.52],
                [0.58, 0.46, 0.60],
                [0.30, 0.20, 0.36],
                [0.62, 0.50, 0.56],
                [0.78, 0.68, 0.76],
                [0.84, 0.78, 0.86],
            ),
            0.4,
            [[0.8, 0.66, 0.84], [0.16, 0.12, 0.18], [0.52, 0.26, 0.5]],
        ),
        haze: [0.66, 0.52, 0.70],
        sky_top: [0.42, 0.34, 0.52],
        weight: 0.25,
        strange_weight: 2.0,
        wet_bias: 0.0,
    },
    Palette {
        name: "teal salt",
        // Salt in the hollows.
        ground: ends(
            seams(
                g(
                    [0.30, 0.52, 0.50],
                    [0.56, 0.70, 0.66],
                    [0.20, 0.34, 0.36],
                    [0.78, 0.82, 0.78],
                    [0.86, 0.90, 0.86],
                    [0.92, 0.94, 0.92],
                ),
                0.35,
                [[0.9, 0.93, 0.9], [0.14, 0.42, 0.46], [0.66, 0.44, 0.3]],
            ),
            ([0.0; 3], 0.0),
            ([0.93, 0.95, 0.92], 0.75),
        ),
        haze: [0.56, 0.72, 0.70],
        sky_top: [0.38, 0.56, 0.58],
        weight: 0.3,
        strange_weight: 2.0,
        wet_bias: 0.5,
    },
    Palette {
        name: "sulphur",
        // White sulphur dioxide frost on the heights, as on Io.
        ground: ends(
            seams(
                g(
                    [0.78, 0.70, 0.26],
                    [0.86, 0.80, 0.44],
                    [0.42, 0.30, 0.18],
                    [0.30, 0.28, 0.24],
                    [0.88, 0.84, 0.60],
                    [0.92, 0.90, 0.74],
                ),
                0.45,
                [[0.74, 0.3, 0.12], [0.92, 0.91, 0.82], [0.13, 0.12, 0.11]],
            ),
            ([0.93, 0.92, 0.84], 0.9),
            ([0.66, 0.38, 0.17], 0.5),
        ),
        haze: [0.80, 0.74, 0.40],
        sky_top: [0.58, 0.56, 0.36],
        weight: 0.35,
        strange_weight: 2.0,
        wet_bias: 0.0,
    },
    // The mineral worlds (2026-12-25, `plan/mineral-worlds.md`): each has the
    // colours of one real kind of chemistry.
    Palette {
        name: "rainbow strata",
        // Sandstone and mudstone: haematite red, goethite yellow, chlorite.
        ground: seams(
            g(
                [0.68, 0.48, 0.34],
                [0.78, 0.64, 0.46],
                [0.56, 0.27, 0.19],
                [0.70, 0.46, 0.32],
                [0.80, 0.68, 0.52],
                [0.86, 0.78, 0.66],
            ),
            0.62,
            [[0.80, 0.62, 0.28], [0.44, 0.52, 0.42], [0.86, 0.78, 0.68]],
        ),
        haze: [0.78, 0.62, 0.48],
        sky_top: [0.56, 0.52, 0.48],
        weight: 1.0,
        strange_weight: 0.6,
        wet_bias: 0.0,
    },
    Palette {
        name: "salt pan",
        // A sea that dried: rock salt, potash salt and grey clay.
        // The last water left the whitest salt in the hollows.
        ground: ends(
            seams(
                g(
                    [0.86, 0.80, 0.74],
                    [0.86, 0.71, 0.67],
                    [0.66, 0.46, 0.40],
                    [0.82, 0.74, 0.70],
                    [0.92, 0.88, 0.84],
                    [0.96, 0.94, 0.92],
                ),
                0.55,
                [[0.94, 0.92, 0.89], [0.78, 0.40, 0.27], [0.50, 0.53, 0.50]],
            ),
            ([0.0; 3], 0.0),
            ([0.95, 0.94, 0.92], 0.9),
        ),
        haze: [0.86, 0.74, 0.70],
        sky_top: [0.64, 0.62, 0.66],
        weight: 0.7,
        strange_weight: 1.0,
        wet_bias: -0.6,
    },
    Palette {
        name: "copper",
        // The weathered top of a copper ore: malachite, azurite and an
        // iron cap.
        // The iron cap lies on top; copper salts dry in the hollows.
        ground: ends(
            seams(
                g(
                    [0.52, 0.54, 0.38],
                    [0.62, 0.55, 0.38],
                    [0.44, 0.27, 0.17],
                    [0.34, 0.50, 0.42],
                    [0.66, 0.70, 0.58],
                    [0.60, 0.76, 0.70],
                ),
                0.5,
                [[0.14, 0.50, 0.37], [0.14, 0.30, 0.58], [0.34, 0.66, 0.64]],
            ),
            ([0.55, 0.31, 0.17], 0.6),
            ([0.42, 0.68, 0.62], 0.55),
        ),
        haze: [0.60, 0.68, 0.58],
        sky_top: [0.42, 0.54, 0.54],
        weight: 0.4,
        strange_weight: 1.6,
        wet_bias: 0.3,
    },
    Palette {
        name: "olivine",
        // Rock of the mantle: olivine sand, dark serpentine, white
        // magnesite and black chromite.
        // The rain washes the heavy black sand into the hollows.
        ground: ends(
            seams(
                g(
                    [0.50, 0.54, 0.26],
                    [0.62, 0.64, 0.38],
                    [0.20, 0.29, 0.21],
                    [0.36, 0.44, 0.30],
                    [0.66, 0.70, 0.44],
                    [0.76, 0.79, 0.62],
                ),
                0.4,
                [[0.86, 0.87, 0.80], [0.10, 0.11, 0.10], [0.44, 0.60, 0.34]],
            ),
            ([0.0; 3], 0.0),
            ([0.20, 0.21, 0.19], 0.55),
        ),
        haze: [0.68, 0.70, 0.50],
        sky_top: [0.50, 0.56, 0.48],
        weight: 0.4,
        strange_weight: 1.6,
        wet_bias: 0.2,
    },
    Palette {
        name: "graphite",
        // A carbon planet: graphite, silicon carbide and pale seams with
        // diamond, under an air of brown tar smoke.
        // Metal frost on the heights, as on Venus, and tar in the hollows.
        ground: ends(
            seams(
                g(
                    [0.27, 0.27, 0.30],
                    [0.36, 0.35, 0.37],
                    [0.13, 0.13, 0.16],
                    [0.24, 0.27, 0.32],
                    [0.46, 0.44, 0.43],
                    [0.54, 0.52, 0.52],
                ),
                0.38,
                [[0.22, 0.42, 0.44], [0.76, 0.81, 0.86], [0.30, 0.22, 0.16]],
            ),
            ([0.62, 0.64, 0.68], 0.65),
            ([0.11, 0.09, 0.08], 0.7),
        ),
        haze: [0.52, 0.45, 0.38],
        sky_top: [0.34, 0.30, 0.30],
        weight: 0.3,
        strange_weight: 1.6,
        wet_bias: 0.0,
    },
];

/// The seeded looks of one zone.
#[derive(Clone, Debug, PartialEq)]
pub struct LookParams {
    /// The index of the family in `PALETTES`.
    pub palette: usize,
    /// The mineral that the seed invented for this world, if it did.
    pub mineral: Option<crate::chemistry::Chemistry>,
    /// The ground colours, after the tint of the zone.
    pub ground: GroundPalette,
    /// The colour of the smog and the horizon.
    pub haze: Rgb,
    /// The colour of the sky overhead.
    pub sky_top: Rgb,
    /// Multiplies the smog density of `BfAtmosphere` (1: the export).
    pub fog_scale: f32,
    /// Multiplies it again: a world whose land has a shape of its own
    /// (`landform.rs`) has clear air ([`CLEAR_AIR`]).
    pub clear: f32,
    /// Added to the sun elevation of `BfAtmosphere`, in degrees.
    pub sun_shift_deg: f32,
}

impl Default for LookParams {
    fn default() -> Self {
        let p = &PALETTES[0];
        Self {
            palette: 0,
            mineral: None,
            ground: p.ground,
            haze: p.haze,
            sky_top: p.sky_top,
            fog_scale: 1.0,
            clear: 1.0,
            sun_shift_deg: 0.0,
        }
    }
}

impl LookParams {
    /// The name of the palette, for the report and the dev menu.
    pub fn palette_name(&self) -> &'static str {
        PALETTES[self.palette.min(PALETTES.len() - 1)].name
    }

    /// True if the looks are the looks of today (the plain recipe).
    pub fn is_plain(&self) -> bool {
        *self == LookParams::default()
    }
}

/// The seeded values of the looks. `smog` moves the thickness of the air.
/// The tint knobs are the own small shift of each zone inside its family.
pub const KNOBS: &[Knob] = &[
    Knob {
        name: "looks.fog_scale",
        lo: 0.8,
        hi: 1.8,
        dial: Dial::Smog,
        dial_part: 1.0,
        wobble: 0.2,
    },
    Knob {
        name: "looks.sun_shift_deg",
        lo: -18.0,
        hi: 14.0,
        dial: Dial::Smog,
        dial_part: 0.0,
        wobble: 1.0,
    },
    Knob {
        name: "looks.warmth",
        lo: -1.0,
        hi: 1.0,
        dial: Dial::Strange,
        dial_part: 0.0,
        wobble: 1.0,
    },
    Knob {
        name: "looks.brightness",
        lo: 0.9,
        hi: 1.1,
        dial: Dial::Cover,
        dial_part: 0.0,
        wobble: 1.0,
    },
];

/// The weights of the palettes for these dials.
pub fn palette_weights(dials: &Dials) -> Vec<f32> {
    let strange = dials.get(Dial::Strange).clamp(0.0, 1.0);
    let wet = dials.get(Dial::Wet);
    PALETTES
        .iter()
        .map(|p| {
            let natural = biased_weight(p.weight, p.wet_bias, wet) * (1.0 - 0.7 * strange);
            natural + p.strange_weight * strange
        })
        .collect()
}

fn tint(c: Rgb, warmth: f32, brightness: f32) -> Rgb {
    let w = 0.05 * warmth;
    [
        (c[0] * (1.0 + w) * brightness).clamp(0.0, 1.0),
        (c[1] * brightness).clamp(0.0, 1.0),
        (c[2] * (1.0 - w) * brightness).clamp(0.0, 1.0),
    ]
}

/// Makes the looks of a zone from the base, the dials and the draws.
/// With plain dials it gives `base` back.
pub fn seeded(base: &LookParams, dials: &Dials, draw: &Draw) -> LookParams {
    if dials.wobble == 0.0 && dials.values.iter().all(|v| *v == 0.0) {
        return base.clone();
    }
    let v = |i: usize, b: f32| value(&KNOBS[i], b, dials, draw);
    let index = draw.pick("looks.palette", &palette_weights(dials));
    let p = &PALETTES[index];
    let mineral = crate::chemistry::Chemistry::invent(p.name, draw);
    let (ground, haze, sky_top) = match &mineral {
        Some(own) => own.colours(p, draw),
        None => (p.ground, p.haze, p.sky_top),
    };
    let warmth = v(2, 0.0);
    let brightness = v(3, 1.0);
    let t = |c: Rgb| tint(c, warmth, brightness);
    // Thick smog makes the sky overhead darker.
    let dark = 1.0 - 0.15 * dials.get(Dial::Smog).max(0.0);
    let sky_top = [sky_top[0] * dark, sky_top[1] * dark, sky_top[2] * dark];
    LookParams {
        palette: index,
        mineral,
        ground: GroundPalette {
            flat: t(ground.flat),
            flat2: t(ground.flat2),
            rock: t(ground.rock),
            band: t(ground.band),
            sand: t(ground.sand),
            lake: t(ground.lake),
            seams: ground.seams.map(t),
            seam_part: ground.seam_part,
            high: (t(ground.high.0), ground.high.1),
            low: (t(ground.low.0), ground.low.1),
        },
        haze: t(haze),
        sky_top: t(sky_top),
        fog_scale: v(0, base.fog_scale),
        clear: base.clear,
        sun_shift_deg: v(1, base.sun_shift_deg),
    }
}

/// The part of the smog that a world with its own landform has. At the full smog
/// a cliff 400 m away did not show.
pub const CLEAR_AIR: f32 = 0.48;

/// Repairs the rules between the looks.
///
/// 1. A low sun in thick smog makes the zone too dark to read: the sun
///    goes at most 10 degrees down when the fog is above 1.4 times.
pub fn fix(params: &mut LookParams) {
    if params.fog_scale > 1.4 {
        params.sun_shift_deg = params.sun_shift_deg.max(-10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_dials_give_the_base() {
        let base = LookParams::default();
        assert_eq!(seeded(&base, &Dials::plain(), &Draw::new(1, 0)), base);
        assert!(base.is_plain());
        assert_eq!(base.palette_name(), "ochre desert");
    }

    #[test]
    fn a_wide_look_at_the_minerals_gives_their_mean() {
        let p = PALETTES.iter().find(|p| p.name == "copper").unwrap();
        let m = Minerals::new(&p.ground, 5).unwrap();
        assert!(Minerals::new(&PALETTES[0].ground, 5).is_none());
        let mut parts = Vec::new();
        for i in 0..2560 {
            let u = i as f32 * 0.1;
            let (c, part) = m.at(u, 0.05);
            assert!((0.0..=1.001).contains(&part));
            assert!(part == 0.0 || c.iter().all(|v| (0.0..=1.0).contains(v)));
            // It repeats, also below zero.
            assert!((m.at(u - 256.0, 0.05).1 - part).abs() < 0.02);
            parts.push(part);
        }
        let mean = parts.iter().sum::<f32>() / parts.len() as f32;
        assert!((0.25..0.8).contains(&mean), "{mean}");
        let (_, wide) = m.at(40.0, 64.0);
        assert!((0.1..0.95).contains(&wide));
    }

    #[test]
    fn natural_zones_never_get_strange_palettes() {
        let mut d = Dials::plain();
        d.wobble = 1.0;
        d.set(Dial::Wet, 0.3);
        for seed in 0..2000u32 {
            let l = seeded(&LookParams::default(), &d, &Draw::new(seed, 0));
            assert!(PALETTES[l.palette].weight > 0.0, "{}", l.palette_name());
        }
    }

    #[test]
    fn all_palettes_can_show_and_wet_likes_green() {
        let mut seen = vec![0u32; PALETTES.len()];
        let green = PALETTES
            .iter()
            .position(|p| p.name == "green moss")
            .unwrap();
        let mut green_dry = 0;
        let mut green_wet = 0;
        for seed in 0..4000u32 {
            for (wet, strange) in [(-0.8, 0.0), (0.8, 0.0), (0.0, 1.0)] {
                let mut d = Dials::plain();
                d.wobble = 1.0;
                d.set(Dial::Wet, wet);
                d.set(Dial::Strange, strange);
                let l = seeded(&LookParams::default(), &d, &Draw::new(seed, 0));
                seen[l.palette] += 1;
                if l.palette == green && strange == 0.0 {
                    if wet > 0.0 {
                        green_wet += 1;
                    } else {
                        green_dry += 1;
                    }
                }
            }
        }
        assert!(seen.iter().all(|c| *c > 0), "{seen:?}");
        assert!(green_wet > 3 * green_dry, "{green_dry} {green_wet}");
    }

    #[test]
    fn colours_and_values_stay_in_range() {
        for seed in 0..2000u32 {
            let r = crate::recipe::ZoneRecipe::seeded(seed, 0, 0, &crate::recipe::Base::default());
            let l = &r.looks;
            let g = &l.ground;
            assert!((0.0..=1.0).contains(&g.seam_part));
            assert!(g.seams.iter().flatten().all(|x| (0.0..=1.0).contains(x)));
            for c in [
                g.flat, g.flat2, g.rock, g.band, g.sand, g.lake, l.haze, l.sky_top,
            ] {
                assert!(c.iter().all(|x| (0.0..=1.0).contains(x)));
            }
            assert!((0.8..=1.8).contains(&l.fog_scale));
            assert!((-18.0..=14.0).contains(&l.sun_shift_deg));
            if l.fog_scale > 1.4 {
                assert!(l.sun_shift_deg >= -10.0);
            }
        }
    }
}

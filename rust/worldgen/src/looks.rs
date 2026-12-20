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
//! makes green families more likely. `strange` opens the odd families.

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
        ground: g(
            [0.46, 0.34, 0.52],
            [0.58, 0.46, 0.60],
            [0.30, 0.20, 0.36],
            [0.62, 0.50, 0.56],
            [0.78, 0.68, 0.76],
            [0.84, 0.78, 0.86],
        ),
        haze: [0.66, 0.52, 0.70],
        sky_top: [0.42, 0.34, 0.52],
        weight: 0.0,
        strange_weight: 2.0,
        wet_bias: 0.0,
    },
    Palette {
        name: "teal salt",
        ground: g(
            [0.30, 0.52, 0.50],
            [0.56, 0.70, 0.66],
            [0.20, 0.34, 0.36],
            [0.78, 0.82, 0.78],
            [0.86, 0.90, 0.86],
            [0.92, 0.94, 0.92],
        ),
        haze: [0.56, 0.72, 0.70],
        sky_top: [0.38, 0.56, 0.58],
        weight: 0.0,
        strange_weight: 2.0,
        wet_bias: 0.5,
    },
    Palette {
        name: "sulphur",
        ground: g(
            [0.78, 0.70, 0.26],
            [0.86, 0.80, 0.44],
            [0.42, 0.30, 0.18],
            [0.30, 0.28, 0.24],
            [0.88, 0.84, 0.60],
            [0.92, 0.90, 0.74],
        ),
        haze: [0.80, 0.74, 0.40],
        sky_top: [0.58, 0.56, 0.36],
        weight: 0.0,
        strange_weight: 2.0,
        wet_bias: 0.0,
    },
];

/// The seeded looks of one zone.
#[derive(Clone, Debug, PartialEq)]
pub struct LookParams {
    /// The index of the family in `PALETTES`.
    pub palette: usize,
    /// The ground colours, after the tint of the zone.
    pub ground: GroundPalette,
    /// The colour of the smog and the horizon.
    pub haze: Rgb,
    /// The colour of the sky overhead.
    pub sky_top: Rgb,
    /// Multiplies the smog density of `BfAtmosphere` (1: the export).
    pub fog_scale: f32,
    /// Added to the sun elevation of `BfAtmosphere`, in degrees.
    pub sun_shift_deg: f32,
}

impl Default for LookParams {
    fn default() -> Self {
        let p = &PALETTES[0];
        Self {
            palette: 0,
            ground: p.ground,
            haze: p.haze,
            sky_top: p.sky_top,
            fog_scale: 1.0,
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
    let warmth = v(2, 0.0);
    let brightness = v(3, 1.0);
    let t = |c: Rgb| tint(c, warmth, brightness);
    // Thick smog makes the sky overhead darker.
    let dark = 1.0 - 0.15 * dials.get(Dial::Smog).max(0.0);
    let sky_top = [
        p.sky_top[0] * dark,
        p.sky_top[1] * dark,
        p.sky_top[2] * dark,
    ];
    LookParams {
        palette: index,
        ground: GroundPalette {
            flat: t(p.ground.flat),
            flat2: t(p.ground.flat2),
            rock: t(p.ground.rock),
            band: t(p.ground.band),
            sand: t(p.ground.sand),
            lake: t(p.ground.lake),
        },
        haze: t(p.haze),
        sky_top: t(sky_top),
        fog_scale: v(0, base.fog_scale),
        sun_shift_deg: v(1, base.sun_shift_deg),
    }
}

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

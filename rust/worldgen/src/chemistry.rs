//! Invents the mineral of a world (`plan/mineral-worlds.md`).
//!
//! Mikey (2026-12-25): "Invent minerals too". The seed takes a metal and what
//! it is bound to, and the rest follows from these two as in nature:
//!
//! - The metal gives the colour. An ion of copper is blue or green, cobalt is
//!   pink, nickel is green; sodium and calcium have no colour.
//! - The partner (chloride, sulphate, sulphide and so on) gives the shape of
//!   the crystals, how dark they are, and if the mineral goes into water.
//! - The place where the mineral grew (a dry sea, a volcano, an ore) gives the
//!   rock round it, the partners that can be there, and the water.
//!
//! The place is the family of ground colours that `looks.rs` chose. So the
//! rock forms, the dunes and the terraces of the family still fit.

use crate::cave_water::{CaveLook, CaveTable};
use crate::caves::{Habit, MineralCrystal};
use crate::looks::{GroundPalette, Palette, Rgb};
use crate::mineral_water::MineralWater;
use crate::recipe::Draw;
use crate::water::Look;

/// A metal and its colours (sRGB): in a pale salt, in a dark oxide, in a
/// sulphide, and in water.
struct Metal {
    name: &'static str,
    salt: Rgb,
    oxide: Rgb,
    sulphide: Rgb,
    water: Rgb,
    /// How common it is, next to the others.
    common: f32,
    /// It glows by itself in the light of the smog.
    glows: bool,
}

const fn metal(
    name: &'static str,
    common: f32,
    salt: Rgb,
    oxide: Rgb,
    sulphide: Rgb,
    water: Rgb,
) -> Metal {
    Metal {
        name,
        salt,
        oxide,
        sulphide,
        water,
        common,
        glows: false,
    }
}

const METALS: &[Metal] = &[
    metal(
        "calcium",
        0.7,
        [0.92, 0.88, 0.80],
        [0.88, 0.86, 0.82],
        [0.80, 0.76, 0.68],
        [0.16, 0.46, 0.48],
    ),
    metal(
        "potassium",
        0.6,
        [0.90, 0.62, 0.52],
        [0.86, 0.80, 0.74],
        [0.70, 0.52, 0.30],
        [0.20, 0.42, 0.44],
    ),
    metal(
        "copper",
        0.7,
        [0.16, 0.60, 0.56],
        [0.36, 0.14, 0.10],
        [0.34, 0.26, 0.42],
        [0.05, 0.34, 0.60],
    ),
    metal(
        "nickel",
        1.0,
        [0.42, 0.72, 0.38],
        [0.22, 0.36, 0.20],
        [0.66, 0.58, 0.34],
        [0.10, 0.46, 0.26],
    ),
    metal(
        "cobalt",
        1.0,
        [0.80, 0.34, 0.52],
        [0.14, 0.20, 0.46],
        [0.56, 0.48, 0.50],
        [0.58, 0.18, 0.36],
    ),
    metal(
        "manganese",
        1.0,
        [0.86, 0.52, 0.54],
        [0.16, 0.13, 0.14],
        [0.30, 0.38, 0.28],
        [0.66, 0.42, 0.46],
    ),
    metal(
        "chromium",
        0.9,
        [0.24, 0.50, 0.36],
        [0.16, 0.36, 0.22],
        [0.22, 0.20, 0.22],
        [0.08, 0.34, 0.28],
    ),
    // Chrome with much oxygen, as in crocoite.
    metal(
        "chromate",
        0.6,
        [0.90, 0.44, 0.14],
        [0.66, 0.20, 0.10],
        [0.52, 0.26, 0.12],
        [0.76, 0.48, 0.08],
    ),
    metal(
        "vanadium",
        1.0,
        [0.24, 0.50, 0.78],
        [0.60, 0.22, 0.10],
        [0.24, 0.30, 0.34],
        [0.08, 0.32, 0.62],
    ),
    metal(
        "titanium",
        0.8,
        [0.52, 0.38, 0.72],
        [0.40, 0.20, 0.16],
        [0.30, 0.26, 0.36],
        [0.34, 0.20, 0.52],
    ),
    metal(
        "iron",
        0.8,
        [0.70, 0.74, 0.46],
        [0.52, 0.18, 0.11],
        [0.72, 0.60, 0.30],
        [0.56, 0.34, 0.10],
    ),
    // Arsenic, antimony and their kin: bright sulphides.
    metal(
        "arsenic",
        0.6,
        [0.86, 0.84, 0.70],
        [0.80, 0.76, 0.62],
        [0.88, 0.46, 0.10],
        [0.56, 0.58, 0.20],
    ),
    metal(
        "mercury",
        0.5,
        [0.84, 0.70, 0.46],
        [0.70, 0.24, 0.12],
        [0.68, 0.10, 0.12],
        [0.34, 0.42, 0.44],
    ),
    metal(
        "neodymium",
        0.7,
        [0.74, 0.62, 0.82],
        [0.52, 0.48, 0.68],
        [0.40, 0.34, 0.44],
        [0.48, 0.38, 0.62],
    ),
    Metal {
        glows: true,
        ..metal(
            "uranium",
            0.5,
            [0.80, 0.84, 0.24],
            [0.17, 0.16, 0.13],
            [0.28, 0.27, 0.22],
            [0.56, 0.68, 0.14],
        )
    },
];

/// What the metal is bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Partner {
    Chloride,
    Fluoride,
    Sulphate,
    Carbonate,
    Phosphate,
    Silicate,
    Oxide,
    Sulphide,
}

impl Partner {
    fn name(self) -> &'static str {
        match self {
            Partner::Chloride => "chloride",
            Partner::Fluoride => "fluoride",
            Partner::Sulphate => "sulphate",
            Partner::Carbonate => "carbonate",
            Partner::Phosphate => "phosphate",
            Partner::Silicate => "silicate",
            Partner::Oxide => "oxide",
            Partner::Sulphide => "sulphide",
        }
    }

    /// How much of the mineral goes into water, 0 to 1.
    fn dissolves(self) -> f32 {
        match self {
            Partner::Chloride => 1.0,
            Partner::Sulphate => 0.85,
            // Not itself: the acid that it makes takes the metal along.
            Partner::Sulphide => 0.55,
            Partner::Carbonate => 0.4,
            Partner::Phosphate => 0.2,
            Partner::Fluoride => 0.15,
            Partner::Silicate | Partner::Oxide => 0.08,
        }
    }

    fn colour(self, m: &Metal) -> Rgb {
        match self {
            // The pale ones.
            Partner::Chloride => mix(m.salt, WHITE, 0.10),
            Partner::Fluoride => mix(m.salt, WHITE, 0.18),
            Partner::Sulphate => mix(m.salt, WHITE, 0.14),
            Partner::Carbonate => m.salt,
            Partner::Phosphate => m.salt.map(|v| v * 0.95),
            // Glassy and deep.
            Partner::Silicate => m.salt.map(|v| v * v.sqrt()),
            Partner::Oxide => m.oxide,
            Partner::Sulphide => m.sulphide,
        }
    }

    /// The shapes that its crystals grow in, with how often: the first
    /// ones follow from how the atoms stack.
    fn habits(self) -> &'static [(Habit, f32)] {
        match self {
            Partner::Chloride => &[(Habit::CUBE, 1.0), (Habit::OCTAHEDRON, 0.4)],
            Partner::Fluoride => &[(Habit::CUBE, 0.6), (Habit::OCTAHEDRON, 0.8)],
            Partner::Sulphate => &[
                (Habit::PRISM, 0.6),
                (Habit::TABLET, 0.9),
                (Habit::PYRAMIDS, 0.3),
            ],
            Partner::Carbonate => &[
                (Habit::DOG_TOOTH, 1.0),
                (Habit::RHOMB, 0.8),
                (Habit::NEEDLE, 0.4),
            ],
            Partner::Phosphate => &[
                (Habit::STUB, 0.8),
                (Habit::NEEDLE, 0.6),
                (Habit::TABLET, 0.4),
            ],
            Partner::Silicate => &[
                (Habit::PRISM, 0.6),
                (Habit::THREE_SIDES, 0.7),
                (Habit::SQUARE_PRISM, 0.6),
                (Habit::STUB, 0.4),
            ],
            Partner::Oxide => &[
                (Habit::OCTAHEDRON, 0.7),
                (Habit::SQUARE_PRISM, 0.7),
                (Habit::RHOMB, 0.5),
            ],
            Partner::Sulphide => &[
                (Habit::CUBE, 0.7),
                (Habit::NEEDLE, 0.6),
                (Habit::OCTAHEDRON, 0.5),
            ],
        }
    }
}

/// Where minerals grow.
struct Place {
    /// The family of ground colours in `looks.rs`.
    family: &'static str,
    /// What the metal can be bound to there, and how often.
    partners: &'static [(Partner, f32)],
    /// The rock round the mineral: soft ground, and the steep rock. Two of
    /// each: a world is between them.
    soil: [Rgb; 2],
    rock: [Rgb; 2],
    /// The part of the ground that is dust of the mineral: least and most.
    dust: (f32, f32),
    /// The look of the water that has none of the mineral.
    other: Look,
}

const PLACES: &[Place] = &[
    // A sea that dried.
    Place {
        family: "salt pan",
        partners: &[
            (Partner::Chloride, 1.0),
            (Partner::Sulphate, 0.8),
            (Partner::Carbonate, 0.3),
        ],
        soil: [[0.86, 0.80, 0.72], [0.74, 0.66, 0.58]],
        rock: [[0.60, 0.48, 0.42], [0.50, 0.48, 0.46]],
        dust: (0.25, 0.6),
        other: Look::MilkyAlkaline,
    },
    Place {
        family: "teal salt",
        partners: &[
            (Partner::Chloride, 0.7),
            (Partner::Sulphate, 0.7),
            (Partner::Carbonate, 0.8),
        ],
        soil: [[0.66, 0.72, 0.68], [0.60, 0.60, 0.62]],
        rock: [[0.24, 0.34, 0.36], [0.32, 0.30, 0.38]],
        dust: (0.3, 0.65),
        other: Look::MilkyAlkaline,
    },
    // The vents of a volcano.
    Place {
        family: "sulphur",
        partners: &[
            (Partner::Sulphide, 1.0),
            (Partner::Sulphate, 0.6),
            (Partner::Chloride, 0.5),
        ],
        soil: [[0.56, 0.48, 0.36], [0.40, 0.36, 0.34]],
        rock: [[0.24, 0.20, 0.18], [0.36, 0.26, 0.20]],
        dust: (0.35, 0.7),
        other: Look::AcidYellow,
    },
    // The weathered top of an ore.
    Place {
        family: "copper",
        partners: &[
            (Partner::Carbonate, 1.0),
            (Partner::Sulphate, 0.5),
            (Partner::Phosphate, 0.8),
            (Partner::Oxide, 0.4),
        ],
        soil: [[0.62, 0.50, 0.36], [0.56, 0.52, 0.44]],
        rock: [[0.44, 0.27, 0.17], [0.36, 0.30, 0.26]],
        dust: (0.2, 0.5),
        other: Look::RustOrange,
    },
    // Rock of the mantle, with springs.
    Place {
        family: "olivine",
        partners: &[
            (Partner::Silicate, 1.0),
            (Partner::Carbonate, 0.5),
            (Partner::Oxide, 0.4),
        ],
        soil: [[0.50, 0.50, 0.34], [0.46, 0.44, 0.40]],
        rock: [[0.20, 0.27, 0.22], [0.22, 0.22, 0.24]],
        dust: (0.25, 0.6),
        other: Look::ClearSpring,
    },
    // Coarse granite that cooled slowly.
    Place {
        family: "violet",
        partners: &[
            (Partner::Silicate, 1.0),
            (Partner::Fluoride, 0.9),
            (Partner::Phosphate, 0.5),
        ],
        soil: [[0.70, 0.60, 0.56], [0.62, 0.60, 0.60]],
        rock: [[0.42, 0.34, 0.34], [0.34, 0.33, 0.37]],
        dust: (0.2, 0.55),
        other: Look::ClearSpring,
    },
    // Old river sand and mud.
    Place {
        family: "rainbow strata",
        partners: &[
            (Partner::Oxide, 1.0),
            (Partner::Phosphate, 0.6),
            (Partner::Carbonate, 0.5),
            (Partner::Silicate, 0.4),
        ],
        soil: [[0.72, 0.54, 0.40], [0.74, 0.66, 0.50]],
        rock: [[0.54, 0.30, 0.22], [0.46, 0.40, 0.34]],
        dust: (0.15, 0.45),
        other: Look::SiltyBrown,
    },
    // A planet with much carbon.
    Place {
        family: "graphite",
        partners: &[(Partner::Sulphide, 0.8), (Partner::Silicate, 0.7)],
        soil: [[0.30, 0.29, 0.31], [0.34, 0.30, 0.27]],
        rock: [[0.13, 0.13, 0.16], [0.17, 0.14, 0.13]],
        dust: (0.1, 0.35),
        other: Look::DarkOil,
    },
];

const WHITE: Rgb = [0.95, 0.94, 0.91];

/// The part of the mineral worlds whose mineral is invented. The others keep
/// the values that were written by hand.
const INVENTED: f32 = 0.75;
/// The draw that decides it. With this name the four mineral worlds that Mikey
/// knows (seeded 8, 48, 66 and 139) keep theirs.
const INVENT_DRAW: &str = "mineral.invented68";

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn bright(c: Rgb) -> f32 {
    0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2]
}

/// The mineral of one world: what it is, and all that follows from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chemistry {
    metal: u8,
    partner: Partner,
    /// The metal of the second mineral in the layers.
    second: u8,
    crystal: MineralCrystal,
    water: MineralWater,
    cave: CaveTable,
    terrace: Look,
    /// The light that the crystals have of their own, at least.
    pub glow: f32,
}

fn bytes(c: Rgb) -> [u8; 3] {
    c.map(|v| (v * 255.0).round() as u8)
}

/// The colour of light and not of paint: what a crystal mesh wants.
fn linear(c: Rgb) -> Rgb {
    c.map(|v| crate::detmath::pow(v.clamp(0.0, 1.0), 2.2))
}

impl Chemistry {
    /// The mineral of a world whose ground colours are of `family`, or `None`
    /// if the world keeps the mineral of that family.
    pub fn invent(family: &str, draw: &Draw) -> Option<Self> {
        let place = PLACES.iter().find(|p| p.family == family)?;
        if draw.unit(INVENT_DRAW) >= INVENTED {
            return None;
        }
        let partners: Vec<f32> = place.partners.iter().map(|p| p.1).collect();
        let partner = place.partners[draw.pick("mineral.partner", &partners)].0;
        let common: Vec<f32> = METALS.iter().map(|m| m.common).collect();
        let first = draw.pick("mineral.metal", &common);
        let mut rest = common;
        rest[first] = 0.0;
        let second = draw.pick("mineral.second", &rest);
        let (m, n) = (&METALS[first], &METALS[second]);

        let own = partner.colour(m);
        let habits = partner.habits();
        let some: Vec<f32> = habits.iter().map(|h| h.1).collect();
        let habit = habits[draw.pick("mineral.habit", &some)].0;
        // The crystals are clear in parts, with a little of the other metal.
        let deep = mix(own, own.map(|v| v * 0.7), 0.6);
        let crystal = MineralCrystal {
            habit,
            colours: [
                linear(own).map(|v| v.clamp(0.02, 0.8)),
                linear(mix(deep, partner.colour(n), 0.25)).map(|v| v.clamp(0.02, 0.8)),
            ],
        };

        let part = partner.dissolves();
        let clear = Look::Solution(bytes(m.water));
        // Fine grains of the mineral hang in the still water.
        let cloudy = Look::Cloud(bytes(mix(m.water, mix(own, WHITE, 0.35), 0.55)));
        let pure = 0.25 + 0.5 * (1.0 - part);
        let water = MineralWater {
            still: [
                (cloudy, 0.35 * part + 0.05),
                (clear, part),
                (place.other, pure),
            ],
            river: [
                (clear, 0.8 * part),
                (place.other, pure),
                (Look::ClearSpring, 0.35),
            ],
        };
        let mut cave = CaveLook::table(None, &CAVE_REST);
        cave[12] = (CaveLook::Solution(bytes(m.water)), 2.5 * part);
        Some(Self {
            metal: first as u8,
            partner,
            second: second as u8,
            crystal,
            water,
            cave,
            terrace: if part > 0.3 { clear } else { Look::CraterBlue },
            glow: if m.glows { 0.7 } else { 0.0 },
        })
    }

    /// The name, for the report and the dev menu: "cobalt sulphate".
    pub fn name(&self) -> String {
        format!(
            "{} {}",
            METALS[self.metal as usize].name,
            self.partner.name()
        )
    }

    pub fn crystal(&self) -> MineralCrystal {
        self.crystal
    }

    pub fn water(&self) -> MineralWater {
        self.water
    }

    pub fn cave_water(&self) -> CaveTable {
        self.cave
    }

    /// How much of the chimneys and of the blades the world has. Chimneys grow
    /// where a mineral falls out of water, and blades where it goes into the
    /// air and comes back, as salt and sulphur do.
    pub(crate) fn rock_forms(&self) -> [f32; 2] {
        match self.partner {
            Partner::Chloride => [0.8, 1.2],
            Partner::Sulphate => [1.2, 0.8],
            Partner::Carbonate => [1.6, 0.0],
            Partner::Sulphide => [1.0, 0.5],
            Partner::Silicate | Partner::Phosphate => [0.5, 0.0],
            Partner::Fluoride | Partner::Oxide => [0.0, 0.0],
        }
    }

    /// The water of the terraces of hot springs.
    pub fn terrace(&self) -> Look {
        self.terrace
    }

    /// The ground, the haze and the sky of the world, from the ones of its
    /// family.
    pub fn colours(&self, family: &Palette, draw: &Draw) -> (GroundPalette, Rgb, Rgb) {
        let place = PLACES
            .iter()
            .find(|p| p.family == family.name)
            .unwrap_or(&PLACES[0]);
        let (m, n) = (&METALS[self.metal as usize], &METALS[self.second as usize]);
        let own = self.partner.colour(m);
        let two = self.partner.colour(n);
        let soil = mix(place.soil[0], place.soil[1], draw.unit("mineral.soil"));
        let rock = mix(place.rock[0], place.rock[1], draw.unit("mineral.rock"));
        let dust = place.dust.0 + (place.dust.1 - place.dust.0) * draw.unit("mineral.dust");
        // Dust is paler than the crystal that it came from.
        let fine = mix(own, WHITE, 0.12);
        let flat = mix(soil, fine, dust);
        let flat2 = mix(mix(soil, WHITE, 0.25), mix(fine, two, 0.25), 0.75 * dust);
        let f = &family.ground;
        // What dries in the hollows is the mineral, if it goes into water, and
        // on the heights lies rust, frost or nothing, as in the family.
        let salt = mix(own, WHITE, 0.45);
        let part = self.partner.dissolves();
        let ground = GroundPalette {
            flat,
            flat2,
            rock: mix(rock, own.map(|v| v * 0.6), 0.18),
            band: mix(mix(rock, soil, 0.45), two, 0.22),
            sand: mix(flat2, WHITE, 0.3),
            lake: mix(flat2, salt, 0.35 + 0.5 * part),
            // The mineral, the second one, and what is between them: pale
            // quartz, or a dark oxide.
            seams: [
                own,
                two,
                if draw.unit("mineral.gangue") < 0.5 {
                    mix(WHITE, soil, 0.2)
                } else {
                    mix(n.oxide, rock, 0.3)
                },
            ],
            seam_part: (f.seam_part + 0.24 * (draw.unit("mineral.seams") - 0.4)).clamp(0.3, 0.68),
            high: f.high,
            low: (salt, (0.9 * part).max(0.25 * f.low.1)),
        };
        // The air has the dust of the ground in it.
        let haze = mix(family.haze, mix(flat, WHITE, 0.3), 0.6);
        let level = bright(family.sky_top) / bright(family.haze).max(0.05);
        let sky = mix(family.sky_top, haze.map(|v| v * level), 0.55);
        (ground, haze, sky)
    }
}

/// The other water in the caves of an invented world, as in
/// `mineral_cave_water`: clear, turquoise, milky, rust and so on.
const CAVE_REST: [f32; 12] = [0.9, 0.3, 0.4, 0.2, 0.1, 0.0, 0.0, 0.15, 0.15, 0.0, 0.0, 0.0];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks::PALETTES;

    fn all() -> impl Iterator<Item = (&'static Palette, Chemistry, Draw)> {
        PALETTES
            .iter()
            .filter(|p| p.ground.seam_part > 0.0)
            .flat_map(|p| (0..400).map(move |s| (p, Draw::new(s * 7919 + 13, 0))))
            .filter_map(|(p, d)| Chemistry::invent(p.name, &d).map(|c| (p, c, d)))
    }

    #[test]
    fn each_mineral_family_can_invent_and_no_other() {
        for p in PALETTES {
            let any = (0..50).any(|s| Chemistry::invent(p.name, &Draw::new(s, 0)).is_some());
            assert_eq!(any, p.ground.seam_part > 0.0, "{}", p.name);
        }
    }

    #[test]
    fn the_colours_are_colours_and_the_ground_can_be_read() {
        for (p, c, d) in all() {
            let (g, haze, sky) = c.colours(p, &d);
            for v in [g.flat, g.flat2, g.rock, g.band, g.sand, g.lake, haze, sky] {
                assert!(v.iter().all(|x| (0.0..=1.0).contains(x)), "{}", c.name());
            }
            // Steep rock is darker than the ground in front of it.
            assert!(bright(g.rock) < bright(g.flat), "{} {}", p.name, c.name());
            assert!((0.2..0.92).contains(&bright(g.flat)));
        }
    }

    #[test]
    fn there_are_many_minerals() {
        let names: std::collections::BTreeSet<String> = all().map(|c| c.1.name()).collect();
        assert!(names.len() > 90, "{}", names.len());
    }
}

//! The basics of the planet that a zone lies on (`plan/bare-worlds.md`).
//!
//! Mikey (2026-12-26): "If we on planet earth only had the landscapes and the
//! water and everything else was gone; there would still be SO MUCH
//! interesting variety". So a seeded zone starts from a few basics: what its
//! ground is made of, how the ground lies and cracks, how strong gravity is,
//! how much water flows, what wore it, for how long, and where the water stood.
//! The shape of the land (`landform.rs`) and the caves (`caves/kinds.rs`) both
//! follow from these numbers, so they agree with each other.
//!
//! The gravity here shapes the land only. The bear moves the same everywhere.

use crate::noise::fbm;
use crate::recipe::{Dial, Dials, Draw};

/// What the ground is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rock {
    /// Goes into water slowly, along its cracks and beds.
    Limestone,
    /// Limestone that was pressed and heated: no beds, steep sheets.
    Marble,
    /// Goes into water a hundred times faster than limestone.
    Gypsum,
    /// Goes into water at once: only a dry land keeps it.
    Salt,
    /// Sand with a weak cement: wind and floods carry it away.
    Sandstone,
    /// Sand with a cement of quartz: very hard, but its weak beds wash out.
    Quartzite,
    /// Mud and ash that never became hard.
    Mudstone,
    /// Lava in flat flows, with columns and tubes.
    Basalt,
    /// One mass with few cracks: domes and piles of blocks.
    Granite,
    /// A hard crust of iron over soft rock.
    Ironstone,
    /// Water as a rock, on a cold world.
    Ice,
}

impl Rock {
    pub const ALL: [Rock; 11] = [
        Rock::Limestone,
        Rock::Marble,
        Rock::Gypsum,
        Rock::Salt,
        Rock::Sandstone,
        Rock::Quartzite,
        Rock::Mudstone,
        Rock::Basalt,
        Rock::Granite,
        Rock::Ironstone,
        Rock::Ice,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Rock::Limestone => "limestone",
            Rock::Marble => "marble",
            Rock::Gypsum => "gypsum",
            Rock::Salt => "salt",
            Rock::Sandstone => "sandstone",
            Rock::Quartzite => "quartzite",
            Rock::Mudstone => "mudstone",
            Rock::Basalt => "basalt",
            Rock::Granite => "granite",
            Rock::Ironstone => "ironstone",
            Rock::Ice => "ice",
        }
    }

    /// How well it stands as a cliff, 0 (a mud slope) to 1 (a wall).
    pub fn strength(self) -> f32 {
        match self {
            Rock::Granite | Rock::Quartzite => 1.0,
            Rock::Basalt | Rock::Marble => 0.85,
            Rock::Limestone => 0.75,
            Rock::Sandstone => 0.6,
            Rock::Ironstone => 0.55,
            Rock::Ice => 0.5,
            Rock::Gypsum => 0.4,
            Rock::Salt => 0.35,
            Rock::Mudstone => 0.15,
        }
    }

    /// How fast water takes it away as a solution, 0 to 1. A rock that does
    /// this has its water under the ground.
    pub fn soluble(self) -> f32 {
        match self {
            Rock::Salt => 1.0,
            Rock::Gypsum => 0.9,
            Rock::Limestone => 0.7,
            Rock::Marble => 0.55,
            Rock::Ice => 0.4,
            Rock::Quartzite => 0.08,
            _ => 0.0,
        }
    }

    /// True if it lies in beds.
    pub fn bedded(self) -> bool {
        !matches!(self, Rock::Marble | Rock::Granite | Rock::Salt | Rock::Ice)
    }
}

/// How the crust moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Crust {
    /// Nothing moved: beds lie flat.
    Quiet,
    /// It rose in one piece: rivers cut deep into a high plain.
    Rising,
    /// It was pulled apart: long steps and sunken strips.
    Pulled,
    /// It was pressed: folds, with ridges of the hard beds.
    Pressed,
    /// Melted rock came up.
    Volcanic,
}

/// What wore the land most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wear {
    Rivers,
    /// Water that dissolves the rock.
    Dissolving,
    Glaciers,
    Wind,
    /// One great flood, long ago.
    Flood,
    /// The ground fell in, where ice or salt went from under it.
    Collapse,
}

/// The basics of one zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Geology {
    /// The rock of most of the zone.
    pub rock: Rock,
    /// The rock on the other side of the contact.
    pub other: Rock,
    /// The contact between the two: the direction (x, z) to the other rock
    /// and how far it is from the middle, in metres. Beyond 1000 m there is
    /// almost none of it.
    pub contact: ([f32; 2], f32),
    /// How thick one hard bed is, in metres.
    pub bed_m: f32,
    /// How far the beds lean, as a slope (0 is flat), and to where.
    pub dip: f32,
    pub dip_dir: [f32; 2],
    /// The two directions of the cracks, as unit vectors (x, z), and the
    /// space between two cracks in metres.
    pub joints: [[f32; 2]; 2],
    pub joint_m: f32,
    /// The gravity of the planet, for the land only (1 is Earth).
    pub gravity: f32,
    /// How much water there is, 0 (dry) to 1.
    pub wet: f32,
    /// How long it was worn, 0 (young) to 1 (only remnants stand).
    pub age: f32,
    pub crust: Crust,
    pub wear: Wear,
    /// How many times the water sank and stood still again (0 to 4), and how
    /// far it sank each time, in metres. Each stand made a level of caves.
    pub stands: u32,
    pub stand_m: f32,
    /// Hot or sour water came up from below.
    pub from_below: bool,
    /// The seed of the noise of the contact.
    pub seed: u32,
}

/// The rocks that a family of ground colours can be made of, with a weight.
fn rocks_of(palette: &str) -> &'static [(Rock, f32)] {
    use Rock::*;
    match palette {
        "ochre desert" => &[
            (Sandstone, 3.0),
            (Limestone, 2.0),
            (Mudstone, 1.0),
            (Granite, 1.0),
        ],
        "grey basalt" => &[(Basalt, 4.0), (Granite, 1.5), (Limestone, 1.0)],
        "red canyon" => &[(Sandstone, 3.5), (Quartzite, 1.5), (Ironstone, 1.5)],
        "green moss" => &[
            (Limestone, 3.0),
            (Marble, 1.5),
            (Basalt, 1.0),
            (Granite, 1.0),
        ],
        "chalk" => &[(Limestone, 3.0), (Gypsum, 2.0), (Marble, 1.0), (Ice, 1.0)],
        "ash plain" => &[(Basalt, 4.0), (Mudstone, 1.0), (Ironstone, 1.0)],
        "dry grass" => &[
            (Granite, 2.5),
            (Limestone, 2.0),
            (Sandstone, 1.5),
            (Quartzite, 1.0),
        ],
        "violet" => &[(Quartzite, 2.0), (Granite, 2.0), (Marble, 1.0), (Ice, 1.0)],
        "teal salt" => &[(Salt, 3.0), (Gypsum, 2.0), (Ice, 2.0)],
        "sulphur" => &[(Basalt, 2.0), (Gypsum, 2.0), (Limestone, 1.5)],
        "rainbow strata" => &[(Mudstone, 2.5), (Sandstone, 2.5), (Gypsum, 1.0)],
        "salt pan" => &[(Salt, 3.5), (Gypsum, 2.0), (Mudstone, 0.7)],
        "copper" => &[(Limestone, 3.0), (Granite, 1.5), (Ironstone, 1.0)],
        "olivine" => &[(Basalt, 3.0), (Granite, 1.5), (Marble, 1.0)],
        "graphite" => &[
            (Marble, 2.0),
            (Ironstone, 2.0),
            (Granite, 1.5),
            (Basalt, 1.0),
        ],
        _ => &[(Limestone, 1.0)],
    }
}

/// Why the land asks for a way through its rock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CarveKind {
    /// A river broke through the thin neck of its own bend.
    Bridge,
    /// A soft bed fell out of a fin of rock: a window, and in time an arch.
    Window,
    /// A long tube under a chain of pits.
    Tube,
    /// The river goes down a hole here and comes up at the other end.
    Sink,
}

/// A way through the rock that the land asks for. The land is a height for
/// each place, so it cannot have a hole under a roof: the caves dig it
/// (`caves/kinds.rs`). Both ends come out in the open air.
#[derive(Clone, Debug, PartialEq)]
pub struct Carve {
    pub kind: CarveKind,
    /// The middle line of the way, and the radius at each point.
    pub path: Vec<[f32; 3]>,
    pub radii: Vec<f32>,
    /// The height of the way in metres, for a gap taller than it is wide.
    pub tall_m: Option<f32>,
}

/// A unit vector on the ground from a number 0 to 1.
fn way(u: f32) -> [f32; 2] {
    let (s, c) = crate::detmath::sin_cos(u * std::f32::consts::TAU);
    [c, s]
}

impl Geology {
    /// The basics of a seeded zone. The colours of the ground are chosen
    /// before, so the rock is one that has them.
    pub fn seeded(palette: &str, dials: &Dials, draw: &Draw) -> Self {
        let u = |name: &str| draw.unit(name);
        let rocks = rocks_of(palette);
        let weights: Vec<f32> = rocks.iter().map(|r| r.1).collect();
        let rock = rocks[draw.pick("geology.rock", &weights)].0;
        // The other rock can be any that the colours allow, or a common one.
        let mut pool: Vec<(Rock, f32)> = rocks.iter().copied().filter(|r| r.0 != rock).collect();
        for r in [
            Rock::Limestone,
            Rock::Granite,
            Rock::Basalt,
            Rock::Sandstone,
        ] {
            if r != rock && pool.iter().all(|p| p.0 != r) {
                pool.push((r, 0.6));
            }
        }
        let weights: Vec<f32> = pool.iter().map(|r| r.1).collect();
        let other = pool[draw.pick("geology.other", &weights)].0;

        let crust = {
            let volcanic = if rock == Rock::Basalt { 4.0 } else { 0.4 };
            let list = [
                (Crust::Quiet, 1.6),
                (Crust::Rising, 2.0),
                (Crust::Pulled, 1.2),
                (Crust::Pressed, if rock.bedded() { 1.5 } else { 0.8 }),
                (Crust::Volcanic, volcanic),
            ];
            let w: Vec<f32> = list.iter().map(|c| c.1).collect();
            list[draw.pick("geology.crust", &w)].0
        };
        let wet =
            (0.5 + 0.35 * dials.get(Dial::Wet) + 0.3 * (u("geology.wet") - 0.5)).clamp(0.0, 1.0);
        let wear = {
            let soft = 1.0 - rock.strength();
            let list = [
                (Wear::Rivers, 1.0 + 1.2 * wet),
                (Wear::Dissolving, 3.5 * rock.soluble() * (0.4 + wet)),
                (
                    Wear::Glaciers,
                    if rock.strength() > 0.7 { 1.1 } else { 0.2 },
                ),
                (Wear::Wind, 1.6 * (1.0 - wet) * (0.5 + soft)),
                (Wear::Flood, if rock == Rock::Basalt { 1.2 } else { 0.4 }),
                (
                    Wear::Collapse,
                    if matches!(rock, Rock::Ice | Rock::Salt | Rock::Gypsum) {
                        1.4
                    } else {
                        0.25
                    },
                ),
            ];
            let w: Vec<f32> = list.iter().map(|c| c.1).collect();
            list[draw.pick("geology.wear", &w)].0
        };
        let dip = match crust {
            Crust::Quiet => 0.03 * u("geology.dip"),
            Crust::Rising => 0.02 + 0.06 * u("geology.dip"),
            Crust::Pulled => 0.06 + 0.24 * u("geology.dip"),
            Crust::Pressed => 0.25 + 0.75 * u("geology.dip"),
            Crust::Volcanic => 0.03 + 0.09 * u("geology.dip"),
        };
        let first = u("geology.joint_way");
        // The second set of cracks crosses the first at 60 to 90 degrees.
        let second = first + 0.17 + 0.08 * u("geology.joint_cross");
        // Small worlds are common: a cliff and a tower stand higher there.
        let gravity = 0.35 + 1.05 * u("geology.gravity") * (0.4 + 0.6 * u("geology.gravity2"));
        Self {
            rock,
            other,
            contact: (
                way(u("geology.contact_way")),
                120.0 + 900.0 * u("geology.contact_at"),
            ),
            bed_m: 4.0 + 22.0 * u("geology.bed") * u("geology.bed2"),
            dip,
            dip_dir: way(u("geology.dip_way")),
            joints: [way(first), way(second)],
            joint_m: 9.0 + 26.0 * u("geology.joint"),
            gravity,
            wet,
            age: u("geology.age"),
            crust,
            wear,
            stands: (4.99 * u("geology.stands")) as u32,
            stand_m: 14.0 + 30.0 * u("geology.stand"),
            from_below: u("geology.below") < if crust == Crust::Volcanic { 0.6 } else { 0.3 },
            seed: (u("geology.seed") * 16_777_216.0) as u32,
        }
    }

    /// How far a point is on the side of the other rock, in metres (less than
    /// 0: the main rock). The line between the two wanders.
    pub fn contact_m(&self, x: f32, z: f32) -> f32 {
        let (d, at) = self.contact;
        let n = fbm(x / 420.0, z / 420.0, self.seed ^ 0x0C0A, 3, 2.0, 0.5).value;
        x * d[0] + z * d[1] - at + 130.0 * n
    }

    /// The rock at a place of the zone.
    pub fn rock_at(&self, x: f32, z: f32) -> Rock {
        if self.contact_m(x, z) > 0.0 {
            self.other
        } else {
            self.rock
        }
    }

    /// One line for the report and the dev menu.
    pub fn describe(&self) -> String {
        let crust = match self.crust {
            Crust::Quiet => "quiet",
            Crust::Rising => "rising",
            Crust::Pulled => "pulled apart",
            Crust::Pressed => "folded",
            Crust::Volcanic => "volcanic",
        };
        let wear = match self.wear {
            Wear::Rivers => "rivers",
            Wear::Dissolving => "dissolving water",
            Wear::Glaciers => "glaciers",
            Wear::Wind => "wind",
            Wear::Flood => "a great flood",
            Wear::Collapse => "collapse",
        };
        format!(
            "{} and {}, {crust}, worn by {wear}, gravity {:.1}",
            self.rock.name(),
            self.other.name(),
            self.gravity
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_palette_has_rocks_and_all_rocks_come_up() {
        let mut seen = std::collections::HashSet::new();
        for p in crate::looks::PALETTES {
            assert!(rocks_of(p.name).len() >= 3, "{}", p.name);
            seen.extend(rocks_of(p.name).iter().map(|r| r.0));
        }
        assert_eq!(seen.len(), Rock::ALL.len());
    }

    #[test]
    fn the_basics_are_in_range_and_the_same_for_a_seed() {
        for seed in 0..500 {
            let draw = Draw::new(seed, 0);
            let dials = Dials::seeded(0, &draw);
            let p = crate::looks::PALETTES[seed as usize % crate::looks::PALETTES.len()].name;
            let g = Geology::seeded(p, &dials, &draw);
            assert_eq!(g, Geology::seeded(p, &dials, &draw));
            assert_ne!(g.rock, g.other);
            assert!((0.35..=1.4).contains(&g.gravity));
            assert!((0.0..=1.0).contains(&g.wet) && (0.0..=1.01).contains(&g.dip));
            assert!(g.stands <= 4);
        }
    }
}

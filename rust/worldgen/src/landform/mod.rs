//! The land of a seeded zone has a structure of its own (`plan/bare-worlds.md`).
//!
//! The old worlds had one formula, so every hillside looked the same. Here a
//! zone gets one of 22 landforms, chosen from the basics of its planet
//! (`geology.rs`): what the rock is, how the crust moved, what wore it and for
//! how long. Behind the contact the other rock can have a second landform. The
//! two meet at a wall or a step, they are not averaged.
//!
//! The landform makes the base that the erosion, the drainage, the lakes, the
//! rivers and the falls work on (`highlands.rs`). So the water follows from the
//! shape. It also sets the values of those steps (`Kind::knobs`).

pub mod benches;
pub mod cliffs;
mod coasts;
pub mod facets;
pub mod flats;
mod forms;
pub mod gorges;
pub mod great;
mod levels;
pub mod outcrops;
pub mod pavement;
pub mod places;
pub mod rifts;
mod sand_ice;
pub mod sea;
mod sheer;
pub(crate) mod tools;
pub mod valleys;

use crate::detmath::smoothstep;
use crate::geology::{Carve, CarveKind, Crust, Geology, Rock, Wear};
use crate::heightmap::HeightMap;
use crate::highlands::HighlandsParams;
use crate::noise::{fbm, hash01};
use crate::recipe::Draw;
use forms::{Form, Land};
use levels::Levels;
use rayon::prelude::*;
use tools::{Beds, Grid};

/// The kinds of land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Young ranges cut by rivers: the land of the plain zones.
    Ranges,
    /// Steep limestone towers on a flat plain, or islands in a bay.
    Towers,
    /// Round limestone hills with closed hollows between them.
    Cockpit,
    /// A forest of stone blades with ways to walk between them.
    Blades,
    /// Long parallel walls of sandstone.
    Fins,
    /// Table mountains with cliffs and ledges.
    Tables,
    /// A deep canyon with loops that nearly meet.
    Goosenecks,
    /// Benches of lava with a cliff at each edge.
    LavaStairs,
    /// A deep ice valley with side valleys that hang over it.
    Glacial,
    /// Ridges of beds that lean, in lines or in rings.
    Hogbacks,
    /// Strips of land at different heights between faults.
    Grabens,
    /// Channels of one great flood, with dry falls and round lakes.
    Coulees,
    /// A valley of lakes, each one behind a dam of lime.
    LakeStair,
    /// A ring wall round a deep lake with an island.
    Caldera,
    /// Bare granite domes.
    Domes,
    /// Gullies in soft mud under a hard cap.
    Badlands,
    /// A maze of canyons under water.
    Maze,
    /// Round deep lakes with high rims.
    Rims,
    /// A plateau that broke into tilted blocks.
    Chaos,
    /// Old river beds that stand as walls.
    Inverted,
    /// Hulls that the wind cut.
    Yardangs,
    /// Double ridges of ice that cross each other.
    Ridges,
    /// One side of a great canyon of uneven layers, of real size.
    Canyon,
    /// High peaks that ice cut from all sides, of real size.
    Horns,
    /// A wide river that falls into its own gorge.
    GreatFall,
    /// A sea of sand, with lagoons, crescents or stars.
    Dunes,
    /// A glacier that ends in a broken wall at a lake.
    IceFront,
    /// A high plain that the sea breaks into inlets and stacks.
    Coast,
    /// The edge of a high plain with rows of stone spires.
    Spires,
    /// White steps of lime with a pool on each.
    Pools,
    /// The bowl of a great impact, with peaks in the middle.
    Crater,
    /// One deep trough between walls of a kilometre: a valley or a fjord.
    Sheer,
}

impl Kind {
    pub const ALL: [Kind; 32] = [
        Kind::Ranges,
        Kind::Towers,
        Kind::Cockpit,
        Kind::Blades,
        Kind::Fins,
        Kind::Tables,
        Kind::Goosenecks,
        Kind::LavaStairs,
        Kind::Glacial,
        Kind::Hogbacks,
        Kind::Grabens,
        Kind::Coulees,
        Kind::LakeStair,
        Kind::Caldera,
        Kind::Domes,
        Kind::Badlands,
        Kind::Maze,
        Kind::Rims,
        Kind::Chaos,
        Kind::Inverted,
        Kind::Yardangs,
        Kind::Ridges,
        Kind::Canyon,
        Kind::Horns,
        Kind::GreatFall,
        Kind::Dunes,
        Kind::IceFront,
        Kind::Coast,
        Kind::Spires,
        Kind::Pools,
        Kind::Crater,
        Kind::Sheer,
    ];

    /// The words for the report and the dev menu.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Ranges => "young ranges",
            Kind::Towers => "stone towers",
            Kind::Cockpit => "egg-box hills",
            Kind::Blades => "stone forest",
            Kind::Fins => "rock fins",
            Kind::Tables => "table mountains",
            Kind::Goosenecks => "looping canyon",
            Kind::LavaStairs => "lava stairs",
            Kind::Glacial => "ice valleys",
            Kind::Hogbacks => "hogback ridges",
            Kind::Grabens => "sunken strips",
            Kind::Coulees => "flood channels",
            Kind::LakeStair => "stair of lakes",
            Kind::Caldera => "ring lake",
            Kind::Domes => "granite domes",
            Kind::Badlands => "badlands",
            Kind::Maze => "drowned maze",
            Kind::Rims => "rimmed lakes",
            Kind::Chaos => "broken plateau",
            Kind::Inverted => "river walls",
            Kind::Yardangs => "wind hulls",
            Kind::Ridges => "double ridges",
            Kind::Canyon => "great canyon",
            Kind::Horns => "horn peaks",
            Kind::GreatFall => "wide falls",
            Kind::Dunes => "sea of dunes",
            Kind::IceFront => "ice front",
            Kind::Coast => "broken coast",
            Kind::Spires => "stone spires",
            Kind::Pools => "white steps",
            Kind::Crater => "impact crater",
            Kind::Sheer => "sheer valley",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        let plain = |s: &str| s.to_lowercase().replace([' ', '-', '_'], "");
        Kind::ALL
            .into_iter()
            .find(|k| plain(k.name()) == plain(name) || plain(&format!("{k:?}")) == plain(name))
    }

    /// True for a landform that is one big shape over the whole zone: it has no
    /// second landform beside it.
    fn whole(self) -> bool {
        matches!(
            self,
            Kind::Goosenecks
                | Kind::Glacial
                | Kind::LakeStair
                | Kind::Caldera
                | Kind::Maze
                | Kind::Ranges
                | Kind::Canyon
                | Kind::Horns
                | Kind::GreatFall
                | Kind::Dunes
                | Kind::IceFront
                | Kind::Coast
                | Kind::Spires
                | Kind::Pools
                | Kind::Crater
                | Kind::Sheer
        )
    }

    /// How well a landform fits a rock and the basics of the planet. 0: not at
    /// all.
    fn fits(self, rock: Rock, g: &Geology) -> f32 {
        use Rock::*;
        let is = |list: &[Rock]| list.contains(&rock);
        let wear = |w: Wear, by: f32| if g.wear == w { by } else { 1.0 };
        let crust = |c: Crust, by: f32| if g.crust == c { by } else { 1.0 };
        let on = |yes: bool, w: f32| if yes { w } else { 0.0 };
        let lime = is(&[Limestone, Marble]);
        let goes = lime || is(&[Gypsum]);
        let flat = g.dip < 0.12;
        match self {
            Kind::Ranges => 0.3 * crust(Crust::Pressed, 1.6),
            Kind::Towers => {
                on(goes, 1.5) * wear(Wear::Dissolving, 1.8) * (0.3 + 1.4 * g.age * g.wet)
            }
            Kind::Cockpit => on(goes, 1.4) * wear(Wear::Dissolving, 1.7) * (1.2 - 0.7 * g.age),
            Kind::Blades => {
                on(goes || is(&[Salt, Quartzite]), 1.1)
                    * wear(Wear::Dissolving, 1.5)
                    * (1.3 - 0.8 * g.wet)
            }
            Kind::Fins => {
                on(is(&[Sandstone]), 2.4).max(on(is(&[Ironstone]), 1.0))
                    * crust(Crust::Pulled, 2.0)
                    * crust(Crust::Quiet, 1.3)
            }
            Kind::Tables => {
                on(is(&[Sandstone, Quartzite]), 1.6)
                    .max(on(is(&[Ironstone, Basalt, Limestone]), 0.6))
                    * on(flat, 1.0)
            }
            Kind::Goosenecks => {
                on(is(&[Sandstone, Limestone, Quartzite, Ironstone]), 0.75)
                    * on(flat, 1.0)
                    * crust(Crust::Rising, 3.0)
                    * wear(Wear::Rivers, 1.8)
            }
            Kind::LavaStairs => on(is(&[Basalt]), 2.4) * wear(Wear::Rivers, 1.3),
            Kind::Glacial => {
                on(is(&[Granite, Quartzite, Marble, Basalt, Limestone]), 0.4)
                    * wear(Wear::Glaciers, 10.0)
            }
            Kind::Hogbacks => on(rock.bedded(), 0.25) * crust(Crust::Pressed, 9.0),
            Kind::Grabens => 0.12 * crust(Crust::Pulled, 13.0),
            Kind::Coulees => {
                on(is(&[Basalt]), 0.8).max(on(is(&[Sandstone, Ironstone]), 0.2))
                    * wear(Wear::Flood, 9.0)
            }
            Kind::LakeStair => on(goes, 1.3) * (0.2 + 1.5 * g.wet) * wear(Wear::Rivers, 1.6),
            Kind::Caldera => {
                on(g.crust == Crust::Volcanic, 2.6) * on(is(&[Basalt, Ironstone, Mudstone]), 1.0)
            }
            Kind::Domes => on(is(&[Granite]), 2.3),
            Kind::Badlands => on(is(&[Mudstone]), 3.2).max(on(is(&[Ironstone, Gypsum]), 0.5)),
            Kind::Maze => {
                on(is(&[Limestone, Sandstone, Ice, Gypsum]), 0.5)
                    * (0.3 + 1.4 * g.wet)
                    * crust(Crust::Rising, 1.6)
                    * wear(Wear::Collapse, 2.0)
            }
            Kind::Rims => on(is(&[Ice, Salt, Gypsum]), 1.2).max(0.08) * wear(Wear::Collapse, 4.0),
            Kind::Chaos => {
                on(is(&[Ice, Salt, Ironstone]), 1.0).max(0.12) * wear(Wear::Collapse, 5.0)
            }
            Kind::Inverted => {
                on(is(&[Sandstone, Ironstone, Mudstone, Gypsum]), 0.35)
                    * wear(Wear::Wind, 4.0)
                    * wear(Wear::Flood, 1.6)
            }
            Kind::Yardangs => {
                on(is(&[Salt, Mudstone, Sandstone, Gypsum]), 0.35) * wear(Wear::Wind, 5.0)
            }
            Kind::Ridges => on(is(&[Ice]), 3.0).max(on(is(&[Salt]), 0.8)),
            Kind::Canyon => {
                on(
                    is(&[Sandstone, Limestone, Quartzite, Mudstone, Ironstone]),
                    0.5,
                ) * on(flat, 1.0)
                    * crust(Crust::Rising, 3.4)
                    * wear(Wear::Rivers, 1.8)
                    * (0.4 + 0.9 * g.age)
            }
            Kind::Horns => {
                on(is(&[Granite, Quartzite, Limestone, Marble]), 0.4)
                    * wear(Wear::Glaciers, 9.0)
                    * crust(Crust::Pressed, 1.6)
                    * crust(Crust::Pulled, 1.4)
            }
            Kind::Dunes => {
                on(is(&[Sandstone, Quartzite, Gypsum]), 0.3).max(on(is(&[Basalt, Ironstone]), 0.05))
                    * wear(Wear::Wind, 7.0)
            }
            Kind::IceFront => on(is(&[Ice]), 10.0) * wear(Wear::Glaciers, 2.0),
            Kind::Coast => {
                on(rock != Ice && rock != Salt, 0.42) * on(g.wet > 0.3, 1.0) * (0.3 + 1.2 * g.wet)
            }
            Kind::Spires => {
                on(is(&[Limestone, Sandstone, Mudstone, Ironstone]), 0.5)
                    * on(flat, 1.0)
                    * crust(Crust::Rising, 1.6)
                    * (1.3 - 0.7 * g.wet)
            }
            Kind::Pools => {
                on(goes, 0.8)
                    * (0.2 + 1.2 * g.wet)
                    * crust(Crust::Volcanic, 1.8)
                    * wear(Wear::Dissolving, 1.5)
            }
            Kind::Crater => 0.16 * crust(Crust::Quiet, 2.0),
            Kind::Sheer => {
                on(
                    is(&[Granite, Quartzite, Marble, Basalt, Limestone, Sandstone]),
                    0.3,
                ) * wear(Wear::Glaciers, 3.0)
                    * crust(Crust::Pulled, 1.8)
                    * crust(Crust::Rising, 1.6)
            }
            Kind::GreatFall => {
                on(
                    is(&[Limestone, Basalt, Sandstone, Quartzite, Mudstone]),
                    0.5,
                ) * on(flat, 1.0)
                    * (0.1 + 1.6 * g.wet)
                    * wear(Wear::Rivers, 2.0)
                    * wear(Wear::Flood, 1.8)
            }
        }
    }

    /// The lands of `sand_ice.rs`, that are not made of rock.
    pub fn loose(self) -> bool {
        matches!(self, Kind::Dunes | Kind::IceFront)
    }

    /// The lands of `coasts.rs`. They came after the others.
    pub fn later(self) -> bool {
        matches!(
            self,
            Kind::Coast | Kind::Spires | Kind::Pools | Kind::Crater | Kind::Sheer
        )
    }

    /// The lands of `great.rs`, that have their real size.
    pub fn great(self) -> bool {
        matches!(
            self,
            Kind::Canyon | Kind::Horns | Kind::GreatFall | Kind::Sheer
        )
    }

    /// The smallest and the largest size that this land has on real worlds.
    /// (The lands of `great.rs` have their real size already.)
    fn sizes(self) -> (f32, f32) {
        match self {
            Kind::Ranges => (1.0, 1.0),
            Kind::Canyon | Kind::Horns | Kind::GreatFall | Kind::Sheer => (0.88, 1.08),
            Kind::Tables | Kind::Domes => (0.7, 2.5),
            Kind::Towers => (0.7, 2.3),
            // Its ridges are high already: `Horns` has the real height.
            Kind::Glacial => (0.7, 1.4),
            Kind::Goosenecks | Kind::Hogbacks | Kind::Coulees | Kind::Chaos => (0.7, 2.1),
            Kind::Fins | Kind::LavaStairs | Kind::Grabens | Kind::Ridges => (0.65, 1.9),
            Kind::Blades | Kind::Maze | Kind::LakeStair | Kind::Rims => (0.65, 1.7),
            Kind::Cockpit | Kind::Caldera | Kind::Inverted | Kind::Yardangs => (0.7, 1.5),
            Kind::Badlands => (0.6, 1.4),
            Kind::Dunes => (0.7, 1.9),
            Kind::IceFront => (0.8, 1.35),
            Kind::Coast => (0.75, 1.7),
            Kind::Spires => (0.75, 1.6),
            Kind::Pools => (0.8, 1.5),
            Kind::Crater => (0.7, 1.5),
        }
    }

    /// How much the rain cuts this land (`valleys.rs`).
    fn valleys(self, geo: &Geology) -> valleys::ValleyParams {
        let rise_m = match geo.crust {
            Crust::Quiet => 28.0,
            Crust::Pulled => 38.0,
            Crust::Rising => 62.0,
            _ => 50.0,
        };
        let (rise, cut) = match self {
            // The rain goes into the rock there, not over it.
            Kind::Towers | Kind::Cockpit | Kind::Blades => (0.2, 0.3),
            Kind::Fins | Kind::Pools => (0.3, 0.4),
            // The river needs its bed as it is.
            Kind::GreatFall => (0.0, 0.0),
            // Its canyons stand under water: rain would let the water out.
            Kind::Maze => (0.0, 0.0),
            Kind::LakeStair | Kind::Caldera | Kind::Crater => (0.5, 0.6),
            // Ice made those valleys: the rain only starts to change them.
            Kind::Glacial | Kind::Horns | Kind::Sheer => (0.35, 0.45),
            Kind::Coast => (0.5, 0.8),
            _ => (1.0, 1.0),
        };
        let bench = match self {
            // The wide fall needs its river bed as it is, and a tower its wall.
            Kind::GreatFall | Kind::Maze | Kind::Blades | Kind::Fins | Kind::Pools => 0.0,
            Kind::Towers | Kind::Cockpit | Kind::Spires => 0.5,
            // Bare domes are smooth.
            Kind::Domes => 0.0,
            _ => 1.0,
        };
        // Water runs off mud at once, and sinks into limestone.
        let start_m2 = match geo.rock {
            Rock::Mudstone => 90.0,
            Rock::Gypsum | Rock::Salt | Rock::Ice => 250.0,
            Rock::Basalt | Rock::Ironstone => 700.0,
            Rock::Sandstone | Rock::Quartzite => 1100.0,
            Rock::Granite => 1600.0,
            Rock::Limestone | Rock::Marble => 2600.0,
        } * (0.6 + 1.6 * hash01(11, 0x7A11, geo.seed));
        // In a rock of mud each gully grows into a valley. In a hard one only the
        // large rivers cut, and the small ones fall into their canyons.
        let (_, soft, slow) = valleys::stands(geo.rock);
        let power = 0.58 + 0.3 * (1.0 - slow) * hash01(13, 0x7A11, geo.seed) + 0.1 * soft;
        valleys::ValleyParams {
            rise_m: rise_m * rise,
            cut: cut * (0.06 + 0.12 * geo.age + 0.07 * geo.wet),
            start_m2,
            power,
            floor: 0.4 + 2.0 * hash01(12, 0x7A11, geo.seed) * (0.4 + 0.6 * geo.age),
            bench,
        }
    }

    /// Sets the steps after the base for this landform.
    fn knobs(self, p: &mut HighlandsParams, geo: &Geology) {
        // The pass that takes away thin spikes keeps the edges.
        p.max_bend_m = 2.4;
        // A river eats the outer bank of a bend and builds a bar at the inner.
        p.water.channel.cut_bank = 1.0;
        p.water.channel.spring_pools = 0.7;
        p.water.channel.stairs = 0.75;
        p.water.fall_gap_cells = 3;
        // Wide pools with narrow places between them, and not a canal.
        p.water.channel.width_wobble = 0.8;
        // Even floors: rough ones give ragged shores.
        p.detail_height_m *= 0.4;
        p.river_min_area_m2 = p.river_min_area_m2.min(30_000.0);
        p.valleys = self.valleys(geo);
        let w = &mut p.water;
        match self {
            Kind::Ranges => {
                p.max_bend_m = 0.5;
                p.detail_height_m /= 0.4;
            }
            Kind::Glacial => {
                p.max_bend_m = 1.5;
                p.river_min_area_m2 = 20_000.0;
                w.wet_min_area_m2 = 26_000.0;
                w.full_lake_chance = 1.0;
            }
            // Streams on the tables and the benches, for the falls.
            Kind::Tables | Kind::LavaStairs => {
                p.river_min_area_m2 = 16_000.0;
                w.wet_min_area_m2 = 20_000.0;
                w.full_lake_chance = 0.9;
            }
            Kind::Towers | Kind::LakeStair | Kind::Caldera => w.full_lake_chance = 1.0,
            Kind::Cockpit => {
                w.full_lake_chance = 0.0;
                w.lake_part_min = 0.12;
                w.lake_part_max = 0.5;
                w.dry_chance = 0.4;
            }
            Kind::Maze => {
                w.full_lake_chance = 0.0;
                w.lake_part_min = 0.24;
                w.lake_part_max = 0.36;
            }
            Kind::Coulees | Kind::Rims => {
                w.full_lake_chance = 0.25;
                w.lake_part_min = 0.5;
            }
            Kind::Chaos | Kind::Grabens | Kind::Ridges | Kind::Yardangs | Kind::Inverted => {
                w.full_lake_chance = 0.4;
                w.lake_part_min = 0.45;
                w.dry_chance = 0.45 * (1.0 - geo.wet);
            }
            Kind::Canyon => {
                // A dry land: most side canyons have no river.
                p.river_min_area_m2 = 160_000.0;
                p.river_min_width_m = 2.0;
                p.river_max_width_m = 84.0;
                p.river_max_depth_m = 5.0;
                p.river_max_bank_m = 14.0;
                w.full_lake_chance = 1.0;
                // The falls of the side streams are thin and tall.
                p.falls.width_per_drop = 0.1;
            }
            Kind::Sheer => {
                // A few thin falls of hundreds of metres, not a wet wall.
                p.falls.width_per_drop = 0.08;
                p.max_bend_m = 2.0;
                p.river_min_area_m2 = 90_000.0;
                w.wet_min_area_m2 = 40_000.0;
                w.full_lake_chance = 1.0;
            }
            Kind::Horns => {
                p.falls.width_per_drop = 0.1;
                p.max_bend_m = 2.0;
                p.river_min_area_m2 = 20_000.0;
                w.wet_min_area_m2 = 26_000.0;
                w.full_lake_chance = 1.0;
            }
            // The one fall is as wide as its river (`cataract.rs`).
            Kind::GreatFall => {
                p.river_max_width_m = 95.0;
                p.river_max_depth_m = 4.0;
                p.river_max_bank_m = 14.0;
                w.full_lake_chance = 1.0;
            }
            Kind::Dunes => {
                // Sand drinks each stream. The lagoons are ground water.
                p.max_bend_m = 1.4;
                p.river_min_area_m2 = 1e9;
                p.detail_height_m *= 0.25;
                // No mud fills the hollows: a lagoon has a round floor.
                p.shallow_basin_m = 0.25;
                p.lake_floor_part = 0.0;
                w.wet_min_area_m2 = 1e9;
                w.full_lake_chance = 0.0;
                w.lake_part_min = 0.25;
                w.lake_part_max = 0.55;
                w.pond_part = 0.0;
                w.dry_chance = if sand_ice::sand_of(geo) == sand_ice::Sand::Lagoons {
                    0.0
                } else {
                    0.93
                };
            }
            Kind::IceFront => {
                p.river_min_area_m2 = 60_000.0;
                w.full_lake_chance = 1.0;
            }
            Kind::Pools => {
                // Each pool is full, however small the ground is that feeds it.
                w.wet_min_area_m2 = 0.0;
                w.full_lake_chance = 1.0;
                w.dry_chance = 0.0;
                p.shallow_basin_m = 0.8;
                p.lake_floor_part = 0.0;
                p.detail_height_m *= 0.25;
            }
            Kind::Crater => {
                w.full_lake_chance = 0.0;
                w.lake_part_min = 0.1;
                w.lake_part_max = 0.28;
                w.dry_chance = 0.7 * (1.0 - geo.wet);
            }
            Kind::Badlands => {
                p.max_bend_m = 1.0;
                p.erosion.strength = 0.24;
                p.erosion.scale = 0.085;
            }
            _ => {}
        }
    }

    /// The extra shapes of the other files that may stand in this land.
    fn extras(self, p: &mut HighlandsParams) {
        let may = |list: &[Kind]| list.contains(&self);
        if !may(&[Kind::Ranges]) {
            // The sand plain and the tower fields flatten what is there.
            p.dunes.height_m = 0.0;
            p.karst.fields = 0;
        }
        if !may(&[Kind::Ranges, Kind::Inverted, Kind::Ridges]) {
            p.craters.chance = 0.0;
        }
        if !may(&[Kind::Ranges, Kind::Blades, Kind::Fins, Kind::Tables]) {
            p.holes.most = 0;
        }
        if !may(&[Kind::Ranges, Kind::Coulees, Kind::Badlands, Kind::Grabens]) {
            p.cones.most = 0;
        }
        if !may(&[Kind::Ranges, Kind::LavaStairs, Kind::Caldera, Kind::Grabens]) {
            p.lava.flows = 0;
        }
        if !may(&[Kind::Ranges, Kind::Tables, Kind::Hogbacks, Kind::Badlands]) {
            p.slots.most = 0;
        }
    }
}

/// The landforms of a zone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LandParams {
    /// The one of most of the zone.
    pub kind: Kind,
    /// The one behind the contact of the two rocks, if there is one.
    pub second: Option<Kind>,
    /// How large the shapes are: 1 is the size that the landform has by
    /// itself. Mazes of small gullies and one cliff that fills the view come
    /// from the same rules.
    pub size: f32,
    /// The share of the land that is under a sea (`sea.rs`), 0 for none.
    pub sea: f32,
}

impl LandParams {
    /// Sets the values of the terrain steps for this land. The recipe keeps the
    /// values that its dials gave, and `highlands::generate` calls this.
    pub fn set(&self, p: &mut HighlandsParams) {
        if let Some(geo) = p.geology.clone() {
            self.kind.knobs(p, &geo);
        }
        if self.kind == Kind::Pools {
            // The spring runs over each dam, so most of the pools are full.
            p.water.pond_part = p.water.pond_part.max(0.9);
            p.water.full_lake_chance = p.water.full_lake_chance.max(0.8);
        }
    }

    /// The share of the mountains with the ledges of `crags.rs`. The walls of
    /// most landforms are their own, and get no second set of ledges.
    pub fn ledge_share(&self, share: f32) -> f32 {
        match self.kind {
            Kind::Ranges => share.max(0.6),
            Kind::Glacial => 0.5,
            _ => 0.0,
        }
    }

    pub fn describe(&self) -> String {
        let mut out = self.kind.name().to_string();
        if let Some(b) = self.second {
            out += &format!(" and {}", b.name());
        }
        if self.sea > 0.0 {
            out += &format!(" with {:.0}% under a sea", self.sea * 100.0);
        }
        out + &format!(", size {:.1}", self.size)
    }
}

/// Chooses the landforms of a zone, and switches off the extras that do not fit.
/// `force` takes this landform in place of the chosen one (for pictures and
/// tests).
pub fn with_ground(all: &mut HighlandsParams, draw: &Draw, force: Option<Kind>) {
    let Some(geo) = all.geology.clone() else {
        return;
    };
    let pick = |name: &str, rock: Rock, not: Option<Kind>| {
        let weights: Vec<f32> = Kind::ALL
            .iter()
            .map(|k| {
                let beside = not.is_some_and(|n| n == *k || k.whole());
                if beside || k.loose() || k.later() {
                    0.0
                } else {
                    k.fits(rock, &geo)
                }
            })
            .collect();
        // The lands of sand and ice came later. They take their share with a
        // draw of their own, so the other worlds stay as they were.
        if not.is_none() {
            let loose = Kind::ALL.map(|k| if k.loose() { k.fits(rock, &geo) } else { 0.0 });
            let (all, new): (f32, f32) = (weights.iter().sum(), loose.iter().sum());
            if new > 0.0 && hash01(6, 0x512E, geo.seed) < new / (new + all) {
                return Kind::ALL[draw.pick("land.loose", &loose)];
            }
            let later = Kind::ALL.map(|k| if k.later() { k.fits(rock, &geo) } else { 0.0 });
            let new: f32 = later.iter().sum();
            if new > 0.0 && hash01(7, 0x512E, geo.seed) < new / (new + all) {
                return Kind::ALL[draw.pick("land.later", &later)];
            }
        }
        Kind::ALL[draw.pick(name, &weights)]
    };
    let kind = force.unwrap_or_else(|| pick("land.kind", geo.rock, None));
    let second = (!kind.whole() && geo.contact.1 < 800.0)
        .then(|| pick("land.second", geo.other, Some(kind)));
    kind.extras(all);
    let (small, large) = kind.sizes();
    let u = hash01(3, 0x512E, geo.seed);
    let size = small * crate::detmath::exp(u * crate::detmath::ln(large / small));
    let sea = sea::share(kind, &geo);
    all.land = Some(LandParams {
        kind,
        second,
        size,
        sea,
    });
    all.falls.slant_part = 0.62;
    all.falls.leap_width = 1.0;
    // The waves reach this high on the rock.
    all.water.damp_height_m = 1.4;
    // Water over hard rock is clear, and soft rock gives it mud.
    all.water.clear_part = match geo.rock {
        Rock::Mudstone => 0.25,
        Rock::Ironstone | Rock::Sandstone | Rock::Salt | Rock::Gypsum => 0.5,
        _ => 0.75,
    };
}

/// The base of a zone.
pub struct Base {
    pub heights: HeightMap,
    /// How much the gullies of the erosion filter cut at each sample (0 to 1).
    pub gullies: Vec<f32>,
    /// Beds that are cut after the erosion.
    after: Option<Beds>,
    /// The place where the large river comes in, and the land that it drained
    /// before, in square metres. Without it the river of a deep canyon was a
    /// brook.
    pub inflow: Option<([f32; 2], f32)>,
    /// The heights where the layers of its own stack end.
    pub breaks: Option<Vec<f32>>,
    /// How the layers lean, in metres up for each metre to x and to z.
    pub lean: [f32; 2],
    /// A fall as wide as its river.
    pub cataract: Option<crate::cataract::Plan>,
    /// The level of its sea, if the land says it.
    pub sea: Option<f32>,
    /// How deep the sand of the dunes is, for each sample: 255 is half a metre
    /// and more. Empty in the other lands.
    pub sand: Vec<u8>,
}

impl Base {
    /// The last step after the erosion: the beds of the soft rocks.
    pub fn beds(&self, h: f32, x: f32, z: f32) -> f32 {
        self.after.as_ref().map_or(h, |b| b.cut(h, x, z))
    }
}

/// The wall between two landforms reaches at most this far to each side of the
/// contact, in metres, and rises this much for each metre.
const CONTACT_M: f32 = 42.0;
const CONTACT_RISE: f32 = 4.0;

/// Makes the base of a zone. `wind` is the way that the wind blows.
pub fn base(
    land: &LandParams,
    params: &HighlandsParams,
    size: usize,
    spacing: f32,
    wind: [f32; 2],
) -> Base {
    let geo = params.geology.as_ref().expect("a land has basics");
    // The forms work in a world that is `big` times smaller.
    let big = land.size;
    let half = size as f32 * 0.5 * spacing / big;
    let all = Land::new(land.kind, geo, params, half, wind);
    let main = all.form(land.kind);
    let second: Option<(Form, Grid)> = land.second.map(|k| {
        let line = Grid::new(half, |x, z| {
            geo.contact_m(x * big, z * big) / big
                + 26.0 * fbm(x / 60.0, z / 60.0, geo.seed ^ 0xC0A, 2, 2.0, 0.5).value
        });
        (all.form(k), line)
    });
    let river_d = |x: f32, z: f32| all.river_d(x, z);
    let levels = Levels::new(land.kind, half, all.down, all.tall, all.seed, &river_d);
    let mut heights = HeightMap::new(size, spacing);
    let mut gullies = vec![0.0f32; size * size];
    let at = |i: usize| (i as f32 - size as f32 * 0.5) * spacing / big;
    heights
        .data
        .par_chunks_mut(size)
        .zip(gullies.par_chunks_mut(size))
        .enumerate()
        .for_each(|(z, (row, cut))| {
            for (x, (h, g)) in row.iter_mut().zip(cut).enumerate() {
                let p = all.spot(at(x), at(z));
                let side = second.as_ref().map_or(-1e3, |s| s.1.at(p.x, p.z));
                let v = match &second {
                    Some((form, _)) if side > -CONTACT_M => {
                        let mut b = form(p);
                        b[0] = b[0].min(all.valley(p.x, p.z));
                        if side >= CONTACT_M {
                            b
                        } else {
                            let a = main(p);
                            let wide = ((a[0] - b[0]).abs() / CONTACT_RISE).clamp(6.0, CONTACT_M);
                            let t = smoothstep(-wide, wide, side);
                            [
                                a[0] + (b[0] - a[0]) * t,
                                (a[1] + (b[1] - a[1]) * t).min(0.3),
                            ]
                        }
                    }
                    _ => main(p),
                };
                *h = v[0];
                if !levels.is_empty() {
                    *h += levels.at(p.x * 0.6 + p.wx * 0.4, p.z * 0.6 + p.wz * 0.4);
                }
                *h *= big;
                *g = v[1];
            }
        });
    let sand = all.floor.get().map_or(Vec::new(), |floor| {
        let deep = |(i, h): (usize, &f32)| {
            let f = floor.at(at(i % size), at(i / size)) * big;
            ((h - f) * 510.0).clamp(0.0, 255.0) as u8
        };
        heights.data.par_iter().enumerate().map(deep).collect()
    });
    let mud = [Some(land.kind), land.second].contains(&Some(Kind::Badlands));
    let after = mud.then(|| Beds::new(6.5, 0.45, [0.0, 0.0], geo.seed ^ 0xAF7));
    Base {
        heights,
        gullies,
        after,
        inflow: all
            .inlet
            .get()
            .map(|at| (at.map(|v| v * big), inflow_m2(land.kind))),
        lean: {
            let dip = match land.kind {
                Kind::Canyon => -0.35 * geo.dip.min(0.06),
                Kind::Horns => geo.dip.clamp(0.08, 0.42),
                Kind::Hogbacks => geo.dip.clamp(0.34, 0.85),
                _ => geo.dip.min(0.05),
            };
            geo.dip_dir.map(|d| -dip * d)
        },
        breaks: all
            .breaks
            .get()
            .map(|b| b.iter().map(|h| h * big).collect()),
        sand,
        sea: all.sea.get().map(|h| h * big),
        cataract: all
            .cataract
            .get()
            .cloned()
            .map(|p| crate::cataract::Plan { big, ..p }),
    }
}

/// A crest of one sample may stand over both its neighbours by this much, and a
/// wall rises at most this much from one sample to the next, in metres for each
/// metre.
const CREST_M: f32 = 1.7;
const DROP_M: f32 = 8.0;
/// A sample that is this much off the mean of its neighbours is at an edge, and
/// is made a little round.
const EDGE_M: f32 = 0.7;
/// So is a square of four samples that is twisted by this much.
const TWIST_M: f32 = 1.3;

/// Takes ground away from the top of each wall that rises more than `most`
/// metres for each metre. `dress` does this too, but only for a few samples of
/// a wall: one of 700 m stayed as it was.
pub fn no_steeper(map: &mut HeightMap, most: f32) {
    let n = map.size;
    let (side, corner) = (most * map.spacing, most * map.spacing * 1.414);
    let h = &mut map.data;
    for i in n + 1..n * n {
        let x = i % n;
        if x > 0 && x + 1 < n {
            h[i] = h[i]
                .min(h[i - 1] + side)
                .min(h[i - n] + side)
                .min(h[i - n - 1] + corner)
                .min(h[i - n + 1] + corner);
        }
    }
    for i in (0..n * n - n - 1).rev() {
        let x = i % n;
        if x > 0 && x + 1 < n {
            h[i] = h[i]
                .min(h[i + 1] + side)
                .min(h[i + n] + side)
                .min(h[i + n + 1] + corner)
                .min(h[i + n - 1] + corner);
        }
    }
}

/// Makes the walls of a landform fit for a mesh of 1 m: edges that run across
/// the grid get no teeth, no crest is one sample thin, and no wall is sheer.
pub fn dress(map: &mut HeightMap) {
    let (n, spacing) = (map.size, map.spacing);
    let (crest, drop) = (CREST_M * spacing, DROP_M * spacing);
    for pass in 0..5 {
        let old = map.data.clone();
        let changed: usize = map
            .data
            .par_chunks_mut(n)
            .enumerate()
            .filter(|(z, _)| *z > 0 && *z + 1 < n)
            .map(|(z, row)| {
                let (up, here, low) = (
                    &old[(z - 1) * n..z * n],
                    &old[z * n..(z + 1) * n],
                    &old[(z + 1) * n..(z + 2) * n],
                );
                let mut changed = 0;
                for x in 1..n - 1 {
                    let h = here[x];
                    let (a, b, c, d) = (here[x - 1], here[x + 1], up[x], low[x]);
                    let side = a + b + c + d;
                    let mut to = h;
                    let (p, q, r, s) = (up[x - 1], up[x + 1], low[x - 1], low[x + 1]);
                    let twist = (h - a - c + p)
                        .abs()
                        .max((h - b - c + q).abs())
                        .max((h - a - d + r).abs())
                        .max((h - b - d + s).abs());
                    if pass < 3 && ((0.25 * side - h).abs() > EDGE_M || twist > TWIST_M) {
                        let corner = p + q + r + s;
                        to = 0.25 * h + 0.125 * side + 0.0625 * corner;
                    }
                    if pass > 1 {
                        let (e, f) = (p.max(s), q.max(r));
                        let over = a.max(b).min(c.max(d)).min(e).min(f) + crest;
                        to = to.min(over).min(a.min(b).min(c).min(d) + drop);
                    }
                    if to != h {
                        row[x] = to;
                        changed += 1;
                    }
                }
                changed
            })
            .sum();
        if changed == 0 {
            break;
        }
    }
}

/// Finds ways through the thin walls of a zone, for the caves to dig: a window
/// in a fin, a tunnel through the neck of a river loop, a way for a river that
/// goes under a hill. The places come from a fixed list of tries for each seed.
pub fn ways(land: &LandParams, geo: &Geology, h: &HeightMap, made: Vec<Carve>) -> Vec<Carve> {
    let half = h.world_size() * 0.5;
    // The kind, the most, the thinnest and the thickest wall, the least height
    // of rock over the way, and the radius.
    let (kind, most, thick, over, radius) = match land.kind {
        Kind::Fins | Kind::Blades => (CarveKind::Window, 7, (5.0, 34.0), 14.0, 3.4),
        Kind::Towers | Kind::Hogbacks | Kind::Chaos | Kind::Yardangs => {
            (CarveKind::Window, 5, (12.0, 64.0), 13.0, 3.2)
        }
        Kind::Goosenecks | Kind::Maze => (CarveKind::Bridge, 3, (20.0, 170.0), 34.0, 7.5),
        Kind::Cockpit => (CarveKind::Sink, 5, (40.0, 190.0), 24.0, 3.6),
        Kind::LavaStairs | Kind::Ridges => (CarveKind::Tube, 3, (40.0, 200.0), 12.0, 4.0),
        Kind::Inverted | Kind::Domes => (CarveKind::Window, 3, (14.0, 80.0), 15.0, 3.2),
        _ => return made,
    };
    let most = most + made.len();
    let seed = geo.seed ^ 0x0CA2_7E00;
    let mut out = made;
    for t in 0..4000 {
        if out.len() >= most {
            break;
        }
        let u = |s: i32| hash01(t, s, seed);
        let mid = [(u(1) - 0.5) * 1.5 * half, (u(2) - 0.5) * 1.5 * half];
        // Across one of the two sets of cracks, or any way.
        let way = match (u(3) * 3.0) as i32 {
            0 => [-geo.joints[0][1], geo.joints[0][0]],
            1 => [-geo.joints[1][1], geo.joints[1][0]],
            _ => {
                let (s, c) = crate::detmath::sin_cos(u(4) * std::f32::consts::TAU);
                [c, s]
            }
        };
        let at = |s: f32| h.sample_world(mid[0] + way[0] * s, mid[1] + way[1] * s);
        let top = at(0.0);
        // Out to each side to the foot of the wall: where it is low and level.
        let foot = |sign: f32| {
            let mut s = 1.0;
            while s < thick.1 {
                let y = at(sign * s);
                if y < top - over && (at(sign * (s + 2.0)) - y).abs() < 0.9 {
                    return Some((s, y));
                }
                s += 1.0;
            }
            None
        };
        let (Some(a), Some(b)) = (foot(-1.0), foot(1.0)) else {
            continue;
        };
        let long = a.0 + b.0;
        // A window is level. A river and a tube go down.
        let drop = (a.1 - b.1).abs();
        let level = match kind {
            CarveKind::Window => drop < 0.22 * long,
            CarveKind::Bridge => drop < 14.0,
            _ => (1.0..0.4 * long).contains(&drop),
        };
        let place = [
            mid[0] + way[0] * 0.5 * (b.0 - a.0),
            mid[1] + way[1] * 0.5 * (b.0 - a.0),
        ];
        let apart = out.iter().all(|c| {
            let q = c.path[c.path.len() / 2];
            (q[0] - place[0]).hypot(q[2] - place[1]) > 90.0
        });
        if !(thick.0..thick.1).contains(&long) || !level || !apart {
            continue;
        }
        let r = radius * (0.8 + 0.5 * u(5));
        // Past the foot at both ends, so that the way comes out in the open.
        let (from, to) = (-a.0 - 2.0, b.0 + 2.0);
        let n = (long / 6.0).ceil() as usize + 1;
        let path: Vec<[f32; 3]> = (0..=n)
            .map(|i| {
                let f = i as f32 / n as f32;
                let s = from + (to - from) * f;
                // It bends a little on its way.
                let side = 0.05 * long * (u(6) - 0.5) * 4.0 * f * (1.0 - f);
                [
                    mid[0] + way[0] * s - way[1] * side,
                    a.1 + (b.1 - a.1) * f + 0.75 * r,
                    mid[1] + way[1] * s + way[0] * side,
                ]
            })
            .collect();
        // Rock lies over the middle of it.
        let k = path.len() / 2;
        if h.sample_world(path[k][0], path[k][2]) < path[k][1] + 1.6 * r {
            continue;
        }
        let radii = vec![r; path.len()];
        out.push(Carve {
            kind,
            path,
            radii,
            tall_m: None,
        });
    }
    out
}

/// How much smog hangs in the air of a world, as a part of that of the others:
/// a dry world and a world with weak gravity keep little of it, and over a
/// land of real size the far wall has to show.
pub fn air(g: &Geology, land: Option<LandParams>) -> f32 {
    let thin = (0.5 + 0.35 * g.wet + 0.4 * g.gravity.min(1.5)).clamp(0.6, 1.25);
    let far = match land {
        Some(l) => match l.kind {
            k if k.great() => 0.26,
            // Walls of half a kilometre.
            Kind::Glacial => 0.36,
            _ => (1.0 / l.size.max(1.0)).max(0.45),
        },
        None => 1.0,
    };
    thin * far
}

/// How much land the large river drained before it came in, in square metres.
fn inflow_m2(kind: Kind) -> f32 {
    match kind {
        Kind::Goosenecks => 1.6e6,
        // A large river. (The natural width goes with the root of the area.)
        Kind::Canyon => 3.2e8,
        Kind::GreatFall => 9.0e7,
        Kind::Glacial | Kind::LakeStair => 0.7e6,
        _ => 0.6e6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlands::{generate, Zone};
    use crate::recipe::{Base as RecipeBase, ZoneRecipe};

    /// A whole zone on a grid of 4 m: fast, and the shapes are the same.
    fn zone(seed: u32, kind: Kind) -> Zone {
        let r = ZoneRecipe::seeded_with(seed, 0, 0, &RecipeBase::default(), Some(kind));
        generate(r.zone_seed(), 512, 4.0, &r.highlands)
    }

    /// The relief, the share of steep ground, of even ground and of water.
    fn measures(z: &Zone) -> [f32; 4] {
        let mut some: Vec<f32> = z.heights.data.iter().step_by(7).copied().collect();
        some.sort_unstable_by(f32::total_cmp);
        let at = |q: f32| some[((some.len() - 1) as f32 * q) as usize];
        let n = z.heights.size;
        let slopes: Vec<f32> = (0..n * n)
            .map(|i| {
                let (a, b) = z.slope(i % n, i / n);
                a.hypot(b)
            })
            .collect();
        let share = |f: &dyn Fn(f32) -> bool| {
            slopes.iter().filter(|s| f(**s)).count() as f32 / slopes.len() as f32
        };
        let wet = z.water.owner.iter().filter(|o| **o != 0).count() as f32 / (n * n) as f32;
        [
            at(0.99) - at(0.01),
            share(&|s| s > 1.0),
            share(&|s| s < 0.1),
            wet,
        ]
    }

    #[test]
    fn no_wall_is_steeper_than_asked() {
        // A tower of 300 m in one step, and a ramp that is fine as it is.
        let mut m = HeightMap::new(128, 1.0);
        for i in 0..128 * 128 {
            let (x, z) = (i % 128, i / 128);
            m.data[i] = if x > 60 && z > 60 {
                300.0
            } else {
                2.0 * x as f32
            };
        }
        let old = m.data.clone();
        no_steeper(&mut m, 9.0);
        for z in 1..126 {
            for x in 1..126 {
                let i = z * 128 + x;
                assert!((m.data[i] - m.data[i + 1]).abs() < 9.01);
                assert!((m.data[i] - m.data[i + 128]).abs() < 9.01);
                assert!(m.data[i] <= old[i]);
            }
        }
        assert_eq!(m.data[40 * 128 + 40], old[40 * 128 + 40]);
        assert_eq!(m.data[110 * 128 + 110], 300.0);
    }

    #[test]
    fn the_seeds_reach_each_landform_and_none_is_too_common() {
        let mut count = std::collections::HashMap::new();
        for seed in 0..900 {
            let r = ZoneRecipe::seeded(seed, 0, 0, &RecipeBase::default());
            let land = r.highlands.land.expect("a seeded zone has a landform");
            assert_ne!(Some(land.kind), land.second);
            *count.entry(land.kind).or_insert(0) += 1;
        }
        let list: Vec<(Kind, i32)> = Kind::ALL
            .iter()
            .map(|k| (*k, count.get(k).copied().unwrap_or(0)))
            .collect();
        println!("{list:?}");
        for (k, n) in list {
            assert!((8..=99).contains(&n), "{k:?}: {n} of 900");
        }
    }

    #[test]
    fn a_plain_zone_has_no_landform() {
        let r = ZoneRecipe::plain(5, &RecipeBase::default());
        assert!(r.highlands.land.is_none());
    }

    #[test]
    fn a_name_finds_its_landform() {
        for k in Kind::ALL {
            assert_eq!(Kind::by_name(k.name()), Some(k));
            assert_eq!(Kind::by_name(&format!("{k:?}")), Some(k));
        }
    }

    #[test]
    fn each_landform_is_the_same_twice_and_unlike_the_others() {
        let all: Vec<(Kind, [f32; 4])> = Kind::ALL
            .iter()
            .map(|k| {
                let a = zone(40, *k);
                assert!(a.heights.data.iter().all(|h| h.is_finite()), "{k:?}");
                if (*k as usize).is_multiple_of(4) {
                    assert_eq!(a.heights.checksum(), zone(40, *k).heights.checksum());
                }
                (*k, measures(&a))
            })
            .collect();
        for (k, m) in &all {
            println!("{k:?}: {m:.2?}");
            // Mikey raised the most from 750 m on 2026-12-27.
            assert!((25.0..1800.0).contains(&m[0]), "{k:?}: relief {}", m[0]);
        }
        // Worlds differ in how high they are, and in how much of them is a wall,
        // even ground and water.
        for (i, least) in [8.0, 6.0, 4.0, 6.0].into_iter().enumerate() {
            let v = |f: fn(f32, f32) -> f32, from: f32| all.iter().map(|a| a.1[i]).fold(from, f);
            let (lo, hi) = (v(f32::min, f32::MAX), v(f32::max, 0.0));
            assert!(hi > least * lo.max(0.005), "{i}: {lo} to {hi}");
        }
    }

    #[test]
    fn a_landform_keeps_its_promise() {
        // The canyon has its river, the lakes of the stair are many, the ring
        // lake is deep and the maze is full of water.
        let canyon = zone(18, Kind::Goosenecks);
        assert!(canyon
            .water
            .bodies
            .iter()
            .any(|b| b.kind == crate::water::WaterKind::River));
        assert!(measures(&canyon)[0] > 90.0);
        let lakes = |z: &Zone, deep: f32| {
            let some = z.water.bodies.iter();
            some.filter(|b| b.kind == crate::water::WaterKind::Lake && b.max_depth_m > deep)
                .count()
        };
        assert!(lakes(&zone(3, Kind::LakeStair), 6.0) >= 5);
        assert!(lakes(&zone(24, Kind::Caldera), 25.0) >= 1);
        assert!(measures(&zone(1, Kind::Maze))[3] > 0.08);
    }

    #[test]
    fn the_ways_go_through_rock_and_end_in_the_open() {
        for (seed, kind) in [(6, Kind::Fins), (18, Kind::Goosenecks), (4, Kind::Cockpit)] {
            let r = ZoneRecipe::seeded_with(seed, 0, 0, &RecipeBase::default(), Some(kind));
            let z = generate(r.zone_seed(), 2048, 1.0, &r.highlands);
            assert!(!z.carves.is_empty(), "{kind:?}");
            for c in &z.carves {
                let over = |q: &[f32; 3]| z.heights.sample_world(q[0], q[2]) - q[1];
                assert!(over(&c.path[c.path.len() / 2]) > c.radii[0], "{kind:?}");
                for end in [&c.path[0], &c.path[c.path.len() - 1]] {
                    assert!(over(end) < c.radii[0] + 2.0, "{kind:?}: {}", over(end));
                }
            }
        }
    }
}

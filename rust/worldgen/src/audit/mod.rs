//! The world audit (S-214): rules on the data of a zone, with no Godot and
//! no GPU. For each rule, the audit gives the count of faults and the worst
//! place. `audit.md` is the report.
//!
//! The audit makes a zone as the game makes it (`fingerprint::game_zone`),
//! builds the water meshes and the cave meshes with the same code as the
//! game, and checks the result.
//!
//! **The limits are data.** [`RULES`] is the table. Each row has:
//! - `limit`: a measured value over this limit is a fault of the rule.
//!   The audit lists it in `audit.md` as "over".
//! - `gate_count` and `gate_worst`: the most that a run lets pass on any
//!   seed. They are 1.25 times the worst of the seeds 1 to 50 (the nightly
//!   job) on 2026-11-29. `seed_count` and `seed_worst` are the same for
//!   the seeds 1, 7 and 42 (`cargo test`), 1.25 times the numbers of these
//!   three seeds. A zone over a gate fails the test.
//!
//!   How the gates were chosen: the gates are not the limits. A fault that
//!   exists today (the square water edge, S-212, water over a low bank,
//!   props under a lake) is over its limit, so it is listed in `audit.md`.
//!   It is under its gate, so it does not fail the test. A fault that
//!   grows by a quarter, or a new one, does. A gate of 0 is for a rule that
//!   must have no fault. **When a fix makes a number smaller, lower the
//!   gate in the same commit.** S-248 (2026-11-29) lowered the gates of the
//!   five river and bank rules from the numbers after its fix.
//!   S-262 (2026-12-23) set the water, fall and ground rules again from the
//!   seeds 1 to 50 after the nature wave, and gave four cave and rock rules
//!   with a known fault a gate of one place.
//!
//! The other numbers that a rule needs (for example the depth at which the
//! shader shows water) are in [`PARAMS`].
//!
//! The tool is in `tools/README.md` ("World audit").

mod caves;
mod falls;
mod mouths;
mod props;
pub mod recipes;
mod rocks;
mod start;
mod water;
mod ways;

use crate::fingerprint::{game_zone, GameZone};
use crate::smoke::SmokeEdge;
use std::fmt::Write as _;
use std::time::Instant;

/// One rule of the audit.
#[derive(Clone, Copy, Debug)]
pub struct RuleSpec {
    /// The short name. It is the key in the code and in `audit.md`.
    pub id: &'static str,
    /// What the rule checks, and what the number is.
    pub what: &'static str,
    /// The unit of the number.
    pub unit: &'static str,
    /// A number over this is a fault.
    pub limit: f32,
    /// The test fails if more things than this are over the limit
    /// (`u64::MAX`: no gate).
    pub gate_count: u64,
    /// The test fails if the worst number is over this (`INFINITY`: no gate).
    pub gate_worst: f32,
    /// The same two gates for the seeds 1, 7 and 42 ([`BASELINE_SEEDS`]),
    /// which are checked in each `cargo test`. They are tighter: a little
    /// over the numbers of these seeds today.
    pub seed_count: u64,
    pub seed_worst: f32,
}

/// The seeds of `cargo test`. Their gates are `seed_count` and `seed_worst`.
pub const BASELINE_SEEDS: [u32; 3] = [1, 7, 42];

const NO: f32 = f32::INFINITY;

/// The rules, in the order of the report. About the gates: see the module
/// doc.
pub const RULES: &[RuleSpec] = &[
    RuleSpec {
        id: "water_edge_short",
        what: "Lakes and ponds: a shore sample where the data says water (the level is \
               more than `visible_depth_m` over the ground) but the shader shows none: \
               the distance to the nearest sample where it shows water. This is the \
               square water edge of S-212",
        unit: "m",
        limit: 0.5,
        gate_count: 2,
        gate_worst: 1.0,
        seed_count: 0,
        seed_worst: 0.5,
    },
    RuleSpec {
        id: "water_edge_short_river",
        what: "The same for rivers (not near a waterfall)",
        unit: "m",
        limit: 1.0,
        gate_count: 0,
        gate_worst: 1.0,
        seed_count: 0,
        seed_worst: 1.0,
    },
    RuleSpec {
        id: "river_on_wall",
        what: "A river (not in a waterfall) over the ground 12 m away on both \
               sides: it runs on a wall, not in a valley",
        unit: "m",
        limit: 6.0,
        gate_count: 15,
        gate_worst: 10.6,
        seed_count: 0,
        seed_worst: 6.9,
    },
    RuleSpec {
        id: "river_hole",
        what: "A river sample inside the river (not at its shore, not near a \
               waterfall) where the data says water but the mesh draws none: the \
               distance to the nearest drawn water. A step of the river that the \
               mesh left out, with no fall in it",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: 0.0,
        seed_count: 0,
        seed_worst: 0.0,
    },
    RuleSpec {
        id: "water_edge_over",
        what: "Water that the shader shows over ground that the data does not call \
               wet: the distance to the nearest wet sample",
        unit: "m",
        limit: 1.0,
        gate_count: 0,
        gate_worst: 1.0,
        seed_count: 0,
        seed_worst: 1.0,
    },
    RuleSpec {
        id: "water_over_bank",
        what: "The same samples: the depth of the water over the dry ground (water \
               above a low bank)",
        unit: "m",
        limit: 0.15,
        gate_count: 0,
        gate_worst: 0.15,
        seed_count: 0,
        seed_worst: 0.15,
    },
    RuleSpec {
        id: "water_hangs",
        what: "A mesh vertex on a wet sample whose water is deeper than the deepest \
               place of its body (a quad that hangs in the air): the extra depth",
        unit: "m",
        limit: 0.5,
        gate_count: 0,
        gate_worst: 0.5,
        seed_count: 0,
        seed_worst: 0.5,
    },
    RuleSpec {
        id: "water_end_in_air",
        what: "The outer edge of the drawn water (a side of a triangle with no \
               neighbour), each metre of it, not at a waterfall: how high the \
               surface is over the ground there. At a shore it is 0; a sheet that \
               stops in the air is over the limit",
        unit: "m",
        limit: 0.12,
        gate_count: 5,
        gate_worst: 0.62,
        seed_count: 0,
        seed_worst: 0.12,
    },
    RuleSpec {
        id: "water_end_steps",
        what: "The same edge of the drawn water, at a waterfall: how far it is from \
               the lines where the curtain starts and ends. A sheet that ends on \
               whole cells of the grid (a staircase) is over the limit",
        unit: "m",
        limit: 0.1,
        gate_count: 35,
        gate_worst: 64.0,
        seed_count: 5,
        seed_worst: 2.2,
    },
    RuleSpec {
        id: "water_shore_jag",
        what: "The drawn shore line in windows of 6 m: the turns to the left and \
               to the right that cancel (a saw tooth), in half turns. A smooth bay \
               or a point gives about 0",
        unit: "half turns",
        limit: 1.0,
        gate_count: 53,
        gate_worst: 3.1,
        seed_count: 4,
        seed_worst: 1.8,
    },
    RuleSpec {
        id: "water_step",
        what: "A side of a water triangle between a river and other water: the \
               step of the level at the joint, over what the river's slope gives",
        unit: "m",
        limit: 0.4,
        gate_count: 20,
        gate_worst: 1.2,
        seed_count: 0,
        seed_worst: 0.4,
    },
    RuleSpec {
        id: "water_colour_edge",
        what: "A side of a water triangle: the change of the colour (sRGB, 0 to 1) \
               for each metre. A river and a lake of two colours that do not mix \
               show a square edge (S-212)",
        unit: "each m",
        limit: 0.05,
        gate_count: 37,
        gate_worst: 0.26,
        seed_count: 0,
        seed_worst: 0.05,
    },
    RuleSpec {
        id: "lake_floor_wall",
        what: "The longest wall (one step, 3 m or more over the steps beside \
               it) in the floor of a lake that goes straight along the grid: \
               a pass changed the ground in a box",
        unit: "m",
        limit: 8.0,
        gate_count: 5,
        gate_worst: 62.5,
        seed_count: 2,
        seed_worst: 11.3,
    },
    RuleSpec {
        id: "bank_ribs",
        what: "The dry ground to 4 m from a lake: how far four samples of a square \
               are from one plane. A wall that follows the steps of the grid shows \
               as dark ribs",
        unit: "m",
        limit: 1.5,
        gate_count: 665,
        gate_worst: 57.4,
        seed_count: 224,
        seed_worst: 14.8,
    },
    RuleSpec {
        id: "rim_crest",
        what: "The dry ground to 5 m from water: how much a sample is over the mean \
               of its four neighbours. A sharp crest that crosses the grid at an \
               angle has teeth",
        unit: "m",
        limit: 1.0,
        gate_count: 575,
        gate_worst: 28.3,
        seed_count: 455,
        seed_worst: 15.1,
    },
    RuleSpec {
        id: "lake_mouth_dry",
        what: "A lake where a river comes in, 3 m or more from dry ground: how much \
               less than 0.3 m deep it is. It looks like bare ground",
        unit: "m",
        limit: 0.1,
        gate_count: 25,
        gate_worst: 0.4,
        seed_count: 2,
        seed_worst: 0.3,
    },
    RuleSpec {
        id: "water_query",
        what: "The middle of a drawn water triangle (deeper than 5 cm): the \
               drawn level against the level that the bear swims in (`Water::at`). \
               64 if the query finds no water",
        unit: "m",
        limit: 0.05,
        gate_count: 18,
        gate_worst: 64.0,
        seed_count: 0,
        seed_worst: 0.06,
    },
    RuleSpec {
        id: "fall_float",
        what: "Waterfalls: a visible vertex of a sheet that is not in free fall: its height over the water or the ground there (foam in the air)",
        unit: "m",
        limit: 0.7,
        gate_count: 20,
        gate_worst: 1.3,
        seed_count: 3,
        seed_worst: 1.2,
    },
    RuleSpec {
        id: "fall_dry_foam",
        what: "Waterfalls: foam of a pool: the distance to the nearest water (foam on dry ground)",
        unit: "m",
        limit: 2.0,
        gate_count: 0,
        gate_worst: 2.0,
        seed_count: 0,
        seed_worst: 2.0,
    },
    RuleSpec {
        id: "fall_gap",
        what: "Waterfalls: the height between the first or the last row of a sheet and the water that it starts from or ends in",
        unit: "m",
        limit: 0.4,
        gate_count: 8,
        gate_worst: 18.4,
        seed_count: 4,
        seed_worst: 2.2,
    },
    RuleSpec {
        id: "fall_unfed",
        what: "Waterfalls: the distance from the start of a sheet to the river above it, or how much wider than a thread a stream starts on dry ground",
        unit: "m",
        limit: 3.0,
        gate_count: 2,
        gate_worst: 5.2,
        seed_count: 0,
        seed_worst: 3.0,
    },
    RuleSpec {
        id: "fall_no_end",
        what: "Waterfalls: the distance from the end of a sheet to the water below it",
        unit: "m",
        limit: 4.0,
        gate_count: 0,
        gate_worst: 4.0,
        seed_count: 0,
        seed_worst: 4.0,
    },
    RuleSpec {
        id: "fall_torn",
        what: "Waterfalls: the height between two places beside each other on a sheet, for each metre between them (torn water)",
        unit: "m/m",
        limit: 8.0,
        gate_count: 99,
        gate_worst: 21.4,
        seed_count: 0,
        seed_worst: 8.0,
    },
    RuleSpec {
        id: "fall_buried",
        what: "Waterfalls: the middle half of a sheet under the ground (rock that shows through the water): how deep",
        unit: "m",
        limit: 0.1,
        gate_count: 74,
        gate_worst: 6.6,
        seed_count: 60,
        seed_worst: 6.6,
    },
    RuleSpec {
        id: "fall_hole",
        what: "Waterfalls: a place on the course that neither the sheet nor the river mesh draws (a hole in the water): 1 for each",
        unit: "hole",
        limit: 0.5,
        gate_count: 228,
        gate_worst: 1.0,
        seed_count: 50,
        seed_worst: 1.0,
    },
    RuleSpec {
        id: "fall_over_head",
        what: "Waterfalls: how far the water runs down a gentle slope higher than the \
               bear over the ground (the bear walks under it)",
        unit: "m",
        limit: 8.0,
        gate_count: 0,
        gate_worst: 8.0,
        seed_count: 0,
        seed_worst: 8.0,
    },
    RuleSpec {
        id: "ground_spike",
        what: "The ground at a sample over the higher of two neighbours across from each other: a wall one sample thick, or a spike",
        unit: "m",
        limit: 3.0,
        gate_count: 240,
        gate_worst: 59.0,
        seed_count: 40,
        seed_worst: 13.5,
    },
    RuleSpec {
        id: "ground_sheer",
        what: "Two neighbour samples of the ground (1 m apart) with a step of more than 15 m between them: a slab",
        unit: "m",
        limit: 15.0,
        // 2026-12-22, seeds 1 to 30. Most slabs are where a river cuts a hill,
        // or a cliff of the landscape. Lower the gate when they go.
        gate_count: 430,
        gate_worst: 100.0,
        seed_count: 122,
        seed_worst: 46.0,
    },
    RuleSpec {
        id: "scatter_float",
        what: "A prop whose base is above the lowest ground under its footprint",
        unit: "m",
        limit: 0.25,
        gate_count: 47,
        gate_worst: 0.83,
        seed_count: 34,
        seed_worst: 0.699,
    },
    RuleSpec {
        id: "scatter_buried",
        what: "A prop whose top (base plus its height) is below the ground at its \
               centre (it lies under the ground)",
        unit: "m",
        limit: 0.05,
        gate_count: 5,
        gate_worst: 1.27,
        seed_count: 4,
        seed_worst: 0.792,
    },
    RuleSpec {
        id: "scatter_under_water",
        what: "A prop whose top (base plus its height) is below the water surface",
        unit: "m",
        limit: 0.05,
        gate_count: 186414,
        gate_worst: 240.0,
        seed_count: 114333,
        seed_worst: 108.0,
    },
    RuleSpec {
        id: "obstacle_float",
        what: "An obstacle above the ground at its place (a pit lid is allowed its \
               pit depth)",
        unit: "m",
        limit: 0.3,
        gate_count: 18,
        gate_worst: 3.0,
        seed_count: 18,
        seed_worst: 2.99,
    },
    RuleSpec {
        id: "obstacle_buried",
        what: "An obstacle below the ground at its place",
        unit: "m",
        limit: 0.5,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "obstacle_in_water",
        what: "The water depth at an obstacle (none stands in water since 2026-12-20, \
               stepping stones too)",
        unit: "m",
        limit: 0.1,
        gate_count: 0,
        gate_worst: 0.1,
        seed_count: 0,
        seed_worst: 0.1,
    },
    RuleSpec {
        id: "cave_open_edge",
        what: "A triangle edge of the cave meshes that has no neighbour and is not \
               at a mouth rim (a hole or a seam between chunks): the distance from \
               the rim ring, cut at 64 m",
        unit: "m",
        limit: 0.5,
        // 2026-12-22: 0 on 11 seeds (plain and seeded). Two causes went:
        // the ground rule took vertices of thin walls (`cave_mesh.rs`), and
        // an entrance tunnel crossed a gorge (`dig_entry`).
        gate_count: 0,
        gate_worst: 0.5,
        seed_count: 0,
        seed_worst: 0.5,
    },
    RuleSpec {
        id: "cave_way_closed",
        what: "The longest part of a cave tunnel with only rock in the middle \
               (S-259): the bear cannot get through",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: 0.0,
        seed_count: 0,
        seed_worst: 0.0,
    },
    RuleSpec {
        id: "cave_double_face",
        what: "A triangle edge of the cave meshes that more than 2 triangles share \
               (a double face at a chunk seam): the extra triangles",
        unit: "tris",
        limit: 0.5,
        // The cave rework (2026-12-19): more mesh, more double faces.
        // The second cave pass (2026-12-20): the rough rock, the rock
        // layers and the new rock forms make thin folds that Surface Nets
        // pinches: 279 to 540 on seeds 1, 7 and 42 (was up to 180).
        // 2026-12-20, caves past the smoke wall: the mesh splits each
        // voxel face whose corners change sign all around (a saddle), so
        // no two sheets touch at an edge. 50 seeds give 14 at most.
        // 2026-12-22: the split makes more passes. 12 seeds give 0.
        gate_count: 4,
        gate_worst: 4.0,
        seed_count: 4,
        seed_worst: 2.5,
    },
    RuleSpec {
        id: "cave_form_edge",
        what: "An end of the rimstone sheet or of a crystal that is in the cave air, \
               not in the rock (a hole shows beside it): its distance from the rock",
        unit: "m",
        limit: 0.05,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "cave_water_edge",
        what: "An end of a cave water surface in the open air that still shows (a plate \
               past its shore): its shore value",
        unit: "m",
        limit: 0.05,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "cave_water_ghost",
        what: "A cave water surface that shows where the bear finds no water: its \
               distance from the shore",
        unit: "m",
        limit: 0.3,
        gate_count: 1,
        gate_worst: 0.45,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "cave_shore_line",
        what: "The line where cave water starts to show, against the true shore of the \
               cave field (a shore with scallops): the field at the line",
        unit: "m",
        limit: 0.15,
        // Seeded 7 has 3 sharp bends, at most 0.20 m off. The old shore
        // had up to 20 places and 0.37 m there.
        gate_count: 4,
        gate_worst: 0.25,
        seed_count: 4,
        seed_worst: 0.25,
    },
    RuleSpec {
        id: "cave_rim_gap",
        what: "A hole sample of a cave mouth (the terrain has a hole there) with no \
               cave mesh vertex near it: the horizontal distance to the nearest vertex",
        unit: "m",
        limit: 1.5,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "cave_rim_step",
        what: "A vertex of the cave mesh in the ring under the terrain edge of a mouth that is \
               above the terrain (it shows as a step or a pale patch): its height over \
               the heightmap",
        unit: "m",
        limit: 0.02,
        gate_count: 0,
        gate_worst: 0.0,
        seed_count: 0,
        seed_worst: 0.0,
    },
    RuleSpec {
        id: "mouth_outline_jag",
        what: "A point of the line that cuts the terrain at a cave mouth, by the edge value \
               that the terrain shader reads: how far the line is from an even one",
        unit: "m",
        limit: 0.35,
        // 2026-12-22: 50 seeds give 30 and 0.92 m at most. The hole bits
        // before gave 158 and 269 on seeds 3 and 5 (seeded), now 1 and 5.
        gate_count: 60,
        gate_worst: 1.2,
        seed_count: 30,
        seed_worst: 0.95,
    },
    RuleSpec {
        id: "mouth_ring_gap",
        what: "The same line where the terrain is drawn with triangles of 2, 4 and 8 m: the \
               open slit between the terrain and the rim mesh, seen from the nearest place \
               that draws such triangles",
        unit: "px",
        limit: 3.0,
        // 2026-12-22: 50 plain seeds give 111 and 15.1 px at most. Seed 27
        // (seeded) has 47.8 px at (258, 41), at the foot of a cliff with a
        // waterfall: not solved, no sky seen there from four sides.
        gate_count: 150,
        gate_worst: 50.0,
        seed_count: 32,
        // Seed 7 has a new mouth at (-170, -446) since S-261: 12.0 px.
        seed_worst: 15.0,
    },
    RuleSpec {
        id: "mouth_open_top",
        what: "The length of the open ground on the line into a hillside mouth, in widths of \
               the tunnel: a long one is a trench or a pit with no rock over the way in",
        unit: "widths",
        limit: 2.5,
        // 2026-12-23 (S-261): 50 plain seeds give 3 and 3.08 at most.
        gate_count: 5,
        gate_worst: 4.0,
        seed_count: 4,
        seed_worst: 3.7,
    },
    RuleSpec {
        id: "start_slope",
        what: "The slope of the ground at the start point (rise over run, 2 m around)",
        unit: "",
        limit: 0.35,
        gate_count: 2,
        gate_worst: 0.709,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "start_wet",
        what: "The deepest water within 3 m of the start point",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "start_in_cave_hole",
        what: "A cave hole or its band within 4 m of the start point (1 if yes)",
        unit: "",
        limit: 0.5,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "start_obstacle_gap",
        what: "An obstacle nearer to the start point than `clear_start_m`: the \
               missing distance",
        unit: "m",
        limit: 0.5,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_float",
        what: "Rock forms: a part of a near mesh whose lowest vertex is not under \
               the ground (a rock that floats): its height over the ground",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_open_edges",
        what: "Rock forms: the edges of a near mesh that have one triangle only \
               (a hole in the rock), for each form",
        unit: "edges",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_wet",
        what: "Rock forms: the vertices at the foot of a form (less than 1 m over \
               the ground) that stand in water, for each form (not the towers of a lake)",
        unit: "vertices",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_keep_out",
        what: "Rock forms: a form that reaches into the room of a cave mouth or the \
               start point: the overlap",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_triangles",
        what: "Rock forms: the near triangles of all forms of the zone, in \
               thousands (the budget for the Intel GPU)",
        unit: "k",
        limit: 400.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_prop_inside",
        what: "Rock forms: a scatter prop inside a form: how deep a point at 0.4 of \
               the height of the prop is in the rock",
        unit: "m",
        limit: 0.05,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_foot_gap",
        what: "Rock forms: a foot of a form (the leg of an arch, a hoodoo, an end \
               of a bridge) that does not stand in the ground: the distance from the \
               rock to a point 0.3 m under the ground at the foot",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_lost_part",
        what: "Rock forms: a part that the mesh dropped because it hung in the air \
               (a neck that the weather cut through): the \
               side of a cube with the volume of its box",
        unit: "m",
        limit: 1.5,
        gate_count: 1,
        gate_worst: 2.3,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_far_step",
        what: "Rock forms: the change between the near and the far mesh: the most \
               that a vertex over the ground is away from the surface of the \
               other mesh (1 m is about 4 pixels at 220 m)",
        unit: "m",
        limit: 2.0,
        gate_count: 1,
        gate_worst: 3.8,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_seam",
        what: "Rock forms: the part of rock colour in a vertex on the ground line \
               (less than 5 cm from it): 0 is the colour of the ground, 1 a hard \
               line round the foot",
        unit: "part",
        limit: 0.35,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_foot_light",
        what: "Rock forms: the part of the faces at the foot (to 1 m over the \
               ground) with a drawn normal more than 45 degrees off the face: \
               there the sun light and the shadow map disagree (stripes, dark \
               shards)",
        unit: "%",
        limit: 20.0,
        // Two arches of seeded 1 and one of plain 42 stand on a steep ledge.
        gate_count: 2,
        gate_worst: 46.0,
        seed_count: 1,
        seed_worst: NO,
    },
    RuleSpec {
        id: "rock_buried",
        what: "Rock forms: a form that hardly shows: how much its highest point \
               is lower than 0.75 m over the ground",
        unit: "m",
        limit: 0.0,
        gate_count: 0,
        gate_worst: NO,
        seed_count: 0,
        seed_worst: NO,
    },
];

/// The numbers that the rules need (not limits).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// The shader shows water where the depth that it reads is more than
    /// this, in metres. `water.gdshader` fades the water from 0 to
    /// `shore_fade_m` (0.15): this is half of the fade.
    pub visible_depth_m: f32,
    /// Distances over this are cut to it, in metres.
    pub max_distance_m: f32,
    /// The half width of a scatter footprint: this part of half the scale.
    pub footprint_part: f32,
    /// Around a pit of an obstacle (ash crust, sinking sand) the water rules
    /// look away: the pit is dug after the water is made. This is the
    /// extra distance from the pit radius, in metres.
    pub pit_margin_m: f32,
}

pub const PARAMS: Params = Params {
    visible_depth_m: 0.075,
    max_distance_m: 64.0,
    footprint_part: 0.8,
    pit_margin_m: 3.0,
};

/// A place in the zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub z: f32,
    /// What is there, in a few words.
    pub note: String,
}

/// The result of one rule on one zone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finding {
    /// The number of things that the rule looked at.
    pub checked: u64,
    /// The number of them over the limit.
    pub over: u64,
    /// The mean of all measured numbers.
    pub mean: f32,
    /// The largest number.
    pub worst: f32,
    pub place: Option<Place>,
    /// The first things over the limit (`LISTED` at most), for `--list`.
    pub list: Vec<(f32, Place)>,
}

/// The bear dies this far in the smoke, in metres
/// (`BfSmokeEdge::max_depth_m`).
const SMOKE_DEPTH_M: f32 = 45.0;
/// The directions in which the audit knows the front of the smoke wall.
const FRONTS: usize = 64;

/// How far the bear can come in each direction, in metres: the farthest that
/// the front of the smoke wall goes in the first 20 minutes, and the way into
/// the smoke.
fn reach(g: &GameZone) -> Vec<f32> {
    let half = g.zone.heights.size as f32 * g.zone.heights.spacing * 0.5;
    let edge = SmokeEdge::new(i64::from(g.zone.seed), half, g.recipe.smoke);
    (0..FRONTS)
        .map(|k| {
            let angle = k as f32 / FRONTS as f32 * std::f32::consts::TAU;
            let front = |t: i32| edge.sample(angle, t as f32 * 30.0).front_m;
            (0..40).map(front).fold(0.0, f32::max) + SMOKE_DEPTH_M
        })
        .collect()
}

/// The most places that a finding lists.
const LISTED: usize = 4000;

/// Collects the numbers of one rule.
pub(crate) struct Acc {
    id: &'static str,
    limit: f32,
    sum: f64,
    f: Finding,
}

impl Acc {
    pub(crate) fn new(id: &'static str) -> Self {
        let spec = RULES
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("no rule {id}"));
        Self {
            id,
            limit: spec.limit,
            sum: 0.0,
            f: Finding {
                worst: f32::MIN,
                ..Finding::default()
            },
        }
    }

    /// Adds one number. `place` runs only if the number is the worst so far.
    pub(crate) fn see(&mut self, value: f32, place: impl Fn() -> Place) {
        self.f.checked += 1;
        self.sum += f64::from(value);
        if value > self.limit {
            self.f.over += 1;
            if self.f.list.len() < LISTED {
                let p = place();
                self.f.list.push((value, p.clone()));
                if value > self.f.worst || (value == self.f.worst && self.f.place.is_none()) {
                    self.f.worst = value;
                    self.f.place = Some(p);
                } else if value == self.f.worst
                    && self
                        .f
                        .place
                        .as_ref()
                        .is_some_and(|q| (p.x, p.z) < (q.x, q.z))
                {
                    self.f.place = Some(p);
                }
                return;
            }
        }
        if value > self.f.worst {
            self.f.worst = value;
            self.f.place = Some(place());
        } else if value == self.f.worst {
            // The same number: the place with the smaller (x, z) wins, so
            // the report is the same in each run.
            let p = place();
            if self
                .f
                .place
                .as_ref()
                .is_none_or(|q| (p.x, p.z) < (q.x, q.z))
            {
                self.f.place = Some(p);
            }
        }
    }

    /// Joins the result of another thread.
    pub(crate) fn merge(&mut self, other: Acc) {
        self.f.checked += other.f.checked;
        self.f.over += other.f.over;
        self.f.list.extend(other.f.list);
        self.sum += other.sum;
        let key = |p: &Option<Place>| p.as_ref().map(|p| (p.x, p.z));
        let better = other.f.worst > self.f.worst
            || (other.f.worst == self.f.worst
                && other.f.place.is_some()
                && (self.f.place.is_none() || key(&other.f.place) < key(&self.f.place)));
        if better {
            self.f.worst = other.f.worst;
            self.f.place = other.f.place;
        }
    }

    pub(crate) fn finish(mut self) -> (&'static str, Finding) {
        if self.f.checked == 0 {
            self.f.worst = 0.0;
        } else {
            self.f.mean = (self.sum / self.f.checked as f64) as f32;
        }
        (self.id, self.f)
    }
}

/// The audit of one seed.
#[derive(Clone, Debug)]
pub struct SeedAudit {
    pub seed: u32,
    /// One finding for each rule of [`RULES`], in the same order.
    pub findings: Vec<Finding>,
    /// How far the bear can come, in `FRONTS` directions.
    reach: Vec<f32>,
    /// The seconds to make the zone, and to run the rules.
    pub zone_s: f32,
    pub audit_s: f32,
    /// A few numbers about the zone: (name, value).
    pub facts: Vec<(&'static str, String)>,
}

impl SeedAudit {
    fn in_reach(&self, p: &Place) -> bool {
        let part = p.z.atan2(p.x) / std::f32::consts::TAU;
        let k = (part.rem_euclid(1.0) * FRONTS as f32).round() as usize % FRONTS;
        self.reach.get(k).is_none_or(|r| p.x.hypot(p.z) < *r)
    }

    /// The finding of a rule.
    pub fn finding(&self, id: &str) -> &Finding {
        let i = RULES.iter().position(|r| r.id == id).expect("rule");
        &self.findings[i]
    }

    /// The rules that are over their gate, as lines of text.
    pub fn gate_faults(&self) -> Vec<String> {
        let mut out = Vec::new();
        let baseline = BASELINE_SEEDS.contains(&self.seed);
        for (r, f) in RULES.iter().zip(&self.findings) {
            let (gate_count, gate_worst) = if baseline {
                (r.seed_count, r.seed_worst)
            } else {
                (r.gate_count, r.gate_worst)
            };
            if f.over > gate_count || (f.over > 0 && f.worst > gate_worst) {
                out.push(format!(
                    "seed {}: {} has {} over the limit {} (gate {}), worst {:.3} {} (gate {}) at {}",
                    self.seed,
                    r.id,
                    f.over,
                    r.limit,
                    gate_text(gate_count),
                    f.worst,
                    r.unit,
                    gate_worst,
                    f.place.as_ref().map_or(String::new(), place_text),
                ));
            }
        }
        out
    }
}

fn place_text(p: &Place) -> String {
    format!("({:.0}, {:.0}) {}", p.x, p.z, p.note)
}

fn gate_text(n: u64) -> String {
    if n == u64::MAX {
        "none".into()
    } else {
        n.to_string()
    }
}

/// Runs only the waterfall rules: quick, for work on the falls.
pub fn audit_falls(g: &GameZone) -> Vec<(&'static str, Finding)> {
    falls::run(g, &mut Vec::new())
}

/// Runs all rules on a zone that was made as the game makes it.
pub fn audit_zone(seed: u32, g: &GameZone, zone_s: f32) -> SeedAudit {
    audit_part(seed, g, zone_s, None)
}

/// Runs the rules of one part (`water`, `falls`, `props`, `caves`, `ways`,
/// `start` or `rocks`), or all of them. The other rules show nothing.
pub fn audit_part(seed: u32, g: &GameZone, zone_s: f32, only: Option<&str>) -> SeedAudit {
    let t = Instant::now();
    let on = |part: &str| only.is_none_or(|o| o == part);
    let mut facts = Vec::new();
    let mut found: Vec<(&'static str, Finding)> = Vec::new();
    if on("water") {
        found.extend(water::run(g, &mut facts));
    }
    if on("falls") {
        found.extend(falls::run(g, &mut facts));
    }
    let forms = (on("props") || on("rocks"))
        .then(|| crate::rocks::place(&g.zone, Some(&g.caves), &g.obstacles, &g.recipe));
    if let (true, Some(forms)) = (on("props"), &forms) {
        found.extend(props::run(g, forms, &mut facts));
    }
    if on("caves") {
        found.extend(caves::run(g, &mut facts));
    }
    if on("caves") || on("ways") {
        found.extend(ways::run(g, &mut facts));
    }
    if on("start") {
        found.extend(start::run(g, &mut facts));
    }
    if let (true, Some(forms)) = (on("rocks"), &forms) {
        found.extend(rocks::run(g, forms, &mut facts));
    }
    let findings = RULES
        .iter()
        .map(|r| {
            found
                .iter()
                .find(|(id, _)| *id == r.id)
                .map(|(_, f)| f.clone())
                .unwrap_or_else(|| {
                    assert!(only.is_some(), "rule {} was not run", r.id);
                    Finding::default()
                })
        })
        .collect();
    SeedAudit {
        seed,
        reach: reach(g),
        findings,
        zone_s,
        audit_s: t.elapsed().as_secs_f32(),
        facts,
    }
}

/// Makes the zone of a seed as the game makes it and runs all rules.
/// Audits the seeded zone of a seed (the recipe, `plan/variety.md`).
pub fn audit_seeded(seed: u32) -> SeedAudit {
    audit_seeded_part(seed, None)
}

/// The same for one part of the rules (`audit_part`).
pub fn audit_seeded_part(seed: u32, only: Option<&str>) -> SeedAudit {
    let t = Instant::now();
    let recipe = crate::recipe::ZoneRecipe::seeded(seed, 0, 0, &crate::recipe::Base::default());
    let g = crate::fingerprint::game_zone_of(&recipe);
    let zone_s = t.elapsed().as_secs_f32();
    audit_part(seed, &g, zone_s, only)
}

pub fn audit_seed(seed: u32) -> SeedAudit {
    audit_seed_part(seed, None)
}

/// The same for one part of the rules (`audit_part`).
pub fn audit_seed_part(seed: u32, only: Option<&str>) -> SeedAudit {
    let t = Instant::now();
    let g = game_zone(seed);
    let zone_s = t.elapsed().as_secs_f32();
    audit_part(seed, &g, zone_s, only)
}

/// Writes `audit.md`: the gate, a summary table for all seeds, then one
/// table for each seed.
pub fn report(audits: &[SeedAudit]) -> String {
    let mut out = String::from("# World audit\n\n");
    let _ = writeln!(
        out,
        "Seeds: {}. Zones as the game makes them (size 2048, spacing 1.0, defaults, caves on). \
         \"Over\" is the count of measured things over the limit of the rule. \
         The rules and the limits are in `rust/worldgen/src/audit/mod.rs`.\n",
        audits
            .iter()
            .map(|a| a.seed.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let faults: Vec<String> = audits.iter().flat_map(SeedAudit::gate_faults).collect();
    if faults.is_empty() {
        out.push_str("Gate: **pass** (no rule is over its gate).\n\n");
    } else {
        out.push_str("Gate: **FAIL**\n\n");
        for f in &faults {
            let _ = writeln!(out, "- {f}");
        }
        out.push('\n');
    }

    out.push_str("## Summary: the worst seed of each rule\n\n");
    out.push_str(
        "| Rule | Limit | Gate: count, worst (seeds 1, 7, 42) | Seeds with a fault | Most over | Worst | Worst seed and place |\n\
         |---|---|---|---|---|---|---|\n",
    );
    for (i, r) in RULES.iter().enumerate() {
        let with = audits.iter().filter(|a| a.findings[i].over > 0).count();
        let most = audits.iter().map(|a| a.findings[i].over).max().unwrap_or(0);
        let worst = audits.iter().max_by(|a, b| {
            a.findings[i]
                .worst
                .partial_cmp(&b.findings[i].worst)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let (w, wp) = worst.map_or((0.0, String::new()), |a| {
            let f = &a.findings[i];
            (
                f.worst,
                format!(
                    "seed {} {}",
                    a.seed,
                    f.place.as_ref().map_or(String::new(), place_text)
                ),
            )
        });
        let num = |v: f32| {
            if v.is_finite() {
                v.to_string()
            } else {
                "none".to_string()
            }
        };
        let gate_w = format!("{} ({})", num(r.gate_worst), num(r.seed_worst));
        let gate_c = format!("{} ({})", gate_text(r.gate_count), gate_text(r.seed_count));
        let _ = writeln!(
            out,
            "| `{}` | {} {} | {gate_c} / {gate_w} | {with}/{} | {most} | {w:.3} | {wp} |",
            r.id,
            r.limit,
            r.unit,
            audits.len(),
        );
    }

    let _ = writeln!(
        out,
        "\n## In reach: only the places before the smoke wall\n\n\
         The smoke kills the bear past that. The worst place of the tables above can be \
         where nobody goes. From the first {LISTED} faults of each seed.\n\n\
         | Rule | Seeds with a fault | Faults | Worst | Worst seed and place |\n|---|---|---|---|---|"
    );
    for (i, r) in RULES.iter().enumerate() {
        let near = |a: &SeedAudit| {
            let list = a.findings[i].list.iter();
            list.filter(|(_, p)| a.in_reach(p))
                .cloned()
                .collect::<Vec<_>>()
        };
        let all: Vec<(u32, Vec<(f32, Place)>)> = audits.iter().map(|a| (a.seed, near(a))).collect();
        let worst = all
            .iter()
            .flat_map(|(s, v)| v.iter().map(move |f| (*s, f)))
            .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        if let Some((seed, (w, p))) = worst {
            let _ = writeln!(
                out,
                "| `{}` | {}/{} | {} | {w:.3} {} | seed {seed} {} |",
                r.id,
                all.iter().filter(|a| !a.1.is_empty()).count(),
                audits.len(),
                all.iter().map(|a| a.1.len()).sum::<usize>(),
                r.unit,
                place_text(p)
            );
        }
    }

    for a in audits {
        let _ = writeln!(
            out,
            "\n## Seed {}\n\nZone {:.1} s, audit {:.1} s. {}\n",
            a.seed,
            a.zone_s,
            a.audit_s,
            a.facts
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("; ")
        );
        out.push_str(
            "| Rule | Checked | Over | Mean | Worst | Place of the worst |\n|---|---|---|---|---|---|\n",
        );
        for (r, f) in RULES.iter().zip(&a.findings) {
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {:.3} | {:.3} {} | {} |",
                r.id,
                f.checked,
                f.over,
                f.mean,
                f.worst,
                r.unit,
                f.place.as_ref().map_or(String::new(), place_text)
            );
        }
    }
    out.push_str("\n## The rules\n\n");
    for r in RULES {
        let _ = writeln!(out, "- `{}` ({}): {}", r.id, r.unit, r.what);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_table_is_sound() {
        let mut ids: Vec<&str> = RULES.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), RULES.len(), "two rules have the same id");
        for r in RULES {
            assert!(r.limit.is_finite(), "{} has no limit", r.id);
            assert!(!r.what.is_empty() && !r.id.is_empty());
        }
    }

    #[test]
    fn the_worst_place_is_the_same_in_each_run() {
        let place = |x: f32| Place {
            x,
            z: 0.0,
            note: String::new(),
        };
        let mut a = Acc::new("start_wet");
        a.see(2.0, || place(5.0));
        a.see(2.0, || place(3.0));
        a.see(1.0, || place(1.0));
        let mut b = Acc::new("start_wet");
        b.see(2.0, || place(4.0));
        a.merge(b);
        let (_, f) = a.finish();
        assert_eq!(f.worst, 2.0);
        assert_eq!(f.place.map(|p| p.x), Some(3.0));
        assert_eq!(f.checked, 4);
        assert_eq!(f.over, 4, "the limit of start_wet is 0");
    }

    #[test]
    fn a_gate_catches_a_new_fault() {
        let mut a = SeedAudit {
            seed: 0,
            reach: Vec::new(),
            findings: vec![Finding::default(); RULES.len()],
            zone_s: 0.0,
            audit_s: 0.0,
            facts: Vec::new(),
        };
        assert!(a.gate_faults().is_empty());
        let i = RULES.iter().position(|r| r.id == "start_wet").unwrap();
        a.findings[i].over = 1;
        a.findings[i].worst = 0.4;
        let faults = a.gate_faults();
        assert_eq!(faults.len(), 1);
        assert!(faults[0].contains("start_wet"));
        assert!(report(&[a]).contains("Gate: **FAIL**"));
    }

    /// Audits seeds 1, 7 and 42 as the game makes the zones (about 6 s for
    /// each seed in a release build) and fails if a rule is over its gate.
    /// Set `BF_AUDIT_OUT` to a file name to keep `audit.md`.
    #[test]
    fn seeds_1_7_42_are_inside_the_gates() {
        let audits: Vec<SeedAudit> = BASELINE_SEEDS.iter().map(|&s| audit_seed(s)).collect();
        let text = report(&audits);
        if let Ok(path) = std::env::var("BF_AUDIT_OUT") {
            std::fs::write(path, &text).expect("write the audit");
        }
        let faults: Vec<String> = audits.iter().flat_map(SeedAudit::gate_faults).collect();
        assert!(
            faults.is_empty(),
            "The world audit is over a gate (S-214). If a fix made a number \
             smaller, lower the gate in RULES. If a number grew, find out why.\n{}",
            faults.join("\n")
        );
        // The audit must see the known fault of S-212 as a number.
        let short = audits
            .iter()
            .map(|a| a.finding("water_edge_short_river").checked)
            .sum::<u64>();
        assert!(
            short > 1000,
            "the water edge rule checked only {short} samples"
        );
    }
}

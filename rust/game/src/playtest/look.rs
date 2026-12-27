//! The Look tour, the parts without Godot (S-215, `plan/diagnostics.md`,
//! "Finding bugs"). The node is `crate::look_tour::BfLookTour`.
//!
//! This module picks, from the data of a zone, one camera view for each
//! kind of thing (a steep shore, a river mouth, a deep chamber, each
//! obstacle ...). It also holds the image numbers (brightness, change
//! between frames) and the text of the report. Everything here is pure
//! and seeded: the same zone always gives the same views.

use bf_worldgen::caves::{Caves, MouthKind, NodeKind, RoomKind, TOUR_REACH_M};
use bf_worldgen::obstacles::{Kind, KIND_NAMES};
use bf_worldgen::water::WaterKind;
use bf_worldgen::{Obstacle, Zone};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::fmt::Write;

/// Views of water and falls look at places nearer to the centre than this,
/// in metres (the same radius as the Water view test).
pub const NEAR_CENTRE_M: f32 = 580.0;

/// The eight horizontal directions of the view tables (no `sin`, no `cos`).
const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
const DIRS8: [[f32; 2]; 8] = [
    [1.0, 0.0],
    [H, H],
    [0.0, 1.0],
    [-H, H],
    [-1.0, 0.0],
    [-H, -H],
    [0.0, -1.0],
    [H, -H],
];

/// What the tour knows about one kind of view.
#[derive(Clone, Debug, PartialEq)]
pub struct KindSpec {
    /// The short name, used in file names.
    pub id: String,
    /// A title for the report.
    pub title: String,
    /// What must be true in the picture.
    pub must: String,
    /// The picture must not change between the frames of a burst (the
    /// kind has no water, smoke or moving part).
    pub still: bool,
    /// The picture must be darker than this (mean brightness, 0 to 255).
    pub max_brightness: Option<f32>,
}

pub(super) fn spec(id: &str, title: &str, must: &str, still: bool, max: Option<f32>) -> KindSpec {
    KindSpec {
        id: id.to_string(),
        title: title.to_string(),
        must: must.to_string(),
        still,
        max_brightness: max,
    }
}

/// All kinds of view, in the order of the tour.
pub fn kinds() -> Vec<KindSpec> {
    let mut out = vec![
        spec(
            "shore_steep",
            "Steep shore",
            "The water edge follows the ground in a smooth line, with no square steps. The water meets the bank with no gap and no sky under it.",
            false,
            None,
        ),
        spec(
            "shore_flat",
            "Flat shore",
            "The edge of the water is soft and follows the ground. No square quads, no hard line, no bank that floats above the water.",
            false,
            None,
        ),
        spec(
            "shore_steep_land",
            "Steep shore from the land",
            "The same shore as shore_steep, seen from the bank: the water edge follows the ground with no square steps, and no flat plate of water lies over the slope.",
            false,
            None,
        ),
        spec(
            "shore_flat_land",
            "Flat shore from the land",
            "The same shore as shore_flat, seen from the bank: a soft edge that follows the ground, no square quads.",
            false,
            None,
        ),
        spec(
            "river_mouth",
            "River mouth",
            "The river joins the lake or the ground with no step, no wall and no gap. Both water levels agree at the joint.",
            false,
            None,
        ),
        spec(
            "rapids",
            "Rapids",
            "White water on a river with a drop. The banks follow the ground. No hole in the water.",
            false,
            None,
        ),
        spec(
            "tall_fall",
            "Tall fall",
            "A fall from a lip to a pool with mist. No gap between the curtain and the rock, and the pool is level.",
            false,
            None,
        ),
        spec(
            "tall_fall_wide",
            "Tall fall, wide",
            "The tall fall from far, with its lip, its pool and the ground around it. The curtain meets the rock and the pool, with no gap.",
            false,
            None,
        ),
        spec(
            "fall_lip",
            "Fall, from its lip",
            "The river goes over the lip as one body of water: no edge, step or gap between the river and the fall.",
            false,
            None,
        ),
        spec(
            "fall_foot",
            "Fall, at its foot",
            "The water lands in a pool or on rock, with foam that thins out. No foam on dry ground or in the air, no cut edge.",
            false,
            None,
        ),
        spec(
            "cave_mouth",
            "Cave mouth from outside",
            "A dark opening in a hill. The rim looks like the ground, with no gap and no sky in the rock.",
            true,
            None,
        ),
        spec(
            "cave_mouth_above",
            "Cave mouth from above",
            "The same mouth as cave_mouth, seen from above and outside: the rim looks like the ground around it, with no gap, no hard ring and no sky in the rock.",
            true,
            None,
        ),
        spec(
            "cave_mouths",
            "Cave with the most ways in",
            "The cave system with the most hillside mouths: its tightest group of mouths, from up and outside. Each mouth is a dark opening in a slope or a cliff.",
            true,
            None,
        ),
        spec(
            "cave_face_1",
            "Cave mouth face at eye height",
            "The widest cut of the cave system with the most hillside mouths, at eye height from in front: a rock face with a dark opening and rock over it.",
            true,
            None,
        ),
        spec(
            "cave_face_2",
            "Second cave mouth face at eye height",
            "The second widest cut of the same system, at eye height: a rock face with a dark opening and rock over it.",
            true,
            None,
        ),
        spec(
            "cave_face_3",
            "Third cave mouth face at eye height",
            "The third widest cut of the same system, at eye height: a rock face with a dark opening and rock over it.",
            true,
            None,
        ),
        spec(
            "cave_rim",
            "Cave mouth rim, close",
            "The lip of a mouth from about 10 m, low. The terrain edge and the rim mesh have the same colour and grain, the edge has no step and no crack, and the opening is dark rock, not a flat grey haze.",
            true,
            None,
        ),
        spec(
            "tunnel",
            "Tunnel",
            "Rock walls and a dark far end. The light drops with the distance from the mouth. No outside things (smoke cards, sky) show.",
            true,
            Some(120.0),
        ),
        spec(
            "deep_chamber",
            "Deep chamber",
            "Dark, with no bright haze. A chamber far from a mouth gets almost no sky light, so the picture must be dark (S-212, bug 2).",
            true,
            Some(60.0),
        ),
        spec(
            "chamber_tour",
            "Chamber of the Cave tour",
            "A cave chamber with a little light from the mouth that falls with the distance. No bright haze, and no outside thing (smoke cards, sky) shows in the rock.",
            true,
            Some(90.0),
        ),
        spec(
            "drop_hole",
            "Drop hole from outside",
            "A small dark hole in the ground over a cavern. The rim looks like the ground, with no gap and no ring.",
            true,
            None,
        ),
        spec(
            "drop_landing",
            "Cavern after the fall",
            "Where the bear lands after the fall through the drop hole: a vast cave with far walls, rock forms and more than one way on. No sky in the rock, no seams.",
            true,
            None,
        ),
        spec(
            "drop_up",
            "Drop hole from below",
            "The shaft of the drop hole seen from the cavern floor: a small patch of daylight high above, the shaft walls closed.",
            true,
            None,
        ),
        spec(
            "cavern",
            "Cavern overview",
            "A view across the widest cavern from high up: shelves, pits, columns and arches, the far wall faint in the fog.",
            true,
            None,
        ),
        spec(
            "cave_daylight",
            "Daylight in a cavern",
            "The widest hole in a roof, seen across the room: the light falls on the floor under it, and the forms in front are dark shapes.",
            true,
            None,
        ),
        spec(
            "cave_stars",
            "Cavern with stars",
            "The widest dark cavern from its floor: small glowing points in drifts over the whole roof, a cool light on the floor.",
            true,
            None,
        ),
        spec(
            "cave_ledge",
            "Cliff in a chamber",
            "The highest cliff between a shelf and a lower floor (a place for an inner waterfall), seen from the low side.",
            true,
            None,
        ),
        spec(
            "cave_bridge",
            "Natural bridge",
            "The natural bridge with the most air under it, over a pit or between two mesas, seen from the side and a little below: the span shows against the air under it.",
            true,
            None,
        ),
        spec(
            "cave_stair",
            "Terraces up a cave wall",
            "The longest stair of terraces in a chamber: flat steps with steep sides that climb along the wall to a high tunnel, a shelf or a lookout.",
            true,
            None,
        ),
        spec(
            "cave_mesa",
            "Mesa in a chamber",
            "The biggest mesa in a cave: a rock block with a flat top and steep, banded sides on the chamber floor.",
            true,
            None,
        ),
        spec(
            "cave_pool",
            "Pool in a cave",
            "The largest pool in the caves: it reads as water (a shine, a clear edge at the floor, depth colour), in the dim cave light.",
            false,
            None,
        ),
        spec(
            "cave_stream",
            "Stream in a tunnel",
            "The longest stream in a cave tunnel, seen up the tunnel: it runs down the floor, ripples move with the flow, a dip holds still water.",
            false,
            None,
        ),
        spec(
            "cave_fall",
            "Fall in a cave",
            "The tallest fall over a ledge or out of a high tunnel in a cave: a sheet of water with a splash at its foot.",
            false,
            None,
        ),
        spec(
            "cave_glow",
            "Glowing water in a cave",
            "The largest body of glowing cave water: it lights itself, green or blue, and still reads as water.",
            false,
            None,
        ),
        spec(
            "cave_lake",
            "Lake with an island",
            "A lake in a cave room: a dark middle, a shore that follows the rock, an island with a landmark and a ridge of rock under the water that leads to it.",
            false,
            None,
        ),
        spec(
            "cave_gours",
            "Rimstone terraces",
            "Terraces of pale rimstone that climb a wall: each dam holds a pool, and the water stops at the crest of its own dam.",
            false,
            None,
        ),
        spec(
            "cave_crystals",
            "Crystal room",
            "Giant crystals from the floor and the walls: flat faces, all with their feet in the rock, and a free way between them.",
            false,
            None,
        ),
        spec(
            "cave_sponge",
            "Sponge room",
            "A room full of a branching rock network: every part joins the rest, and the way through is open.",
            false,
            None,
        ),
        spec(
            "cave_canyon",
            "Canyon in a tunnel",
            "A keyhole passage: a round tunnel with a deep slot in its floor. The bear walks in the slot.",
            false,
            None,
        ),
        spec(
            "cave_ribs",
            "Rib passage",
            "A tunnel with pale ribs of rock around it, all with their feet in the walls.",
            false,
            None,
        ),
    ];
    out.extend(super::look_mouths::kinds());
    for name in KIND_NAMES {
        out.push(spec(
            &format!("obstacle_{name}"),
            &format!("Obstacle: {name}"),
            "The obstacle is on the ground and can be read: its shape sits on the ground, not above it or under it.",
            false,
            None,
        ));
    }
    out.push(spec(
        "smoke_wall",
        "Smoke wall",
        "A tall dark wall of smoke at the edge of the zone, soft at its foot, with no hard card edges.",
        false,
        None,
    ));
    out.push(spec(
        "swim_lake",
        "Bear swimming",
        "The bear floats in a lake: its head, ears and back are above the water, and its legs and arms are under it. The fur is dark and flat where it is wet. No gap of sky between the bear and the water, and a few drops at the feet.",
        false,
        None,
    ));
    out.push(spec(
        "bear_near",
        "Bear, near",
        "The bear (0.40 m tall) stands on the ground, with its four limbs and no gap in its fur.",
        false,
        None,
    ));
    out.push(spec(
        "bear_far",
        "Bear, far",
        "The bear is small but clear at 30 m, on the ground, not in a fog patch.",
        false,
        None,
    ));
    // Each kind of rock form: the whole form, its foot, and from far.
    for k in bf_worldgen::rocks::Kind::ALL {
        let (name, slug) = (k.name(), k.slug());
        out.push(spec(
            &format!("rock_{slug}"),
            &format!("Rock form: {name}"),
            "The rock grows out of the ground with no ring, no gap and no colour step. No square voxel steps. No part of it floats.",
            true,
            None,
        ));
        out.push(spec(
            &format!("rock_{slug}_foot"),
            &format!("Rock form, the foot: {name}"),
            "The bear (0.40 m) stands at the foot. The rock and the ground meet in the same colour, and no scatter rock is cut by the form.",
            false,
            None,
        ));
        out.push(spec(
            &format!("rock_{slug}_far"),
            &format!("Rock form from 200 m: {name}"),
            "The far mesh has the same outline as the near one. No hole, no lump, no part missing.",
            true,
            None,
        ));
    }
    out.push(spec(
        "mountain",
        "Mountain side",
        "The highest steep side of a mountain, away from water: ledges and rock layers in long lines, no single spike, no stack of discs.",
        true,
        None,
    ));
    out.push(spec(
        "wide",
        "Wide view",
        "Ground, smog and far fog look right to the horizon. No holes, no popping blocks, no sky in the ground.",
        false,
        None,
    ));
    // `BF_LOOK_FALLS=8` adds views of the first 8 falls of the zone, for
    // work on the falls: `falls_0_front`, `falls_0_side` and so on.
    let falls: usize = std::env::var("BF_LOOK_FALLS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    for k in 0..falls {
        for view in ["front", "side", "lip", "foot", "far"] {
            out.push(spec(
                &format!("falls_{k}_{view}"),
                &format!("Fall {k}, {view}"),
                "One body of water from the river to the pool.",
                false,
                None,
            ));
        }
    }
    out
}

/// One camera view.
#[derive(Clone, Debug, PartialEq)]
pub struct LookView {
    /// The id of the kind (`KindSpec::id`).
    pub kind: String,
    pub seed: i64,
    /// Where it is, in words and numbers.
    pub place: String,
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// Where the bear stands for this view (the feet), if it shows.
    pub bear: Option<[f32; 3]>,
    /// The ground hides the subject from every eye that the tour tried
    /// (S-246). The report gives the check word HIDDEN.
    pub hidden: bool,
}

/// The result for one kind: a view, or the reason that the zone has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub kind: String,
    pub view: Option<LookView>,
    pub missing: String,
}

/// The data of a zone that the selection reads.
pub struct LookWorld<'a> {
    pub zone: &'a Zone,
    pub caves: Option<&'a Caves>,
    pub obstacles: &'a [Obstacle],
    pub rocks: Option<&'a bf_worldgen::rocks::Rocks>,
    /// The start point of the bear (x, y, z), feet on the ground.
    pub start: [f32; 3],
}

pub(super) fn ground(zone: &Zone, x: f32, z: f32) -> f32 {
    zone.heights.sample_world(x, z)
}

fn len2(a: [f32; 2]) -> f32 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

fn unit2(a: [f32; 2], fallback: [f32; 2]) -> [f32; 2] {
    let l = len2(a);
    if l < 1e-4 {
        fallback
    } else {
        [a[0] / l, a[1] / l]
    }
}

/// Selects the views of all kinds for the zone of `seed`. `front_at` gives
/// the radius of the smoke front at an angle (radians). The list has one
/// entry for each kind of `kinds()`, in the same order.
pub fn select_views(world: &LookWorld, seed: i64, front_at: &dyn Fn(f32) -> f32) -> Vec<Pick> {
    kinds()
        .into_iter()
        .map(|k| {
            let result = match k.id.as_str() {
                "shore_steep" => shore_view(world, true, false),
                "shore_flat" => shore_view(world, false, false),
                "shore_steep_land" => shore_view(world, true, true),
                "shore_flat_land" => shore_view(world, false, true),
                "tall_fall_wide" => fall_view(world, 40.0),
                "cave_mouth_above" => cave_mouth_above_view(world),
                "river_mouth" => river_mouth_view(world),
                "rapids" => rapids_view(world),
                "tall_fall" => fall_view(world, 15.0),
                "fall_lip" => fall_side_view(world, 0, "lip"),
                "fall_foot" => fall_side_view(world, 0, "foot"),
                "cave_mouth" => cave_mouth_view(world),
                "cave_mouths" => cave_mouths_view(world),
                "cave_face_1" => cave_face_view(world, 0),
                "cave_face_2" => cave_face_view(world, 1),
                "cave_face_3" => cave_face_view(world, 2),
                "cave_rim" => cave_rim_view(world),
                "tunnel" => tunnel_view(world),
                "deep_chamber" => deep_chamber_view(world),
                "chamber_tour" => tour_chamber_view(world),
                "drop_hole" => drop_view(world, DropView::Hole),
                "drop_landing" => drop_view(world, DropView::Landing),
                "drop_up" => drop_view(world, DropView::Up),
                "cavern" => cavern_view(world),
                "cave_daylight" => daylight_view(world),
                "cave_stars" => stars_view(world),
                "cave_ledge" => ledge_view(world),
                "cave_bridge" => rock_view(world, RockView::Bridge),
                "cave_stair" => rock_view(world, RockView::Stair),
                "cave_mesa" => rock_view(world, RockView::Mesa),
                "cave_pool" => cave_water_view(world, CaveWaterView::Pool),
                "cave_stream" => cave_water_view(world, CaveWaterView::Stream),
                "cave_fall" => cave_water_view(world, CaveWaterView::Fall),
                "cave_glow" => cave_water_view(world, CaveWaterView::Glow),
                "cave_lake" => room_view(world, RoomKind::Lake),
                "cave_gours" => room_view(world, RoomKind::Gours),
                "cave_crystals" => room_view(world, RoomKind::Crystals),
                "cave_sponge" => room_view(world, RoomKind::Sponge),
                "cave_canyon" => room_view(world, RoomKind::Canyon),
                "cave_ribs" => room_view(world, RoomKind::Ribs),
                "smoke_wall" => smoke_view(world, front_at),
                "swim_lake" => swim_lake_view(world, seed),
                "bear_near" => bear_view(world, seed, 2.2, 1.0),
                "bear_far" => bear_view(world, seed, 30.0, 3.0),
                "wide" => wide_view(world),
                "mountain" => mountain_view(world),
                id if id.starts_with("falls_") => {
                    let mut w = id.split('_').skip(1);
                    let k = w.next().and_then(|k| k.parse().ok()).unwrap_or(0);
                    fall_side_view(world, k, w.next().unwrap_or("front"))
                }
                id => match id.strip_prefix("obstacle_") {
                    Some(name) => obstacle_view(world, name),
                    None if id.starts_with("rock_") => rock_form_view(world, id),
                    None => super::look_mouths::view(world, id)
                        .unwrap_or_else(|| Err("unknown kind".to_string())),
                },
            };
            match result {
                Ok(v) => Pick {
                    kind: k.id.clone(),
                    view: Some(LookView {
                        kind: k.id,
                        seed,
                        place: v.place,
                        eye: v.eye,
                        target: v.target,
                        bear: v.bear,
                        hidden: v.hidden,
                    }),
                    missing: String::new(),
                },
                Err(why) => Pick {
                    kind: k.id,
                    view: None,
                    missing: why,
                },
            }
        })
        .collect()
}

/// A view before it gets its kind and seed.
pub(super) struct Raw {
    pub place: String,
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub bear: Option<[f32; 3]>,
    pub hidden: bool,
}

fn raw(place: String, eye: [f32; 3], target: [f32; 3]) -> Result<Raw, String> {
    Ok(Raw {
        place,
        eye,
        target,
        bear: None,
        hidden: false,
    })
}

// ----- Cave water -------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum CaveWaterView {
    Pool,
    Stream,
    Fall,
    Glow,
}

/// Gives the first eye of `tries` (eye, target) that is in the cave air
/// and sees its target.
fn cave_eye(
    world: &LookWorld,
    caves: &Caves,
    tries: &[([f32; 3], [f32; 3])],
) -> Option<([f32; 3], [f32; 3])> {
    let g = &world.zone.heights;
    for &(eye, target) in tries {
        if caves.air_value(g, eye) <= 0.8 || !caves.in_cave(g, eye) {
            continue;
        }
        let v = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
        let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(0.1);
        let dir = [v[0] / dist, v[1] / dist, v[2] / dist];
        if caves
            .ray_hit(g, eye, dir, dist)
            .is_some_and(|t| t < dist - 1.0)
        {
            continue;
        }
        return Some((eye, target));
    }
    None
}

/// A view of the largest special room or passage of a kind: from its way
/// in, or from the side with the clearest view.
fn room_view(world: &LookWorld, kind: RoomKind) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let mut rooms: Vec<_> = caves
        .systems
        .iter()
        .flat_map(|s| s.extra.rooms.iter().map(move |r| (s.index, r)))
        .filter(|(_, r)| r.kind == kind)
        .collect();
    rooms.sort_by(|a, b| b.1.radius_m.total_cmp(&a.1.radius_m));
    let g = &world.zone.heights;
    for (si, r) in &rooms {
        let mut tries = Vec::new();
        let up = match kind {
            RoomKind::Canyon => 2.2,
            RoomKind::Lake => 5.0,
            _ => 3.0,
        };
        if kind != RoomKind::Lake {
            for w in &r.way {
                tries.push(([w[0], w[1] + up, w[2]], r.look));
            }
        }
        for part in [0.9f32, 1.1, 0.7, 0.5, 0.35] {
            for d in DIRS8 {
                let (x, z) = (
                    r.look[0] + d[0] * r.radius_m * part,
                    r.look[2] + d[1] * r.radius_m * part,
                );
                let high = [x, r.look[1] + 4.0, z];
                if let Some(f) = caves.floor_below(g, high, 60.0) {
                    // The eye stays over the water of a lake.
                    let low = if kind == RoomKind::Lake {
                        r.look[1] + 1.5
                    } else {
                        f32::NEG_INFINITY
                    };
                    tries.push(([x, (f + up).max(low), z], r.look));
                }
            }
        }
        // The landmark itself can be rock: a point in front of it is seen.
        let near: Vec<_> = tries
            .iter()
            .filter(|(e, _)| (e[0] - r.look[0]).hypot(e[2] - r.look[2]) > 7.0)
            .map(|&(e, t)| {
                let v = [e[0] - t[0], e[1] - t[1], e[2] - t[2]];
                let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(0.1);
                let k = (d - 5.0).min(d * 0.45) / d;
                (e, [t[0] + v[0] * k, t[1] + v[1] * k, t[2] + v[2] * k])
            })
            .collect();
        if let Some((eye, _)) = cave_eye(world, caves, &near) {
            return raw(
                format!(
                    "{} of cave system {si}, radius {:.0} m, {} in the zone",
                    kind.name(),
                    r.radius_m,
                    rooms.len()
                ),
                eye,
                r.look,
            );
        }
    }
    Err(format!(
        "no {} with a clear view ({} in the zone)",
        kind.name(),
        rooms.len()
    ))
}

/// A view of the water in the caves: the largest pool, the longest
/// stream, the tallest fall or the largest glowing body.
fn cave_water_view(world: &LookWorld, which: CaveWaterView) -> Result<Raw, String> {
    use bf_worldgen::cave_water::{CaveWater, CaveWaterKind, CaveWaterParams, FallSource};
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let water = CaveWater::generate(caves, &world.zone.heights, &CaveWaterParams::default());
    // An eye in or just over the water sees only its surface.
    let dry = |tries: Vec<([f32; 3], [f32; 3])>| -> Vec<([f32; 3], [f32; 3])> {
        tries
            .into_iter()
            .filter(|(e, _)| water.at(e[0], e[1], e[2], 0.8).is_none())
            .collect()
    };
    let body_view =
        |b: &bf_worldgen::cave_water::CaveBody| -> Option<(String, [f32; 3], [f32; 3])> {
            let wet: Vec<&((i32, i32), bf_worldgen::cave_water::WaterCell)> =
                b.cells.iter().filter(|c| c.1.wet).collect();
            let n = wet.len() as f32;
            let cx = wet.iter().map(|c| c.0 .0 as f32).sum::<f32>() / n * water.cell_m;
            let cz = wet.iter().map(|c| c.0 .1 as f32).sum::<f32>() / n * water.cell_m;
            let mut tries = Vec::new();
            if b.kind == CaveWaterKind::Stream && b.line.len() > 12 {
                // Down the stream, looking up it.
                for (part, back) in [
                    (0.66f32, 10usize),
                    (0.4, 10),
                    (0.85, 10),
                    (0.66, 6),
                    (0.4, 6),
                    (0.85, 6),
                    (0.2, 5),
                    (0.5, 3),
                ] {
                    let k = (b.line.len() as f32 * part) as usize;
                    let e = b.line[(k + back).min(b.line.len() - 1)];
                    let t = b.line[k.saturating_sub(12)];
                    // A landing can cut the water: both ends must be wet.
                    let wet = |q: [f32; 3]| water.at(q[0], q[1] - 0.05, q[2], 0.6).is_some();
                    if !wet(e) || !wet(t) {
                        continue;
                    }
                    for up in [1.6f32, 1.2, 2.2] {
                        tries.push(([e[0], e[1] + up, e[2]], [t[0], t[1], t[2]]));
                    }
                }
            }
            let size = (b.area_m2.sqrt() * 0.5 + 5.0).min(40.0);
            for part in [1.0f32, 0.7, 0.45, 0.25] {
                for d in DIRS8 {
                    let e = [
                        cx + d[0] * size * part,
                        b.level + 1.6 + size * 0.12 * part,
                        cz + d[1] * size * part,
                    ];
                    tries.push((e, [cx, b.level, cz]));
                }
            }
            let (eye, target) = cave_eye(world, caves, &dry(tries))?;
            Some((
                format!(
                    "{} #{} of cave system {} ({}, {}), {:.0} m², {:.1} m deep, zone {}",
                    b.kind.name(),
                    b.number,
                    b.system,
                    b.look.name(),
                    b.note,
                    b.area_m2,
                    b.max_depth_m,
                    water.mood.map_or("none", |m| m.name())
                ),
                eye,
                target,
            ))
        };
    let mut bodies: Vec<&bf_worldgen::cave_water::CaveBody> = water
        .bodies
        .iter()
        .filter(|b| match which {
            CaveWaterView::Pool => b.kind == CaveWaterKind::Pool,
            CaveWaterView::Stream => b.kind == CaveWaterKind::Stream,
            CaveWaterView::Glow => b.look.glows(),
            CaveWaterView::Fall => false,
        })
        .collect();
    if which == CaveWaterView::Fall {
        let mut falls: Vec<&bf_worldgen::cave_water::CaveFall> = water
            .falls
            .iter()
            .filter(|f| f.source != FallSource::Sink)
            .collect();
        falls.sort_by(|a, b| b.height_m().total_cmp(&a.height_m()));
        for f in falls {
            // The lower part of the fall, so the foot and its spray show.
            let mid = [
                f.top[0] + f.dir[0] * 1.2,
                f.bottom[1] + (f.top[1] - f.bottom[1]) * 0.4,
                f.top[2] + f.dir[1] * 1.2,
            ];
            let h = f.height_m();
            let side = [-f.dir[1], f.dir[0]];
            let mut tries = Vec::new();
            for back in [h * 0.55 + 6.0, h * 0.4 + 5.0, h * 0.8 + 6.0, 8.0] {
                for (sx, up) in [(0.3f32, 0.3f32), (-0.3, 0.3), (0.0, 0.15), (0.6, 0.4)] {
                    let e = [
                        f.bottom[0] + (f.dir[0] + side[0] * sx) * back,
                        f.bottom[1] + 1.6 + h * up,
                        f.bottom[2] + (f.dir[1] + side[1] * sx) * back,
                    ];
                    tries.push((e, mid));
                }
            }
            if let Some((eye, target)) = cave_eye(world, caves, &dry(tries)) {
                return raw(
                    format!(
                        "{} fall of cave system {} ({}), {:.1} m high, {:.1} m wide, pool {:?}, zone {}",
                        f.source.name(),
                        f.system,
                        f.look.name(),
                        h,
                        f.width_m,
                        f.pool,
                        water.mood.map_or("none", |m| m.name())
                    ),
                    eye,
                    target,
                );
            }
        }
        return Err("no fall in a cave with a clear view".to_string());
    }
    bodies.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
    for b in bodies.iter().take(6) {
        if let Some((place, eye, target)) = body_view(b) {
            return raw(place, eye, target);
        }
    }
    Err(format!(
        "no cave water of this kind with a clear view ({})",
        water.summary()
    ))
}

// ----- Shores -----------------------------------------------------------

/// A dry sample next to the water of a lake or a pond.
struct Shore {
    pos: [f32; 2],
    /// The unit direction from the shore to the water.
    out: [f32; 2],
    /// Rise of the ground over 3 m away from the water (1: 45 degrees).
    rise: f32,
    body: u32,
    area_m2: f32,
    level: f32,
    order: (u32, u32),
}

fn shores(zone: &Zone) -> Vec<Shore> {
    let w = &zone.water;
    let mut out = Vec::new();
    if w.owner.is_empty() {
        return out;
    }
    let n = w.size as i64;
    for body in &w.bodies {
        if body.kind == WaterKind::River {
            continue;
        }
        let (cx, cz) = w.world(body.deepest_sample.0, body.deepest_sample.1);
        if cx * cx + cz * cz > NEAR_CENTRE_M * NEAR_CENTRE_M {
            continue;
        }
        let id = body.number as usize + 1;
        let (x0, z0) = (body.min.0 as i64 - 1, body.min.1 as i64 - 1);
        let (x1, z1) = (body.max.0 as i64 + 1, body.max.1 as i64 + 1);
        for z in z0.max(0)..=z1.min(n - 1) {
            for x in x0.max(0)..=x1.min(n - 1) {
                if w.owner[(z * n + x) as usize] != 0 {
                    continue;
                }
                let mut acc = [0.0f32, 0.0];
                for (dx, dz) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, nz) = (x + dx, z + dz);
                    if nx >= 0
                        && nz >= 0
                        && nx < n
                        && nz < n
                        && w.owner[(nz * n + nx) as usize] as usize == id
                    {
                        acc[0] += dx as f32;
                        acc[1] += dz as f32;
                    }
                }
                if acc == [0.0, 0.0] {
                    continue;
                }
                let dir = unit2(acc, [1.0, 0.0]);
                let (wx, wz) = w.world(x as u32, z as u32);
                // A large lake can go on past the smoke wall.
                if wx * wx + wz * wz > NEAR_CENTRE_M * NEAR_CENTRE_M {
                    continue;
                }
                let h0 = ground(zone, wx, wz);
                let h1 = ground(zone, wx - dir[0] * 3.0, wz - dir[1] * 3.0);
                out.push(Shore {
                    pos: [wx, wz],
                    out: dir,
                    rise: ((h1 - h0) / 3.0).max(0.0),
                    body: body.number,
                    area_m2: body.area_m2,
                    level: body.level,
                    order: (z as u32, x as u32),
                });
            }
        }
    }
    out
}

/// A view of the steepest (or the flattest) lake shore. From the water
/// (`land` false) or from the bank, 6 m up the slope (`land` true).
fn shore_view(world: &LookWorld, steep: bool, land: bool) -> Result<Raw, String> {
    let zone = world.zone;
    let mut best: Option<(&Shore, (i32, u32))> = None;
    let all = shores(zone);
    for s in &all {
        // The camera floats 12 m from the shore: that water must be the same body.
        let id = s.body;
        let same = |d: f32| {
            zone.water
                .body_at(s.pos[0] + s.out[0] * d, s.pos[1] + s.out[1] * d)
                .is_some_and(|b| b.number == id)
        };
        if !(same(4.0) && same(8.0) && same(12.0)) {
            continue;
        }
        let key = if steep {
            if s.rise < 0.2 {
                continue;
            }
            ((s.rise.min(1.0) * 20.0) as i32, s.area_m2 as u32)
        } else {
            if s.rise > 0.09 {
                continue;
            }
            (0, s.area_m2 as u32)
        };
        let better = match best {
            None => true,
            Some((b, bk)) => key.cmp(&bk).then_with(|| b.order.cmp(&s.order)).is_gt(),
        };
        if better {
            best = Some((s, key));
        }
    }
    let Some((s, _)) = best else {
        return Err(if all.is_empty() {
            "the zone has no lake or pond near the centre".to_string()
        } else if steep {
            "no lake shore with a slope above 11 degrees and open water".to_string()
        } else {
            "no lake shore with a slope below 5 degrees and open water".to_string()
        });
    };
    let (eye, target) = if land {
        let (ex, ez) = (s.pos[0] - s.out[0] * 6.0, s.pos[1] - s.out[1] * 6.0);
        let eye = [ex, ground(zone, ex, ez).max(s.level) + 1.5, ez];
        let target = [
            s.pos[0] + s.out[0] * 6.0,
            s.level,
            s.pos[1] + s.out[1] * 6.0,
        ];
        (eye, target)
    } else {
        let eye = [
            s.pos[0] + s.out[0] * 12.0,
            s.level + 2.0,
            s.pos[1] + s.out[1] * 12.0,
        ];
        let top = ground(zone, s.pos[0], s.pos[1]).max(s.level);
        (eye, [s.pos[0], top + 1.0, s.pos[1]])
    };
    let deg = s.rise.atan().to_degrees();
    raw(
        format!(
            "{} shore of lake #{} at ({:.0}, {:.0}), slope {:.0} degrees, {:.0} m2, from the {}",
            if steep { "steep" } else { "flat" },
            s.body,
            s.pos[0],
            s.pos[1],
            deg,
            s.area_m2,
            if land { "bank" } else { "water" }
        ),
        eye,
        target,
    )
}

// ----- Rivers and falls -------------------------------------------------

fn river_mouth_view(world: &LookWorld) -> Result<Raw, String> {
    let zone = world.zone;
    let w = &zone.water;
    let mut best: Option<(usize, (bool, u32))> = None;
    for (i, c) in w.river_cells.iter().enumerate() {
        if c.next != u32::MAX {
            continue;
        }
        let [x, _, z] = w.river_cell_world(c);
        if x * x + z * z > NEAR_CENTRE_M * NEAR_CENTRE_M {
            continue;
        }
        let f = unit2(c.flow, [1.0, 0.0]);
        let feeds = w
            .body_at(x + f[0] * 4.0, z + f[1] * 4.0)
            .is_some_and(|b| b.kind != WaterKind::River);
        let key = (feeds, w.bodies[c.body as usize].area_m2 as u32);
        if best.is_none_or(|(bi, bk)| key.cmp(&bk).then(bi.cmp(&i)) == Ordering::Greater) {
            best = Some((i, key));
        }
    }
    let Some((i, (feeds, _))) = best else {
        return Err("no river mouth near the centre".to_string());
    };
    let c = &w.river_cells[i];
    let p = w.river_cell_world(c);
    let f = unit2(c.flow, [1.0, 0.0]);
    let (ex, ez) = (p[0] + f[0] * 14.0, p[2] + f[1] * 14.0);
    let eye = [ex, ground(zone, ex, ez).max(p[1]) + 2.5, ez];
    raw(
        format!(
            "mouth of river #{} at ({:.0}, {:.0}), {}, level {:.1} m, flow {:.1} m/s",
            c.body,
            p[0],
            p[2],
            if feeds {
                "into a lake or pond"
            } else {
                "onto land"
            },
            p[1],
            len2(c.flow)
        ),
        eye,
        [p[0], p[1] + 0.5, p[2]],
    )
}

fn rapids_view(world: &LookWorld) -> Result<Raw, String> {
    match world.zone.water.river_view(NEAR_CENTRE_M, 3.0) {
        Some(v) if v.drop_m > 0.0 => raw(
            format!(
                "rapid of {:.1} m on river #{}, looking up the river",
                v.drop_m, v.body
            ),
            v.eye,
            v.target,
        ),
        Some(_) => Err("the nearest river has no rapid".to_string()),
        None => Err("the zone has no river near the centre".to_string()),
    }
}

/// The tallest fall near the centre, seen from `distance_m`.
fn fall_view(world: &LookWorld, distance_m: f32) -> Result<Raw, String> {
    let zone = world.zone;
    match zone
        .water
        .fall_view(&zone.heights, NEAR_CENTRE_M, true, distance_m)
    {
        Some(v) => {
            let f = &zone.water.falls[v.fall as usize];
            raw(
                format!(
                    "fall #{} ({}, {:.0} m high, {:.0} m wide) on river #{}, seen from {:.0} m",
                    f.number,
                    f.feature.name(),
                    f.height_m,
                    f.width_m,
                    f.body,
                    distance_m
                ),
                v.eye,
                v.target,
            )
        }
        None => Err("the zone has no fall near the centre".to_string()),
    }
}

/// The falls of a zone in the order of `falls_<k>` views: the largest
/// river falls first, and each third one is a stream.
fn falls_by_size(zone: &Zone) -> Vec<&bf_worldgen::waterfalls::Waterfall> {
    let size = |f: &bf_worldgen::waterfalls::Waterfall| f.height_m * f.width_m.sqrt();
    let (mut rivers, mut streams): (Vec<_>, Vec<_>) =
        zone.water.falls.iter().partition(|f| f.feature.of_river());
    // Those that can lie past the smoke wall come last.
    let far = |f: &bf_worldgen::waterfalls::Waterfall| {
        let lip = f.course.at(0.0);
        lip.x.hypot(lip.z) > NEAR_CENTRE_M
    };
    for list in [&mut rivers, &mut streams] {
        list.sort_by(|a, b| far(a).cmp(&far(b)).then(size(b).total_cmp(&size(a))));
    }
    let (mut r, mut s) = (rivers.into_iter(), streams.into_iter());
    let mut out = Vec::new();
    loop {
        let next = if out.len() % 3 == 2 {
            s.next().or_else(|| r.next())
        } else {
            r.next().or_else(|| s.next())
        };
        match next {
            Some(f) => out.push(f),
            None => return out,
        }
    }
}

/// A view of fall `k` (`falls_by_size`): from the front, the side, over
/// its lip, at its foot (the eye of the bear), or from far.
fn fall_side_view(world: &LookWorld, k: usize, view: &str) -> Result<Raw, String> {
    let zone = world.zone;
    let list = falls_by_size(zone);
    let Some(f) = list.get(k) else {
        return Err(format!("the zone has {} falls", list.len()));
    };
    let c = &f.course;
    let h = &zone.heights;
    let (lip, foot) = (c.at(0.0), c.at(c.s_of(c.foot)));
    let w = f.width_m;
    // The highest single drop of a tiered fall is the subject.
    let (mut s0, mut best) = (0.0f32, 0.0f32);
    let end = c.s_of(c.foot);
    let mut s = 0.0;
    while s <= end {
        let d = c.at(s).water - c.at(s + 6.0).water;
        if d > best + 0.5 {
            (s0, best) = (s, d);
        }
        s += 0.5;
    }
    let base = c.at(s0 + 6.0);
    let clear = |eye: [f32; 3], to: [f32; 3]| {
        (1..40).all(|i| {
            let t = i as f32 / 40.0;
            let p: Vec<f32> = (0..3).map(|a| eye[a] + (to[a] - eye[a]) * t).collect();
            h.sample_world(p[0], p[2]) < p[1] + 0.2
        })
    };
    let name = format!(
        "fall #{} ({}, {}, {:.0} m high, {:.0} m wide) at ({:.0}, {:.0}), {view}",
        f.number,
        f.feature.name(),
        f.form.name(),
        f.height_m,
        w,
        lip.x,
        lip.z
    );
    if view == "lip" {
        let at = c.at(-6.0);
        let n = at.half * 0.5;
        let eye = [
            at.x - at.dir[1] * n,
            at.water
                .max(ground(zone, at.x - at.dir[1] * n, at.z + at.dir[0] * n))
                + 2.0,
            at.z + at.dir[0] * n,
        ];
        let to = c.at(2.5);
        return raw(name, eye, [to.x, lip.water - 1.2, to.z]);
    }
    let (mid, size, eyes): ([f32; 3], f32, &[f32]) = match view {
        "foot" => (
            [base.x, base.water + best * 0.3, base.z],
            (3.5 + best * 0.35).min(14.0),
            &[0.55, 1.5, 4.0],
        ),
        "side" => (
            [base.x, base.water + best * 0.5, base.z],
            (6.0 + best * 0.9 + w * 0.25).min(70.0),
            &[1.6, 5.0, 12.0, 25.0],
        ),
        "far" => (
            [
                (lip.x + foot.x) * 0.5,
                (lip.water + foot.water) * 0.5,
                (lip.z + foot.z) * 0.5,
            ],
            200.0,
            &[10.0, 30.0, 60.0, 100.0],
        ),
        _ => (
            [base.x, base.water + best * 0.45, base.z],
            (8.0 + best * 1.2 + w * 0.75).min(120.0),
            &[1.6, 5.0, 12.0, 25.0, 45.0],
        ),
    };
    let turns: &[f32] = if view == "side" {
        &[70.0, -70.0, 90.0, -90.0, 50.0, -50.0]
    } else {
        &[10.0, -10.0, 30.0, -30.0, 50.0, -50.0]
    };
    for &up in eyes {
        for &turn in turns {
            let (sn, cs) = turn.to_radians().sin_cos();
            let d = [
                base.dir[0] * cs - base.dir[1] * sn,
                base.dir[0] * sn + base.dir[1] * cs,
            ];
            let (x, z) = (mid[0] + d[0] * size, mid[2] + d[1] * size);
            let level = zone
                .water
                .nearest_sample(x, z)
                .and_then(|(a, b)| zone.water.level_at_sample(a, b))
                .unwrap_or(f32::MIN);
            let floor = ground(zone, x, z).max(level);
            let eye = [x, floor + up, z];
            // Not looking down on it from a hill, and with a free view.
            let top = [c.at(s0).x, c.at(s0).water + 0.5, c.at(s0).z];
            let steep = (eye[1] - mid[1]) / size;
            if (view == "far" || steep < 0.9) && clear(eye, mid) && clear(eye, top) {
                return raw(name, eye, mid);
            }
        }
    }
    Err(format!("no free view: {name}"))
}

// ----- Caves ------------------------------------------------------------

/// The widest hillside mouth, as the Cave tour finds it.
pub(super) fn widest_mouth(caves: &Caves) -> Option<(usize, &bf_worldgen::caves::Mouth)> {
    let mut best: Option<(usize, &bf_worldgen::caves::Mouth)> = None;
    for (si, sys) in caves.systems.iter().enumerate() {
        for m in &sys.mouths {
            if m.kind != MouthKind::Hillside {
                continue;
            }
            if best.is_none_or(|(_, b)| m.radius_m > b.radius_m) {
                best = Some((si, m));
            }
        }
    }
    best
}

/// The cave system with the most hillside mouths, from high up on the
/// side that the mouths face, so that all of them are in the view.
fn cave_mouths_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let hill = |sys: &bf_worldgen::caves::CaveSystem| {
        sys.mouths
            .iter()
            .filter(|m| m.kind == MouthKind::Hillside)
            .cloned()
            .collect::<Vec<_>>()
    };
    let Some((si, mouths)) = caves
        .systems
        .iter()
        .enumerate()
        .map(|(i, s)| (i, hill(s)))
        .max_by_key(|(_, m)| m.len())
    else {
        return Err("the zone has no caves".to_string());
    };
    if mouths.is_empty() {
        return Err("the zone has no hillside mouth".to_string());
    }
    let total = mouths.len();
    // The mouths of a system can be a kilometre apart: the view shows the
    // tightest group, the mouths within 180 m of the one with the most
    // neighbours.
    let near = |a: &bf_worldgen::caves::Mouth, b: &bf_worldgen::caves::Mouth| {
        len2([a.pos[0] - b.pos[0], a.pos[2] - b.pos[2]]) < 180.0
    };
    let hub = mouths
        .iter()
        .max_by_key(|a| mouths.iter().filter(|b| near(a, b)).count())
        .cloned()
        .expect("one mouth");
    let mouths: Vec<_> = mouths.into_iter().filter(|b| near(&hub, b)).collect();
    let n = mouths.len() as f32;
    let c = [
        mouths.iter().map(|m| m.pos[0]).sum::<f32>() / n,
        mouths.iter().map(|m| m.pos[1]).sum::<f32>() / n,
        mouths.iter().map(|m| m.pos[2]).sum::<f32>() / n,
    ];
    let spread = mouths
        .iter()
        .map(|m| len2([m.pos[0] - c[0], m.pos[2] - c[2]]))
        .fold(20.0, f32::max);
    // The mouths face into the hill; the eye is on the open side.
    let f = [
        mouths.iter().map(|m| m.facing[0]).sum::<f32>(),
        mouths.iter().map(|m| m.facing[1]).sum::<f32>(),
    ];
    let fl = len2(f);
    let out = if fl > 0.2 {
        [-f[0] / fl, -f[1] / fl]
    } else {
        [0.0, 1.0]
    };
    let back = spread * 1.3 + 50.0;
    let (ex, ez) = (c[0] + out[0] * back, c[2] + out[1] * back);
    let top = mouths
        .iter()
        .map(|m| m.pos[1])
        .fold(f32::NEG_INFINITY, f32::max);
    let eye = [
        ex,
        ground(world.zone, ex, ez).max(top) + spread * 0.5 + 25.0,
        ez,
    ];
    raw(
        format!(
            "cave system {si} with {total} hillside mouths, {} of them within {:.0} m, seen from {back:.0} m outside",
            mouths.len(),
            spread * 2.0
        ),
        eye,
        c,
    )
}

/// The face of the cut in front of a hillside mouth, at eye height: the
/// `rank`-th widest cut of the system with the most hillside mouths (or
/// of the zone, if that system has too few).
fn cave_face_view(world: &LookWorld, rank: usize) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let hill = |s: &bf_worldgen::caves::CaveSystem| {
        s.mouths
            .iter()
            .filter(|m| m.kind == MouthKind::Hillside)
            .count()
    };
    let Some((si, sys)) = caves
        .systems
        .iter()
        .enumerate()
        .max_by_key(|(_, s)| hill(s))
    else {
        return Err("the zone has no caves".to_string());
    };
    let mut cuts: Vec<(usize, &bf_worldgen::caves::MouthCut)> =
        sys.cuts.iter().map(|c| (si, c)).collect();
    if cuts.len() <= rank {
        cuts = caves
            .systems
            .iter()
            .enumerate()
            .flat_map(|(i, s)| s.cuts.iter().map(move |c| (i, c)))
            .collect();
    }
    cuts.sort_by(|a, b| b.1.half_width_m.total_cmp(&a.1.half_width_m));
    let Some(&(si, c)) = cuts.get(rank) else {
        return Err("the zone has too few mouth cuts".to_string());
    };
    let zone = world.zone;
    let r = ((c.half_width_m - 1.0) / 1.25).max(1.0);
    let face = [c.back[0], c.back[1] + r * 0.8, c.back[2]];
    // The eye is on the line of the cut, out past its front, at eye
    // height over the ground or the cut floor. The ground of the height
    // map has no cut, so a line-of-sight test on it would fail.
    let dist = c.length_m.min(3.0 * r + 8.0);
    let (ex, ez) = (c.back[0] + c.out[0] * dist, c.back[2] + c.out[1] * dist);
    let eye = [ex, ground(zone, ex, ez).max(c.back[1]) + 1.7, ez];
    let hidden = false;
    let face_h = ground(zone, c.back[0], c.back[2]) - c.back[1];
    Ok(Raw {
        place: format!(
            "cut of cave system {si}: face {face_h:.0} m tall, floor {:.0} m wide and {:.0} m long, seen from {dist:.0} m out at {:.1} m",
            c.half_width_m * 2.0,
            c.length_m,
            eye[1] - ground(zone, eye[0], eye[2]),
        ),
        eye,
        target: face,
        bear: None,
        hidden,
    })
}

fn cave_mouth_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some((si, m)) = widest_mouth(caves) else {
        return Err("the zone has no hillside mouth".to_string());
    };
    let zone = world.zone;
    let (ex, ez) = (m.pos[0] - m.facing[0] * 16.0, m.pos[2] - m.facing[1] * 16.0);
    let eye = [ex, ground(zone, ex, ez).max(m.pos[1] - 8.0) + 2.5, ez];
    raw(
        format!(
            "hillside mouth of cave system {si} at ({:.0}, {:.0}, {:.0}), radius {:.1} m, seen from 16 m outside",
            m.pos[0], m.pos[1], m.pos[2], m.radius_m
        ),
        eye,
        [m.pos[0], m.pos[1] + 1.5, m.pos[2]],
    )
}

/// The lip of the widest hillside mouth, close: the eye is about 8 m out,
/// 1.3 m above the ground or higher if the ground hides the mouth, and
/// looks at the ground edge of the hole at the side of the mouth (S-186).
fn cave_rim_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some((si, m)) = widest_mouth(caves) else {
        return Err("the zone has no hillside mouth".to_string());
    };
    let zone = world.zone;
    let r = m.radius_m;
    let side = [-m.facing[1], m.facing[0]];
    let (tx, tz) = (m.pos[0] + side[0] * r * 0.8, m.pos[2] + side[1] * r * 0.8);
    let lip = [tx, ground(zone, tx, tz) + 0.3, tz];
    let mid = [m.pos[0], m.pos[1] + 1.0, m.pos[2]];
    let (eye, hidden) = eye_that_sees(
        zone,
        [m.pos[0], m.pos[2]],
        m.facing,
        r + 6.0,
        &[1.3, 2.0, 3.0, 5.0],
        &[lip, mid],
    );
    Ok(Raw {
        place: format!(
            "lip of the hillside mouth of cave system {si} at ({:.0}, {:.0}, {:.0}), radius {:.1} m, seen from about {:.0} m, low",
            m.pos[0], m.pos[1], m.pos[2], r, r + 6.0
        ),
        eye,
        target: [
            (lip[0] + mid[0]) * 0.5,
            (lip[1] + mid[1]) * 0.5,
            (lip[2] + mid[2]) * 0.5,
        ],
        bear: None,
        hidden,
    })
}

/// The widest hillside mouth, seen from above and in front: the eye is
/// 7 m out and above the top of the rim, and looks down at the rim.
fn cave_mouth_above_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some((si, m)) = widest_mouth(caves) else {
        return Err("the zone has no hillside mouth".to_string());
    };
    let zone = world.zone;
    let (ex, ez) = (m.pos[0] - m.facing[0] * 7.0, m.pos[2] - m.facing[1] * 7.0);
    let rim_top = m.pos[1] + m.radius_m;
    let eye = [ex, ground(zone, ex, ez).max(rim_top) + 6.0, ez];
    raw(
        format!(
            "hillside mouth of cave system {si} at ({:.0}, {:.0}, {:.0}), radius {:.1} m, seen from above, 7 m outside",
            m.pos[0], m.pos[1], m.pos[2], m.radius_m
        ),
        eye,
        [m.pos[0], m.pos[1] + m.radius_m * 0.5, m.pos[2]],
    )
}

fn tunnel_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some(tour) = caves.tour(&world.zone.heights, TOUR_REACH_M) else {
        return Err("the zone has no cave tour".to_string());
    };
    // The points of the tunnel part, and their distance along the path.
    let idx: Vec<usize> = (0..tour.points.len())
        .filter(|&i| tour.parts[i] == 1)
        .collect();
    let (Some(&first), Some(&last)) = (idx.first(), idx.last()) else {
        return Err("the cave tour has no tunnel part".to_string());
    };
    let from = tour.along[first];
    let span = tour.along[last] - from;
    let d = from + (span * 0.5).min(30.0);
    let a = tour.at(d);
    let b = tour.at(d + 8.0);
    let eye = a.pos;
    let mut target = b.pos;
    let dx = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
    if dx[0] * dx[0] + dx[1] * dx[1] + dx[2] * dx[2] < 1.0 {
        target = [eye[0] + a.dir[0], eye[1] + a.dir[1], eye[2] + a.dir[2]];
    }
    raw(
        format!(
            "tunnel of the cave tour, {:.0} m of {:.0} m along the tunnel, at ({:.0}, {:.0}, {:.0}), sky {:.2}",
            d - from,
            span,
            eye[0],
            eye[1],
            eye[2],
            caves.sky_visibility(&world.zone.heights, eye)
        ),
        eye,
        target,
    )
}

fn deep_chamber_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    // The chamber that is farthest from a mouth along the tunnels.
    let mut best: Option<(usize, usize)> = None;
    for (si, sys) in caves.systems.iter().enumerate() {
        for ci in sys.chambers() {
            let n = &sys.nodes[ci];
            let better = best.is_none_or(|(bs, bn)| {
                let b = &caves.systems[bs].nodes[bn];
                n.mouth_path_m
                    .total_cmp(&b.mouth_path_m)
                    .then(n.radius_m.total_cmp(&b.radius_m))
                    .is_gt()
            });
            if better {
                best = Some((si, ci));
            }
        }
    }
    let Some((si, ci)) = best else {
        return Err("the zone has no chamber".to_string());
    };
    chamber_view(world, caves, si, ci)
}

/// The three views of a drop hole.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DropView {
    Hole,
    Landing,
    Up,
}

/// The drop hole with the longest fall: (system, mouth, the floor height
/// where the fall ends).
fn longest_drop(world: &LookWorld, caves: &Caves) -> Option<(usize, usize, f32)> {
    let g = &world.zone.heights;
    let mut best: Option<(usize, usize, f32, f32)> = None;
    for (si, sys) in caves.systems.iter().enumerate() {
        let Some(mi) = sys.drop else { continue };
        let m = &sys.mouths[mi];
        let Some(floor) = caves.floor_below(g, [m.pos[0], m.pos[1] - 0.5, m.pos[2]], 800.0) else {
            continue;
        };
        let fall = m.pos[1] - floor;
        if best.is_none_or(|b| fall > b.3) {
            best = Some((si, mi, floor, fall));
        }
    }
    best.map(|b| (b.0, b.1, b.2))
}

/// The direction (x, z) from `eye` with the most air at eye height.
fn open_direction(world: &LookWorld, caves: &Caves, eye: [f32; 3]) -> ([f32; 2], f32) {
    let g = &world.zone.heights;
    let mut best = ([1.0, 0.0], 0.0);
    for d in DIRS8 {
        let far = caves
            .ray_hit(g, eye, [d[0], 0.0, d[1]], 400.0)
            .unwrap_or(400.0);
        if far > best.1 {
            best = (d, far);
        }
    }
    best
}

fn drop_view(world: &LookWorld, which: DropView) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some((si, mi, floor)) = longest_drop(world, caves) else {
        return Err("the zone has no drop hole".to_string());
    };
    let m = &caves.systems[si].mouths[mi];
    let g = &world.zone.heights;
    let fall = m.pos[1] - floor;
    match which {
        DropView::Hole => {
            let d = DIRS8[mi % 8];
            let (ex, ez) = (m.pos[0] + d[0] * 9.0, m.pos[2] + d[1] * 9.0);
            raw(
                format!(
                    "drop hole of cave system {si}, {:.1} m wide, a fall of {fall:.0} m, seen from 9 m",
                    m.radius_m * 2.0
                ),
                [ex, ground(world.zone, ex, ez) + 3.5, ez],
                [m.pos[0], m.pos[1] - 1.0, m.pos[2]],
            )
        }
        DropView::Landing => {
            let eye = [m.pos[0], floor + 1.6, m.pos[2]];
            let (d, far) = open_direction(world, caves, eye);
            raw(
                format!(
                    "the floor under the drop hole of cave system {si} after a fall of {fall:.0} m, looking {far:.0} m across the cavern, sky {:.2}",
                    caves.sky_visibility(g, eye)
                ),
                eye,
                [eye[0] + d[0] * 60.0, eye[1] + 8.0, eye[2] + d[1] * 60.0],
            )
        }
        DropView::Up => {
            let base = [m.pos[0], floor + 1.6, m.pos[2]];
            let (d, far) = open_direction(world, caves, base);
            let back = (far * 0.5).min(30.0);
            let eye = [base[0] + d[0] * back, floor + 2.0, base[2] + d[1] * back];
            raw(
                format!(
                    "up at the drop hole of cave system {si} from {back:.0} m beside the landing, a fall of {fall:.0} m"
                ),
                eye,
                [m.pos[0], m.pos[1] - fall * 0.25, m.pos[2]],
            )
        }
    }
}

/// A view across the widest cavern (or the widest chamber) from high up.
fn cavern_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let g = &world.zone.heights;
    let mut best: Option<(usize, usize)> = None;
    for (si, sys) in caves.systems.iter().enumerate() {
        for ci in sys.chambers() {
            let r = sys.nodes[ci].radius_m;
            if best.is_none_or(|(bs, bn)| r > caves.systems[bs].nodes[bn].radius_m) {
                best = Some((si, ci));
            }
        }
    }
    let Some((si, ci)) = best else {
        return Err("the zone has no chamber".to_string());
    };
    let c = caves.systems[si].nodes[ci];
    let room = c.pos[1] + c.half_height_m - c.floor_y;
    for d in DIRS8 {
        for (part, up) in [(0.7, 0.55), (0.55, 0.5), (0.4, 0.45), (0.25, 0.4)] {
            let eye = [
                c.pos[0] + d[0] * c.radius_m * part,
                c.floor_y + room * up,
                c.pos[2] + d[1] * c.radius_m * part,
            ];
            if caves.air_value(g, eye) <= 3.0 {
                continue;
            }
            let target = [
                c.pos[0] - d[0] * c.radius_m * 0.6,
                c.floor_y + room * 0.15,
                c.pos[2] - d[1] * c.radius_m * 0.6,
            ];
            return raw(
                format!(
                    "chamber {ci} of cave system {si}, {:.0} m wide and {:.0} m high, from {:.0} m above its floor, sky {:.2}",
                    c.radius_m * 2.0,
                    c.half_height_m * 2.0,
                    eye[1] - c.floor_y,
                    caves.sky_visibility(g, eye)
                ),
                eye,
                target,
            );
        }
    }
    Err("no eye with air in the widest chamber".to_string())
}

/// The light under the widest hole in a roof, from the far side of the room.
fn daylight_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let g = &world.zone.heights;
    let Some(b) = caves
        .beams
        .iter()
        .filter(|b| b.top[1] - b.floor_y > 12.0)
        .max_by(|a, b| a.radius_m.total_cmp(&b.radius_m))
    else {
        return Err("the zone has no hole over a room".to_string());
    };
    let high = b.top[1] - b.floor_y;
    let base = [b.top[0], b.floor_y + 1.8, b.top[2]];
    let (d, far) = open_direction(world, caves, base);
    let back = (far * 0.85).min(high * 1.4 + 15.0);
    let at = [base[0] + d[0] * back, base[1] + 2.0, base[2] + d[1] * back];
    let floor = caves.floor_below(g, at, 60.0).unwrap_or(b.floor_y);
    raw(
        format!(
            "the light of a hole {:.0} m wide, {high:.0} m over the floor, from {back:.0} m",
            b.radius_m * 2.0
        ),
        [at[0], floor + 1.8, at[2]],
        [b.top[0], b.floor_y + high * 0.35, b.top[2]],
    )
}

/// The cavern with the stars, from its floor.
fn stars_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some(r) = caves.star_chamber() else {
        return Err("the zone has no wide dark chamber".to_string());
    };
    let g = &world.zone.heights;
    let c = &caves.systems[r.system].nodes[r.node];
    let mut best: Option<([f32; 3], [f32; 2], f32)> = None;
    for d in DIRS8 {
        for part in [0.75, 0.55, 0.35] {
            let at = [
                c.pos[0] + d[0] * c.radius_m * part,
                c.pos[1],
                c.pos[2] + d[1] * c.radius_m * part,
            ];
            let Some(floor) = caves.floor_below(g, at, 200.0) else {
                continue;
            };
            let eye = [at[0], floor + 2.5, at[2]];
            let far = caves
                .ray_hit(g, eye, [-d[0], 0.12, -d[1]], 400.0)
                .unwrap_or(400.0);
            if best.is_none_or(|b| far > b.2) {
                best = Some((eye, [-d[0], -d[1]], far));
            }
        }
    }
    let Some((eye, d, far)) = best else {
        return Err("no eye with air in the chamber of the stars".to_string());
    };
    raw(
        format!(
            "the stars of chamber {} of cave system {}, {:.0} m wide, looking {far:.0} m",
            r.node,
            r.system,
            c.radius_m * 2.0
        ),
        eye,
        [eye[0] + d[0] * 50.0, eye[1] + 14.0, eye[2] + d[1] * 50.0],
    )
}

/// A view of the highest ledge hook from the low side.
fn ledge_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let g = &world.zone.heights;
    let Some(h) = caves
        .hooks
        .iter()
        .filter(|h| h.kind == bf_worldgen::caves::HookKind::Ledge)
        .max_by(|a, b| a.drop_m().total_cmp(&b.drop_m()))
    else {
        return Err("the zone has no ledge".to_string());
    };
    // The face of the cliff, between the lip and the foot.
    let target = [
        (h.top[0] + h.bottom[0]) * 0.5,
        (h.top[1] + h.bottom[1]) * 0.5,
        (h.top[2] + h.bottom[2]) * 0.5,
    ];
    for (back, up) in [
        (25.0, 4.0),
        (18.0, 3.0),
        (12.0, 2.5),
        (8.0, 1.8),
        (5.0, 1.5),
    ] {
        let eye = [
            h.bottom[0] + h.dir[0] * back,
            h.bottom[1] + up,
            h.bottom[2] + h.dir[1] * back,
        ];
        if caves.air_value(g, eye) <= 1.0 {
            continue;
        }
        // The cliff must be in sight.
        let v = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
        let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let dir = [v[0] / dist, v[1] / dist, v[2] / dist];
        if caves
            .ray_hit(g, eye, dir, dist)
            .is_some_and(|t| t < dist - 3.0)
        {
            continue;
        }
        return raw(
            format!(
                "a cliff of {:.0} m in cave system {} (shelf floor at {:.0}), seen from {back:.0} m out",
                h.drop_m(),
                h.system,
                h.top[1]
            ),
            eye,
            target,
        );
    }
    Err("no eye with air below the ledge".to_string())
}

/// A view of the biggest rock form of a kind on the surface
/// (`bf_worldgen::rocks::views`).
fn rock_form_view(world: &LookWorld, id: &str) -> Result<Raw, String> {
    use bf_worldgen::rocks::views::{best_of, Which};
    let rocks = world.rocks.ok_or("the zone has no rock forms")?;
    let name = id.strip_prefix("rock_").unwrap_or(id);
    let (slug, which) = if let Some(s) = name.strip_suffix("_foot") {
        (s, Which::Foot)
    } else if let Some(s) = name.strip_suffix("_far") {
        (s, Which::Far)
    } else {
        (name, Which::Whole)
    };
    let kind = bf_worldgen::rocks::Kind::ALL
        .into_iter()
        .find(|k| k.slug() == slug)
        .ok_or("unknown rock kind")?;
    let (i, v) = best_of(rocks, world.zone, kind, which)
        .ok_or_else(|| format!("the zone has no {}", kind.name()))?;
    let f = &rocks.forms[i];
    Ok(Raw {
        place: format!(
            "{} {} at ({:.0}, {:.0}, {:.0}), {:.0} m wide, {:.0} m tall",
            kind.name(),
            f.number,
            f.origin[0],
            f.origin[1],
            f.origin[2],
            f.parts_radius() * 2.0,
            f.top_m
        ),
        eye: v.eye,
        target: v.target,
        bear: v.bear,
        hidden: v.hidden,
    })
}

/// A rock form to look at: score, target, size, side to look from, place.
type RockPick = (f32, [f32; 3], f32, [f32; 2], String);

/// The rock form that a cave view looks at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RockView {
    Bridge,
    Stair,
    Mesa,
}

/// A view of one rock form of the second cave pass: the longest bridge,
/// the longest stair of terraces or the tallest mesa, from the side, with
/// the form in sight.
fn rock_view(world: &LookWorld, which: RockView) -> Result<Raw, String> {
    use bf_worldgen::caves::RockKind;
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let g = &world.zone.heights;
    let mut all: Vec<RockPick> = Vec::new();
    for (si, sys) in caves.systems.iter().enumerate() {
        match which {
            RockView::Bridge => {
                for r in sys.rocks.iter().filter(|r| r.kind == RockKind::Bridge) {
                    let (a, b) = (r.path[0], r.path[r.path.len() - 1]);
                    let span = (b[0] - a[0]).hypot(b[2] - a[2]);
                    let m = r.path.len() / 2;
                    let mid = r.path[m];
                    // The open air under the span: a bridge low over a
                    // shallow pit hardly shows.
                    let mut clear = 0.0;
                    while clear < 40.0
                        && caves.air_value(g, [mid[0], mid[1] - r.radii[m] - 2.0 - clear, mid[2]])
                            > 0.5
                    {
                        clear += 2.0;
                    }
                    let side = [
                        -(b[2] - a[2]) / span.max(1e-3),
                        (b[0] - a[0]) / span.max(1e-3),
                    ];
                    let score = span.min(45.0) + 2.0 * clear;
                    {
                        let place = format!(
                            "a natural bridge of {span:.0} m with {clear:.0} m of air under it in cave system {si}"
                        );
                        all.push((score, mid, span.max(20.0), side, place));
                    }
                }
            }
            RockView::Mesa => {
                for r in sys.rocks.iter().filter(|r| r.kind == RockKind::Mesa) {
                    let h = r.path[1][1] - r.path[0][1];
                    let c = sys.nodes[r.node];
                    let axis = [r.path[0][0], r.path[1][1] - h * 0.3, r.path[0][2]];
                    let v = [c.pos[0] - axis[0], c.pos[2] - axis[2]];
                    let l = v[0].hypot(v[1]).max(1e-3);
                    // The side that faces the middle of the chamber.
                    let rr = r.radii[1] * 0.95;
                    let target = [axis[0] + v[0] / l * rr, axis[1], axis[2] + v[1] / l * rr];
                    // A wide block reads as a mesa; a thin tall one is a tower.
                    let score = r.radii[0] * h.min(25.0);
                    {
                        let place = format!(
                            "a mesa {:.0} m wide and {h:.0} m high in cave system {si}",
                            r.radii[0] * 2.0
                        );
                        all.push((
                            score,
                            target,
                            h.max(r.radii[0] * 2.0),
                            [v[0] / l, v[1] / l],
                            place,
                        ));
                    }
                }
            }
            RockView::Stair => {
                // The steps of one chamber that follow each other in the list.
                let mut i = 0;
                let rocks = &sys.rocks;
                while i < rocks.len() {
                    if rocks[i].kind != RockKind::Ledge {
                        i += 1;
                        continue;
                    }
                    // A stair is a run of terrace blocks of one chamber.
                    let mut j = i;
                    while j + 1 < rocks.len()
                        && rocks[j + 1].kind == RockKind::Ledge
                        && rocks[j + 1].node == rocks[i].node
                    {
                        j += 1;
                    }
                    let run = &rocks[i..=j];
                    let tops = run.iter().map(|r| r.path[1][1]);
                    let high = tops.clone().fold(f32::NEG_INFINITY, f32::max);
                    let low = tops.fold(f32::INFINITY, f32::min);
                    let c = sys.nodes[rocks[i].node];
                    // Look at the middle of the stair, between its ends.
                    let n = run.len() as f32;
                    // The step whose top is nearest the middle height.
                    let mid_y = (high + low) * 0.5;
                    let step = run
                        .iter()
                        .min_by(|p, q| {
                            (p.path[1][1] - mid_y)
                                .abs()
                                .total_cmp(&(q.path[1][1] - mid_y).abs())
                        })
                        .map_or([0.0; 3], |r| r.path[1]);
                    // Just above the step, so its top shows.
                    let target = [step[0], step[1] + 2.0, step[2]];
                    let v = [c.pos[0] - target[0], c.pos[2] - target[2]];
                    let l = v[0].hypot(v[1]).max(1e-3);
                    // From the inside, a little to the side, so the steps
                    // show one behind the other.
                    let side = [
                        v[0] / l * 0.8 - v[1] / l * 0.6,
                        v[1] / l * 0.8 + v[0] / l * 0.6,
                    ];
                    let score = high - c.floor_y + n;
                    if run.len() >= 3 {
                        let place = format!(
                            "a stair of terraces ({} blocks) that climbs {:.0} m in cave system {si}",
                            run.len(),
                            high - c.floor_y
                        );
                        all.push((score, target, (high - low).clamp(20.0, 35.0), side, place));
                    }
                    i = j + 1;
                }
            }
        }
    }
    if all.is_empty() {
        return Err("the zone has no such rock form".to_string());
    }
    // The best one first; the next ones if no eye sees the best.
    all.sort_by(|p, q| q.0.total_cmp(&p.0));
    let first = all[0].4.clone();
    for (_, target, size, side, place) in all.into_iter().take(6) {
        // The preferred side first (both sides for a bridge), then all eight.
        let mut dirs = vec![side, [-side[0], -side[1]]];
        dirs.extend(DIRS8.iter().copied());
        // Near views first: the cave haze hides what is far.
        for k in [0.9_f32, 0.7, 0.5, 0.35, 1.2, 0.25] {
            let back = (size * k).clamp(8.0, 45.0);
            let ups: &[f32] = if which == RockView::Bridge {
                &[-0.15, 0.0, -0.3, 0.15]
            } else {
                &[0.2, 0.35, 0.05]
            };
            for &up in ups {
                for d in &dirs {
                    let eye = [
                        target[0] + d[0] * back,
                        target[1] + back * up,
                        target[2] + d[1] * back,
                    ];
                    if caves.air_value(g, eye) <= 2.0 || !caves.in_cave(g, eye) {
                        continue;
                    }
                    let v = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
                    let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    let dir = [v[0] / dist, v[1] / dist, v[2] / dist];
                    // The ray may stop on the rock form itself, short of its
                    // middle, but not on anything well before it.
                    let near = (size * 0.25).clamp(4.0, 12.0);
                    if caves
                        .ray_hit(g, eye, dir, dist)
                        .is_some_and(|t| t < dist - near)
                    {
                        continue;
                    }
                    return raw(format!("{place}, seen from {back:.0} m"), eye, target);
                }
            }
        }
    }
    Err(format!("no clear eye for {first}"))
}

/// The chamber that the Cave tour goes around: the widest one that the
/// tunnels reach from the widest hillside mouth.
fn tour_chamber_view(world: &LookWorld) -> Result<Raw, String> {
    let Some(caves) = world.caves else {
        return Err("the zone has no caves".to_string());
    };
    let Some(tour) = caves.tour(&world.zone.heights, TOUR_REACH_M) else {
        return Err("the zone has no cave tour".to_string());
    };
    chamber_view(world, caves, tour.chamber.system, tour.chamber.node)
}

/// A view across one chamber, from half of its radius.
fn chamber_view(world: &LookWorld, caves: &Caves, si: usize, ci: usize) -> Result<Raw, String> {
    let c = caves.systems[si].nodes[ci];
    debug_assert_eq!(c.kind, NodeKind::Chamber);
    let ground_h = &world.zone.heights;
    let room = c.pos[1] + c.half_height_m - c.floor_y;
    let y = c.floor_y + (room * 0.3).clamp(2.0, 15.0);
    // The first direction with air at the eye, and air at the far side.
    for d in DIRS8 {
        let mut r = c.radius_m * 0.5;
        let mut eye = [c.pos[0] + d[0] * r, y, c.pos[2] + d[1] * r];
        for _ in 0..6 {
            if caves.air_value(ground_h, eye) > 1.0 {
                break;
            }
            r *= 0.75;
            eye = [c.pos[0] + d[0] * r, y, c.pos[2] + d[1] * r];
        }
        if caves.air_value(ground_h, eye) <= 1.0 {
            continue;
        }
        let target = [
            c.pos[0] - d[0] * c.radius_m * 0.8,
            y,
            c.pos[2] - d[1] * c.radius_m * 0.8,
        ];
        return raw(
            format!(
                "chamber {ci} of cave system {si}, {:.0} m wide, {:.0} m from a mouth along the tunnels, eye ({:.0}, {:.0}, {:.0}), sky {:.2}",
                c.radius_m * 2.0,
                c.mouth_path_m,
                eye[0],
                eye[1],
                eye[2],
                caves.sky_visibility(ground_h, eye)
            ),
            eye,
            target,
        );
    }
    Err("no place with air in the chamber".to_string())
}

// ----- Obstacles, smoke, bear, wide -------------------------------------

/// The line from `eye` to `p` stays this far above the ground, in metres.
const SIGHT_CLEARANCE_M: f32 = 0.05;

/// Tells if the ground is not between `eye` and `p` (S-246). It tests 40
/// points on the line; the last 5% next to `p` are left out, because the
/// subject stands on the ground.
pub fn sees(zone: &Zone, eye: [f32; 3], p: [f32; 3]) -> bool {
    (1..40).all(|i| {
        let t = i as f32 / 40.0 * 0.95;
        let q = [
            eye[0] + (p[0] - eye[0]) * t,
            eye[1] + (p[1] - eye[1]) * t,
            eye[2] + (p[2] - eye[2]) * t,
        ];
        q[1] > ground(zone, q[0], q[2]) + SIGHT_CLEARANCE_M
    })
}

/// The first eye that sees all `points`: it goes around `centre` at the
/// distance `dist` (first along `dir`, then 45 degrees more each time)
/// and tries each height of `lifts` above the ground. Gives the eye and
/// false, or the first eye and true (hidden) if no eye sees them.
pub(super) fn eye_that_sees(
    zone: &Zone,
    centre: [f32; 2],
    dir: [f32; 2],
    dist: f32,
    lifts: &[f32],
    points: &[[f32; 3]],
) -> ([f32; 3], bool) {
    let mut first = None;
    for &lift in lifts {
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let (s, c) = a.sin_cos();
            let d = [dir[0] * c - dir[1] * s, dir[0] * s + dir[1] * c];
            let (ex, ez) = (centre[0] - d[0] * dist, centre[1] - d[1] * dist);
            let eye = [ex, ground(zone, ex, ez) + lift, ez];
            first.get_or_insert(eye);
            if points.iter().all(|&p| sees(zone, eye, p)) {
                return (eye, false);
            }
        }
    }
    (first.unwrap_or([centre[0], 0.0, centre[1]]), true)
}

/// A size of the obstacle that sets how far the camera stands, in metres.
fn extent(k: &Kind) -> f32 {
    match k {
        Kind::AshCrust { radius, .. } | Kind::SinkingSand { radius, .. } => *radius,
        Kind::RollingStones { run_m, .. } => run_m * 0.4,
        Kind::Gust { half_length, .. } => half_length * 0.7,
        Kind::VentPush { range } => range * 0.6,
        Kind::VentLaunch { rise, reach } => rise + reach,
        Kind::SteppingStones { half_length, .. } => *half_length,
        Kind::Updraft { height, .. } => height * 0.5,
        Kind::ThornSnag { radius } => radius * 3.0,
        Kind::RockTeeth { half_width, .. } => *half_width,
        Kind::FallingRocks { spread, drop_m, .. } => spread + drop_m * 0.5,
    }
}

/// The heights of the eye above the ground that an obstacle view tries.
const OBSTACLE_LIFTS: [f32; 4] = [3.0, 6.0, 10.0, 16.0];
/// The heights of the eye above `height` that a bear view tries.
const BEAR_LIFTS: [f32; 4] = [0.0, 1.5, 4.0, 8.0];

fn obstacle_view(world: &LookWorld, name: &str) -> Result<Raw, String> {
    let zone = world.zone;
    let (sx, sz) = (world.start[0], world.start[2]);
    let dist2 = |o: &Obstacle| (o.pos[0] - sx).powi(2) + (o.pos[2] - sz).powi(2);
    // The obstacle of this type that is nearest to the start point.
    let best = world
        .obstacles
        .iter()
        .filter(|o| o.kind.name() == name)
        .min_by(|a, b| dist2(a).total_cmp(&dist2(b)).then(a.id.cmp(&b.id)));
    let Some(o) = best else {
        return Err(format!("the zone has no {name}"));
    };
    let d = (extent(&o.kind) * 2.0 + 6.0).clamp(10.0, 45.0);
    let dir = unit2(o.dir, [1.0, 0.0]);
    let up = match &o.kind {
        Kind::Updraft { height, .. } => height * 0.3,
        _ => 0.5,
    };
    let target = [o.pos[0], o.pos[1] + up, o.pos[2]];
    // The centre and the top of the obstacle must show (S-246).
    let top = [o.pos[0], o.pos[1] + up * 2.0, o.pos[2]];
    let (eye, hidden) = eye_that_sees(
        zone,
        [o.pos[0], o.pos[2]],
        dir,
        d,
        &OBSTACLE_LIFTS,
        &[target, top],
    );
    Ok(Raw {
        place: format!(
            "{name} #{} at ({:.0}, {:.0}, {:.0}), difficulty {:.2}, seen from {:.0} m, {:.0} m up",
            o.id,
            o.pos[0],
            o.pos[1],
            o.pos[2],
            o.difficulty,
            d,
            eye[1] - ground(zone, eye[0], eye[2])
        ),
        eye,
        target,
        bear: None,
        hidden,
    })
}

fn smoke_view(world: &LookWorld, front_at: &dyn Fn(f32) -> f32) -> Result<Raw, String> {
    let zone = world.zone;
    // The 16 directions: the 8 of the table and the 8 between them.
    let mut dirs: Vec<[f32; 2]> = DIRS8.to_vec();
    for i in 0..8 {
        let (a, b) = (DIRS8[i], DIRS8[(i + 1) % 8]);
        dirs.push(unit2([a[0] + b[0], a[1] + b[1]], a));
    }
    let mut best: Option<([f32; 2], f32)> = None;
    for d in dirs {
        let front = front_at(d[1].atan2(d[0]));
        if front <= 1.0 {
            continue;
        }
        if best.is_none_or(|(_, f)| front < f) {
            best = Some((d, front));
        }
    }
    let Some((d, front)) = best else {
        return Err("there is no smoke wall yet".to_string());
    };
    let r = (front - 50.0).max(10.0);
    let (ex, ez) = (d[0] * r, d[1] * r);
    let gy = ground(zone, ex, ez);
    raw(
        format!(
            "the nearest part of the smoke wall: front at {front:.0} m from the centre, camera 50 m inside it at ({ex:.0}, {ez:.0})"
        ),
        [ex, gy + 2.5, ez],
        [d[0] * (front + 150.0), gy + 30.0, d[1] * (front + 150.0)],
    )
}

/// The bear in the deepest place of the largest lake near the centre. The
/// eye is 1.6 m away and 0.45 m above the water. The bear starts 0.3 m above
/// the surface, falls in and floats (it needs a few seconds to get wet).
fn swim_lake_view(world: &LookWorld, seed: i64) -> Result<Raw, String> {
    let water = &world.zone.water;
    let lake = water
        .largest_lake_within(NEAR_CENTRE_M)
        .ok_or("the zone has no lake near the centre")?;
    let (x, z) = water.world(lake.deepest_sample.0, lake.deepest_sample.1);
    let level = lake.level;
    let d = DIRS8[(seed.unsigned_abs() % 8) as usize];
    let eye = [x - d[0] * 1.6, level + 0.45, z - d[1] * 1.6];
    Ok(Raw {
        place: format!(
            "the bear floats in lake #{} at ({x:.0}, {z:.0}), water level {level:.1} m, seen from 1.6 m",
            lake.number
        ),
        eye,
        target: [x, level + 0.05, z],
        bear: Some([x, level + 0.3, z]),
        hidden: false,
    })
}

fn bear_view(world: &LookWorld, seed: i64, dist: f32, height: f32) -> Result<Raw, String> {
    let zone = world.zone;
    let [bx, by, bz] = world.start;
    let first = DIRS8[(seed.unsigned_abs() % 8) as usize];
    // The middle and the top of the bear must show (S-246).
    let lifts: Vec<f32> = BEAR_LIFTS.iter().map(|l| l + height).collect();
    let (eye, hidden) = eye_that_sees(
        zone,
        [bx, bz],
        [-first[0], -first[1]],
        dist,
        &lifts,
        &[[bx, by + 0.2, bz], [bx, by + 0.4, bz]],
    );
    Ok(Raw {
        place: format!(
            "the bear at the start point ({bx:.0}, {by:.1}, {bz:.0}), seen from {dist:.1} m, {:.1} m up",
            eye[1] - ground(zone, eye[0], eye[2])
        ),
        eye,
        target: [bx, by + 0.2, bz],
        bear: Some([bx, by + 0.1, bz]),
        hidden,
    })
}

fn wide_view(world: &LookWorld) -> Result<Raw, String> {
    let zone = world.zone;
    // The highest point of a 40 m grid within 500 m of the centre.
    let mut best: Option<(f32, f32, f32)> = None;
    for iz in -12..=12 {
        for ix in -12..=12 {
            let (x, z) = (ix as f32 * 40.0, iz as f32 * 40.0);
            if x * x + z * z > 500.0 * 500.0 {
                continue;
            }
            let h = ground(zone, x, z);
            if best.is_none_or(|(bh, _, _)| h > bh) {
                best = Some((h, x, z));
            }
        }
    }
    let (h, x, z) = best.ok_or("no ground")?;
    let d = unit2([-x, -z], [1.0, 0.0]);
    let eye = [x, h + 2.0, z];
    raw(
        format!("from the highest ground near the centre, ({x:.0}, {h:.0}, {z:.0}), over the zone"),
        eye,
        [x + d[0] * 300.0, h - 15.0, z + d[1] * 300.0],
    )
}

/// The highest steep mountain side in the zone, from its foot.
fn mountain_view(world: &LookWorld) -> Result<Raw, String> {
    let zone = world.zone;
    let mut best: Option<(f32, [f32; 3], [f32; 3])> = None;
    for iz in -22..=22 {
        for ix in -22..=22 {
            let (x, z) = (ix as f32 * 28.0, iz as f32 * 28.0);
            if zone.ground_at(x, z).water > 0.0 {
                continue;
            }
            let h = ground(zone, x, z);
            for d in DIRS8 {
                let up = |m: f32| ground(zone, x + d[0] * m, z + d[1] * m);
                let rise = up(95.0) - up(30.0);
                if best.as_ref().is_some_and(|b| rise <= b.0) || up(12.0) > h + 8.0 {
                    continue;
                }
                let eye = [x, h + 4.0, z];
                let target = [x + d[0] * 70.0, up(70.0), z + d[1] * 70.0];
                let near = [x + d[0] * 45.0, up(45.0) + 1.0, z + d[1] * 45.0];
                if sees(zone, eye, near) {
                    best = Some((rise, eye, target));
                }
            }
        }
    }
    let (rise, eye, target) = best.ok_or("no mountain side in view")?;
    raw(
        format!(
            "a mountain side that rises {rise:.0} m in 65 m, from ({:.0}, {:.0})",
            eye[0], eye[2]
        ),
        eye,
        target,
    )
}

// ----- Free views (S-245) -----------------------------------------------

/// The id of the kind of a free view.
pub const FREE_KIND: &str = "free";

/// The kind of a free view: a place from the command line or a mark.
pub fn free_spec(i: usize) -> KindSpec {
    spec(
        &free_kind(i),
        "Free view",
        "The place of a mark or a bug. Read the picture against `plan/looks.md`, \"All kinds\".",
        false,
        None,
    )
}

/// The name of free view `i`: `free`, `free2`, `free3`.
pub fn free_kind(i: usize) -> String {
    if i == 0 {
        FREE_KIND.to_string()
    } else {
        format!("{FREE_KIND}{}", i + 1)
    }
}

/// The height of the eye of a free view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EyeHeight {
    /// Metres above the ground at the eye, or above the water there.
    AboveGround(f32),
    /// A world height in metres (a mark knows it).
    At(f32),
}

/// A view at a place that a session names (`--bf-look-at`, `--bf-look-bear`,
/// `--bf-look-mark`).
#[derive(Clone, Debug, PartialEq)]
pub struct FreeView {
    pub seed: i64,
    /// The eye, x and z in metres.
    pub x: f32,
    pub z: f32,
    pub height: EyeHeight,
    /// Degrees. Yaw 0 looks to -Z, yaw 90 looks to -X (Godot's turn about
    /// +Y). Pitch is positive up.
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    /// The feet of the bear: x, z, and y if it is known (else the ground).
    pub bear: Option<([f32; 2], Option<f32>)>,
    /// Where the view comes from, in words.
    pub source: String,
}

/// The unit direction of a yaw and a pitch in degrees (see `FreeView`).
pub fn look_dir(yaw_deg: f32, pitch_deg: f32) -> [f32; 3] {
    let (sy, cy) = yaw_deg.to_radians().sin_cos();
    let (sp, cp) = pitch_deg.to_radians().sin_cos();
    [-sy * cp, sp, -cy * cp]
}

/// The yaw and the pitch in degrees of a direction (the inverse of `look_dir`).
pub fn yaw_pitch(dir: [f32; 3]) -> (f32, f32) {
    let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2])
        .sqrt()
        .max(1e-6);
    let d = [dir[0] / l, dir[1] / l, dir[2] / l];
    let yaw = (-d[0]).atan2(-d[2]).to_degrees();
    let pitch = d[1].clamp(-1.0, 1.0).asin().to_degrees();
    (yaw, pitch)
}

fn numbers(text: &str, what: &str) -> Result<Vec<f32>, String> {
    text.split(',')
        .map(|v| {
            v.trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{what}: '{v}' is not a number"))
        })
        .collect()
}

/// Reads `seed,x,z,yaw,pitch[,height[,1]]` (the height above the ground or
/// the water, default 1.5 m; with a 1 at the end, the height in the world, for an eye
/// in a cave).
pub fn parse_look_at(text: &str) -> Result<FreeView, String> {
    let n = numbers(text, "--bf-look-at")?;
    if !(5..=7).contains(&n.len()) {
        return Err("--bf-look-at needs seed,x,z,yaw,pitch[,height[,1]]".to_string());
    }
    Ok(FreeView {
        seed: n[0] as i64,
        x: n[1],
        z: n[2],
        height: match (n.get(5), n.get(6)) {
            (Some(&y), Some(&w)) if w > 0.0 => EyeHeight::At(y),
            (h, _) => EyeHeight::AboveGround(h.copied().unwrap_or(1.5)),
        },
        yaw_deg: n[3],
        pitch_deg: n[4],
        bear: None,
        source: format!("--bf-look-at={text}"),
    })
}

/// Reads `x,z`: the bear stands on the ground there.
pub fn parse_look_bear(text: &str) -> Result<[f32; 2], String> {
    match numbers(text, "--bf-look-bear")?.as_slice() {
        [x, z] => Ok([*x, *z]),
        _ => Err("--bf-look-bear needs x,z".to_string()),
    }
}

/// The free view of mark `n` of a playtest: `events` is the text of
/// `events.jsonl`, `frames` the text of `marks/mark-NN.jsonl`. The seed is
/// the zone before the mark. The eye and the bear are the last frame of the
/// mark. An old mark has no camera direction: the eye then looks at the bear.
pub fn mark_view(events: &str, frames: &str, n: u32) -> Result<FreeView, String> {
    let events: Vec<super::Event> = super::parse_lines(events);
    let mark = events
        .iter()
        .find(|e| e.kind == "mark" && e.value == Some(n as f64))
        .ok_or_else(|| format!("events.jsonl has no mark {n}"))?;
    let seed = events
        .iter()
        .rev()
        .find(|e| e.kind == "zone" && e.t <= mark.t)
        .and_then(|e| e.value)
        .ok_or_else(|| format!("no zone event before mark {n}"))? as i64;
    let frames: Vec<super::FrameRecord> = super::parse_lines(frames);
    let last = frames
        .iter()
        .rev()
        .find(|f| f.camera.is_some())
        .ok_or_else(|| format!("mark {n} has no frame with a camera"))?;
    let eye = last.camera.unwrap_or_default();
    let bear = last.bear.or(mark.pos);
    let dir = match (last.cam_dir, bear) {
        (Some(d), _) => d,
        (None, Some(b)) => [b[0] - eye[0], b[1] + 0.2 - eye[1], b[2] - eye[2]],
        (None, None) => return Err(format!("mark {n} has no camera direction and no bear")),
    };
    let (yaw_deg, pitch_deg) = yaw_pitch(dir);
    Ok(FreeView {
        seed,
        x: eye[0],
        z: eye[2],
        height: EyeHeight::At(eye[1]),
        yaw_deg,
        pitch_deg,
        bear: bear.map(|b| ([b[0], b[2]], Some(b[1]))),
        source: format!("mark {n} at {:.1} s", mark.t),
    })
}

/// The camera view of a free view in its zone.
pub fn free_look_view(zone: &Zone, f: &FreeView, i: usize) -> LookView {
    let eye_y = match f.height {
        EyeHeight::AboveGround(h) => {
            let water = zone.water.at(&zone.heights, f.x, f.z);
            let water = water.map_or(f32::MIN, |w| w.level);
            ground(zone, f.x, f.z).max(water) + h
        }
        EyeHeight::At(y) => y,
    };
    let eye = [f.x, eye_y, f.z];
    let d = look_dir(f.yaw_deg, f.pitch_deg);
    let target = [
        eye[0] + d[0] * 10.0,
        eye[1] + d[1] * 10.0,
        eye[2] + d[2] * 10.0,
    ];
    let bear = f
        .bear
        .map(|([x, z], y)| [x, y.unwrap_or_else(|| ground(zone, x, z) + 0.1), z]);
    let mut place = format!(
        "{}: eye ({:.1}, {:.1}, {:.1}), yaw {:.0}, pitch {:.0}",
        f.source, eye[0], eye[1], eye[2], f.yaw_deg, f.pitch_deg
    );
    if let Some(b) = bear {
        let _ = write!(place, ", bear at ({:.1}, {:.1}, {:.1})", b[0], b[1], b[2]);
    }
    LookView {
        kind: free_kind(i),
        seed: f.seed,
        place,
        eye,
        target,
        bear,
        hidden: false,
    }
}

// ----- Image numbers ----------------------------------------------------

/// The mean brightness of RGB8 data, from 0 to 255 (Rec. 709 weights on
/// the stored values).
pub fn mean_luma(rgb: &[u8]) -> f32 {
    let n = rgb.len() / 3;
    if n == 0 {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for p in rgb.chunks_exact(3) {
        sum += 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
    }
    (sum / n as f64) as f32
}

/// The mean absolute difference of two RGB8 images, per byte, from 0 to
/// 255. A different length gives the largest value.
pub fn frame_change(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 255.0;
    }
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs() as u64)
        .sum();
    sum as f32 / a.len() as f32
}

/// The change of a burst: the largest change between two frames that
/// follow each other.
pub fn burst_change(frames: &[Vec<u8>]) -> f32 {
    frames
        .windows(2)
        .map(|w| frame_change(&w[0], &w[1]))
        .fold(0.0, f32::max)
}

/// A still kind may change by this much between frames (noise of the
/// light and of the streaming).
pub const STILL_LIMIT: f32 = 0.5;

/// The numbers of one view.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewResult {
    pub view: LookView,
    pub brightness: f32,
    pub change: f32,
    /// The size of the picture in pixels.
    pub size: (i32, i32),
    /// The file name of the picture, with no folder.
    pub file: String,
    /// The bear was this far from its place at the shot, in metres (0 if no bear).
    pub bear_error_m: f32,
    /// The pixels that show sky through rock (`--bf-look-leak`), if the
    /// test ran.
    pub leak_px: Option<usize>,
    /// The middle and the least render time of the view, in ms
    /// (`--bf-look-time`), if the test ran.
    pub gpu_ms: Option<(f32, f32)>,
}

/// The middle and the least of some render times.
pub fn middle_and_least(ms: &[f32]) -> Option<(f32, f32)> {
    let mut all = ms.to_vec();
    all.sort_by(f32::total_cmp);
    Some((*all.get(all.len() / 2)?, *all.first()?))
}

/// The most leaking pixels of a good picture.
const LEAK_LIMIT_PX: usize = 40;

/// Checks the numbers of a view against its kind. Gives a list of
/// problems (empty if all is well).
pub fn check(spec: &KindSpec, r: &ViewResult) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(max) = spec.max_brightness {
        if r.brightness > max {
            out.push(format!(
                "BRIGHT: {:.0} of 255, the limit is {:.0}",
                r.brightness, max
            ));
        }
    }
    if spec.still && r.change > STILL_LIMIT {
        out.push(format!(
            "MOVES: change {:.2} between frames, the limit is {:.1}",
            r.change, STILL_LIMIT
        ));
    }
    if r.view.hidden {
        out.push(
            "HIDDEN: the ground hides the subject from every eye that the tour tried".to_string(),
        );
    }
    if let Some(px) = r.leak_px.filter(|&px| px > LEAK_LIMIT_PX) {
        out.push(format!("LEAK: {px} px show sky through rock"));
    }
    if r.bear_error_m > 1.0 {
        out.push(format!(
            "BEAR MOVED: {:.1} m from its place",
            r.bear_error_m
        ));
    }
    out
}

/// The text of a caption file.
pub fn caption(spec: &KindSpec, r: &ViewResult) -> String {
    let v = &r.view;
    let mut out = String::new();
    let _ = writeln!(out, "kind: {} ({})", spec.id, spec.title);
    let _ = writeln!(out, "seed: {}", v.seed);
    let _ = writeln!(out, "place: {}", v.place);
    let _ = writeln!(
        out,
        "camera: eye ({:.1}, {:.1}, {:.1}) looks at ({:.1}, {:.1}, {:.1})",
        v.eye[0], v.eye[1], v.eye[2], v.target[0], v.target[1], v.target[2]
    );
    let _ = writeln!(out, "must be true: {}", spec.must);
    let _ = writeln!(
        out,
        "numbers: brightness {:.1} of 255, change between burst frames {:.2}, picture {}x{}",
        r.brightness, r.change, r.size.0, r.size.1
    );
    for p in check(spec, r) {
        let _ = writeln!(out, "check: {p}");
    }
    out
}

/// The report of a whole tour, as Markdown.
pub fn make_markdown(
    specs: &[KindSpec],
    picks: &[(i64, Vec<Pick>)],
    results: &[ViewResult],
) -> String {
    let mut out = String::from(
        "### Look tour\n\nOne still picture of each kind of thing, with no overlay. Brightness is the mean of the picture (0 to 255). Change is the largest mean difference between two frames that follow each other in a burst of 5 (0 to 255). A line with a check word is a fault of the numbers: look at the picture.\n\n",
    );
    out.push_str(
        "| kind | seed | brightness | change | checks | place |\n|---|---|---|---|---|---|\n",
    );
    for s in specs {
        for r in results.iter().filter(|r| r.view.kind == s.id) {
            let checks = check(s, r).join("; ");
            let _ = writeln!(
                out,
                "| {} | {} | {:.1} | {:.2} | {} | {} |",
                s.id,
                r.view.seed,
                r.brightness,
                r.change,
                if checks.is_empty() { "ok" } else { &checks },
                r.view.place
            );
        }
    }
    if results.iter().any(|r| r.gpu_ms.is_some()) {
        out.push_str("\n| kind | seed | render gpu ms, middle | least |\n|---|---|---|---|\n");
        for r in results {
            if let Some((middle, least)) = r.gpu_ms {
                let (kind, seed) = (&r.view.kind, r.view.seed);
                let _ = writeln!(out, "| {kind} | {seed} | {middle:.2} | {least:.2} |");
            }
        }
    }
    let mut missing = String::new();
    for (seed, list) in picks {
        for p in list.iter().filter(|p| p.view.is_none()) {
            let _ = writeln!(missing, "- seed {seed}, {}: {}", p.kind, p.missing);
        }
    }
    if !missing.is_empty() {
        out.push_str("\nViews that the zone does not have:\n\n");
        out.push_str(&missing);
    }
    out
}

/// The report of a whole tour, as JSON.
pub fn make_json(picks: &[(i64, Vec<Pick>)], results: &[ViewResult], specs: &[KindSpec]) -> Value {
    let views: Vec<Value> = results
        .iter()
        .map(|r| {
            let spec = specs.iter().find(|s| s.id == r.view.kind);
            json!({
                "kind": r.view.kind,
                "seed": r.view.seed,
                "place": r.view.place,
                "eye": r.view.eye,
                "target": r.view.target,
                "brightness": r.brightness,
                "change": r.change,
                "width": r.size.0,
                "height": r.size.1,
                "file": r.file,
                "leak_px": r.leak_px,
                "gpu_ms": r.gpu_ms.map(|t| t.0),
                "gpu_ms_least": r.gpu_ms.map(|t| t.1),
                "checks": spec.map(|s| check(s, r)).unwrap_or_default(),
            })
        })
        .collect();
    let missing: Vec<Value> = picks
        .iter()
        .flat_map(|(seed, list)| {
            list.iter()
                .filter(|p| p.view.is_none())
                .map(move |p| json!({ "seed": seed, "kind": p.kind, "why": p.missing }))
        })
        .collect();
    json!({ "views": views, "missing": missing })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bf_worldgen::caves::CaveParams;
    use bf_worldgen::fingerprint::{GAME_SIZE, GAME_SPACING};
    use bf_worldgen::highlands::{generate, HighlandsParams};
    use bf_worldgen::obstacles::{place_obstacles, ObstacleParams};
    use bf_worldgen::smoke::{SmokeEdge, SmokeParams};

    struct Built {
        zone: Zone,
        caves: Caves,
        obstacles: Vec<Obstacle>,
        rocks: bf_worldgen::rocks::Rocks,
        edge: SmokeEdge,
    }

    fn build(seed: u32) -> Built {
        let mut zone = generate(seed, GAME_SIZE, GAME_SPACING, &HighlandsParams::default());
        let smoke = SmokeParams::default();
        let caves = Caves::generate(&zone, &smoke, &CaveParams::default());
        let params = ObstacleParams {
            keep_out: caves
                .mouths()
                .map(|m| [m.pos[0], m.pos[2], m.exempt_radius_m + 8.0])
                .collect(),
            ..ObstacleParams::default()
        };
        let obstacles = place_obstacles(&mut zone, &params);
        let half = zone.heights.world_size() * 0.5;
        let edge = SmokeEdge::new(seed as i64, half, smoke);
        let recipe =
            bf_worldgen::recipe::ZoneRecipe::plain(seed, &bf_worldgen::recipe::Base::default());
        let rocks = bf_worldgen::rocks::place(&zone, Some(&caves), &obstacles, &recipe);
        Built {
            zone,
            caves,
            obstacles,
            rocks,
            edge,
        }
    }

    fn picks(b: &Built, seed: i64) -> Vec<Pick> {
        let (sx, sz) = b.zone.start_point();
        let start = [sx, ground(&b.zone, sx, sz), sz];
        let world = LookWorld {
            zone: &b.zone,
            caves: Some(&b.caves),
            obstacles: &b.obstacles,
            rocks: Some(&b.rocks),
            start,
        };
        select_views(&world, seed, &|a| b.edge.sample(a, 0.0).front_m)
    }

    #[test]
    fn one_entry_for_each_kind_in_order() {
        let b = build(7);
        let p = picks(&b, 7);
        let k = kinds();
        assert_eq!(p.len(), k.len());
        for (pick, spec) in p.iter().zip(&k) {
            assert_eq!(pick.kind, spec.id);
        }
        // 9 water and cave kinds and their 4 second views (S-245), the cave rim (S-186), 5
        // kinds of the cave rework, 3 rock forms of the cave shape pass, the many-mouth
        // view, 4 cave water kinds, 6 special cave rooms, 11 obstacles, the wall, 1 swimming
        // bear, 2 bears, 1 wide view, the lip and the foot of a fall, 4 far mouths and 3
        // sinkhole views (look_mouths.rs), 3 views of each kind of rock form, the light and
        // the stars of a giant cavern, 1 mountain side.
        assert_eq!(
            k.len(),
            3 + 9
                + 4
                + 1
                + 5
                + 3
                + 1
                + 4
                + 6
                + 11
                + 1
                + 1
                + 2
                + 1
                + 2
                + 3
                + 4
                + 3
                + 3 * bf_worldgen::rocks::Kind::ALL.len()
        );
    }

    #[test]
    fn views_are_the_same_in_each_run() {
        let b = build(1);
        assert_eq!(picks(&b, 1), picks(&b, 1));
        let c = build(1);
        assert_eq!(picks(&b, 1), picks(&c, 1));
    }

    #[test]
    fn views_are_sane_on_three_seeds() {
        for seed in [1u32, 7, 42] {
            let b = build(seed);
            let p = picks(&b, seed as i64);
            for pick in &p {
                if let Some(v) = &pick.view {
                    for c in v.eye.iter().chain(&v.target) {
                        assert!(c.is_finite(), "{} {seed}", pick.kind);
                    }
                    let d: f32 = (0..3).map(|i| (v.eye[i] - v.target[i]).powi(2)).sum();
                    assert!(d.sqrt() > 0.5, "{} seed {seed}: eye on target", pick.kind);
                    // A view outside a cave is above the ground.
                    let outside = !matches!(
                        pick.kind.as_str(),
                        "tunnel"
                            | "deep_chamber"
                            | "chamber_tour"
                            | "drop_landing"
                            | "drop_up"
                            | "cavern"
                            | "cave_daylight"
                            | "cave_stars"
                            | "cave_ledge"
                            | "cave_bridge"
                            | "cave_stair"
                            | "cave_mesa"
                            | "cave_pool"
                            | "cave_stream"
                            | "cave_fall"
                            | "cave_glow"
                            | "cave_lake"
                            | "cave_gours"
                            | "cave_crystals"
                            | "cave_sponge"
                            | "cave_canyon"
                            | "cave_ribs"
                    );
                    if outside {
                        let g = ground(&b.zone, v.eye[0], v.eye[2]);
                        assert!(
                            v.eye[1] > g,
                            "{} seed {seed}: eye {} under the ground {g}",
                            pick.kind,
                            v.eye[1]
                        );
                    }
                } else {
                    assert!(!pick.missing.is_empty());
                }
            }
            // The kinds that every zone has.
            for must in ["smoke_wall", "bear_near", "bear_far", "wide"] {
                assert!(
                    p.iter().any(|x| x.kind == must && x.view.is_some()),
                    "seed {seed} has no {must}"
                );
            }
            // The deep chamber is inside a cave.
            if let Some(v) = p
                .iter()
                .find(|x| x.kind == "deep_chamber")
                .and_then(|x| x.view.as_ref())
            {
                assert!(b.caves.in_cave(&b.zone.heights, v.eye), "seed {seed}");
            }
        }
    }

    #[test]
    fn bear_views_put_the_bear_at_the_start() {
        let b = build(42);
        let p = picks(&b, 42);
        let near = p.iter().find(|x| x.kind == "bear_near").unwrap();
        let far = p.iter().find(|x| x.kind == "bear_far").unwrap();
        let (n, f) = (near.view.as_ref().unwrap(), far.view.as_ref().unwrap());
        assert_eq!(n.bear, f.bear);
        let dn = ((n.eye[0] - n.target[0]).powi(2) + (n.eye[2] - n.target[2]).powi(2)).sqrt();
        let df = ((f.eye[0] - f.target[0]).powi(2) + (f.eye[2] - f.target[2]).powi(2)).sqrt();
        assert!((dn - 2.2).abs() < 0.01 && (df - 30.0).abs() < 0.01);
        // Other kinds do not show the bear. The swimming bear does, and the
        // foot of a rock form shows it for scale.
        let rock_foot = |k: &str| k.starts_with("rock_") && k.ends_with("_foot");
        assert!(p
            .iter()
            .filter(|x| !x.kind.starts_with("bear_")
                && x.kind != "swim_lake"
                && !rock_foot(&x.kind))
            .all(|x| x.view.as_ref().is_none_or(|v| v.bear.is_none())));
    }

    #[test]
    fn the_swimming_bear_is_in_a_lake_and_the_eye_is_just_above_the_water() {
        let mut seen = 0;
        for seed in [1i64, 7, 42] {
            let b = build(seed as u32);
            let p = picks(&b, seed);
            let pick = p.iter().find(|x| x.kind == "swim_lake").unwrap();
            let Some(v) = &pick.view else {
                continue;
            };
            seen += 1;
            let bear = v.bear.unwrap();
            let here = b.zone.water.at(&b.zone.heights, bear[0], bear[2]);
            let here = here.expect("the bear is over water");
            assert!(here.depth > 0.5, "seed {seed}: depth {}", here.depth);
            // The bear starts 0.3 m above the surface and falls in.
            assert!((bear[1] - here.level - 0.3).abs() < 1e-3);
            assert!((v.eye[1] - here.level - 0.45).abs() < 1e-3);
        }
        assert!(seen >= 2, "most of the seeds have a lake near the centre");
    }

    #[test]
    fn smoke_view_stands_inside_the_front() {
        let b = build(7);
        let p = picks(&b, 7);
        let v = p
            .iter()
            .find(|x| x.kind == "smoke_wall")
            .unwrap()
            .view
            .as_ref()
            .unwrap();
        let r = (v.eye[0].powi(2) + v.eye[2].powi(2)).sqrt();
        let angle = v.eye[2].atan2(v.eye[0]);
        let front = b.edge.sample(angle, 0.0).front_m;
        assert!((front - 50.0 - r).abs() < 2.0, "r {r}, front {front}");
        // The look direction is away from the centre.
        let out = v.target[0] * v.eye[0] + v.target[2] * v.eye[2];
        assert!(out > 0.0);
    }

    #[test]
    fn brightness_and_change() {
        let black = vec![0u8; 30];
        let white = vec![255u8; 30];
        assert_eq!(mean_luma(&black), 0.0);
        assert!((mean_luma(&white) - 255.0).abs() < 0.01);
        assert_eq!(frame_change(&black, &black), 0.0);
        assert_eq!(frame_change(&black, &white), 255.0);
        assert_eq!(frame_change(&black, &white[..9]), 255.0);
        let mut grey = black.clone();
        grey[0] = 30; // one byte of 30 changes by 1.
        assert!((frame_change(&black, &grey) - 1.0).abs() < 1e-6);
        let frames = vec![black.clone(), grey.clone(), grey.clone(), white.clone()];
        assert!((burst_change(&frames) - 254.0).abs() < 1e-3);
        assert_eq!(burst_change(&frames[..3]), 1.0);
        assert_eq!(burst_change(&[]), 0.0);
    }

    #[test]
    fn checks_name_the_fault() {
        let k = kinds();
        let deep = k.iter().find(|s| s.id == "deep_chamber").unwrap();
        let view = LookView {
            kind: "deep_chamber".into(),
            seed: 1,
            place: "x".into(),
            eye: [0.0; 3],
            target: [1.0, 0.0, 0.0],
            bear: None,
            hidden: false,
        };
        let mut r = ViewResult {
            view,
            brightness: 20.0,
            change: 0.1,
            size: (1920, 1080),
            file: "a.png".into(),
            bear_error_m: 0.0,
            leak_px: None,
            gpu_ms: middle_and_least(&[9.0, 4.0, 5.0]),
        };
        assert!(check(deep, &r).is_empty());
        r.brightness = 140.0;
        r.change = 3.0;
        let c = check(deep, &r);
        assert!(c[0].starts_with("BRIGHT") && c[1].starts_with("MOVES"));
        let text = caption(deep, &r);
        assert!(text.contains("seed: 1") && text.contains("must be true:"));
        let md = make_markdown(&k, &[(1, vec![])], &[r.clone()]);
        assert!(md.contains("| deep_chamber | 1 | 140.0 |"));
        assert!(md.contains("| deep_chamber | 1 | 5.00 | 4.00 |"));
        assert_eq!(
            make_json(&[], &[r], &k)["views"][0]["checks"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn obstacle_and_bear_views_see_their_subject() {
        for seed in [1u32, 7, 42] {
            let b = build(seed);
            let mut shown = 0;
            for pick in picks(&b, seed as i64) {
                let subject = pick.kind.starts_with("obstacle_") || pick.kind.starts_with("bear_");
                let Some(v) = pick.view.filter(|_| subject) else {
                    continue;
                };
                if !v.hidden {
                    assert!(sees(&b.zone, v.eye, v.target), "{} seed {seed}", v.kind);
                    shown += 1;
                }
            }
            assert!(shown > 0, "seed {seed}: no subject shows");
        }
    }

    #[test]
    fn a_ridge_hides_a_point() {
        let b = build(1);
        let (x, z) = (0.0, 0.0);
        let g = ground(&b.zone, x, z);
        // Straight down from high above: nothing is between.
        assert!(sees(&b.zone, [x, g + 50.0, z + 0.1], [x, g + 0.2, z]));
        // From 100 m under the ground: the ground is between.
        assert!(!sees(&b.zone, [x + 30.0, g - 100.0, z], [x, g + 0.2, z]));
    }

    #[test]
    fn yaw_and_pitch_go_both_ways() {
        assert!((look_dir(0.0, 0.0)[2] + 1.0).abs() < 1e-6);
        assert!((look_dir(90.0, 0.0)[0] + 1.0).abs() < 1e-6);
        for (y, p) in [(0.0, 0.0), (37.0, -12.0), (-150.0, 40.0), (179.0, 5.0)] {
            let (y2, p2) = yaw_pitch(look_dir(y, p));
            assert!(
                (y - y2).abs() < 1e-3 && (p - p2).abs() < 1e-3,
                "{y} {p}: {y2} {p2}"
            );
        }
    }

    #[test]
    fn free_view_from_the_command_line() {
        let f = parse_look_at("7,-256,201,90,-10").unwrap();
        assert_eq!((f.seed, f.x, f.z), (7, -256.0, 201.0));
        assert_eq!(f.height, EyeHeight::AboveGround(1.5));
        assert_eq!(
            parse_look_at("7,1,2,3,4,0.5").unwrap().height,
            EyeHeight::AboveGround(0.5)
        );
        assert!(parse_look_at("7,1,2").is_err());
        assert!(parse_look_at("7,1,x,3,4").is_err());
        assert_eq!(parse_look_bear("3,-4").unwrap(), [3.0, -4.0]);
        assert!(parse_look_bear("3").is_err());
        let b = build(7);
        let mut f = f;
        f.bear = Some(([-255.0, 201.0], None));
        let v = free_look_view(&b.zone, &f, 0);
        let g = ground(&b.zone, -256.0, 201.0);
        assert!((v.eye[1] - g - 1.5).abs() < 1e-3);
        assert!(v.target[0] < v.eye[0], "yaw 90 looks to -X");
        let bear = v.bear.unwrap();
        assert!((bear[1] - ground(&b.zone, -255.0, 201.0) - 0.1).abs() < 1e-3);
        assert_eq!(v.kind, FREE_KIND);
    }

    #[test]
    fn mark_gives_the_view_of_the_player() {
        let events = concat!(
            r#"{"t":1.0,"kind":"zone","info":"","value":1.0}"#,
            "\n",
            r#"{"t":5.0,"kind":"zone","info":"","value":42.0}"#,
            "\n",
            r#"{"t":9.0,"kind":"mark","info":"Mark 1","value":1.0,"pos":[10.0,3.0,20.0]}"#,
            "\n",
            r#"{"t":20.0,"kind":"zone","info":"","value":7.0}"#,
            "\n",
        );
        let frames = concat!(
            r#"{"t":8.9,"ms":16.0,"bear":[10.0,3.0,20.0],"camera":[10.0,4.0,23.0],"cam_dir":[0.0,0.0,-1.0],"move":[0,0],"look":[0,0]}"#,
            "\n",
        );
        let f = mark_view(events, frames, 1).unwrap();
        assert_eq!(f.seed, 42);
        assert_eq!(f.height, EyeHeight::At(4.0));
        assert!(f.yaw_deg.abs() < 1e-3 && f.pitch_deg.abs() < 1e-3);
        assert_eq!(f.bear, Some(([10.0, 20.0], Some(3.0))));
        // An old mark with no direction looks at the bear.
        let old = r#"{"t":8.9,"ms":16.0,"bear":[10.0,3.0,20.0],"camera":[10.0,3.2,23.0],"move":[0,0],"look":[0,0]}"#;
        let f = mark_view(events, old, 1).unwrap();
        assert!(f.yaw_deg.abs() < 1e-3);
        assert!(mark_view(events, frames, 2).is_err());
    }
}

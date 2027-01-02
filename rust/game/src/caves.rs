//! `BfCaves`: the walkable caves (S-164, `plan/demo-2.md`, "Walkable
//! caves").
//!
//! The terrain makes the cave layer and a `CaveWorld` for each zone
//! (`crate::cave_mesh`). This node is the thin part that talks to Godot:
//!
//! - **Chunks.** The zone has a list of the 32 m chunks that can have a
//!   cave wall, and of the rim chunks at the mouths. Worker threads
//!   (`rayon`) make the mesh of a chunk when the camera comes within
//!   `mesh_radius_m`. The rim chunks always have a mesh, so a hole in
//!   the ground never shows the sky.
//! - **Collision.** A chunk within `collision_radius_m` of the bear gets
//!   a `StaticBody3D` with a `ConcavePolygonShape3D`. A chunk gets its
//!   collision before its mesh: the jobs and the uploads for the bear
//!   come first.
//! - **Budget.** The main thread makes at most `meshes_per_frame` meshes
//!   and `collisions_per_frame` collision shapes in each frame.
//! - **Outside.** If the camera is outside and far from all mouths, the
//!   chunks under the ground are hidden (not the rim chunks).
//! - **Events** for the recorder: `cave_enter`, `cave_leave` and
//!   `cave_no_collision` (the bear is near a cave chunk with no
//!   collision).

use crate::atmosphere::{BfAtmosphere, ATMOSPHERE_GROUP};
use crate::bear::{BEAR_GROUP, GRIP_META, SOFT_META};
use crate::cave_mesh::{
    build_chunk, chunk_distance, CaveMeshParams, CaveWorld, ChunkInput, ChunkKey, ChunkMesh,
};
use crate::mouth_caps::MouthCaps;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use bf_worldgen::cave_mesh::{
    build_far_chunk, far_chunk_centre, far_chunks, ALL_ROCK_M, FAR_CHUNK_M,
};
use bf_worldgen::caves::{sees_mouth, Caves, Mouth, Tour, TOUR_REACH_M};
use bf_worldgen::geology::Rock;
use bf_worldgen::looks::GroundPalette;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::light_3d::Param as LightParam;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::rendering_server::GlobalShaderParameterType;
use godot::classes::{
    ArrayMesh, Camera3D, CollisionShape3D, ConcavePolygonShape3D, CylinderMesh, DirectionalLight3D,
    INode3D, Material, MeshInstance3D, Node3D, OmniLight3D, Os, RenderingServer, Shader,
    ShaderMaterial, SphereMesh, StaticBody3D, Time,
};
use godot::prelude::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The group that holds the `BfCaves` node.
pub const CAVES_GROUP: &str = "bf_caves";

/// The shader of the cave walls.
const CAVE_SHADER: &str = include_str!("cave.gdshader");
/// The soft shafts of light under the holes (the second cave pass).
const BEAM_SHADER: &str = include_str!("cave_beam.gdshader");
/// The dark shell behind the walls (`BfCaves::backstop_sky`). It draws at
/// the far plane: depth 0 in the Mobile renderer since Godot 4.3
/// (godotengine.org/article/introducing-reverse-z).
const BACKSTOP_SHADER: &str = "shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled, shadows_disabled;
uniform vec3 colour = vec3(0.0);
uniform bool at_far_plane = false;
void vertex() {
	POSITION = PROJECTION_MATRIX * MODELVIEW_MATRIX * vec4(VERTEX, 1.0);
	if (at_far_plane) {
		POSITION.z = 1e-7 * POSITION.w;
	}
}
void fragment() {
	ALBEDO = colour;
}
";
/// The radius of the shell mesh. The node scales it to the end of the haze:
/// all walls there have its colour. With no haze, its depth is the far plane.
const BACKSTOP_M: f32 = 20.0;

/// The name of the global shader uniform with the sky visibility at the
/// bear (0 to 1). The fur shader reads it (`global uniform float`).
pub const CAVE_SKY_GLOBAL: &str = "bf_cave_sky";

/// How much less light the sky gives to a side that looks away from it.
pub const SKY_SHAPE_GLOBAL: &str = "bf_sky_shape";

/// Makes the global shader uniform `bf_cave_sky` (1: open sky) if it does
/// not exist. Call it before a shader that reads it is compiled.
pub fn register_cave_sky_global() {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // Godot prints an error if a name is added twice, and a lookup of the
    // name is for the editor only. So the game keeps its own flag.
    if DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    RenderingServer::singleton().global_shader_parameter_add(
        &StringName::from(CAVE_SKY_GLOBAL),
        GlobalShaderParameterType::FLOAT,
        &1.0f32.to_variant(),
    );
    RenderingServer::singleton().global_shader_parameter_add(
        &StringName::from(SKY_SHAPE_GLOBAL),
        GlobalShaderParameterType::FLOAT,
        &0.0f32.to_variant(),
    );
}

/// One colour family of the cave rock (the light pass): a name, the
/// colour of its main rock (sRGB) and its weight in the recipe of a zone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RockFamily {
    pub name: &'static str,
    pub colour: [f32; 3],
    pub weight: f32,
}

/// The colour families of the cave rock. A zone takes three of them, by
/// these weights. The warm brown is the old rock colour.
pub const ROCK_FAMILIES: [RockFamily; 6] = [
    RockFamily {
        name: "warm brown",
        colour: [0.44, 0.32, 0.25],
        weight: 0.25,
    },
    RockFamily {
        name: "pale limestone",
        colour: [0.55, 0.46, 0.35],
        weight: 0.2,
    },
    RockFamily {
        name: "ochre sandstone",
        colour: [0.58, 0.40, 0.22],
        weight: 0.18,
    },
    RockFamily {
        name: "iron red",
        colour: [0.52, 0.27, 0.19],
        weight: 0.15,
    },
    RockFamily {
        name: "blue-grey basalt",
        colour: [0.33, 0.35, 0.39],
        weight: 0.12,
    },
    RockFamily {
        name: "green-grey slate",
        colour: [0.36, 0.40, 0.35],
        weight: 0.1,
    },
];

/// How the caves in a rock of a planet look.
struct RockTones {
    /// The colours of the hard and the soft beds (sRGB).
    hard: [f32; 3],
    soft: [f32; 3],
    /// How flat the faces are, the beds, the cracks (0 to 1), and the cracks
    /// for each side of a block. Cracks under 0 are columns: how strong they
    /// show, and then their width in metres.
    breaks: [f32; 4],
    /// Speckles, veins, the shine of ice, drips (0 to 1).
    look: [f32; 4],
    /// The form that its minerals or its layers draw, and its size in metres.
    form: (Pattern, f32),
}

/// What the minerals or the layers of a rock draw on a cave wall
/// (`draw_form` in `cave.gdshader`). The columns of basalt have their own
/// place there (`breaks`).
#[derive(Clone, Copy)]
enum Pattern {
    None = 0,
    /// Worn blocks, and pale crystals in the stone.
    Blocks = 2,
    /// Cubes with square steps.
    Cubes = 3,
    /// Sets of thin beds that lean each their own way: old dunes.
    Dunes = 4,
    /// White sheets of old cracks.
    Sheets = 5,
    /// Fans of long blades.
    Blades = 6,
    /// Plates of dry mud on the floor.
    Plates = 7,
    /// Thin hard plates that stand out: boxwork.
    Boxes = 8,
    /// What running water leaves: spoon-shaped hollows, sharp ribs between
    /// grooves, and rows of dark flint.
    Hollows = 9,
}

/// The lightness (linear) that the rocks of the caves lie round, and how much
/// of the true difference stays (1: all).
const ROCK_MIDDLE: f32 = 0.2;
const ROCK_CONTRAST: f32 = 0.42;

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The look of each rock. The colours are those of clean stone.
fn rock_tones(rock: Rock) -> RockTones {
    let (hard, soft, breaks, look) = match rock {
        Rock::Limestone => (
            [0.70, 0.65, 0.54],
            [0.45, 0.41, 0.36],
            [0.7, 1.0, 0.45, 0.8],
            [0.1, 0.0, 0.0, 0.5],
        ),
        Rock::Marble => (
            [0.80, 0.80, 0.78],
            [0.42, 0.47, 0.52],
            [0.35, 0.0, 0.0, 1.0],
            [0.0, 0.85, 0.15, 0.0],
        ),
        Rock::Gypsum => (
            [0.82, 0.77, 0.68],
            [0.52, 0.44, 0.38],
            [0.8, 0.9, 0.6, 1.3],
            [0.0, 0.0, 0.1, 0.0],
        ),
        Rock::Salt => (
            [0.82, 0.60, 0.48],
            [0.58, 0.33, 0.26],
            [0.0, 0.7, 0.0, 1.0],
            [0.0, 0.0, 0.1, 0.4],
        ),
        Rock::Sandstone => (
            [0.76, 0.48, 0.28],
            [0.48, 0.24, 0.15],
            [0.75, 1.0, 0.3, 0.5],
            [0.15, 0.0, 0.0, 0.35],
        ),
        Rock::Quartzite => (
            [0.70, 0.58, 0.58],
            [0.38, 0.29, 0.34],
            [1.0, 0.9, 0.0, 0.8],
            [0.1, 0.0, 0.0, 0.0],
        ),
        Rock::Mudstone => (
            [0.54, 0.49, 0.40],
            [0.42, 0.31, 0.32],
            [0.2, 0.9, 0.0, 1.0],
            [0.0, 0.0, 0.0, 0.6],
        ),
        Rock::Basalt => (
            [0.32, 0.34, 0.39],
            [0.19, 0.18, 0.20],
            // Nearly no beds. Under 0: columns, and the last is their width.
            [0.85, 0.1, -1.0, 1.35],
            [0.25, 0.0, 0.0, 0.4],
        ),
        Rock::Granite => (
            [0.62, 0.56, 0.53],
            [0.44, 0.40, 0.40],
            [1.0, 0.0, 0.0, 1.0],
            [0.8, 0.0, 0.0, 0.0],
        ),
        Rock::Ironstone => (
            [0.40, 0.18, 0.12],
            [0.66, 0.43, 0.20],
            [0.6, 0.6, 0.0, 1.0],
            [0.3, 0.0, 0.0, 0.7],
        ),
        Rock::Ice => (
            // Old ice with no air in it is blue, and grey with the dust of its
            // layers. Paler, a cave in it had no shape in its own light.
            [0.36, 0.60, 0.74],
            [0.13, 0.31, 0.47],
            [0.55, 0.5, 0.0, 1.0],
            [0.0, 0.25, 1.0, 0.0],
        ),
    };
    let form = match rock {
        Rock::Granite => (Pattern::Blocks, 2.6),
        Rock::Quartzite => (Pattern::Blocks, 1.7),
        Rock::Salt => (Pattern::Cubes, 1.5),
        Rock::Sandstone => (Pattern::Dunes, 2.3),
        Rock::Ice => (Pattern::Sheets, 2.8),
        Rock::Gypsum => (Pattern::Blades, 1.7),
        Rock::Mudstone => (Pattern::Plates, 0.75),
        Rock::Ironstone => (Pattern::Boxes, 0.8),
        Rock::Limestone => (Pattern::Hollows, 0.45),
        Rock::Marble => (Pattern::Hollows, 0.8),
        Rock::Basalt => (Pattern::None, 1.0),
    };
    RockTones {
        hard,
        soft,
        breaks,
        look,
        form,
    }
}

/// Gives the three colour families of a zone: a seeded choice by the
/// weights, with no family two times.
pub fn pick_families(seed: u32) -> [RockFamily; 3] {
    let mut left: Vec<RockFamily> = ROCK_FAMILIES.to_vec();
    let mut h = seed.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    let mut out = [ROCK_FAMILIES[0]; 3];
    for slot in out.iter_mut() {
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297A_2D39);
        h ^= h >> 15;
        let total: f32 = left.iter().map(|f| f.weight).sum();
        let mut r = (h & 0xFFFF) as f32 / 65536.0 * total;
        let mut i = 0;
        while i + 1 < left.len() && r >= left[i].weight {
            r -= left[i].weight;
            i += 1;
        }
        *slot = left.remove(i);
    }
    out
}

/// The colours of the stars of a cavern (sRGB): blue, teal, violet, green.
const STAR_COLOURS: [[f32; 3]; 4] = [
    [0.35, 0.68, 0.98],
    [0.28, 0.85, 0.82],
    [0.66, 0.50, 0.98],
    [0.45, 0.88, 0.50],
];

/// A shaft of light for the cave shader: `[x, radius, z, strength]`, and
/// the heights of its floor and of its top.
type ShaftAir = ([f32; 4], [f32; 2]);

/// The three shafts nearest to `cam`. Each one fades to nothing at the
/// distance of the fourth, so a change of place in the list does not show.
fn nearest_shafts(caves: &Caves, cam: [f32; 3], strength: f32, reach: f32) -> [ShaftAir; 3] {
    const FAR_M: f32 = 400.0;
    let mut near = [(FAR_M, None); 4];
    for b in caves.beams.iter().filter(|b| b.top[1] - b.floor_y >= 4.0) {
        let y = cam[1].clamp(b.floor_y, b.top[1]);
        let d = (cam[0] - b.top[0])
            .hypot(cam[2] - b.top[2])
            .hypot(cam[1] - y);
        if d < near[3].0 {
            near[3] = (d, Some(b));
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
    }
    let end = near[3].0;
    [0, 1, 2].map(|i| {
        let (d, Some(b)) = near[i] else {
            return ([0.0, 1.0, 0.0, 0.0], [0.0, 0.0]);
        };
        let t = ((end - d) / (end * 0.3)).clamp(0.0, 1.0);
        let r = b.radius_m + (b.top[1] - b.floor_y) * caves.params.beam_spread * 0.5;
        (
            [
                b.top[0],
                r * reach,
                b.top[2],
                strength * t * t * (3.0 - 2.0 * t),
            ],
            [b.floor_y, b.top[1]],
        )
    })
}

/// Gives where the cave haze starts and where it is full, in metres, for
/// a chamber `width` metres wide (0 out of a cave): at least the small
/// cave values, a part of the width in a cavern, and at most `max_end`.
pub fn haze_range(
    width: f32,
    min_start: f32,
    min_end: f32,
    start_per_width: f32,
    end_per_width: f32,
    max_end: f32,
) -> (f32, f32) {
    let min_start = min_start.max(0.0);
    let min_end = min_end.max(min_start + 1.0);
    let end = (width.max(0.0) * end_per_width.max(0.0)).clamp(min_end, max_end.max(min_end));
    let start = (width.max(0.0) * start_per_width.max(0.0))
        .min(end * 0.5)
        .max(min_start)
        .min(end - 1.0);
    (start, end)
}

/// Counts one running chunk job, from its start to its end.
struct JobGuard(Arc<AtomicUsize>);

impl JobGuard {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self(count.clone())
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Gives a colour in linear light from sRGB.
fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// A chunk stays this much longer than its radius, so a chunk at the
/// edge does not go and come all the time, in metres.
const KEEP_EXTRA_M: f32 = 16.0;

/// The mesh radius is never smaller than this, in metres.
const MIN_MESH_RADIUS_M: f32 = 16.0;

/// A finished job of a worker thread.
struct Built {
    generation: u64,
    mesh: ChunkMesh,
    build_ms: f32,
    /// A far chunk (the coarse far walls of a big chamber).
    far: bool,
}

/// What the node has for one chunk.
#[derive(Default)]
struct Chunk {
    /// A rim chunk always has a mesh.
    rim: bool,
    /// The geometry, when a worker made it.
    data: Option<Arc<ChunkMesh>>,
    /// A worker makes the geometry now.
    job: bool,
    mesh: Option<Gd<MeshInstance3D>>,
    body: Option<Gd<StaticBody3D>>,
    /// The mesh is visible.
    shown: bool,
}

/// `true` if a chunk is as near to a mouth as its number says.
fn seen_from(mouths: &[([f32; 3], f32)], key: ChunkKey) -> bool {
    mouths.iter().any(|(p, r)| chunk_distance(key, *p) <= *r)
}

/// The rock shows this much farther than the cap of a mouth, in metres.
const CAP_STEP_M: f32 = 3.0;

impl Chunk {
    /// The chunk has geometry, and it has no triangles.
    fn is_empty(&self) -> bool {
        self.data.as_ref().is_some_and(|d| d.indices.is_empty())
    }
    fn has_mesh(&self) -> bool {
        self.mesh.is_some() || self.is_empty()
    }
    fn has_body(&self) -> bool {
        self.body.is_some() || self.is_empty()
    }
}

/// The numbers for the overlay, the recorder and the Cave tour.
#[derive(Clone, Copy, Debug, Default)]
pub struct CaveStats {
    /// Chunks with a mesh node.
    pub meshes: usize,
    /// Chunks with a mesh node that shows now.
    pub shown: usize,
    /// Chunks with a collision body.
    pub bodies: usize,
    /// Chunks that wait for a worker or for an upload.
    pub queue: usize,
    /// Jobs on the worker threads now.
    pub jobs: usize,
    /// The CPU time of the cave work in the last frame (uploads,
    /// frees and the chunk list), in milliseconds.
    pub upload_ms: f32,
    /// The longest such frame since the zone showed, in milliseconds.
    pub max_upload_ms: f32,
    /// The longest chunk build on a worker, in milliseconds.
    pub max_build_ms: f32,
    /// The triangles of the meshes that show.
    pub triangles: usize,
}

/// The walkable caves: chunk meshes near the camera and collision near
/// the bear.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfCaves {
    /// If this is off, the node shows no caves and makes no collision.
    /// The holes in the ground stay (the terrain makes them).
    #[export]
    #[init(val = true)]
    enabled: bool,

    /// Chunks within this distance of the camera get a mesh, in metres.
    /// The first cut of the GPU budget is 64.
    #[export]
    #[init(val = 96.0)]
    mesh_radius_m: f32,

    /// Chunks within this distance of the bear get collision, in metres.
    #[export]
    #[init(val = 20.0)]
    collision_radius_m: f32,

    /// The most meshes that the main thread makes in one frame.
    #[export]
    #[init(val = 2)]
    meshes_per_frame: i32,

    /// The most collision shapes that the main thread makes in one frame.
    #[export]
    #[init(val = 1)]
    collisions_per_frame: i32,

    /// The most chunk jobs on the worker threads at one time.
    #[export]
    #[init(val = 6)]
    max_jobs: i32,

    /// From outside, the camera sees the chunks under the ground only
    /// this near to a mouth, in metres. Farther away they are hidden.
    #[export]
    #[init(val = 70.0)]
    outside_view_m: f32,

    /// The grip of the cave walls for a bear that climbs (0 to 1).
    #[export]
    #[init(val = 0.85)]
    wall_grip: f32,

    /// The cave colour is multiplied by this value (the shader).
    #[export]
    #[init(val = 1.0)]
    brightness: f32,

    /// How much the grain texture of the ground changes the cave colour
    /// (0 to 1). The terrain uses 1.
    #[export]
    #[init(val = 1.0)]
    grain_strength: f32,

    /// The cave mesh lies this far under the ground at the line where the
    /// terrain is cut, in metres.
    #[export]
    #[init(val = CaveMeshParams::default().rim_sink_m)]
    rim_sink_m: f32,

    /// Past that line the mesh goes on under the terrain and bends down
    /// this far, in metres. It hides the gaps at a mouth far away, where
    /// the terrain is made of coarse rings.
    #[export]
    #[init(val = CaveMeshParams::default().skirt_m)]
    skirt_m: f32,

    /// How much the rock in the open light at a mouth takes the ground
    /// colour of its world (0 to 1).
    #[export]
    #[init(val = CaveMeshParams::default().world_colour_part)]
    world_colour_part: f32,

    /// A vertex less than this below the ground, with a normal that
    /// points up, is a part of the ground surface, in metres.
    #[export]
    #[init(val = CaveMeshParams::default().ground_eps_m)]
    ground_eps_m: f32,

    /// The colour of the cave rock (sRGB).
    #[export]
    #[init(val = Color::from_rgb(0.44, 0.32, 0.25))]
    rock_colour: Color,

    /// The `cave_no_collision` event: the bear is this near to a cave
    /// chunk that has no collision, in metres.
    #[export]
    #[init(val = 4.0)]
    no_collision_m: f32,

    /// The share of the sun and the sky of the zone that a cave wall
    /// with no sky gets (the AO floor, 0 to 1). The light pass keeps it
    /// low: deep in a cave the rock has its own light (`cave_light`).
    #[export]
    #[init(val = 0.06)]
    dark_level: f32,

    /// The colour of the cave haze with no sky (sRGB): a dark brown, so
    /// the far rock goes dark with distance and the near lit shapes show
    /// against it (the light pass).
    #[export]
    #[init(val = Color::from_rgb(0.1, 0.075, 0.055))]
    cave_fog_colour: Color,

    /// The cave haze starts at least this far from the camera, in metres.
    /// Nearer rock has no haze (the light pass).
    #[export]
    #[init(val = 30.0)]
    haze_start_m: f32,

    /// The cave haze is full at least at this distance (small caves), in
    /// metres.
    #[export]
    #[init(val = 120.0)]
    haze_end_m: f32,

    /// In a chamber, the haze starts at this part of its width and is full
    /// at `haze_end_per_width` of its width, so a bigger cavern shows more
    /// of itself (Mikey, Dec 20: push the haze back only in large
    /// caverns, which come in many sizes).
    #[export]
    #[init(val = 0.3)]
    haze_start_per_width: f32,

    /// See `haze_start_per_width`.
    #[export]
    #[init(val = 1.5)]
    haze_end_per_width: f32,

    /// The haze is full at this distance at most, in the biggest cavern,
    /// in metres. The far walls are not drawn past the haze end, so a
    /// near haze saves GPU time (the old games hid their draw distance
    /// the same way).
    #[export]
    #[init(val = 560.0)]
    cavern_haze_end_m: f32,

    /// If this is off, the caves have no haze and the far walls show to
    /// `far_radius_m`: a clear view to look at the caves in a test.
    /// `--bf-cave-haze=off` turns it off for one process; the dev menu
    /// has a switch.
    #[export]
    #[init(val = true)]
    cave_haze: bool,

    /// How dark the caves are: the dim light of the rock where no sky
    /// reaches. 0 is black; the default is dim but easy to see (Mikey's
    /// choice, Dec 20); 2 is bright.
    #[export]
    #[init(val = 0.8)]
    cave_light: f32,

    /// How much darker the lower faces of the rock are than its tops (0
    /// to 1), so the ledges and the cliff tops show.
    #[export]
    #[init(val = 0.55)]
    cave_under_dark: f32,

    /// How much one side of the rock is lighter than the other (0 to 1),
    /// so a cliff has a lit side and a shaded side.
    #[export]
    #[init(val = 0.35)]
    cave_key_part: f32,

    /// The extra light on the rock near the camera: at this distance it
    /// is half of `near_light_gain`, in metres.
    #[export]
    #[init(val = 14.0)]
    near_light_m: f32,

    /// The extra light on the rock at the camera (0: none, 1: double).
    #[export]
    #[init(val = 0.5)]
    near_light_gain: f32,

    /// The size of one region of rock colour, in metres. Each region
    /// takes one of the three colour families of the zone.
    #[export]
    #[init(val = 110.0)]
    family_cell_m: f32,

    /// How much the colour families change the rock colour (0: none).
    #[export]
    #[init(val = 0.85)]
    family_part: f32,

    /// How much the families are brought to the lightness of the main
    /// rock (0: each keeps its own; 1: all the same), so that no region
    /// glows in the dim light.
    #[export]
    #[init(val = 0.75)]
    family_level: f32,

    /// A layer of one colour family is this many bands of rock thick
    /// (a band is 3.5 m). In height a family changes only at the edge
    /// of a layer, so a wall shows lines of other rock.
    #[export]
    #[init(val = 4.0)]
    family_layers: f32,

    /// The part of a layer (0 to 1) over which one colour family blends
    /// into the next, so a column has no hard painted line.
    #[export]
    #[init(val = 0.45)]
    family_edge: f32,

    /// The change of tone between two bands of rock (0 to 1).
    #[export]
    #[init(val = 0.12)]
    strata_part: f32,

    /// How dark and saturated the wet patches of rock are (0: none).
    #[export]
    #[init(val = 0.35)]
    wet_part: f32,

    /// The colour of the dim light of the rock (sRGB, a neutral grey).
    #[export]
    #[init(val = Color::from_rgb(0.62, 0.62, 0.64))]
    cave_ambient: Color,

    /// The daylight on the patch under a sinkhole or a drop hole.
    #[export]
    #[init(val = 0.5)]
    sky_light_strength: f32,

    /// How dark a crack or a corner of the cave rock gets (0 to 1).
    #[export]
    #[init(val = CaveMeshParams::default().crevice_dark)]
    crevice_dark: f32,

    /// The shafts of light under the sinkholes and the drop holes: how
    /// strong they show (0: none).
    #[export]
    #[init(val = 0.05)]
    beam_strength: f32,

    /// How strong the smoky air glows round a shaft of light, in the
    /// middle of it (0: no glow). The haze of the caves shows it, so the
    /// forms in front of a shaft are dark shapes.
    #[export]
    #[init(val = 0.05)]
    shaft_air: f32,

    /// The glow of the air reaches this many times the radius of the
    /// light on the floor (half of it is left there).
    #[export]
    #[init(val = 1.2)]
    shaft_air_reach: f32,

    /// The strength of the cool light in the cavern with the glowing
    /// points on its roof (0: only the points glow).
    #[export]
    #[init(val = 0.5)]
    star_light: f32,

    /// The haze of that cavern: this part of the colour of the points.
    #[export]
    #[init(val = 0.05)]
    star_haze: f32,

    /// How strong the points on that roof glow (0: no points).
    #[export]
    #[init(val = 2.4)]
    star_glow: f32,

    /// The colour of the shafts of light (sRGB).
    #[export]
    #[init(val = Color::from_rgb(1.0, 0.86, 0.62))]
    beam_colour: Color,

    /// The fog colour of the cave walls near the sky. It matches the
    /// smog outside (sRGB).
    #[export]
    #[init(val = Color::from_rgb(0.74, 0.60, 0.42))]
    smog_fog_colour: Color,

    /// The fog density of the cave walls near the sky, for each metre.
    /// It matches the smog outside.
    #[export]
    #[init(val = 0.006)]
    smog_fog_density: f32,

    /// The size of the cells that can hold a glowing mineral, in metres.
    #[export]
    #[init(val = CaveMeshParams::default().mineral_cell_m)]
    mineral_cell_m: f32,

    /// The share of the cells that hold a glowing mineral (0 to 1).
    #[export]
    #[init(val = CaveMeshParams::default().mineral_chance)]
    mineral_chance: f32,

    /// The radius of the glow of one mineral, in metres.
    #[export]
    #[init(val = CaveMeshParams::default().mineral_radius_m)]
    mineral_radius_m: f32,

    /// Minerals grow only where the sky visibility is below this value.
    #[export]
    #[init(val = CaveMeshParams::default().mineral_sky_max)]
    mineral_sky_max: f32,

    /// The light of a mineral. The colour is cyan or amber (sRGB).
    #[export]
    #[init(val = 2.0)]
    mineral_strength: f32,

    /// Within this distance of the camera a mineral glows less, so it
    /// reads as a glint and not as a bright gem up close, in metres.
    #[export]
    #[init(val = 16.0)]
    mineral_near_m: f32,

    /// The part of its glow that a mineral keeps at the camera (0 to 1).
    #[export]
    #[init(val = 0.35)]
    mineral_near_part: f32,

    /// How small the bright core of a mineral is (1: the whole glow
    /// area; higher: a smaller core), so a mineral reads as a glint.
    #[export]
    #[init(val = 5.0)]
    mineral_sharpness: f32,

    /// The first colour of the minerals (sRGB).
    #[export]
    #[init(val = Color::from_rgb(0.15, 0.85, 0.75))]
    mineral_colour_a: Color,

    /// The second colour of the minerals (sRGB).
    #[export]
    #[init(val = Color::from_rgb(0.95, 0.55, 0.15))]
    mineral_colour_b: Color,

    /// The deep-cave cut (S-166). If this is on, the camera is in a cave
    /// with a sky visibility below `cut_sky` and no mouth is in view: the
    /// terrain hides and the sun makes no shadows. `--bf-cave-cut=off`
    /// turns it off for one process.
    #[export]
    #[init(val = true)]
    deep_cut: bool,

    /// The cut starts when the sky visibility at the camera is below
    /// this value.
    #[export]
    #[init(val = 0.02)]
    cut_sky: f32,

    /// A mouth that is nearer than this and in view stops the cut, in
    /// metres.
    #[export]
    #[init(val = 90.0)]
    cut_mouth_view_m: f32,

    /// The cut starts only when its conditions hold this long, in
    /// seconds. It stops at once. On seed 2 the cut went on and off about
    /// 30 times in 70 s in Mikey's play (2026-12-20).
    #[export]
    #[init(val = 0.5)]
    cut_on_delay_s: f32,

    /// When a zone shows, one tiny triangle of each cave material is
    /// drawn in front of the camera for `WARMUP_FRAMES` frames, so their
    /// shaders and pipelines compile in the zone load and not in the first
    /// big cavern (2026-12-20: an 816 ms freeze on seed 2).
    #[export]
    #[init(val = true)]
    shader_warmup: bool,

    /// The far view (the cave rework): a chamber at least
    /// `far_min_width_m` wide gets coarse walls (4 m voxels) that show
    /// past `mesh_radius_m`, so a big cavern looks big. They sit
    /// `far_push_m` behind the near walls, which hide them up close.
    #[export]
    #[init(val = true)]
    far_view: bool,

    /// The chambers with far walls are at least this wide, in metres. 0:
    /// every cave wall has far walls. A room of 112 m with a lobe has
    /// views longer than `mesh_radius_m`, and a gap there showed the sky.
    #[export]
    #[init(val = 0.0)]
    far_min_width_m: f32,

    /// The far walls show within this distance of a camera in a cave,
    /// in metres.
    #[export]
    #[init(val = 560.0)]
    far_radius_m: f32,

    /// The far walls are this far behind the near walls, in metres.
    /// They have no rough bumps, so they sit far enough back that the
    /// rough near walls hide them.
    #[export]
    #[init(val = 3.0)]
    far_push_m: f32,

    /// In a cave with less sky visibility than this, a dark shell at the
    /// end of the haze hides all things outside the hill, while no mouth
    /// is in the picture.
    #[export]
    #[init(val = 0.9)]
    backstop_sky: f32,

    /// The dark shell behind the walls (`backstop_sky`).
    backstop: Option<Gd<MeshInstance3D>>,

    /// For each mouth: the place of the eye at the last ray test, and if
    /// the opening was in sight (`mouth_in_frame`).
    mouth_seen: Vec<Option<(Vector3, bool)>>,

    /// The width of the chamber of the camera now, in metres (smooth; 0
    /// out of a cave). The haze distances follow it.
    room_width_m: f32,
    /// How much the camera is in a cave now (0 to 1, smooth). The haze
    /// of the cave shader follows it.
    cam_in_cave: f32,
    /// The cavern with the stars: its middle, its half size (0: none) and
    /// the colour of the stars (linear).
    star_zone: (Vector3, Vector3, [f32; 3]),
    /// The light that the rock of a planet gives the air of its caves (linear):
    /// far walls go over into it, so a big room shows how deep it is.
    rock_air: [f32; 3],
    /// How much the camera is in that cavern now (0 to 1, smooth).
    cam_in_stars: f32,
    /// The far chunks of the zone.
    far: BTreeMap<ChunkKey, Chunk>,
    /// The sky visibility at the bear that the fur shader gets (smooth).
    sky_at_bear: f32,
    /// The deep-cave cut is on now.
    cut_on: bool,
    /// How long the conditions of the cut have held while it is off, in
    /// seconds.
    cut_wait_s: f32,
    /// The smog fog of the walls near the sky is on (`set_smog_fog_on`).
    #[init(val = true)]
    smog_on: bool,
    /// The fog of the environment that the walls near the sky last got:
    /// colour (linear), density, height and height density.
    #[init(val = [f32::NAN; 6])]
    smog_seen: [f32; 6],
    /// The sun, for the glow of the smog toward it.
    sun: Option<Gd<DirectionalLight3D>>,
    world: Option<Arc<CaveWorld>>,
    params: Arc<CaveMeshParams>,
    generation: u64,
    /// In the order of the keys: the bodies of a frame go in this order
    /// too, and a hash map has another order in each run (S-260).
    chunks: BTreeMap<ChunkKey, Chunk>,
    sender: Option<Sender<Built>>,
    /// The chunk jobs that run on the worker threads now. The game waits
    /// for them when it quits: a job that still runs when Godot unloads
    /// the library crashes the process.
    running: Arc<AtomicUsize>,
    receiver: Option<Receiver<Built>>,
    /// Jobs of all zones that did not finish yet.
    jobs: usize,
    /// The game runs with `--fixed-fps`: each frame waits for its jobs.
    fixed_fps: bool,
    material: Option<Gd<ShaderMaterial>>,
    far_material: Option<Gd<ShaderMaterial>>,
    /// The shafts of light of the zone.
    beams: Vec<Gd<MeshInstance3D>>,
    /// The dark ends of the ways in, for an eye outside.
    caps: MouthCaps,
    /// The warm-up meshes and the frames that they still show.
    warmup: Vec<Gd<MeshInstance3D>>,
    warmup_light: Option<Gd<OmniLight3D>>,
    warmup_frames: u32,
    terrain: Option<Gd<BfTerrain>>,
    /// All chunks under the ground show now (not only the rim chunks).
    inside_shown: bool,
    /// If not, those show that are so near to one of these mouths.
    shown_from: Vec<([f32; 3], f32)>,
    /// The bear was in a cave in the last frame.
    bear_in_cave: bool,
    /// The time of the last `cave_no_collision` event, in seconds.
    last_no_collision_s: f64,
    events: Vec<String>,
    stats: CaveStats,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfCaves {
    fn ready(&mut self) {
        self.base_mut().add_to_group(CAVES_GROUP);
        self.fixed_fps = crate::autoplay::fixed_fps();
        // `--bf-caves=off` on the command line hides the caves (a test
        // in a new process).
        for arg in Os::singleton().get_cmdline_user_args().as_slice() {
            if *arg == "--bf-caves=off" {
                self.enabled = false;
            } else if *arg == "--bf-cave-cut=off" {
                self.deep_cut = false;
            } else if *arg == "--bf-cave-far=off" {
                self.far_view = false;
            } else if *arg == "--bf-cave-haze=off" {
                self.cave_haze = false;
            } else if *arg == "--bf-cave-warmup=off" {
                self.shader_warmup = false;
            }
        }
        register_cave_sky_global();
        self.sky_at_bear = 1.0;
        let (sender, receiver) = channel();
        self.sender = Some(sender);
        self.receiver = Some(receiver);
        let tree = self.base().get_tree();
        if let Some(mut node) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            let on_zone = self.base().callable("on_zone_changed");
            node.connect("zone_changed", &on_zone);
            self.terrain = node.try_cast::<BfTerrain>().ok();
        }
    }

    fn process(&mut self, _delta: f64) {
        self.receive();
        self.step_warmup();
        if (!self.enabled || self.world.is_none()) && (self.cut_on || self.sky_at_bear < 1.0) {
            self.reset_light();
        }
        if !self.enabled || self.world.is_none() {
            let any = self
                .chunks
                .values()
                .any(|c| c.mesh.is_some() || c.body.is_some());
            if any {
                self.free_nodes();
            }
            return;
        }
        let Some(camera) = self.base().get_viewport().and_then(|v| v.get_camera_3d()) else {
            return;
        };
        let cam = camera.get_global_position();
        // The middle of the bear.
        let bear = self
            .base()
            .get_tree()
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|b| b.try_cast::<Node3D>().ok())
            .map(|b| b.get_global_position() + Vector3::new(0.0, 0.2, 0.0))
            .unwrap_or(cam);
        let start = Instant::now();
        self.update(cam, bear);
        self.update_light(&camera, cam, bear, _delta as f32);
        self.follow_smog();
        self.stats.upload_ms = start.elapsed().as_secs_f32() * 1000.0;
        self.stats.max_upload_ms = self.stats.max_upload_ms.max(self.stats.upload_ms);
        self.watch_bear(bear);
    }

    fn exit_tree(&mut self) {
        // The jobs hold only `Arc`s and a sender. They end by themselves,
        // but the game waits for them (at most 5 s), so none still runs
        // when Godot unloads the library at the end.
        self.receiver = None;
        self.sender = None;
        let start = Instant::now();
        while self.running.load(Ordering::Acquire) > 0 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(2));
        }
        // A worker thread spins a little in its pool before it sleeps.
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[godot_api]
impl BfCaves {
    /// Called when the terrain shows a new zone: all chunks are new.
    #[func]
    fn on_zone_changed(&mut self) {
        self.free_nodes();
        self.chunks.clear();
        self.far.clear();
        self.mouth_seen.clear();
        self.generation += 1;
        self.stats = CaveStats::default();
        self.inside_shown = true;
        self.bear_in_cave = false;
        self.reset_light();
        self.world = self
            .terrain
            .as_ref()
            .and_then(|t| t.bind().cave_world().cloned());
        let Some(world) = self.world.clone() else {
            return;
        };
        self.params = Arc::new(self.mesh_params());
        let ground = self.terrain.as_ref().and_then(|t| {
            let t = t.bind();
            t.recipe().map(|r| r.looks.ground)
        });
        self.set_families(world.caves.seed, ground);
        self.set_rocks(&world.caves, ground);
        self.set_sun_map();
        self.set_stars(&world.caves);
        for &key in &world.wall_chunks {
            self.chunks.entry(key).or_default();
        }
        self.make_beams(&world);
        let material = self.material();
        let mut parent = self.to_gd().upcast::<Node3D>();
        self.caps = MouthCaps::new(&world.caves, &mut parent, &material);
        self.start_warmup();
        for &key in &world.rim_chunks {
            self.chunks.entry(key).or_default().rim = true;
        }
        self.far.clear();
        self.mouth_seen.clear();
        for key in far_chunks(&world.caves, self.far_min_width_m) {
            self.far.insert(key, Chunk::default());
        }
        let mouths: Vec<String> = world
            .caves
            .mouths()
            .map(|m| {
                format!(
                    "{:?} ({:.0}, {:.0}, {:.0}) {:.0} m wide",
                    m.kind,
                    m.pos[0],
                    m.pos[1],
                    m.pos[2],
                    m.radius_m * 2.0
                )
            })
            .collect();
        godot_print!(
            "BfCaves: {} systems, {} wall chunks, {} rim chunks, mouths: {}",
            world.caves.systems.len(),
            world.wall_chunks.len(),
            world.rim_chunks.len(),
            mouths.join(", ")
        );
    }

    /// Turns the caves on or off (the dev menu).
    #[func]
    pub fn set_caves_enabled(&mut self, on: bool) {
        self.enabled = on;
    }

    /// Turns the cave haze on or off (the dev menu, `--bf-cave-haze=off`).
    /// With no haze, the far walls show to `far_radius_m`.
    #[func]
    pub fn set_cave_haze_on(&mut self, on: bool) {
        self.cave_haze = on;
        let end = self.haze_end_now();
        let haze = if on { 1.0f32 } else { 0.0 };
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("haze_on", &haze.to_variant());
            m.set_shader_parameter("haze_end_m", &end.to_variant());
        }
    }

    /// Turns the smog fog of the walls near the sky on or off. The look
    /// tour turns it off with the fog of the environment (`--hide fog`),
    /// so the ground at a mouth does not show paler than the ground
    /// around it.
    #[func]
    pub fn set_smog_fog_on(&mut self, on: bool) {
        self.smog_on = on;
        self.smog_seen = [f32::NAN; 6];
        let density = if on {
            self.smog_fog_density.max(0.0)
        } else {
            0.0
        };
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("smog_fog_density", &density.to_variant());
            m.set_shader_parameter("smog_height_density", &0.0f32.to_variant());
        }
    }

    /// Gives the walls near the sky the fog of the environment now (the
    /// atmosphere of the zone sets it, and the smoke at the edge makes it
    /// thicker), so the rock at a mouth fogs as the ground around it.
    fn follow_smog(&mut self) {
        if !self.smog_on {
            return;
        }
        let Some(world) = self.base().get_viewport().and_then(|v| v.find_world_3d()) else {
            return;
        };
        let Some(env) = world.get_environment() else {
            return;
        };
        if !env.is_fog_enabled() {
            return;
        }
        // The fog glows toward the sun (`fog_sun_scatter`), as in the
        // environment: the sun is the first visible directional light.
        if !self.sun.as_ref().is_some_and(|l| l.is_instance_valid()) {
            self.sun = self
                .base()
                .get_tree()
                .get_root()
                .find_children_ex("*")
                .type_("DirectionalLight3D")
                .recursive(true)
                .owned(false)
                .done()
                .iter_shared()
                .find_map(|n| n.try_cast::<DirectionalLight3D>().ok());
        }
        let (dir, glow) = crate::atmosphere::fog_glow(&env, self.sun.as_ref());
        let c = env.get_fog_light_color().srgb_to_linear();
        let e = env.get_fog_light_energy();
        let now = [
            c.r * e,
            c.g * e,
            c.b * e,
            env.get_fog_density(),
            env.get_fog_height(),
            env.get_fog_height_density(),
        ];
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("sun_dir", &dir.to_variant());
            m.set_shader_parameter("sun_scatter", &glow.to_variant());
        }
        if now == self.smog_seen {
            return;
        }
        self.smog_seen = now;
        let colour = Vector3::new(now[0], now[1], now[2]).to_variant();
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("smog_fog_colour", &colour);
            m.set_shader_parameter("smog_fog_density", &now[3].to_variant());
            m.set_shader_parameter("smog_height", &now[4].to_variant());
            m.set_shader_parameter("smog_height_density", &now[5].to_variant());
        }
    }

    /// Tells if a point is in cave air under the ground. There is no
    /// smoke there, also past the smoke wall (`BfSmokeEdge`).
    #[func]
    pub fn is_in_cave(&self, at: Vector3) -> bool {
        self.world
            .as_ref()
            .is_some_and(|w| w.caves.in_cave(&w.ground, [at.x, at.y, at.z]))
    }

    /// Tells if the cave haze is on.
    #[func]
    pub fn is_cave_haze_on(&self) -> bool {
        self.cave_haze
    }

    /// Puts the bear on dry ground in front of the nearest cave mouth
    /// (the dev menu, S-187), looking at the mouth. The bear leaves a
    /// swim; the fur stays as wet as it is. The result has `pos` (the
    /// landing), `mouth` (the mouth), `in_view` (the mouth is in view from
    /// it), `kind` and `distance` (the way from the bear to the mouth in
    /// metres). It is empty if the caves
    /// are off or the zone has no mouth with a dry spot.
    #[func]
    pub fn go_to_nearest_mouth(&mut self) -> VarDictionary {
        let mut found = VarDictionary::new();
        let tree = self.base().get_tree();
        let bear = tree
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|n| n.try_cast::<crate::bear::BfBear>().ok());
        let (Some(mut bear), Some(world), Some(terrain)) =
            (bear, self.world.clone(), self.terrain.clone())
        else {
            return found;
        };
        if !self.enabled {
            return found;
        }
        let from = bear.get_global_position();
        let wet = |x: f32, z: f32| terrain.bind().water_at(x, z).is_some();
        let Some(l) = world
            .caves
            .nearest_landing(&world.ground, &world.mask, from.x, from.z, wet)
        else {
            return found;
        };
        let pos = Vector3::new(l.pos[0], l.pos[1] + 0.3, l.pos[2]);
        bear.bind_mut()
            .go_to_facing(pos, Vector2::new(l.look[0], l.look[1]));
        let mouth = Vector3::new(l.mouth.pos[0], l.mouth.pos[1], l.mouth.pos[2]);
        godot_print!(
            "BfCaves: the bear is at ({:.0}, {:.0}, {:.0}), in front of a {:?} mouth at ({:.0}, {:.0}, {:.0})",
            pos.x, pos.y, pos.z, l.mouth.kind, mouth.x, mouth.y, mouth.z
        );
        found.set("pos", pos);
        found.set("mouth", mouth);
        found.set("kind", format!("{:?}", l.mouth.kind));
        found.set("in_view", sees_mouth(&world.ground, &l.mouth, l.pos, &wet));
        found.set("distance", (mouth.x - from.x).hypot(mouth.z - from.z));
        found
    }

    /// Gives the number of cave mouths in the zone (0 until the zone is
    /// ready).
    #[func]
    pub fn mouth_count(&self) -> i64 {
        self.world
            .as_ref()
            .map_or(0, |w| w.caves.mouths().count() as i64)
    }

    /// Tells if the deep-cave cut is allowed (`--bf-cave-cut=off`).
    #[func]
    pub fn is_deep_cut_enabled(&self) -> bool {
        self.deep_cut
    }

    /// Tells if the caves are on.
    #[func]
    pub fn is_caves_enabled(&self) -> bool {
        self.enabled
    }

    /// The camera is in a cave or near a mouth: all walls near it show.
    pub fn shows_inside(&self) -> bool {
        self.inside_shown
    }

    /// Gives the events since the last call (the recorder reads them).
    #[func]
    pub fn take_events(&mut self) -> PackedStringArray {
        let list: Vec<GString> = self.events.drain(..).map(|e| GString::from(&e)).collect();
        PackedStringArray::from(list.as_slice())
    }

    /// Gives the numbers of the caves as one line for the overlay.
    #[func]
    pub fn debug_text(&self) -> GString {
        if !self.enabled {
            return GString::from("off");
        }
        let Some(world) = &self.world else {
            return GString::from("no caves in this zone");
        };
        let s = self.stats;
        GString::from(&format!(
            "{} systems, chunks {} (mesh {}, shown {}, collision {}), queue {}, jobs {}, \
             {}k triangles, frame {:.2} ms (max {:.2}), build max {:.1} ms",
            world.caves.systems.len(),
            self.chunks.len(),
            s.meshes,
            s.shown,
            s.bodies,
            s.queue,
            s.jobs,
            s.triangles / 1000,
            s.upload_ms,
            s.max_upload_ms,
            s.max_build_ms
        ))
    }

    /// Gives the points of the Cave tour path, or an empty array if the
    /// zone has no cave. `tour_parts` gives the part of each point (0
    /// outside, 1 tunnel, 2 chamber, 3 back).
    #[func]
    pub fn tour_points(&self) -> PackedVector3Array {
        self.tour()
            .map(|t| {
                t.points
                    .iter()
                    .map(|p| Vector3::new(p[0], p[1], p[2]))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Gives the part of each point of `tour_points`.
    #[func]
    pub fn tour_parts(&self) -> PackedInt32Array {
        self.tour()
            .map(|t| t.parts.iter().map(|&p| p as i32).collect())
            .unwrap_or_default()
    }

    /// Gives the cave data at a place for the recorder: an empty
    /// dictionary if the place is not in a cave.
    #[func]
    pub fn recorder_state(&self, at: Vector3) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(world) = &self.world else {
            return d;
        };
        let p = [at.x, at.y + 0.2, at.z];
        if !world.caves.in_cave(&world.ground, p) {
            return d;
        }
        let s = self.stats;
        d.set("sky", world.caves.sky_visibility(&world.ground, p));
        d.set("meshes", s.meshes as i64);
        d.set("bodies", s.bodies as i64);
        d.set("queue", s.queue as i64);
        d.set("upload_ms", s.upload_ms);
        d
    }
}

impl BfCaves {
    /// Gives the numbers now.
    pub fn stats(&self) -> CaveStats {
        self.stats
    }

    /// Tells if the deep-cave cut is on now.
    pub fn is_cut_on(&self) -> bool {
        self.cut_on
    }

    /// Gives the camera path of the Cave tour test, or `None` if the
    /// zone has no cave.
    pub fn tour(&self) -> Option<Tour> {
        let world = self.world.as_ref()?;
        world.caves.tour(&world.ground, TOUR_REACH_M)
    }

    /// Gives the shader the three shafts of light nearest to the camera,
    /// for the glow of the air around them. The third fades out before
    /// another takes its place.
    fn light_the_air(&mut self, caves: &Caves, cam: [f32; 3]) {
        if self.cam_in_cave <= 0.0 || self.shaft_air <= 0.0 {
            return;
        }
        let shafts = nearest_shafts(
            caves,
            cam,
            self.shaft_air.max(0.0),
            self.shaft_air_reach.max(0.1),
        );
        let mut air = PackedVector4Array::new();
        let mut high = PackedVector2Array::new();
        for (a, y) in shafts {
            air.push(Vector4::new(a[0], a[1], a[2], a[3]));
            high.push(Vector2::new(y[0], y[1]));
        }
        let c = srgb_to_linear([self.beam_colour.r, self.beam_colour.g, self.beam_colour.b]);
        let colour = Vector3::new(c[0], c[1], c[2]).to_variant();
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("shaft_air", &air.to_variant());
            m.set_shader_parameter("shaft_y", &high.to_variant());
            m.set_shader_parameter("shaft_colour", &colour);
        }
    }

    /// The distances where the cave haze starts and where it is full
    /// now: they grow with the width of the chamber of the camera.
    fn haze_now(&self) -> (f32, f32) {
        haze_range(
            self.room_width_m,
            self.haze_start_m,
            self.haze_end_m,
            self.haze_start_per_width,
            self.haze_end_per_width,
            self.cavern_haze_end_m,
        )
    }

    fn haze_end_now(&self) -> f32 {
        self.haze_now().1
    }

    /// Gives the big shadows of the hills and the layers of the ground to the
    /// materials.
    fn set_sun_map(&mut self) {
        let sun = self
            .terrain
            .as_ref()
            .and_then(|t| t.bind().sun_texture().cloned());
        if let Some((map, side_m)) = sun {
            for mut m in [self.material(), self.far_material()] {
                m.set_shader_parameter("sun_map", &map.to_variant());
                m.set_shader_parameter("sun_map_m", &side_m.to_variant());
            }
        }
        let ripples = self
            .terrain
            .as_ref()
            .and_then(|t| t.bind().ripple_texture().cloned());
        for mut m in [self.material(), self.far_material()] {
            let Some((map, [x, z])) = &ripples else {
                m.set_shader_parameter("ripple_wind", &Vector2::ZERO.to_variant());
                continue;
            };
            let wide = bf_worldgen::dunes::RIPPLE_TILE_M;
            m.set_shader_parameter("ripple_map", &map.to_variant());
            m.set_shader_parameter("ripple_map_m", &wide.to_variant());
            m.set_shader_parameter("ripple_wind", &Vector2::new(*x, *z).to_variant());
        }
        let shape = self
            .terrain
            .as_ref()
            .and_then(|t| t.bind().relief_texture().cloned());
        for mut m in [self.material(), self.far_material()] {
            // The walls far away have no part of it.
            m.set_shader_parameter("relief_on", &(shape.is_some() as i32 as f32).to_variant());
            if let Some(map) = &shape {
                m.set_shader_parameter("relief_map", &map.to_variant());
            }
        }
        let beds = self
            .terrain
            .as_ref()
            .and_then(|t| t.bind().bed_texture().cloned());
        for mut m in [self.material(), self.far_material()] {
            // `bed_map_m` is 0 in a world with no layers.
            let Some((map, [low, high, x, z])) = &beds else {
                m.set_shader_parameter("bed_map_m", &0.0f32.to_variant());
                continue;
            };
            m.set_shader_parameter("bed_map", &map.to_variant());
            m.set_shader_parameter("bed_low", &low.to_variant());
            m.set_shader_parameter("bed_lean", &Vector2::new(*x, *z).to_variant());
            m.set_shader_parameter("bed_map_m", &high.to_variant());
        }
    }

    /// Gives the rocks of a planet to the materials: their colours, their
    /// beds and their cracks (`caves/grain.rs`).
    fn set_rocks(&mut self, caves: &Caves, ground: Option<GroundPalette>) {
        self.rock_air = [0.0; 3];
        let rock = caves.grain.as_ref().map(|w| w.geology.rock);
        if let Some(tile) = crate::terrain::ground_texture(rock) {
            for mut m in [self.material(), self.far_material()] {
                m.set_shader_parameter("ground_tile", &tile.to_variant());
            }
        }
        let Some(w) = &caves.grain else {
            for mut m in [self.material(), self.far_material()] {
                m.set_shader_parameter("planet", &0.0f32.to_variant());
            }
            return;
        };
        let g = &w.geology;
        let looks = [g.rock, g.other].map(rock_tones);
        let v3 = |c: [f32; 3]| Vector3::new(c[0], c[1], c[2]);
        // The cliffs outside have the colours of the world: a part of them
        // goes into the rock.
        let tone = |c: [f32; 3], part: f32| {
            let mut c = srgb_to_linear(c);
            if let Some(p) = ground {
                let p = srgb_to_linear(p.rock);
                let even = luma(c) / luma(p).max(1e-3);
                c = [0, 1, 2].map(|k| c[k] + (p[k] * even - c[k]) * part);
            }
            // A white rock is lighter than a black one, but not as much as in
            // the sun: the caves are dim.
            let l = luma(c).max(1e-3);
            let to = ROCK_MIDDLE * (l / ROCK_MIDDLE).powf(ROCK_CONTRAST);
            c.map(|v| v * to / l)
        };
        let hard: PackedVector3Array = looks.iter().map(|l| v3(tone(l.hard, 0.25))).collect();
        let soft: PackedVector3Array = looks.iter().map(|l| v3(tone(l.soft, 0.25))).collect();
        let (h, s) = (tone(looks[0].hard, 0.25), tone(looks[0].soft, 0.25));
        // A little cooler than the rock.
        self.rock_air = [0, 1, 2].map(|k| (h[k] + s[k]) * [0.075, 0.085, 0.1][k]);
        let v4 = |v: [f32; 4]| Vector4::new(v[0], v[1], v[2], v[3]);
        let how: PackedVector4Array = looks.iter().map(|l| v4(l.breaks)).collect();
        let look: PackedVector4Array = looks.iter().map(|l| v4(l.look)).collect();
        let form: PackedVector2Array = looks
            .iter()
            .map(|l| Vector2::new(l.form.0 as i32 as f32, l.form.1))
            .collect();
        let beds: PackedVector4Array = w.beds.iter().map(|b| v4(*b)).collect();
        let (d, j) = (g.dip_dir, g.joints);
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("planet", &1.0f32.to_variant());
            m.set_shader_parameter("rock_hard", &hard.to_variant());
            m.set_shader_parameter("rock_soft", &soft.to_variant());
            m.set_shader_parameter("rock_break", &how.to_variant());
            m.set_shader_parameter("rock_look", &look.to_variant());
            m.set_shader_parameter("rock_form", &form.to_variant());
            m.set_shader_parameter("beds", &beds.to_variant());
            let skins = bf_worldgen::caves::SKINS;
            let four = |k: usize| -> PackedVector4Array {
                skins
                    .iter()
                    .map(|(how, coat)| {
                        let c = [coat[0], coat[1], coat[2]];
                        let l = luma(c).max(1e-3);
                        let to = ROCK_MIDDLE * (l / ROCK_MIDDLE).powf(ROCK_CONTRAST);
                        let c = c.map(|v| v * to / l);
                        v4(if k == 0 {
                            *how
                        } else {
                            [c[0], c[1], c[2], coat[3]]
                        })
                    })
                    .collect()
            };
            m.set_shader_parameter("skin_how", &four(0).to_variant());
            m.set_shader_parameter("skin_coat", &four(1).to_variant());
            let lie = v4([w.bed_m, w.dip[0], w.dip[1], w.block_m]);
            m.set_shader_parameter("bed_lie", &lie.to_variant());
            let fold = v4([d[0], d[1], w.fold[0], w.fold[1]]);
            m.set_shader_parameter("bed_fold", &fold.to_variant());
            let ways = v4([j[0][0], j[0][1], j[1][0], j[1][1]]);
            m.set_shader_parameter("crack_ways", &ways.to_variant());
        }
    }

    /// Gives the three rock colour families of the zone to the materials. A
    /// mineral world has the rock of its cliffs, with its minerals in layers
    /// (`plan/mineral-worlds.md`).
    fn set_families(&mut self, seed: u32, ground: Option<GroundPalette>) {
        let ground = ground.filter(|g| g.seam_part > 0.0);
        let picks = match &ground {
            Some(g) => [g.rock, g.band, g.flat2],
            None => pick_families(seed).map(|f| f.colour),
        };
        let seams = ground.map_or([[0.0; 3]; 3], |g| g.seams);
        let part = ground.map_or(0.0, |g| g.seam_part);
        for mut m in [self.material(), self.far_material()] {
            let names = ["family_a", "family_b", "family_c"];
            let seam_names = ["seam_a", "seam_b", "seam_c"];
            for (name, c) in names.iter().zip(picks).chain(seam_names.iter().zip(seams)) {
                let c = srgb_to_linear(c);
                m.set_shader_parameter(*name, &Vector3::new(c[0], c[1], c[2]).to_variant());
            }
            m.set_shader_parameter("seam_part", &part.to_variant());
        }
    }

    /// Gives the materials the cavern with the stars on its roof, and a
    /// seeded colour for them.
    fn set_stars(&mut self, caves: &Caves) {
        let (at, size) = caves
            .star_chamber()
            .map_or((Vector3::ZERO, Vector3::ZERO), |r| {
                let c = &caves.systems[r.system].nodes[r.node];
                let high = c.half_height_m.max(1.0);
                (
                    Vector3::new(c.pos[0], c.pos[1], c.pos[2]),
                    Vector3::new(c.radius_m, high * 1.3, c.radius_m),
                )
            });
        let pick = STAR_COLOURS[(caves.seed as usize / 3) % STAR_COLOURS.len()];
        let c = srgb_to_linear(pick);
        self.star_zone = (at, size, c);
        self.cam_in_stars = 0.0;
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("star_at", &at.to_variant());
            m.set_shader_parameter("star_size", &size.to_variant());
            m.set_shader_parameter("star_colour", &Vector3::new(c[0], c[1], c[2]).to_variant());
            m.set_shader_parameter("star_light", &self.star_light.max(0.0).to_variant());
            m.set_shader_parameter("star_glow", &self.star_glow.max(0.0).to_variant());
            m.set_shader_parameter("star_haze", &self.star_haze.max(0.0).to_variant());
        }
        self.give_haze_colour();
    }

    /// The colour of the cave haze now (linear): in the cavern with the
    /// stars it has their colour, so its far end and the dark ways out of
    /// it look as one.
    fn haze_colour_now(&self) -> Vector3 {
        let f = self.cave_fog_colour;
        let c = srgb_to_linear([f.r, f.g, f.b]);
        let c = [0, 1, 2].map(|k| c[k] + self.rock_air[k]);
        let s = self.star_zone.2.map(|v| v * self.star_haze.max(0.0));
        let c = [0, 1, 2].map(|i| c[i] + (s[i] - c[i]) * self.cam_in_stars);
        Vector3::new(c[0], c[1], c[2])
    }

    fn give_haze_colour(&mut self) {
        let c = self.haze_colour_now().to_variant();
        for mut m in [self.material(), self.far_material()] {
            m.set_shader_parameter("cave_fog_colour", &c);
        }
        if let Some(mut m) = self
            .backstop
            .as_ref()
            .and_then(|b| b.get_mesh())
            .and_then(|m| m.surface_get_material(0))
            .and_then(|m| m.try_cast::<ShaderMaterial>().ok())
        {
            m.set_shader_parameter("colour", &c);
        }
    }

    /// Follows the camera into the cavern with the stars and out of it.
    fn follow_stars(&mut self, cam: Vector3, delta: f32) {
        let (at, size, _) = self.star_zone;
        if size.x <= 0.0 {
            return;
        }
        let p = (cam - at) / size;
        let target = (1.0 - (p.length() - 0.8) / 0.35).clamp(0.0, 1.0);
        if target == self.cam_in_stars {
            return;
        }
        let k = 1.0 - (-delta * 3.0).exp();
        self.cam_in_stars += (target - self.cam_in_stars) * k;
        if (target - self.cam_in_stars).abs() < 2e-3 {
            self.cam_in_stars = target;
        }
        self.give_haze_colour();
    }

    fn mesh_params(&self) -> CaveMeshParams {
        let c = self.rock_colour;
        let lin = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        CaveMeshParams {
            ground_eps_m: self.ground_eps_m.max(0.05),
            rim_sink_m: self.rim_sink_m.max(0.0),
            skirt_m: self.skirt_m.max(0.0),
            world_colour_part: self.world_colour_part,
            rock_colour: [lin(c.r), lin(c.g), lin(c.b)],
            mineral_cell_m: self.mineral_cell_m.max(0.5),
            mineral_chance: self.mineral_chance.clamp(0.0, 1.0),
            mineral_radius_m: self.mineral_radius_m.max(0.1),
            mineral_sky_max: self.mineral_sky_max.clamp(0.01, 1.0),
            crevice_dark: self.crevice_dark.clamp(0.0, 1.0),
            ..CaveMeshParams::default()
        }
    }

    /// Takes the finished jobs from the worker threads.
    ///
    /// With `--fixed-fps` (the bot, the checks), it waits for all jobs of
    /// the last frame. Then the same frame has the same chunks in each run,
    /// so the bodies come in the same order and Jolt gives the same result
    /// (S-260).
    fn receive(&mut self) {
        let Some(receiver) = &self.receiver else {
            return;
        };
        let mut finished = Vec::new();
        if self.fixed_fps {
            while finished.len() < self.jobs {
                match receiver.recv_timeout(Duration::from_millis(100)) {
                    Ok(built) => finished.push(built),
                    // A job that failed sends nothing: do not wait for it.
                    Err(_) if self.running.load(Ordering::Acquire) == 0 => break,
                    Err(_) => {}
                }
            }
        }
        finished.extend(receiver.try_iter());
        for built in finished {
            self.jobs = self.jobs.saturating_sub(1);
            if built.generation != self.generation {
                continue;
            }
            if built.far {
                if let Some(chunk) = self.far.get_mut(&built.mesh.key) {
                    chunk.job = false;
                    chunk.data = Some(Arc::new(built.mesh));
                }
                continue;
            }
            self.stats.max_build_ms = self.stats.max_build_ms.max(built.build_ms);
            if let Some(chunk) = self.chunks.get_mut(&built.mesh.key) {
                chunk.job = false;
                chunk.data = Some(Arc::new(built.mesh));
            }
        }
    }

    /// The work of one frame: jobs, uploads, frees and visibility.
    fn update(&mut self, cam: Vector3, bear: Vector3) {
        let Some(world) = self.world.clone() else {
            return;
        };
        let cam_a = [cam.x, cam.y, cam.z];
        let bear_a = [bear.x, bear.y, bear.z];
        let mesh_r = self.mesh_radius_m.max(MIN_MESH_RADIUS_M);
        let body_r = self.collision_radius_m.max(2.0);

        // From outside, far from all mouths, the chunks under the
        // ground do not show.
        let view = self.outside_view_m.max(0.0);
        let near = |m: &&Mouth| {
            let (dx, dz) = (m.pos[0] - cam.x, m.pos[2] - cam.z);
            dx * dx + dz * dz <= view * view
        };
        // Near a mouth they show up to the cap that closes its way in.
        let mut from: Vec<([f32; 3], f32)> = Vec::new();
        let mut inside = world.caves.near_cave(cam_a);
        for m in world.caves.mouths().filter(near) {
            match self.caps.closed_at(m.pos) {
                Some(deep) => from.push((m.pos, deep + CAP_STEP_M)),
                None => inside = true,
            }
        }
        if inside {
            from.clear();
        }
        self.inside_shown = inside;
        self.shown_from = from;
        for (key, chunk) in &mut self.chunks {
            if let (false, Some(mesh)) = (chunk.rim, &mut chunk.mesh) {
                let show = inside || seen_from(&self.shown_from, *key);
                if show != chunk.shown {
                    chunk.shown = show;
                    mesh.set_visible(show);
                }
            }
        }

        let mut want_jobs: Vec<(f32, ChunkKey)> = Vec::new();
        let mut want_bodies: Vec<(f32, ChunkKey)> = Vec::new();
        let mut want_meshes: Vec<(f32, ChunkKey)> = Vec::new();
        let mut to_free: Vec<(ChunkKey, bool, bool, bool)> = Vec::new();
        let mut stats = CaveStats {
            max_upload_ms: self.stats.max_upload_ms,
            max_build_ms: self.stats.max_build_ms,
            ..CaveStats::default()
        };
        // A bear that falls in a cave (a drop hole, a shaft, a cliff)
        // gets the collision of the floor below it early, so the floor
        // is ready when it lands.
        let land = if world.caves.in_cave(&world.ground, bear_a) {
            world
                .caves
                .floor_below(&world.ground, bear_a, 600.0)
                .filter(|f| bear_a[1] - f > body_r * 0.5)
                .map(|f| [bear_a[0], f, bear_a[2]])
        } else {
            None
        };
        for (&key, chunk) in &self.chunks {
            let d_cam = chunk_distance(key, cam_a);
            let d_bear = match land {
                Some(l) => chunk_distance(key, bear_a).min(chunk_distance(key, l)),
                None => chunk_distance(key, bear_a),
            };
            let want_mesh = chunk.rim || d_cam <= mesh_r;
            let want_body = d_bear <= body_r;
            let keep_mesh = chunk.rim || d_cam <= mesh_r + KEEP_EXTRA_M;
            let keep_body = d_bear <= body_r + KEEP_EXTRA_M * 0.5;
            let free_mesh = !keep_mesh && chunk.mesh.is_some();
            let free_body = !keep_body && chunk.body.is_some();
            let free_data = !keep_mesh && !keep_body && chunk.data.is_some();
            if free_mesh || free_body || free_data {
                to_free.push((key, free_mesh, free_body, free_data));
            }
            let needs = (want_mesh && !chunk.has_mesh()) || (want_body && !chunk.has_body());
            if needs {
                stats.queue += 1;
            }
            if chunk.data.is_none() {
                if needs && !chunk.job {
                    // The bear first, then the camera, then far rims.
                    let p = if want_body {
                        d_bear
                    } else if d_cam <= mesh_r {
                        1000.0 + d_cam
                    } else {
                        5000.0 + d_cam
                    };
                    want_jobs.push((p, key));
                }
            } else {
                if want_body && !chunk.has_body() {
                    want_bodies.push((d_bear, key));
                }
                if want_mesh && !chunk.has_mesh() {
                    let p = if d_cam <= mesh_r {
                        d_cam
                    } else {
                        5000.0 + d_cam
                    };
                    want_meshes.push((p, key));
                }
            }
            if chunk.mesh.is_some() && !free_mesh {
                stats.meshes += 1;
                if chunk.rim || chunk.shown {
                    stats.shown += 1;
                    stats.triangles += chunk.data.as_ref().map_or(0, |d| d.triangles());
                }
            }
            if chunk.body.is_some() && !free_body {
                stats.bodies += 1;
            }
        }
        for (key, mesh, body, data) in to_free {
            if let Some(chunk) = self.chunks.get_mut(&key) {
                if mesh {
                    if let Some(mut m) = chunk.mesh.take() {
                        m.queue_free();
                    }
                }
                if body {
                    if let Some(mut b) = chunk.body.take() {
                        b.queue_free();
                    }
                }
                if data {
                    chunk.data = None;
                }
            }
        }

        // Jobs for the worker threads.
        let sort = |list: &mut Vec<(f32, ChunkKey)>| {
            list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        };
        sort(&mut want_jobs);
        let free_slots = (self.max_jobs.max(1) as usize).saturating_sub(self.jobs);
        for &(_, key) in want_jobs.iter().take(free_slots) {
            self.spawn_job(&world, key);
        }

        // Uploads: collision first.
        sort(&mut want_bodies);
        let bodies = self.collisions_per_frame.max(0) as usize;
        for &(_, key) in want_bodies.iter().take(bodies) {
            if self.make_body(key) {
                stats.bodies += 1;
            }
        }
        sort(&mut want_meshes);
        let meshes = self.meshes_per_frame.max(0) as usize;
        for &(_, key) in want_meshes.iter().take(meshes) {
            if self.make_mesh(key) {
                stats.meshes += 1;
            }
        }
        let near_jobs = want_jobs.len();
        self.update_far(&world, cam, near_jobs, &mut stats);
        stats.jobs = self.jobs;
        self.stats = stats;
    }

    /// The far walls of the big chambers: jobs (only when no near chunk
    /// waits), meshes and visibility.
    fn update_far(
        &mut self,
        world: &Arc<CaveWorld>,
        cam: Vector3,
        near_jobs: usize,
        stats: &mut CaveStats,
    ) {
        if self.far.is_empty() {
            return;
        }
        let c = [cam.x, cam.y, cam.z];
        // Near a mouth the eye can look down a tunnel past the near
        // chunks, so the far walls show there too (not only in a cave).
        let in_cave = self.far_view && (self.inside_shown || world.caves.in_cave(&world.ground, c));
        // Past the haze end the far walls are all haze: they are not drawn.
        let radius = if self.cave_haze {
            self.far_radius_m.min(self.haze_end_now())
        } else {
            self.far_radius_m
        };
        let reach = radius.max(0.0) + FAR_CHUNK_M * 0.87;
        let mut want_jobs: Vec<(f32, ChunkKey)> = Vec::new();
        let mut want_meshes: Vec<(f32, ChunkKey)> = Vec::new();
        for (&key, chunk) in self.far.iter_mut() {
            let m = far_chunk_centre(key);
            let d = ((m[0] - c[0]).powi(2) + (m[1] - c[1]).powi(2) + (m[2] - c[2]).powi(2)).sqrt();
            let want = in_cave && d <= reach;
            if let Some(mesh) = &mut chunk.mesh {
                if mesh.is_visible() != want {
                    mesh.set_visible(want);
                }
                if want {
                    stats.triangles += chunk.data.as_ref().map_or(0, |dd| dd.triangles());
                }
                if !want && d > reach + FAR_CHUNK_M {
                    if let Some(mut m) = chunk.mesh.take() {
                        m.queue_free();
                    }
                }
            } else if want {
                let empty = chunk.data.as_ref().is_some_and(|dd| dd.indices.is_empty());
                if !empty {
                    // The tours wait for the far walls too.
                    stats.queue += 1;
                    if chunk.data.is_some() {
                        want_meshes.push((d, key));
                    } else if !chunk.job {
                        want_jobs.push((d, key));
                    }
                }
            }
        }
        let sort = |list: &mut Vec<(f32, ChunkKey)>| {
            list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        };
        if near_jobs == 0 {
            sort(&mut want_jobs);
            let free_slots = (self.max_jobs.max(1) as usize).saturating_sub(self.jobs);
            for &(_, key) in want_jobs.iter().take(free_slots) {
                self.spawn_far_job(world, key);
            }
        }
        sort(&mut want_meshes);
        if let Some(&(_, key)) = want_meshes.first() {
            let data = self.far.get(&key).and_then(|c| c.data.clone());
            if let Some(data) = data {
                if !data.indices.is_empty() {
                    let material = self.far_material();
                    let node = self.mesh_node(&data, "CaveFar", true, &material);
                    if let Some(chunk) = self.far.get_mut(&key) {
                        chunk.mesh = Some(node);
                    }
                }
            }
        }
    }

    fn spawn_far_job(&mut self, world: &Arc<CaveWorld>, key: ChunkKey) {
        let Some(sender) = self.sender.clone() else {
            return;
        };
        let Some(chunk) = self.far.get_mut(&key) else {
            return;
        };
        chunk.job = true;
        self.jobs += 1;
        let world = world.clone();
        let params = self.params.clone();
        let generation = self.generation;
        let push = self.far_push_m.max(0.0);
        let guard = JobGuard::new(&self.running);
        rayon::spawn(move || {
            let _guard = guard;
            let start = Instant::now();
            let input = ChunkInput {
                caves: &world.caves,
                ground: &world.ground,
                colours: &world.colours,
                rim: &world.rim,
                edge: &world.edge,
                params: &params,
                water: Some(&world.water),
            };
            let mesh = build_far_chunk(&input, key, push);
            let build_ms = start.elapsed().as_secs_f32() * 1000.0;
            let _ = sender.send(Built {
                generation,
                mesh,
                build_ms,
                far: true,
            });
        });
    }

    fn spawn_job(&mut self, world: &Arc<CaveWorld>, key: ChunkKey) {
        let Some(sender) = self.sender.clone() else {
            return;
        };
        let Some(chunk) = self.chunks.get_mut(&key) else {
            return;
        };
        chunk.job = true;
        self.jobs += 1;
        let world = world.clone();
        let params = self.params.clone();
        let generation = self.generation;
        let guard = JobGuard::new(&self.running);
        rayon::spawn(move || {
            let _guard = guard;
            let start = Instant::now();
            let input = ChunkInput {
                caves: &world.caves,
                ground: &world.ground,
                colours: &world.colours,
                rim: &world.rim,
                edge: &world.edge,
                params: &params,
                water: Some(&world.water),
            };
            let mesh = build_chunk(&input, key);
            let build_ms = start.elapsed().as_secs_f32() * 1000.0;
            // If the game stopped, nobody receives it. That is not an error.
            let _ = sender.send(Built {
                generation,
                mesh,
                build_ms,
                far: false,
            });
        });
    }

    fn material(&mut self) -> Gd<ShaderMaterial> {
        if let Some(m) = &self.material {
            return m.clone();
        }
        let m = self.make_material(false);
        self.material = Some(m.clone());
        m
    }

    /// The material of the near rock, for the water in the caves (it
    /// copies the light and the haze from it).
    pub fn cave_material(&mut self) -> Gd<ShaderMaterial> {
        self.material()
    }

    /// The material of the far walls: the same shader, which shows
    /// nothing nearer than `near_cut_m` (the near walls are there).
    fn far_material(&mut self) -> Gd<ShaderMaterial> {
        if let Some(m) = &self.far_material {
            return m.clone();
        }
        let mut m = self.make_material(true);
        let cut = (self.mesh_radius_m.max(MIN_MESH_RADIUS_M) - 16.0).max(MIN_MESH_RADIUS_M);
        m.set_shader_parameter("near_cut_m", &cut.to_variant());
        self.far_material = Some(m.clone());
        m
    }

    fn make_material(&mut self, far: bool) -> Gd<ShaderMaterial> {
        let mut shader = Shader::new_gd();
        if far {
            shader.set_code(&CAVE_SHADER.replacen(
                "shader_type spatial;",
                "shader_type spatial;\n#define FAR_WALLS",
                1,
            ));
        } else {
            shader.set_code(CAVE_SHADER);
        }
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        material.set_shader_parameter("brightness", &self.brightness.to_variant());
        material.set_shader_parameter("dark_level", &self.dark_level.clamp(0.0, 1.0).to_variant());
        let rgb = |c: Color| Vector3::new(c.r, c.g, c.b).to_variant();
        // The fog colours are sRGB in the Inspector. The shader holds them in
        // linear light, as the smog of the Environment does (S-186).
        let linear = |c: Color| {
            let f = |v: f32| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            Vector3::new(f(c.r), f(c.g), f(c.b)).to_variant()
        };
        material.set_shader_parameter("cave_fog_colour", &self.haze_colour_now().to_variant());
        material.set_shader_parameter("haze_start_m", &self.haze_now().0.to_variant());
        material.set_shader_parameter("haze_end_m", &self.haze_end_now().to_variant());
        material.set_shader_parameter(
            "haze_on",
            &(if self.cave_haze { 1.0f32 } else { 0.0 }).to_variant(),
        );
        material.set_shader_parameter("camera_in_cave", &self.cam_in_cave.to_variant());
        material.set_shader_parameter(
            "cave_under_dark",
            &self.cave_under_dark.clamp(0.0, 1.0).to_variant(),
        );
        material.set_shader_parameter(
            "cave_key_part",
            &self.cave_key_part.clamp(0.0, 1.0).to_variant(),
        );
        material.set_shader_parameter("near_light_m", &self.near_light_m.max(0.1).to_variant());
        material.set_shader_parameter(
            "near_light_gain",
            &self.near_light_gain.max(0.0).to_variant(),
        );
        material.set_shader_parameter("family_cell_m", &self.family_cell_m.max(1.0).to_variant());
        material.set_shader_parameter(
            "family_part",
            &self.family_part.clamp(0.0, 1.0).to_variant(),
        );
        material.set_shader_parameter("family_layers", &self.family_layers.max(0.5).to_variant());
        material.set_shader_parameter(
            "family_edge",
            &self.family_edge.clamp(0.01, 1.0).to_variant(),
        );
        material.set_shader_parameter(
            "family_level",
            &self.family_level.clamp(0.0, 1.0).to_variant(),
        );
        material.set_shader_parameter(
            "strata_part",
            &self.strata_part.clamp(0.0, 1.0).to_variant(),
        );
        material.set_shader_parameter("wet_part", &self.wet_part.clamp(0.0, 1.0).to_variant());
        let base = self.mesh_params().rock_colour;
        material.set_shader_parameter(
            "rock_base",
            &Vector3::new(base[0], base[1], base[2]).to_variant(),
        );
        material.set_shader_parameter("smog_fog_colour", &linear(self.smog_fog_colour));
        material.set_shader_parameter("cave_ambient", &linear(self.cave_ambient));
        material.set_shader_parameter("cave_light", &self.cave_light.max(0.0).to_variant());
        material.set_shader_parameter(
            "sky_light_strength",
            &self.sky_light_strength.max(0.0).to_variant(),
        );
        material.set_shader_parameter(
            "smog_fog_density",
            &self.smog_fog_density.max(0.0).to_variant(),
        );
        material.set_shader_parameter("mineral_near_m", &self.mineral_near_m.max(0.1).to_variant());
        material.set_shader_parameter(
            "mineral_sharpness",
            &self.mineral_sharpness.max(1.0).to_variant(),
        );
        material.set_shader_parameter(
            "mineral_near_part",
            &self.mineral_near_part.clamp(0.0, 1.0).to_variant(),
        );
        material.set_shader_parameter("mineral_colour_a", &rgb(self.mineral_colour_a));
        material.set_shader_parameter("mineral_colour_b", &rgb(self.mineral_colour_b));
        material.set_shader_parameter(
            "mineral_strength",
            &self.mineral_strength.max(0.0).to_variant(),
        );
        material.set_shader_parameter(
            "grain_strength",
            &self.grain_strength.clamp(0.0, 1.0).to_variant(),
        );
        if let Some(grain) = crate::terrain::grain_texture() {
            material.set_shader_parameter("grain", &grain.to_variant());
        }
        material
    }

    /// Makes the mesh node of a chunk. Gives true if it made one.
    fn make_mesh(&mut self, key: ChunkKey) -> bool {
        let Some(chunk) = self.chunks.get(&key) else {
            return false;
        };
        let (Some(data), rim) = (chunk.data.clone(), chunk.rim) else {
            return false;
        };
        if data.indices.is_empty() {
            return false;
        }
        let name = format!("Cave_{}_{}_{}", key[0], key[1], key[2]);
        let visible = rim || self.inside_shown || seen_from(&self.shown_from, key);
        let material = self.material();
        let node = self.mesh_node(&data, &name, visible, &material);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.mesh = Some(node);
            chunk.shown = visible;
        }
        true
    }

    /// Makes a mesh node for chunk geometry and adds it as a child.
    fn mesh_node(
        &mut self,
        data: &ChunkMesh,
        name: &str,
        visible: bool,
        material: &Gd<ShaderMaterial>,
    ) -> Gd<MeshInstance3D> {
        let positions: PackedVector3Array = data
            .positions
            .iter()
            .map(|p| Vector3::new(p[0], p[1], p[2]))
            .collect();
        let normals: PackedVector3Array = data
            .normals
            .iter()
            .map(|n| Vector3::new(n[0], n[1], n[2]))
            .collect();
        let colours: PackedColorArray = data
            .colours
            .iter()
            .map(|c| Color::from_rgba(c[0], c[1], c[2], c[3]))
            .collect();
        let indices: PackedInt32Array = data.indices.iter().map(|&i| i as i32).collect();
        let mut arrays = VarArray::new();
        arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
        arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
        arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
        arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
        let uvs: PackedVector2Array = data.uvs.iter().map(|u| Vector2::new(u[0], u[1])).collect();
        arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
        arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
        let mut mesh = ArrayMesh::new_gd();
        add_cave_surface(&mut mesh, &mut arrays, &data.grounds, &data.baked);
        mesh.surface_set_material(0, material);
        let mut node = MeshInstance3D::new_alloc();
        node.set_name(name);
        node.set_mesh(&mesh);
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        node.set_visible(visible);
        self.base_mut().add_child(&node);
        node
    }

    /// Makes the collision body of a chunk. Gives true if it made one.
    fn make_body(&mut self, key: ChunkKey) -> bool {
        let Some(data) = self.chunks.get(&key).and_then(|c| c.data.clone()) else {
            return false;
        };
        if data.indices.is_empty() {
            return false;
        }
        let faces: PackedVector3Array = data
            .faces()
            .iter()
            .map(|p| Vector3::new(p[0], p[1], p[2]))
            .collect();
        let mut shape = ConcavePolygonShape3D::new_gd();
        shape.set_faces(&faces);
        let mut collision = CollisionShape3D::new_alloc();
        collision.set_shape(&shape);
        let mut body = StaticBody3D::new_alloc();
        body.set_name(&format!("CaveBody_{}_{}_{}", key[0], key[1], key[2]));
        body.set_meta(GRIP_META, &self.wall_grip.clamp(0.0, 1.0).to_variant());
        body.set_meta(SOFT_META, &0.0f32.to_variant());
        body.add_child(&collision);
        self.base_mut().add_child(&body);
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.body = Some(body);
        }
        true
    }

    /// Makes a soft cone of light under each sinkhole and drop hole, from
    /// the hole down to the floor.
    fn make_beams(&mut self, world: &CaveWorld) {
        if self.beam_strength <= 0.0 {
            return;
        }
        let spread = world.caves.params.beam_spread;
        let mut shader = Shader::new_gd();
        shader.set_code(BEAM_SHADER);
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        let c = self.beam_colour;
        material.set_shader_parameter("colour", &Vector3::new(c.r, c.g, c.b).to_variant());
        material.set_shader_parameter("strength", &self.beam_strength.to_variant());
        for (i, b) in world.caves.beams.iter().enumerate() {
            let h = b.top[1] - b.floor_y;
            if h < 4.0 {
                continue;
            }
            let mut mesh = CylinderMesh::new_gd();
            mesh.set_top_radius(b.radius_m * 0.9);
            mesh.set_bottom_radius(b.radius_m * 0.9 + h * spread);
            mesh.set_height(h);
            mesh.set_radial_segments(16);
            mesh.set_rings(1);
            mesh.set_cap_top(false);
            mesh.set_cap_bottom(false);
            mesh.surface_set_material(0, &material);
            let mut node = MeshInstance3D::new_alloc();
            node.set_name(&format!("CaveBeam_{i}"));
            node.set_mesh(&mesh);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_position(Vector3::new(b.top[0], b.floor_y + h * 0.5, b.top[2]));
            node.set_instance_shader_parameter("half_height", &(h * 0.5).to_variant());
            self.base_mut().add_child(&node);
            self.beams.push(node);
        }
    }

    /// Starts the shader warm-up: one tiny triangle with the vertex format
    /// of the cave chunks for the near and the far material, and a small
    /// cone with the light beam material, as children of the camera.
    fn start_warmup(&mut self) {
        self.end_warmup();
        if !self.shader_warmup {
            return;
        }
        let Some(mut camera) = self.base().get_viewport().and_then(|v| v.get_camera_3d()) else {
            return;
        };
        let mut materials: Vec<Gd<Material>> =
            vec![self.material().upcast(), self.far_material().upcast()];
        if let Some(m) = self
            .beams
            .first()
            .and_then(|b| b.get_mesh())
            .and_then(|m| m.surface_get_material(0))
        {
            materials.push(m);
        }
        for (i, material) in materials.iter().enumerate() {
            let mut node = MeshInstance3D::new_alloc();
            node.set_name(&format!("CaveWarmup_{i}"));
            if i == 2 {
                let mut cone = CylinderMesh::new_gd();
                cone.set_top_radius(0.002);
                cone.set_bottom_radius(0.004);
                cone.set_height(0.004);
                cone.set_radial_segments(4);
                cone.set_rings(1);
                cone.set_cap_top(false);
                cone.set_cap_bottom(false);
                cone.surface_set_material(0, material);
                node.set_mesh(&cone);
                node.set_instance_shader_parameter("half_height", &0.002f32.to_variant());
            } else {
                node.set_mesh(&warmup_triangle(material));
            }
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            // Just past the near plane, in the middle of the view.
            let near = camera.get_near();
            node.set_position(Vector3::new(0.0, 0.0, -(near + 0.01)));
            camera.add_child(&node);
            self.warmup.push(node);
        }
        // A small light at the triangles: an orb or a lamp in a cave lights
        // the walls, and a lit wall uses other pipelines.
        let mut light = OmniLight3D::new_alloc();
        light.set_name("CaveWarmupLight");
        light.set_param(LightParam::RANGE, 0.05);
        light.set_position(Vector3::new(0.0, 0.0, -(camera.get_near() + 0.005)));
        camera.add_child(&light);
        self.warmup_light = Some(light);
        self.warmup_frames = WARMUP_FRAMES;
    }

    /// Counts the frames of the warm-up and ends it.
    fn step_warmup(&mut self) {
        if self.warmup.is_empty() {
            return;
        }
        if self.warmup_frames == 0 {
            self.end_warmup();
        } else {
            self.warmup_frames -= 1;
        }
    }

    fn end_warmup(&mut self) {
        for mut n in self.warmup.drain(..) {
            if n.is_instance_valid() {
                n.queue_free();
            }
        }
        if let Some(mut l) = self.warmup_light.take() {
            if l.is_instance_valid() {
                l.queue_free();
            }
        }
    }

    fn free_nodes(&mut self) {
        self.caps.free();
        for mut b in self.beams.drain(..) {
            b.queue_free();
        }
        for chunk in self.far.values_mut() {
            if let Some(mut m) = chunk.mesh.take() {
                m.queue_free();
            }
        }
        for chunk in self.chunks.values_mut() {
            if let Some(mut m) = chunk.mesh.take() {
                m.queue_free();
            }
            if let Some(mut b) = chunk.body.take() {
                b.queue_free();
            }
        }
    }

    /// Gives the light back to the open-air state: the sky uniform is 1,
    /// the terrain shows and the sun makes shadows.
    fn reset_light(&mut self) {
        self.show_backstop(false, Vector3::ZERO);
        self.sky_at_bear = 1.0;
        RenderingServer::singleton()
            .global_shader_parameter_set(&StringName::from(CAVE_SKY_GLOBAL), &1.0f32.to_variant());
        if self.cut_on {
            self.set_cut(false);
        }
    }

    /// Turns the deep-cave cut on or off: the terrain node and the sun
    /// shadows.
    fn set_cut(&mut self, on: bool) {
        self.cut_on = on;
        if let Some(terrain) = &self.terrain {
            if let Some(node) = terrain
                .clone()
                .upcast::<Node>()
                .get_node_or_null("Terrain3D")
            {
                if let Ok(mut node) = node.try_cast::<Node3D>() {
                    node.set_visible(!on);
                }
            }
        }
        let tree = self.base().get_tree();
        // The smoke wall goes far under the ground, also through a room.
        if let Some(node) = tree.get_first_node_in_group(crate::smoke_edge::SMOKE_GROUP) {
            if let Ok(mut smoke) = node.try_cast::<Node3D>() {
                smoke.set_visible(!on);
            }
        }
        if let Some(node) = tree.get_first_node_in_group(ATMOSPHERE_GROUP) {
            if let Ok(mut atmosphere) = node.try_cast::<BfAtmosphere>() {
                atmosphere.bind_mut().set_shadows_cut(on);
            }
        }
    }

    /// The cave light of one frame: the sky uniform of the bear and the
    /// deep-cave cut.
    fn update_light(&mut self, camera: &Gd<Camera3D>, cam: Vector3, bear: Vector3, delta: f32) {
        let Some(world) = self.world.clone() else {
            return;
        };
        // The bear. Far from a cave, the sky is open and the work is none.
        let b = [bear.x, bear.y, bear.z];
        let target = if world.caves.near_cave(b) {
            world.caves.sky_visibility(&world.ground, b)
        } else {
            1.0
        };
        // A smooth change, so the fur does not jump at a mouth.
        let k = 1.0 - (-delta * 6.0).exp();
        self.sky_at_bear += (target - self.sky_at_bear) * k;
        RenderingServer::singleton().global_shader_parameter_set(
            &StringName::from(CAVE_SKY_GLOBAL),
            &self.sky_at_bear.to_variant(),
        );
        let reach = self.mesh_radius_m.max(MIN_MESH_RADIUS_M) - 12.0;
        let rock = self.params.rock_colour;
        let falloff = world.caves.params.sky_falloff_m.max(0.1);
        self.caps.update(
            camera,
            &world.caves,
            world.caves.in_cave(&world.ground, [cam.x, cam.y, cam.z]),
            world.caves.near_cave([cam.x, cam.y, cam.z]),
            reach,
            |points, tris, in_m| cap_mesh(rock, points, tris, (-in_m / falloff).exp()),
        );
        // A big chamber has its haze end farther away, so its far walls show.
        let c = [cam.x, cam.y, cam.z];
        let inside = if world.caves.in_cave(&world.ground, c) {
            1.0
        } else {
            0.0
        };
        let k_in = 1.0 - (-delta * 4.0).exp();
        let was = self.cam_in_cave;
        self.cam_in_cave += (inside - self.cam_in_cave) * k_in;
        if (inside - self.cam_in_cave).abs() < 1e-3 {
            self.cam_in_cave = inside;
        }
        // From outside the ground covers the most of a cave: it is drawn first,
        // so the rock behind it costs nothing. In a cave the rock covers the
        // ground, and it is drawn first there.
        let order = if inside > 0.5 { -1 } else { 1 };
        for mut m in [self.material(), self.far_material()] {
            if m.get_render_priority() != order {
                m.set_render_priority(order);
            }
        }
        if self.cam_in_cave != was {
            let v = self.cam_in_cave.to_variant();
            self.material().set_shader_parameter("camera_in_cave", &v);
            self.far_material()
                .set_shader_parameter("camera_in_cave", &v);
        }
        self.light_the_air(&world.caves, c);
        self.follow_stars(cam, delta);
        let width = if world.caves.in_cave(&world.ground, c) {
            world.caves.chamber_at(c).map_or(0.0, |r| {
                world.caves.systems[r.system].nodes[r.node].radius_m * 2.0
            })
        } else {
            0.0
        };
        let k = 1.0 - (-delta * 2.0).exp();
        let next = self.room_width_m + (width - self.room_width_m) * k;
        if (next - self.room_width_m).abs() > 0.05 || (width == 0.0 && self.room_width_m != 0.0) {
            self.room_width_m = if (next - width).abs() < 0.5 {
                width
            } else {
                next
            };
            let (start, end) = self.haze_now();
            for mut m in [self.material(), self.far_material()] {
                m.set_shader_parameter("haze_start_m", &start.to_variant());
                m.set_shader_parameter("haze_end_m", &end.to_variant());
            }
        }
        // The cut. Stop at once if a mouth is in view; start only in the dark.
        let sky_here = if inside > 0.5 {
            world.caves.sky_visibility(&world.ground, c)
        } else {
            1.0
        };
        let no_mouth =
            sky_here < self.cut_sky.max(0.06) * 2.0 && !self.mouth_in_view(&world, camera, c);
        // The end of a long view can be past the far walls, and things
        // outside the hill showed there as a white disc.
        let shell =
            sky_here < self.backstop_sky && !self.mouth_in_frame(&world, camera, c, sky_here);
        self.show_backstop(shell, cam);
        let dark = self.deep_cut && sky_here < self.cut_sky * if self.cut_on { 2.0 } else { 1.0 };
        let want = dark && no_mouth;
        let (on, wait) = cut_step(
            self.cut_on,
            want,
            self.cut_wait_s,
            delta,
            self.cut_on_delay_s,
        );
        self.cut_wait_s = wait;
        if on != self.cut_on {
            let want = on;
            self.set_cut(want);
            self.events
                .push(if want { "cave_cut_on" } else { "cave_cut_off" }.to_string());
        }
    }

    /// Shows or hides the dark shell behind the cave walls. It has the
    /// colour of the cave haze and stays around the camera. The walls
    /// hide it, so it costs only the pixels with no wall.
    fn show_backstop(&mut self, on: bool, cam: Vector3) {
        if !on {
            if let Some(b) = &mut self.backstop {
                b.set_visible(false);
            }
            return;
        }
        if self.backstop.is_none() {
            let mut shader = Shader::new_gd();
            shader.set_code(BACKSTOP_SHADER);
            let mut material = ShaderMaterial::new_gd();
            material.set_shader(&shader);
            let fog = self.material().get_shader_parameter("cave_fog_colour");
            material.set_shader_parameter("colour", &fog);
            let mut mesh = SphereMesh::new_gd();
            mesh.set_radius(BACKSTOP_M);
            mesh.set_height(BACKSTOP_M * 2.0);
            mesh.set_radial_segments(16);
            mesh.set_rings(8);
            mesh.surface_set_material(0, &material);
            let mut node = MeshInstance3D::new_alloc();
            node.set_name("CaveBackstop");
            node.set_mesh(&mesh);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            self.base_mut().add_child(&node);
            self.backstop = Some(node);
        }
        let haze = self.cave_haze;
        // The far walls stop past the end of the haze. Things outside the
        // hill (the sunlit ground, smoke) showed through that gap.
        // The flat sides of the sphere are up to 5% nearer than its points.
        let r = if haze {
            self.haze_now().1 * 1.06
        } else {
            BACKSTOP_M
        };
        if let Some(b) = &mut self.backstop {
            b.set_scale(Vector3::ONE * (r / BACKSTOP_M).max(0.1));
            b.set_global_position(cam);
            b.set_visible(true);
            if let Some(mut m) = b
                .get_mesh()
                .and_then(|m| m.surface_get_material(0))
                .and_then(|m| m.try_cast::<ShaderMaterial>().ok())
            {
                m.set_shader_parameter("at_far_plane", &(!haze).to_variant());
            }
        }
    }

    /// Tells if a mouth is in the view of the camera and open to it.
    fn mouth_in_view(&self, world: &CaveWorld, camera: &Gd<Camera3D>, c: [f32; 3]) -> bool {
        let r = self.cut_mouth_view_m.max(0.0);
        world.caves.mouths().any(|m| {
            let p = [m.pos[0], m.pos[1] + m.radius_m * 0.5, m.pos[2]];
            let d = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if len > r || !camera.is_position_in_frustum(Vector3::new(p[0], p[1], p[2])) {
                return false;
            }
            let dir = [
                d[0] / len.max(1e-3),
                d[1] / len.max(1e-3),
                d[2] / len.max(1e-3),
            ];
            // No rock between the camera and the mouth.
            world
                .caves
                .ray_hit(&world.ground, c, dir, (len - 1.0).max(0.0))
                .is_none()
        })
    }

    /// Tells if a part of a mouth can be in the picture. Near the daylight,
    /// a near mouth counts if any part of it is in the frame, also behind
    /// rock. Any other counts if a ray gets to one of nine points of its
    /// opening: round a bend, only its edge can show.
    /// What the rays find depends only on the eye, so a result stays until
    /// the eye has moved. One mouth for each frame gets a new test.
    fn mouth_in_frame(
        &mut self,
        world: &CaveWorld,
        camera: &Gd<Camera3D>,
        c: [f32; 3],
        sky: f32,
    ) -> bool {
        const NEAR_M: f32 = 60.0;
        const FAR_M: f32 = 300.0;
        const DEEP_SKY: f32 = 0.12;
        const MOVED_M: f32 = 0.5;
        let mut fresh = 0;
        let eye = Vector3::new(c[0], c[1], c[2]);
        world.caves.mouths().enumerate().any(|(i, m)| {
            let mid = Vector3::new(m.pos[0], m.pos[1] + m.radius_m * 0.5, m.pos[2]);
            let to = mid - eye;
            let len = to.length();
            let r = m.radius_m * 1.6 + 2.0;
            if len > FAR_M {
                return false;
            }
            if len < r + 5.0 {
                return true;
            }
            let side = to.cross(Vector3::UP);
            let side = if side.length() < 0.01 * len {
                Vector3::RIGHT
            } else {
                side.normalized()
            };
            let up = side.cross(to).normalized();
            let ring = (0..8).map(|i| {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                side * a.cos() + up * a.sin()
            });
            let ways: Vec<Vector3> = std::iter::once(Vector3::ZERO).chain(ring).collect();
            if !ways
                .iter()
                .any(|w| camera.is_position_in_frustum(mid + *w * r))
            {
                return false;
            }
            if len < NEAR_M && sky >= DEEP_SKY {
                return true;
            }
            if self.mouth_seen.len() <= i {
                self.mouth_seen.resize(i + 1, None);
            }
            if let Some((at, seen)) = self.mouth_seen[i] {
                if at.distance_to(eye) < MOVED_M || fresh > 0 {
                    return seen;
                }
            }
            fresh += 1;
            let seen = ways.iter().any(|w| {
                let d = mid + *w * (m.radius_m * 0.75) - eye;
                let l = d.length();
                let d = d / l;
                world
                    .caves
                    .ray_hit(&world.ground, c, [d.x, d.y, d.z], (l - m.radius_m).max(1.0))
                    .is_none()
            });
            self.mouth_seen[i] = Some((eye, seen));
            seen
        })
    }

    /// The events of the bear: in a cave or not, and a cave chunk near
    /// the bear that has no collision.
    fn watch_bear(&mut self, bear: Vector3) {
        let Some(world) = self.world.clone() else {
            return;
        };
        let p = [bear.x, bear.y, bear.z];
        let in_cave = world.caves.in_cave(&world.ground, p);
        if in_cave != self.bear_in_cave {
            self.bear_in_cave = in_cave;
            self.events.push(if in_cave {
                let sky = world.caves.sky_visibility(&world.ground, p);
                format!("cave_enter:sky={sky:.2}")
            } else {
                "cave_leave".to_string()
            });
        }
        let near = world.caves.near_cave(p) || world.rim.at(p[0], p[2]) <= world.rim.ring();
        if !near {
            return;
        }
        let now = Time::singleton().get_ticks_msec() as f64 / 1000.0;
        if now - self.last_no_collision_s < 2.0 {
            return;
        }
        let r = self.no_collision_m.max(0.0);
        let missing = self
            .chunks
            .iter()
            .filter(|(k, c)| !c.has_body() && chunk_distance(**k, p) <= r)
            .count();
        if missing > 0 {
            self.last_no_collision_s = now;
            self.events.push(format!("cave_no_collision:{missing}"));
        }
    }
}

/// The frames that the warm-up meshes show.
const WARMUP_FRAMES: u32 = 3;

/// Adds a surface with the ground colour and the depth of each vertex in
/// CUSTOM0 (four bytes: the root of the colour, the depth), and the light
/// of glowing water and crystals in CUSTOM1.
fn add_cave_surface(
    mesh: &mut Gd<ArrayMesh>,
    arrays: &mut VarArray,
    grounds: &[[f32; 4]],
    baked: &[[f32; 4]],
) {
    let mut bytes = PackedByteArray::new();
    bytes.resize(grounds.len() * 4);
    for (dst, g) in bytes.as_mut_slice().chunks_exact_mut(4).zip(grounds) {
        let root = |v: f32| (v.max(0.0).sqrt() * 255.0).round().min(255.0) as u8;
        let depth = (g[3] / ALL_ROCK_M * 255.0).round().clamp(0.0, 255.0) as u8;
        dst.copy_from_slice(&[root(g[0]), root(g[1]), root(g[2]), depth]);
    }
    arrays.set(ArrayType::CUSTOM0.ord() as usize, &bytes.to_variant());
    let light: PackedByteArray = baked
        .iter()
        .flat_map(|c| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
        .collect();
    arrays.set(ArrayType::CUSTOM1.ord() as usize, &light.to_variant());
    // The format of both is 0 (RGBA8, 0 to 1), so no flags are needed.
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, arrays);
}

/// One triangle 3 mm wide with the arrays of a cave chunk (positions,
/// normals, colours, UVs, CUSTOM0, CUSTOM1, indices), so the same pipelines compile.
fn warmup_triangle(material: &Gd<Material>) -> Gd<ArrayMesh> {
    let s = 0.003;
    let positions = PackedVector3Array::from(&[
        Vector3::new(-s, -s, 0.0),
        Vector3::new(s, -s, 0.0),
        Vector3::new(0.0, s, 0.0),
    ]);
    let normals = PackedVector3Array::from(&[Vector3::BACK; 3]);
    let colours = PackedColorArray::from(&[Color::from_rgba(0.5, 0.5, 0.5, 1.0); 3]);
    let uvs = PackedVector2Array::from(&[Vector2::ZERO, Vector2::RIGHT, Vector2::DOWN]);
    let indices = PackedInt32Array::from(&[0, 2, 1]);
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut mesh = ArrayMesh::new_gd();
    add_cave_surface(
        &mut mesh,
        &mut arrays,
        &[[0.2, 0.2, 0.2, ALL_ROCK_M]; 3],
        &[[0.0; 4]; 3],
    );
    mesh.surface_set_material(0, material);
    mesh
}

/// The disc of the mouth caps, with the arrays of a cave chunk: dark rock
/// with the `sky` of its place (for the smog in front of it).
fn cap_mesh(rock: [f32; 3], points: Vec<Vector3>, tris: Vec<i32>, sky: f32) -> Gd<ArrayMesh> {
    let n = points.len();
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let positions: PackedVector3Array = points.into_iter().collect();
    let normals: PackedVector3Array = (0..n).map(|_| Vector3::BACK).collect();
    let dark = Color::from_rgba(rock[0] * 0.2, rock[1] * 0.2, rock[2] * 0.2, sky);
    let colours: PackedColorArray = (0..n).map(|_| dark).collect();
    let uvs: PackedVector2Array = (0..n).map(|_| Vector2::ZERO).collect();
    let indices: PackedInt32Array = tris.into_iter().collect();
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut mesh = ArrayMesh::new_gd();
    add_cave_surface(
        &mut mesh,
        &mut arrays,
        &vec![[0.1, 0.1, 0.1, ALL_ROCK_M]; n],
        &vec![[0.0; 4]; n],
    );
    mesh
}

/// One step of the deep-cave cut: it turns off at once when `want` is
/// false, and on only after `want` held `delay_s`. Gives the new state and
/// the time that `want` has held.
fn cut_step(on: bool, want: bool, wait_s: f32, delta: f32, delay_s: f32) -> (bool, f32) {
    if !want {
        return (false, 0.0);
    }
    if on {
        return (true, 0.0);
    }
    let wait = wait_s + delta;
    if wait >= delay_s {
        (true, 0.0)
    } else {
        (false, wait)
    }
}

#[cfg(test)]
mod tests {
    use super::{cut_step, haze_range, pick_families, ROCK_FAMILIES};

    #[test]
    fn the_cut_waits_to_start_and_stops_at_once() {
        let dt = 1.0 / 60.0;
        // A flicker of the conditions (on 0.2 s, off 0.1 s), as in the
        // play of seed 2: the cut never starts.
        let (mut on, mut wait) = (false, 0.0);
        let mut changes = 0;
        for frame in 0..(60 * 70) {
            let want = frame % 18 < 12;
            let (n, w) = cut_step(on, want, wait, dt, 0.5);
            if n != on {
                changes += 1;
            }
            (on, wait) = (n, w);
        }
        assert_eq!(changes, 0);
        // Conditions that hold: on after 0.5 s, off in the first frame
        // that they fail.
        let (mut on, mut wait) = (false, 0.0);
        let mut frames = 0;
        while !on {
            (on, wait) = cut_step(on, true, wait, dt, 0.5);
            frames += 1;
        }
        assert!((29..=31).contains(&frames), "{frames}");
        assert_eq!(cut_step(true, false, 0.0, dt, 0.5), (false, 0.0));
    }

    #[test]
    fn the_haze_grows_with_the_room_and_stops_at_the_cap() {
        let at = |w: f32| haze_range(w, 30.0, 120.0, 0.3, 1.5, 560.0);
        assert_eq!(at(0.0), (30.0, 120.0), "a tunnel keeps the close haze");
        assert_eq!(at(60.0), (30.0, 120.0));
        let (s200, e200) = at(200.0);
        let (s350, e350) = at(350.0);
        assert!(e200 > 120.0 && e350 > e200, "{e200} {e350}");
        assert!(s350 > s200 && s200 >= 30.0);
        assert_eq!(at(1000.0).1, 560.0, "the cap");
        for w in [0.0, 50.0, 150.0, 300.0, 800.0] {
            let (s, e) = at(w);
            assert!(s < e, "{w}: {s} {e}");
        }
    }

    #[test]
    fn a_zone_gets_three_different_families() {
        for seed in 0..200u32 {
            let f = pick_families(seed);
            assert_ne!(f[0].name, f[1].name);
            assert_ne!(f[1].name, f[2].name);
            assert_ne!(f[0].name, f[2].name);
            assert_eq!(f, pick_families(seed), "the same seed, the same families");
        }
    }

    #[test]
    fn the_first_pick_follows_the_weights() {
        let mut first = vec![0usize; ROCK_FAMILIES.len()];
        for seed in 0..6000u32 {
            let f = pick_families(seed)[0];
            let i = ROCK_FAMILIES.iter().position(|r| r.name == f.name).unwrap();
            first[i] += 1;
        }
        // The heaviest family comes first more often than the lightest.
        assert!(first[0] > first[5] * 2, "{first:?}");
        assert!(first.iter().all(|&n| n > 0), "{first:?}");
    }
}

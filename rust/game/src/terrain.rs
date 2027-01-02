//! The bridge between `bf-worldgen` and the Terrain3D addon.
//!
//! Terrain3D is a different extension, so godot-rust has no typed
//! bindings for it. This module calls Terrain3D by name
//! (`Object::call`, `Object::set`). All of these calls are in this file.

use crate::cave_mesh::CaveWorld;
use crate::ground_tile::{self, GROUND_M, GROUND_PX};
use crate::smoke_edge::BfSmokeEdge;
use crate::view_distance::terrain_lods;
use crate::zone_colours::zone_colours;
use bf_worldgen::cave_mesh::mesh_floor;
use bf_worldgen::caves::{Caves, MouthFront};
use bf_worldgen::geology::Rock;
use bf_worldgen::ground_relief::{self, Relief};
use bf_worldgen::ground_shade::{ground_shade, ShadePiece};
use bf_worldgen::highlands::{generate, HighlandsParams};
use bf_worldgen::looks::GroundPalette;
use bf_worldgen::obstacles::{place_obstacles, Obstacle, ObstacleParams, KIND_NAMES};
use bf_worldgen::recipe::{Base as RecipeBase, ZoneRecipe, RECIPE_VERSION};
use bf_worldgen::rocks::Rocks;
use bf_worldgen::smoke::SmokeParams;
use bf_worldgen::Zone;
use godot::classes::base_material_3d::{CullMode, ShadingMode};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Camera3D, ClassDb, Image, ImageTexture, InputEvent, InputEventKey, MeshInstance3D,
    Node3D, Shader, StandardMaterial3D,
};
use godot::global::Key;
use godot::prelude::*;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

/// The group that holds the `BfTerrain` node. Other nodes find it there.
pub const TERRAIN_GROUP: &str = "bf_terrain";

/// The most mesh rings (LODs) that Terrain3D makes. This is its default.
const MAX_MESH_LODS: i32 = 7;

/// The light terrain shader (S-139). It replaces the default shader of
/// Terrain3D through `shader_override`.
pub(crate) const LIGHT_SHADER: &str = include_str!("terrain_light.gdshader");

/// Terrain3D can hold 32 x 32 regions.
const REGION_MAP_SIZE: i32 = 32;

/// The hole bit of the Terrain3D control map (bit 3).
const HOLE_BIT: u32 = 1 << 2;

/// No obstacle stands this near to the hole of a mouth, in samples.
const MOUTH_PAD_CELLS: usize = 4;

/// The side of the grain texture of the ground, in pixels.
const GRAIN_SIZE: i32 = 64;

/// The RGBA bytes of the grain texture of the ground: small light and
/// dark grains. Alpha is the height of the texture.
fn grain_bytes() -> PackedByteArray {
    let mut albedo = PackedByteArray::new();
    albedo.resize((GRAIN_SIZE * GRAIN_SIZE * 4) as usize);
    for (i, px) in albedo.as_mut_slice().chunks_exact_mut(4).enumerate() {
        let grain = bf_worldgen::noise::hash01(i as i32 % GRAIN_SIZE, i as i32 / GRAIN_SIZE, 17);
        let v = (225.0 + grain * 30.0) as u8;
        px.copy_from_slice(&[v, v, v, 128]);
    }
    albedo
}

/// Gives the grain texture of the ground, with mipmaps. The cave walls
/// use it too (S-164), so the rim at a mouth looks like the ground.
pub fn grain_texture() -> Option<Gd<ImageTexture>> {
    let mut image =
        Image::create_from_data(GRAIN_SIZE, GRAIN_SIZE, false, Format::RGBA8, &grain_bytes())?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

/// Gives the ground tile of a rock, with mipmaps: the ground of a cave mouth has
/// it too.
pub fn ground_texture(rock: Option<Rock>) -> Option<Gd<ImageTexture>> {
    let bytes: PackedByteArray = ground_tile::tile(rock)
        .iter()
        .flat_map(|v| [*v, *v, *v, 128])
        .collect();
    let mut image = Image::create_from_data(GROUND_PX, GROUND_PX, false, Format::RGBA8, &bytes)?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

/// The water at one place (S-160).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterAt {
    /// The number of the body.
    pub number: u32,
    /// "lake", "pond" or "river".
    pub kind: &'static str,
    /// The height of the water surface in metres.
    pub level: f32,
    /// The level minus the ground height, in metres.
    pub depth: f32,
    /// From 0 (water) to 1 (thick tar).
    pub viscosity: f32,
    /// 1.0 to 1.6.
    pub density: f32,
    /// The flow of the water at the place (x, z), in m/s. Zero in a
    /// lake or a pond.
    pub flow: [f32; 2],
}

/// What the water around an eye looks like (`BfTerrain::water_look_at`).
#[derive(Clone, Copy, Debug)]
pub struct WaterLook {
    /// The height of the surface there, in metres.
    pub level: f32,
    /// The colour of deep water (sRGB, 0 to 1).
    pub colour: [f32; 3],
    /// The depth that hides about 63% of the ground, in metres.
    pub clarity_m: f32,
    /// The water makes its own light.
    pub glows: bool,
    pub in_cave: bool,
}

/// A zone that a worker thread made.
struct Generated {
    zone: Zone,
    obstacles: Vec<Obstacle>,
    colours: Vec<[u8; 3]>,
    /// The colour map of the shader (`zone_colours.rs`), RGBA.
    colour_map: Vec<u8>,
    /// The caves of the zone (S-164), if they are on.
    caves: Option<Arc<CaveWorld>>,
    /// The part of `seconds` for the caves.
    cave_seconds: f32,
    seconds: f32,
    /// The recipe that made the zone (S-219).
    recipe: Arc<ZoneRecipe>,
    /// The rock forms of the zone.
    rocks: Arc<Rocks>,
    /// How much of the sun each part of the ground sees, and its size.
    sun: (Vec<u8>, usize),
    /// The simple copy of the ground that throws shadows on other things.
    shade: Vec<ShadePiece>,
    /// Where the ground has the shape of its rock near the eye.
    /// The bytes are its tile.
    relief: (Relief, Vec<u8>, Vec<u8>),
}

/// The parts of a zone that the worker thread makes from one recipe.
struct World {
    zone: Zone,
    obstacles: Vec<Obstacle>,
    /// The cave graph, if the caves are on.
    caves: Option<Caves>,
    /// The time for the cave graph, in seconds.
    cave_seconds: f32,
}

/// True if a run with these command line args makes seeded zones when it
/// names no `--bf-recipe`. Play does. A test (`--bf-test=`) and the bot
/// (`--bf-autoplay`) use the plain zone, so their numbers stay valid
/// (`plan/recipe.md`, "The plain recipe").
pub fn default_recipe_seeded(args: &[String]) -> bool {
    !args
        .iter()
        .any(|a| a.starts_with("--bf-test=") || a.starts_with("--bf-autoplay"))
}

/// The pool in front of a mouth behind a waterfall is calm: this far to the
/// sides of the mouth, and this far out, in metres.
const CALM_SIDE_M: f32 = 2.5;
const CALM_OUT_M: f32 = 35.0;

/// Makes the zone, the caves and the obstacles from one recipe (S-219).
/// All values come from the recipe: nothing here calls `XParams::default()`.
/// `pad_cells` is the band and the ring of the cave mouths, in samples.
fn make_world(
    recipe: &ZoneRecipe,
    size: usize,
    spacing: f32,
    caves_on: bool,
    pad_cells: usize,
) -> World {
    let mut zone = generate(recipe.zone_seed(), size, spacing, &recipe.highlands);
    // The caves read the heights before the obstacles dig their pits
    // (S-164). No obstacle stands at a mouth. The caves read the smoke
    // front of the recipe: the smoke edge reads the same values.
    let cave_start = Instant::now();
    let caves = caves_on.then(|| Caves::generate(&zone, &recipe.smoke, &recipe.caves));
    // The world joins (2026-12-20): the springs out of the cave mouths
    // and the streams into the sinkholes join the rivers. They are falls
    // of the zone water, so the water and the falls draw them.
    if let Some(caves) = &caves {
        bf_worldgen::joins::join_cave_water(&mut zone, caves, &recipe.caves);
    }
    // The ledges come after all water and all caves, so they move none.
    bf_worldgen::crags::cut_ledges(&mut zone, caves.as_ref(), &recipe.highlands.crags);
    bf_worldgen::dunes::lay_dunes(&mut zone, caves.as_ref(), &recipe.highlands.dunes);
    bf_worldgen::slots::cut_slots(&mut zone, caves.as_ref(), &recipe.highlands.slots);
    bf_worldgen::lava::lay_lava(&mut zone, caves.as_ref(), &recipe.highlands.lava);
    if caves.is_some() {
        // The streams cut the ground: no obstacle stands where they let the
        // water in.
        zone.water.settle(&zone.heights);
    }
    let mut obstacle_params = recipe.obstacles.clone();
    if let Some(caves) = &caves {
        let pad = pad_cells as f32 * spacing + 3.0;
        obstacle_params.keep_out = caves
            .mouths()
            .map(|m| [m.pos[0], m.pos[2], m.exempt_radius_m + pad])
            .collect();
    }
    let cave_seconds = cave_start.elapsed().as_secs_f32();
    // The obstacles come after the terrain. The ash crusts dig their
    // pits into the heights.
    let obstacles = place_obstacles(&mut zone, &obstacle_params);
    // The streams and the pits changed the ground: the water follows it.
    zone.water.settle(&zone.heights);
    World {
        zone,
        obstacles,
        caves,
        cave_seconds,
    }
}

/// Makes the zone in Rust (scorched highlands) and shows it with
/// Terrain3D. Push F4 to make a new zone with the next seed.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfTerrain {
    /// The world seed. The same seed always makes the same zone.
    #[export]
    #[init(val = 1)]
    seed: i64,

    /// The length of one side of the zone in metres.
    #[export]
    #[init(val = 2048.0)]
    zone_size_m: f32,

    /// The distance between two terrain vertices in metres.
    #[export]
    #[init(val = 1.0)]
    vertex_spacing: f32,

    /// If this is on, the terrain uses the light shader of Broken
    /// Friends (`terrain_light.gdshader`, S-139). If it is off, it uses
    /// the default shader of Terrain3D, which is about 25 ms slower on
    /// Intel UHD Graphics at 1080p.
    #[export]
    #[init(val = true)]
    light_shader: bool,

    /// How much the grain texture changes the ground colour (0 to 1).
    /// Only the light shader uses this value.
    #[export]
    #[init(val = 1.0)]
    grain_strength: f32,

    /// The size of the most detailed mesh ring of Terrain3D, in vertices
    /// (Terrain3D's `mesh_size`). The rings farther out have the same
    /// size with 2, 4, 8 ... times the spacing. A smaller value draws
    /// fewer triangles. But at 32 and 24 the rings reach past the smog
    /// distance, and the extra far ground made the frame slower on Intel
    /// UHD Graphics (S-139). Thus 48 (the default of Terrain3D) stays.
    #[export]
    #[init(val = 48)]
    mesh_size: i32,

    /// If this is on, the ground near the eye has the shape of its rock: plates,
    /// steps, clefts (`ground_relief.rs`).
    #[export]
    #[init(val = true)]
    relief_on: bool,

    /// How many times the mesh near the eye is halved for it: 1 gives a point
    /// for each 0.5 m. 2 costs 3.5% more time for a picture.
    #[export]
    #[init(val = 1)]
    relief_rings: i32,

    /// If this is on, the ground casts sun shadows on the bear and on other
    /// things. A simple copy of the ground does it (`set_shade`): to draw the
    /// terrain again was half of the time of a frame. The shadows of the hills
    /// on the ground come from `sun_map`.
    #[export]
    #[init(val = true)]
    casts_shadows: bool,

    /// The height of the base terrain in metres, before erosion.
    #[export]
    #[init(val = HighlandsParams::default().relief_m)]
    relief_m: f32,

    /// The distance between two mountain ranges in metres.
    #[export]
    #[init(val = HighlandsParams::default().ridge_wavelength_m)]
    ridge_wavelength_m: f32,

    /// Where the valley floor starts (0.2: wide valleys, 1: no valley floor).
    #[export]
    #[init(val = HighlandsParams::default().valley_at)]
    valley_at: f32,

    /// More than 1 makes wide valleys and thin ridges.
    #[export]
    #[init(val = HighlandsParams::default().ridge_sharpness)]
    ridge_sharpness: f32,

    /// How far the domain warp bends the ranges, in metres.
    #[export]
    #[init(val = HighlandsParams::default().warp_amount_m)]
    warp_amount_m: f32,

    /// The size of the largest gullies, as a part of the zone size.
    #[export]
    #[init(val = HighlandsParams::default().erosion.scale)]
    erosion_scale: f32,

    /// The depth of the gullies, as a part of their size.
    #[export]
    #[init(val = HighlandsParams::default().erosion.strength)]
    erosion_strength: f32,

    /// The number of gully layers. Each layer has half the size.
    #[export]
    #[init(val = HighlandsParams::default().erosion.octaves as i32)]
    erosion_octaves: i32,

    /// The height of the fine roughness of the ground in metres.
    #[export]
    #[init(val = HighlandsParams::default().detail_height_m)]
    detail_height_m: f32,

    /// The part of each deep basin that is a flat dry lake bed (0 to 1).
    #[export]
    #[init(val = HighlandsParams::default().lake_floor_part)]
    lake_floor_part: f32,

    /// The rain area that starts a dry riverbed, in square metres.
    #[export]
    #[init(val = HighlandsParams::default().river_min_area_m2)]
    river_min_area_m2: f32,

    /// The width of the largest riverbed in metres.
    #[export]
    #[init(val = HighlandsParams::default().river_max_width_m)]
    river_max_width_m: f32,

    /// Multiplies the number of obstacles (R23). 0 makes a zone with no obstacles.
    #[export]
    #[init(val = 1.0)]
    obstacle_density: f32,

    /// No obstacle is nearer to the start point than this, in metres.
    #[export]
    #[init(val = ObstacleParams::default().clear_start_m)]
    obstacle_clear_start_m: f32,

    /// At this distance from the start point, the obstacles have their full difficulty, in metres.
    #[export]
    #[init(val = ObstacleParams::default().hard_at_m)]
    obstacle_hard_at_m: f32,

    /// The grip of rust-coloured rock for a bear that climbs (0 to 1).
    #[export]
    #[init(val = 1.0)]
    grip_rust_rock: f32,

    /// The grip of ash-coloured rock (0 to 1). It is slippery.
    #[export]
    #[init(val = 0.45)]
    grip_ash_rock: f32,

    /// The grip of steep soil (0 to 1).
    #[export]
    #[init(val = 0.8)]
    grip_soil: f32,

    /// The grip of the sand in a dry riverbed (0 to 1). It does not hold.
    #[export]
    #[init(val = 0.1)]
    grip_sand: f32,

    /// If this is on, the zone has caves (S-164). `--bf-caves=off` on
    /// the command line turns them off for one process.
    #[export]
    #[init(val = true)]
    caves_enabled: bool,

    /// If this is on, the seed chooses the character of the zone (the
    /// recipe, S-219): dials and knobs. If it is off, the zone is the
    /// plain one. `--bf-recipe=plain` or `--bf-recipe=seeded` on the
    /// command line sets it for one process. The default is on for play
    /// (`plan/variety.md`). Tests, tours and the bot use the plain zone
    /// unless they ask for seeded (`default_recipe_seeded`).
    #[export]
    #[init(val = true)]
    recipe_seeded: bool,

    /// How far Terrain3D draws, in metres (set by `BfViewDistance`).
    /// Terrain3D draws rings of mesh around the camera. This value
    /// sets the number of rings. Zero means the default of the addon.
    draw_distance_m: f32,

    /// The Terrain3D node. It is a child of this node.
    terrain: Option<Gd<Node3D>>,

    /// The light terrain shader, after the first use.
    light_shader_res: Option<Gd<Shader>>,

    /// The current zone.
    zone: Option<Zone>,

    /// The obstacles of the current zone (R23).
    obstacles: Vec<Obstacle>,

    /// The caves of the current zone (S-164).
    cave_world: Option<Arc<CaveWorld>>,

    /// The recipe of the zone on the screen (S-219). The scatter and the
    /// smoke edge read their values from it.
    recipe: Option<Arc<ZoneRecipe>>,

    /// The rock forms of the zone on the screen (`BfRocks` meshes them, the
    /// scatter keeps out of them).
    rocks: Option<Arc<Rocks>>,

    /// See `set_shade`.
    shade: Option<Gd<Node3D>>,
    /// See `set_relief`.
    relief: Relief,
    /// See `relief_texture`.
    relief_texture: Option<Gd<ImageTexture>>,
    /// See `sun_texture`.
    sun_texture: Option<(Gd<ImageTexture>, f32)>,
    /// See `bed_texture`.
    bed_texture: Option<(Gd<ImageTexture>, [f32; 4])>,
    /// See `ripple_texture`.
    ripple_texture: Option<(Gd<ImageTexture>, [f32; 2])>,
    /// The colours of the ground map (`BfRocks` colours the feet of the
    /// forms with them).
    ground_colours: Arc<Vec<[u8; 3]>>,

    /// The time to make the current zone on the worker thread, in seconds.
    generation_seconds: f32,

    /// The time to give the current zone to Terrain3D, in milliseconds.
    import_ms: f32,

    /// The worker thread sends the new zone here.
    pending: Option<Receiver<Generated>>,

    /// The worker thread. The node waits for it when the node leaves the
    /// tree. If Godot unloads the library while the thread still runs,
    /// the game crashes on exit.
    worker: Option<JoinHandle<()>>,

    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfTerrain {
    fn ready(&mut self) {
        self.base_mut().add_to_group(TERRAIN_GROUP);
        let all: Vec<String> = godot::classes::Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(|a| a.to_string())
            .collect();
        // A test or the bot makes plain zones; `--bf-recipe=` wins.
        if !default_recipe_seeded(&all) {
            self.recipe_seeded = false;
        }
        for arg in godot::classes::Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
        {
            if *arg == "--bf-caves=off" {
                self.caves_enabled = false;
            }
            // For speed tests: 0 is no relief at all.
            if let Some(n) = arg.to_string().strip_prefix("--bf-relief-rings=") {
                self.relief_rings = n.parse().unwrap_or(self.relief_rings);
                self.relief_on = self.relief_rings > 0;
            }
            // The look tour goes to a seed of its own: with this one first, it
            // makes no other zone before it.
            let first = arg.to_string();
            if let Some(seed) = first.strip_prefix("--bf-first-seed=") {
                self.seed = seed.parse().unwrap_or(self.seed);
            }
            match arg.to_string().strip_prefix("--bf-recipe=") {
                Some("plain") => self.recipe_seeded = false,
                Some("seeded") => self.recipe_seeded = true,
                Some(other) => {
                    godot_warn!("BfTerrain: --bf-recipe={other} is not known. Use plain or seeded.")
                }
                None => {}
            }
        }
        self.regenerate();
    }

    fn process(&mut self, _delta: f64) {
        self.follow_camera();
        let Some(receiver) = &self.pending else {
            return;
        };
        match receiver.try_recv() {
            Ok(generated) => {
                self.pending = None;
                self.join_worker();
                self.show(generated);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                godot_error!("BfTerrain: the generation thread stopped with an error.");
            }
        }
    }

    fn exit_tree(&mut self) {
        // Quit during generation: wait until the thread stops.
        self.pending = None;
        self.join_worker();
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        let Ok(key) = event.try_cast::<InputEventKey>() else {
            return;
        };
        if key.is_pressed() && !key.is_echo() && key.get_keycode() == Key::F4 {
            self.new_zone();
        }
    }
}

#[godot_api]
impl BfTerrain {
    /// The node sends this signal when a new zone is on the screen.
    #[signal]
    fn zone_changed();

    /// Makes the zone again from the current seed and settings. The
    /// work runs on a different thread. The zone shows when it is ready.
    #[func]
    pub fn regenerate(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let seed = self.seed as u32;
        let size = self.sample_count();
        let spacing = self.vertex_spacing.max(0.25);
        let caves_on = self.caves_enabled;
        let recipe = Arc::new(self.make_recipe(seed));
        let sun = self.atmosphere().map_or((215.0, 38.0), |a| {
            a.bind().sun_angles(recipe.looks.sun_shift_deg)
        });
        let (sender, receiver) = channel();
        self.join_worker();
        let worker = std::thread::spawn(move || {
            let start = Instant::now();
            let World {
                zone,
                obstacles,
                caves,
                mut cave_seconds,
            } = make_world(&recipe, size, spacing, caves_on, MOUTH_PAD_CELLS);
            let colours = zone.ground_colours_in(&recipe.looks.ground);
            let rocks = Arc::new(bf_worldgen::rocks::place(
                &zone,
                caves.as_ref(),
                &obstacles,
                &recipe,
            ));
            let sun = bf_worldgen::sun_map::sun_map(&zone.heights, sun.0, sun.1);
            let cave_start = Instant::now();
            let caves = caves.map(|c| {
                let ground = zone.heights.clone();
                Arc::new(CaveWorld::new(c, ground, colours.clone()))
            });
            cave_seconds += cave_start.elapsed().as_secs_f32();
            let edge = caves.as_ref().map(|w| w.edge.bytes.as_slice());
            let shade = ground_shade(&zone.heights, edge);
            let relief = Relief::new(&zone, ground_relief::mask(&zone, edge, &colours));
            let tone = ground_relief::Tone {
                bytes: ground_tile::tile(relief.rock()),
                px: GROUND_PX as usize,
                m: GROUND_M,
            };
            let relief_tile = ground_relief::tile(relief.rock(), &tone);
            let hollows = ground_relief::hollow_light(&zone);
            // Alpha is the edge value of the cave mouths
            // (`bf_worldgen::caves::mouths`): the light shader cuts the ground
            // where it is under one half. The sand of the dunes takes up to 90
            // from it: the shader draws ripples there. No dune comes near a
            // mouth.
            let alpha = |i: usize| {
                let sand = zone.dunes.get(i).map_or(0, |d| u16::from(*d) * 90 / 255);
                edge.map_or(255, |e| e[i]).min(255 - sand as u8)
            };
            let rock = zone.geology.as_ref().map(|g| g.rock);
            let tile = (ground_tile::tile(rock), GROUND_PX as usize, GROUND_M);
            let (n, step) = (zone.heights.size, zone.heights.spacing);
            let colour_map = zone_colours(&colours, n, step, tile, alpha);
            let seconds = start.elapsed().as_secs_f32();
            // If the game stopped, nobody receives the zone. That is not an error.
            let _ = sender.send(Generated {
                zone,
                obstacles,
                colours,
                colour_map,
                caves,
                cave_seconds,
                seconds,
                recipe,
                rocks,
                sun,
                shade,
                relief: (relief, relief_tile, hollows),
            });
        });
        self.pending = Some(receiver);
        self.worker = Some(worker);
    }

    /// Waits for the worker thread, if there is one.
    fn join_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            if worker.join().is_err() {
                godot_error!("BfTerrain: the generation thread panicked.");
            }
        }
    }

    /// Makes a new zone with the next seed (dev key: F4).
    #[func]
    pub fn new_zone(&mut self) {
        if self.pending.is_none() {
            self.seed += 1;
            self.regenerate();
        }
    }

    /// Makes the zone of this seed (the dev menu, S-113). Gives false if
    /// a zone is in work now. Then the caller must try again.
    #[func]
    pub fn make_zone(&mut self, seed: i64) -> bool {
        if self.pending.is_some() {
            return false;
        }
        self.seed = seed.max(0);
        self.regenerate();
        true
    }

    /// Sets how far the terrain is drawn, in metres. The terrain makes
    /// fewer rings of mesh when the distance is short. This saves
    /// triangles. Give 0 for the default of the addon.
    #[func]
    pub fn set_draw_distance(&mut self, metres: f32) {
        if (metres - self.draw_distance_m).abs() < 1.0 {
            return;
        }
        self.draw_distance_m = metres.max(0.0);
        if let Some(node) = self.terrain.clone() {
            if node.is_instance_valid() {
                self.apply_draw_distance(node);
            }
        }
    }

    /// Gives the shader choice, the grain and the shadow setting to
    /// Terrain3D. Call it again after a change of these fields.
    #[func]
    pub fn apply_look(&mut self) {
        let Some(mut node) = self.terrain.clone().filter(|t| t.is_instance_valid()) else {
            return;
        };
        let mesh_size = self.mesh_size.clamp(8, 64);
        if node.get("mesh_size").try_to::<i32>().ok() != Some(mesh_size) {
            node.set("mesh_size", &mesh_size.to_variant());
            // The number of rings for the draw distance depends on it.
            self.apply_draw_distance(node.clone());
        }
        let rings = if self.relief_on {
            self.relief_rings.clamp(0, 3)
        } else {
            0
        };
        if node.get("tessellation_level").try_to::<i32>().ok() != Some(rings) {
            node.set("tessellation_level", &rings.to_variant());
        }
        // GeometryInstance3D.ShadowCastingSetting: 0 is off.
        let cast = 0;
        if node.get("cast_shadows").try_to::<i32>().ok() != Some(cast) {
            node.set("cast_shadows", &cast.to_variant());
        }
        let Ok(mut material) = node.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        if self.light_shader {
            let shader = self.light_shader_resource();
            material.set("shader_override", &shader.to_variant());
            material.call(
                "set_shader_param",
                &[
                    "grain_strength".to_variant(),
                    self.grain_strength.clamp(0.0, 1.0).to_variant(),
                ],
            );
        }
        material.set("shader_override_enabled", &self.light_shader.to_variant());
    }

    /// Tells if the light terrain shader is on (for the recorder).
    #[func]
    pub fn uses_light_shader(&self) -> bool {
        self.light_shader
    }

    /// Gives the number of mesh rings that Terrain3D draws now, or 0 if
    /// the terrain is not ready.
    #[func]
    pub fn mesh_lods(&self) -> i32 {
        match &self.terrain {
            Some(node) if node.is_instance_valid() => node.get("mesh_lods").to::<i32>(),
            _ => 0,
        }
    }

    /// Gives the recipe of the zone on the screen as one line, for the
    /// dev menu and the report (S-219). Gives "no zone yet" before the
    /// first zone.
    #[func]
    pub fn recipe_text(&self) -> GString {
        GString::from(
            self.recipe
                .as_ref()
                .map_or_else(|| "no zone yet".into(), |r| r.describe())
                .as_str(),
        )
    }

    /// Gives the version of the recipe maths (`RECIPE_VERSION`).
    #[func]
    pub fn recipe_version(&self) -> i32 {
        RECIPE_VERSION as i32
    }

    /// Tells if the next zone is made from a seeded recipe (true) or
    /// from the plain one (false).
    #[func]
    pub fn is_recipe_seeded(&self) -> bool {
        self.recipe_seeded
    }

    /// Sets the recipe mode and makes the zone again (the dev menu).
    /// Gives false if a zone is in work now. Then the caller must try again.
    #[func]
    pub fn set_recipe_mode(&mut self, seeded: bool) -> bool {
        if self.pending.is_some() {
            return false;
        }
        self.recipe_seeded = seeded;
        self.regenerate();
        true
    }

    /// Gives the seed of the current zone.
    #[func]
    pub fn current_seed(&self) -> i64 {
        self.seed
    }

    /// Tells if a new zone is in work: its data, or its water meshes.
    #[func]
    pub fn is_generating(&self) -> bool {
        // The water meshes of a new zone come from a worker thread a few
        // frames after the zone shows (`BfWater::rebuild`).
        self.pending.is_some() || crate::water::water_building()
    }

    /// Gives the height of the water surface at a place, or NaN if the
    /// place is dry (S-160).
    #[func]
    pub fn water_level_at(&self, x: f32, z: f32) -> f32 {
        self.water_at(x, z).map_or(f32::NAN, |w| w.level)
    }

    /// Gives the ground height at a world position in metres.
    /// The value comes from the Rust heightmap, not from Terrain3D.
    #[func]
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        self.zone
            .as_ref()
            .map_or(0.0, |zone| zone.heights.sample_world(x, z))
    }

    /// Two ground heights for the follow camera at (x, z): x is the
    /// surface (the bilinear height, where the bear stands), y is a
    /// height that no triangle of the terrain mesh near the point passes.
    /// The line to the camera must stay above the surface; the camera
    /// itself keeps its clearance above y (S-212, bug 3; Mikey's marks 5
    /// and 6 of 2026-11-29). `reach` is how far the near plane of the
    /// camera goes to each side, in metres.
    pub fn camera_heights_at(&self, x: f32, z: f32, reach: f32) -> Vector2 {
        self.zone.as_ref().map_or(Vector2::ZERO, |zone| {
            Vector2::new(
                zone.heights.sample_world(x, z),
                zone.heights.mesh_top_world(x, z, reach),
            )
        })
    }

    /// Gives the floor for a point, with the caves (S-164): the cave
    /// floor below a point in a cave, the air above a point in rock,
    /// and the ground height where no cave is near. The point is through
    /// the floor by `floor_at - y` when that is positive. Gives minus
    /// infinity if a point in the air has no floor within 600 m.
    #[func]
    pub fn floor_at(&self, x: f32, y: f32, z: f32) -> f32 {
        match (&self.cave_world, &self.zone) {
            (Some(w), _) => w.caves.floor_under(&w.ground, [x, y, z], 600.0),
            (None, Some(zone)) => zone.heights.sample_world(x, z),
            (None, None) => 0.0,
        }
    }

    /// The floor for the camera: as `floor_at`, but the wall of a cave is its
    /// mesh. A shelf in the rock field that is thinner than a cell of the mesh is
    /// not drawn and stops nobody, and a camera there was counted as in the rock.
    pub fn drawn_floor_at(&self, x: f32, y: f32, z: f32) -> f32 {
        let floor = self.floor_at(x, y, z);
        match (&self.cave_world, &self.zone) {
            (Some(w), Some(zone))
                if floor > y && (floor - zone.heights.sample_world(x, z)).abs() > 0.01 =>
            {
                floor.min(mesh_floor(&w.caves, &w.ground, [x, y, z]))
            }
            _ => floor,
        }
    }

    /// Gives how far the collision can be below `floor_at` at a point, in
    /// metres. The collision of the terrain cuts each cell into two
    /// triangles, and on a cell that twists, the triangles are below the
    /// bilinear height. The wall mesh of a cave cuts a sharp ledge or a thin
    /// shelf in the same way (`mesh_floor`).
    #[func]
    pub fn floor_slack_at(&self, x: f32, y: f32, z: f32) -> f32 {
        let Some(zone) = &self.zone else {
            return 0.0;
        };
        let bilinear = zone.heights.sample_world(x, z);
        let floor = self.floor_at(x, y, z);
        if (floor - bilinear).abs() > 0.01 {
            // The wall of a cave. Only a bear that may be under it needs this.
            return match &self.cave_world {
                Some(w) if floor > y + 0.2 => {
                    (floor - mesh_floor(&w.caves, &w.ground, [x, y, z])).max(0.0)
                }
                _ => 0.0,
            };
        }
        (bilinear - zone.heights.cell_low_world(x, z)).max(0.0)
    }

    /// The height at which a bear below the floor of a cave stands again: the
    /// floor, or the wall mesh over it. The mesh can be up to 1 m over the field in
    /// a narrow place, and it is open from below: a bear that is put on the field
    /// there falls again at once.
    pub fn stand_again_at(&self, x: f32, y: f32, z: f32) -> f32 {
        let floor = self.floor_at(x, y, z);
        match (&self.cave_world, &self.zone) {
            (Some(w), Some(zone)) if (floor - zone.heights.sample_world(x, z)).abs() > 0.01 => {
                let mesh = mesh_floor(&w.caves, &w.ground, [x, floor - 0.02, z]);
                if mesh > floor && mesh < floor + 1.5 {
                    mesh
                } else {
                    floor
                }
            }
            _ => floor,
        }
    }

    /// How far the drawn ground is under the collision at the feet of the bear, in
    /// metres (`ground_relief.rs`): the way from the one to the other. Zero where
    /// the bear is not on the ground of the terrain.
    pub fn relief_under(&self, x: f32, y: f32, z: f32) -> Vector3 {
        let Some(zone) = &self.zone else {
            return Vector3::ZERO;
        };
        // The same numbers as in the vertex shader of the terrain.
        let high = |dx: f32, dz: f32| zone.heights.sample_world(x + dx, z + dz);
        let here = high(0.0, 0.0);
        let n = Vector3::new(here - high(1.0, 0.0), 1.0, here - high(0.0, 1.0)).normalized();
        if (y - here).abs() * n.y > 0.35 {
            return Vector3::ZERO;
        }
        let smooth = |a: f32, b: f32, v: f32| {
            let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let part = self.relief.part(x, z);
        let on_top = smooth(0.6, 0.68, n.y);
        let turn = (n.x.abs() - n.z.abs()).abs() / n.x.hypot(n.z).max(0.01);
        let side = smooth(0.0, 0.25, turn);
        const FOOT_M: f32 = 0.08;
        let mean = |u: f32, v: f32| {
            let at = |du: f32, dv: f32| self.relief.tile_at(u + du, v + dv);
            0.25 * (at(FOOT_M, 0.0) + at(-FOOT_M, 0.0) + at(0.0, FOOT_M) + at(0.0, -FOOT_M))
        };
        let (u, v) = if n.x.abs() > n.z.abs() {
            (z, y)
        } else {
            (x, y)
        };
        Vector3::new(0.0, part * on_top * mean(x, z), 0.0)
            + n * (0.8 * part * side * (1.0 - on_top) * mean(u, v))
    }

    /// Tells if a point is in the air of a cave, under the ground (S-164).
    #[func]
    pub fn in_cave(&self, x: f32, y: f32, z: f32) -> bool {
        self.cave_world
            .as_ref()
            .is_some_and(|w| w.caves.in_cave(&w.ground, [x, y, z]))
    }

    /// Tells if a cave can be within about 6 m of a point, or if the
    /// point is above a hole of a mouth (S-164). If not, the heightmap
    /// alone is the ground there.
    #[func]
    pub fn near_cave(&self, x: f32, y: f32, z: f32) -> bool {
        self.cave_world
            .as_ref()
            .is_some_and(|w| w.caves.near_cave([x, y, z]) || w.rim.at(x, z) <= w.rim.ring())
    }

    /// Gives the distance along a ray to the first rock or ground, with
    /// the caves (S-164). Gives `max_m` if the ray meets nothing. `dir`
    /// must have length 1.
    #[func]
    pub fn cave_ray(&self, from: Vector3, dir: Vector3, max_m: f32) -> f32 {
        let Some(w) = &self.cave_world else {
            return max_m;
        };
        w.caves
            .ray_hit(
                &w.ground,
                [from.x, from.y, from.z],
                [dir.x, dir.y, dir.z],
                max_m,
            )
            .unwrap_or(max_m)
    }

    /// Gives the name of the main ground type at a world position, for
    /// example "rust rock" or "sand".
    #[func]
    pub fn ground_name_at(&self, x: f32, z: f32) -> GString {
        let name = self
            .zone
            .as_ref()
            .map_or("none", |zone| zone.ground_at(x, z).name());
        GString::from(name)
    }

    /// Gives the start point of the zone (x, z): the flattest place
    /// near the centre.
    #[func]
    pub fn start_point(&self) -> Vector2 {
        let (x, z) = self.zone.as_ref().map_or((0.0, 0.0), Zone::start_point);
        Vector2::new(x, z)
    }

    /// Gives the number of obstacles of each type as text, for example
    /// "ash_crust 50, rolling_stones 36".
    #[func]
    pub fn obstacle_text(&self) -> GString {
        let text = KIND_NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let count = self.obstacles.iter().filter(|o| o.kind.index() == i);
                format!("{name} {}", count.count())
            })
            .collect::<Vec<_>>()
            .join(", ");
        GString::from(&text)
    }

    /// Gives the time to make the current zone, in seconds.
    #[func]
    pub fn generation_seconds(&self) -> f32 {
        self.generation_seconds
    }

    /// Gives the time to give the current zone to Terrain3D, in milliseconds.
    #[func]
    pub fn import_ms(&self) -> f32 {
        self.import_ms
    }

    /// Gives the grip of the ground at a world position, from 0 (does
    /// not hold) to 1 (holds fully). The ground type sets the grip.
    #[func]
    pub fn grip_at(&self, x: f32, z: f32) -> f32 {
        self.zone.as_ref().map_or(1.0, |zone| {
            zone.ground_at(x, z).grip(
                self.grip_rust_rock,
                self.grip_ash_rock,
                self.grip_soil,
                self.grip_sand,
            )
        })
    }
}

impl BfTerrain {
    /// Gives the recipe of the zone on the screen, if there is one
    /// (S-219). The caves, the obstacles, the scatter and the smoke edge
    /// all read their values from it.
    pub fn recipe(&self) -> Option<&Arc<ZoneRecipe>> {
        self.recipe.as_ref()
    }

    /// Gives the rock forms of the zone on the screen, if there is one.
    pub fn rocks(&self) -> Option<&Arc<Rocks>> {
        self.rocks.as_ref()
    }

    /// Gives the colours of the ground map of the zone on the screen.
    pub fn ground_colours(&self) -> &Arc<Vec<[u8; 3]>> {
        &self.ground_colours
    }

    /// Gives the base of the recipe: the middle values from the exports
    /// of the nodes (S-219). The smoke edge keeps its own exports, and
    /// they go in here, so the caves and the wall read the same front.
    fn recipe_base(&self) -> RecipeBase {
        let smoke = self
            .base()
            .get_parent()
            .and_then(|parent| {
                parent
                    .get_children()
                    .iter_shared()
                    .find_map(|n| n.try_cast::<BfSmokeEdge>().ok())
            })
            .map_or_else(SmokeParams::default, |edge| edge.bind().smoke_params());
        let d = ObstacleParams::default();
        RecipeBase {
            highlands: self.params(),
            obstacles: ObstacleParams {
                density: self.obstacle_density.max(0.0),
                clear_start_m: self.obstacle_clear_start_m.max(0.0),
                hard_at_m: self.obstacle_hard_at_m.max(50.0),
                ..d
            },
            smoke,
            ..RecipeBase::default()
        }
    }

    /// The big shadows of the hills and the metres on one side of the map.
    pub fn sun_texture(&self) -> Option<&(Gd<ImageTexture>, f32)> {
        self.sun_texture.as_ref()
    }

    /// The layers of the rock by height, with the lowest height of the map, its
    /// metres and the lean of the layers (x, z). `None`: a world with no layers.
    pub fn bed_texture(&self) -> Option<&(Gd<ImageTexture>, [f32; 4])> {
        self.bed_texture.as_ref()
    }

    /// The shape of the ground of the rock (`ground_relief.rs`): the walls of the
    /// caves have it too.
    pub fn relief_texture(&self) -> Option<&Gd<ImageTexture>> {
        self.relief_texture.as_ref()
    }

    /// The ripples of the sand and the way of the wind, in a land that is all
    /// dunes: the ground at a mouth has them too.
    pub fn ripple_texture(&self) -> Option<&(Gd<ImageTexture>, [f32; 2])> {
        self.ripple_texture.as_ref()
    }

    /// The node of the sky, the smog and the sun.
    fn atmosphere(&self) -> Option<Gd<crate::atmosphere::BfAtmosphere>> {
        if !self.base().is_inside_tree() {
            return None;
        }
        self.base()
            .get_tree()
            .get_first_node_in_group(crate::atmosphere::ATMOSPHERE_GROUP)?
            .try_cast()
            .ok()
    }

    /// Gives the looks of the zone to `BfAtmosphere` (sky, smog, sun).
    fn send_looks(&self, looks: &bf_worldgen::looks::LookParams) {
        if let Some(mut atmosphere) = self.atmosphere() {
            atmosphere.bind_mut().set_zone_looks(looks.clone());
        }
    }

    /// Gives the big shadows of the hills to the light terrain shader.
    fn set_sun_map(&mut self, terrain: &Gd<Node3D>, map: &[u8], cells: usize, world_m: f32) {
        let n = cells as i32;
        let bytes = PackedByteArray::from(map);
        let Some(mut image) = Image::create_from_data(n, n, false, Format::R8, &bytes) else {
            godot_error!("BfTerrain: could not make the sun map.");
            return;
        };
        image.generate_mipmaps();
        let texture = ImageTexture::create_from_image(&image);
        self.sun_texture = texture.clone().map(|t| (t, world_m));
        if let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() {
            for (name, value) in [
                ("sun_map", texture.to_variant()),
                ("sun_map_m", world_m.to_variant()),
            ] {
                material.call("set_shader_param", &[name.to_variant(), value]);
            }
        }
    }

    /// Gives the colours of the zone to the light terrain shader.
    fn set_colour_map(terrain: &Gd<Node3D>, mut image: Gd<Image>) {
        let half = 0.5 / image.get_width().max(1) as f32;
        image.generate_mipmaps();
        let texture = ImageTexture::create_from_image(&image);
        if let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() {
            for (name, value) in [
                ("zone_map", texture.to_variant()),
                ("zone_half", half.to_variant()),
            ] {
                material.call("set_shader_param", &[name.to_variant(), value]);
            }
        }
    }

    /// Gives the honeycomb of the salt flats, or the cracks of the frost, to
    /// the light terrain shader, if the world has them.
    fn set_salt_cells(terrain: &Gd<Node3D>, ground_name: &str) {
        use bf_worldgen::salt_cells::{cells_of, tile, TILE_PX};
        let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        let (strength, tile_m) = cells_of(ground_name);
        let mut give = |name: &str, value: Variant| {
            material.call("set_shader_param", &[name.to_variant(), value]);
        };
        give("salt_cells", strength.to_variant());
        if strength == 0.0 {
            return;
        }
        static TILE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let bytes = TILE.get_or_init(tile).as_slice();
        let (n, bytes) = (TILE_PX as i32, PackedByteArray::from(bytes));
        if let Some(mut image) = Image::create_from_data(n, n, false, Format::RGBA8, &bytes) {
            image.generate_mipmaps();
            give(
                "salt_map",
                ImageTexture::create_from_image(&image).to_variant(),
            );
            give("salt_map_m", tile_m.to_variant());
        }
    }

    /// Gives the ripples of the sand to the light terrain shader, if the world
    /// has dunes. `wind` is the way of the wind.
    fn set_ripples(&mut self, terrain: &Gd<Node3D>, wind: Option<[f32; 2]>, all_dunes: bool) {
        self.ripple_texture = None;
        use bf_worldgen::dunes::{ripples, RIPPLE_TILE_M, RIPPLE_TILE_PX};
        let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        let mut give = |name: &str, value: Variant| {
            material.call("set_shader_param", &[name.to_variant(), value]);
        };
        let Some([x, z]) = wind else {
            give("ripple_wind", Vector2::ZERO.to_variant());
            return;
        };
        static TILE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let bytes = PackedByteArray::from(TILE.get_or_init(ripples).as_slice());
        let n = RIPPLE_TILE_PX as i32;
        if let Some(mut image) = Image::create_from_data(n, n, false, Format::RGBA8, &bytes) {
            image.generate_mipmaps();
            let map = ImageTexture::create_from_image(&image);
            give("ripple_map", map.to_variant());
            give("ripple_map_m", RIPPLE_TILE_M.to_variant());
            give("ripple_wind", Vector2::new(x, z).to_variant());
            self.ripple_texture = map.filter(|_| all_dunes).map(|m| (m, [x, z]));
        }
    }

    /// Gives the cracks of the lava to the light terrain shader, if the world
    /// has lava.
    fn set_lava(terrain: &Gd<Node3D>, lava: &bf_worldgen::lava::Lava, size: usize, world_m: f32) {
        use bf_worldgen::lava::{tile, TILE_M, TILE_PX};
        let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        let mut give = |name: &str, value: Variant| {
            material.call("set_shader_param", &[name.to_variant(), value]);
        };
        // `lava_world_m` is 0 in a world with no lava.
        let (cells, bytes) = lava.heat_map(size);
        let bytes = PackedByteArray::from(bytes.as_slice());
        let image = (cells > 0).then(|| {
            Image::create_from_data(cells as i32, cells as i32, false, Format::R8, &bytes)
        });
        let Some(mut image) = image.flatten() else {
            give("lava_world_m", 0.0.to_variant());
            return;
        };
        image.generate_mipmaps();
        let map = ImageTexture::create_from_image(&image);
        give("lava_heat", map.to_variant());
        give("lava_world_m", world_m.to_variant());
        static TILE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let bytes = PackedByteArray::from(TILE.get_or_init(tile).as_slice());
        let n = TILE_PX as i32;
        if let Some(mut image) = Image::create_from_data(n, n, false, Format::RGBA8, &bytes) {
            image.generate_mipmaps();
            let map = ImageTexture::create_from_image(&image);
            give("lava_map", map.to_variant());
            give("lava_map_m", TILE_M.to_variant());
        }
    }

    /// Gives the layers of the steep walls to the light terrain shader, if the
    /// world has slot canyons.
    fn set_wall_layers(terrain: &Gd<Node3D>, seed: u32, on: bool) {
        use bf_worldgen::slots::{wall_layers, LAYERS_M, LAYERS_PX};
        let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        let mut give = |name: &str, value: Variant| {
            material.call("set_shader_param", &[name.to_variant(), value]);
        };
        // `wall_map_m` is 0 in a world with none.
        give("wall_map_m", 0.0.to_variant());
        if !on {
            return;
        }
        let bytes = PackedByteArray::from(wall_layers(seed).as_slice());
        let n = LAYERS_PX as i32;
        if let Some(mut image) = Image::create_from_data(1, n, false, Format::RGB8, &bytes) {
            image.generate_mipmaps();
            let map = ImageTexture::create_from_image(&image);
            give("wall_map", map.to_variant());
            give("wall_map_m", LAYERS_M.to_variant());
        }
    }

    /// Gives the shape of the ground near the eye to the light terrain shader.
    fn set_relief(
        &mut self,
        terrain: &Gd<Node3D>,
        (relief, tile, hollows): (Relief, Vec<u8>, Vec<u8>),
    ) {
        use ground_relief::{LOW_PX, RELIEF_DEEP_M, RELIEF_M, RELIEF_PX, RELIEF_SLOPE};
        let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        let mut give = |name: &str, value: Variant| {
            material.call("set_shader_param", &[name.to_variant(), value]);
        };
        // `relief_m` is 0 in a world with no geology.
        give("relief_m", 0.0.to_variant());
        self.relief = Relief::default();
        self.relief_texture = None;
        if !relief.shows() || !self.relief_on {
            return;
        }
        let picture = |n: usize, format: Format, bytes: &[u8]| {
            let bytes = PackedByteArray::from(bytes);
            Image::create_from_data(n as i32, n as i32, false, format, &bytes)
        };
        // How much of the relief shows, and the light of the hollows of a cliff.
        let both: Vec<u8> = relief
            .mask()
            .iter()
            .zip(&hollows)
            .flat_map(|(a, b)| [*a, *b])
            .collect();
        let maps = (
            picture(RELIEF_PX, Format::RGBA8, &tile),
            picture(relief.side(), Format::RG8, &both),
            picture(LOW_PX, Format::R8, &ground_relief::low_tile(relief.rock())),
        );
        if let (Some(mut tile), Some(mask), Some(mut low)) = maps {
            tile.generate_mipmaps();
            low.generate_mipmaps();
            let of = |i: &Gd<Image>| ImageTexture::create_from_image(i).to_variant();
            self.relief_texture = ImageTexture::create_from_image(&tile);
            give("relief_map", self.relief_texture.to_variant());
            give("relief_mask", of(&mask));
            give("relief_low", of(&low));
            give("hollow_low", ground_relief::HOLLOW.0.to_variant());
            give("hollow_high", ground_relief::HOLLOW.1.to_variant());
            give("relief_deep_m", RELIEF_DEEP_M.to_variant());
            give("relief_slope", RELIEF_SLOPE.to_variant());
            give("relief_m", RELIEF_M.to_variant());
            self.relief = relief;
        }
    }

    /// Gives the layers of the rock to the light terrain shader. The colour map
    /// has one colour for each metre of the plan, and a cliff goes up 4 m and
    /// more in that: with the colours by height, a wall is sharp close by.
    fn set_strata(&mut self, terrain: &Gd<Node3D>, zone: &Zone, palette: &GroundPalette) {
        self.bed_texture = None;
        const PX: usize = 2048;
        let Ok(mut material) = terrain.get("material").try_to::<Gd<Object>>() else {
            return;
        };
        let mut give = |name: &str, value: Variant| {
            material.call("set_shader_param", &[name.to_variant(), value]);
        };
        // `strata_m` is 0 in a world with no layers.
        give("strata_m", 0.0.to_variant());
        let Some(strata) = &zone.strata else {
            return;
        };
        let (low, high) = zone.heights.min_max();
        let (low, high) = (low - 6.0, high + 6.0);
        let bytes = PackedByteArray::from(strata.wall(palette, (low, high), PX).as_slice());
        if let Some(mut image) = Image::create_from_data(1, PX as i32, false, Format::RGB8, &bytes)
        {
            image.generate_mipmaps();
            let map = ImageTexture::create_from_image(&image);
            give("strata_map", map.to_variant());
            give("strata_low", low.to_variant());
            let [x, z] = strata.lean();
            give("strata_lean", Vector2::new(x, z).to_variant());
            give("strata_m", (high - low).to_variant());
            self.bed_texture = map.map(|t| (t, [low, high - low, x, z]));
        }
    }

    /// Shows the copy of the ground that throws shadows (`ground_shade.rs`).
    fn set_shade(&mut self, pieces: &[ShadePiece]) {
        if let Some(mut old) = self.shade.take() {
            old.queue_free();
        }
        if !self.casts_shadows {
            return;
        }
        let mut material = StandardMaterial3D::new_gd();
        material.set_shading_mode(ShadingMode::UNSHADED);
        material.set_cull_mode(CullMode::DISABLED);
        let mut all = Node3D::new_alloc();
        all.set_name("GroundShade");
        for p in pieces.iter().filter(|p| !p.indices.is_empty()) {
            let places: PackedVector3Array = p
                .positions
                .iter()
                .map(|v| Vector3::new(v[0], v[1], v[2]))
                .collect();
            let mut arrays = VarArray::new();
            arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
            arrays.set(ArrayType::VERTEX.ord() as usize, &places.to_variant());
            arrays.set(
                ArrayType::INDEX.ord() as usize,
                &PackedInt32Array::from(p.indices.as_slice()).to_variant(),
            );
            let mut mesh = ArrayMesh::new_gd();
            mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
            mesh.surface_set_material(0, &material);
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&mesh);
            node.set_cast_shadows_setting(ShadowCastingSetting::SHADOWS_ONLY);
            all.add_child(&node);
        }
        self.base_mut().add_child(&all);
        self.shade = Some(all);
    }

    /// Makes the recipe of the next zone from the base and the mode.
    fn make_recipe(&self, seed: u32) -> ZoneRecipe {
        let base = self.recipe_base();
        if self.recipe_seeded {
            ZoneRecipe::seeded(seed, 0, 0, &base)
        } else {
            ZoneRecipe::plain(seed, &base)
        }
    }

    /// Gives the current zone, if there is one.
    pub fn zone(&self) -> Option<&Zone> {
        self.zone.as_ref()
    }

    /// Gives the lake or pond at a place, with the depth of the water
    /// (S-160). `None` if the place is dry. It reads the triangles that
    /// the water mesh draws (`Water::at`), so the swim agrees with the
    /// picture and does not start and end at each sample.
    pub fn water_at(&self, x: f32, z: f32) -> Option<WaterAt> {
        let zone = self.zone.as_ref()?;
        let here = zone.water.at(&zone.heights, x, z)?;
        let b = here.body;
        Some(WaterAt {
            number: b.number,
            kind: b.kind.name(),
            level: here.level,
            depth: here.depth,
            viscosity: b.viscosity,
            density: b.density,
            flow: here.flow,
        })
    }

    /// Gives the water at a point in 3D: the water in a cave first (cave
    /// water pass, 2026-12-20), else the lake, pond or river above the
    /// place. A point in a cave far under a lake is not in its water.
    /// `above_m` is how far over the surface the point can be.
    pub fn water_at_point(&self, x: f32, y: f32, z: f32, above_m: f32) -> Option<WaterAt> {
        if let Some(world) = self.cave_world.as_ref() {
            if let Some(here) = world.water.at(x, y, z, above_m) {
                let b = here.body;
                return Some(WaterAt {
                    number: 10_000 + b.number,
                    kind: b.kind.name(),
                    level: here.level,
                    depth: here.depth,
                    viscosity: b.viscosity,
                    density: b.density,
                    flow: here.flow,
                });
            }
            let surface = self.water_at(x, z)?;
            let zone = self.zone.as_ref()?;
            if surface.level > y + 3.0 && world.caves.in_cave(&zone.heights, [x, y + 0.2, z]) {
                return None;
            }
            let mut surface = surface;
            if self.before_hidden_mouth(x, y, z) {
                surface.flow = [0.0; 2];
            }
            return Some(surface);
        }
        self.water_at(x, z)
    }

    /// Gives the look of the water at a point that is in it or up to 0.2 m
    /// over it, for the view under water. The same choice of the body as
    /// `water_at_point`.
    pub fn water_look_at(&self, x: f32, y: f32, z: f32) -> Option<WaterLook> {
        let zone = self.zone.as_ref()?;
        if let Some(world) = self.cave_world.as_ref() {
            if let Some(here) = world.water.at(x, y, z, 0.2) {
                return Some(WaterLook {
                    level: here.level,
                    colour: here.body.colour,
                    clarity_m: here.body.clarity_m,
                    glows: here.body.look.glows(),
                    in_cave: true,
                });
            }
        }
        let here = zone.water.at(&zone.heights, x, z)?;
        if y > here.level + 0.2 || y < here.level - here.depth - 0.3 {
            return None;
        }
        Some(WaterLook {
            level: here.level,
            colour: here.body.deep_colour,
            clarity_m: here.body.clarity_m,
            glows: here.body.look.glows(),
            in_cave: false,
        })
    }

    /// `true` on the way over the pool to a mouth behind a waterfall. The rock
    /// over the mouth throws the water forward, so the pool is calm there: no
    /// current, and no push of the curtain. Without this, the bear never got in.
    fn before_hidden_mouth(&self, x: f32, y: f32, z: f32) -> bool {
        let mut mouths = self.cave_world.iter().flat_map(|w| w.caves.mouths());
        mouths.any(|m| {
            let (dx, dz) = (x - m.pos[0], z - m.pos[2]);
            let out = -(dx * m.facing[0] + dz * m.facing[1]);
            let side = (dx * m.facing[1] - dz * m.facing[0]).abs();
            m.front == MouthFront::Fall
                && (y - m.pos[1]).abs() < 2.0 * m.radius_m
                && side < m.radius_m + CALM_SIDE_M
                && (-10.0..CALM_OUT_M).contains(&out)
        })
    }

    /// Gives the push of a waterfall at a place (S-165), if the place is
    /// in the curtain of a fall. `None` if the zone has no falls.
    pub fn fall_push_at(
        &self,
        x: f32,
        y: f32,
        z: f32,
    ) -> Option<bf_worldgen::waterfalls::FallPush> {
        let zone = self.zone.as_ref()?;
        if zone.water.falls.is_empty() {
            return None;
        }
        if self.before_hidden_mouth(x, y, z) {
            return None;
        }
        zone.water.fall_push_at(x, y, z)
    }

    /// Gives the caves of the current zone (S-164).
    pub fn cave_world(&self) -> Option<&Arc<CaveWorld>> {
        self.cave_world.as_ref()
    }

    /// Gives the obstacles of the current zone.
    pub fn obstacles(&self) -> &[Obstacle] {
        &self.obstacles
    }

    /// Gives the light terrain shader. It is made one time.
    pub(crate) fn light_shader_resource(&mut self) -> Gd<Shader> {
        if let Some(shader) = &self.light_shader_res {
            return shader.clone();
        }
        let mut shader = Shader::new_gd();
        crate::caves::register_cave_sky_global();
        shader.set_code(LIGHT_SHADER);
        self.light_shader_res = Some(shader.clone());
        shader
    }

    /// Gives the number of samples on each side of the zone.
    fn sample_count(&self) -> usize {
        let spacing = self.vertex_spacing.max(0.25);
        ((self.zone_size_m / spacing).round() as usize).clamp(64, 8192)
    }

    /// Gives the generator settings from the exported fields.
    fn params(&self) -> HighlandsParams {
        let mut p = HighlandsParams {
            relief_m: self.relief_m,
            ridge_wavelength_m: self.ridge_wavelength_m.max(10.0),
            valley_at: self.valley_at.clamp(0.05, 1.0),
            ridge_sharpness: self.ridge_sharpness.max(0.1),
            warp_amount_m: self.warp_amount_m,
            detail_height_m: self.detail_height_m,
            lake_floor_part: self.lake_floor_part.clamp(0.0, 1.0),
            river_min_area_m2: self.river_min_area_m2.max(100.0),
            river_max_width_m: self.river_max_width_m.max(1.0),
            ..HighlandsParams::default()
        };
        p.erosion.scale = self.erosion_scale.max(0.005);
        p.erosion.strength = self.erosion_strength;
        p.erosion.octaves = self.erosion_octaves.clamp(0, 8) as u32;
        p
    }

    /// Gives the Terrain3D child node. Makes the node if necessary.
    fn terrain_node(&mut self) -> Option<Gd<Node3D>> {
        if let Some(t) = &self.terrain {
            if t.is_instance_valid() {
                return Some(t.clone());
            }
        }
        if !ClassDb::singleton().class_exists("Terrain3D") {
            godot_error!(
                "BfTerrain: the Terrain3D addon is not installed. \
                 Run tools/install-terrain3d (see game/README.md)."
            );
            return None;
        }
        let node = ClassDb::singleton().instantiate("Terrain3D");
        let Ok(mut node) = node.try_to::<Gd<Node3D>>() else {
            godot_error!("BfTerrain: could not make a Terrain3D node.");
            return None;
        };
        node.set_name("Terrain3D");
        // The zone has no saved assets, thus this option only makes a warning.
        node.set("free_editor_textures", &false.to_variant());
        self.base_mut().add_child(&node);

        // Draw nothing outside the zone.
        if let Ok(mut material) = node.get("material").try_to::<Gd<Object>>() {
            material.set("world_background", &0.to_variant());
        }
        Self::add_ground_texture(&node, None);
        self.terrain = Some(node.clone());
        self.apply_look();
        self.apply_draw_distance(node.clone());
        Some(node)
    }

    /// Keeps the detailed mesh rings around the camera that draws now, and
    /// the collision around the bear. Terrain3D takes the first camera it
    /// finds and keeps it. So the fly camera, a cutscene and the look tour
    /// saw the coarse rings of the bear's camera from close by: 8 m
    /// pyramids, and holes of sky around the cave mouths.
    fn follow_camera(&self) {
        let Some(mut node) = self.terrain.clone().filter(|t| t.is_instance_valid()) else {
            return;
        };
        if let Some(camera) = self
            .base()
            .get_viewport()
            .and_then(|view| view.get_camera_3d())
        {
            let now = node.call("get_camera", &[]).try_to::<Gd<Camera3D>>().ok();
            if now.as_ref() != Some(&camera) {
                node.call("set_camera", &[camera.to_variant()]);
            }
        }
        if let Some(bear) = self
            .base()
            .get_tree()
            .get_first_node_in_group(crate::bear::BEAR_GROUP)
            .and_then(|bear| bear.try_cast::<Node3D>().ok())
        {
            let now = node
                .call("get_collision_target", &[])
                .try_to::<Gd<Node3D>>()
                .ok();
            if now.as_ref() != Some(&bear) {
                node.call("set_collision_target", &[bear.to_variant()]);
            }
        }
    }

    /// Gives the draw distance to Terrain3D as a number of mesh rings.
    fn apply_draw_distance(&self, mut node: Gd<Node3D>) {
        if self.draw_distance_m <= 0.0 {
            return;
        }
        let mesh_size = node.get("mesh_size").try_to::<i32>().unwrap_or(48);
        let spacing = node.get("vertex_spacing").try_to::<f32>().unwrap_or(1.0);
        let lods = terrain_lods(self.draw_distance_m, mesh_size, spacing, MAX_MESH_LODS);
        if node.get("mesh_lods").try_to::<i32>().ok() != Some(lods) {
            node.set("mesh_lods", &lods.to_variant());
        }
    }

    /// Gives Terrain3D the ground tile of a rock. Without a texture,
    /// Terrain3D draws a checker pattern. The colour map gives the colour.
    fn add_ground_texture(terrain: &Gd<Node3D>, rock: Option<Rock>) {
        const SIZE: i32 = GROUND_PX;
        let mut normal = PackedByteArray::new();
        normal.resize((SIZE * SIZE * 4) as usize);
        for px in normal.as_mut_slice().chunks_exact_mut(4) {
            // A flat normal. Alpha is the roughness: the ground is dry.
            px.copy_from_slice(&[128, 128, 255, 240]);
        }
        let texture = |bytes: &PackedByteArray| {
            let mut image = Image::create_from_data(SIZE, SIZE, false, Format::RGBA8, bytes)?;
            image.generate_mipmaps();
            ImageTexture::create_from_image(&image)
        };
        let (Some(albedo), Some(normal)) = (ground_texture(rock), texture(&normal)) else {
            godot_error!("BfTerrain: could not make the ground texture.");
            return;
        };
        let asset = ClassDb::singleton().instantiate("Terrain3DTextureAsset");
        let Ok(mut asset) = asset.try_to::<Gd<Object>>() else {
            godot_error!("BfTerrain: could not make a Terrain3DTextureAsset.");
            return;
        };
        asset.set("name", &"Ground".to_variant());
        asset.set("albedo_texture", &albedo.to_variant());
        asset.set("normal_texture", &normal.to_variant());
        asset.set("uv_scale", &(1.0 / GROUND_M).to_variant());
        if let Ok(mut assets) = terrain.get("assets").try_to::<Gd<Object>>() {
            assets.call("set_texture_asset", &[0.to_variant(), asset.to_variant()]);
        }
    }

    /// Gives the new zone to Terrain3D.
    fn show(&mut self, generated: Generated) {
        let Generated {
            zone,
            obstacles,
            colours,
            colour_map,
            caves,
            cave_seconds,
            seconds,
            recipe,
            rocks,
            sun,
            shade,
            relief,
        } = generated;
        self.rocks = Some(rocks);
        let colours = Arc::new(colours);
        self.ground_colours = colours.clone();
        self.obstacles = obstacles;
        self.cave_world = caves;
        self.recipe = Some(recipe.clone());
        self.send_looks(&recipe.looks);
        let start = Instant::now();
        let map = &zone.heights;
        let size = map.size as i32;
        let (lo, hi) = map.min_max();
        let Some(mut terrain) = self.terrain_node() else {
            self.zone = Some(zone);
            return;
        };

        // A region is one square tile of Terrain3D data. Use the smallest
        // region size that can hold the zone in 4 x 4 regions or less.
        let mut region_size = 256;
        while region_size < 2048 && size > region_size * 4 {
            region_size *= 2;
        }
        if size > region_size * REGION_MAP_SIZE {
            godot_error!("BfTerrain: a zone of {size} samples is too large for Terrain3D.");
            return;
        }
        Self::add_ground_texture(&terrain, zone.geology.as_ref().map(|g| g.rock));
        terrain.set("vertex_spacing", &map.spacing.to_variant());
        terrain.set("region_size", &region_size.to_variant());

        let Ok(mut data) = terrain.get("data").try_to::<Gd<Object>>() else {
            godot_error!("BfTerrain: Terrain3D has no data object.");
            return;
        };
        // Remove the regions of the zone before this one.
        if let Ok(regions) = data.call("get_regions_active", &[]).try_to::<VarArray>() {
            for region in regions.iter_shared() {
                data.call("remove_region", &[region, false.to_variant()]);
            }
        }

        // The height image: one 32-bit float for each height, in metres.
        let mut bytes = PackedByteArray::new();
        bytes.resize(map.data.len() * 4);
        for (dst, h) in bytes.as_mut_slice().chunks_exact_mut(4).zip(&map.data) {
            dst.copy_from_slice(&h.to_le_bytes());
        }
        let heights = Image::create_from_data(size, size, false, Format::RF, &bytes);

        let wind_of_dunes = (!zone.dunes.is_empty()).then(|| bf_worldgen::dunes::wind(zone.seed));
        let bytes = PackedByteArray::from(colour_map);
        let colour_map = Image::create_from_data(size, size, false, Format::RGBA8, &bytes);
        let (Some(heights), Some(colour_map)) = (heights, colour_map) else {
            godot_error!("BfTerrain: could not make the terrain images.");
            return;
        };

        // The control image: the bits of a 32-bit integer in each float.
        // Only the hole bit is set, for the samples that the edge value cuts:
        // the collision then has no cell that the picture cuts (S-164).
        let control = self.cave_world.as_ref().and_then(|world| {
            let mut bytes = PackedByteArray::new();
            bytes.resize(world.mask.len() * 4);
            for (dst, &m) in bytes.as_mut_slice().chunks_exact_mut(4).zip(&world.mask) {
                let bits: u32 = if m > 0 { HOLE_BIT } else { 0 };
                dst.copy_from_slice(&bits.to_le_bytes());
            }
            Image::create_from_data(size, size, false, Format::RF, &bytes)
        });

        // import_images wants three images: height, control and colour.
        let mut images = VarArray::new();
        images.push(&heights.to_variant());
        match &control {
            Some(c) => images.push(&c.to_variant()),
            None => images.push(&Variant::nil()),
        }
        images.push(&colour_map.to_variant());
        let half = map.world_size() * 0.5;
        let corner = Vector3::new(-half, 0.0, -half);
        data.call(
            "import_images",
            &[
                images.to_variant(),
                corner.to_variant(),
                0.0.to_variant(),
                1.0.to_variant(),
            ],
        );

        self.set_sun_map(&terrain, &sun.0, sun.1, map.world_size());
        Self::set_colour_map(&terrain, colour_map);
        Self::set_salt_cells(&terrain, recipe.looks.palette_name());
        let land = recipe.highlands.land.map(|l| l.kind);
        let all_dunes = land == Some(bf_worldgen::landform::Kind::Dunes);
        self.set_ripples(&terrain, wind_of_dunes, all_dunes);
        Self::set_lava(&terrain, &zone.lava, map.size, map.world_size());
        Self::set_wall_layers(&terrain, zone.seed, !zone.slots.is_empty());
        self.set_strata(&terrain, &zone, &recipe.looks.ground);
        self.set_shade(&shade);
        self.set_relief(&terrain, relief);

        let show_ms = start.elapsed().as_secs_f64() * 1000.0;
        godot_print!(
            "BfTerrain: seed {}, {size} x {size} samples, heights {lo:.0} to {hi:.0} m, \
             generation {seconds:.1} s, Terrain3D import {show_ms:.0} ms, water bodies: {}, \
             {}, cave systems: {} ({cave_seconds:.2} s), obstacles: {}, recipe v{RECIPE_VERSION}: {}",
            zone.seed,
            zone.water.bodies.len(),
            zone.water.falls_report(&recipe.highlands.water),
            self.cave_world
                .as_ref()
                .map_or(0, |w| w.caves.systems.len()),
            self.obstacle_text(),
            recipe.describe()
        );
        self.zone = Some(zone);
        self.generation_seconds = seconds;
        self.import_ms = show_ms as f32;
        self.signals().zone_changed().emit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bf_worldgen::caves::{safe_radius, CaveParams};
    use bf_worldgen::recipe::Base;

    /// 512 samples of 4 m: the full zone size, a fast build.
    const SIZE: usize = 512;
    const SPACING: f32 = 4.0;

    fn plain(seed: u32, base: &Base) -> ZoneRecipe {
        ZoneRecipe::plain(seed, base)
    }

    #[test]
    fn a_changed_smoke_front_moves_the_cave_margin() {
        // The caves and the smoke edge read the same `SmokeParams` of the
        // recipe (S-219). If the front comes in, the caves stay inside it.
        let mut base = Base::default();
        let far = make_world(&plain(7, &base), SIZE, SPACING, true, 4);
        base.smoke.front_fraction = 0.50;
        let near = make_world(&plain(7, &base), SIZE, SPACING, true, 4);
        let (far, near) = (far.caves.unwrap(), near.caves.unwrap());
        let half = 1024.0;
        let margin = CaveParams::default().edge_margin_m;
        assert_eq!(
            far.safe_radius_m,
            safe_radius(half, &SmokeParams::default(), margin)
        );
        assert_eq!(near.safe_radius_m, safe_radius(half, &base.smoke, margin));
        assert!(
            far.safe_radius_m - near.safe_radius_m > 200.0,
            "safe radius {} and {}",
            far.safe_radius_m,
            near.safe_radius_m
        );
        // Each mouth of the near caves is inside the new margin.
        for m in near.mouths() {
            let r = (m.pos[0] * m.pos[0] + m.pos[2] * m.pos[2]).sqrt();
            assert!(r <= near.safe_radius_m + 1.0, "mouth at {r:.0} m");
        }
    }

    #[test]
    fn the_plain_recipe_makes_the_old_zone() {
        // With the plain recipe, the world is the one that the game made
        // before the recipe (the default structs).
        let seed = 42;
        let world = make_world(&plain(seed, &Base::default()), SIZE, SPACING, true, 4);
        // The way that `regenerate` made the zone before S-219.
        let mut old = generate(seed, SIZE, SPACING, &HighlandsParams::default());
        let old_caves = Caves::generate(&old, &SmokeParams::default(), &CaveParams::default());
        // The world joins (2026-12-20) come after the caves.
        bf_worldgen::joins::join_cave_water(&mut old, &old_caves, &CaveParams::default());
        let crags = HighlandsParams::default().crags;
        bf_worldgen::crags::cut_ledges(&mut old, Some(&old_caves), &crags);
        let old_params = ObstacleParams {
            keep_out: old_caves
                .mouths()
                .map(|m| [m.pos[0], m.pos[2], m.exempt_radius_m + 4.0 * SPACING + 3.0])
                .collect(),
            ..ObstacleParams::default()
        };
        let old_obstacles = place_obstacles(&mut old, &old_params);
        assert_eq!(world.zone.heights.data, old.heights.data);
        assert_eq!(world.obstacles.len(), old_obstacles.len());
        assert_eq!(
            world.caves.as_ref().unwrap().checksum(),
            old_caves.checksum()
        );
    }

    #[test]
    fn the_obstacles_come_from_the_recipe() {
        let mut base = Base::default();
        base.obstacles.density = 0.0;
        let none = make_world(&plain(1, &base), SIZE, SPACING, false, 4);
        assert!(none.obstacles.is_empty());
        let some = make_world(&plain(1, &Base::default()), SIZE, SPACING, false, 4);
        assert!(!some.obstacles.is_empty());
    }
}

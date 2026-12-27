//! `BfWaterfalls` draws the waterfalls of the zone (S-165,
//! `plan/demo-2.md`, "Waterfalls").
//!
//! `bf-worldgen` finds the falls (`waterfalls.rs`), shapes their ground
//! (`fall_site.rs`) and lets their water run (`waterfall_mesh.rs`). Each
//! tile of the zone gets two surfaces: the sheet and the effects (splash
//! and mist), both blended. They draw after the river. `BfWater` makes
//! this node as its child, so `--bf-water=off` hides the falls too. The
//! command line `-- --bf-waterfalls=off` hides only the falls, to measure
//! their cost in a new process.
//!
//! The push on the bear is in `BfTerrain::fall_push_at` and `bear.rs`.

use crate::atmosphere::ATMOSPHERE_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use crate::waterfall_mesh::{build_falls, fall_noise, FallParams, Surface};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::image::Format;
use godot::classes::light_3d::Param as LightParam;
use godot::classes::mesh::{ArrayCustomFormat, ArrayFormat, ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Camera3D, DirectionalLight3D, INode3D, Image, ImageTexture, Material,
    MeshInstance3D, Os, Shader, ShaderMaterial, Texture2D,
};
use godot::prelude::*;
use std::time::Instant;

/// The group that holds the `BfWaterfalls` node.
pub const WATERFALLS_GROUP: &str = "bf_waterfalls";

const FALL_SHADER: &str = include_str!("waterfall.gdshader");

/// The size of the noise texture in pixels.
const NOISE_SIZE: usize = 64;

/// One node: a surface of a tile, and the distances that it shows at.
struct Piece {
    node: Gd<MeshInstance3D>,
    aabb: ([f32; 3], [f32; 3]),
    triangles: usize,
}

/// Draws the waterfalls of the zone.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfWaterfalls {
    /// Shows the waterfalls. The command line `-- --bf-waterfalls=off`
    /// turns them off.
    #[export]
    #[init(val = true)]
    show_falls: bool,

    /// Shows the mist cards. Off is the first cut of the GPU budget.
    #[export]
    #[init(val = true)]
    mist: bool,

    /// Shows the splash particles. Off is the second cut of the GPU
    /// budget.
    #[export]
    #[init(val = true)]
    splash: bool,

    /// The mist fades out beyond this camera distance, in metres.
    #[export]
    #[init(val = 250.0)]
    mist_far_m: f32,

    /// The most opacity of a mist card, 0 to 1.
    #[export]
    #[init(val = 0.7)]
    mist_alpha: f32,

    /// The splash fades out beyond this camera distance, in metres.
    #[export]
    #[init(val = 160.0)]
    splash_far_m: f32,

    /// How much of the foam shows, 0 to 1.
    #[export]
    #[init(val = 0.9)]
    foam_strength: f32,

    /// The colour of the foam, the splash and the mist.
    #[export]
    #[init(val = Color::from_rgb(0.92, 0.90, 0.85))]
    foam_colour: Color,

    /// The width of a strand of falling water, in metres.
    #[export]
    #[init(val = 2.6)]
    strand_m: f32,

    /// How many patterns of the water pass a place each second.
    #[export]
    #[init(val = 0.42)]
    strand_rate: f32,

    /// How much light comes through the sheet from behind, 0 to 1.
    #[export]
    #[init(val = 0.45)]
    through_light: f32,

    /// How uneven the water is across the lip, 0 to 1.
    #[export]
    #[init(val = FallParams::default().uneven)]
    uneven: f32,

    /// How far the foam of a landing goes down the pool, in metres for
    /// each square root of a metre of drop.
    #[export]
    #[init(val = FallParams::default().foam_reach)]
    foam_reach: f32,

    /// The most mist cards of one fall.
    #[export]
    #[init(val = FallParams::default().mist_max as i32)]
    mist_max: i32,

    /// The most splash particles of one fall.
    #[export]
    #[init(val = FallParams::default().splash_max as i32)]
    splash_max: i32,

    /// A tile whose middle is farther than this has a simple sheet of long
    /// pieces. 0 turns it off.
    #[export]
    #[init(val = 300.0)]
    far_from_m: f32,

    sheet_material: Option<Gd<ShaderMaterial>>,
    effects_material: Option<Gd<ShaderMaterial>>,
    sun: Option<Gd<DirectionalLight3D>>,
    tiles: Vec<Piece>,
    falls: usize,
    build_ms: f32,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfWaterfalls {
    fn ready(&mut self) {
        self.base_mut().add_to_group(WATERFALLS_GROUP);
        for arg in Os::singleton().get_cmdline_user_args().as_slice() {
            match arg.to_string().as_str() {
                "--bf-waterfalls=off" => {
                    self.show_falls = false;
                    godot_print!("BfWaterfalls: the falls are off (--bf-waterfalls=off).");
                }
                "--bf-waterfalls-mist=off" => {
                    self.mist = false;
                    godot_print!("BfWaterfalls: no mist (--bf-waterfalls-mist=off).");
                }
                "--bf-waterfalls-splash=off" => {
                    self.splash = false;
                    godot_print!("BfWaterfalls: no splash (--bf-waterfalls-splash=off).");
                }
                _ => {}
            }
        }
        let tree = self.base().get_tree();
        if let Some(mut terrain) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            let on_zone = self.base().callable("on_zone_changed");
            terrain.connect("zone_changed", &on_zone);
        }
    }

    fn process(&mut self, _delta: f64) {
        let shown = self.show_falls;
        if self.base().is_visible() != shown {
            self.base_mut().set_visible(shown);
        }
        if shown && !self.tiles.is_empty() {
            self.apply_look();
        }
    }
}

#[godot_api]
impl BfWaterfalls {
    /// Makes the meshes of the new zone.
    #[func]
    fn on_zone_changed(&mut self) {
        self.rebuild();
    }

    /// Makes the meshes again.
    #[func]
    pub fn rebuild(&mut self) {
        for mut piece in self.tiles.drain(..) {
            piece.node.queue_free();
        }
        let start = Instant::now();
        let params = FallParams {
            uneven: self.uneven.clamp(0.0, 1.0),
            foam_reach: self.foam_reach.max(0.0),
            mist_max: self.mist_max.clamp(0, 64) as usize,
            splash_max: self.splash_max.clamp(0, 256) as usize,
            ..FallParams::default()
        };
        let meshes = {
            let Some(terrain) = self.terrain() else {
                return;
            };
            let terrain = terrain.bind();
            let Some(zone) = terrain.zone() else {
                return;
            };
            let far = if self.far_from_m > 0.0 {
                build_falls(&zone.water, &zone.heights, &params.far())
            } else {
                Vec::new()
            };
            (build_falls(&zone.water, &zone.heights, &params), far)
        };
        let (meshes, far) = meshes;
        let (curtain, effects) = self.materials();
        self.falls = meshes.iter().map(|t| t.falls).sum();
        let (splash, mist) = meshes
            .iter()
            .fold((0, 0), |n, t| (n.0 + t.splash, n.1 + t.mist));
        let far: std::collections::BTreeMap<(i32, i32), Surface> =
            far.into_iter().map(|t| (t.tile, t.curtain)).collect();
        for t in &meshes {
            let name = format!("{}_{}", t.tile.0, t.tile.1);
            let simple = far.get(&t.tile).filter(|c| !c.indices.is_empty());
            let from = if simple.is_some() {
                self.far_from_m
            } else {
                0.0
            };
            self.add_piece(
                &format!("Falls_{name}"),
                &t.curtain,
                &curtain,
                t.curtain_aabb,
                [0.0, from],
            );
            if let Some(simple) = simple {
                // The same box, so both have the same distance.
                self.add_piece(
                    &format!("Far_{name}"),
                    simple,
                    &curtain,
                    t.curtain_aabb,
                    [from, 0.0],
                );
            }
            self.add_piece(
                &format!("Spray_{name}"),
                &t.effects,
                &effects,
                t.aabb,
                [0.0; 2],
            );
        }
        self.build_ms = start.elapsed().as_secs_f32() * 1000.0;
        godot_print!(
            "BfWaterfalls: {} falls, {} meshes, {} triangles, {} splash, {} mist, {:.0} ms",
            self.falls,
            self.tiles.len(),
            self.tiles.iter().map(|t| t.triangles).sum::<usize>(),
            splash,
            mist,
            self.build_ms
        );
    }

    /// Tells if the falls show.
    #[func]
    pub fn is_falls_shown(&self) -> bool {
        self.show_falls
    }

    /// Shows or hides the falls (the look tour, `--hide Waterfalls`).
    #[func]
    pub fn set_falls_shown(&mut self, on: bool) {
        self.show_falls = on;
    }

    /// Gives the number of draw calls of the falls that the current
    /// camera can see: the sheet and the spray of each tile in the view.
    #[func]
    pub fn drawn_meshes(&self) -> i32 {
        if !self.show_falls || !self.base().is_inside_tree() {
            return 0;
        }
        let Some(camera) = self.base().get_viewport().and_then(|v| v.get_camera_3d()) else {
            return 0;
        };
        let eye = camera.get_global_position();
        self.tiles
            .iter()
            .filter(|t| {
                let mid = [0, 1, 2].map(|k| (t.aabb.0[k] + t.aabb.1[k]) * 0.5);
                let d = eye.distance_to(Vector3::new(mid[0], mid[1], mid[2]));
                let end = t.node.get_visibility_range_end();
                d >= t.node.get_visibility_range_begin()
                    && (end <= 0.0 || d < end)
                    && aabb_in_view(&camera, t.aabb)
            })
            .count() as i32
    }

    /// Gives the overlay line: falls, meshes, triangles and the build time.
    #[func]
    pub fn debug_text(&self) -> GString {
        if !self.show_falls {
            return GString::from("off");
        }
        GString::from(&format!(
            "{} falls, {} meshes ({} draws in view), {} triangles, built in {:.0} ms",
            self.falls,
            self.tiles.len(),
            self.drawn_meshes(),
            self.tiles.iter().map(|t| t.triangles).sum::<usize>(),
            self.build_ms
        ))
    }
}

impl BfWaterfalls {
    /// Adds the node of one surface. It shows from `range[0]` to `range[1]`
    /// metres from the middle of its box (0: no end).
    fn add_piece(
        &mut self,
        name: &str,
        surface: &Surface,
        material: &Gd<ShaderMaterial>,
        aabb: ([f32; 3], [f32; 3]),
        range: [f32; 2],
    ) {
        if surface.indices.is_empty() {
            return;
        }
        let mut node = MeshInstance3D::new_alloc();
        node.set_name(name);
        let mut mesh = ArrayMesh::new_gd();
        add_surface(&mut mesh, surface, material);
        node.set_mesh(&mesh);
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        node.set_visibility_range_begin(range[0]);
        node.set_visibility_range_end(range[1]);
        let (lo, hi) = aabb;
        node.set_custom_aabb(Aabb::new(
            Vector3::new(lo[0], lo[1], lo[2]),
            Vector3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]),
        ));
        self.base_mut().add_child(&node);
        self.tiles.push(Piece {
            node,
            aabb,
            triangles: surface.indices.len() / 3,
        });
    }

    fn terrain(&self) -> Option<Gd<BfTerrain>> {
        if !self.base().is_inside_tree() {
            return None;
        }
        self.base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)?
            .try_cast::<BfTerrain>()
            .ok()
    }

    /// Gives the two materials: the curtain and the effects. They are
    /// made one time.
    fn materials(&mut self) -> (Gd<ShaderMaterial>, Gd<ShaderMaterial>) {
        if let (Some(c), Some(e)) = (&self.sheet_material, &self.effects_material) {
            return (c.clone(), e.clone());
        }
        let noise = noise_texture();
        let make = |define: &str, priority: i32| {
            let mut shader = Shader::new_gd();
            shader.set_code(&FALL_SHADER.replace("/*DEFINES*/", define));
            let mut material = ShaderMaterial::new_gd();
            material.set_shader(&shader);
            // The river draws first, then the sheet, the smoke wall and the
            // effects.
            material.set_render_priority(priority);
            if let Some(noise) = &noise {
                material.set_shader_parameter(
                    "noise",
                    &noise.clone().upcast::<Texture2D>().to_variant(),
                );
            }
            material
        };
        let curtain = make("#define SHEET\n", 1);
        let effects = make("#define EFFECTS\n", crate::smoke_edge::AIR_DRAW_ORDER);
        self.sheet_material = Some(curtain.clone());
        self.effects_material = Some(effects.clone());
        (curtain, effects)
    }

    /// Gives the direction to the sun, its light and the ambient light, as
    /// `BfWater` gives them to the river.
    fn light_values(&mut self) -> (Vector3, Vector3, Vector3) {
        if self.sun.is_none() && self.base().is_inside_tree() {
            self.sun = self
                .base()
                .get_tree()
                .get_first_node_in_group(ATMOSPHERE_GROUP)
                .and_then(|a| {
                    a.get_children()
                        .iter_shared()
                        .find_map(|c| c.try_cast::<DirectionalLight3D>().ok())
                });
        }
        let env = self
            .base()
            .get_viewport()
            .and_then(|v| v.get_world_3d())
            .and_then(|w| w.get_environment());
        let ambient = match env {
            Some(env) => {
                let c = env.get_ambient_light_color();
                Vector3::new(c.r, c.g, c.b) * env.get_ambient_light_energy()
            }
            None => Vector3::splat(0.5),
        };
        match &self.sun {
            Some(sun) if sun.is_instance_valid() => {
                let c = sun.get_color();
                let e = sun.get_param(LightParam::ENERGY);
                (
                    sun.get_global_transform().basis * Vector3::BACK,
                    Vector3::new(c.r, c.g, c.b) * e,
                    ambient,
                )
            }
            _ => (Vector3::UP, Vector3::ONE, ambient),
        }
    }

    /// Gives the exported look values to the materials. A change in the
    /// Remote Inspector shows at once.
    fn apply_look(&mut self) {
        let (mut curtain, mut effects) = self.materials();
        let (sun_dir, sun_light, ambient) = self.light_values();
        let values: [(&str, Variant); 13] = [
            ("sun_dir", sun_dir.to_variant()),
            ("sun_light", sun_light.to_variant()),
            ("ambient_light", ambient.to_variant()),
            ("foam_colour", self.foam_colour.to_variant()),
            ("foam_strength", self.foam_strength.to_variant()),
            ("strand_m", self.strand_m.max(0.1).to_variant()),
            ("strand_rate", self.strand_rate.to_variant()),
            ("through_light", self.through_light.to_variant()),
            ("mist_far_m", self.mist_far_m.max(1.0).to_variant()),
            ("mist_alpha", self.mist_alpha.to_variant()),
            ("splash_far_m", self.splash_far_m.max(1.0).to_variant()),
            ("mist_on", f32::from(u8::from(self.mist)).to_variant()),
            ("splash_on", f32::from(u8::from(self.splash)).to_variant()),
        ];
        for (name, value) in values {
            for material in [&mut curtain, &mut effects] {
                // A material ignores a value that its shader does not have.
                if material.get_shader_parameter(name) != value {
                    material.set_shader_parameter(name, &value);
                }
            }
        }
    }
}

/// Tells if a box is in the view of a camera and nearer than its far
/// plane.
fn aabb_in_view(camera: &Gd<Camera3D>, aabb: ([f32; 3], [f32; 3])) -> bool {
    let (lo, hi) = aabb;
    let planes = camera.get_frustum();
    for plane in planes.iter_shared() {
        let n = plane.normal;
        let p = Vector3::new(
            if n.x < 0.0 { hi[0] } else { lo[0] },
            if n.y < 0.0 { hi[1] } else { lo[1] },
            if n.z < 0.0 { hi[2] } else { lo[2] },
        );
        if n.dot(p) - plane.d > 0.0 {
            return false;
        }
    }
    true
}

/// Adds one surface to a mesh, if it has triangles.
fn add_surface(mesh: &mut Gd<ArrayMesh>, s: &Surface, material: &Gd<ShaderMaterial>) {
    if s.indices.is_empty() {
        return;
    }
    let positions: PackedVector3Array = s
        .positions
        .iter()
        .map(|p| Vector3::new(p[0], p[1], p[2]))
        .collect();
    let normals: PackedVector3Array = s
        .normals
        .iter()
        .map(|n| Vector3::new(n[0], n[1], n[2]))
        .collect();
    let colours: PackedColorArray = s
        .colours
        .iter()
        .map(|c| Color::from_rgba(c[0], c[1], c[2], c[3]))
        .collect();
    let uvs: PackedVector2Array = s.uvs.iter().map(|u| Vector2::new(u[0], u[1])).collect();
    let uvs2: PackedVector2Array = s.uvs2.iter().map(|u| Vector2::new(u[0], u[1])).collect();
    let indices = PackedInt32Array::from(s.indices.as_slice());
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
    arrays.set(ArrayType::TEX_UV2.ord() as usize, &uvs2.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let surface = mesh.get_surface_count();
    if s.custom.is_empty() {
        mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    } else {
        let custom: PackedFloat32Array = s.custom.iter().flatten().copied().collect();
        arrays.set(ArrayType::CUSTOM0.ord() as usize, &custom.to_variant());
        let four_floats =
            (ArrayCustomFormat::RGBA_FLOAT.ord() as u64) << ArrayFormat::CUSTOM0_SHIFT.ord();
        mesh.add_surface_from_arrays_ex(PrimitiveType::TRIANGLES, &arrays)
            .flags(ArrayFormat::from_ord(four_floats))
            .done();
    }
    mesh.surface_set_material(surface, &material.clone().upcast::<Material>());
}

/// Makes the noise texture (`waterfall_mesh::fall_noise`, RGBA).
fn noise_texture() -> Option<Gd<ImageTexture>> {
    let n = NOISE_SIZE;
    let bytes = PackedByteArray::from(fall_noise(n).as_slice());
    let mut image = Image::create_from_data(n as i32, n as i32, false, Format::RGBA8, &bytes)?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

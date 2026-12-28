//! `BfCaveWater` shows the water in the caves (cave water pass,
//! 2026-12-20): the pools, the streams and the falls that
//! `bf_worldgen::cave_water` makes for each zone. It is one mesh for each
//! cave system, with one material (`cave_water.gdshader`). The light and
//! the haze come from the cave material of `BfCaves` each frame, so the
//! water sits in the same dim light as the rock.
//!
//! `--bf-cave-water=off` hides it for one process (the "before" pictures).

use crate::caves::{BfCaves, CAVES_GROUP};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use bf_worldgen::cave_water::CaveWaterMesh;
use bf_worldgen::groves::Grove;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{
    ArrayMesh, INode3D, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Os, Shader, ShaderMaterial,
    Texture2D,
};
use godot::prelude::*;
use std::time::Instant;

const CAVE_WATER_SHADER: &str = include_str!("cave_water.gdshader");

/// The fungus makes its own light, and the haze of the cave takes it with the
/// distance. A slow wave of light goes over the grove.
const FUNGUS_SHADER: &str = r"
shader_type spatial;
render_mode unshaded, fog_disabled, shadows_disabled, world_vertex_coords;
uniform vec3 cave_fog_colour = vec3(0.016, 0.013, 0.011);
uniform float haze_start_m = 18.0;
uniform float haze_end_m = 130.0;
uniform float haze_on = 1.0;
varying float wave;
//PUSH
void vertex() {
	vec3 at = MODEL_MATRIX[3].xyz;
	VERTEX = push_aside(VERTEX, max(VERTEX.y - at.y, 0.0));
	wave = 0.85 + 0.15 * sin(TIME * 0.7 + at.x * 0.35 + at.z * 0.5);
}
void fragment() {
	float h = clamp((length(VERTEX) - haze_start_m) / max(haze_end_m - haze_start_m, 1.0), 0.0, 1.0);
	float fog = h * h * (3.0 - 2.0 * h) * haze_on;
	// The edge that turns away is a little darker: the shape shows.
	float face = 0.55 + 0.45 * abs(dot(normalize(NORMAL), normalize(VIEW)));
	ALBEDO = mix(COLOR.rgb * wave * face, cave_fog_colour, fog);
}
";
/// The haze that the fungus takes from the cave material.
const FUNGUS_SHARED: [&str; 4] = ["cave_fog_colour", "haze_start_m", "haze_end_m", "haze_on"];
/// A grove shows to this distance, in metres.
const FUNGUS_FAR_M: f32 = 150.0;

/// The values that the water takes from the cave material.
const SHARED: [&str; 13] = [
    "cave_ambient",
    "cave_light",
    "near_light_m",
    "near_light_gain",
    "sky_light",
    "sky_light_strength",
    "cave_fog_colour",
    "haze_start_m",
    "haze_end_m",
    "haze_on",
    "camera_in_cave",
    "smog_fog_colour",
    "smog_fog_density",
];

/// The water in the caves.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfCaveWater {
    /// Show the water in the caves.
    #[export]
    #[init(val = true)]
    show_water: bool,
    /// A mesh is drawn only within this distance of the camera (metres
    /// from the edge of its box).
    #[export]
    #[init(val = 420.0)]
    draw_distance_m: f32,
    material: Option<Gd<ShaderMaterial>>,
    /// The meshes, and if the water of each sees the sky.
    nodes: Vec<(Gd<MeshInstance3D>, bool)>,
    /// The camera is near the caves: the water with no sky over it shows too.
    #[init(val = true)]
    deep_shown: bool,
    fungus: Option<Gd<ShaderMaterial>>,
    groves: Vec<Gd<MultiMeshInstance3D>>,
    caves: Option<Gd<BfCaves>>,
    /// The time to make the meshes of the zone, in milliseconds.
    build_ms: f32,
    triangles: usize,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfCaveWater {
    fn ready(&mut self) {
        for arg in Os::singleton().get_cmdline_user_args().as_slice() {
            if *arg == "--bf-cave-water=off" {
                self.show_water = false;
                godot_print!("BfCaveWater: the cave water is off (--bf-cave-water=off).");
            }
        }
        let tree = self.base().get_tree();
        if let Some(mut terrain) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            let on_zone = self.base().callable("on_zone_changed");
            terrain.connect("zone_changed", &on_zone);
        }
    }

    fn process(&mut self, _delta: f64) {
        let shown = self.show_water && self.caves_on();
        if self.base().is_visible() != shown {
            self.base_mut().set_visible(shown);
        }
        if shown {
            self.copy_light();
            self.hide_the_deep();
        }
    }
}

#[godot_api]
impl BfCaveWater {
    /// Called when the terrain shows a new zone: new meshes.
    #[func]
    fn on_zone_changed(&mut self) {
        for (mut n, _) in self.nodes.drain(..) {
            n.queue_free();
        }
        for mut n in self.groves.drain(..) {
            n.queue_free();
        }
        self.triangles = 0;
        let Some(world) = self
            .base()
            .get_tree()
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|t| t.try_cast::<BfTerrain>().ok())
            .and_then(|t| t.bind().cave_world().cloned())
        else {
            return;
        };
        let start = Instant::now();
        let meshes = world.water.meshes(&world.caves, &world.ground);
        let material = self.material();
        self.deep_shown = true;
        for (i, m) in meshes.iter().enumerate() {
            let mut node = MeshInstance3D::new_alloc();
            node.set_name(&format!("CaveWater{}_{i}", m.system));
            node.set_mesh(&make_mesh(m));
            node.set_material_override(&material);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visibility_range_end(self.draw_distance_m.max(10.0) + m.radius);
            self.triangles += m.indices.len() / 3;
            self.base_mut().add_child(&node);
            self.nodes.push((node, m.in_day));
        }
        for grove in &world.water.groves {
            self.grow(grove);
        }
        self.build_ms = start.elapsed().as_secs_f32() * 1000.0;
        godot_print!(
            "BfCaveWater: {}; {} meshes, {} triangles, {:.1} ms",
            world.water.summary(),
            meshes.len(),
            self.triangles,
            self.build_ms
        );
    }

    /// Turns the water in the caves on or off.
    #[func]
    pub fn set_cave_water_on(&mut self, on: bool) {
        self.show_water = on;
    }

    /// Gives true if the water in the caves shows.
    #[func]
    pub fn is_cave_water_on(&self) -> bool {
        self.show_water
    }
}

impl BfCaveWater {
    fn caves_node(&mut self) -> Option<Gd<BfCaves>> {
        if self.caves.is_none() && self.base().is_inside_tree() {
            self.caves = self
                .base()
                .get_tree()
                .get_first_node_in_group(CAVES_GROUP)
                .and_then(|n| n.try_cast::<BfCaves>().ok());
        }
        self.caves.clone()
    }

    fn caves_on(&mut self) -> bool {
        self.caves_node()
            .is_some_and(|c| c.bind().is_caves_enabled())
    }

    /// Far from the caves their walls are not drawn, and so neither is the
    /// water in the dark.
    fn hide_the_deep(&mut self) {
        let show = self.caves_node().is_some_and(|c| c.bind().shows_inside());
        if show == self.deep_shown {
            return;
        }
        self.deep_shown = show;
        for (node, _) in self.nodes.iter_mut().filter(|n| !n.1) {
            node.set_visible(show);
        }
    }

    /// Copies the light and the haze of the cave rock.
    fn copy_light(&mut self) {
        let Some(mut caves) = self.caves_node() else {
            return;
        };
        let cave = caves.bind_mut().cave_material();
        let tree = self.base().get_tree();
        let bear = tree.get_first_node_in_group(crate::bear::BEAR_GROUP);
        let at = bear.and_then(|n| n.try_cast::<Node3D>().ok());
        let at = at.map(|b| b.get_global_position());
        let mut water = self.material();
        for name in SHARED {
            water.set_shader_parameter(name, &cave.get_shader_parameter(name));
        }
        if let Some(fungus) = &mut self.fungus {
            for name in FUNGUS_SHARED {
                fungus.set_shader_parameter(name, &cave.get_shader_parameter(name));
            }
            if let Some(at) = at {
                fungus.set_shader_parameter("bear_at", &at.to_variant());
            }
        }
    }

    /// Puts the glowing fungus of one chamber in the scene.
    fn grow(&mut self, grove: &Grove) {
        let material = self.fungus.get_or_insert_with(|| {
            let mut shader = Shader::new_gd();
            shader.set_code(&FUNGUS_SHADER.replace("//PUSH", crate::scatter::PUSH_ASIDE));
            let mut material = ShaderMaterial::new_gd();
            material.set_shader(&shader);
            material
        });
        let material = material.clone();
        for (kind, plant) in (0u8..).zip(&grove.kinds) {
            let mesh = crate::scatter::plain_mesh(&bf_worldgen::plants::plant_mesh(plant));
            let mine: Vec<_> = grove.fungi.iter().filter(|f| f.kind == kind).collect();
            let mut all = MultiMesh::new_gd();
            all.set_transform_format(TransformFormat::TRANSFORM_3D);
            all.set_mesh(&mesh);
            all.set_instance_count(mine.len() as i32);
            for (i, f) in (0..).zip(&mine) {
                let [x, y, z] = [0, 1, 2].map(|k| f.at[k] - grove.at[k]);
                let basis =
                    Basis::from_axis_angle(Vector3::UP, f.yaw).scaled(Vector3::ONE * f.size);
                all.set_instance_transform(i, Transform3D::new(basis, Vector3::new(x, y, z)));
            }
            let mut node = MultiMeshInstance3D::new_alloc();
            node.set_name("Fungus");
            node.set_multimesh(&all);
            node.set_material_override(&material);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visibility_range_end(FUNGUS_FAR_M);
            node.set_position(Vector3::new(grove.at[0], grove.at[1], grove.at[2]));
            self.base_mut().add_child(&node);
            self.groves.push(node);
        }
    }

    fn material(&mut self) -> Gd<ShaderMaterial> {
        if let Some(m) = &self.material {
            return m.clone();
        }
        let mut shader = Shader::new_gd();
        shader.set_code(CAVE_WATER_SHADER);
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        if let Some(ripples) = crate::water::ripple_texture() {
            material.set_shader_parameter("ripples", &ripples.upcast::<Texture2D>().to_variant());
        }
        self.material = Some(material.clone());
        material
    }
}

/// Makes the Godot mesh of the water of one cave system.
fn make_mesh(m: &CaveWaterMesh) -> Gd<ArrayMesh> {
    let v3 = |p: &[f32; 3]| Vector3::new(p[0], p[1], p[2]);
    let positions: PackedVector3Array = m.positions.iter().map(v3).collect();
    let normals: PackedVector3Array = m.normals.iter().map(v3).collect();
    let colours: PackedColorArray = m
        .colours
        .iter()
        .map(|c| Color::from_rgba(c[0], c[1], c[2], c[3]))
        .collect();
    let uvs: PackedVector2Array = m.uv.iter().map(|u| Vector2::new(u[0], u[1])).collect();
    let uv2s: PackedVector2Array = m.uv2.iter().map(|u| Vector2::new(u[0], u[1])).collect();
    let indices: Vec<i32> = m.indices.iter().map(|i| *i as i32).collect();
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
    arrays.set(ArrayType::TEX_UV2.ord() as usize, &uv2s.to_variant());
    arrays.set(
        ArrayType::INDEX.ord() as usize,
        &PackedInt32Array::from(indices.as_slice()).to_variant(),
    );
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

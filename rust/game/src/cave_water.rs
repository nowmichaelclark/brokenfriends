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
use bf_worldgen::cave_water::{CaveWaterMesh, CAVE_CLARITY_SCALE};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, INode3D, MeshInstance3D, Os, Shader, ShaderMaterial, Texture2D};
use godot::prelude::*;
use std::time::Instant;

const CAVE_WATER_SHADER: &str = include_str!("cave_water.gdshader");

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
    nodes: Vec<Gd<MeshInstance3D>>,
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
        }
    }
}

#[godot_api]
impl BfCaveWater {
    /// Called when the terrain shows a new zone: new meshes.
    #[func]
    fn on_zone_changed(&mut self) {
        for mut n in self.nodes.drain(..) {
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
        let meshes = world.water.meshes();
        let material = self.material();
        for m in &meshes {
            let mut node = MeshInstance3D::new_alloc();
            node.set_name(&format!("CaveWater{}", m.system));
            node.set_mesh(&make_mesh(m));
            node.set_material_override(&material);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visibility_range_end(self.draw_distance_m.max(10.0) + m.radius);
            self.triangles += m.indices.len() / 3;
            self.base_mut().add_child(&node);
            self.nodes.push(node);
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

    /// Copies the light and the haze of the cave rock.
    fn copy_light(&mut self) {
        let Some(mut caves) = self.caves_node() else {
            return;
        };
        let cave = caves.bind_mut().cave_material();
        let mut water = self.material();
        for name in SHARED {
            water.set_shader_parameter(name, &cave.get_shader_parameter(name));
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
        material.set_shader_parameter("clarity_scale", &CAVE_CLARITY_SCALE.to_variant());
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

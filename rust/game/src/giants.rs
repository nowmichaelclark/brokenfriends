//! `BfGiants`: the giant crystals and mineral structures that the bear climbs
//! (`bf_worldgen::giants`).
//!
//! The places and the solids come with the rock forms of the zone
//! (`Rocks::giants`). Each giant is one mesh with flat faces, some hundred to
//! some thousand triangles, so it needs no second mesh for far away. The body
//! is a `ConvexPolygonShape3D` for each of its solids: what the bear sees is
//! what it stands on. A body is there while the bear is near.

use crate::bear::{BEAR_GROUP, GRIP_META, SOFT_META};
use crate::rocks::detail_texture;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use crate::view_distance::{
    ranged_end, VIEW_DISTANCE_GROUP, VIEW_MARGIN_META, VIEW_MAX_META, VIEW_RANGED_GROUP,
};
use bf_worldgen::giants::solid::GiantMesh;
use bf_worldgen::giants::{Giant, Kind};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, CollisionShape3D, ConvexPolygonShape3D, INode3D, ImageTexture, Material,
    MeshInstance3D, Node3D, Shader, ShaderMaterial, StaticBody3D,
};
use godot::prelude::*;

const GIANT_SHADER: &str = include_str!("giant.gdshader");

/// The group that holds the `BfGiants` node.
pub const GIANTS_GROUP: &str = "bf_giants";

/// The time between two looks for bodies, in seconds.
const BODY_SECONDS: f64 = 0.25;

/// How far away the crystals of a hall in a cave show, in metres.
const HALL_VIEW_M: f32 = 110.0;

/// The nodes of one giant.
struct Placed {
    mesh: Gd<MeshInstance3D>,
    body: Option<Gd<StaticBody3D>>,
    /// The corners of each solid. A solid is convex, so it pushes the bear out
    /// from any side. (With the triangles as one shape the bear slipped into a
    /// column through the seam between two.)
    solids: Vec<PackedVector3Array>,
    centre: [f32; 2],
    reach: f32,
}

/// The giant crystals of the zone.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfGiants {
    /// Turns the giants on or off (from the next zone on).
    #[export]
    #[init(val = true)]
    enabled: bool,

    /// A giant gets its body when the bear is this near to its edge, in
    /// metres.
    #[export]
    #[init(val = 60.0)]
    collision_range_m: f32,

    /// The grip of the faces for the bear (1 is full grip).
    #[export]
    #[init(val = 0.9)]
    grip: f32,

    /// The width of the light line at the edges, in metres.
    #[export]
    #[init(val = 0.11)]
    edge_m: f32,

    terrain: Option<Gd<BfTerrain>>,
    placed: Vec<Placed>,
    shader: Option<Gd<Shader>>,
    detail: Option<Gd<ImageTexture>>,
    since_bodies: f64,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfGiants {
    fn ready(&mut self) {
        self.base_mut().add_to_group(GIANTS_GROUP);
        let mut shader = Shader::new_gd();
        crate::caves::register_cave_sky_global();
        shader.set_code(GIANT_SHADER);
        self.shader = Some(shader);
        self.detail = detail_texture();
        let tree = self.base().get_tree();
        if let Some(mut node) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            let on_zone = self.base().callable("on_zone_changed");
            node.connect("zone_changed", &on_zone);
            self.terrain = node.try_cast::<BfTerrain>().ok();
        }
    }

    fn physics_process(&mut self, delta: f64) {
        self.since_bodies += delta;
        if self.since_bodies >= BODY_SECONDS {
            self.since_bodies = 0.0;
            self.update_bodies();
        }
    }
}

#[godot_api]
impl BfGiants {
    /// Called when the terrain shows a new zone.
    #[func]
    fn on_zone_changed(&mut self) {
        for p in self.placed.drain(..) {
            p.mesh.free();
            if let Some(b) = p.body {
                b.free();
            }
        }
        if !self.enabled {
            return;
        }
        let Some(terrain) = self.terrain.clone() else {
            return;
        };
        let (rocks, sun) = {
            let t = terrain.bind();
            (t.rocks().cloned(), t.sun_texture().cloned())
        };
        let Some(rocks) = rocks else {
            return;
        };
        let view = self.view_distance();
        // One material for each kind and its clearness.
        let mut materials: Vec<(Kind, f32, bool, Gd<ShaderMaterial>)> = Vec::new();
        for (i, g) in rocks.giants.list.iter().enumerate() {
            let known = materials
                .iter()
                .find(|m| m.0 == g.kind && m.1 == g.clear && m.2 == g.cave)
                .map(|m| m.3.clone());
            let material = known.unwrap_or_else(|| {
                let m = self.material(g, &sun);
                materials.push((g.kind, g.clear, g.cave, m.clone()));
                m
            });
            self.add_giant(i, g, &material, view);
        }
        self.since_bodies = BODY_SECONDS;
        self.update_bodies();
    }
}

impl BfGiants {
    fn material(&self, g: &Giant, sun: &Option<(Gd<ImageTexture>, f32)>) -> Gd<ShaderMaterial> {
        let mut m = ShaderMaterial::new_gd();
        if let Some(s) = &self.shader {
            m.set_shader(s);
        }
        if let Some(t) = &self.detail {
            m.set_shader_parameter("detail", &t.to_variant());
        }
        if let Some((map, side_m)) = sun {
            m.set_shader_parameter("sun_map", &map.to_variant());
            m.set_shader_parameter("sun_map_m", &side_m.to_variant());
        }
        let (bands, fibres) = match g.kind {
            Kind::Quartz => (1.0f32, 0.0f32),
            Kind::Beams => (0.0, 1.0),
            Kind::Slabs => (0.5, 0.3),
            Kind::Columns => (0.55, 0.0),
            Kind::Tufa => (0.8, 0.0),
            Kind::Boxwork => (0.3, 0.6),
            Kind::Cubes => (0.25, 0.0),
            Kind::Veins => (0.35, 0.0),
            Kind::Rose => (0.0, 0.0),
        };
        m.set_shader_parameter("clear_part", &g.clear.to_variant());
        m.set_shader_parameter("bands", &bands.to_variant());
        m.set_shader_parameter("fibres", &fibres.to_variant());
        let rings = f32::from(u8::from(g.kind == Kind::Cubes));
        m.set_shader_parameter("rings", &rings.to_variant());
        let stain = f32::from(u8::from(g.kind == Kind::Veins));
        m.set_shader_parameter("stain", &stain.to_variant());
        m.set_shader_parameter("cave", &f32::from(u8::from(g.cave)).to_variant());
        m.set_shader_parameter("edge_m", &self.edge_m.to_variant());
        m
    }

    fn view_distance(&self) -> f32 {
        self.base()
            .get_tree()
            .get_first_node_in_group(VIEW_DISTANCE_GROUP)
            .map_or(767.0, |mut n| n.call("view_distance_m", &[]).to::<f32>())
    }

    fn add_giant(&mut self, i: usize, g: &Giant, material: &Gd<ShaderMaterial>, view: f32) {
        let data = g.mesh();
        let mut node = MeshInstance3D::new_alloc();
        node.set_name(&format!("Giant_{}_{i}", g.kind.name()));
        node.set_mesh(&make_mesh(&data, material));
        node.set_cast_shadows_setting(if g.cave {
            ShadowCastingSetting::OFF
        } else {
            ShadowCastingSetting::ON
        });
        node.add_to_group(VIEW_RANGED_GROUP);
        // The rock hides a hall from far away.
        let max_m = if g.cave { HALL_VIEW_M } else { 0.0 };
        node.set_meta(VIEW_MAX_META, &max_m.to_variant());
        node.set_meta(VIEW_MARGIN_META, &g.reach_m.to_variant());
        node.set_visibility_range_end(ranged_end(view, max_m, g.reach_m));
        self.base_mut().add_child(&node);
        self.placed.push(Placed {
            mesh: node,
            body: None,
            solids: g
                .solids
                .iter()
                .map(|s| {
                    s.rings
                        .iter()
                        .flatten()
                        .chain(&s.apex)
                        .map(|p| Vector3::new(p[0], p[1], p[2]))
                        .collect()
                })
                .collect(),
            centre: [g.origin[0], g.origin[2]],
            reach: g.reach_m,
        });
    }

    /// Makes the bodies near the bear now (a test that moves the bear).
    pub fn bodies_now(&mut self) {
        self.update_bodies();
    }

    /// Gives a body to each giant near the bear and frees the far ones.
    fn update_bodies(&mut self) {
        if self.placed.is_empty() || !self.base().is_inside_tree() {
            return;
        }
        let tree = self.base().get_tree();
        let Some(bear) = tree
            .get_first_node_in_group(BEAR_GROUP)
            .and_then(|n| n.try_cast::<Node3D>().ok())
        else {
            return;
        };
        let at = bear.get_global_position();
        let range = self.collision_range_m.max(1.0);
        for i in 0..self.placed.len() {
            let p = &self.placed[i];
            let d = ((p.centre[0] - at.x).powi(2) + (p.centre[1] - at.z).powi(2)).sqrt() - p.reach;
            if d < range && p.body.is_none() {
                let mut body = StaticBody3D::new_alloc();
                body.set_name(&format!("GiantBody{i}"));
                body.set_meta(GRIP_META, &self.grip.to_variant());
                body.set_meta(SOFT_META, &0.0f32.to_variant());
                for points in &p.solids {
                    let mut shape = ConvexPolygonShape3D::new_gd();
                    shape.set_points(points);
                    let mut collision = CollisionShape3D::new_alloc();
                    collision.set_shape(&shape);
                    body.add_child(&collision);
                }
                self.base_mut().add_child(&body);
                self.placed[i].body = Some(body);
            } else if d > range * 1.3 {
                if let Some(b) = self.placed[i].body.take() {
                    b.free();
                }
            }
        }
    }
}

fn make_mesh(data: &GiantMesh, material: &Gd<ShaderMaterial>) -> Gd<ArrayMesh> {
    let v3 = |list: &[[f32; 3]]| -> PackedVector3Array {
        list.iter()
            .map(|p| Vector3::new(p[0], p[1], p[2]))
            .collect()
    };
    let v2 = |list: &[[f32; 2]]| -> PackedVector2Array {
        list.iter().map(|p| Vector2::new(p[0], p[1])).collect()
    };
    let colours: PackedColorArray = data
        .colours
        .iter()
        .map(|c| Color::from_rgb(c[0], c[1], c[2]))
        .collect();
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let mut set = |t: ArrayType, v: Variant| arrays.set(t.ord() as usize, &v);
    set(ArrayType::VERTEX, v3(&data.positions).to_variant());
    set(ArrayType::NORMAL, v3(&data.normals).to_variant());
    set(ArrayType::COLOR, colours.to_variant());
    set(ArrayType::TEX_UV, v2(&data.uv).to_variant());
    set(ArrayType::TEX_UV2, v2(&data.size).to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh.surface_set_material(0, &material.clone().upcast::<Material>());
    mesh
}

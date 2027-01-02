//! `BfRocks`: the big rock forms on the surface (arches, bridges,
//! hoodoos, spires, mesas, buttes, shelves, ledges, tors, balanced rocks
//! and boulder fields).
//!
//! The forms and their meshes come from `bf_worldgen::rocks`, a pure
//! function of the zone. This node is the thin part that talks to Godot:
//!
//! - **Build.** When the terrain shows a new zone, the node places the
//!   forms (a few milliseconds) and meshes them on the `rayon` threads.
//!   It adds the nodes of a few forms each frame. With `--fixed-fps` (the
//!   autoplay, the tests), it meshes all forms at once, so a run is the
//!   same on each computer (S-250).
//! - **Two meshes.** Each form has a near mesh, drawn up to `near_range_m`,
//!   and a far mesh with bigger voxels, drawn from there to the view
//!   distance (the smog). Both are in the group `bf_view_ranged`.
//! - **Collision.** A form near the bear (`collision_range_m` from its
//!   edge) gets a `StaticBody3D` with a `ConcavePolygonShape3D` of its
//!   near mesh, and the grip of rock. The follow camera sees it too.

use crate::bear::{BEAR_GROUP, GRIP_META, SOFT_META};
use crate::terrain::{grain_texture, BfTerrain, TERRAIN_GROUP};
use crate::view_distance::{
    ranged_end, VIEW_DISTANCE_GROUP, VIEW_MARGIN_META, VIEW_MAX_META, VIEW_RANGED_GROUP,
};
use bf_worldgen::heightmap::HeightMap;
use bf_worldgen::rocks::mesh::{far_mesh, near_mesh, Ground, RockMesh};
use bf_worldgen::rocks::portal::{self, Portal};
use bf_worldgen::rocks::strata::TABLE_N;
use bf_worldgen::rocks::{Form, RockStyle, Rocks};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, CollisionShape3D, ConcavePolygonShape3D, INode3D, Image, ImageTexture, Material,
    MeshInstance3D, Node3D, Shader, ShaderMaterial, StaticBody3D,
};
use godot::prelude::*;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ROCK_SHADER: &str = include_str!("rock.gdshader");
const OUTCROP_SHADER: &str = include_str!("outcrop.gdshader");

/// The side of the detail texture, in pixels.
const DETAIL_SIZE: i32 = 256;

/// The group that holds the `BfRocks` node.
pub const ROCKS_GROUP: &str = "bf_rocks";

/// The grip of a rock form (1 is full grip). The same as a scatter rock.
const ROCK_GRIP: f32 = 0.9;

/// The time between two looks for collision bodies, in seconds.
const BODY_SECONDS: f64 = 0.25;

/// The far mesh of the rock at a cave mouth has voxels this many times
/// bigger. Smaller than `FAR_VOXEL`: the brow must not lose its opening.
const PORTAL_FAR_VOXEL: f32 = 2.4;

/// The meshes of one form.
struct Built {
    index: usize,
    near: RockMesh,
    far: RockMesh,
}

/// The nodes of one form.
struct Placed {
    near: Option<Gd<MeshInstance3D>>,
    far: Option<Gd<MeshInstance3D>>,
    body: Option<Gd<StaticBody3D>>,
    /// The near mesh, for the collision shape.
    data: Arc<RockMesh>,
    centre: [f32; 2],
    reach: f32,
}

/// The rock forms of the zone. Dev menu or Inspector: `enabled`.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfRocks {
    /// Turns the rock forms on or off. Off frees all of them.
    #[export]
    #[init(val = true)]
    enabled: bool,

    /// The near mesh is drawn up to this distance, in metres; the far
    /// mesh from there.
    #[export]
    #[init(val = 220.0)]
    near_range_m: f32,

    /// The same for the bare rock on the slopes and round the cave mouths.
    #[export]
    #[init(val = 60.0)]
    outcrop_range_m: f32,

    /// An outcrop on a cliff shows up to this far, in metres. Past it, it is a few
    /// pixels on its own hill, in the haze.
    #[export]
    #[init(val = 330.0)]
    outcrop_far_m: f32,

    /// A form gets its collision body when the bear is this near to its
    /// edge, in metres.
    #[export]
    #[init(val = 45.0)]
    collision_range_m: f32,

    /// The rock forms cast shadows.
    #[export]
    #[init(val = true)]
    shadows: bool,

    /// A bare outcrop round each cave mouth (`bf_worldgen::rocks::lintel`).
    #[export]
    #[init(val = true)]
    mouth_rocks: bool,

    /// The number of forms that get their nodes in one frame.
    #[export]
    #[init(val = 3)]
    forms_per_frame: i32,

    /// How strong the fine grain of the rock is (0: none).
    #[export]
    #[init(val = 0.8)]
    detail_strength: f32,

    /// How uneven the edge between the rock and the sand is (0: smooth).
    #[export]
    #[init(val = 2.6)]
    edge_break: f32,

    terrain: Option<Gd<BfTerrain>>,
    rocks: Option<Rocks>,
    /// The rock around the cave mouths. Its forms have the numbers after
    /// the forms of `rocks`.
    portals: Vec<Portal>,
    placed: HashMap<usize, Placed>,
    receiver: Option<Receiver<Built>>,
    /// The mesh jobs that run on the worker threads now, and the flag that
    /// tells them to stop. The game waits for them when it quits: a job
    /// that still runs when Godot unloads the library crashes the process
    /// (2026-12-20: seed 42 bot run, as the caves had).
    running: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    /// The meshes that came from the threads and wait for their nodes.
    waiting: Vec<Built>,
    material: Option<Gd<ShaderMaterial>>,
    /// The look of the rock round the cave mouths: that of its hill.
    outcrop: Option<Gd<ShaderMaterial>>,
    since_bodies: f64,
    /// The zone number, so a late mesh of an old zone is dropped.
    generation: u32,
    fixed_fps: bool,
    triangles: usize,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfRocks {
    fn ready(&mut self) {
        self.base_mut().add_to_group(ROCKS_GROUP);
        self.fixed_fps = crate::autoplay::fixed_fps();
        let mut shader = Shader::new_gd();
        crate::caves::register_cave_sky_global();
        shader.set_code(ROCK_SHADER);
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        for (name, texture) in [("grain", grain_texture()), ("detail", detail_texture())] {
            if let Some(t) = texture {
                material.set_shader_parameter(name, &t.to_variant());
            }
        }
        self.material = Some(material);
        let mut shader = Shader::new_gd();
        crate::caves::register_cave_sky_global();
        shader.set_code(OUTCROP_SHADER);
        let mut outcrop = ShaderMaterial::new_gd();
        outcrop.set_shader(&shader);
        // Drawn before the ground, so the ground behind it costs nothing.
        outcrop.set_render_priority(-1);
        self.outcrop = Some(outcrop);
        let tree = self.base().get_tree();
        if let Some(node) = tree.get_first_node_in_group(TERRAIN_GROUP) {
            let mut node = node;
            let on_zone = self.base().callable("on_zone_changed");
            node.connect("zone_changed", &on_zone);
            self.terrain = node.try_cast::<BfTerrain>().ok();
        }
    }

    fn process(&mut self, _delta: f64) {
        if !self.enabled {
            if !self.placed.is_empty() || self.rocks.is_some() {
                self.clear();
            }
            return;
        }
        if let Some(rx) = &self.receiver {
            while let Ok(b) = rx.try_recv() {
                self.waiting.push(b);
            }
        }
        let n = self.forms_per_frame.max(1) as usize;
        for _ in 0..n {
            let Some(b) = self.waiting.pop() else {
                break;
            };
            self.add_form(b);
        }
    }

    fn physics_process(&mut self, delta: f64) {
        self.since_bodies += delta;
        if self.since_bodies < BODY_SECONDS {
            return;
        }
        self.since_bodies = 0.0;
        self.update_bodies();
    }

    fn exit_tree(&mut self) {
        // The forms not started yet are left out; the game waits for the
        // ones that run (at most 5 s).
        self.stop.store(true, Ordering::Release);
        self.receiver = None;
        let start = Instant::now();
        while self.running.load(Ordering::Acquire) > 0 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(2));
        }
        // A worker thread spins a little in its pool before it sleeps.
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Counts one running mesh job, from its start to its end.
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

#[godot_api]
impl BfRocks {
    /// Called when the terrain shows a new zone.
    #[func]
    fn on_zone_changed(&mut self) {
        self.clear();
        self.since_bodies = BODY_SECONDS;
        if !self.enabled {
            return;
        }
        let Some(terrain) = self.terrain.clone() else {
            return;
        };
        let (rocks, portals, ground, colours, caves) = {
            let t = terrain.bind();
            let Some(zone) = t.zone() else {
                return;
            };
            let Some(rocks) = t.rocks() else {
                return;
            };
            let world = t.cave_world();
            let caves = world.as_ref().map(|w| &w.caves);
            let portals = match (caves, t.recipe()) {
                (Some(c), Some(recipe)) if self.mouth_rocks => {
                    portal::outcrops(zone, c, t.obstacles(), recipe)
                }
                _ => Vec::new(),
            };
            if let Some((map, side_m)) = t.sun_texture() {
                for m in [&mut self.material, &mut self.outcrop]
                    .into_iter()
                    .flatten()
                {
                    m.set_shader_parameter("sun_map", &map.to_variant());
                    m.set_shader_parameter("sun_map_m", &side_m.to_variant());
                }
            }
            if let Some(m) = &mut self.outcrop {
                give_ground(m, &t, zone.geology.as_ref().map(|g| g.rock));
            }
            (
                rocks.as_ref().clone(),
                portals,
                Arc::new(zone.heights.clone()),
                t.ground_colours().clone(),
                world.cloned(),
            )
        };
        let forms = Arc::new(rocks.forms.clone());
        let count = rocks.forms.len() + portals.len();
        self.portals.clone_from(&portals);
        let look = Arc::new(rocks.style.look.clone());
        let palette = rocks.style.palette;
        if let Some(material) = &mut self.material {
            if let Some(t) = layer_texture(&rocks.style) {
                material.set_shader_parameter("layers", &t.to_variant());
            }
            material.set_shader_parameter("detail_strength", &self.detail_strength.to_variant());
            material.set_shader_parameter("edge_break", &self.edge_break.to_variant());
        }
        self.rocks = Some(rocks);
        self.generation = self.generation.wrapping_add(1);
        let build = move |i: usize, forms: &[Form], heights: &HeightMap| {
            let ground = Ground {
                heights,
                colours: &colours,
            };
            if let (Some(p), Some(w)) = (portals.get(i.wrapping_sub(forms.len())), &caves) {
                let v = p.form.voxel_m;
                return Built {
                    index: i,
                    near: p.mesh(&palette, &w.caves, &ground, v),
                    far: p.mesh(&palette, &w.caves, &ground, v * PORTAL_FAR_VOXEL),
                };
            }
            let f = &forms[i];
            let near = near_mesh(f, &look, &palette, &ground);
            let far = far_mesh(f, &look, &palette, &ground, &near);
            Built {
                index: i,
                near,
                far,
            }
        };
        if self.fixed_fps {
            // All at once: the same frame on each computer.
            let built: Vec<Built> = (0..count)
                .into_par_iter()
                .map(|i| build(i, &forms, &ground))
                .collect();
            for b in built {
                self.add_form(b);
            }
            self.update_bodies();
            return;
        }
        let (tx, rx) = channel();
        self.receiver = Some(rx);
        let guard = JobGuard::new(&self.running);
        let stop = self.stop.clone();
        rayon::spawn(move || {
            let _guard = guard;
            // The nearest forms to the start first would be better; the
            // order of the zone is good enough, as all take a few seconds.
            (0..count).into_par_iter().for_each_with(tx, |tx, i| {
                if stop.load(Ordering::Acquire) {
                    return;
                }
                let _ = tx.send(build(i, &forms, &ground));
            });
        });
    }

    /// Turns the rock forms on or off (the dev menu).
    #[func]
    pub fn set_rocks_enabled(&mut self, on: bool) {
        let was = self.enabled;
        self.enabled = on;
        if on && !was {
            self.on_zone_changed();
        } else if !on && was {
            self.clear();
        }
    }

    /// Tells if the rock forms are on.
    #[func]
    pub fn is_rocks_enabled(&self) -> bool {
        self.enabled
    }

    /// One line for the overlay: the style, the forms, the triangles.
    #[func]
    pub fn debug_text(&self) -> GString {
        let Some(rocks) = &self.rocks else {
            return GString::from("off");
        };
        let bodies = self.placed.values().filter(|p| p.body.is_some()).count();
        GString::from(&format!(
            "{} forms, {} cave mouths ({} built), {} near tris, {} bodies; {}",
            rocks.forms.len(),
            self.portals.len(),
            self.placed.len(),
            self.triangles,
            bodies,
            rocks.style.summary()
        ))
    }

    /// The forms as lines of text: kind, number, x, z, top (for tests
    /// and the look tour).
    #[func]
    pub fn form_list(&self) -> PackedStringArray {
        let mut out = PackedStringArray::new();
        if let Some(rocks) = &self.rocks {
            for f in &rocks.forms {
                out.push(&format!(
                    "{} {} {:.1} {:.1} {:.1}",
                    f.kind.name(),
                    f.number,
                    f.origin[0],
                    f.origin[2],
                    f.top_m
                ));
            }
        }
        out
    }
}

impl BfRocks {
    /// Tells if every form of the zone has its nodes (for the tests).
    pub fn all_built(&self) -> bool {
        self.rocks
            .as_ref()
            .is_some_and(|r| self.placed.len() == r.forms.len() + self.portals.len())
    }

    /// Tells if nothing is left to build: all forms have their nodes, or
    /// the rocks are off (the look tour waits for it).
    pub fn is_ready(&self) -> bool {
        !self.enabled || self.rocks.is_none() || self.all_built()
    }

    /// The style of the zone in one line.
    pub fn style_text(&self) -> String {
        self.rocks
            .as_ref()
            .map_or_else(|| "no rocks".into(), |r| r.style.summary())
    }

    /// The field of a form at a world point: negative in rock (the rock
    /// check).
    pub fn field_at(&self, form: usize, p: [f32; 3]) -> f32 {
        let (Some(r), Some(t)) = (&self.rocks, &self.terrain) else {
            return f32::MAX;
        };
        let t = t.bind();
        let (Some(f), Some(zone)) = (r.forms.get(form), t.zone()) else {
            return f32::MAX;
        };
        let ground = Ground {
            heights: &zone.heights,
            colours: &[],
        };
        f.field(&r.style.look, p, ground.under(p[0], p[2]), f.voxel_m)
    }

    /// The voxel of the near mesh of a form, in metres. The mesh can be
    /// up to about half of it away from the field (the rock check).
    pub fn voxel_of(&self, form: usize) -> f32 {
        self.placed.get(&form).map_or(1.0, |p| p.data.voxel_m)
    }

    /// Makes the collision bodies near the bear now (a test that moves
    /// the bear).
    pub fn bodies_now(&mut self) {
        self.update_bodies();
    }

    /// Drop points for the rock check: for the biggest forms (one of each
    /// kind first), the highest vertex whose normal points up.
    pub fn drop_points(&self, count: usize) -> Vec<(usize, String, [f32; 3])> {
        let Some(r) = &self.rocks else {
            return Vec::new();
        };
        let mut order: Vec<usize> = (0..r.forms.len()).collect();
        let score = |i: usize| r.forms[i].top_m * r.forms[i].reach_m;
        order.sort_by(|a, b| score(*b).total_cmp(&score(*a)).then(a.cmp(b)));
        let mut picked: Vec<usize> = Vec::new();
        for &i in &order {
            if !picked.iter().any(|&j| r.forms[j].kind == r.forms[i].kind) {
                picked.push(i);
            }
        }
        for &i in &order {
            if !picked.contains(&i) {
                picked.push(i);
            }
        }
        let mut out = Vec::new();
        for i in picked {
            if out.len() >= count {
                break;
            }
            let Some(pl) = self.placed.get(&i) else {
                continue;
            };
            let best = pl
                .data
                .positions
                .iter()
                .zip(&pl.data.normals)
                .filter(|(_, n)| n[1] > 0.85)
                .map(|(p, _)| *p)
                .max_by(|a, b| a[1].total_cmp(&b[1]));
            if let Some(top) = best {
                let f = &r.forms[i];
                out.push((i, format!("{} {}", f.kind.name(), f.number), top));
            }
        }
        out
    }

    fn clear(&mut self) {
        for (_, mut p) in self.placed.drain() {
            for n in [p.near.take(), p.far.take()].into_iter().flatten() {
                n.free();
            }
            if let Some(b) = p.body.take() {
                b.free();
            }
        }
        self.rocks = None;
        self.portals.clear();
        self.receiver = None;
        self.waiting.clear();
        self.triangles = 0;
    }

    fn view_distance(&self) -> f32 {
        if !self.base().is_inside_tree() {
            return 767.0;
        }
        self.base()
            .get_tree()
            .get_first_node_in_group(VIEW_DISTANCE_GROUP)
            .map(|mut n| n.call("view_distance_m", &[]).to::<f32>())
            .unwrap_or(767.0)
    }

    fn add_form(&mut self, b: Built) {
        let Some(rocks) = &self.rocks else {
            return;
        };
        let (form, kind) = match rocks.forms.get(b.index) {
            Some(f) => (f, f.kind.name()),
            None => match self.portals.get(b.index - rocks.forms.len()) {
                Some(p) => (&p.form, p.kind.name()),
                None => return,
            },
        };
        let (centre, reach) = ([form.origin[0], form.origin[2]], form.reach_m);
        let name = format!("Rock_{}_{}", kind.replace(' ', "_"), form.number);
        // The outcrops are many and lie on their hill: from some way off the
        // simple mesh is enough.
        let near_m = if b.index < rocks.forms.len() {
            self.near_range_m
        } else {
            self.outcrop_range_m
        }
        .max(10.0);
        let far_m = if b.index < rocks.forms.len() {
            0.0
        } else {
            self.outcrop_far_m.max(near_m)
        };
        let view = self.view_distance();
        let margin = reach;
        // One box for both meshes: Godot measures the range from the middle
        // of the box. With two boxes, a form could show both meshes or none
        // near the change.
        let (nb, fb) = (b.near.bounds(), b.far.bounds());
        let lo = [0, 1, 2].map(|k| nb.0[k].min(fb.0[k]));
        let hi = [0, 1, 2].map(|k| nb.1[k].max(fb.1[k]));
        let bounds = Aabb::new(
            Vector3::new(lo[0], lo[1], lo[2]),
            Vector3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]),
        );
        let look = if b.index < rocks.forms.len() {
            &self.material
        } else {
            &self.outcrop
        };
        let Some(look) = look.clone() else {
            return;
        };
        let near = self.mesh_node(
            &b.near,
            &look,
            &format!("{name}_near"),
            near_m,
            margin,
            0.0,
            view,
        );
        let far = self.mesh_node(
            &b.far,
            &look,
            &format!("{name}_far"),
            far_m,
            margin,
            near_m + margin,
            view,
        );
        for n in [&near, &far].into_iter().flatten() {
            n.clone().set_custom_aabb(bounds);
        }
        self.triangles += b.near.triangles();
        self.placed.insert(
            b.index,
            Placed {
                near,
                far,
                body: None,
                data: Arc::new(b.near),
                centre,
                reach,
            },
        );
    }

    /// A mesh node in the range from `begin` to the view distance (or
    /// `max_m` if that is shorter).
    #[allow(clippy::too_many_arguments)]
    fn mesh_node(
        &mut self,
        data: &RockMesh,
        material: &Gd<ShaderMaterial>,
        name: &str,
        max_m: f32,
        margin: f32,
        begin: f32,
        view: f32,
    ) -> Option<Gd<MeshInstance3D>> {
        if data.indices.is_empty() {
            return None;
        }
        let mut node = MeshInstance3D::new_alloc();
        node.set_name(name);
        node.set_mesh(&make_mesh(data, material));
        node.set_cast_shadows_setting(if self.shadows {
            ShadowCastingSetting::ON
        } else {
            ShadowCastingSetting::OFF
        });
        node.add_to_group(VIEW_RANGED_GROUP);
        node.set_meta(VIEW_MAX_META, &max_m.to_variant());
        node.set_meta(VIEW_MARGIN_META, &margin.to_variant());
        node.set_visibility_range_begin(begin);
        node.set_visibility_range_end(ranged_end(view, max_m, margin));
        self.base_mut().add_child(&node);
        Some(node)
    }

    /// Gives a body to each form near the bear and frees the far ones.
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
        let p = bear.get_global_position();
        let range = self.collision_range_m.max(1.0);
        let mut want = Vec::new();
        let mut drop = Vec::new();
        for (i, pl) in &self.placed {
            let d = ((pl.centre[0] - p.x).powi(2) + (pl.centre[1] - p.z).powi(2)).sqrt();
            let near = d < pl.reach + range;
            if near && pl.body.is_none() {
                want.push(*i);
            } else if !near && d > pl.reach + range * 1.3 && pl.body.is_some() {
                drop.push(*i);
            }
        }
        // The same order on each run.
        want.sort_unstable();
        drop.sort_unstable();
        for i in drop {
            if let Some(b) = self.placed.get_mut(&i).and_then(|p| p.body.take()) {
                b.free();
            }
        }
        for i in want {
            let Some(data) = self.placed.get(&i).map(|p| p.data.clone()) else {
                continue;
            };
            if data.indices.is_empty() {
                continue;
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
            body.set_name(&format!("RockFormBody{i}"));
            body.set_meta(GRIP_META, &ROCK_GRIP.to_variant());
            body.set_meta(SOFT_META, &0.0f32.to_variant());
            body.add_child(&collision);
            self.base_mut().add_child(&body);
            if let Some(pl) = self.placed.get_mut(&i) {
                pl.body = Some(body);
            }
        }
    }
}

/// Gives the look of the steep ground of the terrain to a material: the tile of
/// its rock, the shape in it and the layers by height.
fn give_ground(
    m: &mut Gd<ShaderMaterial>,
    t: &BfTerrain,
    rock: Option<bf_worldgen::geology::Rock>,
) {
    if let Some(tile) = crate::terrain::ground_texture(rock) {
        m.set_shader_parameter("ground_tile", &tile.to_variant());
    }
    let shape = t.relief_texture();
    m.set_shader_parameter("relief_on", &(shape.is_some() as i32 as f32).to_variant());
    if let Some(map) = shape {
        m.set_shader_parameter("relief_map", &map.to_variant());
    }
    m.set_shader_parameter("bed_map_m", &0.0f32.to_variant());
    if let Some((map, [low, high, x, z])) = t.bed_texture() {
        m.set_shader_parameter("bed_map", &map.to_variant());
        m.set_shader_parameter("bed_low", &low.to_variant());
        m.set_shader_parameter("bed_lean", &Vector2::new(*x, *z).to_variant());
        m.set_shader_parameter("bed_map_m", &high.to_variant());
    }
}

/// The colours of the layers of the zone, one period from left to right.
fn layer_texture(style: &RockStyle) -> Option<Gd<ImageTexture>> {
    let mut bytes = PackedByteArray::new();
    bytes.resize(TABLE_N * 4);
    for (i, px) in bytes.as_mut_slice().chunks_exact_mut(4).enumerate() {
        let c = style.palette.layer_at(&style.look.strata, i);
        for k in 0..3 {
            px[k] = (c[k] * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        px[3] = 255;
    }
    let mut image = Image::create_from_data(TABLE_N as i32, 1, false, Format::RGBA8, &bytes)?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

/// The detail texture of the rock: layers of value noise that repeat, with
/// thin dark cracks. 128 is the middle.
pub(crate) fn detail_texture() -> Option<Gd<ImageTexture>> {
    let n = DETAIL_SIZE;
    let mut raw = vec![0.0f32; (n * n) as usize];
    // Value noise on a grid of `c` cells that repeats.
    let noise = |x: i32, y: i32, cx: i32, cy: i32, seed: u32| {
        let (fx, fy) = (
            x as f32 * cx as f32 / n as f32,
            y as f32 * cy as f32 / n as f32,
        );
        let (ix, iy) = (fx as i32, fy as i32);
        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
        let (tx, ty) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        let h = |a: i32, b: i32| bf_worldgen::noise::hash01(a % cx, b % cy, seed) * 2.0 - 1.0;
        let top = h(ix, iy) + (h(ix + 1, iy) - h(ix, iy)) * tx;
        let low = h(ix, iy + 1) + (h(ix + 1, iy + 1) - h(ix, iy + 1)) * tx;
        top + (low - top) * ty
    };
    for y in 0..n {
        for x in 0..n {
            // A little flatter than wide: the grain follows the layers.
            let v = 0.34 * noise(x, y, 5, 9, 1)
                + 0.30 * noise(x, y, 13, 23, 2)
                + 0.26 * noise(x, y, 37, 53, 3)
                + 0.22 * noise(x, y, 101, 128, 4);
            let c = (noise(x, y, 7, 6, 5) + 0.4 * noise(x, y, 19, 17, 6)).abs();
            let crack = (1.0 - c / 0.05).max(0.0) * 0.45;
            raw[(y * n + x) as usize] = v - crack;
        }
    }
    let mean = raw.iter().sum::<f32>() / raw.len() as f32;
    let mut bytes = PackedByteArray::new();
    bytes.resize(raw.len());
    for (px, v) in bytes.as_mut_slice().iter_mut().zip(&raw) {
        *px = (127.5 + (v - mean) * 100.0).clamp(0.0, 255.0) as u8;
    }
    let mut image = Image::create_from_data(n, n, false, Format::L8, &bytes)?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

fn make_mesh(data: &RockMesh, material: &Gd<ShaderMaterial>) -> Gd<ArrayMesh> {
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
    let uvs: PackedVector2Array = data.uvs.iter().map(|u| Vector2::new(u[0], u[1])).collect();
    let indices: PackedInt32Array = data.indices.iter().map(|&i| i as i32).collect();
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &uvs.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh.surface_set_material(0, &material.clone().upcast::<Material>());
    mesh
}

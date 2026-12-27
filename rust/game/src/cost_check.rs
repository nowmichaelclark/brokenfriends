//! The cost check: what each part of the world costs to draw. The camera
//! stands still at the middle of each side of the benchmark path. There it
//! hides one part after the other, and measures the time on the GPU.
//!
//! `godot --path game --gpu-index 0 -- --bf-test=cost-check
//! --bf-cost-seeds=1,42 --bf-recipe=seeded` (`--bf-cost-out=FILE` keeps the
//! report, `--bf-cost-parts=off` measures only the whole picture, and
//! `--bf-cost-ground=FILE,FILE` other shaders for the ground). The window
//! takes the size of the screen: for the cloud, give xvfb a 1920x1080 screen.

use crate::playtest::bench::{camera_height, BenchPath};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use crate::view_distance::VIEW_CAMERA_GROUP;
use godot::classes::environment::BgMode;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::rendering_server::RenderingInfo;
use godot::classes::{
    Camera3D, DirectionalLight3D, Environment, GeometryInstance3D, Os, RenderingServer,
};
use godot::obj::EngineEnum;
use godot::prelude::*;
use std::fmt::Write as _;

/// The views of a world: the sides of the benchmark path.
const VIEWS: usize = 8;
/// The frames that a change needs before it shows in the measured time, and
/// the frames of a measurement.
const WAIT: u32 = 4;
const FRAMES: u32 = 6;
/// The time for the caves to load at a view, in seconds.
const SETTLE_S: f32 = 4.0;

/// One thing to turn off.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Nothing,
    Node(&'static str),
    /// Only the shadows that a part throws.
    Casts(&'static str),
    Shadow,
    Sky,
    Fog,
    Grade,
    /// Another shader for the ground, from `--bf-cost-ground=FILE,FILE`.
    Ground(usize),
}

const PARTS: [Part; 22] = [
    Part::Nothing,
    Part::Node("Terrain"),
    Part::Node("Water"),
    Part::Node("Water/Waterfalls"),
    Part::Node("Caves"),
    Part::Node("CaveWater"),
    Part::Node("SmokeEdge"),
    Part::Node("Obstacles"),
    Part::Node("Scatter"),
    Part::Node("Rocks"),
    Part::Node("Giants"),
    Part::Shadow,
    Part::Casts("Terrain"),
    Part::Casts("Caves"),
    Part::Casts("Obstacles"),
    Part::Casts("Scatter"),
    Part::Casts("Rocks"),
    Part::Casts("Giants"),
    Part::Sky,
    Part::Fog,
    Part::Grade,
    Part::Nothing,
];

struct Active {
    seeds: Vec<i64>,
    /// The seconds before the measurements of this view start.
    wait_s: Option<f32>,
    view: usize,
    part: usize,
    frame: u32,
    sum: f64,
    prims: f64,
    /// For each part, the time and the primitives (thousands) at each view.
    found: Vec<Vec<[f64; 2]>>,
    camera: Gd<Camera3D>,
    report: String,
}

/// The cost check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfCostCheck {
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let args = Os::singleton().get_cmdline_user_args();
    args.as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(name).map(str::to_string))
}

#[godot_api]
impl INode for BfCostCheck {
    fn ready(&mut self) {
        if arg("--bf-test=").as_deref() != Some("cost-check") {
            return;
        }
        let list = arg("--bf-cost-seeds=").unwrap_or_else(|| "1,42".into());
        let mut seeds: Vec<i64> = list.split(',').filter_map(|s| s.parse().ok()).collect();
        seeds.reverse();
        let mut camera = Camera3D::new_alloc();
        camera.set_name("CostCamera");
        camera.set_near(0.1);
        camera.add_to_group(VIEW_CAMERA_GROUP);
        self.base_mut().add_child(&camera);
        self.active = Some(Active {
            seeds,
            wait_s: None,
            view: 0,
            part: 0,
            frame: 0,
            sum: 0.0,
            prims: 0.0,
            found: Vec::new(),
            camera,
            report: "# Cost check\n".into(),
        });
    }

    fn process(&mut self, delta: f64) {
        if self.active.is_some() {
            self.step(delta as f32);
        }
    }
}

impl BfCostCheck {
    fn environment(&self) -> Option<Gd<Environment>> {
        self.base()
            .get_viewport()?
            .get_world_3d()?
            .get_environment()
    }

    /// Turns a part off, or on again.
    fn set_off(&self, part: Part, off: bool) {
        let Some(main) = self.base().get_parent() else {
            return;
        };
        match part {
            Part::Nothing => {}
            Part::Node(path) => {
                let node = main
                    .get_node_or_null(path)
                    .and_then(|n| n.try_cast::<Node3D>().ok());
                if let Some(mut node) = node {
                    // Some parts show themselves again in each frame.
                    node.set_process(!off);
                    node.set_visible(!off);
                }
            }
            Part::Casts(path) => {
                if let Some(node) = main.get_node_or_null(path) {
                    set_casts(&node, off);
                }
            }
            Part::Shadow => {
                let Some(mut air) = main.get_node_or_null("Atmosphere") else {
                    return;
                };
                air.set_process(!off);
                for child in air.get_children().iter_shared() {
                    if let Ok(mut sun) = child.try_cast::<DirectionalLight3D>() {
                        sun.set_shadow(!off);
                    }
                }
            }
            Part::Ground(i) => {
                let files = arg("--bf-cost-ground=").unwrap_or_default();
                let code = files
                    .split(',')
                    .nth(i)
                    .and_then(|f| std::fs::read_to_string(f).ok());
                let terrain = self
                    .base()
                    .get_tree()
                    .get_first_node_in_group(TERRAIN_GROUP)
                    .and_then(|n| n.try_cast::<BfTerrain>().ok());
                if let (Some(mut terrain), Some(code)) = (terrain, code) {
                    let mut shader = terrain.bind_mut().light_shader_resource();
                    shader.set_code(if off {
                        &code
                    } else {
                        crate::terrain::LIGHT_SHADER
                    });
                }
            }
            Part::Sky | Part::Fog | Part::Grade => {
                let Some(mut env) = self.environment() else {
                    return;
                };
                match part {
                    Part::Sky => env.set_background(if off {
                        BgMode::CLEAR_COLOR
                    } else {
                        BgMode::SKY
                    }),
                    Part::Fog => env.set_fog_enabled(!off),
                    _ => env.set_adjustment_enabled(!off),
                }
            }
        }
    }

    fn step(&mut self, delta: f32) {
        let Some(viewport) = self.base().get_viewport() else {
            return;
        };
        let mut server = RenderingServer::singleton();
        let rid = viewport.get_viewport_rid();
        let tree = self.base().get_tree();
        let Some(mut terrain) = tree
            .get_first_node_in_group(TERRAIN_GROUP)
            .and_then(|n| n.try_cast::<BfTerrain>().ok())
        else {
            return;
        };
        let Some(mut a) = self.active.take() else {
            return;
        };
        let grounds = arg("--bf-cost-ground=").map_or(0, |f| f.split(',').count());
        let mut parts = vec![Part::Nothing];
        parts.extend((0..grounds).map(Part::Ground));
        if arg("--bf-cost-parts=").as_deref() != Some("off") {
            parts.extend(&PARTS[1..]);
        }
        if parts.len() > 1 && parts.last() != Some(&Part::Nothing) {
            parts.push(Part::Nothing);
        }
        let parts = parts.as_slice();
        let views = arg("--bf-cost-views=")
            .and_then(|v| v.parse().ok())
            .map_or(VIEWS, |v: usize| v.clamp(1, VIEWS));
        let Some(wait) = a.wait_s else {
            // A new world.
            let Some(&seed) = a.seeds.last() else {
                godot_print!("{}", a.report);
                if let Some(path) = arg("--bf-cost-out=") {
                    let _ = std::fs::write(path, &a.report);
                }
                tree.clone().quit();
                return;
            };
            let busy = terrain.call("is_generating", &[]).booleanize();
            if !busy && terrain.call("current_seed", &[]).to::<i64>() != seed {
                terrain.call("make_zone", &[seed.to_variant()]);
            } else if !busy {
                server.viewport_set_measure_render_time(rid, true);
                a.found = vec![Vec::new(); parts.len()];
                (a.view, a.wait_s) = (0, Some(SETTLE_S * 2.0));
                self.place(&mut a, &terrain);
            }
            self.active = Some(a);
            return;
        };
        if wait > 0.0 {
            a.wait_s = Some(wait - delta.min(0.25));
            (a.part, a.frame, a.sum, a.prims) = (0, 0, 0.0, 0.0);
            self.active = Some(a);
            return;
        }
        if a.frame == 0 {
            self.set_off(parts[a.part], true);
        }
        a.frame += 1;
        if a.frame > WAIT {
            a.sum += server.viewport_get_measured_render_time_gpu(rid);
            a.prims += server.get_rendering_info(RenderingInfo::TOTAL_PRIMITIVES_IN_FRAME) as f64;
        }
        if a.frame == WAIT + FRAMES {
            self.set_off(parts[a.part], false);
            let n = f64::from(FRAMES);
            a.found[a.part].push([a.sum / n, a.prims / n / 1000.0]);
            (a.part, a.frame, a.sum, a.prims) = (a.part + 1, 0, 0.0, 0.0);
        }
        if a.part == parts.len() {
            a.view += 1;
            a.wait_s = Some(SETTLE_S);
            if a.view < views {
                self.place(&mut a, &terrain);
            } else {
                let seed = a.seeds.pop().unwrap_or(0);
                a.report += &table(seed, parts, &a.found, viewport.get_visible_rect().size);
                a.wait_s = None;
            }
        }
        self.active = Some(a);
    }

    /// Puts the camera at the middle of a side of the benchmark path.
    fn place(&self, a: &mut Active, terrain: &Gd<BfTerrain>) {
        let path = BenchPath {
            radius_m: 500.0,
            parts: VIEWS,
            speed_mps: 60.0,
        };
        let p = path.at_time((a.view as f32 + 0.5) * path.part_seconds());
        let y = camera_height(|x, z| terrain.bind().height_at(x, z), &p, 25.0);
        let at = Vector3::new(p.x, y, p.z);
        let down = 12.0f32.to_radians().tan();
        a.camera.set_global_position(at);
        a.camera
            .look_at(at + Vector3::new(p.dir[0], -down, p.dir[1]));
        a.camera.make_current();
    }
}

/// Turns off the shadows of all meshes under a node, or on again those that
/// this turned off.
fn set_casts(node: &Gd<Node>, off: bool) {
    for child in node
        .get_children_ex()
        .include_internal(true)
        .done()
        .iter_shared()
    {
        if let Ok(mut mesh) = child.clone().try_cast::<GeometryInstance3D>() {
            let own = mesh.get_cast_shadows_setting();
            if off && own != ShadowCastingSetting::OFF {
                mesh.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                mesh.set_meta("cost_check", &own.ord().to_variant());
            } else if !off && mesh.has_meta("cost_check") {
                let own = mesh.get_meta("cost_check").to::<i32>();
                mesh.set_cast_shadows_setting(ShadowCastingSetting::from_ord(own));
                mesh.remove_meta("cost_check");
            }
        }
        set_casts(&child, off);
    }
}

fn table(seed: i64, parts: &[Part], found: &[Vec<[f64; 2]>], size: Vector2) -> String {
    let mean =
        |v: &[[f64; 2]], k: usize| v.iter().map(|x| x[k]).sum::<f64>() / v.len().max(1) as f64;
    let mut out = format!("\n## Seed {seed}, {} x {} pixels\n\n", size.x, size.y);
    let last = found.len() - 1;
    // The whole picture is first and last: a drift takes a half of each.
    let whole: Vec<f64> = (0..found[0].len())
        .map(|v| (found[0][v][0] + found[last][v][0]) * 0.5)
        .collect();
    let _ = writeln!(
        out,
        "Whole picture: {:.1} ms, {:.0}k primitives; views {}",
        whole.iter().sum::<f64>() / whole.len() as f64,
        mean(&found[0], 1),
        whole
            .iter()
            .map(|v| format!("{v:.0}"))
            .collect::<Vec<_>>()
            .join(" "),
    );
    for (part, f) in parts.iter().zip(found).skip(1) {
        let saved: Vec<f64> = f.iter().zip(&whole).map(|(x, w)| w - x[0]).collect();
        let _ = writeln!(
            out,
            "- without {part:?}: {:+.1} ms, {:.0}k primitives; views {}",
            -saved.iter().sum::<f64>() / saved.len() as f64,
            mean(f, 1),
            saved
                .iter()
                .map(|v| format!("{:.0}", -v))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    out
}

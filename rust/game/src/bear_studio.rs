//! The bear studio: clean pictures of the bear, from the real game.
//!
//! It makes a small stage high above the start point: a floor, a wall of
//! 80 degrees and a ramp of 40 degrees. The real bear stands, walks, jogs,
//! climbs and crawls there, with the light of the zone. Each picture has
//! the same camera, so two bodies can be compared side by side.
//!
//! `godot --path game --resolution 960x960 --fixed-fps 60 -- --bf-test=bear-studio --bf-studio-out=DIR`
//!
//! `--bf-bear=NAME:NUMBER,...` and `--bf-bear-sizes=FILE.json` change the
//! bear (`bear_looks.rs`), and `--bf-studio-shots=stand,walk` makes only
//! some shots (the start of a name). `--bf-studio-at=play` films on the
//! real ground with the follow camera, and `near` with the studio camera.
//! These pictures are not cut to a square. `--bf-studio-film=4` takes 20 pictures
//! each second for 4 seconds of each shot, for a film.
//! It needs a window. `tools/bear-studio.sh` runs it and joins the pictures.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::bear_model::BfBearModel;
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::overlay::OVERLAY_GROUP;
use crate::terrain::TERRAIN_GROUP;
use godot::classes::rendering_server::RenderingInfo;
use godot::classes::{
    BoxMesh, BoxShape3D, Camera3D, CollisionShape3D, DirectionalLight3D, INode, MeshInstance3D, Os,
    RenderingServer, StandardMaterial3D, StaticBody3D,
};
use godot::prelude::*;

/// The height of the stage above the ground, in metres.
const STAGE_UP_M: f32 = 30.0;
/// The angle of the camera from the sun in the turntable views, in degrees.
const KEY_DEG: f32 = 40.0;
/// The steepness of the ramp and the wall, in degrees.
const RAMP_DEG: f32 = 40.0;
const WALL_DEG: f32 = 80.0;
/// How high above the ground the bear starts its flight into the wall.
const WALL_JUMP_M: f32 = 0.35;
/// The field of view of the studio camera, in degrees.
const FOV_DEG: f32 = 30.0;

/// Where the bear is and what it does before the first picture.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// It stands. The camera is at this yaw from the face of the bear.
    Stand,
    /// It walks over the floor.
    Walk { jog: bool },
    /// It climbs the wall. `side`: along the wall, not up.
    Climb { side: bool },
    /// It crawls without legs.
    Crawl,
    /// It stands on the ramp and looks up (0), along (90) or down (180).
    Ramp { turn: f32 },
    /// It walks up the ramp.
    RampWalk,
    /// It falls from 3 m: the pose in the air.
    Air,
    /// It flies into a rock wall at this speed, in m/s: a bonk or a slam.
    /// Only on the real ground.
    Wall { speed: f32 },
    /// It tumbles from a small throw, and gets up again.
    Tumble,
    /// It stands or walks, and some limbs are gone.
    Lost {
        limbs: &'static [&'static str],
        walk: bool,
    },
    /// The left arm hangs on its thread, and the right leg is loose.
    Torn,
    /// Two seams strain, but they hold.
    Strain,
    /// The bear sewed an arm and a leg on again.
    Sewn,
    /// An arm comes off while the bear stands.
    Rip,
    /// It is thrown hard into the ground.
    Slam,
    /// It stands and its fur is wet.
    Wet,
    /// It walks on the real ground, seen from the follow camera.
    Follow { jog: bool },
}

/// One shot: some pictures of one act from one side.
#[derive(Clone, Copy, Debug)]
struct Shot {
    name: &'static str,
    act: Act,
    /// The yaw of the camera from the face of the bear, in degrees (0 is
    /// the front, 90 its left side).
    yaw: f32,
    /// The height of the camera over the middle of the bear, in degrees.
    up: f32,
    /// The distance of the camera, in metres.
    far: f32,
    /// The look point above the feet, in metres.
    look: f32,
    /// The time before the first picture, in seconds.
    wait: f32,
    /// The pictures and the physics steps between them.
    count: u32,
    gap: u32,
}

const fn shot(name: &'static str, act: Act, yaw: f32) -> Shot {
    Shot {
        name,
        act,
        yaw,
        up: 8.0,
        far: 0.90,
        look: 0.200,
        wait: 1.2,
        count: 1,
        gap: 1,
    }
}

fn shots() -> Vec<Shot> {
    let walk = Shot {
        far: 1.05,
        count: 4,
        gap: 4,
        ..shot("walk_side", Act::Walk { jog: false }, 90.0)
    };
    let climb = Shot {
        far: 1.15,
        wait: 1.7,
        count: 3,
        gap: 7,
        look: 0.24,
        ..shot("climb_side", Act::Climb { side: false }, 90.0)
    };
    vec![
        shot("stand_front", Act::Stand, 0.0),
        shot("stand_side", Act::Stand, 90.0),
        shot("stand_back", Act::Stand, 180.0),
        shot("stand_quarter", Act::Stand, 35.0),
        shot("stand_back_quarter", Act::Stand, 145.0),
        Shot {
            far: 0.5,
            look: 0.32,
            ..shot("face", Act::Stand, 30.0)
        },
        walk,
        Shot {
            name: "walk_quarter",
            yaw: 40.0,
            ..walk
        },
        Shot {
            name: "jog_side",
            act: Act::Walk { jog: true },
            gap: 3,
            ..walk
        },
        climb,
        Shot {
            name: "climb_back",
            yaw: 150.0,
            up: 5.0,
            ..climb
        },
        Shot {
            name: "climb_across",
            act: Act::Climb { side: true },
            yaw: 150.0,
            up: 5.0,
            wait: 2.2,
            ..climb
        },
        Shot {
            far: 1.25,
            look: 0.12,
            up: 14.0,
            count: 3,
            gap: 10,
            wait: 2.6,
            ..shot("crawl_quarter", Act::Crawl, 55.0)
        },
        Shot {
            up: 0.0,
            look: 0.17,
            far: 1.05,
            ..shot("ramp_up", Act::Ramp { turn: 0.0 }, 90.0)
        },
        Shot {
            up: 2.0,
            look: 0.15,
            far: 1.10,
            ..shot("ramp_along", Act::Ramp { turn: 90.0 }, 0.0)
        },
        Shot {
            up: 0.0,
            look: 0.15,
            far: 1.10,
            ..shot("ramp_down", Act::Ramp { turn: 180.0 }, 90.0)
        },
        Shot {
            up: 0.0,
            count: 3,
            gap: 5,
            look: 0.17,
            far: 1.05,
            ..shot("ramp_walk", Act::RampWalk, 90.0)
        },
        Shot {
            far: 1.15,
            wait: 0.45,
            count: 2,
            gap: 8,
            ..shot("air", Act::Air, 40.0)
        },
        Shot {
            far: 1.6,
            wait: 0.12,
            count: 6,
            gap: 16,
            look: 0.15,
            ..shot("tumble", Act::Tumble, 70.0)
        },
        shot(
            "lost_arm",
            Act::Lost {
                limbs: &["LeftArm"],
                walk: false,
            },
            35.0,
        ),
        Shot {
            count: 3,
            gap: 6,
            ..shot(
                "lost_leg",
                Act::Lost {
                    limbs: &["LeftLeg"],
                    walk: true,
                },
                40.0,
            )
        },
        Shot {
            wait: 1.6,
            ..shot("torn", Act::Torn, 70.0)
        },
        Shot {
            wait: 0.7,
            ..shot("strain", Act::Strain, 60.0)
        },
        Shot {
            wait: 3.8,
            ..shot("sewn", Act::Sewn, 60.0)
        },
        Shot {
            wait: 0.55,
            count: 6,
            gap: 6,
            ..shot("rip", Act::Rip, 50.0)
        },
        Shot {
            wait: 0.05,
            count: 8,
            gap: 5,
            far: 1.6,
            ..shot("slam", Act::Slam, 70.0)
        },
        Shot {
            wait: 0.05,
            count: 8,
            gap: 5,
            far: 1.6,
            ..shot("bonk", Act::Wall { speed: 6.0 }, 70.0)
        },
        Shot {
            wait: 0.05,
            count: 8,
            gap: 5,
            far: 1.6,
            ..shot("wreck", Act::Wall { speed: 12.0 }, 70.0)
        },
        shot("wet", Act::Wet, 35.0),
        Shot {
            wait: 2.0,
            count: 2,
            gap: 5,
            ..shot("follow_walk", Act::Follow { jog: false }, 0.0)
        },
        Shot {
            wait: 2.0,
            count: 2,
            gap: 5,
            ..shot("follow_jog", Act::Follow { jog: true }, 0.0)
        },
    ]
}

struct Active {
    shots: Vec<Shot>,
    index: usize,
    /// The physics steps since the shot started.
    tick: u32,
    /// Put the bear at its place in the next step.
    fresh: bool,
    /// Pictures that are done in this shot.
    done: u32,
    /// The picture waits for the next drawn frame.
    armed: bool,
    out: String,
    camera: Gd<Camera3D>,
    /// The middle of the floor.
    floor: Vector3,
    /// The yaw from a thing to the sun, in radians.
    sun: f32,
}

/// The bear studio test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfBearStudio {
    pending: bool,
    wait: f32,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-studio-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

/// The unit vector (x, z) of a yaw: 0 is +Z.
fn heading(yaw: f32) -> Vector3 {
    Vector3::new(yaw.sin(), 0.0, yaw.cos())
}

#[godot_api]
impl INode for BfBearStudio {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=bear-studio");
        let on = self.pending;
        self.base_mut().set_process(on);
        self.base_mut().set_physics_process(on);
        // After the bear moved in this step.
        self.base_mut().set_physics_process_priority(100);
        self.base_mut().set_process_priority(100);
    }

    fn process(&mut self, delta: f64) {
        if self.pending {
            self.try_start(delta as f32);
        }
    }

    fn physics_process(&mut self, _delta: f64) {
        self.step();
    }
}

impl BfBearStudio {
    fn node(&self, group: &str) -> Option<Gd<Node>> {
        self.base().get_tree().get_first_node_in_group(group)
    }

    fn try_start(&mut self, delta: f32) {
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            return;
        };
        let ready = !terrain.call("is_generating", &[]).booleanize()
            && terrain.call("generation_seconds", &[]).to::<f32>() > 0.0;
        if !ready {
            return;
        }
        // The atmosphere needs a moment to set the sun of the zone.
        self.wait += delta;
        if self.wait < 1.5 {
            return;
        }
        self.pending = false;
        let Some(out) = arg("out") else {
            godot_error!("BfBearStudio: --bf-studio-out=DIR is missing");
            self.base().get_tree().quit();
            return;
        };
        let _ = std::fs::create_dir_all(&out);
        let start = terrain
            .call("start_point", &[])
            .try_to::<Vector2>()
            .unwrap_or(Vector2::ZERO);
        let ground = terrain
            .call("height_at", &[start.x.to_variant(), start.y.to_variant()])
            .to::<f32>();
        let floor = Vector3::new(start.x, ground + STAGE_UP_M, start.y);
        let root = self.base().get_tree().get_root();
        let sun = root
            .find_children_ex("*")
            .type_("DirectionalLight3D")
            .recursive(true)
            .owned(false)
            .done()
            .iter_shared()
            .next()
            .and_then(|n| n.try_cast::<DirectionalLight3D>().ok())
            .map_or(0.0, |l| {
                let to_sun = l.get_global_transform().basis.col_c();
                to_sun.x.atan2(to_sun.z)
            });
        if arg("at").is_none() {
            self.make_stage(floor, sun);
        }
        let mut camera = Camera3D::new_alloc();
        camera.set_name("StudioCamera");
        camera.set_fov(FOV_DEG);
        camera.set_near(0.02);
        self.base_mut().add_child(&camera);
        for group in [OVERLAY_GROUP] {
            if let Some(mut node) = self.node(group) {
                node.set("visible", &false.to_variant());
            }
        }
        // The ring shows itself again. The orb can be on the stage, and it
        // starts a scene.
        for name in ["StaminaRing", "Orb"] {
            let found = root.find_child_ex(name).recursive(true).owned(false).done();
            if let Some(mut node) = found {
                node.queue_free();
            }
        }
        let filter: Vec<String> = arg("shots")
            .map(|s| s.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        let shots: Vec<Shot> = shots()
            .into_iter()
            .filter(|s| filter.is_empty() || filter.iter().any(|f| s.name.starts_with(f.as_str())))
            .collect();
        let film: f32 = arg("film").and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let shots: Vec<Shot> = shots
            .into_iter()
            .map(|s| match film {
                f if f > 0.0 => Shot {
                    count: (f * 20.0).max(2.0) as u32,
                    gap: 3,
                    ..s
                },
                _ => s,
            })
            .collect();
        godot_print!("BfBearStudio: {} shots -> {out}", shots.len());
        self.active = Some(Active {
            shots,
            index: 0,
            tick: 0,
            fresh: true,
            done: 0,
            armed: false,
            out,
            camera,
            floor,
            sun,
        });
        RenderingServer::singleton().set_render_loop_enabled(false);
    }

    /// The floor, the wall and the ramp. The wall is at -X of the sun side,
    /// the ramp at +X, each with its own piece of floor.
    fn make_stage(&mut self, floor: Vector3, sun: f32) {
        let boxes = [
            // The floor: its top is at the height of `floor`.
            (
                Vector3::new(60.0, 1.0, 60.0),
                Transform3D::IDENTITY.translated(Vector3::new(0.0, -0.5, 0.0)),
            ),
            (Vector3::new(6.0, 14.0, 1.0), wall_place(sun)),
            (Vector3::new(0.44, 1.0, 12.0), ramp_place(sun)),
        ];
        for (size, place) in boxes {
            let grey = Color::from_rgb(0.80, 0.78, 0.75);
            self.add_box(size, place.translated(floor), grey);
        }
    }

    /// A solid box in the world that the paws can hold.
    fn add_box(&mut self, size: Vector3, place: Transform3D, colour: Color) {
        let mut material = StandardMaterial3D::new_gd();
        material.set_albedo(colour);
        material.set_roughness(1.0);
        let mut mesh = BoxMesh::new_gd();
        mesh.set_size(size);
        mesh.set_material(&material);
        let mut view = MeshInstance3D::new_alloc();
        view.set_mesh(&mesh);
        let mut form = BoxShape3D::new_gd();
        form.set_size(size);
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&form);
        let mut body = StaticBody3D::new_alloc();
        body.set_meta("bf_grip", &1.0_f32.to_variant());
        body.set_meta("bf_soft", &0.0_f32.to_variant());
        body.add_child(&view);
        body.add_child(&shape);
        self.base_mut().add_child(&body);
        body.set_global_transform(place);
    }

    fn step(&mut self) {
        let (Some(mut bear), Some(mut follow)) = (
            self.node(BEAR_GROUP)
                .and_then(|c| c.try_cast::<BfBear>().ok()),
            self.node(FOLLOW_CAMERA_GROUP)
                .and_then(|c| c.try_cast::<BfFollowCamera>().ok()),
        ) else {
            return;
        };
        let start = self.node(TERRAIN_GROUP).map(|mut t| {
            let p = t.call("start_point", &[]).to::<Vector2>();
            let y = t
                .call("height_at", &[p.x.to_variant(), p.y.to_variant()])
                .to::<f32>();
            Vector3::new(p.x, y + 0.1, p.y)
        });
        let tree = self.base().get_tree();
        let Some(a) = &mut self.active else {
            return;
        };
        let mut server = RenderingServer::singleton();
        if a.armed {
            // The frame of the last step is drawn now.
            let s = a.shots[a.index];
            let file = if s.count > 1 {
                format!("{}/{}_{}.png", a.out, s.name, a.done)
            } else {
                format!("{}/{}.png", a.out, s.name)
            };
            server.force_draw();
            if let Some(image) = tree.get_root().get_texture().and_then(|t| t.get_image()) {
                // The middle square: the bear fills it.
                let size = image.get_size();
                let whole = arg("at").is_some();
                let side = size.x.min(size.y);
                let corner = Vector2i::new((size.x - side) / 2, (size.y - side) / 2);
                let part = if whole {
                    image
                } else {
                    image
                        .get_region(Rect2i::new(corner, Vector2i::new(side, side)))
                        .unwrap_or(image)
                };
                let _ = part.save_png(&GString::from(file.as_str()));
            }
            a.armed = false;
            a.done += 1;
            if a.done >= s.count {
                // What the picture cost, for a check of the bits that fly.
                let seen = |what| server.get_rendering_info(what);
                let puffs = bear.get_node_or_null("Puffs");
                let (us, bits) = puffs.map_or((Vector2::ZERO, 0), |mut p| {
                    let us = p.call("microseconds", &[]);
                    (us.to::<Vector2>(), p.call("count", &[]).to::<i64>())
                });
                godot_print!(
                    "BfBearStudio: {} draws {} triangles {}, bits {bits}, step idle {:.1} us, busy {:.1} us",
                    s.name,
                    seen(RenderingInfo::TOTAL_DRAW_CALLS_IN_FRAME),
                    seen(RenderingInfo::TOTAL_PRIMITIVES_IN_FRAME),
                    us.x,
                    us.y
                );
                a.index += 1;
                a.tick = 0;
                a.done = 0;
                a.fresh = true;
            }
        }
        let Some(s) = a.shots.get(a.index).copied() else {
            godot_print!("BfBearStudio: done");
            server.set_render_loop_enabled(true);
            self.active = None;
            self.base().get_tree().quit();
            return;
        };
        let place = arg("at");
        let follows = matches!(s.act, Act::Follow { .. }) || place.as_deref() == Some("play");
        let real = follows || place.is_some();
        // The camera stands `KEY_DEG` beside the sun, and the bear turns.
        let key = a.sun + KEY_DEG.to_radians();
        let face = match s.act {
            Act::Climb { .. } => wall_yaw(a.sun),
            Act::Ramp { turn } => a.sun + std::f32::consts::PI + turn.to_radians(),
            Act::RampWalk => a.sun + std::f32::consts::PI,
            _ => key - s.yaw.to_radians(),
        };
        let look = Vector2::new(face.sin(), face.cos());
        let mut put_wall = None;
        if a.fresh {
            a.fresh = false;
            let mut b = bear.bind_mut();
            b.restore_limbs();
            let side = heading(a.sun + std::f32::consts::FRAC_PI_2);
            let at = match s.act {
                Act::Stand
                | Act::Torn
                | Act::Strain
                | Act::Sewn
                | Act::Rip
                | Act::Wet
                | Act::Lost { walk: false, .. } => a.floor,
                Act::Slam
                | Act::Wall { .. }
                | Act::Walk { .. }
                | Act::Crawl
                | Act::Tumble
                | Act::Lost { .. } => a.floor - heading(face) * 1.0,
                Act::Climb { .. } => {
                    let wall = wall_place(a.sun);
                    let foot = wall * Vector3::new(0.0, 0.0, 0.5);
                    // The face of the wall, 0.6 m above the floor.
                    let up = wall.basis.col_b();
                    let foot = foot + up * ((0.6 - foot.y) / up.y);
                    a.floor + foot + wall.basis.col_c() * 0.14 - Vector3::new(0.0, 0.2, 0.0)
                }
                Act::Ramp { .. } | Act::RampWalk => {
                    let ramp = ramp_place(a.sun);
                    let n = ramp.basis.col_b();
                    a.floor + ramp * Vector3::new(0.0, 0.5, 2.0) + n * 0.12
                }
                Act::Air => a.floor + side * 1.5 + Vector3::new(0.0, 4.0, 0.0),
                Act::Follow { .. } => start.unwrap_or(a.floor),
            };
            let at = if real { start.unwrap_or(at) } else { at };
            let up = match s.act {
                Act::Wall { .. } => WALL_JUMP_M,
                _ => 0.02,
            };
            b.go_to_facing(at + Vector3::new(0.0, up, 0.0), look);
            if let Act::Wall { .. } = s.act {
                put_wall = Some(at + heading(face) * 1.4);
            }
            if s.act == Act::Crawl {
                b.set_limb("LeftLeg".into(), false);
                b.set_limb("RightLeg".into(), false);
            }
            if let Act::Lost { limbs, .. } = s.act {
                for limb in limbs {
                    b.set_limb((*limb).into(), false);
                }
            }
            b.make_wet(if s.act == Act::Wet { 1.0 } else { 0.0 });
        }
        // A torn seam wears with each metre, also on the way to the stage.
        let act_at = if matches!(s.act, Act::Torn | Act::Strain | Act::Rip) {
            30
        } else {
            1
        };
        if a.tick == act_at {
            let model = bear.get_node_or_null("Model");
            let mut b = bear.bind_mut();
            match s.act {
                Act::Slam => b.tumble_now(true),
                Act::Wall { speed } => {
                    let go = heading(face) * speed + Vector3::new(0.0, 1.0, 0.0);
                    b.base_mut().set_velocity(go);
                }
                Act::Rip => b.set_limb("LeftArm".into(), false),
                Act::Strain => {
                    b.damage_seam("LeftArm".into(), 0.8);
                    b.damage_seam("LeftLeg".into(), 0.55);
                }
                Act::Sewn => {
                    let model = model.and_then(|m| m.try_cast::<BfBearModel>().ok());
                    if let Some(mut model) = model {
                        model.bind_mut().set_sewn(0, true);
                        model.bind_mut().set_sewn(2, true);
                    }
                }
                Act::Tumble => b.tumble_now(false),
                Act::Torn => {
                    b.damage_seam("LeftArm".into(), 0.93);
                    b.damage_seam("RightLeg".into(), 0.6);
                }
                _ => {}
            }
        }
        let away = heading(face);
        let (wish, jog) = match s.act {
            Act::Walk { jog } | Act::Follow { jog } => (look, jog),
            Act::Crawl | Act::RampWalk | Act::Lost { walk: true, .. } => (look, false),
            Act::Climb { side: false } => (look, false),
            Act::Climb { side: true } => {
                if a.tick < 40 {
                    (look, false)
                } else {
                    let r = away.cross(Vector3::UP);
                    (Vector2::new(r.x, r.z), false)
                }
            }
            _ => (Vector2::ZERO, false),
        };
        bear.bind_mut().set_test_input(wish, jog);
        if follows {
            if a.tick == 0 {
                follow.make_current();
            }
            follow
                .bind_mut()
                .set_look(face + std::f32::consts::PI, 18f32.to_radians());
        } else {
            if a.tick == 0 {
                a.camera.make_current();
            }
            let feet = bear.get_global_position();
            let target = feet + Vector3::new(0.0, s.look, 0.0);
            let yaw = face + s.yaw.to_radians();
            let up = s.up.to_radians();
            let dir = heading(yaw) * up.cos() + Vector3::new(0.0, up.sin(), 0.0);
            a.camera.look_at_from_position(target + dir * s.far, target);
        }
        let first = (s.wait * 60.0) as u32;
        if a.tick >= first && (a.tick - first).is_multiple_of(s.gap) {
            a.armed = true;
        }
        a.tick += 1;
        if let Some(at) = put_wall {
            let turn = Basis::from_axis_angle(Vector3::UP, face);
            let place = Transform3D::new(turn, at + heading(face) * 0.5);
            self.add_box(
                Vector3::new(5.0, 5.0, 1.0),
                place,
                Color::from_rgb(0.42, 0.28, 0.18),
            );
        }
    }
}

/// The yaw of a bear that looks at the wall. The wall is lit from the side.
fn wall_yaw(sun: f32) -> f32 {
    sun + std::f32::consts::PI - 55f32.to_radians()
}

/// The wall box: its +Z face looks to the bear and leans back.
fn wall_place(sun: f32) -> Transform3D {
    let out = wall_yaw(sun) + std::f32::consts::PI;
    let basis = Basis::from_axis_angle(Vector3::UP, out)
        * Basis::from_axis_angle(Vector3::RIGHT, -(90.0 - WALL_DEG).to_radians());
    let middle = heading(sun + std::f32::consts::FRAC_PI_2) * 12.0;
    Transform3D::new(basis, middle + Vector3::new(0.0, 5.0, 0.0))
}

/// The ramp box: its top (+Y) goes down toward +Z, the side of the sun.
fn ramp_place(sun: f32) -> Transform3D {
    let basis = Basis::from_axis_angle(Vector3::UP, sun)
        * Basis::from_axis_angle(Vector3::RIGHT, RAMP_DEG.to_radians());
    let middle = heading(sun - std::f32::consts::FRAC_PI_2) * 14.0;
    Transform3D::new(basis, middle + Vector3::new(0.0, 2.0, 0.0))
}

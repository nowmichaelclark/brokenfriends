//! The bear course (`tools/bear-course.sh`): the bear goes through every
//! change between its movements, with the same input each time. It writes a
//! trace of each physics step, and it can film each case.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=bear-course --bf-course-out=DIR`
//!
//! The cases, the stage and the script language are in
//! `playtest/course.rs`. The input goes in as the events of a gamepad, so
//! the bear reads it with its real controls. The course only looks at the
//! nodes of the bear by their names (`Body`, `LeftLeg`, …), so it also
//! works with another body or another way to pose it.
//!
//! - `--bf-course-cases=wall,jump_jog`: the cases whose name starts so.
//! - `--bf-course-script="wall|r|f+jog @climb; f 1"`: one case from here
//!   (place, lost limbs, script).
//! - `--bf-course-seeds=1,7,42`: the zones of the cases on real ground. The
//!   stage is in the first one.
//! - `--bf-course-film=2`: saves each 2nd step as two pictures: the play
//!   camera (`play/`) and a camera at the side (`side/`). It needs a window.
//!   `--bf-course-world=1` shows the zone behind the stage too.
//!
//! **The trace** (`trace.tsv`, read by `tools/bear_course_table.py`). Lines:
//! `case`, `step` (a change of the input), `event` (of the bear) and `t` (one
//! physics step). [`TICK_HEAD`] names the columns of a `t` line. A step is
//! written before the first tick in which the bear can read it.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::bear_shape::PartId;
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::lost_limb::BEAR_PARTS_LAYER;
use crate::overlay::OVERLAY_GROUP;
use crate::playtest::autoplay::stick_for;
use crate::playtest::course::{
    cases, find_ground, parse_place, parse_script, Block, Case, CourseStep, Ground, Piece, Place,
    Wait, FIRST_PIECES, PIECES,
};
use crate::swim_check::find_spots;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::base_material_3d::{Flags, TextureParam};
use godot::classes::image::Format;
use godot::classes::mesh::ArrayType;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{
    BoxMesh, BoxShape3D, Camera3D, CanvasLayer, CollisionShape3D, DirectionalLight3D, INode, Image,
    ImageTexture, Input, InputEventJoypadButton, InputEventJoypadMotion, InputEventKey, Label,
    MeshInstance3D, Node3D, Os, PhysicsRayQueryParameters3D, RenderingServer, ShaderMaterial,
    StandardMaterial3D, StaticBody3D, SubViewport, Texture2D,
};
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;
use std::fmt::Write as _;
use std::io::Write as _;

/// The columns of a `t` line. Then come the 8 parts: `on`, the place (3),
/// the turn (4) and the height scale. Then the 4 limbs: the tip (3), the
/// room to the surface that the limb points at (9 if none) and how far the
/// place that touches it slid in this step (metres).
pub const TICK_HEAD: &str = "tick state floor swim dive x y z vx vy vz yaw stamina \
     stick_x stick_z jog jump drop cam_x cam_y cam_z";

/// The bear stands this long before each case, in seconds, at least and at
/// most (the stamina comes back).
const SETTLE_S: (f32, f32) = (0.8, 5.0);
/// How far the stage is over the highest ground below it, in metres.
const STAGE_UP_M: f32 = 25.0;
/// The top of the jetty over the water, in metres.
const JETTY_UP_M: f32 = 0.22;
/// The size of one view of the film, in pixels.
const VIEW: Vector2i = Vector2i::new(640, 400);
const LIMBS: [PartId; 4] = [
    PartId::LeftArm,
    PartId::RightArm,
    PartId::LeftLeg,
    PartId::RightLeg,
];

/// Where a case starts in the world, and its way.
#[derive(Clone, Copy, Debug)]
struct Start {
    at: Vector3,
    way: Vector2,
}

/// The end of a limb: some points of its mesh near the paw or the sole.
#[derive(Default)]
struct Tip {
    /// The farthest point from the joint, in the space of the limb.
    end: Vector3,
    points: Vec<Vector3>,
    /// The points in the world in the last step.
    last: Vec<Vector3>,
}

enum Phase {
    Zone {
        asked: bool,
    },
    /// Take the limbs off, away from the start.
    Limbs {
        left: u32,
    },
    Settle {
        time: f32,
    },
    Run,
}

struct Active {
    out: String,
    file: std::io::BufWriter<std::fs::File>,
    seeds: Vec<i64>,
    seed: usize,
    wanted: Vec<Case>,
    /// The cases of this zone.
    cases: Vec<Case>,
    index: usize,
    phase: Phase,
    /// The place of the stage in the world, or `None` before it is made.
    stage: Option<Vector3>,
    jetty: Option<Gd<StaticBody3D>>,
    /// The beam over the water for the rope.
    beam: Option<Gd<StaticBody3D>>,
    start: Start,
    step: usize,
    step_time: f32,
    /// The turn of a stick that spins, in degrees.
    spin: f32,
    tick: u32,
    /// What the bear did since the start of this step of the script.
    seen: Seen,
    tips: [Tip; 4],
    sent: Pad,
    // The film.
    film: u32,
    show_world: bool,
    side: Option<(Gd<SubViewport>, Gd<Camera3D>)>,
    side_at: Vector3,
    side_sign: f32,
    label: Option<Gd<Label>>,
    shot: u32,
    missing: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    air: bool,
    climb: bool,
    tumble: bool,
    swim: bool,
    dive: bool,
    /// The bear went down in a swing.
    low: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pad {
    stick: [f32; 2],
    /// The stick in the world (x, z), for the trace.
    dir: [f32; 2],
    jog: bool,
    jump: bool,
    drop: bool,
    rope: bool,
    climb: f32,
    aim: bool,
    throw: bool,
    x: bool,
    y: bool,
    sew: bool,
}

/// Presses a key of the keyboard, or lets it go.
pub fn send_key(input: &mut Gd<Input>, key: Key, down: bool) {
    let mut e = InputEventKey::new_gd();
    e.set_physical_keycode(key);
    e.set_keycode(key);
    e.set_pressed(down);
    input.parse_input_event(&e);
}

/// The bear course test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfBearCourse {
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-course-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

/// The cases that the command line asks for.
fn wanted_cases() -> Result<Vec<Case>, String> {
    if let Some(text) = arg("script") {
        let mut parts = text.splitn(3, '|');
        let place = parts.next().and_then(|p| parse_place(p.trim()));
        let lost = parts.next().unwrap_or("").trim().to_string();
        let steps = parse_script(parts.next().unwrap_or(""))?;
        return Ok(vec![Case {
            name: "script".into(),
            place: place.ok_or("no such place in --bf-course-script")?,
            lost,
            steps,
        }]);
    }
    let names: Vec<String> = arg("cases").map_or(Vec::new(), |s| {
        s.split(',').map(|n| n.trim().to_string()).collect()
    });
    let mut all = cases();
    all.retain(|c| names.is_empty() || names.iter().any(|n| c.name.starts_with(n.as_str())));
    if all.is_empty() {
        return Err("no case has such a name".into());
    }
    Ok(all)
}

#[godot_api]
impl INode for BfBearCourse {
    fn ready(&mut self) {
        let on = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=bear-course");
        self.base_mut().set_process(on);
        self.base_mut().set_physics_process(on);
        if !on {
            return;
        }
        // After the bear moved, and after the camera moved.
        self.base_mut().set_physics_process_priority(100);
        self.base_mut().set_process_priority(200);
        if let Err(e) = self.start() {
            godot_error!("BfBearCourse: {e}");
            self.base().get_tree().quit_ex().exit_code(1).done();
        }
    }

    fn physics_process(&mut self, delta: f64) {
        let Some(mut a) = self.active.take() else {
            return;
        };
        if self.tick(&mut a, delta as f32) {
            self.active = Some(a);
        } else {
            let _ = a.file.flush();
            for m in &a.missing {
                godot_print!("BfBearCourse: no place for {m}");
            }
            godot_print!("BfBearCourse: done, {}", a.out);
            RenderingServer::singleton().set_render_loop_enabled(true);
            self.base().get_tree().quit();
        }
    }

    fn process(&mut self, _delta: f64) {
        let Some(mut a) = self.active.take() else {
            return;
        };
        if a.film > 0 && matches!(a.phase, Phase::Run) && a.tick > 0 {
            self.film(&mut a);
        }
        self.active = Some(a);
    }
}

impl BfBearCourse {
    fn start(&mut self) -> Result<(), String> {
        let out = arg("out").ok_or("--bf-course-out=DIR is missing")?;
        std::fs::create_dir_all(&out).map_err(|e| format!("{out}: {e}"))?;
        let path = format!("{out}/trace.tsv");
        let file = std::fs::File::create(&path).map_err(|e| format!("{path}: {e}"))?;
        let mut file = std::io::BufWriter::new(file);
        let _ = writeln!(file, "head\t{TICK_HEAD}");
        let _ = writeln!(file, "build\t{}", crate::recorder::build_id());
        let seeds: Vec<i64> = arg("seeds")
            .unwrap_or_else(|| "1,7,42".into())
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        if seeds.is_empty() {
            return Err("no seeds".into());
        }
        let film = arg("film").and_then(|s| s.parse().ok()).unwrap_or(0);
        self.active = Some(Active {
            out,
            file,
            seeds,
            seed: 0,
            wanted: wanted_cases()?,
            cases: Vec::new(),
            index: 0,
            phase: Phase::Zone { asked: false },
            stage: None,
            jetty: None,
            beam: None,
            start: Start {
                at: Vector3::ZERO,
                way: Vector2::new(0.0, 1.0),
            },
            step: 0,
            step_time: 0.0,
            spin: 0.0,
            tick: 0,
            seen: Seen::default(),
            tips: Default::default(),
            sent: Pad::default(),
            film,
            show_world: arg("world").is_some(),
            side: None,
            side_at: Vector3::ZERO,
            side_sign: 1.0,
            label: None,
            shot: 0,
            missing: Vec::new(),
        });
        Ok(())
    }

    fn node(&self, group: &str) -> Option<Gd<Node>> {
        self.base().get_tree().get_first_node_in_group(group)
    }

    fn terrain(&self) -> Option<Gd<BfTerrain>> {
        self.node(TERRAIN_GROUP)?.try_cast().ok()
    }

    fn bear(&self) -> Option<Gd<BfBear>> {
        self.node(BEAR_GROUP)?.try_cast().ok()
    }

    /// One physics step, after the bear moved. Gives false at the end.
    fn tick(&mut self, a: &mut Active, dt: f32) -> bool {
        let (Some(terrain), Some(mut bear)) = (self.terrain(), self.bear()) else {
            return true;
        };
        if let Phase::Zone { asked } = &mut a.phase {
            let busy = {
                let t = terrain.bind();
                t.is_generating() || t.generation_seconds() <= 0.0
            };
            if busy {
                return true;
            }
            if !*asked {
                *asked = true;
                if terrain.bind().current_seed() != a.seeds[a.seed] {
                    terrain.clone().bind_mut().make_zone(a.seeds[a.seed]);
                    return true;
                }
            }
            self.zone_ready(a, &terrain);
            return self.begin_case(a, &terrain, &mut bear);
        }
        self.aim(a);
        match a.phase {
            Phase::Zone { .. } => {}
            Phase::Limbs { left } if left > 0 => a.phase = Phase::Limbs { left: left - 1 },
            Phase::Limbs { .. } => {
                bear.bind_mut().go_to_facing(a.start.at, a.start.way);
                a.phase = Phase::Settle { time: 0.0 };
            }
            Phase::Settle { time } => {
                if !a.show_world || a.cases[a.index].place.real() {
                    // The caves and the rocks come from threads, in real time.
                    Os::singleton().delay_msec(4);
                }
                let time = time + dt;
                a.phase = Phase::Settle { time };
                let full = bear.bind().stamina_part() >= 0.999;
                if time > SETTLE_S.0 && (full || time > SETTLE_S.1) {
                    a.phase = Phase::Run;
                    a.tick = 0;
                    a.seen = Seen::default();
                    a.side_at = self.side_target(a, &bear);
                    let _ = bear.bind_mut().take_events();
                    self.look_at_limbs(a, &bear);
                    let c = &a.cases[a.index];
                    // The touch check writes it beside its finds.
                    bear.set_meta("case", &c.name.to_variant());
                    let _ = writeln!(
                        a.file,
                        "case\t{}\t{:?}\t{}\t{}\t{:.4}\t{:.4}\t{:.4}\t{:.5}\t{:.5}",
                        c.name,
                        c.place,
                        a.seeds[a.seed],
                        if c.lost.is_empty() { "-" } else { &c.lost },
                        a.start.at.x,
                        a.start.at.y,
                        a.start.at.z,
                        a.start.way.x,
                        a.start.way.y,
                    );
                    self.begin_step(a, 0);
                }
            }
            Phase::Run => {
                self.record(a, &mut bear);
                a.tick += 1;
                a.step_time += dt;
                let step = a.cases[a.index].steps[a.step].clone();
                if self.step_done(a, &step, &bear) {
                    if a.step + 1 >= a.cases[a.index].steps.len() {
                        self.send(a, Pad::default());
                        a.index += 1;
                        return self.begin_case(a, &terrain, &mut bear);
                    }
                    self.begin_step(a, a.step + 1);
                } else {
                    a.spin += step.hold.spin * dt;
                    self.send_step(a, &step);
                }
            }
        }
        true
    }

    /// The zone shows: makes the stage (once) and picks the cases.
    fn zone_ready(&mut self, a: &mut Active, terrain: &Gd<BfTerrain>) {
        let first = a.seed == 0;
        let rope = self.node("bf_rope").is_some();
        a.cases = a
            .wanted
            .iter()
            .filter(|c| first || c.place.real())
            // A build with no rope skips the cases of the rope.
            .filter(|c| rope || !c.name.starts_with("rope_"))
            .cloned()
            .collect();
        a.index = 0;
        for mut old in [a.jetty.take(), a.beam.take()].into_iter().flatten() {
            old.queue_free();
        }
        let t = terrain.bind();
        let centre = t.start_point();
        // The stage is over the zone, clear of all ground below it.
        let wide = FIRST_PIECES as f32 * crate::playtest::course::LANE_M;
        let corner = Vector2::new(centre.x - wide * 0.5, centre.y - 10.0);
        if a.stage.is_none() {
            let mut top = f32::MIN;
            for i in 0..40 {
                for k in 0..12 {
                    let x = corner.x + wide * i as f32 / 39.0;
                    let z = corner.y + 4.0 * k as f32;
                    top = top.max(t.height_at(x, z));
                }
            }
            let at = Vector3::new(corner.x, top + STAGE_UP_M, corner.y + 10.0);
            drop(t);
            self.make_stage(a, at);
            a.stage = Some(at);
        } else {
            drop(t);
        }
        for name in ["StaminaRing", "Orb", "DebugOverlay"] {
            let root = self.base().get_tree().get_root();
            let found = root.find_child_ex(name).recursive(true).owned(false).done();
            match found.map(|n| n.try_cast::<CanvasLayer>()) {
                Some(Ok(mut layer)) => layer.set_visible(false),
                // The ring shows itself again, and the orb starts a scene.
                Some(Err(mut node)) => node.queue_free(),
                None => {}
            }
        }
        if let Some(mut o) = self.node(OVERLAY_GROUP) {
            o.set("visible", &false.to_variant());
        }
    }

    /// Puts the bear at the start of the case `a.index`, or goes to the next
    /// zone. Gives false after the last one.
    fn begin_case(
        &mut self,
        a: &mut Active,
        terrain: &Gd<BfTerrain>,
        bear: &mut Gd<BfBear>,
    ) -> bool {
        loop {
            let Some(case) = a.cases.get(a.index).cloned() else {
                a.seed += 1;
                let more = a.wanted.iter().any(|c| c.place.real());
                if a.seed >= a.seeds.len() || !more {
                    return false;
                }
                a.phase = Phase::Zone { asked: false };
                return true;
            };
            let Some(start) = self.find_start(a, terrain, case.place) else {
                a.missing
                    .push(format!("{} (seed {})", case.name, a.seeds[a.seed]));
                a.index += 1;
                continue;
            };
            a.start = start;
            self.show_world(a, case.place.real() || a.show_world);
            let mut b = bear.bind_mut();
            b.restore_limbs();
            if case.lost.is_empty() {
                b.go_to_facing(start.at, start.way);
                a.phase = Phase::Settle { time: 0.0 };
            } else {
                // Away from the start: a bear that stands on its lost limb
                // sews it on.
                let away =
                    a.stage.unwrap_or_default() + Vector3::new(Piece::Drop(1).lane_x(), 0.02, -6.0);
                b.go_to_facing(away, start.way);
                for c in case.lost.chars() {
                    let name = match c {
                        'L' => "LeftArm",
                        'R' => "RightArm",
                        'l' => "LeftLeg",
                        _ => "RightLeg",
                    };
                    b.set_limb(name.into(), false);
                }
                a.phase = Phase::Limbs { left: 3 };
            }
            return true;
        }
    }

    fn find_start(
        &mut self,
        a: &mut Active,
        terrain: &Gd<BfTerrain>,
        place: Place,
    ) -> Option<Start> {
        if let Place::Stage(piece) = place {
            let (up, along) = piece.start();
            let at = a.stage? + Vector3::new(piece.lane_x(), up + 0.01, along);
            return Some(Start {
                at,
                way: Vector2::new(0.0, 1.0),
            });
        }
        let t = terrain.bind();
        let water = matches!(
            place,
            Place::Beach | Place::Offshore | Place::Jetty | Place::JettyWater | Place::JettyBeam
        );
        if water {
            let spot = find_spots(&t).into_iter().find(|s| s.name() == "lake")?;
            let shore = Vector2::new(spot.shore[0], spot.shore[1]);
            let middle = Vector2::new(spot.x, spot.z);
            let on = |p: Vector2, y: f32| Vector3::new(p.x, y, p.y);
            if matches!(place, Place::Jetty | Place::JettyWater | Place::JettyBeam) {
                drop(t);
                // The jetty is 3 m long. It ends at the deep place. It goes
                // far down, so the bear can't swim in under it.
                let back = middle + shore * 1.5;
                if a.jetty.is_none() {
                    let block = Block {
                        size: [2.0, 6.0, 3.0],
                        at: [0.0; 3],
                        pitch: 0.0,
                        roll: 0.0,
                        grip: 1.0,
                    };
                    let turn = Basis::from_axis_angle(Vector3::UP, (-shore.x).atan2(-shore.y));
                    let place = Transform3D::new(turn, on(back, spot.level + JETTY_UP_M - 3.0));
                    a.jetty = Some(self.make_block(&block, place));
                }
                if place == Place::JettyBeam && a.beam.is_none() {
                    let block = Block {
                        size: [2.0, 0.5, 4.0],
                        at: [0.0; 3],
                        pitch: 0.0,
                        roll: 0.0,
                        grip: 1.0,
                    };
                    let turn = Basis::from_axis_angle(Vector3::UP, (-shore.x).atan2(-shore.y));
                    let over = on(middle - shore * 2.6, spot.level + JETTY_UP_M + 4.2);
                    a.beam = Some(self.make_block(&block, Transform3D::new(turn, over)));
                }
                return Some(if place != Place::JettyWater {
                    Start {
                        at: on(middle + shore * 2.4, spot.level + JETTY_UP_M + 0.01),
                        way: -shore,
                    }
                } else {
                    Start {
                        at: on(middle - shore * 1.6, spot.level - 0.15),
                        way: shore,
                    }
                });
            }
            // The edge of the water along the way to the shore.
            let mut edge = spot.shore_m;
            for i in 0..200 {
                let d = i as f32 * 0.1;
                let p = middle + shore * d;
                if t.water_at(p.x, p.y).is_none_or(|w| w.depth < 0.05) {
                    edge = d;
                    break;
                }
            }
            return Some(if place == Place::Beach {
                let p = middle + shore * (edge + 2.2);
                Start {
                    at: on(p, t.height_at(p.x, p.y) + 0.05),
                    way: -shore,
                }
            } else {
                let p = middle + shore * (edge - 2.5).max(0.0);
                Start {
                    at: on(p, spot.level - 0.15),
                    way: shore,
                }
            });
        }
        // The obstacles and the rocks: the place (x, z) and the room.
        let mut things: Vec<[f32; 3]> = t
            .obstacles()
            .iter()
            .map(|o| [o.pos[0], o.pos[2], 6.0])
            .collect();
        if let Some(rocks) = t.rocks() {
            let forms = rocks.forms.iter();
            things.extend(forms.map(|f| [f.origin[0], f.origin[2], f.reach_m + 1.0]));
        }
        let h = |x: f32, z: f32| t.height_at(x, z);
        let dry = |x: f32, z: f32| {
            !t.water_level_at(x, z).is_finite()
                && !t.near_cave(x, t.height_at(x, z), z)
                && !things.iter().any(|p| (p[0] - x).hypot(p[1] - z) < p[2])
        };
        let kind = match place {
            Place::HillDown | Place::HillSide => Place::HillUp,
            p => p,
        };
        let centre = t.start_point();
        let g: Ground = find_ground(kind, [centre.x, centre.y], &h, &dry)?;
        let (mut at, mut way) = (
            Vector2::new(g.at[0], g.at[1]),
            Vector2::new(g.way[0], g.way[1]),
        );
        match place {
            Place::HillDown => {
                at += way * 9.0;
                way = -way;
            }
            Place::HillSide => {
                at += way * 4.5;
                way = Vector2::new(way.y, -way.x);
            }
            _ => {}
        }
        Some(Start {
            at: Vector3::new(at.x, t.height_at(at.x, at.y) + 0.05, at.y),
            way,
        })
    }

    fn begin_step(&mut self, a: &mut Active, index: usize) {
        let step = a.cases[a.index].steps[index].clone();
        a.step = index;
        a.step_time = 0.0;
        a.spin = 0.0;
        a.seen = Seen::default();
        let h = step.hold;
        let label = if step.label.is_empty() {
            "-"
        } else {
            &step.label
        };
        let _ = writeln!(
            a.file,
            "step\t{}\t{index}\t{label}\t{:.0}\t{:.2}\t{}{}{}{}{}",
            a.tick,
            h.angle,
            h.far,
            if h.jog { "g" } else { "" },
            if h.jump { "j" } else { "" },
            if h.drop { "d" } else { "" },
            if h.rope { "r" } else { "" },
            match h.climb {
                c if c > 0.0 => "u",
                c if c < 0.0 => "l",
                _ => "",
            },
        );
        if let Some(mut bear) = self.bear() {
            for (id, off) in LIMBS.iter().zip(h.off) {
                if off > 0.0 {
                    bear.bind_mut().damage_seam(GString::from(id.name()), off);
                }
            }
        }
        self.send_step(a, &step);
    }

    /// Tells if the end of a step came. It also keeps what the bear did.
    fn step_done(&self, a: &mut Active, step: &CourseStep, bear: &Gd<BfBear>) -> bool {
        let state = bear.bind().recorder_state();
        let name = state.get("state").map_or(String::new(), |v| v.to_string());
        let dive = bear.bind().is_diving();
        let swim = name == "swim";
        let climbs = matches!(name.as_str(), "climb" | "slide" | "mantle");
        let feet = !swim && !climbs && name != "tumble" && bear.is_on_floor();
        let s = &mut a.seen;
        s.air |= matches!(name.as_str(), "jump" | "fall");
        s.climb |= climbs;
        s.tumble |= name == "tumble";
        s.swim |= swim;
        s.dive |= dive;
        let v = bear.get_velocity();
        let ahead = v.x * a.start.way.x + v.z * a.start.way.y;
        s.low |= name == "rope" && v.y < -0.3;
        let there = match step.wait {
            Wait::Time => false,
            Wait::Air => s.air,
            Wait::Land => s.air && feet || s.tumble,
            Wait::Climb => climbs,
            Wait::Top => s.climb && feet,
            Wait::Tumble => s.tumble,
            // A bear that did not tumble does not wait for the limit.
            Wait::Up => name != "tumble" && (s.tumble || feet),
            Wait::Swim => swim,
            Wait::Dive => dive,
            Wait::Surf => swim && !dive,
            Wait::Dry => feet,
            Wait::Rope => name == "rope",
            Wait::Rise => name == "rope" && s.low && v.y > 0.5 && ahead > 0.5,
            Wait::Floor => feet,
            Wait::Along(m) => {
                let from = match a.cases[a.index].place {
                    Place::Stage(piece) => {
                        a.stage.unwrap_or_default() + Vector3::new(piece.lane_x(), 0.0, 0.0)
                    }
                    _ => a.start.at,
                };
                let d = bear.get_global_position() - from;
                d.x * a.start.way.x + d.z * a.start.way.y >= m
            }
        };
        there || a.step_time >= step.limit - 1e-4
    }

    fn send_step(&mut self, a: &mut Active, step: &CourseStep) {
        let h = step.hold;
        let turn = (h.angle + a.spin).to_radians();
        // Left of the way (x, z) is the way turned to (z, -x).
        let (sin, cos) = turn.sin_cos();
        let w = a.start.way;
        let dir = Vector2::new(w.x * cos + w.y * sin, w.y * cos - w.x * sin) * h.far;
        let yaw = self
            .node(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .map_or(0.0, |c| c.get_global_rotation().y);
        self.send(
            a,
            Pad {
                stick: stick_for([dir.x, dir.y], yaw),
                dir: [dir.x, dir.y],
                jog: h.jog,
                jump: h.jump,
                drop: h.drop,
                rope: h.rope,
                climb: h.climb,
                aim: h.aim,
                throw: h.throw,
                x: h.x,
                y: h.y,
                sew: h.sew,
            },
        );
    }

    /// Sends the changes of the pad to Godot, as a gamepad does.
    fn send(&self, a: &mut Active, pad: Pad) {
        let mut input = Input::singleton();
        for (axis, value, old) in [
            (JoyAxis::LEFT_X, pad.stick[0], a.sent.stick[0]),
            (JoyAxis::LEFT_Y, pad.stick[1], a.sent.stick[1]),
            (
                JoyAxis::TRIGGER_RIGHT,
                f32::from(pad.throw),
                f32::from(a.sent.throw),
            ),
            (
                JoyAxis::TRIGGER_LEFT,
                f32::from(pad.aim),
                f32::from(a.sent.aim),
            ),
        ] {
            if (value - old).abs() > 1e-4 {
                let mut e = InputEventJoypadMotion::new_gd();
                e.set_device(0);
                e.set_axis(axis);
                e.set_axis_value(value);
                input.parse_input_event(&e);
            }
        }
        for (button, down, old) in [
            (JoyButton::A, pad.jump, a.sent.jump),
            (JoyButton::B, pad.drop, a.sent.drop),
            (JoyButton::X, pad.x, a.sent.x),
            (JoyButton::Y, pad.y, a.sent.y),
            (JoyButton::LEFT_SHOULDER, pad.sew, a.sent.sew),
            (JoyButton::RIGHT_SHOULDER, pad.jog, a.sent.jog),
        ] {
            if down != old {
                let mut e = InputEventJoypadButton::new_gd();
                e.set_device(0);
                e.set_button_index(button);
                e.set_pressed(down);
                input.parse_input_event(&e);
            }
        }
        for (key, down, old) in [
            (Key::R, pad.rope, a.sent.rope),
            (Key::E, pad.climb > 0.0, a.sent.climb > 0.0),
            (Key::Q, pad.climb < 0.0, a.sent.climb < 0.0),
        ] {
            if down != old {
                send_key(&mut input, key, down);
            }
        }
        a.sent = pad;
    }

    /// Keeps the play camera behind the way of the case. A fixed look gives
    /// the same stick for the same way in each build.
    fn aim(&self, a: &Active) {
        let Some(mut camera) = self
            .node(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast::<BfFollowCamera>().ok())
        else {
            return;
        };
        let yaw = (-a.start.way.x).atan2(-a.start.way.y);
        let case = a.cases.get(a.index);
        let look = case.and_then(|c| c.steps.get(a.step)?.hold.look);
        camera
            .bind_mut()
            .set_look(yaw, look.unwrap_or(16.0).to_radians());
    }
}

// The trace.
impl BfBearCourse {
    /// The node that shows a part now: of the ragdoll in a tumble, else of
    /// the model.
    fn part(bear: &Gd<BfBear>, id: PartId) -> Option<Gd<Node3D>> {
        let find = |under: &str| -> Option<Gd<Node3D>> {
            let root = bear.get_node_or_null(under)?;
            root.find_child_ex(id.name())
                .recursive(true)
                .owned(false)
                .done()?
                .try_cast::<Node3D>()
                .ok()
        };
        if bear.bind().is_tumbling() {
            // The ears are meshes on the head of the ragdoll.
            let node = find("Ragdoll")?;
            let mesh = node
                .get_children()
                .iter_shared()
                .find_map(|c| c.try_cast::<MeshInstance3D>().ok());
            return Some(mesh.map_or(node, |m| m.upcast()));
        }
        find("Model").filter(|n| n.is_visible())
    }

    /// Where the shader of the model shows a point of a limb: the limb bends
    /// in an arc and the foot turns around its end. The same sums as in
    /// `vertex()` of the shader in `bear_model.rs`. A model with no such
    /// values shows the point where it is.
    fn shown(node: &Gd<Node3D>) -> impl Fn(Vector3) -> Vector3 {
        let material = node
            .clone()
            .try_cast::<MeshInstance3D>()
            .ok()
            .and_then(|m| m.get_active_material(0))
            .and_then(|m| m.try_cast::<ShaderMaterial>().ok());
        let read = |name: &str| material.as_ref().map(|m| m.get_shader_parameter(name));
        let number = |name: &str, or: f32| {
            read(name)
                .and_then(|v| v.try_to::<f32>().ok())
                .unwrap_or(or)
        };
        let vector = |name: &str| read(name).and_then(|v| v.try_to::<Vector3>().ok());
        let (angle, ankle) = (number("bend_angle", 0.0), number("bend_ankle", 0.0));
        let length = number("bend_length", 1.0).max(1e-4);
        let (along, side) = (vector("bend_along"), vector("bend_side"));
        let turn = read("end_turn").and_then(|v| v.try_to::<Vector4>().ok());
        let at = vector("end_at");
        let ease = |from: f32, to: f32, x: f32| {
            let e = ((x - from) / (to - from)).clamp(0.0, 1.0);
            e * e * (3.0 - 2.0 * e)
        };
        move |mut p| {
            let Some(along) = along else {
                return p;
            };
            let t = p.dot(along) / length;
            if let (Some(side), true) = (side, angle != 0.0) {
                let inside = t.clamp(0.0, 0.86);
                let k = angle / 0.86;
                let r = length / k;
                let mut h = k * (inside - 0.43);
                let x = r * (h.sin() + (angle * 0.5).sin());
                let y = r * (h.cos() - (angle * 0.5).cos());
                let third = along.cross(side);
                h *= 1.0 - ankle * ease(0.55, 0.86, t);
                let dir = along * h.cos() - side * h.sin();
                let out = side * h.cos() + along * h.sin();
                p = along * x
                    + side * y
                    + dir * ((t - inside) * length)
                    + out * side.dot(p)
                    + third * third.dot(p);
            }
            if let (Some(q), Some(at)) = (turn, at) {
                let e = ease(0.62, 0.92, t);
                let q = Quaternion::new(q.x * e, q.y * e, q.z * e, 1.0 + (q.w - 1.0) * e);
                p = at + q.normalized() * (p - at);
            }
            p
        }
    }

    /// Finds the end of each limb from its mesh.
    fn look_at_limbs(&self, a: &mut Active, bear: &Gd<BfBear>) {
        for (tip, id) in a.tips.iter_mut().zip(LIMBS) {
            *tip = Tip::default();
            let Some(mesh) = Self::part(bear, id)
                .and_then(|n| n.try_cast::<MeshInstance3D>().ok())
                .and_then(|m| m.get_mesh())
            else {
                continue;
            };
            let arrays = mesh.surface_get_arrays(0);
            let Some(points) = arrays
                .get(ArrayType::VERTEX.ord() as usize)
                .and_then(|v| v.try_to::<PackedVector3Array>().ok())
            else {
                continue;
            };
            let points = points.as_slice();
            let far = points.iter().map(|p| p.length()).fold(0.0, f32::max);
            let end: Vec<Vector3> = points
                .iter()
                .copied()
                .filter(|p| p.length() > 0.94 * far)
                .collect();
            let sum = end.iter().fold(Vector3::ZERO, |s, p| s + *p);
            tip.end = sum / end.len().max(1) as f32;
            let near: Vec<Vector3> = points
                .iter()
                .copied()
                .filter(|p| p.length() > 0.7 * far)
                .collect();
            let every = (near.len() / 60).max(1);
            tip.points = near.into_iter().step_by(every).collect();
        }
    }

    /// Writes one physics step.
    fn record(&self, a: &mut Active, bear: &mut Gd<BfBear>) {
        for e in bear.bind_mut().take_events().as_slice() {
            let _ = writeln!(a.file, "event\t{}\t{e}", a.tick);
        }
        let (state, stamina, dive) = {
            let b = bear.bind();
            let s = b.recorder_state();
            let name = s
                .get("state")
                .map_or_else(|| "?".to_string(), |v| v.to_string());
            (name, b.stamina_part(), b.is_diving())
        };
        let model = bear
            .get_node_or_null("Model")
            .and_then(|n| n.try_cast::<Node3D>().ok());
        let yaw = model.map_or(0.0, |m| {
            let f = m.get_global_transform().basis.col_c();
            f.x.atan2(f.z)
        });
        let p = bear.get_global_position();
        let v = bear.get_velocity();
        let cam = self
            .node(FOLLOW_CAMERA_GROUP)
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .map_or(Vector3::ZERO, |c| c.get_global_position());
        let mut line = format!("t\t{}\t{state}", a.tick);
        for on in [bear.is_on_floor(), state == "swim", dive] {
            let _ = write!(line, "\t{}", u8::from(on));
        }
        let mut put = |values: &[f32]| {
            for x in values {
                let _ = write!(line, "\t{x:.5}");
            }
        };
        put(&[p.x, p.y, p.z, v.x, v.y, v.z, yaw, stamina]);
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        put(&[
            a.sent.dir[0],
            a.sent.dir[1],
            on(a.sent.jog),
            on(a.sent.jump),
            on(a.sent.drop),
            cam.x,
            cam.y,
            cam.z,
        ]);
        for id in PartId::ALL {
            match Self::part(bear, id) {
                Some(n) => {
                    let t = n.get_global_transform();
                    let q = t.basis.orthonormalized().get_quaternion();
                    let o = t.origin;
                    put(&[
                        1.0,
                        o.x,
                        o.y,
                        o.z,
                        q.x,
                        q.y,
                        q.z,
                        q.w,
                        t.basis.col_b().length(),
                    ]);
                }
                None => put(&[0.0; 9]),
            }
        }
        for (i, id) in LIMBS.into_iter().enumerate() {
            let found = Self::part(bear, id).filter(|_| !a.tips[i].points.is_empty());
            let Some(node) = found else {
                put(&[0.0, 0.0, 0.0, 9.0, 0.0]);
                a.tips[i].last.clear();
                continue;
            };
            let t = node.get_global_transform();
            let tip = &mut a.tips[i];
            let shown = Self::shown(&node);
            let end = t * shown(tip.end);
            let now: Vec<Vector3> = tip.points.iter().map(|p| t * shown(*p)).collect();
            let (mut room, mut slid) = (9.0, 0.0);
            if let Some((point, normal)) = self.surface(bear, t.origin, end) {
                let height = |q: &Vector3| (*q - point).dot(normal);
                let low =
                    (0..now.len()).min_by(|&x, &y| height(&now[x]).total_cmp(&height(&now[y])));
                if let Some(k) = low {
                    room = height(&now[k]);
                    if let Some(before) = tip.last.get(k) {
                        let d = now[k] - *before;
                        slid = (d - normal * d.dot(normal)).length();
                    }
                }
            }
            tip.last = now;
            put(&[end.x, end.y, end.z, room, slid]);
        }
        let _ = writeln!(a.file, "{line}");
    }

    /// The surface that a limb points at: a ray from its joint past its end.
    fn surface(
        &self,
        bear: &Gd<BfBear>,
        joint: Vector3,
        end: Vector3,
    ) -> Option<(Vector3, Vector3)> {
        let along = end - joint;
        let to = end + along.try_normalized()? * 0.12;
        let mut query = PhysicsRayQueryParameters3D::create(joint, to)?;
        query.set_collision_mask(!BEAR_PARTS_LAYER);
        let mut leave = Array::<Rid>::new();
        leave.push(bear.get_rid());
        query.set_exclude(&leave);
        query.set_hit_back_faces(false);
        let mut space = bear.get_world_3d()?.get_direct_space_state()?;
        let hit = space.intersect_ray(&query);
        let point = hit.get("position")?.try_to::<Vector3>().ok()?;
        let normal = hit.get("normal")?.try_to::<Vector3>().ok()?;
        Some((point, normal))
    }
}

// The stage and the film.
impl BfBearCourse {
    fn make_stage(&mut self, a: &mut Active, at: Vector3) {
        let wide = PIECES.len() as f32 * crate::playtest::course::LANE_M;
        let floor = Block {
            size: [wide + 40.0, 1.0, 70.0],
            at: [0.5 * wide, -0.5, 8.0],
            pitch: 0.0,
            roll: 0.0,
            grip: 1.0,
        };
        self.make_block(&floor, Transform3D::IDENTITY.translated(at));
        for piece in PIECES {
            let lane = at + Vector3::new(piece.lane_x(), 0.0, 0.0);
            for b in piece.boxes() {
                self.make_block(&b, Transform3D::IDENTITY.translated(lane));
            }
        }
        if a.film > 0 {
            self.make_cameras(a);
        }
    }

    /// Makes a solid box. `place` moves the space of its lane.
    fn make_block(&mut self, b: &Block, place: Transform3D) -> Gd<StaticBody3D> {
        let size = Vector3::new(b.size[0], b.size[1], b.size[2]);
        let mut mesh = BoxMesh::new_gd();
        mesh.set_size(size);
        mesh.set_material(&grid_material());
        let mut view = MeshInstance3D::new_alloc();
        view.set_mesh(&mesh);
        let mut form = BoxShape3D::new_gd();
        form.set_size(size);
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&form);
        let mut body = StaticBody3D::new_alloc();
        body.set_meta(crate::bear::GRIP_META, &b.grip.to_variant());
        body.set_meta(crate::bear::SOFT_META, &0.0_f32.to_variant());
        body.add_child(&view);
        body.add_child(&shape);
        self.base_mut().add_child(&body);
        let basis = Basis::from_axis_angle(Vector3::RIGHT, -b.pitch.to_radians())
            * Basis::from_axis_angle(Vector3::BACK, b.roll.to_radians());
        let at = Vector3::new(b.at[0], b.at[1], b.at[2]);
        body.set_global_transform(place * Transform3D::new(basis, at));
        body
    }

    fn make_cameras(&mut self, a: &mut Active) {
        let mut view = SubViewport::new_alloc();
        view.set_size(VIEW);
        view.set_update_mode(UpdateMode::ALWAYS);
        let mut camera = Camera3D::new_alloc();
        camera.set_fov(34.0);
        camera.set_near(0.03);
        camera.set_far(400.0);
        view.add_child(&camera);
        self.base_mut().add_child(&view);
        camera.make_current();
        a.side = Some((view, camera));
        // The side camera stands at the side of the sun.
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
            .map_or(1.0, |l| l.get_global_transform().basis.col_c().x);
        a.side_sign = if sun < 0.0 { -1.0 } else { 1.0 };
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(120);
        let mut label = Label::new_alloc();
        label.set_position(Vector2::new(8.0, 4.0));
        label.add_theme_font_size_override("font_size", 17);
        label.add_theme_color_override("font_outline_color", Color::from_rgb(0.0, 0.0, 0.0));
        label.add_theme_constant_override("outline_size", 6);
        layer.add_child(&label);
        self.base_mut().add_child(&layer);
        a.label = Some(label);
        RenderingServer::singleton().set_render_loop_enabled(false);
        for dir in ["play", "side"] {
            let _ = std::fs::create_dir_all(format!("{}/{dir}", a.out));
        }
    }

    /// Shows or hides the zone, so a film of the stage is quick to draw.
    fn show_world(&self, a: &Active, show: bool) {
        if a.film == 0 {
            return;
        }
        let root = self.base().get_tree().get_root();
        for name in [
            "Terrain",
            "Water",
            "Caves",
            "CaveWater",
            "SmokeEdge",
            "Obstacles",
            "Scatter",
            "Rocks",
            "Giants",
        ] {
            let found = root.find_child_ex(name).recursive(true).owned(false).done();
            if let Some(Ok(mut n)) = found.map(|n| n.try_cast::<Node3D>()) {
                n.set_visible(show);
            }
        }
    }

    /// The point that the side camera looks at.
    fn side_target(&self, a: &Active, bear: &Gd<BfBear>) -> Vector3 {
        let _ = a;
        let at = Self::part(bear, PartId::Body).map(|n| n.get_global_position());
        at.unwrap_or(bear.get_global_position() + Vector3::new(0.0, 0.2, 0.0))
    }

    /// Draws and saves the step that just ran.
    fn film(&mut self, a: &mut Active) {
        let Some(bear) = self.bear() else {
            return;
        };
        let target = self.side_target(a, &bear);
        // The camera follows softly, so the bounce of the body shows.
        let k = Vector3::new(0.5, 0.14, 0.5);
        a.side_at += (target - a.side_at) * k;
        let far = (target - a.side_at).length();
        if far > 0.2 {
            a.side_at = target + (a.side_at - target) * (0.2 / far);
        }
        let Some((view, camera)) = &mut a.side else {
            return;
        };
        let w = a.start.way;
        let forward = Vector3::new(w.x, 0.0, w.y);
        let side = Vector3::new(w.y, 0.0, -w.x) * a.side_sign;
        let number = |name| arg(name).and_then(|s| s.parse::<f32>().ok());
        let near = number("near").unwrap_or(1.0);
        let forward = forward * (1.0 - number("ahead").unwrap_or(0.0) / 0.32);
        let eye = a.side_at + (side * 1.45 - forward * 0.32 + Vector3::new(0.0, 0.2, 0.0)) * near;
        camera.look_at_from_position(eye, a.side_at);
        // The engine moves a camera at the end of the frame, after this draw.
        // Without this, both pictures are one step behind the bear.
        camera.force_update_transform();
        let play = self.base().get_viewport().and_then(|v| v.get_camera_3d());
        if let Some(mut play) = play {
            play.force_update_transform();
        }
        if !a.tick.is_multiple_of(a.film) {
            return;
        }
        let case = &a.cases[a.index];
        let step = &case.steps[a.step.min(case.steps.len() - 1)];
        let state = bear
            .bind()
            .recorder_state()
            .get("state")
            .map_or(String::new(), |v| v.to_string());
        if let Some(label) = &mut a.label {
            let h = step.hold;
            let mut keys = if h.far > 0.0 {
                format!("stick {:+.0}", h.angle + a.spin)
            } else {
                "no stick".to_string()
            };
            for (on, name) in [
                (h.jog, " jog"),
                (h.jump, " JUMP"),
                (h.drop, " DROP"),
                (h.rope, " ROPE"),
                (h.climb > 0.0, " up"),
                (h.climb < 0.0, " down"),
                (h.sew, " LB"),
                (h.throw, " RT"),
                (h.x, " X"),
                (h.y, " Y"),
            ] {
                if on {
                    keys.push_str(name);
                }
            }
            let bear_now = bear.bind();
            if let Some(way) = bear_now.sew_way().or(bear_now.left_rope()) {
                keys = format!("{keys}  {way}");
            }
            let v = bear.get_velocity();
            label.set_text(&format!(
                "{}  {:.2} s  {state}  {:.1} m/s\n{keys}",
                case.name,
                a.tick as f32 / 60.0,
                v.length(),
            ));
        }
        RenderingServer::singleton().force_draw();
        let root = self.base().get_tree().get_root();
        let name = format!("s{}-{}", a.seeds[a.seed], case.name);
        let shot = a.tick / a.film;
        for (dir, texture) in [
            ("play", root.get_texture().map(|t| t.upcast::<Texture2D>())),
            ("side", view.get_texture().map(|t| t.upcast::<Texture2D>())),
        ] {
            let folder = format!("{}/{dir}/{name}", a.out);
            let _ = std::fs::create_dir_all(&folder);
            if let Some(image) = texture.and_then(|t| t.get_image()) {
                let path = format!("{folder}/{shot:04}.jpg");
                image.save_jpg_ex(&path).quality(0.9).done();
            }
        }
        a.shot += 1;
    }
}

/// A plain material with lines each 0.25 m and thicker lines each metre, so
/// that a foot that slides shows.
fn grid_material() -> Gd<StandardMaterial3D> {
    const N: i32 = 128;
    let mut bytes = Vec::with_capacity((N * N * 3) as usize);
    for y in 0..N {
        for x in 0..N {
            let metre = x < 2 || y < 2;
            let quarter = x % (N / 4) == 0 || y % (N / 4) == 0;
            let odd = ((x / (N / 2)) + (y / (N / 2))) % 2 == 0;
            let c: [u8; 3] = if metre {
                [70, 78, 92]
            } else if quarter {
                [128, 134, 142]
            } else if odd {
                [176, 178, 178]
            } else {
                [164, 167, 170]
            };
            bytes.extend_from_slice(&c);
        }
    }
    let mut material = StandardMaterial3D::new_gd();
    material.set_roughness(1.0);
    let image = Image::create_from_data(N, N, false, Format::RGB8, &PackedByteArray::from(bytes));
    if let Some(mut image) = image {
        let _ = image.generate_mipmaps();
        if let Some(texture) = ImageTexture::create_from_image(&image) {
            material.set_texture(TextureParam::ALBEDO, &texture);
        }
    }
    material.set_flag(Flags::UV1_USE_TRIPLANAR, true);
    material.set_flag(Flags::UV1_USE_WORLD_TRIPLANAR, true);
    material
}

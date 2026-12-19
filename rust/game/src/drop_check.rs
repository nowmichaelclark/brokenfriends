//! The drop check (the cave rework, 2026-12-19): drops the bear into
//! each drop hole and sinkhole of a zone and checks that it goes down
//! the shaft, comes to rest on a floor (it may roll on from the place
//! under the hole), and never goes through the floor. No window needed.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=drop-check --bf-drop-seeds=1,7,12,42`
//!
//! `--bf-drop-out=FILE` writes the report (Markdown). The exit code is 1
//! if a check fails.

use crate::bear::BEAR_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use bf_worldgen::caves::MouthKind;
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// The longest wait for a landing, in seconds.
const MAX_WAIT_S: f32 = 30.0;
/// The bear is at rest when its speed stays below this for `REST_S`.
const REST_SPEED: f32 = 0.4;
const REST_S: f32 = 1.5;
/// The bear rests at most this far above the floor under it, in m.
const MAX_ABOVE_FLOOR_M: f32 = 1.5;
/// The bear is never more than this below the floor, in metres.
const MAX_BELOW_FLOOR_M: f32 = 0.6;
/// The bear must end at least this part of the fall below the hole.
const MIN_DOWN_PART: f32 = 0.5;

/// One hole to test: (x, ground y, z), the floor under it, a name.
struct Hole {
    pos: Vector3,
    floor: f32,
    name: String,
}

enum Stage {
    Zone {
        requested: bool,
    },
    /// `through`: the deepest that the bear went under the floor at its
    /// place.
    Fall {
        t: f32,
        rest: f32,
        through: f32,
    },
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    holes: Vec<Hole>,
    hole_index: usize,
    stage: Stage,
    report: String,
    failures: u32,
    tested: u32,
    out: Option<String>,
}

/// The drop check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfDropCheck {
    pending: bool,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-drop-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfDropCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=drop-check");
    }

    fn process(&mut self, delta: f64) {
        if self.active.is_none() {
            if self.pending {
                self.try_start();
            }
            return;
        }
        self.step(delta as f32);
    }
}

impl BfDropCheck {
    fn node(&self, group: &str) -> Option<Gd<Node>> {
        self.base().get_tree().get_first_node_in_group(group)
    }

    fn try_start(&mut self) {
        let Some(mut terrain) = self.node(TERRAIN_GROUP) else {
            return;
        };
        let ready = !terrain.call("is_generating", &[]).booleanize()
            && terrain.call("generation_seconds", &[]).to::<f32>() > 0.0;
        if !ready {
            return;
        }
        self.pending = false;
        let seeds: Vec<i64> = arg("seeds")
            .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
            .filter(|v: &Vec<i64>| !v.is_empty())
            .unwrap_or_else(|| vec![1, 7, 42]);
        godot_print!("BfDropCheck: start, seeds {seeds:?}");
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            holes: Vec::new(),
            hole_index: 0,
            stage: Stage::Zone { requested: false },
            report: String::from("# Drop check\n"),
            failures: 0,
            tested: 0,
            out: arg("out"),
        });
    }

    fn step(&mut self, delta: f32) {
        let (Some(mut terrain), Some(mut bear)) = (self.node(TERRAIN_GROUP), self.node(BEAR_GROUP))
        else {
            self.finish();
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        let state = bear.call("recorder_state", &[]).to::<VarDictionary>();
        let pos = state
            .get("pos")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .unwrap_or_default();
        let speed = state
            .get("speed")
            .and_then(|v| v.try_to::<f32>().ok())
            .unwrap_or(0.0);
        let limbs = state
            .get("limbs")
            .and_then(|v| v.try_to::<i64>().ok())
            .unwrap_or(0);
        let Some(a) = &mut self.active else {
            return;
        };
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    a.holes = terrain
                        .clone()
                        .try_cast::<BfTerrain>()
                        .ok()
                        .map(|t| holes(&t.bind()))
                        .unwrap_or_default();
                    let _ = writeln!(a.report, "\n## Seed {seed}: {} holes\n", a.holes.len());
                    a.hole_index = 0;
                    self.start_hole(&mut bear);
                } else if !generating && !*requested {
                    *requested = true;
                    if current_seed != seed {
                        terrain.call("make_zone", &[seed.to_variant()]);
                    }
                }
            }
            Stage::Fall { t, rest, through } => {
                let before = *t;
                *t += delta;
                if arg("trace").is_some() && (before * 2.0).floor() != (*t * 2.0).floor() {
                    let st = state
                        .get("state")
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    godot_print!(
                        "BfDropCheck: hole {} t {:.1} pos ({:.1}, {:.1}, {:.1}) speed {speed:.1} {st}",
                        a.hole_index,
                        *t,
                        pos.x,
                        pos.y,
                        pos.z
                    );
                }
                let floor_here = terrain
                    .call(
                        "floor_at",
                        &[
                            pos.x.to_variant(),
                            (pos.y + 0.3).to_variant(),
                            pos.z.to_variant(),
                        ],
                    )
                    .to::<f32>();
                if floor_here.is_finite() {
                    *through = through.max(floor_here - pos.y);
                }
                if speed < REST_SPEED && *t > 1.0 {
                    *rest += delta;
                } else {
                    *rest = 0.0;
                }
                if *rest < REST_S && *t < MAX_WAIT_S {
                    return;
                }
                let (t, through) = (*t, *through);
                let h = &a.holes[a.hole_index];
                let fall = h.pos.y - h.floor;
                let above = pos.y - floor_here;
                let down = h.pos.y - pos.y;
                let ok = above <= MAX_ABOVE_FLOOR_M
                    && through <= MAX_BELOW_FLOOR_M
                    && down >= fall * MIN_DOWN_PART;
                if !ok {
                    a.failures += 1;
                }
                a.tested += 1;
                let _ = writeln!(
                    a.report,
                    "- {}: {}: a fall of {fall:.0} m to the floor under the hole; at rest after {t:.1} s, {down:.0} m below the hole and {:.1} m from it, {above:.2} m above the floor there, at most {:.2} m through a floor, {limbs} limbs",
                    if ok { "ok" } else { "FAIL" },
                    h.name,
                    (pos.x - h.pos.x).hypot(pos.z - h.pos.z),
                    through.max(0.0),
                );
                a.hole_index += 1;
                self.start_hole(&mut bear);
            }
        }
    }

    /// Drops the bear into the next hole, or goes to the next seed.
    fn start_hole(&mut self, bear: &mut Gd<Node>) {
        let Some(a) = &mut self.active else {
            return;
        };
        if a.hole_index >= a.holes.len() {
            a.seed_index += 1;
            if a.seed_index >= a.seeds.len() {
                self.finish();
                return;
            }
            a.stage = Stage::Zone { requested: false };
            return;
        }
        let h = &a.holes[a.hole_index];
        // A new bear for each hole: all limbs back.
        bear.call("restore_limbs", &[]);
        bear.call(
            "go_to",
            &[Vector3::new(h.pos.x, h.pos.y + 1.0, h.pos.z).to_variant()],
        );
        bear.call(
            "set_test_input",
            &[Vector2::ZERO.to_variant(), false.to_variant()],
        );
        a.stage = Stage::Fall {
            t: 0.0,
            rest: 0.0,
            through: f32::NEG_INFINITY,
        };
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        godot_print!("BfDropCheck: {}", a.report);
        godot_print!("BfDropCheck: {} holes, {} failure(s)", a.tested, a.failures);
        if let Some(path) = &a.out {
            let _ = std::fs::write(path, &a.report);
        }
        if let Some(mut bear) = self.node(BEAR_GROUP) {
            bear.call("clear_test_input", &[]);
        }
        let code = i32::from(a.failures > 0);
        self.base().get_tree().quit_ex().exit_code(code).done();
    }
}

/// The drop holes and the sinkholes of the zone, with the floor under
/// each one.
fn holes(terrain: &BfTerrain) -> Vec<Hole> {
    let Some(world) = terrain.cave_world() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sys in &world.caves.systems {
        for (mi, m) in sys.mouths.iter().enumerate() {
            if m.kind != MouthKind::Sinkhole {
                continue;
            }
            let from = [m.pos[0], m.pos[1] - 0.5, m.pos[2]];
            let Some(floor) = world.caves.floor_below(&world.ground, from, 800.0) else {
                continue;
            };
            let kind = if sys.drop == Some(mi) {
                "drop hole"
            } else {
                "sinkhole"
            };
            out.push(Hole {
                pos: Vector3::new(m.pos[0], m.pos[1], m.pos[2]),
                floor,
                name: format!(
                    "{kind} of system {}, {:.1} m wide, at ({:.0}, {:.0}, {:.0})",
                    sys.index,
                    m.radius_m * 2.0,
                    m.pos[0],
                    m.pos[1],
                    m.pos[2]
                ),
            });
        }
    }
    out
}

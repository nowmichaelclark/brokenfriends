//! The smoke cave check (2026-12-20): puts the bear in the cave rooms
//! that lie past the smoke front, and checks that it takes no smoke
//! there. Then it puts the bear on the ground over one such room, in the
//! smoke, and checks that the smoke counts there. No window needed.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=smoke-cave --bf-smokecave-seeds=1,7,12,42`
//!
//! `--bf-smokecave-out=FILE` writes the report (Markdown). The exit code
//! is 1 if a check fails, or if a seed has no room past the front.

use crate::bear::BEAR_GROUP;
use crate::smoke_edge::SMOKE_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// How long the bear stays in each place, in seconds.
const STAY_S: f32 = 6.0;
/// A room counts as past the front when its middle is this far past it.
const PAST_FRONT_M: f32 = 30.0;
/// The most rooms to test on one seed.
const ROOMS_MAX: usize = 4;

/// One place to test.
struct Spot {
    pos: Vector3,
    /// True for the place on the ground in the smoke (the control).
    in_smoke: bool,
    name: String,
}

enum Stage {
    Zone { requested: bool },
    Stay { t: f32 },
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    spots: Vec<Spot>,
    spot_index: usize,
    stage: Stage,
    report: String,
    failures: u32,
    tested: u32,
    out: Option<String>,
}

/// The smoke cave check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfSmokeCaveCheck {
    pending: bool,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-smokecave-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfSmokeCaveCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=smoke-cave");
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

impl BfSmokeCaveCheck {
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
        godot_print!("BfSmokeCaveCheck: start, seeds {seeds:?}");
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            spots: Vec::new(),
            spot_index: 0,
            stage: Stage::Zone { requested: false },
            report: String::from("# Smoke cave check\n"),
            failures: 0,
            tested: 0,
            out: arg("out"),
        });
    }

    fn step(&mut self, delta: f32) {
        let (Some(mut terrain), Some(mut bear), Some(mut smoke)) = (
            self.node(TERRAIN_GROUP),
            self.node(BEAR_GROUP),
            self.node(SMOKE_GROUP),
        ) else {
            self.finish();
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let current_seed = terrain.call("current_seed", &[]).to::<i64>();
        let caves_node = self.node(crate::caves::CAVES_GROUP);
        let Some(a) = &mut self.active else {
            return;
        };
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    a.spots = terrain
                        .clone()
                        .try_cast::<BfTerrain>()
                        .ok()
                        .map(|t| spots(&t.bind(), &smoke))
                        .unwrap_or_default();
                    let rooms = a.spots.iter().filter(|s| !s.in_smoke).count();
                    let _ = writeln!(
                        a.report,
                        "\n## Seed {seed}: {rooms} rooms past the smoke front\n"
                    );
                    if rooms == 0 {
                        a.failures += 1;
                        let _ = writeln!(a.report, "- FAIL: no room past the front to test");
                    }
                    a.spot_index = 0;
                    self.start_spot(&mut bear, &mut smoke);
                } else if !generating && !*requested {
                    *requested = true;
                    if current_seed != seed {
                        terrain.call("make_zone", &[seed.to_variant()]);
                    }
                }
            }
            Stage::Stay { t } => {
                let before = *t;
                *t += delta;
                if arg("trace").is_some()
                    && (*t < 0.3 || (before * 2.0).floor() != (*t * 2.0).floor())
                {
                    let state = bear.call("recorder_state", &[]).to::<VarDictionary>();
                    let p = state
                        .get("pos")
                        .and_then(|v| v.try_to::<Vector3>().ok())
                        .unwrap_or_default();
                    let cave = caves_node
                        .clone()
                        .and_then(|n| n.try_cast::<crate::caves::BfCaves>().ok())
                        .map(|c| c.bind().is_in_cave(p));
                    godot_print!(
                        "BfSmokeCaveCheck: t {:.1} pos ({:.1}, {:.1}, {:.1}) depth {:.1} seconds {:.1} in cave {cave:?}",
                        *t,
                        p.x,
                        p.y,
                        p.z,
                        smoke.call("depth_m", &[]).to::<f32>(),
                        smoke.call("smoke_seconds", &[]).to::<f32>(),
                    );
                }
                if *t < STAY_S {
                    return;
                }
                let seconds = smoke.call("smoke_seconds", &[]).to::<f32>();
                let danger = smoke.call("danger", &[]).to::<f32>();
                let state = bear.call("recorder_state", &[]).to::<VarDictionary>();
                let pos = state
                    .get("pos")
                    .and_then(|v| v.try_to::<Vector3>().ok())
                    .unwrap_or_default();
                let s = &a.spots[a.spot_index];
                let r = (pos.x * pos.x + pos.z * pos.z).sqrt();
                let front = smoke
                    .call("front_m_at", &[pos.z.atan2(pos.x).to_variant()])
                    .to::<f32>();
                // In the smoke, the bear either counts smoke time or the
                // smoke kills it and it starts again far away.
                let moved = (pos.x - s.pos.x).hypot(pos.z - s.pos.z);
                let ok = if s.in_smoke {
                    seconds > 0.5 || moved > 50.0
                } else {
                    seconds == 0.0 && danger == 0.0
                };
                if !ok {
                    a.failures += 1;
                }
                a.tested += 1;
                let _ = writeln!(
                    a.report,
                    "- {}: {}: after {STAY_S:.0} s the bear is {:.0} m past the front (at {:.0}, {:.0}, {:.0}, {moved:.0} m from the place); smoke time {seconds:.1} s, danger {danger:.2}{}",
                    if ok { "ok" } else { "FAIL" },
                    s.name,
                    r - front,
                    pos.x,
                    pos.y,
                    pos.z,
                    if s.in_smoke && moved > 50.0 {
                        "; the smoke killed the bear and it started again"
                    } else {
                        ""
                    },
                );
                a.spot_index += 1;
                self.start_spot(&mut bear, &mut smoke);
            }
        }
    }

    /// Puts the bear in the next place, or goes to the next seed.
    fn start_spot(&mut self, bear: &mut Gd<Node>, smoke: &mut Gd<Node>) {
        let caves_node = self.node(crate::caves::CAVES_GROUP);
        let terrain_node = self.node(TERRAIN_GROUP);
        let Some(a) = &mut self.active else {
            return;
        };
        if a.spot_index >= a.spots.len() {
            a.seed_index += 1;
            if a.seed_index >= a.seeds.len() {
                self.finish();
                return;
            }
            a.stage = Stage::Zone { requested: false };
            return;
        }
        let s = &a.spots[a.spot_index];
        if arg("trace").is_some() {
            let cave = caves_node
                .and_then(|n| n.try_cast::<crate::caves::BfCaves>().ok())
                .map(|c| c.bind().is_in_cave(s.pos));
            let ground = terrain_node
                .map(|mut t| {
                    t.call("height_at", &[s.pos.x.to_variant(), s.pos.z.to_variant()])
                        .to::<f32>()
                })
                .unwrap_or(f32::NAN);
            godot_print!(
                "BfSmokeCaveCheck: go to {} in cave {cave:?}, ground {ground:.1}",
                s.pos
            );
        }
        bear.call("restore_limbs", &[]);
        bear.call("go_to", &[s.pos.to_variant()]);
        bear.call(
            "set_test_input",
            &[Vector2::ZERO.to_variant(), false.to_variant()],
        );
        // Each place starts with no smoke time.
        smoke.call("reset_dose", &[]);
        a.stage = Stage::Stay { t: 0.0 };
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        godot_print!("BfSmokeCaveCheck: {}", a.report);
        godot_print!(
            "BfSmokeCaveCheck: {} places, {} failure(s)",
            a.tested,
            a.failures
        );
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

/// The cave rooms past the smoke front, farthest first, and one place on
/// the ground in the smoke over the first of them.
fn spots(terrain: &BfTerrain, smoke: &Gd<Node>) -> Vec<Spot> {
    let Some(world) = terrain.cave_world() else {
        return Vec::new();
    };
    let mut rooms: Vec<(f32, Vector3, String)> = Vec::new();
    for sys in &world.caves.systems {
        for ci in sys.chambers() {
            let c = &sys.nodes[ci];
            let (x, z) = (c.pos[0], c.pos[2]);
            let r = x.hypot(z);
            let front = smoke
                .clone()
                .call("front_m_at", &[z.atan2(x).to_variant()])
                .to::<f32>();
            let past = r - front;
            if past < PAST_FRONT_M {
                continue;
            }
            let from = [x, c.floor_y + 2.0, z];
            let Some(floor) = world.caves.floor_below(&world.ground, from, 40.0) else {
                continue;
            };
            if !world.caves.in_cave(&world.ground, [x, floor + 1.0, z]) {
                continue;
            }
            rooms.push((
                past,
                Vector3::new(x, floor + 1.0, z),
                format!(
                    "room {ci} of system {}, {:.0} m wide, {past:.0} m past the front",
                    sys.index,
                    c.radius_m * 2.0
                ),
            ));
        }
    }
    rooms.sort_by(|a, b| b.0.total_cmp(&a.0));
    rooms.truncate(ROOMS_MAX);
    let mut out: Vec<Spot> = rooms
        .iter()
        .map(|(_, pos, name)| Spot {
            pos: *pos,
            in_smoke: false,
            name: name.clone(),
        })
        .collect();
    if let Some((_, pos, _)) = rooms.first() {
        let ground = world.ground.sample_world(pos.x, pos.z);
        out.push(Spot {
            pos: Vector3::new(pos.x, ground + 1.0, pos.z),
            in_smoke: true,
            name: "the ground over the farthest room (in the smoke)".to_string(),
        });
    }
    out
}

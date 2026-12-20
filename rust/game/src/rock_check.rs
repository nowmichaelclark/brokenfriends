//! The rock check (2026-12-20): drops the bear onto the top of rock forms
//! (`BfRocks`) and checks that it lands on the rock or slides off it, and
//! never goes into the rock or through it. No window needed.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=rock-check --bf-rock-seeds=1,7,42`
//!
//! For each seed it tries the `--bf-rock-count=N` (default 8) biggest
//! forms, one of each kind first. The drop point is the highest flat
//! vertex of the near mesh. `--bf-rock-out=FILE` writes the report
//! (Markdown). The exit code is 1 if a check fails.

use crate::bear::BEAR_GROUP;
use crate::rocks::{BfRocks, ROCKS_GROUP};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::{INode, Os};
use godot::prelude::*;
use std::fmt::Write as _;

/// The longest wait for a landing, in seconds.
const MAX_WAIT_S: f32 = 20.0;
/// The bear is at rest when its speed stays below this for `REST_S`.
const REST_SPEED: f32 = 0.4;
const REST_S: f32 = 1.5;
/// A point deeper than this in the rock (the field), plus 0.6 times the
/// voxel of the form, is a fault, in m.
const MAX_IN_ROCK_M: f32 = 0.35;

/// One drop to test.
struct Drop {
    form: usize,
    pos: Vector3,
    name: String,
}

enum Stage {
    Zone {
        requested: bool,
    },
    /// Wait until the rocks of the zone have their meshes.
    Rocks {
        t: f32,
    },
    /// `deep`: the deepest that the bear went into the rock.
    Fall {
        t: f32,
        rest: f32,
        deep: f32,
    },
}

struct Active {
    seeds: Vec<i64>,
    seed_index: usize,
    drops: Vec<Drop>,
    drop_index: usize,
    stage: Stage,
    report: String,
    failures: u32,
    tested: u32,
    out: Option<String>,
}

/// The rock check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfRockCheck {
    pending: bool,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-rock-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

#[godot_api]
impl INode for BfRockCheck {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=rock-check");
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

impl BfRockCheck {
    fn node(&self, group: &str) -> Option<Gd<Node>> {
        self.base().get_tree().get_first_node_in_group(group)
    }

    fn rocks(&self) -> Option<Gd<BfRocks>> {
        self.node(ROCKS_GROUP)?.try_cast::<BfRocks>().ok()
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
        godot_print!("BfRockCheck: start, seeds {seeds:?}");
        self.active = Some(Active {
            seeds,
            seed_index: 0,
            drops: Vec::new(),
            drop_index: 0,
            stage: Stage::Zone { requested: false },
            report: String::from("# Rock check\n"),
            failures: 0,
            tested: 0,
            out: arg("out"),
        });
    }

    fn step(&mut self, delta: f32) {
        let (Some(mut terrain), Some(mut bear), Some(rocks)) = (
            self.node(TERRAIN_GROUP),
            self.node(BEAR_GROUP),
            self.rocks(),
        ) else {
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
        let count: usize = arg("count").and_then(|v| v.parse().ok()).unwrap_or(8);
        let Some(a) = &mut self.active else {
            return;
        };
        match &mut a.stage {
            Stage::Zone { requested } => {
                let seed = a.seeds[a.seed_index];
                if !generating && current_seed == seed && *requested {
                    a.stage = Stage::Rocks { t: 0.0 };
                } else if !generating && !*requested {
                    *requested = true;
                    if current_seed != seed {
                        terrain.call("make_zone", &[seed.to_variant()]);
                    }
                }
            }
            Stage::Rocks { t } => {
                *t += delta;
                let built = rocks.bind().all_built();
                if !built && *t < 120.0 {
                    return;
                }
                a.drops = drops(&rocks.bind(), count);
                let seed = a.seeds[a.seed_index];
                let _ = writeln!(
                    a.report,
                    "\n## Seed {seed}: {} drops ({})\n",
                    a.drops.len(),
                    rocks.bind().style_text()
                );
                a.drop_index = 0;
                self.start_drop(&mut bear);
            }
            Stage::Fall { t, rest, deep } => {
                *t += delta;
                let d = &a.drops[a.drop_index];
                let inside = {
                    let r = rocks.bind();
                    let t = terrain.clone().try_cast::<BfTerrain>().ok();
                    let ground = t.as_ref().map_or(0.0, |t| t.bind().height_at(pos.x, pos.z));
                    // The middle of the bear, 0.2 m over its feet.
                    -r.field_at(d.form, [pos.x, pos.y + 0.2, pos.z], ground)
                };
                *deep = deep.max(inside);
                if speed < REST_SPEED && *t > 1.0 {
                    *rest += delta;
                } else {
                    *rest = 0.0;
                }
                if *rest < REST_S && *t < MAX_WAIT_S {
                    return;
                }
                let (t, deep) = (*t, *deep);
                let ground = terrain
                    .call("height_at", &[pos.x.to_variant(), pos.z.to_variant()])
                    .to::<f32>();
                let fell_through = pos.y < ground - 0.6;
                // The bear must stay near the form: far away means that
                // something else moved it (a restart), so the drop was not
                // tested.
                let away = (pos.x - d.pos.x).hypot(pos.z - d.pos.z);
                let moved = away > 60.0;
                // The collision is the mesh, and Surface Nets puts the mesh
                // up to about half a voxel from the field.
                let tolerance = MAX_IN_ROCK_M + 0.6 * rocks.bind().voxel_of(d.form);
                let ok = deep <= tolerance && !fell_through && !moved;
                let on_rock = pos.y > ground + 0.6;
                if !ok {
                    a.failures += 1;
                }
                a.tested += 1;
                let _ = writeln!(
                    a.report,
                    "- {}: {} at ({:.0}, {:.0}, {:.0}): at rest after {t:.1} s, {:.1} m below the drop and {away:.1} m from it, {} ({:.1} m over the ground), at most {:.2} m into the rock",
                    if ok { "ok" } else { "FAIL" },
                    d.name,
                    d.pos.x,
                    d.pos.y,
                    d.pos.z,
                    d.pos.y - pos.y,
                    if on_rock { "on the rock" } else { "on the ground" },
                    pos.y - ground,
                    deep.max(0.0),
                );
                a.drop_index += 1;
                self.start_drop(&mut bear);
            }
        }
    }

    /// Drops the bear onto the next form, or goes to the next seed.
    fn start_drop(&mut self, bear: &mut Gd<Node>) {
        let rocks = self.rocks();
        let Some(a) = &mut self.active else {
            return;
        };
        if a.drop_index >= a.drops.len() {
            a.seed_index += 1;
            if a.seed_index >= a.seeds.len() {
                self.finish();
                return;
            }
            a.stage = Stage::Zone { requested: false };
            return;
        }
        let d = &a.drops[a.drop_index];
        bear.call("restore_limbs", &[]);
        bear.call(
            "go_to",
            &[Vector3::new(d.pos.x, d.pos.y + 1.0, d.pos.z).to_variant()],
        );
        bear.call(
            "set_test_input",
            &[Vector2::ZERO.to_variant(), false.to_variant()],
        );
        // The body of the form must be there before the bear lands.
        if let Some(mut r) = rocks {
            r.bind_mut().bodies_now();
        }
        a.stage = Stage::Fall {
            t: 0.0,
            rest: 0.0,
            deep: f32::NEG_INFINITY,
        };
    }

    fn finish(&mut self) {
        let Some(a) = self.active.take() else {
            return;
        };
        godot_print!("BfRockCheck: {}", a.report);
        godot_print!("BfRockCheck: {} drops, {} failure(s)", a.tested, a.failures);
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

/// The drop points: the highest flat vertex of the biggest forms, one of
/// each kind first.
fn drops(rocks: &BfRocks, count: usize) -> Vec<Drop> {
    let mut out = Vec::new();
    for (form, name, top) in rocks.drop_points(count) {
        out.push(Drop {
            form,
            pos: Vector3::new(top[0], top[1], top[2]),
            name,
        });
    }
    out
}

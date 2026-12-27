//! The giant check: the bear walks at each giant crystal from three sides and
//! climbs for `CLIMB_S` seconds with nothing but a push toward its middle. The
//! report tells how high it came and if it fell through a face.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=giant-check
//! --bf-giant-seeds=4,5 --bf-recipe=seeded` (`--bf-giant-out=FILE` keeps the
//! report). The exit code is 1 if the bear got into a solid or through one.

use crate::bear::BEAR_GROUP;
use crate::giants::{BfGiants, GIANTS_GROUP};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use bf_worldgen::giants::Giant;
use godot::classes::Os;
use godot::prelude::*;
use std::fmt::Write as _;

/// How long the bear climbs, in seconds.
const CLIMB_S: f32 = 40.0;
/// The bear starts this far from the first face, in metres.
const FROM_M: f32 = 1.5;
/// Deeper in a solid than this is a fall through a face, in metres.
const DEEP_M: f32 = 0.5;

/// One walk at a giant.
struct Walk {
    giant: usize,
    from: Vector3,
}

struct Active {
    seeds: Vec<i64>,
    walks: Vec<Walk>,
    giants: Vec<Giant>,
    /// The seconds of this walk. `None`: the zone is not ready.
    t: Option<f32>,
    top: f32,
    on: f32,
    deep: f32,
    report: String,
    failures: i32,
}

/// The giant check test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfGiantCheck {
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
impl INode for BfGiantCheck {
    fn ready(&mut self) {
        if arg("--bf-test=").as_deref() != Some("giant-check") {
            return;
        }
        let list = arg("--bf-giant-seeds=").unwrap_or_else(|| "4,5".into());
        let mut seeds: Vec<i64> = list.split(',').filter_map(|s| s.parse().ok()).collect();
        seeds.reverse();
        self.active = Some(Active {
            seeds,
            walks: Vec::new(),
            giants: Vec::new(),
            t: None,
            top: 0.0,
            on: 0.0,
            deep: 0.0,
            report: "# Giant check\n".into(),
            failures: 0,
        });
    }

    fn physics_process(&mut self, delta: f64) {
        if self.active.is_some() {
            self.step(delta as f32);
        }
    }
}

impl BfGiantCheck {
    fn step(&mut self, delta: f32) {
        let tree = self.base().get_tree();
        let (Some(mut terrain), Some(mut bear), Some(mut node)) = (
            tree.get_first_node_in_group(TERRAIN_GROUP)
                .and_then(|n| n.try_cast::<BfTerrain>().ok()),
            tree.get_first_node_in_group(BEAR_GROUP),
            tree.get_first_node_in_group(GIANTS_GROUP)
                .and_then(|n| n.try_cast::<BfGiants>().ok()),
        ) else {
            return;
        };
        let Some(a) = &mut self.active else {
            return;
        };
        let generating = terrain.call("is_generating", &[]).booleanize();
        let Some(t) = a.t else {
            let Some(&seed) = a.seeds.last() else {
                godot_print!("{}\n{} failure(s)", a.report, a.failures);
                if let Some(path) = arg("--bf-giant-out=") {
                    let _ = std::fs::write(path, &a.report);
                }
                let code = i32::from(a.failures > 0);
                self.active = None;
                tree.clone().quit_ex().exit_code(code).done();
                return;
            };
            if generating {
                return;
            }
            if terrain.call("current_seed", &[]).to::<i64>() != seed {
                terrain.call("make_zone", &[seed.to_variant()]);
                return;
            }
            let _ = writeln!(a.report, "\n## Seed {seed}\n");
            (a.giants, a.walks) = walks(&terrain.bind());
            a.seeds.pop();
            a.t = Some(-1.0);
            return;
        };
        let Some(walk) = a.walks.last() else {
            a.t = None;
            return;
        };
        let g = &a.giants[walk.giant];
        if t < 0.0 {
            bear.call("restore_limbs", &[]);
            bear.call("go_to", &[walk.from.to_variant()]);
            node.bind_mut().bodies_now();
            (a.t, a.top, a.on, a.deep) = (Some(0.0), 0.0, 0.0, f32::MIN);
            return;
        }
        let state = bear.call("recorder_state", &[]).to::<VarDictionary>();
        let pos = state
            .get("pos")
            .and_then(|v| v.try_to::<Vector3>().ok())
            .unwrap_or_default();
        let to = Vector2::new(g.origin[0] - pos.x, g.origin[2] - pos.z);
        // At the middle it stands, so it does not run down the other side.
        let wish = if to.length() > 1.5 {
            to.normalized()
        } else {
            Vector2::ZERO
        };
        bear.call("set_test_input", &[wish.to_variant(), false.to_variant()]);
        let d = g.distance([pos.x, pos.y + 0.2, pos.z]);
        a.deep = a.deep.max(-d);
        if d < 0.6 {
            a.on += delta;
            a.top = a.top.max(pos.y - walk.from.y);
        }
        a.t = Some(t + delta);
        if arg("--bf-giant-trace").is_some() && (t / 4.0).floor() != ((t + delta) / 4.0).floor() {
            godot_print!(
                "trace {} {}: {t:.0} s, {:.1} m up, {:.1} m from the middle, {d:.2} m off a face, {:?}",
                g.kind.name(),
                walk.giant,
                pos.y - walk.from.y,
                to.length(),
                state.get("state"),
            );
        }
        if t < CLIMB_S {
            return;
        }
        let ok = a.deep < DEEP_M;
        a.failures += i32::from(!ok);
        let _ = writeln!(
            a.report,
            "- {} {} {} from ({:.0}, {:.0}): {:.1} m up of {:.0} m, {:.0} s on it, {:.2} m in a solid at most",
            if ok { "ok" } else { "FAIL" },
            g.kind.name(),
            walk.giant,
            walk.from.x,
            walk.from.z,
            a.top,
            g.top_m,
            a.on,
            a.deep.max(0.0),
        );
        a.walks.pop();
        a.t = Some(-1.0);
    }
}

/// Three sides of the first giant of each kind of the zone.
fn walks(terrain: &BfTerrain) -> (Vec<Giant>, Vec<Walk>) {
    let (Some(zone), Some(rocks)) = (terrain.zone(), terrain.rocks()) else {
        return (Vec::new(), Vec::new());
    };
    let giants = rocks.giants.list.clone();
    let mut out: Vec<Walk> = Vec::new();
    let mut seen = Vec::new();
    for (i, g) in giants.iter().enumerate() {
        if g.cave || g.bridge || seen.contains(&g.kind) {
            continue;
        }
        seen.push(g.kind);
        // The ways up: the feet of the long solids that lean toward the
        // middle, and three sides.
        let mut feet: Vec<[f32; 3]> = Vec::new();
        for s in &g.solids {
            let mid = |r: &Vec<[f32; 3]>| {
                [0, 1, 2].map(|k| r.iter().map(|p| p[k]).sum::<f32>() / r.len() as f32)
            };
            let (a, b) = (mid(&s.rings[0]), mid(&s.rings[s.rings.len() - 1]));
            let flat = (b[0] - a[0]).hypot(b[2] - a[2]);
            let off = |p: [f32; 3]| (p[0] - g.origin[0]).hypot(p[2] - g.origin[2]);
            if flat > 9.0
                && b[1] - a[1] > 0.15 * flat
                && b[1] - a[1] < 0.6 * flat
                && off(b) < off(a)
            {
                feet.push(a);
            }
        }
        for a in feet.iter().take(3) {
            let away = [a[0] - g.origin[0], a[2] - g.origin[2]];
            let l = away[0].hypot(away[1]).max(0.1);
            for k in 0..60 {
                let m = k as f32 * 0.5;
                let (x, z) = (
                    a[0] + away[0] / l * (m - 4.0),
                    a[2] + away[1] / l * (m - 4.0),
                );
                let y = zone.heights.sample_world(x, z);
                if g.distance([x, y + 0.4, z]) > 0.8 {
                    out.push(Walk {
                        giant: i,
                        from: Vector3::new(x, y + 0.3, z),
                    });
                    break;
                }
            }
        }
        for side in 0..3 {
            let (s, c) = (side as f32 * std::f32::consts::TAU / 3.0).sin_cos();
            let mut d = g.reach_m + 5.0;
            while d > 2.0 {
                let (x, z) = (g.origin[0] + c * d, g.origin[2] + s * d);
                let y = zone.heights.sample_world(x, z);
                if g.distance([x, y + 0.4, z]) < FROM_M {
                    out.push(Walk {
                        giant: i,
                        from: Vector3::new(x, y + 0.3, z),
                    });
                    break;
                }
                d -= 0.5;
            }
        }
    }
    (giants, out)
}

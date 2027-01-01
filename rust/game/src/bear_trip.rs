//! Trips through the real worlds (`tools/bear-trip.sh`): a bot plays the bear
//! like a curious player, with the events of a gamepad and the play camera. It
//! goes from one thing in view to the next: a top, a fall, a lake, a rock form,
//! an edge, or through a cave. It writes a trace of the whole trip, and it can
//! film it.
//!
//! `godot --headless --path game --fixed-fps 60 -- --bf-test=bear-trip
//!  --bf-recipe=seeded --bf-trip-seed=7 --bf-trip-style=reckless --bf-trip-out=DIR`
//!
//! - `--bf-trip-nth=N`: the Nth best trip over the land (0 is the best).
//! - `--bf-trip-cave=N`: through the cave system N. `--bf-trip-list=1` only
//!   writes the caves and the best trips of the zone.
//! - `--bf-trip-seconds=150`: the length of the trip.
//! - `--bf-trip-film=3`: saves each 3rd step of the play camera. It needs a
//!   window. `--bf-trip-from=20 --bf-trip-to=40` films only this part.
//! - `--bf-trip-cost=1`: measures the processor time of the bear, the rope and
//!   the camera in each step (it moves them behind the other nodes).
//!
//! The player is in `playtest/trip.rs`. The trace has the lines `plan`, `event`
//! and `t`; `tools/bear_trip_table.py` reads them.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::caves::{BfCaves, CAVES_GROUP};
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::lost_limb::BEAR_PARTS_LAYER;
use crate::overlay::OVERLAY_GROUP;
use crate::playtest::autoplay::stick_for;
use crate::playtest::trip::{
    cave_stop, plan, route, sights, Land, Pad, Pilot, Stop, StopKind, Style, View, P3,
};
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::node::ProcessMode;
use godot::classes::{
    CanvasLayer, INode, Input, InputEventJoypadButton, InputEventJoypadMotion, Label, Node3D, Os,
    PhysicsRayQueryParameters3D, RenderingServer,
};
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

/// The columns of a `t` line.
pub const TICK_HEAD: &str = "t state floor x y z vx vy vz stamina limbs seam stick_x stick_z keys \
     cam_x cam_y cam_z cam_far seen stop left cave below options water slope us_bear us_camera us_rope";

/// The bear stands this long before the trip, in seconds.
const SETTLE_S: f32 = 2.5;
/// The longest wait for the caves in one step, in seconds.
const CAVE_WAIT_S: f32 = 20.0;
/// The rope reaches this far, in metres.
const ROPE_M: f32 = 15.0;

enum Phase {
    Zone { asked: bool },
    Settle { left: f32 },
    Run,
}

struct Active {
    out: String,
    file: std::io::BufWriter<std::fs::File>,
    seed: i64,
    phase: Phase,
    pilot: Pilot,
    start: P3,
    stops: Vec<Stop>,
    stop: usize,
    /// The time at which the bear came to the stop, while it does something
    /// there.
    there: Option<f32>,
    leg_t: f32,
    t: f32,
    tick: u32,
    seconds: f32,
    sent: Pad,
    sent_look: Vector2,
    stick: [f32; 2],
    /// Places where the bear got stuck.
    bad: Vec<[f32; 3]>,
    /// Places where the bear ran out of stamina on a wall.
    hard: Vec<[f32; 2]>,
    ways: u32,
    rope_out: bool,
    options: u32,
    waited: Option<Instant>,
    film: u32,
    span: (f32, f32),
    label: Option<Gd<Label>>,
    cost: bool,
    /// The player goes back for a lost limb (`--bf-trip-fetch=1`).
    fetch: Option<Fetch>,
}

/// The way back to a lost limb.
#[derive(Clone, Copy, Default)]
struct Fetch {
    /// A limb came off and the player did not go for it yet.
    lost: bool,
    /// Since when the player goes for it, and when it last looked for a way.
    since: Option<(f32, f32)>,
}

/// The bear trip test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfBearTrip {
    active: Option<Active>,
    clocks: Vec<Gd<BfTripClock>>,
    base: Base<Node>,
}

/// Looks at the clock before or after another node runs.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfTripClock {
    /// The clock that starts, for a clock that ends.
    other: Option<Gd<BfTripClock>>,
    at: Option<Instant>,
    us: f32,
    base: Base<Node>,
}

impl BfTripClock {
    fn look(&mut self) {
        let now = Instant::now();
        if let Some(from) = self.other.as_ref().and_then(|o| o.bind().at) {
            self.us += (now - from).as_secs_f32() * 1e6;
        }
        self.at = Some(now);
    }
}

#[godot_api]
impl INode for BfTripClock {
    fn physics_process(&mut self, _delta: f64) {
        self.look();
    }

    fn process(&mut self, _delta: f64) {
        self.look();
    }
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-trip-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

fn number(name: &str, or: f32) -> f32 {
    arg(name).and_then(|s| s.parse().ok()).unwrap_or(or)
}

fn p3(v: Vector3) -> P3 {
    [v.x, v.y, v.z]
}

#[godot_api]
impl INode for BfBearTrip {
    fn ready(&mut self) {
        let on = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=bear-trip");
        self.base_mut().set_process(on);
        self.base_mut().set_physics_process(on);
        if !on {
            return;
        }
        self.base_mut().set_physics_process_priority(100);
        self.base_mut().set_process_priority(200);
        // It runs while it holds the world for the caves.
        self.base_mut().set_process_mode(ProcessMode::ALWAYS);
        if let Err(e) = self.start() {
            godot_error!("BfBearTrip: {e}");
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
            godot_print!("BfBearTrip: done, {}", a.out);
            RenderingServer::singleton().set_render_loop_enabled(true);
            self.base().get_tree().quit();
        }
    }

    fn process(&mut self, _delta: f64) {
        let Some(mut a) = self.active.take() else {
            return;
        };
        let on = a.film > 0 && matches!(a.phase, Phase::Run) && a.tick.is_multiple_of(a.film);
        if on && a.t >= a.span.0 && a.t <= a.span.1 && !self.base().get_tree().is_paused() {
            self.film(&mut a);
        }
        self.active = Some(a);
    }
}

impl BfBearTrip {
    fn start(&mut self) -> Result<(), String> {
        let out = arg("out").ok_or("--bf-trip-out=DIR is missing")?;
        std::fs::create_dir_all(&out).map_err(|e| format!("{out}: {e}"))?;
        let path = format!("{out}/trace.tsv");
        let file = std::fs::File::create(&path).map_err(|e| format!("{path}: {e}"))?;
        let mut file = std::io::BufWriter::new(file);
        let style = arg("style").unwrap_or_else(|| "reckless".into());
        let style = Style::from_name(&style).ok_or("the style is careful or reckless")?;
        let _ = writeln!(file, "head\t{TICK_HEAD}");
        let _ = writeln!(file, "build\t{}", crate::recorder::build_id());
        self.active = Some(Active {
            out,
            file,
            seed: number("seed", 1.0) as i64,
            phase: Phase::Zone { asked: false },
            pilot: Pilot::new(style),
            start: [0.0; 3],
            stops: Vec::new(),
            stop: 0,
            there: None,
            leg_t: 0.0,
            t: 0.0,
            tick: 0,
            seconds: number("seconds", 150.0),
            sent: Pad::default(),
            sent_look: Vector2::ZERO,
            stick: [0.0; 2],
            bad: Vec::new(),
            hard: Vec::new(),
            ways: 0,
            rope_out: false,
            options: 0,
            waited: None,
            film: number("film", 0.0) as u32,
            span: (number("from", 0.0), number("to", 1e6)),
            label: None,
            cost: arg("cost").is_some(),
            fetch: arg("fetch").map(|_| Fetch::default()),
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

    fn camera(&self) -> Option<Gd<BfFollowCamera>> {
        self.node(FOLLOW_CAMERA_GROUP)?.try_cast().ok()
    }

    /// Holds the world while the caves near the bear are in work, so that a
    /// run does not depend on the speed of the computer.
    fn hold(&self, a: &mut Active) -> bool {
        let busy = self
            .node(CAVES_GROUP)
            .and_then(|n| n.try_cast::<BfCaves>().ok())
            .is_some_and(|c| {
                let s = c.bind().stats();
                s.queue > 0 || s.jobs > 0
            });
        let mut tree = self.base().get_tree();
        let since = *a.waited.get_or_insert_with(Instant::now);
        let hold = busy && since.elapsed().as_secs_f32() < CAVE_WAIT_S;
        if !busy {
            a.waited = None;
        }
        if tree.is_paused() != hold {
            tree.set_pause(hold);
        }
        if hold {
            Os::singleton().delay_msec(1);
        }
        hold
    }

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
                if terrain.bind().current_seed() != a.seed {
                    terrain.clone().bind_mut().make_zone(a.seed);
                    return true;
                }
            }
            return self.zone_ready(a, &terrain, &mut bear);
        }
        if self.hold(a) {
            return true;
        }
        match a.phase {
            Phase::Zone { .. } => {}
            Phase::Settle { left } => {
                if left <= 0.0 {
                    let _ = bear.bind_mut().take_events();
                    a.phase = Phase::Run;
                    self.next_leg(a, &terrain, &bear);
                } else {
                    a.phase = Phase::Settle { left: left - dt };
                    Os::singleton().delay_msec(4);
                }
            }
            Phase::Run => {
                let view = self.look(a, &terrain, &mut bear, dt);
                if a.t >= a.seconds || !self.legs(a, &terrain, &bear) {
                    return false;
                }
                let state = view.1;
                let mut view = view.0;
                view.state = &state;
                let mut pad = a.pilot.step(&view);
                // The player is back at the limb: a press each second.
                let fetches = a.fetch.is_some_and(|f| f.since.is_some());
                let at = bear.get_global_position();
                let near = fetches && self.lost_limb(at).is_some_and(|l| l.1 < 0.9);
                pad.sew = near && a.t.fract() < 0.2;
                self.send(a, pad);
                a.t += dt;
                a.leg_t += dt;
                a.tick += 1;
                if a.tick.is_multiple_of(120) {
                    let _ = a.file.flush();
                }
            }
        }
        true
    }

    fn land<'a>(a: &Active, t: &'a BfTerrain) -> Option<Land<'a>> {
        let zone = t.zone()?;
        let mut avoid: Vec<[f32; 3]> = t
            .obstacles()
            .iter()
            .map(|o| [o.pos[0], o.pos[2], 7.0])
            .collect();
        avoid.extend(&a.bad);
        if let Some(w) = t.cave_world() {
            for m in w.caves.systems.iter().flat_map(|s| &s.mouths) {
                if m.kind != bf_worldgen::caves::MouthKind::Hillside {
                    avoid.push([m.pos[0], m.pos[2], m.radius_m + 1.5]);
                }
            }
        }
        // Nobody climbs up through a waterfall.
        for f in zone.water.falls.iter().filter(|f| f.height_m > 2.5) {
            let wide = f.width_m * 0.5 + 0.8;
            avoid.extend(f.path.iter().map(|p| [p[0], p[2], wide.min(12.0)]));
        }
        let mut forms = Vec::new();
        if let Some(r) = t.rocks() {
            let all = r.forms.iter();
            forms.extend(all.map(|f| [f.origin[0], f.origin[2], f.reach_m, f.top_m]));
            let all = r.giants.list.iter().filter(|g| !g.cave);
            forms.extend(all.map(|g| [g.origin[0], g.origin[2], g.reach_m, g.top_m]));
        }
        Some(Land {
            zone,
            avoid,
            forms,
            hard: a.hard.clone(),
            grip: Box::new(|x, z| t.grip_at(x, z)),
        })
    }

    /// The zone shows: plans the trip and puts the bear at its start.
    fn zone_ready(
        &mut self,
        a: &mut Active,
        terrain: &Gd<BfTerrain>,
        bear: &mut Gd<BfBear>,
    ) -> bool {
        let t = terrain.bind();
        let Some(land) = Self::land(a, &t) else {
            return true;
        };
        let world = t.cave_world();
        let recipe = t.recipe_text().to_string();
        let _ = writeln!(a.file, "world\t{}\t{}", a.seed, recipe.replace('\n', " "));
        if arg("list").is_some() {
            if let Some(w) = world {
                for s in &w.caves.systems {
                    let way = cave_stop(&w.caves, &w.ground, s.index);
                    let note = way.map_or("no way in".into(), |w| w.1.note);
                    let _ = writeln!(a.file, "cave\t{}\t{}\t{note}", s.index, s.kind.name());
                }
            }
            let all = sights(&land);
            for n in 0..6 {
                if let Some((from, stops)) = plan(&land, &all, n) {
                    let names: Vec<String> = stops
                        .iter()
                        .map(|s| format!("{} ({})", s.kind.name(), s.note))
                        .collect();
                    let _ = writeln!(
                        a.file,
                        "trip\t{n}\t{:.0} {:.0}\t{}",
                        from[0],
                        from[2],
                        names.join(", ")
                    );
                }
            }
            return false;
        }
        let found = match arg("cave").and_then(|s| s.parse::<usize>().ok()) {
            Some(n) => world
                .and_then(|w| cave_stop(&w.caves, &w.ground, n))
                .map(|(from, stop)| (from, vec![stop])),
            None => plan(&land, &sights(&land), number("nth", 0.0) as usize),
        };
        let Some((start, stops)) = found else {
            godot_error!("BfBearTrip: no trip here");
            return false;
        };
        for (i, s) in stops.iter().enumerate() {
            let _ = writeln!(
                a.file,
                "plan\t{i}\t{}\t{:.1} {:.1} {:.1}\t{}",
                s.kind.name(),
                s.at[0],
                s.at[1],
                s.at[2],
                s.note
            );
        }
        a.start = start;
        a.stops = stops;
        let first = a.stops[0].line.get(2).copied().unwrap_or(a.stops[0].at);
        let way = Vector2::new(first[0] - start[0], first[2] - start[2]).normalized_or_zero();
        drop(land);
        drop(t);
        let at = Vector3::new(start[0], start[1] + 0.3, start[2]);
        bear.bind_mut().restore_limbs();
        bear.bind_mut().go_to_facing(at, way);
        if let Some(mut camera) = self.camera() {
            let yaw = (-way.x).atan2(-way.y);
            camera.bind_mut().set_look(yaw, 0.27);
            camera.make_current();
        }
        a.sent.look = [0.0, 0.27];
        self.prepare(a);
        a.phase = Phase::Settle { left: SETTLE_S };
        true
    }

    /// Hides what does not belong in a film, and makes the clocks.
    fn prepare(&mut self, a: &mut Active) {
        let root = self.base().get_tree().get_root();
        for name in ["Orb", "DebugOverlay"] {
            let found = root.find_child_ex(name).recursive(true).owned(false).done();
            match found.map(|n| n.try_cast::<CanvasLayer>()) {
                Some(Ok(mut layer)) => layer.set_visible(false),
                Some(Err(mut node)) => node.queue_free(),
                None => {}
            }
        }
        if let Some(mut o) = self.node(OVERLAY_GROUP) {
            o.set("visible", &false.to_variant());
        }
        for group in [CAVES_GROUP, TERRAIN_GROUP] {
            if let Some(mut n) = self.node(group) {
                n.set_process_mode(ProcessMode::ALWAYS);
            }
        }
        if a.film > 0 {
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
            let _ = std::fs::create_dir_all(format!("{}/play", a.out));
        }
        if a.cost {
            // Each node runs between its own two clocks, behind all others.
            for (i, group) in [BEAR_GROUP, FOLLOW_CAMERA_GROUP, "bf_rope"]
                .iter()
                .enumerate()
            {
                let Some(mut node) = self.node(group) else {
                    continue;
                };
                let base = 40 + 4 * i as i32;
                node.set_physics_process_priority(base + 1);
                node.set_process_priority(base + 1);
                let mut from = BfTripClock::new_alloc();
                let mut to = BfTripClock::new_alloc();
                to.bind_mut().other = Some(from.clone());
                for (clock, at) in [(&mut from, base), (&mut to, base + 2)] {
                    clock.set_physics_process_priority(at);
                    clock.set_process_priority(at);
                    self.base_mut().add_child(&*clock);
                }
                self.clocks.push(to);
            }
        }
    }

    /// Finds the way to the stop `a.stop`.
    fn next_leg(&mut self, a: &mut Active, terrain: &Gd<BfTerrain>, bear: &Gd<BfBear>) {
        let pos = p3(bear.get_global_position());
        let Some(stop) = a.stops.get(a.stop).cloned() else {
            return;
        };
        let way: Vec<P3> = if stop.line.is_empty() {
            let t = terrain.bind();
            let Some(land) = Self::land(a, &t) else {
                return;
            };
            let to = [stop.at[0], stop.at[2]];
            let found = route(&land, a.pilot.style, [pos[0], pos[2]], to);
            let line = found.unwrap_or_else(|| vec![[pos[0], pos[2]], to]);
            line.iter()
                .map(|p| [p[0], land.height(p[0], p[1]), p[1]])
                .collect()
        } else {
            // On in the cave from the nearest point.
            let near = |p: &P3| {
                let d = [p[0] - pos[0], p[1] - pos[1], p[2] - pos[2]];
                d[0].hypot(d[1]).hypot(d[2])
            };
            let done = if a.ways == 0 { 0 } else { a.pilot.next };
            let all = stop.line.len();
            let best = (done.min(all - 1)..all.min(done + 40))
                .min_by(|&i, &k| near(&stop.line[i]).total_cmp(&near(&stop.line[k])));
            stop.line[best.unwrap_or(0)..].to_vec()
        };
        a.ways += 1;
        let _ = writeln!(
            a.file,
            "way\t{:.3}\t{}\t{}\t{}",
            a.t,
            a.stop,
            stop.kind.name(),
            way.iter()
                .step_by(2)
                .map(|p| format!("{:.1},{:.1},{:.1}", p[0], p[1], p[2]))
                .collect::<Vec<_>>()
                .join(" ")
        );
        a.pilot.go(way, pos, a.t);
    }

    /// The lost limb nearest to `pos`, and how far away it is.
    fn lost_limb(&self, pos: Vector3) -> Option<(Vector3, f32)> {
        let nodes = self
            .base()
            .get_tree()
            .get_nodes_in_group(crate::lost_limb::LOST_LIMB_GROUP);
        nodes
            .iter_shared()
            .filter_map(|n| n.try_cast::<Node3D>().ok())
            .map(|n| n.get_global_position())
            .map(|p| (p, p.distance_to(pos)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Goes back for a lost limb and stands still on it. Gives true while the
    /// player does this.
    fn fetch(&mut self, a: &mut Active, terrain: &Gd<BfTerrain>, bear: &Gd<BfBear>) -> bool {
        let Some(mut f) = a.fetch else {
            return false;
        };
        let pos = bear.get_global_position();
        let near = self.lost_limb(pos);
        let mut goes = false;
        match (f.since, near) {
            (None, Some((_, d))) if f.lost && bear.is_on_floor() => {
                f.lost = false;
                if d < 30.0 {
                    let _ = writeln!(a.file, "event\t{:.3}\tfetch:{d:.1}m", a.t);
                    f.since = Some((a.t, -9.0));
                    goes = true;
                }
            }
            (Some((since, _)), None) => {
                let _ = writeln!(a.file, "event\t{:.3}\tfetch_done:{:.1}s", a.t, a.t - since);
                f.since = None;
            }
            (Some((since, _)), Some((_, d))) if a.t - since > 40.0 => {
                let _ = writeln!(a.file, "event\t{:.3}\tfetch_gave_up:{d:.1}m", a.t);
                f.since = None;
            }
            (Some((since, asked)), Some((limb, _))) => {
                goes = true;
                let flat = Vector2::new(limb.x - pos.x, limb.z - pos.z).length();
                if flat < 0.25 {
                    a.pilot.look_until = a.t + 0.1;
                } else if flat < 2.0 {
                    a.pilot.walk_until = a.t + 0.1;
                }
                if a.t - asked > 2.0 {
                    f.since = Some((since, a.t));
                    a.pilot.push = None;
                    a.pilot.go(vec![p3(pos), p3(limb)], p3(pos), a.t);
                }
            }
            _ => {}
        }
        let was = a.fetch.is_some_and(|f| f.since.is_some());
        a.fetch = Some(f);
        if was && !goes {
            self.next_leg(a, terrain, bear);
        }
        goes
    }

    /// Goes from stop to stop. Gives false at the end of the trip.
    fn legs(&mut self, a: &mut Active, terrain: &Gd<BfTerrain>, bear: &Gd<BfBear>) -> bool {
        if self.fetch(a, terrain, bear) {
            return true;
        }
        let pos = p3(bear.get_global_position());
        let Some(stop) = a.stops.get(a.stop).cloned() else {
            return false;
        };
        if let Some(since) = a.there {
            let wait = match stop.kind {
                StopKind::Top => 2.6,
                StopKind::Fall => 2.0,
                StopKind::Lake => 7.0,
                StopKind::Form => 14.0,
                StopKind::Edge => 0.0,
                StopKind::Room => 1.0,
            };
            let over = a.t - since > wait;
            let lands = bear.is_on_floor() || bear.bind().swim_level().is_some();
            if over && lands || a.t - since > wait + 15.0 {
                a.there = None;
                a.stop += 1;
                a.leg_t = 0.0;
                a.pilot.push = None;
                if a.stop >= a.stops.len() {
                    return false;
                }
                self.next_leg(a, terrain, bear);
            }
            return true;
        }
        let near = match stop.kind {
            StopKind::Form => stop.way[0] + 1.5,
            StopKind::Fall | StopKind::Lake => 4.0,
            StopKind::Edge => 3.5,
            _ => 2.2,
        };
        let flat = (stop.at[0] - pos[0]).hypot(stop.at[2] - pos[2]);
        let level = (stop.at[1] - pos[1]).abs();
        let firm = stop.kind != StopKind::Edge || bear.is_on_floor();
        if flat < near && level < 8.0 && firm || a.leg_t > 100.0 && stop.line.is_empty() {
            let came = flat < near;
            let _ = writeln!(
                a.file,
                "stop\t{:.3}\t{}\t{}\t{}",
                a.t,
                a.stop,
                stop.kind.name(),
                if came { "came" } else { "gave_up" }
            );
            a.there = Some(a.t);
            if came {
                match stop.kind {
                    StopKind::Top | StopKind::Fall => a.pilot.look_until = a.t + 2.4,
                    StopKind::Lake => a.pilot.dive_until = a.t + 5.0,
                    StopKind::Form => {
                        let d = [stop.at[0] - pos[0], stop.at[2] - pos[2]];
                        let l = d[0].hypot(d[1]).max(0.1);
                        a.pilot.push = Some(([d[0] / l, d[1] / l], a.t + 14.0));
                    }
                    StopKind::Edge => {
                        // The way goes on over the edge.
                        a.pilot.push = Some((stop.way, a.t + 3.0));
                    }
                    _ => {}
                }
            }
            return true;
        }
        if a.pilot.lost {
            if a.pilot.stuck > 0 && a.pilot.left(pos) > 3.0 && stop.line.is_empty() {
                let d = a.sent.dir;
                a.bad.push([pos[0] + d[0] * 1.5, pos[2] + d[1] * 1.5, 1.6]);
            }
            self.next_leg(a, terrain, bear);
        }
        true
    }

    /// Reads the world for the player, and writes the step to the trace.
    fn look(
        &mut self,
        a: &mut Active,
        terrain: &Gd<BfTerrain>,
        bear: &mut Gd<BfBear>,
        dt: f32,
    ) -> (View<'static>, String) {
        let events = bear.bind_mut().take_events();
        for e in events.as_slice() {
            let e = e.to_string();
            match e.split(':').next().unwrap_or("") {
                "rope_plant" | "rope_throw" => a.rope_out = true,
                "rope_home" | "rope_pull_back" | "rope_loose" | "rope_no_hold" => {
                    a.rope_out = false;
                }
                "limb_lost" => {
                    if let Some(f) = &mut a.fetch {
                        f.lost = true;
                    }
                }
                "restart" | "death" => {
                    // The bear starts again at the start of the zone: the
                    // player goes on from the last place.
                    a.rope_out = false;
                }
                _ => {}
            }
            if e == "let_go:no_stamina" || e.starts_with("let_go:slide") {
                let p = bear.get_global_position();
                a.hard.push([p.x, p.z]);
                a.pilot.lost = true;
            }
            let _ = writeln!(a.file, "event\t{:.3}\t{e}", a.t);
        }
        let pos = bear.get_global_position();
        let vel = bear.get_velocity();
        let (state, stamina, diving, wall, limbs, seam, water, slope) = {
            let b = bear.bind();
            let s = b.recorder_state();
            let read = |k: &str| s.get(k).and_then(|v| v.try_to::<f64>().ok());
            (
                s.get("state").map_or(String::new(), |v| v.to_string()),
                b.stamina_part(),
                b.is_diving(),
                b.held_wall().map(|n| [n.x, n.y, n.z]),
                s.get("limbs").map_or(4, |v| v.to::<i64>()),
                read("seam_min").unwrap_or(1.0),
                s.get("water_state")
                    .map_or("-".to_string(), |v| v.to_string()),
                read("slope_deg").unwrap_or(0.0),
            )
        };
        let middle = pos + Vector3::UP * 0.2;
        let dir = {
            let d = a.sent.dir;
            let v = Vector2::new(vel.x, vel.z);
            if d != [0.0, 0.0] {
                Vector2::new(d[0], d[1]).normalized_or_zero()
            } else {
                v.normalized_or_zero()
            }
        };
        let below = self
            .ray(bear, middle, middle + Vector3::DOWN * 40.0)
            .map_or(40.0, |p| (pos.y - p.y).max(0.0));
        let along = Vector3::new(dir.x, 0.0, dir.y);
        let mut ahead = [0.0f32; 10];
        for (i, out) in ahead.iter_mut().enumerate() {
            let p = pos + along * (0.5 * (i + 1) as f32) + Vector3::UP * 1.2;
            let hit = self.ray(bear, p, p + Vector3::DOWN * 26.0);
            *out = match hit {
                Some(h) => pos.y - h.y,
                None => {
                    let t = terrain.bind();
                    pos.y - t.floor_at(p.x, p.y, p.z)
                }
            };
        }
        let wall_near = self
            .ray(bear, middle, middle + along * 2.0)
            .map_or(9.0, |p| (p - middle).length());
        let (eye, far, seen) = self.sight(bear, middle);
        if a.tick.is_multiple_of(30) {
            a.options = self.options(terrain, bear, middle);
        }
        let us: Vec<f32> = self
            .clocks
            .iter_mut()
            .map(|c| std::mem::take(&mut c.bind_mut().us))
            .collect();
        let us = |i: usize| us.get(i).copied().unwrap_or(0.0);
        let cave = terrain.bind().in_cave(middle.x, middle.y, middle.z);
        let floor = if bear.is_on_floor() {
            bear.get_floor_normal()
        } else {
            Vector3::UP
        };
        let mut keys = String::new();
        for (on, k) in [
            (a.sent.jog, 'g'),
            (a.sent.jump, 'A'),
            (a.sent.drop, 'B'),
            (a.sent.rope, 'X'),
            (a.sent.climb > 0.0, 'u'),
            (a.sent.climb < 0.0, 'l'),
        ] {
            if on {
                keys.push(k);
            }
        }
        if keys.is_empty() {
            keys.push('-');
        }
        let mut line = format!("t\t{:.3}\t{state}\t{}", a.t, u8::from(bear.is_on_floor()));
        for v in [pos.x, pos.y, pos.z, vel.x, vel.y, vel.z, stamina] {
            let _ = write!(line, "\t{v:.3}");
        }
        let _ = write!(
            line,
            "\t{limbs}\t{seam:.2}\t{:.2}\t{:.2}\t{keys}\t{:.2}\t{:.2}\t{:.2}\t{far:.2}\t{seen}\t{}\t{:.1}\t{}\t{below:.2}\t{}\t{water}\t{slope:.0}\t{:.1}\t{:.1}\t{:.1}",
            a.sent.dir[0],
            a.sent.dir[1],
            eye.x,
            eye.y,
            eye.z,
            a.stop,
            a.pilot.left(p3(pos)),
            u8::from(cave),
            a.options,
            us(0),
            us(1),
            us(2),
        );
        let _ = writeln!(a.file, "{line}");
        let view = View {
            t: a.t,
            dt,
            pos: p3(pos),
            vel: p3(vel),
            state: "",
            on_floor: bear.is_on_floor(),
            diving,
            stamina,
            wall,
            floor: p3(floor),
            below,
            ahead,
            wall_near,
            rope_out: a.rope_out,
        };
        (view, state)
    }

    fn ray(&self, bear: &Gd<BfBear>, from: Vector3, to: Vector3) -> Option<Vector3> {
        self.ray_hit(bear, from, to).map(|h| h.0)
    }

    fn ray_hit(&self, bear: &Gd<BfBear>, from: Vector3, to: Vector3) -> Option<(Vector3, Vector3)> {
        let mut query = PhysicsRayQueryParameters3D::create(from, to)?;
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

    /// The camera, how far it is from the bear, and if it sees the bear: 2 yes,
    /// 1 the bear is in the picture but behind something, 0 not in the picture.
    fn sight(&self, bear: &Gd<BfBear>, middle: Vector3) -> (Vector3, f32, u8) {
        let Some(camera) = self.camera() else {
            return (Vector3::ZERO, 0.0, 2);
        };
        let eye = camera.get_global_position();
        let far = (eye - middle).length();
        if !camera.is_position_in_frustum(middle) {
            return (eye, far, 0);
        }
        // The head or the middle must show.
        let clear = [middle, middle + Vector3::UP * 0.15].into_iter().any(|p| {
            let short = eye + (p - eye) * 0.02;
            self.ray(bear, p, short).is_none()
        });
        (eye, far, if clear { 2 } else { 1 })
    }

    /// What the bear could do here besides a run, as bits: 1 a slope to slide
    /// on, 2 a wall to climb, 4 a drop to leap from, 8 water to dive in,
    /// 16 a place for the rope overhead.
    fn options(&self, terrain: &Gd<BfTerrain>, bear: &Gd<BfBear>, middle: Vector3) -> u32 {
        let mut bits = 0;
        let ground = |x: f32, z: f32| {
            let up = Vector3::new(x, middle.y + 2.0, z);
            self.ray(bear, up, up + Vector3::DOWN * 22.0).map(|p| p.y)
        };
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let way = Vector3::new(a.cos(), 0.0, a.sin());
            let h = [2.0f32, 4.0, 6.0, 8.0].map(|d| {
                let p = middle + way * d;
                ground(p.x, p.z)
            });
            let mut before = Some(middle.y - 0.2);
            let mut down = 0;
            for now in h {
                if let (Some(b), Some(n)) = (before, now) {
                    let fall = b - n;
                    if (0.75..2.4).contains(&fall) {
                        down += 1;
                    }
                    if fall > 3.0 {
                        bits |= 4;
                    }
                }
                before = now;
            }
            if down >= 2 {
                bits |= 1;
            }
            if let Some((_, n)) = self.ray_hit(bear, middle, middle + way * 7.0) {
                let high = middle + way * 7.0 + Vector3::UP * 1.2;
                let wall = self.ray(bear, middle + Vector3::UP * 1.2, high).is_some();
                if n.y < 0.6 && wall {
                    bits |= 2;
                }
            }
            for up in [35f32, 50.0, 65.0] {
                let (s, c) = up.to_radians().sin_cos();
                let to = middle + (way * c + Vector3::UP * s) * ROPE_M;
                if let Some((p, _)) = self.ray_hit(bear, middle, to) {
                    if p.y > middle.y + 2.5 {
                        bits |= 16;
                    }
                }
            }
            let p = middle + way * 6.0;
            let t = terrain.bind();
            if t.water_at_point(p.x, middle.y, p.z, 4.0)
                .is_some_and(|w| w.depth > 0.8)
            {
                bits |= 8;
            }
        }
        bits
    }

    /// Sends the changes of the pad to Godot, as a gamepad does.
    fn send(&mut self, a: &mut Active, pad: Pad) {
        let (yaw, pitch, body_yaw) = self.camera().map_or((0.0, 0.27, 0.0), |c| {
            let look = c.bind().look();
            (look.0, look.1, c.get_global_rotation().y)
        });
        // The right stick turns toward the wanted look, not too fast.
        let turn = godot::global::wrapf(
            f64::from(pad.look[0] - yaw),
            -std::f64::consts::PI,
            std::f64::consts::PI,
        ) as f32;
        let tilt = pad.look[1] - pitch;
        let push = |d: f32, dead: f32| {
            if d.abs() < dead {
                0.0
            } else {
                (d * 1.3).clamp(-0.85, 0.85)
            }
        };
        let look = Vector2::new(-push(turn, 0.17), push(tilt, 0.1));
        let stick = stick_for(pad.dir, body_yaw);
        let mut input = Input::singleton();
        for (axis, value, old) in [
            (JoyAxis::LEFT_X, stick[0], a.stick[0]),
            (JoyAxis::LEFT_Y, stick[1], a.stick[1]),
            (JoyAxis::RIGHT_X, look.x, a.sent_look.x),
            (JoyAxis::RIGHT_Y, look.y, a.sent_look.y),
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
            (JoyButton::RIGHT_SHOULDER, pad.jog, a.sent.jog),
            (JoyButton::LEFT_SHOULDER, pad.sew, a.sent.sew),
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
                crate::bear_course::send_key(&mut input, key, down);
            }
        }
        a.stick = stick;
        a.sent = pad;
        a.sent_look = look;
    }

    /// Draws and saves the step that just ran.
    fn film(&self, a: &mut Active) {
        let Some(bear) = self.bear() else {
            return;
        };
        if let Some(mut camera) = self.camera() {
            camera.upcast_mut::<Node3D>().force_update_transform();
        }
        let state = bear.bind().recorder_state();
        let text = |k: &str| state.get(k).map_or(String::new(), |v| v.to_string());
        if let Some(label) = &mut a.label {
            let mut keys = String::new();
            for (on, name) in [
                (a.sent.jump, " JUMP"),
                (a.sent.drop, " B"),
                (a.sent.rope, " ROPE"),
                (a.sent.climb > 0.0, " up"),
                (a.sent.climb < 0.0, " down"),
            ] {
                if on {
                    keys.push_str(name);
                }
            }
            let stop = a.stops.get(a.stop).map_or("", |s| s.kind.name());
            label.set_text(&format!(
                "seed {}  {}  {:.1} s  {}  {:.1} m/s  to: {stop}{keys}",
                a.seed,
                a.pilot.style.name(),
                a.t,
                text("state"),
                bear.get_velocity().length(),
            ));
        }
        RenderingServer::singleton().force_draw();
        let root = self.base().get_tree().get_root();
        if let Some(image) = root.get_texture().and_then(|t| t.get_image()) {
            let path = format!("{}/play/{:05}.jpg", a.out, a.tick / a.film);
            image.save_jpg_ex(&path).quality(0.9).done();
        }
    }
}

//! Trips through a world, as a curious player makes them: the parts without
//! Godot. The node is `crate::bear_trip::BfBearTrip`.
//!
//! - [`Land`] is what the bot knows of the world: heights, water, places to
//!   keep away from.
//! - [`sights`] finds what draws the eye: tops, falls, lakes, cave mouths, rock
//!   forms and high edges. [`plan`] joins some of them to a trip.
//! - [`route`] finds a way between two places. Its costs are the taste of the
//!   player: a careful one goes round a cliff, a reckless one goes over it.
//! - [`Pilot`] turns the way and the state of the bear into a gamepad.

use bf_worldgen::caves::{MouthFront, MouthKind};
use bf_worldgen::highlands::Zone;
use std::collections::BinaryHeap;

pub type P2 = [f32; 2];
pub type P3 = [f32; 3];

fn dist(a: P2, b: P2) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn unit(v: P2) -> P2 {
    let l = v[0].hypot(v[1]);
    if l < 1e-5 {
        [0.0, 0.0]
    } else {
        [v[0] / l, v[1] / l]
    }
}

/// How the player plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Looks before it leaps: plants the spike before an edge, rests, goes
    /// round what is too high.
    Careful,
    /// Runs all the time, takes the short way down and throws the rope late.
    Reckless,
}

impl Style {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "careful" => Some(Self::Careful),
            "reckless" => Some(Self::Reckless),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Careful => "careful",
            Self::Reckless => "reckless",
        }
    }
}

/// The land of one zone.
pub struct Land<'a> {
    pub zone: &'a Zone,
    /// Places to keep away from (x, z, radius): the obstacles, mouths of
    /// shafts, and the places where the bear got stuck.
    pub avoid: Vec<[f32; 3]>,
    /// Rock forms and giants (x, z, reach, top): not in the heights.
    pub forms: Vec<[f32; 4]>,
    /// Places where a climb failed (x, z): another way is better.
    pub hard: Vec<P2>,
    /// The grip of the ground, 0 to 1.
    pub grip: Box<dyn Fn(f32, f32) -> f32 + 'a>,
}

impl Land<'_> {
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.zone.heights.sample_world(x, z)
    }

    /// The level and the depth of the water here.
    pub fn water(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        let here = self.zone.water.at(&self.zone.heights, x, z)?;
        (here.depth > 0.25).then_some((here.level, here.depth))
    }

    /// The top of the ground or of deep water.
    fn top(&self, x: f32, z: f32) -> f32 {
        let h = self.height(x, z);
        self.water(x, z).map_or(h, |w| w.0.max(h))
    }

    /// Tells if an eye at `a` sees a point near the ground at `b`.
    pub fn sees(&self, a: P3, b: P3) -> bool {
        let n = (dist([a[0], a[2]], [b[0], b[2]]) / 3.0).ceil().max(1.0) as i32;
        (1..n).all(|i| {
            let t = i as f32 / n as f32;
            let at = |k: usize| a[k] + (b[k] - a[k]) * t;
            self.height(at(0), at(2)) < at(1) + 0.5
        })
    }
}

/// What a stop of a trip is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StopKind {
    /// A top with a view.
    Top,
    /// The foot of a waterfall.
    Fall,
    /// The deepest place of a lake: dive.
    Lake,
    /// A rock form or a giant: climb it.
    Form,
    /// A high edge: go down it.
    Edge,
    /// A place on the way of a cave.
    Room,
}

impl StopKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Fall => "fall",
            Self::Lake => "lake",
            Self::Form => "form",
            Self::Edge => "edge",
            Self::Room => "room",
        }
    }
}

/// One stop of a trip.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub kind: StopKind,
    pub at: P3,
    /// Where the edge goes down, or the way to the wall of a form.
    pub way: P2,
    pub note: String,
    /// The way there, if it is not over the land (a cave).
    pub line: Vec<P3>,
}

/// The bear stays this near to the centre: the smoke is farther out.
const SAFE_M: f32 = 500.0;

/// Everything that draws the eye in a zone.
pub fn sights(land: &Land) -> Vec<Stop> {
    let mut out = Vec::new();
    let zone = land.zone;
    let mut push = |kind, at: P3, way: P2, note: String| {
        if at[0].hypot(at[2]) < SAFE_M {
            out.push(Stop {
                kind,
                at,
                way,
                note,
                line: Vec::new(),
            });
        }
    };
    let n = (SAFE_M / 8.0) as i32;
    for i in -n..=n {
        for k in -n..=n {
            let (x, z) = (i as f32 * 8.0, k as f32 * 8.0);
            let h = land.height(x, z);
            if land.water(x, z).is_some() {
                continue;
            }
            let ring = |r: f32, steps: i32| {
                (0..steps).map(move |j| {
                    let a = j as f32 * std::f32::consts::TAU / steps as f32;
                    (a, land.height(x + a.cos() * r, z + a.sin() * r))
                })
            };
            // A top: higher than all around, and well over the ground at 40 m.
            let near = ring(8.0, 8).chain(ring(16.0, 12)).chain(ring(30.0, 16));
            if near.map(|r| r.1).fold(f32::MIN, f32::max) < h {
                let mean = ring(40.0, 16).map(|r| r.1).sum::<f32>() / 16.0;
                if h - mean > 10.0 {
                    let note = format!("{:.0} m over the land", h - mean);
                    push(StopKind::Top, [x, h, z], [0.0, 0.0], note);
                }
            }
            // An edge: flat here, and a deep drop 5 m on.
            let flat = ring(2.0, 6).all(|r| (r.1 - h).abs() < 1.2);
            if flat {
                let far = ring(9.0, 12).min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((a, low)) = far.filter(|f| h - f.1 > 9.0) {
                    let note = format!("a drop of {:.0} m", h - low);
                    push(StopKind::Edge, [x, h, z], [a.cos(), a.sin()], note);
                }
            }
        }
    }
    for f in zone.water.falls.iter().filter(|f| f.height_m > 5.0) {
        let foot = f.bottom();
        let note = format!("{:.0} m high", f.height_m);
        push(StopKind::Fall, foot, [-f.dir[0], -f.dir[1]], note);
    }
    for b in &zone.water.bodies {
        let (x, z) = zone.water.world(b.deepest_sample.0, b.deepest_sample.1);
        if b.max_depth_m > 1.5 && b.viscosity < 0.3 {
            // A place in the lake at 15 m from the shore is far enough.
            let note = format!("{:.0} m deep, {:.0} m2", b.max_depth_m, b.area_m2);
            push(StopKind::Lake, [x, b.level, z], [0.0, 0.0], note);
        }
    }
    for f in &land.forms {
        if f[3] > 2.5 {
            let note = format!("{:.0} m high", f[3]);
            let at = [f[0], land.height(f[0], f[1]), f[1]];
            push(StopKind::Form, at, [f[2], 0.0], note);
        }
    }
    out
}

/// The way through a cave: in at one mouth, to the widest room, and out at
/// another one. The points are on the floor, about 2 m apart.
pub fn cave_stop(
    caves: &bf_worldgen::caves::Caves,
    ground: &bf_worldgen::HeightMap,
    system: usize,
) -> Option<(P3, Stop)> {
    let sys = caves.systems.get(system)?;
    let way_of = |mouth: usize| -> Option<(Vec<P3>, f32)> {
        let tour = caves.tour_from(ground, 1e6, system, mouth)?;
        let mut line = vec![sys.mouths[mouth].pos];
        let mut long = 0.0;
        for (p, _) in tour.points.iter().zip(&tour.parts).filter(|x| *x.1 == 1) {
            let q = line[line.len() - 1];
            let d = dist([p[0], p[2]], [q[0], q[2]]);
            if d >= 2.0 {
                long += d;
                line.push([p[0], caves.floor_under(ground, *p, 40.0), p[2]]);
            }
        }
        Some((line, long))
    };
    let mut ways: Vec<(usize, Vec<P3>, f32)> = (0..sys.mouths.len())
        .filter(|&m| sys.mouths[m].kind == MouthKind::Hillside)
        .filter_map(|m| way_of(m).map(|w| (m, w.0, w.1)))
        .filter(|w| w.2 > 15.0)
        .collect();
    // A dry front first, then a way of about 90 m.
    let score = |w: &(usize, Vec<P3>, f32)| {
        let wet = sys.mouths[w.0].front != MouthFront::Ground;
        f32::from(wet) * 200.0 + (w.2 - 90.0).abs()
    };
    ways.sort_by(|a, b| score(a).total_cmp(&score(b)));
    let mut all = ways.iter();
    let first = all.next()?;
    let m = &sys.mouths[first.0];
    let mut line = first.1.clone();
    if let Some(back) = all.next() {
        line.extend(back.1.iter().rev().copied());
    }
    let from = [
        m.pos[0] - m.facing[0] * 8.0,
        0.0,
        m.pos[2] - m.facing[1] * 8.0,
    ];
    let start = [from[0], ground.sample_world(from[0], from[2]), from[2]];
    let note = format!(
        "{} cave, {} mouths, {:.0} m in, {:.0} m in all",
        sys.kind.name(),
        sys.mouths.len(),
        first.2,
        ways.iter().take(2).map(|w| w.2).sum::<f32>()
    );
    let at = line[line.len() - 1];
    Some((
        start,
        Stop {
            kind: StopKind::Room,
            at,
            way: [0.0, 0.0],
            note,
            line,
        },
    ))
}

/// Joins sights to a trip: from a place near the first one, always to the
/// thing that draws the most: new, near and in view. Gives the start and the
/// stops of the `nth` best trip whose start is 150 m from the better ones.
pub fn plan(land: &Land, all: &[Stop], nth: usize) -> Option<(P3, Vec<Stop>)> {
    let worth = |k: StopKind| match k {
        StopKind::Top => 1.0,
        StopKind::Edge => 1.1,
        StopKind::Fall => 1.3,
        StopKind::Lake => 1.1,
        StopKind::Form => 1.2,
        StopKind::Room => 1.4,
    };
    let flat_start = |s: &Stop| -> Option<P3> {
        for r in [28.0f32, 20.0, 38.0] {
            for j in 0..12 {
                let a = j as f32 * std::f32::consts::TAU / 12.0;
                let (x, z) = (s.at[0] + a.cos() * r, s.at[2] + a.sin() * r);
                let h = land.height(x, z);
                let flat = [[2.0, 0.0], [-2.0, 0.0], [0.0, 2.0], [0.0, -2.0]]
                    .iter()
                    .all(|d: &P2| (land.height(x + d[0], z + d[1]) - h).abs() < 0.8);
                let free = land
                    .avoid
                    .iter()
                    .all(|o| dist([o[0], o[1]], [x, z]) > o[2] + 3.0);
                let dry = land.water(x, z).is_none();
                if flat && dry && free && land.sees([x, h + 1.2, z], s.at) {
                    return Some([x, h, z]);
                }
            }
        }
        None
    };
    let mut trips: Vec<(f32, P3, Vec<Stop>)> = Vec::new();
    for first in all {
        let Some(start) = flat_start(first) else {
            continue;
        };
        let mut stops = vec![first.clone()];
        let mut long = dist([start[0], start[2]], [first.at[0], first.at[2]]);
        let mut value = worth(first.kind);
        while stops.len() < 5 && long < 300.0 {
            let here = &stops[stops.len() - 1];
            let eye = [here.at[0], here.at[1] + 1.2, here.at[2]];
            let next = all
                .iter()
                .filter(|s| !stops.iter().any(|o| o.at == s.at))
                .filter_map(|s| {
                    let d = dist([s.at[0], s.at[2]], [eye[0], eye[2]]);
                    if !(18.0..110.0).contains(&d) || !land.sees(eye, s.at) {
                        return None;
                    }
                    let same = stops.iter().filter(|o| o.kind == s.kind).count() as f32;
                    let up = (s.at[1] - here.at[1]).max(0.0);
                    Some((
                        worth(s.kind) / (1.0 + 1.5 * same) - (d + 2.0 * up) / 110.0,
                        d,
                        s,
                    ))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let Some((score, d, s)) = next else {
                break;
            };
            value += score.max(0.05);
            long += d;
            stops.push(s.clone());
        }
        trips.push((value, start, stops));
    }
    trips.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<(P3, Vec<Stop>)> = Vec::new();
    for (_, start, stops) in trips {
        let far = |k: &(P3, Vec<Stop>)| dist([k.0[0], k.0[2]], [start[0], start[2]]) > 150.0;
        if kept.iter().all(far) {
            kept.push((start, stops));
            if kept.len() > nth {
                break;
            }
        }
    }
    kept.into_iter().nth(nth)
}

/// The size of a cell of the way finder, in metres.
const CELL_M: f32 = 1.5;
/// The way finder looks this far around the two places.
const ROOM_M: f32 = 45.0;

/// The time of one step over the land in seconds, as this player sees it.
fn step_cost(style: Style, from: f32, to: f32, wet: (bool, bool), d: f32, grip: f32) -> f32 {
    let rise = to - from;
    let slope = rise.atan2(d).to_degrees();
    let careful = style == Style::Careful;
    if wet.0 && wet.1 {
        return d / 0.8;
    }
    match slope {
        s if s > 50.0 => {
            // A wall that does not hold is worse than a long way round.
            let slip = ((0.7 - grip).max(0.0) * 6.0).exp();
            1.0 + slip * rise.hypot(d) / if careful { 0.4 } else { 0.55 }
        }
        s if s > 0.0 => d / (3.2 - s * 0.04),
        s if s > -22.0 => d / 3.3,
        // A slide is quick.
        s if s > -50.0 => d / if careful { 2.0 } else { 4.5 },
        _ if wet.1 => 0.6,
        _ if careful => 2.0 + -rise / 1.2,
        _ => 0.8 + -rise / 9.0,
    }
}

/// The way over the land from one place to another, with a point each 1.5 m.
pub fn route(land: &Land, style: Style, from: P2, to: P2) -> Option<Vec<P2>> {
    // The form that the bear goes to is not in its own way.
    let to_form = |f: &&[f32; 4]| dist([f[0], f[1]], to) > f[2] * 0.9;
    let forms: Vec<[f32; 4]> = land.forms.iter().filter(to_form).copied().collect();
    let low = [from[0].min(to[0]) - ROOM_M, from[1].min(to[1]) - ROOM_M];
    let size = |k: usize| (((from[k] - to[k]).abs() + 2.0 * ROOM_M) / CELL_M).ceil() as i32 + 1;
    let (w, h) = (size(0), size(1));
    if w * h > 90_000 {
        return None;
    }
    let cell = |p: P2| {
        [
            ((p[0] - low[0]) / CELL_M).round() as i32,
            ((p[1] - low[1]) / CELL_M).round() as i32,
        ]
    };
    let world = |c: [i32; 2]| [low[0] + c[0] as f32 * CELL_M, low[1] + c[1] as f32 * CELL_M];
    let index = |c: [i32; 2]| (c[1] * w + c[0]) as usize;
    let ground: Vec<(f32, bool, bool, f32)> = (0..w * h)
        .map(|i| {
            let p = world([i % w, i / w]);
            let shut = land.avoid.iter().any(|o| dist([o[0], o[1]], p) < o[2]);
            let form = |f: &[f32; 4]| dist([f[0], f[1]], p) < f[2] * 0.9;
            let shut = shut || p[0].hypot(p[1]) > SAFE_M + 60.0 || forms.iter().any(form);
            let hard = land.hard.iter().any(|o| dist(*o, p) < 6.0);
            let grip = (land.grip)(p[0], p[1]) - if hard { 0.5 } else { 0.0 };
            let wet = land.water(p[0], p[1]).is_some();
            (land.top(p[0], p[1]), wet, shut, grip)
        })
        .collect();
    let (start, goal) = (cell(from), cell(to));
    let mut best = vec![f32::INFINITY; (w * h) as usize];
    let mut back = vec![usize::MAX; (w * h) as usize];
    // The queue gives the largest first, so the cost is negative. The bits of
    // a positive number sort as the number does.
    let key = |c: f32| std::cmp::Reverse((c * 1000.0) as u64);
    let mut open = BinaryHeap::new();
    best[index(start)] = 0.0;
    open.push((key(0.0), index(start)));
    let guess = |i: usize| {
        let p = world([i as i32 % w, i as i32 / w]);
        dist(p, to) / 4.6
    };
    let mut done = vec![false; (w * h) as usize];
    while let Some((_, i)) = open.pop() {
        if std::mem::replace(&mut done[i], true) {
            continue;
        }
        if i == index(goal) {
            let mut way = Vec::new();
            let mut at = i;
            while at != usize::MAX {
                way.push(world([at as i32 % w, at as i32 / w]));
                at = back[at];
            }
            way.reverse();
            way.push(to);
            return Some(way);
        }
        let c = [i as i32 % w, i as i32 / w];
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let n = [c[0] + dx, c[1] + dz];
            if n[0] < 0 || n[1] < 0 || n[0] >= w || n[1] >= h {
                continue;
            }
            let j = index(n);
            let (a, b) = (ground[i], ground[j]);
            if b.2 && !a.2 && j != index(goal) {
                continue;
            }
            let d = CELL_M * ((dx * dx + dz * dz) as f32).sqrt();
            let cost = best[i] + step_cost(style, a.0, b.0, (a.1, b.1), d, a.3.min(b.3));
            if cost < best[j] {
                best[j] = cost;
                back[j] = i;
                open.push((key(cost + guess(j)), j));
            }
        }
    }
    None
}

/// The gamepad of one step, in terms of the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    /// The way of the stick in the world (x, z), 0 to 1 long.
    pub dir: P2,
    pub jog: bool,
    /// A: jump.
    pub jump: bool,
    /// B: let go, roll, slide, dive.
    pub drop: bool,
    /// X: the rope.
    pub rope: bool,
    /// Up (1) or down (-1) the rope.
    pub climb: f32,
    /// LB: puts a limb back on.
    pub sew: bool,
    /// Where the player wants to look: the yaw of the camera and its pitch, in
    /// radians.
    pub look: [f32; 2],
}

/// What the player sees and feels in one step.
#[derive(Clone, Copy, Debug, Default)]
pub struct View<'a> {
    pub t: f32,
    pub dt: f32,
    pub pos: P3,
    pub vel: P3,
    /// The word of `BfBear::recorder_state`.
    pub state: &'a str,
    pub on_floor: bool,
    pub diving: bool,
    pub stamina: f32,
    /// The normal of the wall that the bear holds.
    pub wall: Option<P3>,
    /// The normal of the ground at the feet.
    pub floor: P3,
    /// How far the ground is below the feet, at most 40 m.
    pub below: f32,
    /// How far the ground is below the feet 0.5, 1, 1.5, … m ahead on the way
    /// (negative: higher).
    pub ahead: [f32; 10],
    /// A wall is this near in front of the bear, in metres (9: none).
    pub wall_near: f32,
    pub rope_out: bool,
}

/// Why the bear hangs on the rope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hang {
    Swing,
    Down,
    Rest,
    Up,
}

/// The player: keeps the way and the short plans.
#[derive(Debug)]
pub struct Pilot {
    pub style: Style,
    pub way: Vec<P3>,
    /// The next point of the way.
    pub next: usize,
    pub hang: Hang,
    /// A button that the player pressed at a time (for short presses).
    taps: Vec<(char, f32)>,
    /// The time of the last press of each kind.
    last: [f32; 4],
    hang_t: f32,
    planted: bool,
    /// The place and the time where the bear last came on.
    good: (P3, f32),
    /// The stuck bear tries this way until this time.
    aside: Option<(P2, f32)>,
    tries: u32,
    /// The number of times that the bear was stuck for 4 s.
    pub stuck: u32,
    /// The way must be found again.
    pub lost: bool,
    resting: bool,
    /// Walk until this time.
    pub walk_until: f32,
    /// Since when the rope is out and the bear does not hang on it.
    loose: f32,
    /// When the player last asked for another way.
    asked: f32,
    /// The dive of this stop goes on until this time.
    pub dive_until: f32,
    /// Look around until this time.
    pub look_until: f32,
    /// Climb this way until the time: a rock form.
    pub push: Option<(P2, f32)>,
    look: [f32; 2],
    /// The height at which this climb began.
    foot: Option<f32>,
    /// The bear was on the ground before this climb.
    from_ground: bool,
    /// Since when a sitting bear does not slide.
    sat: f32,
    /// When the bear let go to rest on the rope, or less than 0.
    rest_try: f32,
    /// No rest on the rope before this time.
    no_rest: f32,
}

/// The way has a point each so many metres.
const WAY_M: f32 = 0.5;
const TAP_S: f32 = 0.12;

impl Pilot {
    pub fn new(style: Style) -> Self {
        Self {
            style,
            way: Vec::new(),
            next: 0,
            hang: Hang::Swing,
            taps: Vec::new(),
            last: [-9.0; 4],
            hang_t: 0.0,
            planted: false,
            good: ([0.0; 3], 0.0),
            aside: None,
            tries: 0,
            stuck: 0,
            lost: false,
            resting: false,
            walk_until: 0.0,
            loose: 0.0,
            asked: 0.0,
            dive_until: 0.0,
            look_until: 0.0,
            push: None,
            look: [0.0, 0.25],
            foot: None,
            from_ground: false,
            sat: 0.0,
            rest_try: -1.0,
            no_rest: 0.0,
        }
    }

    /// Gives the player a new way.
    pub fn go(&mut self, way: Vec<P3>, pos: P3, t: f32) {
        // A point each half metre.
        self.way = way.first().copied().into_iter().collect();
        for w in way.windows(2) {
            let n = (dist([w[0][0], w[0][2]], [w[1][0], w[1][2]]) / WAY_M)
                .ceil()
                .max(1.0) as i32;
            for i in 1..=n {
                let part = i as f32 / n as f32;
                self.way
                    .push([0, 1, 2].map(|k| w[0][k] + (w[1][k] - w[0][k]) * part));
            }
        }
        self.next = 0;
        self.lost = false;
        self.good = (pos, t);
        self.aside = None;
        self.tries = 0;
    }

    /// How much of the way is left, in metres.
    pub fn left(&self, pos: P3) -> f32 {
        let Some(p) = self.way.get(self.next) else {
            return 0.0;
        };
        let rest: f32 = self.way[self.next..]
            .windows(2)
            .map(|w| dist([w[0][0], w[0][2]], [w[1][0], w[1][2]]))
            .sum();
        dist([p[0], p[2]], [pos[0], pos[2]]) + rest
    }

    fn tap(&mut self, key: char, t: f32) {
        let k = "ABX".find(key).unwrap_or(3);
        if t - self.last[k] > 0.35 {
            self.taps.push((key, t));
            self.last[k] = t;
        }
    }

    /// The point of the way that the player runs to.
    fn aim(&mut self, v: &View) -> P3 {
        let here = [v.pos[0], v.pos[2]];
        // The nearest of the next points, so that a slide or a fall can skip
        // some of them.
        let to = (self.next + 50).min(self.way.len());
        let mut best = (f32::MAX, self.next);
        for i in self.next..to {
            let p = self.way[i];
            let up = (p[1] - v.pos[1]).abs() * 0.35;
            let d = dist([p[0], p[2]], here) + up;
            if d < best.0 {
                best = (d, i);
            }
        }
        self.next = best.1;
        let reach = if v.state == "climb" { 1.2 } else { 2.6 };
        let i = (self.next + (reach / WAY_M) as usize).min(self.way.len().saturating_sub(1));
        if best.0 > 9.0 && v.on_floor && v.t - self.asked > 3.0 {
            self.asked = v.t;
            self.lost = true;
        }
        self.way.get(i).copied().unwrap_or(v.pos)
    }

    /// The gamepad for this step.
    pub fn step(&mut self, v: &View) -> Pad {
        let t = v.t;
        let careful = self.style == Style::Careful;
        let aim = self.aim(v);
        let mut dir = unit([aim[0] - v.pos[0], aim[2] - v.pos[2]]);
        if let Some((d, until)) = self.push {
            if t < until {
                dir = d;
            } else {
                self.push = None;
            }
        }
        let mut pad = Pad {
            jog: true,
            ..Pad::default()
        };
        let mut pitch = 0.27;
        let speed = v.vel[0].hypot(v.vel[2]);
        self.planted &= v.rope_out;
        // The player sees that the bear does not come on.
        let moved = {
            let d = |k: usize| v.pos[k] - self.good.0[k];
            (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
        };
        let waits = t < self.look_until || t < self.dive_until;
        if moved > 0.8 || waits || matches!(v.state, "tumble" | "rope") {
            self.good = (v.pos, t);
            self.tries = 0;
        }
        let still = t - self.good.1;
        match v.state {
            "tumble" => {
                pad.dir = dir;
            }
            "climb" | "slide" | "mantle" => {
                let n = v.wall.unwrap_or([-dir[0], 0.0, -dir[1]]);
                let into = unit([-n[0], -n[2]]);
                // A bear that came to the wall on the ground goes over it.
                let foot = *self.foot.get_or_insert(v.pos[1]);
                let over = self.from_ground && v.pos[1] < foot + 5.0;
                let up = aim[1] > v.pos[1] - 0.4 || over || self.push.is_some();
                // To the side along the wall, toward the way.
                let side = [into[1], -into[0]];
                let s = (dir[0] * side[0] + dir[1] * side[1]).clamp(-0.8, 0.8);
                let s = if self.push.is_some() { 0.0 } else { s * 0.7 };
                pitch = if up { -0.15 } else { 0.5 };
                if up {
                    pad.dir = unit([into[0] + side[0] * s, into[1] + side[1] * s]);
                    if !careful && v.stamina > 0.55 && t - self.last[0] > 1.1 {
                        self.tap('A', t);
                    }
                    let spent = if careful { 0.28 } else { 0.1 };
                    if v.stamina < spent && !v.rope_out && v.pos[1] > foot + 1.2 && t > self.no_rest
                    {
                        self.tap('X', t);
                        self.planted = true;
                    } else if v.stamina < spent && self.planted && v.rope_out && self.rest_try < 0.0
                    {
                        self.hang = Hang::Rest;
                        self.tap('B', t);
                        self.rest_try = t;
                    }
                } else if !careful || v.below < 1.2 || v.rope_out {
                    self.hang = Hang::Down;
                    self.hang_t = 0.0;
                    self.tap('B', t);
                } else {
                    pad.dir = [-into[0], -into[1]];
                }
                dir = into;
            }
            "rope" => {
                self.hang_t += v.dt;
                let higher = aim[1] > v.pos[1] + 2.0;
                match self.hang {
                    Hang::Rest => {
                        if v.stamina > 0.92 {
                            pad.climb = 1.0;
                            pad.dir = dir;
                        }
                    }
                    Hang::Down => {
                        pad.climb = -1.0;
                        pad.dir = [0.0, 0.0];
                        pitch = 0.7;
                        if v.below < 0.7 || self.hang_t > 16.0 {
                            self.tap('B', t);
                        }
                    }
                    Hang::Up => {
                        pad.climb = 1.0;
                        pad.dir = dir;
                        pitch = -0.2;
                        if self.hang_t > 22.0 {
                            self.tap('A', t);
                        }
                    }
                    Hang::Swing => {
                        pad.dir = dir;
                        pitch = 0.1;
                        let ahead = v.vel[0] * dir[0] + v.vel[2] * dir[1];
                        if higher && self.hang_t > 0.4 {
                            self.hang = Hang::Up;
                        } else if self.hang_t > 0.35 && v.vel[1] > 0.8 && ahead > 1.8 {
                            self.tap('A', t);
                        } else if self.hang_t > 7.0 {
                            self.hang = if v.below < 14.0 { Hang::Down } else { Hang::Up };
                            self.hang_t = 0.0;
                        }
                    }
                }
            }
            "swim" => {
                pad.dir = dir;
                // A tired swimmer takes it slowly.
                let (low, full) = if careful { (0.4, 0.8) } else { (0.2, 0.6) };
                self.resting = v.stamina < low || self.resting && v.stamina < full;
                pad.jog = !self.resting;
                pitch = 0.3;
                if t < self.dive_until {
                    pad.drop = true;
                    pitch = 0.35;
                } else if v.diving {
                    pad.jump = true;
                } else if v.wall_near < 0.5 && t - self.last[0] > 1.0 {
                    self.tap('A', t);
                }
            }
            "jump" | "fall" => {
                pad.dir = dir;
                let deep = if careful { 1.6 } else { 3.0 };
                if v.vel[1] < -2.5 && v.below > deep && !v.rope_out && t - self.last[2] > 0.5 {
                    self.hang = if careful { Hang::Down } else { Hang::Swing };
                    self.hang_t = 0.0;
                    self.tap('X', t);
                }
                pitch = if v.below > 3.0 { 0.45 } else { 0.27 };
            }
            "seat_slide" => {
                pad.dir = dir;
                pitch = 0.4;
                // A bear that sits still on a steep face: down again, and
                // no rest on the rope for a while.
                if speed > 0.4 {
                    self.sat = t;
                } else if t - self.sat > 2.5 {
                    self.no_rest = t + 20.0;
                    self.sat = t;
                    self.lost = true;
                    self.planted = false;
                    self.aside = Some((unit([v.floor[0], v.floor[2]]), t + 1.5));
                    self.tap(if v.rope_out { 'X' } else { 'B' }, t);
                }
                // The edge of a drop under the slide: leap off it.
                if v.ahead[1] > 2.0 && !careful {
                    self.tap('A', t);
                } else if careful && speed > 5.0 {
                    pad.dir = unit([-v.vel[0], -v.vel[2]]);
                }
            }
            _ => self.on_feet(v, dir, speed, &mut pad, &mut pitch),
        }
        if v.state != "rope" {
            self.hang_t = 0.0;
        }
        // The rest on the rope only works if the bear hangs.
        if self.rest_try >= 0.0 && t - self.rest_try > 1.2 {
            if v.state != "rope" {
                self.no_rest = t + 20.0;
                self.planted = false;
                self.tap('X', t);
            }
            self.rest_try = -1.0;
        }
        if !matches!(v.state, "seat_slide" | "climb" | "slide") {
            self.sat = t;
        }
        if !matches!(v.state, "climb" | "slide" | "rope") {
            self.foot = None;
            self.from_ground = v.on_floor || v.below < 0.8;
        }
        // A rope that is out and holds nobody holds the bear back.
        if !v.rope_out || matches!(v.state, "rope" | "climb" | "slide") || self.hang == Hang::Down {
            self.loose = t;
        } else if t - self.loose > 1.2 {
            self.planted = false;
            self.tap('X', t);
        }
        self.free_the_bear(v, still, &mut pad, &mut dir);
        if t < self.look_until {
            pad.dir = [0.0, 0.0];
            pad.jog = false;
            self.look[0] += 1.4 * v.dt;
        } else if dir != [0.0, 0.0] {
            self.look[0] = (-dir[0]).atan2(-dir[1]);
        }
        self.look[1] = pitch;
        pad.look = self.look;
        self.taps.retain(|(_, at)| t - at < TAP_S);
        for (key, _) in &self.taps {
            match key {
                'A' => pad.jump = true,
                'B' => pad.drop = true,
                _ => pad.rope = true,
            }
        }
        pad
    }

    fn on_feet(&mut self, v: &View, dir: P2, speed: f32, pad: &mut Pad, pitch: &mut f32) {
        let t = v.t;
        let careful = self.style == Style::Careful;
        pad.dir = dir;
        if careful {
            // Walks when the stamina is low, until most of it is back.
            if v.stamina < 0.3 {
                self.resting = true;
            } else if v.stamina > 0.75 {
                self.resting = false;
            }
            if self.resting || t < self.walk_until {
                pad.jog = false;
            }
        } else {
            // Even this player stops for breath before the next wall.
            let wall = v.ahead[5] < -2.5 || v.wall_near < 1.0;
            self.resting = (v.stamina < 0.15 && wall || self.resting) && v.stamina < 0.7;
            if self.resting {
                pad.dir = [0.0, 0.0];
                pad.jog = false;
                self.good.1 = t;
            }
        }
        // The rope is out and of no more use here.
        if v.rope_out
            && self.hang == Hang::Down
            && v.on_floor
            && self.planted
            && t - self.last[2] > 1.5
        {
            if v.ahead[1] < 1.5 && v.below < 0.5 {
                self.tap('X', t);
                self.planted = false;
            }
        } else if v.rope_out && !self.planted && t - self.last[2] > 0.8 {
            self.tap('X', t);
        }
        // How the ground goes on: a drop in the next 1.5 m, or a hill down.
        let drop = v.ahead[0].max(v.ahead[1]).max(v.ahead[2]);
        let hill = v.ahead[7] / 4.0;
        let steps = v.ahead.windows(2).any(|w| w[1] - w[0] > 1.0);
        let fall = if careful { 1.3 } else { 2.2 };
        if drop > fall && steps {
            *pitch = 0.55;
            if careful {
                pad.jog = false;
                self.walk_until = t + 1.0;
                if !v.rope_out {
                    pad.dir = [0.0, 0.0];
                    if speed < 0.4 {
                        self.tap('X', t);
                        self.planted = true;
                        self.hang = Hang::Down;
                    }
                }
            } else if v.ahead[0] > 0.8 || v.ahead[1] > 1.5 {
                self.tap('A', t);
            }
        } else if hill > 0.4 && !steps {
            *pitch = 0.42;
            if !careful && speed > 2.0 && t - self.last[1] > 1.5 {
                self.tap('B', t);
            } else if careful {
                pad.jog = false;
            }
        } else if v.wall_near < 0.7 {
            *pitch = -0.1;
            // Up a high wall: jump and throw the spike over it.
            let high = -v.ahead[3].min(v.ahead[5]);
            if (4.0..13.0).contains(&high)
                && !v.rope_out
                && self.tries == 0
                && t - self.last[2] > 6.0
            {
                self.tap('A', t);
                self.hang = Hang::Up;
                self.last[2] = t - 5.75;
            }
        }
        // The throw comes a moment after the jump.
        if self.hang == Hang::Up && !v.rope_out && !v.on_floor && t - self.last[0] < 0.5 {
            self.tap('X', t);
        }
    }

    /// What a player does when the bear does not come on: a jump, then to the
    /// side, then the rope, then another way.
    fn free_the_bear(&mut self, v: &View, still: f32, pad: &mut Pad, dir: &mut P2) {
        let t = v.t;
        if let Some((d, until)) = self.aside {
            if t < until {
                pad.dir = d;
                *dir = d;
                return;
            }
            self.aside = None;
        }
        let want = [1.2, 2.2, 3.4, 5.0][(self.tries as usize).min(3)];
        if still < want {
            return;
        }
        self.tries += 1;
        let turn = |a: f32| {
            let (s, c) = a.to_radians().sin_cos();
            [dir[0] * c - dir[1] * s, dir[0] * s + dir[1] * c]
        };
        match self.tries {
            1 => self.tap('A', t),
            2 => self.aside = Some((turn(75.0), t + 0.9)),
            3 => {
                self.stuck += 1;
                self.aside = Some((turn(-80.0), t + 1.2));
                self.tap('A', t);
            }
            _ => {
                self.lost = true;
                self.aside = Some((turn(170.0), t + 1.2));
                self.tries = 1;
                self.good.1 = t;
                if matches!(v.state, "climb" | "slide") {
                    self.tap('B', t);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_careful_player_goes_round_and_a_reckless_one_goes_down() {
        // A step of 3 m down: the careful one pays much more for it.
        let careful = step_cost(Style::Careful, 3.0, 0.0, (false, false), 1.5, 1.0);
        let reckless = step_cost(Style::Reckless, 3.0, 0.0, (false, false), 1.5, 1.0);
        assert!(careful > 3.0 * reckless, "{careful} {reckless}");
        // Flat ground is the same for both.
        let flat = |s| step_cost(s, 0.0, 0.0, (false, false), 1.5, 1.0);
        assert_eq!(flat(Style::Careful), flat(Style::Reckless));
    }

    #[test]
    fn the_player_runs_along_the_way() {
        let mut p = Pilot::new(Style::Reckless);
        let way = (0..20).map(|i| [i as f32 * 1.5, 0.0, 0.0]).collect();
        p.go(way, [0.0; 3], 0.0);
        let view = View {
            state: "jog",
            on_floor: true,
            stamina: 1.0,
            wall_near: 9.0,
            pos: [6.0, 0.0, 0.0],
            ..View::default()
        };
        let pad = p.step(&view);
        assert!(pad.dir[0] > 0.99 && pad.jog && !pad.jump, "{pad:?}");
        assert!(
            (p.left(view.pos) - 22.5).abs() < 1.0,
            "{}",
            p.left(view.pos)
        );
    }

    #[test]
    fn a_careful_player_plants_the_spike_before_an_edge() {
        let mut p = Pilot::new(Style::Careful);
        p.go(vec![[0.0; 3], [5.0, -6.0, 0.0]], [0.0; 3], 0.0);
        let mut ahead = [0.0; 10];
        ahead[2..].fill(6.0);
        let view = View {
            t: 1.0,
            state: "idle",
            on_floor: true,
            stamina: 1.0,
            wall_near: 9.0,
            ahead,
            ..View::default()
        };
        let pad = p.step(&view);
        assert!(pad.rope && pad.dir == [0.0, 0.0], "{pad:?}");
    }
}

//! A river that makes its own cave: it sinks into one side of a hill and comes
//! out at the other. A walk along it is a walk through the hill.
//!
//! The way changes every 30 to 50 m, because the rock does: a tall canyon, a low
//! wide gallery with banks, a hall whose roof fell in, a dip that is full of
//! water to the roof (a dive with a bell of air), a tube. The river is the red
//! thread: the bear hears it, loses it, and finds it again.

use super::super::build::Rng;
use super::super::forms::{Trench, DIP, RIVER_LAKE};
use super::dig::{flat, go, heading, up, Dig, Ground, Sect, Step, V3};
use super::{Place, Size};
use crate::detmath::sin_cos;
use std::f32::consts::{PI, TAU};

/// The distance between two steps of the way.
const STEP_M: f32 = 6.0;

/// What a part of the way is like.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// A tall narrow trench.
    Canyon,
    /// A low wide slot under one bed.
    Low,
    /// A tube.
    Tube,
    /// A high gallery.
    Gallery,
    /// The roof fell in: the river goes round a hill of blocks.
    Hall,
    /// Under water to the roof, with air in the middle.
    Dive,
    /// A crack that the bear just fits through. A hall comes after it.
    Squeeze,
}

/// A hall of the river: its room, the floor in its middle and its size.
#[derive(Clone, Copy)]
struct Big {
    room: usize,
    at: V3,
    high: f32,
    /// The step of the way in its middle.
    step: usize,
}

/// A line through a hill: the heading, its length and the rise for each metre.
#[derive(Clone, Copy)]
pub(super) struct Line {
    way: f32,
    pub long: f32,
    rise: f32,
}

/// Looks for a line from `p` through the hill to the day on its other side.
pub(super) fn through(g: &Ground, r: &mut Rng, p: &Place) -> Option<Line> {
    const LONG_M: (f32, f32) = (90.0, 520.0);
    let (least, most) = LONG_M;
    let uphill = heading(p.up);
    let mut best: Option<(f32, Line)> = None;
    for _ in 0..14 {
        let way = uphill + r.range(-1.2, 1.2);
        let rise = r.range(0.012, 0.11);
        let mut m = 6.0;
        let mut thin = 0.0;
        while m <= most {
            let q = go([p.x, p.y + rise * m, p.z], way, m);
            let cover = g.land.at(q[0], q[2]) - q[1];
            if m < 24.0 {
                // The first part is the mouth.
                m += STEP_M;
                continue;
            }
            if cover < 7.0 {
                break;
            }
            if cover < 16.0 {
                thin += STEP_M;
            }
            m += STEP_M;
        }
        if m < least || m > most || thin > 0.4 * m {
            continue;
        }
        let good = m * r.range(0.6, 1.0) - thin;
        if best.as_ref().is_none_or(|b| good > b.0) {
            best = Some((good, Line { way, long: m, rise }));
        }
    }
    best.map(|b| b.1)
}

/// True if two rivers with these lines and starts never come near each other.
pub(super) fn apart(a: (&Place, &Line), b: (&Place, &Line)) -> bool {
    const NEAR_M: f32 = 90.0;
    const LEVELS_M: f32 = 60.0;
    let at = |(p, l): (&Place, &Line), t: f32| {
        go([p.x, p.y + l.rise * l.long * t, p.z], l.way, l.long * t)
    };
    (0..=24).all(|i| {
        let q = at(a, i as f32 / 24.0);
        (0..=24).all(|k| {
            let o = at(b, k as f32 / 24.0);
            flat(q, o) > NEAR_M || (q[1] - o[1]).abs() > LEVELS_M
        })
    })
}

impl Part {
    /// The section at the part `t` (0 to 1) of the way through this part.
    fn sect(self, r: &mut Rng, t: f32, k: [f32; 3]) -> Sect {
        let bow = 4.0 * t * (1.0 - t);
        let swell = 1.0 + 0.22 * sin_cos(TAU * (t * 1.7 + k[0])).0 + r.range(-0.06, 0.06);
        match self {
            Part::Canyon => {
                Sect::slot((1.7 + 1.9 * k[1]) * swell, 10.0 + (9.0 + 22.0 * k[2]) * bow)
                    .prof([0.95, 1.0, 0.7, 0.9])
            }
            Part::Low => Sect::slot(
                (5.0 + 5.0 * k[1]) * (0.7 + 0.3 * bow) * swell,
                3.4 + 1.6 * k[2],
            )
            .round(1.2),
            Part::Tube => Sect::oval((2.8 + 2.0 * k[1]) * swell, (5.0 + 3.5 * k[2]) * swell),
            Part::Gallery => Sect::slot((3.4 + 2.6 * k[1]) * swell, (8.0 + 6.0 * k[2]) * swell)
                .prof([1.0, 1.0, 0.85, 0.45]),
            Part::Hall => Sect::slot(4.0 + 3.0 * k[1], 8.0 + 4.0 * k[2]).prof([1.0, 1.0, 0.9, 0.5]),
            Part::Squeeze => Sect::slot(1.15 + 0.3 * k[1], 3.0 + 3.0 * k[2] * bow),
            Part::Dive => Sect::oval(2.7 + 1.1 * k[1], 4.2 + 0.8 * k[2]),
        }
    }
}

/// Digs the cave of a river. `None` if no hill here has two sides.
pub(super) fn river(d: &mut Dig, r: &mut Rng, p: &Place, line: Line) -> Option<()> {
    let size = if line.long < 200.0 {
        Size::Middle
    } else {
        Size::Big
    };
    // The river comes out here: a wide mouth under one bed, or a tall one.
    let door = match r.below(3) {
        0 => Sect::slot(r.range(3.5, 6.5), r.range(4.0, 6.5)).round(1.4),
        1 => Sect::slot(r.range(2.6, 4.2), r.range(8.0, 14.0)).prof([1.0, 1.05, 0.95, 0.55]),
        _ => Sect::oval(r.range(3.0, 5.0), r.range(5.5, 9.0)),
    };
    // A smaller one on a side with little room.
    let small = Sect::oval(r.range(2.2, 2.8), r.range(4.2, 5.5));
    let start = d.door(p, door, 0.0).or_else(|| d.door(p, small, 0.0))?;
    let from = start.at;
    // The bends of the river on its way.
    let n = ((line.long - flat([p.x, 0.0, p.z], [from[0], 0.0, from[2]]) - 14.0) / STEP_M) as usize;
    if n < 8 {
        return None;
    }
    let (wave, phase) = (r.range(55.0, 95.0), r.range(0.0, TAU));
    let wide = r.range(8.0, 22.0).min(0.12 * line.long);
    let far = go(from, line.way, n as f32 * STEP_M);
    let across = line.way + 0.5 * PI;
    let place = |i: usize, bend: f32| -> V3 {
        let t = i as f32 / n as f32;
        let m = i as f32 * STEP_M;
        let c = [0, 1, 2].map(|k| from[k] + (far[k] - from[k]) * t);
        let side =
            wide * sin_cos(TAU * m / wave + phase).0 + 0.4 * wide * sin_cos(TAU * m / 31.0).0;
        let out = side * (4.0 * t).min(4.0 * (1.0 - t)).min(1.0) * bend;
        let mut q = go(c, across, out);
        q[1] = from[1] + line.rise * m;
        q
    };
    // The parts, each another one than the last.
    let mut at = 0;
    let mut node = start.node;
    let mut last = Part::Tube;
    let mut dives = 0;
    let mut halls: Vec<Big> = Vec::new();
    let cut = Cut::new(&mut r.fork(611));
    let mut line_of: Vec<(V3, f32)> = Vec::new();
    let mut gorge: Vec<(usize, V3, Sect)> = Vec::new();
    let mut stops: Vec<(usize, V3)> = Vec::new();
    let mut run: Option<(usize, Vec<Step>)> = None;
    let mut from_lake: Option<Step> = None;
    'way: while at < n {
        // A squeeze is short, and the hall behind it is a surprise.
        let (squeeze, behind) = (next_is(&last, r), last == Part::Squeeze);
        let long = if squeeze { 3 } else { 5 + r.below(4) as usize }.min(n - at);
        let left = n - at - long;
        let long = if left < 4 { n - at } else { long };
        let first = at == 0;
        let end = at + long == n;
        let squeeze = squeeze && !first && !end && left > 8;
        let part = loop {
            let c = [
                (Part::Canyon, 1.6),
                (Part::Low, 1.2),
                (Part::Tube, 0.5),
                (Part::Gallery, 1.1),
                (Part::Hall, if first || end { 0.0 } else { 1.0 }),
                (
                    Part::Dive,
                    if first || end || dives > 0 { 0.0 } else { 1.4 },
                ),
            ];
            if squeeze {
                break Part::Squeeze;
            }
            if behind && !end {
                break Part::Hall;
            }
            let c = c[r.pick(&c.map(|c| c.1))].0;
            if c != last {
                break c;
            }
        };
        let last_wet = run.is_some();
        last = part;
        let k = [r.f(), r.f(), r.f()];
        // The river is deep in most halls: a lake between two banks.
        let lake = part == Part::Hall && r.f() < 0.7;
        let deep = match part {
            Part::Dive => 6.4,
            _ if lake => r.range(3.0, 5.5),
            _ => 0.0,
        };
        let tube = match part {
            Part::Squeeze => Sect::slot(1.1, 2.9),
            _ => Sect::oval(2.0, 3.8),
        };
        let mut steps: Vec<Step> = Vec::with_capacity(long + 1);
        for i in 0..=long {
            let t = i as f32 / long as f32;
            let s = part.sect(r, t, k);
            // A smaller way, or a straighter one, where the hill is thin.
            let found = [
                (1.0, 1.0f32),
                (1.0, 0.5),
                (0.7, 1.0),
                (0.7, 0.3),
                (0.45, 0.0),
            ]
            .iter()
            .find_map(|&(f, bend)| {
                let mut q = place(at + i, bend);
                q[1] -= deep * (4.0 * t * (1.0 - t)).min(1.0);
                let mut s = Sect {
                    half: (s.half * f).max(tube.half),
                    high: (s.high * f).max(tube.high),
                    ..s
                };
                // The bell of air over the middle of a dive.
                if part == Part::Dive && 2 * i == long / 2 * 2 {
                    s.high += 5.0;
                }
                d.fits(q, &s).then_some((q, s))
            });
            match found {
                Some(s) => steps.push(s),
                // The hill ends sooner here: the river sank into it at the end
                // of the last part.
                None if stops.len() >= 3 && last_wet => break 'way,
                None => return None,
            }
        }
        if let Some(l) = stops.last() {
            // The parts meet at one place.
            steps[0].0 = l.1;
        } else {
            steps[0].0 = from;
        }
        let (q, s) = steps[long];
        let next = d.joint(q, &s);
        // The level of the river, also where its bed is deep.
        line_of.extend(steps.iter().enumerate().map(|(i, (q, s))| {
            let t = i as f32 / long as f32;
            (up(*q, deep * (4.0 * t * (1.0 - t)).min(1.0)), s.half)
        }));
        let e = d.plain_way(node, next, &steps);
        gorge.extend(
            steps
                .iter()
                .skip(usize::from(!gorge.is_empty()))
                .map(|&(q, s)| {
                    // (No ledge in a cave under water, or in a crack.)
                    let high = match part {
                        Part::Dive | Part::Squeeze => 0.0,
                        _ => s.high,
                    };
                    (e, q, Sect { high, ..s })
                }),
        );
        match part {
            Part::Dive | Part::Hall if deep > 0.0 => {
                dives += usize::from(part == Part::Dive);
                let low = steps[long / 2].0;
                // A hall is open at both ends: its lake stays in the channel.
                let over = if part == Part::Hall { -0.25 } else { 0.4 };
                d.pool(up(low, 0.5), steps[0].0[1].min(q[1]) + over);
                if let Some(p) = d.extra.pools.last_mut() {
                    p.note = if part == Part::Dive { DIP } else { RIVER_LAKE };
                }
            }
            _ => {
                // One river from dive to dive. The other parts of its way keep an
                // empty bed: no second stream comes there.
                let more = usize::from(run.is_some());
                let (_, all) =
                    run.get_or_insert_with(|| (e, from_lake.take().into_iter().collect()));
                all.extend_from_slice(&steps[more..]);
                if more > 0 {
                    bed(d, e, &[], cut);
                }
            }
        }
        if deep > 0.0 || end {
            if let Some((e, mut all)) = run.take() {
                if deep > 0.0 {
                    // The river leaves the water of this part over its edge.
                    all.push(between(&steps[0], &steps[1], 0.25));
                }
                bed(d, e, &all, cut);
            }
        }
        // And it runs down into that water on the other side.
        from_lake = (deep > 0.0).then(|| steps[long - 1]);
        if part == Part::Hall {
            let level = steps.iter().map(|s| s.0[1]).fold(f32::MIN, f32::max);
            let mut q = steps[steps.len() / 2].0;
            q[1] = level.min(q[1] + deep);
            if let Some((room, high)) = hall(d, r, (next, node), q, &steps, lake) {
                halls.push(Big {
                    room,
                    at: q,
                    high,
                    step: line_of.len() - 1 - long / 2,
                });
            }
        }
        at += long;
        node = next;
        stops.push((next, q));
    }
    if let Some((e, all)) = run.take() {
        bed(d, e, &all, cut);
    }
    // Out to the day, where the river sinks into the hill.
    let s = Sect::slot(r.range(2.4, 4.5), r.range(4.5, 9.0)).prof([1.0, 1.05, 0.95, 0.7]);
    let w = line.way;
    let ways = [w, w + 0.4, w - 0.4, w + 0.9, w - 0.9];
    let small = Sect::oval(r.range(2.1, 2.7), r.range(4.0, 5.5));
    let ends = || stops.iter().rev().take(3);
    let out = |d: &mut Dig, s: Sect| ends().any(|&(n, q)| d.exit(n, q, &ways, s, 70.0));
    if !out(d, s) && !out(d, small) {
        // Or the river falls in from above, down a shaft.
        let hole = Sect::slot(r.range(2.4, 5.0), 10.0).prof([1.1, 1.0, 0.9, 1.0]);
        const SHAFT_M: f32 = 60.0;
        let shaft = ends().any(|&(n, q)| d.ground(q) - q[1] < SHAFT_M && d.pit(n, q, hole));
        if !shaft {
            return None;
        }
    }
    balconies(d, r, &halls, &line_of);
    ledges(d, &mut r.fork(612), &gorge);
    // Old dry ways, higher up.
    let sides = size.of([1, 2, 4]);
    for (k, &(n, q)) in stops.iter().enumerate().take(sides + 1).skip(1) {
        let rng = &mut r.fork(700 + k as i32);
        let turn = if rng.f() < 0.5 { 1.3 } else { -1.3 };
        let turn = turn + rng.range(-0.3, 0.3);
        super::flow::side_way(d, rng, n, q, w + turn, size);
    }
    Some(())
}

/// A step at the part `t` of the way from one step to another.
fn between(a: &Step, b: &Step, t: f32) -> Step {
    ([0, 1, 2].map(|k| a.0[k] + (b.0[k] - a.0[k]) * t), a.1)
}

/// How the river cuts down into the floor of its cave.
#[derive(Clone, Copy)]
struct Cut {
    /// The least that it cut, in metres.
    deep: f32,
    /// The height of its falls.
    fall: f32,
    /// The length of its bends and of its pools, and where they start.
    bend: (f32, f32),
    pool: (f32, f32),
}

impl Cut {
    fn new(r: &mut Rng) -> Self {
        Self {
            deep: r.range(1.3, 2.8),
            fall: r.range(1.8, 4.2),
            bend: (r.range(21.0, 36.0), r.range(0.0, TAU)),
            pool: (r.range(34.0, 60.0), r.range(0.0, TAU)),
        }
    }
}

/// A place on the bed of a river: the middle of the old floor, half the width of
/// the cave, the heading up the stream, and the room for a slot (0 to 1).
struct Reach {
    at: V3,
    half: f32,
    way: f32,
    room: f32,
}

/// The height of the bed at each place, and the places where the river comes down
/// a step. The bed is level between the steps: a river cuts its way back from
/// fall to fall. The first place is the lowest one.
fn levels(line: &[Reach], cut: Cut) -> (Vec<f32>, Vec<usize>) {
    /// A pool under a fall goes this many places down the stream.
    const PLUNGE: usize = 3;
    const PLUNGE_M: f32 = 1.5;
    /// The least step that is a fall.
    const STEP_UP_M: f32 = 0.9;
    let last = line.len().saturating_sub(1);
    let mut low: Vec<f32> = Vec::with_capacity(line.len());
    let mut falls = Vec::new();
    for (i, q) in line.iter().enumerate() {
        // Both ends are level with the floor: there the next part starts.
        let start = (i as f32 / 4.0).min(1.0);
        let end = if i + 2 > last { 0.0 } else { 1.0 };
        let want = q.at[1] - cut.deep * q.room * start * end;
        let Some(&l) = low.last() else {
            low.push(want);
            continue;
        };
        // In a narrow place there is no shelf to go past a deep slot.
        let most = STEP_UP_M + (cut.fall - STEP_UP_M) * q.room * end;
        low.push(if want < l {
            want.max(l - 0.9)
        } else if want - l > most {
            falls.push(i);
            want
        } else {
            l
        });
    }
    for &f in &falls {
        for k in 1..=PLUNGE.min(f) {
            if falls.contains(&(f - k)) {
                break;
            }
            low[f - k] -= PLUNGE_M * line[f - k].room * if k == PLUNGE { 0.5 } else { 1.0 };
        }
    }
    (low, falls)
}

/// The bed of the river in the floor of a part. The water filled the whole cave
/// once. Then it fell, and cut a slot in the floor that winds from wall to wall.
/// The old floor stands beside it as shelves. The slot has steps: the river falls
/// from one level into a pool on the next one.
fn bed(d: &mut Dig, edge: usize, steps: &[Step], cut: Cut) {
    const DEEP_M: f32 = 1.1;
    let line = |edge| Trench {
        edge,
        path: Vec::new(),
        half_width_m: Vec::new(),
        depth_m: Vec::new(),
        rise_m: Vec::new(),
    };
    let (mut t, mut slot) = (line(edge), line(edge));
    let n = steps.len().saturating_sub(1);
    // Every 2 m, so that the line is smooth.
    let last = 3 * n;
    let mut way_up: Vec<Reach> = Vec::with_capacity(last + 1);
    for i in 0..=last {
        if n == 0 {
            break;
        }
        let k = (i / 3).min(n - 1);
        let f = i as f32 / 3.0 - k as f32;
        let ((a, s), (b, u)) = (steps[k], steps[k + 1]);
        let half = s.half + (u.half - s.half) * f;
        way_up.push(Reach {
            at: [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * f),
            half,
            way: heading([b[0] - a[0], b[2] - a[2]]),
            room: ((half - 1.3) / 1.6).clamp(0.0, 1.0),
        });
    }
    let (low, falls) = levels(&way_up, cut);
    let end_slot = |slot: &mut Trench, d: &mut Dig| {
        let done = std::mem::replace(slot, line(edge));
        if done.path.len() > 1 {
            d.extra.canyons.push(done);
        }
    };
    // `swell`: the water is no canal. It widens under a fall and in the slack
    // places, and it is narrow between them.
    let put =
        |t: &mut Trench, slot: &mut Trench, d: &mut Dig, q: V3, low: f32, half: f32, swell: f32| {
            let deep = q[1] - low;
            let wide = ((0.3 * half).clamp(1.15, 2.4) * swell).clamp(1.0, (half - 1.0).max(1.15));
            t.path.push([q[0], low - DEEP_M, q[2]]);
            t.half_width_m.push(if deep > 0.8 {
                wide + 0.3
            } else {
                ((0.5 * half).clamp(1.2, 3.2) * swell).clamp(1.1, half.max(1.2))
            });
            t.depth_m.push(DEEP_M);
            t.rise_m.push(0.0);
            if deep > 0.5 {
                slot.path.push([q[0], low - 0.2, q[2]]);
                slot.half_width_m.push(wide);
                slot.depth_m.push(deep);
                slot.rise_m.push(deep + 1.0);
            } else {
                end_slot(slot, d);
            }
        };
    let mut before: Option<(V3, f32)> = None;
    for (i, r) in way_up.iter().enumerate() {
        let m = i as f32 * STEP_M / 3.0;
        let ends = (i.min(last - i) as f32 / 5.0).min(1.0);
        let wide = (0.3 * r.half).clamp(1.15, 2.4);
        let bend = sin_cos(TAU * m / cut.bend.0 + cut.bend.1).0;
        let side = (r.half - wide - 1.1).max(0.0) * bend * ends;
        let q = go(r.at, r.way + 0.5 * PI, side);
        // The pools between two falls are not equally deep.
        let wave = 0.5 + 0.5 * sin_cos(TAU * m / cut.pool.0 + cut.pool.1).0;
        let deep = low[i] - 1.1 * wave * r.room * ends;
        let slack = 0.5 + 0.5 * sin_cos(TAU * m / (0.61 * cut.pool.0) + 2.0 * cut.pool.1).0;
        let under_fall = falls.iter().any(|&f| i < f && i + 4 > f);
        let swell = if under_fall {
            1.7
        } else {
            0.7 + 1.0 * slack * slack
        };
        // Near a way out, and where the hill is thin, a wide bed broke through the
        // side of it.
        let near = (i.min(last - i) as f32 / 14.0).min(1.0);
        let thin = [[9.0, 0.0], [-9.0, 0.0], [0.0, 9.0], [0.0, -9.0]]
            .iter()
            .any(|o| d.ground([q[0] + o[0], q[1], q[2] + o[1]]) < q[1] + 9.0);
        let swell = if thin {
            swell.min(1.0)
        } else {
            swell.min(1.0 + near)
        };
        if let (true, Some((o, under))) = (falls.contains(&i), before) {
            // The foot of the fall stands just below its lip.
            let f = 1.0 - 0.15;
            let foot = [0, 1, 2].map(|j| o[j] + (q[j] - o[j]) * f);
            put(&mut t, &mut slot, d, foot, under, r.half, swell);
            // Each level is a bed of its own, with an upright end.
            end_slot(&mut slot, d);
            d.extra.beds.push(std::mem::replace(&mut t, line(edge)));
            put(&mut t, &mut slot, d, q, low[i], r.half, swell);
            before = Some((q, low[i]));
            continue;
        }
        put(&mut t, &mut slot, d, q, deep, r.half, swell);
        before = Some((q, deep));
    }
    end_slot(&mut slot, d);
    d.extra.beds.push(t);
}

/// Ledges in the walls over the river. Water ate into the soft beds of the rock, so
/// each ledge is level, and the river comes up to it from below: where the floor is
/// as high as the bed, the bear walks out on the ledge, and a long way down the
/// river it stands high over the water.
fn ledges(d: &mut Dig, r: &mut Rng, line: &[(usize, V3, Sect)]) {
    const AIR_M: f32 = 2.1;
    /// The least length, in places of 2 m.
    const LEAST: usize = 6;
    let gap = r.range(3.6, 6.5);
    let floor = |k: usize| line[k].1[1];
    let (lo, hi) = (0..line.len())
        .map(floor)
        .fold((f32::MAX, f32::MIN), |a, y| (a.0.min(y), a.1.max(y)));
    let first = lo + r.range(1.6, gap);
    let n = (((hi + 30.0 - first) / gap) as usize).min(14);
    for b in 0..=n {
        let y = first + b as f32 * gap;
        let (wave, phase) = (r.range(26.0, 60.0), r.range(0.0, TAU));
        // Not each bed is soft.
        if r.f() < 0.2 {
            continue;
        }
        let mut run: Vec<(V3, f32)> = Vec::new();
        let mut edge = 0;
        for i in 0..=3 * line.len() {
            let k = i / 3;
            let here = (k + 1 < line.len())
                .then(|| {
                    let f = (i % 3) as f32 / 3.0;
                    let ((e, a, s), (_, o, u)) = (line[k], line[k + 1]);
                    let q = [0, 1, 2].map(|j| a[j] + (o[j] - a[j]) * f);
                    let (half, high) = (
                        s.half + (u.half - s.half) * f,
                        s.high + (u.high - s.high) * f,
                    );
                    let roof = q[1] + 0.8 * high;
                    if s.high.min(u.high) <= 0.0 || y < q[1] - 0.2 || y + AIR_M > roof {
                        return None;
                    }
                    // Now at one wall, now at the other.
                    let side = sin_cos(TAU * i as f32 * 2.0 / wave + phase).0;
                    let way = heading([o[0] - a[0], o[2] - a[2]]);
                    let mut p = go(q, way + 0.5 * PI, 1.7 * side);
                    p[1] = y;
                    let w = half + 1.1;
                    let fits = d.fits(p, &Sect::slot(w + 0.5, AIR_M + 0.5));
                    fits.then_some((e, p, w))
                })
                .flatten();
            if let Some((e, p, w)) = here {
                if run.is_empty() {
                    edge = e;
                }
                run.push((p, w));
                continue;
            }
            if run.len() >= LEAST {
                let last = run.len() - 1;
                // It grows out of the wall at its ends.
                let taper = |i: usize| 1.6 * (1.0 - (i.min(last - i) as f32 / 3.0).min(1.0));
                d.extra.canyons.push(Trench {
                    edge,
                    path: run.iter().map(|q| q.0).collect(),
                    half_width_m: run
                        .iter()
                        .enumerate()
                        .map(|(i, q)| (q.1 - taper(i)).max(0.8))
                        .collect(),
                    depth_m: vec![0.0; run.len()],
                    rise_m: vec![AIR_M; run.len()],
                });
            }
            run.clear();
        }
    }
}

/// A hall in the middle of a part: its roof fell in, and the blocks lie in a hill
/// beside the river. Some have a hole up to the day.
fn hall(
    d: &mut Dig,
    r: &mut Rng,
    (to, from): (usize, usize),
    q: V3,
    steps: &[Step],
    lake: bool,
) -> Option<(usize, f32)> {
    for f in [1.0f32, 0.75, 0.55] {
        let (half, high) = (r.range(12.0, 24.0) * f, r.range(16.0, 38.0) * f);
        let s = Sect::slot(half, high)
            .prof([1.0, 1.02, 0.85, 0.35])
            .round(2.5);
        if !d.fits(q, &s) {
            continue;
        }
        let room = d.room(q, half, high);
        d.add(room, q, q, s);
        d.inside(from, room);
        d.inside(to, room);
        // The hill stands to one side, and the river goes round its foot.
        let (a, b) = (steps[0].0, steps[steps.len() - 1].0);
        let along = heading([b[0] - a[0], b[2] - a[2]]);
        let side = along + if r.f() < 0.5 { 0.5 * PI } else { -0.5 * PI };
        // Beside a lake it leaves the water free.
        let (off, wide) = if lake { (0.7, 0.27) } else { (0.5, 0.42) };
        let c = go(q, side, off * half);
        d.rubble(
            r,
            c,
            wide * half,
            14 + (half * 1.4) as usize,
            (1.4, 4.2),
            0.32 * high,
        );
        if d.ground(q) - q[1] < 58.0 && r.f() < 0.8 {
            let hole = Sect::slot(0.32 * half, 10.0).prof([1.1, 1.0, 0.9, 1.0]);
            d.pit(room, c, hole);
        }
        return Some((room, high));
    }
    None
}

/// True if the next part is a squeeze.
fn next_is(last: &Part, r: &mut Rng) -> bool {
    !matches!(last, Part::Squeeze | Part::Hall) && r.f() < 0.45
}

/// An old bed of the river, high over the one of today. It goes from hall to
/// hall, with a balcony at each end and windows down to the water between them.
fn balconies(d: &mut Dig, r: &mut Rng, halls: &[Big], line: &[(V3, f32)]) {
    for w in halls.windows(2) {
        let (a, b) = (w[0], w[1]);
        let over = r.range(8.0, 15.0).min(0.6 * a.high).min(0.6 * b.high);
        if over < 5.0 || b.step < a.step + 5 {
            continue;
        }
        let hand = if r.f() < 0.5 { 1.0 } else { -1.0 };
        let s = Sect::slot(r.range(1.5, 2.6), r.range(3.4, 6.0)).prof([0.9, 1.0, 0.9, 0.6]);
        let n = b.step - a.step;
        let steps: Option<Vec<Step>> = (0..=n)
            .map(|i| {
                let (q, half) = line[a.step + i];
                let (p, o) = (
                    line[(a.step + i).saturating_sub(1)].0,
                    line[(a.step + i + 1).min(line.len() - 1)].0,
                );
                let way = heading([o[0] - p[0], o[2] - p[2]]);
                // Now over the river, now beside it.
                let swing = 0.5 + 0.5 * sin_cos(i as f32 * 0.55).0;
                let ends = (i.min(n - i) as f32 / 2.0).min(1.0);
                let out = (half + 1.0 + 5.0 * swing) * ends;
                let mut q = go(q, way + 0.5 * PI * hand, out);
                let t = i as f32 / n as f32;
                let high = a.at[1] + (b.at[1] - a.at[1]) * t + over;
                q[1] = high;
                let inside = i == 0 || i == n;
                (inside || d.fits(q, &s)).then_some((q, s))
            })
            .collect();
        let Some(steps) = steps else { continue };
        let (i, j) = (d.joint(steps[0].0, &s), d.joint(steps[n].0, &s));
        d.inside(i, a.room);
        d.inside(j, b.room);
        d.plain_way(i, j, &steps);
    }
}

//! Places in the water and in the caves for the autoplay bot (S-171,
//! S-204): a lake to swim across, a way from a cave mouth to a chamber,
//! the foot of the tallest fall, and a chamber for a wander task.
//!
//! All of it is pure Rust. It reads the data of the zone only.

use bf_worldgen::cave_mesh::CaveWorld;
use bf_worldgen::caves::{Caves, MouthKind};
use bf_worldgen::heightmap::HeightMap;
use bf_worldgen::water::{Water, WaterKind};
use bf_worldgen::waterfalls::FallFeature;

/// A swim is between these lengths, in metres. The bear paddles at
/// 0.8 m/s, so the longest swim takes about 50 s.
const SWIM_M: (f32, f32) = (8.0, 40.0);
/// The length of the swim that the search prefers.
const SWIM_BEST_M: f32 = 18.0;
/// The bear swims from 0.25 m. In the middle, the water is deeper than this.
const SWIM_DEPTH_M: f32 = 0.45;
/// The bear pulls itself up a bank of at most this height (`bear.rs`: 0.3).
const LOW_BANK_M: f32 = 0.25;
/// The largest rise of the ground from the water to 3 m from it.
const BANK_RISE_M: f32 = 1.5;
/// The search tries this many places of the shore of one lake at most.
const BANKS_PER_LAKE: usize = 96;
/// The way in a cave has a point each this many metres.
const WAY_STEP_M: f32 = 3.0;

pub(super) fn norm(v: [f32; 2]) -> [f32; 2] {
    let l = v[0].hypot(v[1]);
    if l < 1e-6 {
        [0.0, 0.0]
    } else {
        [v[0] / l, v[1] / l]
    }
}

fn inside(p: [f32; 2], radius: f32) -> bool {
    p[0].hypot(p[1]) <= radius
}

/// A swim across a lake or a pond: from a dry place on one bank to a dry
/// place on the bank on the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swim {
    pub body: u32,
    pub from: [f32; 2],
    pub to: [f32; 2],
    /// The length of the way over water, in metres.
    pub water_m: f32,
}

/// A dry sample next to the water with a low bank and easy ground.
#[derive(Clone, Copy)]
struct Bank {
    at: [f32; 2],
    /// The unit direction away from the water.
    out: [f32; 2],
}

/// Gives the bank at a sample, if the bear can get out of the water there.
fn bank_at(w: &Water, h: &HeightMap, id: u16, level: f32, x: usize, z: usize) -> Option<Bank> {
    let n = w.size;
    if x == 0 || z == 0 || x + 1 >= n || z + 1 >= n || w.owner[z * n + x] != 0 {
        return None;
    }
    let mut out = [0.0f32; 2];
    for (dx, dz) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
        let i = (z as i64 + dz) as usize * n + (x as i64 + dx) as usize;
        if w.owner[i] == id {
            out = [out[0] - dx as f32, out[1] - dz as f32];
        }
    }
    let out = norm(out);
    if out == [0.0, 0.0] {
        return None;
    }
    let (wx, wz) = w.world(x as u32, z as u32);
    if h.sample_world(wx, wz) - level > LOW_BANK_M {
        return None;
    }
    // Dry ground that does not rise too much behind the bank.
    let easy = [1.0f32, 2.0, 3.0].iter().all(|d| {
        let p = [wx + out[0] * d, wz + out[1] * d];
        let rise = h.sample_world(p[0], p[1]) - level;
        (-0.5..=BANK_RISE_M * d / 3.0 + LOW_BANK_M).contains(&rise)
    });
    let behind = [wx + out[0] * 2.0, wz + out[1] * 2.0];
    (easy && w.at(h, behind[0], behind[1]).is_none()).then_some(Bank { at: [wx, wz], out })
}

/// Finds a swim across still water that is not thick, inside `radius`
/// from the centre. It prefers a way of about `SWIM_BEST_M`.
pub fn find_swim(w: &Water, h: &HeightMap, radius: f32) -> Option<Swim> {
    if w.owner.is_empty() {
        return None;
    }
    let n = w.size;
    let mut best: Option<(f32, Swim)> = None;
    for b in &w.bodies {
        let deepest = w.world(b.deepest_sample.0, b.deepest_sample.1);
        if b.kind == WaterKind::River
            || b.viscosity >= 0.3
            || b.max_depth_m < 0.6
            || !inside([deepest.0, deepest.1], radius)
        {
            continue;
        }
        let id = b.number as u16 + 1;
        let (x0, x1) = (
            (b.min.0 as usize).max(1) - 1,
            (b.max.0 as usize + 1).min(n - 1),
        );
        let (z0, z1) = (
            (b.min.1 as usize).max(1) - 1,
            (b.max.1 as usize + 1).min(n - 1),
        );
        let banks: Vec<Bank> = (z0..=z1)
            .flat_map(|z| (x0..=x1).map(move |x| (x, z)))
            .filter_map(|(x, z)| bank_at(w, h, id, b.level, x, z))
            .filter(|b| inside(b.at, radius))
            .collect();
        let step = banks.len().div_ceil(BANKS_PER_LAKE).max(1);
        for from in banks.iter().step_by(step) {
            for turn in [0.0f32, 0.35, -0.35, 0.7, -0.7] {
                let (s, c) = turn.sin_cos();
                let inward = [-from.out[0], -from.out[1]];
                let dir = [inward[0] * c - inward[1] * s, inward[0] * s + inward[1] * c];
                let Some(swim) = cross(w, h, b.number, b.level, from, dir) else {
                    continue;
                };
                let score = (swim.water_m - SWIM_BEST_M).abs();
                if inside(swim.to, radius) && best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, swim));
                }
            }
        }
    }
    best.map(|(_, s)| s)
}

/// Goes straight over the water from a bank. Gives the swim if the other
/// side is a low bank at the right distance, with deep water on the way.
fn cross(
    w: &Water,
    h: &HeightMap,
    body: u32,
    level: f32,
    from: &Bank,
    dir: [f32; 2],
) -> Option<Swim> {
    let at = |d: f32| [from.at[0] + dir[0] * d, from.at[1] + dir[1] * d];
    let mut deep = 0;
    let mut d = 1.0;
    loop {
        let p = at(d);
        match w.at(h, p[0], p[1]) {
            Some(here) if here.body.number == body => {
                deep += u32::from(here.depth >= SWIM_DEPTH_M);
            }
            // Other water, for example a river: not a clean swim.
            Some(_) => return None,
            None => break,
        }
        d += 1.0;
        if d > SWIM_M.1 {
            return None;
        }
    }
    let water_m = d - 1.0;
    if water_m < SWIM_M.0 || (deep as f32) < water_m * 0.6 {
        return None;
    }
    // The bank on the other side, in a square of 3 x 3 samples.
    let end = at(d);
    let (ex, ez) = w.nearest_sample(end[0], end[1])?;
    let mut far: Option<Bank> = None;
    for z in ez.saturating_sub(1)..=ez + 1 {
        for x in ex.saturating_sub(1)..=ex + 1 {
            let Some(b) = bank_at(w, h, body as u16 + 1, level, x, z) else {
                continue;
            };
            if b.out[0] * dir[0] + b.out[1] * dir[1] > 0.5 {
                far = far.or(Some(b));
            }
        }
    }
    let far = far?;
    Some(Swim {
        body,
        from: [
            from.at[0] + from.out[0] * 1.5,
            from.at[1] + from.out[1] * 1.5,
        ],
        to: [far.at[0] + far.out[0] * 2.0, far.at[1] + far.out[1] * 2.0],
        water_m,
    })
}

/// The foot of a fall and the way into its curtain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallFoot {
    pub number: u32,
    pub height_m: f32,
    /// A place 3 m in front of the foot (x, z).
    pub from: [f32; 2],
    /// The unit direction from there into the curtain, up the fall.
    pub dir: [f32; 2],
}

/// Finds the tallest fall of a river whose foot is inside `radius`.
pub fn tallest_fall(w: &Water, radius: f32) -> Option<FallFoot> {
    w.falls
        .iter()
        .filter(|f| {
            f.path.len() >= 2
                && f.hole.is_none()
                && !matches!(f.feature, FallFeature::Spring | FallFeature::Seep)
        })
        .filter(|f| inside([f.bottom()[0], f.bottom()[2]], radius))
        .max_by(|a, b| {
            a.height_m
                .total_cmp(&b.height_m)
                .then(b.number.cmp(&a.number))
        })
        .map(|f| {
            // The direction of the last part of the path: a fall can turn.
            let foot = f.bottom();
            let up = f.path[f.path.len() - 2];
            let mut dir = norm([up[0] - foot[0], up[2] - foot[2]]);
            if dir == [0.0, 0.0] {
                dir = [-f.dir[0], -f.dir[1]];
            }
            FallFoot {
                number: f.number,
                height_m: f.height_m,
                from: [foot[0] - dir[0] * 3.0, foot[2] - dir[1] * 3.0],
                dir,
            }
        })
}

/// The way from a cave mouth to a chamber.
#[derive(Clone, Debug, PartialEq)]
pub struct CaveWay {
    /// The dry place in front of the mouth. If no such place is easy to
    /// stand on, it is the mouth itself.
    pub from: [f32; 3],
    /// The points of the way on the cave floor, from the mouth to the
    /// chamber, about `WAY_STEP_M` apart.
    pub points: Vec<[f32; 3]>,
    pub length_m: f32,
    pub chamber_width_m: f32,
}

/// What the search in the caves reads. The parts of `CaveWorld` that it
/// needs, so a test makes it without the meshes.
#[derive(Clone, Copy)]
pub struct CaveView<'a> {
    pub caves: &'a Caves,
    /// The final ground heights.
    pub ground: &'a HeightMap,
    /// The hole mask of the terrain.
    pub mask: &'a [u8],
}

impl<'a> From<&'a CaveWorld> for CaveView<'a> {
    fn from(w: &'a CaveWorld) -> Self {
        Self {
            caves: &w.caves,
            ground: &w.ground,
            mask: &w.mask,
        }
    }
}

/// Finds the shortest way from a hillside mouth to its nearest chamber.
/// The mouth is inside `radius` from the centre. `behind_fall` asks for a
/// mouth behind a waterfall, or for any other mouth.
pub fn cave_way(view: CaveView, w: &Water, radius: f32, behind_fall: bool) -> Option<CaveWay> {
    let (caves, ground) = (view.caves, view.ground);
    let mut best: Option<CaveWay> = None;
    for (si, sys) in caves.systems.iter().enumerate() {
        for (mi, m) in sys.mouths.iter().enumerate() {
            if m.kind != MouthKind::Hillside
                || m.behind_fall != behind_fall
                || !inside([m.pos[0], m.pos[2]], radius)
            {
                continue;
            }
            // A path limit of 0 gives the nearest chamber, not the widest.
            let Some(tour) = caves.tour_from(ground, 0.0, si, mi) else {
                continue;
            };
            let mut points = vec![m.pos];
            let mut length_m = 0.0;
            let way: Vec<[f32; 3]> = tour
                .points
                .iter()
                .zip(&tour.parts)
                .filter(|(_, part)| **part == 1)
                .map(|(p, _)| [p[0], caves.floor_under(ground, *p, 40.0), p[2]])
                .collect();
            for (i, p) in way.iter().enumerate() {
                let q = points[points.len() - 1];
                let d = (p[0] - q[0]).hypot(p[2] - q[2]);
                if d >= WAY_STEP_M || i + 1 == way.len() {
                    length_m += d;
                    points.push(*p);
                }
            }
            if points.len() >= 2 && best.as_ref().is_none_or(|b| length_m < b.length_m) {
                best = Some(CaveWay {
                    from: m.pos,
                    points,
                    length_m,
                    chamber_width_m: tour.chamber_width_m,
                });
            }
        }
    }
    let mut way = best?;
    let mouth = way.points[0];
    let landing = caves.nearest_landing(ground, view.mask, mouth[0], mouth[2], |x, z| {
        w.at(ground, x, z).is_some()
    });
    if let Some(l) = landing.filter(|l| l.mouth.pos == mouth) {
        way.from = l.pos;
    }
    Some(way)
}

/// Gives a place on the floor of a chamber for a wander task: chamber
/// number `pick` (it wraps) of those with their middle inside `radius`.
pub fn chamber_place(view: CaveView, radius: f32, pick: u64) -> Option<[f32; 3]> {
    let (caves, ground) = (view.caves, view.ground);
    let mut places = Vec::new();
    for sys in &caves.systems {
        for c in sys.chambers() {
            let node = &sys.nodes[c];
            if !inside([node.pos[0], node.pos[2]], radius) {
                continue;
            }
            let floor = caves.floor_under(ground, node.pos, 80.0);
            let p = [node.pos[0], floor, node.pos[2]];
            // A rock form can stand in the middle.
            if caves.in_cave(ground, [p[0], p[1] + 1.0, p[2]]) {
                places.push(p);
            }
        }
    }
    if places.is_empty() {
        return None;
    }
    Some(places[(pick % places.len() as u64) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use bf_worldgen::fingerprint::game_zone;

    const RADIUS: f32 = 520.0;

    /// The places of one real zone. The numbers are rules, not exact
    /// places, so a change of the world does not break the test.
    #[test]
    fn a_zone_has_a_swim_a_fall_and_a_cave_way() {
        let g = game_zone(7);
        let (h, w) = (&g.zone.heights, &g.zone.water);

        let s = find_swim(w, h, RADIUS).expect("a swim");
        assert!((SWIM_M.0..=SWIM_M.1).contains(&s.water_m), "{s:?}");
        assert!(w.at(h, s.from[0], s.from[1]).is_none(), "{s:?}");
        assert!(w.at(h, s.to[0], s.to[1]).is_none(), "{s:?}");
        let mid = [(s.from[0] + s.to[0]) / 2.0, (s.from[1] + s.to[1]) / 2.0];
        let here = w.at(h, mid[0], mid[1]).expect("water in the middle");
        assert_eq!(here.body.number, s.body);
        assert_eq!(find_swim(w, h, RADIUS), Some(s));

        let f = tallest_fall(w, RADIUS).expect("a fall");
        assert!((f.dir[0].hypot(f.dir[1]) - 1.0).abs() < 1e-3);
        // The way into the curtain: somewhere in the next 8 m, the fall
        // pushes a bear that stands on the ground or in the water.
        let pushed = (0..80).any(|i| {
            let d = i as f32 * 0.1;
            let (x, z) = (f.from[0] + f.dir[0] * d, f.from[1] + f.dir[1] * d);
            let y = w
                .at(h, x, z)
                .map_or(h.sample_world(x, z), |here| here.level);
            w.fall_push_at(x, y + 0.2, z).is_some()
        });
        assert!(pushed, "{f:?}");

        // No holes in the mask: the landing in front of the mouth then
        // only needs flat, dry ground.
        let mask = vec![0; h.data.len()];
        let view = CaveView {
            caves: &g.caves,
            ground: h,
            mask: &mask,
        };
        let way = cave_way(view, w, RADIUS, false).expect("a way into a cave");
        assert!(way.length_m > 20.0, "{way:?}");
        for p in way.points.windows(2) {
            let d = (p[0][0] - p[1][0]).hypot(p[0][2] - p[1][2]);
            assert!(d < 40.0, "a gap of {d} m");
        }
        let last = way.points[way.points.len() - 1];
        assert!(g.caves.in_cave(h, [last[0], last[1] + 1.0, last[2]]));
        for pick in 0..4 {
            let p = chamber_place(view, 480.0, pick).expect("a chamber");
            assert!(g.caves.in_cave(h, [p[0], p[1] + 1.0, p[2]]));
        }
    }

    #[test]
    fn a_zone_with_no_water_has_no_swim_and_no_fall() {
        let w = Water::default();
        let h = HeightMap::new(64, 1.0);
        assert_eq!(find_swim(&w, &h, RADIUS), None);
        assert_eq!(tallest_fall(&w, RADIUS), None);
    }
}

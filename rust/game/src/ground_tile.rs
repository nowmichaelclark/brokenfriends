//! The ground at the feet of the bear (2026-12-29).
//!
//! One tile of dust with small stones lay on all worlds, so the ground near the
//! eye was the same dough everywhere, in another colour. Now the rock under it
//! makes the tile: mud dries in plates, salt pushes up ridges between them,
//! quartzite breaks into sharp pieces, granite falls apart into coarse grit, and
//! so on. Each tile repeats with no seam and has the same mean, so the ground far
//! away keeps its colour. It costs no time in a frame.

use bf_worldgen::geology::Rock;
use bf_worldgen::noise::hash01;
use std::sync::OnceLock;

/// The side of the tile in pixels, and how much ground it covers in metres.
pub const GROUND_PX: i32 = 256;
pub const GROUND_M: f32 = 8.0;

/// The mean of the tile, as a byte.
const MEAN: f32 = 221.0;

/// Noise of `cells` cells on each side, that repeats: -0.5 to 0.5.
fn soft(x: f32, y: f32, cells: [i32; 2], seed: u32) -> f32 {
    let n = GROUND_PX as f32;
    let (u, v) = (x * cells[0] as f32 / n, y * cells[1] as f32 / n);
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (s, t) = (ease(u - u.floor()), ease(v - v.floor()));
    let at = |a: i32, b: i32| {
        hash01(
            (i + a).rem_euclid(cells[0]),
            (j + b).rem_euclid(cells[1]),
            seed,
        )
    };
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * s;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * s;
    top + (low - top) * t - 0.5
}

/// A net of polygons, `cells` on each side, that repeats. Gives how far the next
/// edge is (in cells) and a number of the polygon's own from 0 to 1.
fn net(x: f32, y: f32, cells: i32, seed: u32) -> (f32, f32) {
    let k = cells as f32 / GROUND_PX as f32;
    // The edges are a little bent.
    let bend = 0.22;
    let u = x * k + bend * soft(x, y, [cells * 2, cells * 2], seed ^ 21);
    let v = y * k + bend * soft(x, y, [cells * 2, cells * 2], seed ^ 22);
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let mut all = [([0.0f32; 2], 0.0f32); 25];
    let mut best = (f32::MAX, 0);
    for (n, c) in all.iter_mut().enumerate() {
        let (a, b) = (i + n as i32 % 5 - 2, j + n as i32 / 5 - 2);
        let (p, q) = (a.rem_euclid(cells), b.rem_euclid(cells));
        *c = (
            [
                a as f32 + 0.1 + 0.8 * hash01(p, q, seed),
                b as f32 + 0.1 + 0.8 * hash01(p, q, seed ^ 5),
            ],
            hash01(p, q, seed ^ 9),
        );
        let d = (c.0[0] - u).hypot(c.0[1] - v);
        if d < best.0 {
            best = (d, n);
        }
    }
    let own = all[best.1];
    let mut edge = f32::MAX;
    for (n, c) in all.iter().enumerate() {
        if n != best.1 {
            let (dx, dy) = (c.0[0] - own.0[0], c.0[1] - own.0[1]);
            let l = dx.hypot(dy).max(1e-4);
            let mid = [0.5 * (c.0[0] + own.0[0]), 0.5 * (c.0[1] + own.0[1])];
            edge = edge.min(((mid[0] - u) * dx + (mid[1] - v) * dy) / l);
        }
    }
    (edge, own.1)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Dust in soft clumps.
fn dust(x: f32, y: f32) -> f32 {
    let own = |cells: i32, seed: u32| soft(x, y, [cells; 2], seed);
    let clump = own(7, 3) + 0.7 * own(17, 5) + 0.5 * own(41, 7);
    let fine = hash01(x as i32, y as i32, 17) - 0.5;
    0.10 * clump + 0.05 * fine + 0.04 * own(97, 11)
}

/// How the stones that lie on a ground look.
struct Stones {
    count: i32,
    /// The radius of the smallest and how much the largest is over it, in pixels.
    size: (f32, f32),
    /// Their tone: the middle, and how much it changes.
    tone: (f32, f32),
}

/// Lays small stones on the tile, lit from one side.
fn lay(tone: &mut [f32], s: &Stones) {
    let n = GROUND_PX;
    for k in 0..s.count {
        let h = |i: u32| hash01(k, 77, i);
        // Many small stones and few big ones.
        let r = s.size.0 + s.size.1 * h(1) * h(1) * h(1);
        let (cx, cy) = (h(2) * n as f32, h(3) * n as f32);
        let (own, flat) = (s.tone.0 + s.tone.1 * (h(4) - 0.5), 0.6 + 0.4 * h(5));
        let reach = r as i32 + 2;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (px, py) = (cx.floor() as i32 + dx, cy.floor() as i32 + dy);
                let (u, v) = ((px as f32 - cx) / r, (py as f32 - cy) / (r * flat));
                let i = (py.rem_euclid(n) * n + px.rem_euclid(n)) as usize;
                if u * u + v * v < 1.0 {
                    tone[i] = own - 0.08 * (u + v);
                } else if (u - 0.5).powi(2) + (v - 0.5).powi(2) < 1.0 {
                    // Its shade.
                    tone[i] = tone[i].min(-0.12);
                }
            }
        }
    }
}

/// The tone of the ground of this rock at a pixel, with no stones.
fn floor_of(rock: Option<Rock>, x: f32, y: f32) -> f32 {
    let base = dust(x, y);
    match rock {
        // Mud dries in plates that curl up, and large plates crack again.
        Some(Rock::Mudstone) => {
            let (e, own) = net(x, y, 10, 31);
            let (f, _) = net(x, y, 27, 32);
            let crack = 1.0 - smooth(0.02, 0.07, e);
            let small = (1.0 - smooth(0.0, 0.1, f)) * smooth(0.45, 0.6, own);
            let curl = smooth(0.24, 0.08, e) * (1.0 - crack);
            0.6 * base + 0.09 * (own - 0.5) + 0.07 * curl - 0.14 * crack - 0.09 * small
        }
        // Salt grows in the cracks and pushes up white ridges.
        Some(Rock::Salt) => {
            let (e, own) = net(x, y, 7, 41);
            let ridge = 1.0 - smooth(0.0, 0.12, e + 0.05 * soft(x, y, [53; 2], 42));
            let bright = hash01(x as i32, y as i32, 43);
            0.5 * base + 0.05 * (own - 0.5) + 0.17 * ridge + 0.1 * smooth(0.93, 1.0, bright)
        }
        // A gypsum crust swells when it takes up water: low blisters, each with a
        // split, and sugary grain between them.
        Some(Rock::Gypsum) => {
            let (e, own) = net(x, y, 9, 51);
            let dome = smooth(0.0, 0.3, e + 0.05 * soft(x, y, [13; 2], 52));
            let (split, _) = net(x, y, 5, 53);
            let crack = 1.0 - smooth(0.0, 0.03, split);
            let part = smooth(-0.1, 0.2, soft(x, y, [4; 2], 54));
            base + (0.11 * dome - 0.07 + 0.05 * (own - 0.5) - 0.1 * crack) * part
        }
        // The sun melts the top of a glacier into a crust of coarse white grains.
        // Dirt melts round holes into it, the grey bands are old layers of dust,
        // and the closed cracks are thin blue lines, a few of them only. (Long
        // streaks and a net of white cracks had made it look like plaster.)
        Some(Rock::Ice) => {
            let (e, own) = net(x, y, 40, 61);
            let grain = 0.07 * (own - 0.5) - 0.05 * smooth(0.14, 0.0, e);
            let dirt = smooth(
                -0.02,
                0.3,
                soft(x, y, [3; 2], 62) + 0.4 * soft(x, y, [9; 2], 64),
            );
            let (h, hole) = net(x, y, 17, 65);
            let pit = if hole > 0.45 {
                smooth(0.3, 0.5, h)
            } else {
                0.0
            };
            let (c, side) = net(x, y, 4, 63);
            let crack = if side > 0.35 {
                1.0 - smooth(0.0, 0.03, c)
            } else {
                0.0
            };
            0.35 * base + grain - 0.16 * dirt * (0.5 + 0.5 * pit) - 0.2 * pit * dirt - 0.09 * crack
        }
        // The thin beds of the sandstone come out as lines, like a map.
        Some(Rock::Sandstone) => {
            let h = 12.0 * (soft(x, y, [3; 2], 71) + 0.3 * soft(x, y, [8; 2], 72));
            let t = h - h.floor();
            let step = smooth(0.0, 0.1, t) - smooth(0.25, 1.0, t);
            let bare = smooth(-0.12, 0.16, soft(x, y, [5; 2], 73));
            // Weak: the shader lays the tile over itself, and strong lines were like
            // the grain of a plank.
            base * (1.0 - 0.1 * bare) + (0.04 * step - 0.02) * bare
        }
        // Quartzite breaks into sharp pieces that fit to each other. Weak: strong
        // edges were the skin of a giraffe, and `ground_relief.rs` has the joints.
        Some(Rock::Quartzite) => {
            let (e, own) = net(x, y, 13, 81);
            let (f, two) = net(x, y, 34, 82);
            let big = smooth(0.35, 0.55, own);
            let gap = (1.0 - smooth(0.02, 0.09, e)).max((1.0 - big) * (1.0 - smooth(0.03, 0.2, f)));
            let tone = big * (own - 0.75) * 0.2 + (1.0 - big) * (two - 0.5) * 0.2;
            0.9 * base + tone - 0.05 * gap
        }
        // Granite falls apart into its crystals: pale, grey and black grit.
        Some(Rock::Granite | Rock::Marble) => {
            let (e, own) = net(x, y, 72, 91);
            let grit = if own > 0.82 { -0.2 } else { 0.2 * (own - 0.4) };
            let bare = smooth(-0.1, 0.15, soft(x, y, [6; 2], 92));
            let (c, _) = net(x, y, 4, 93);
            let crack = (1.0 - smooth(0.0, 0.03, c)) * bare;
            0.8 * base + grit * (0.35 + 0.65 * bare) - 0.05 * smooth(0.2, 0.0, e) - 0.15 * crack
        }
        // The crust of a lava broke into rough cinders.
        Some(Rock::Basalt) => {
            let (e, own) = net(x, y, 21, 101);
            let lump = smooth(0.0, 0.4, e);
            let hole = smooth(0.8, 0.95, hash01(x as i32 / 2, y as i32 / 2, 102));
            0.7 * base + 0.14 * (lump - 0.6) + 0.08 * (own - 0.5) - 0.12 * hole * lump
        }
        _ => base,
    }
}

/// The stones that lie on the ground of this rock.
fn stones_of(rock: Option<Rock>) -> Stones {
    let (count, size, tone) = match rock {
        Some(Rock::Mudstone) => (40, (0.9, 1.5), (-0.03, 0.12)),
        Some(Rock::Salt | Rock::Ice) => (18, (0.9, 1.8), (0.04, 0.1)),
        Some(Rock::Gypsum) => (30, (0.8, 1.2), (0.05, 0.1)),
        Some(Rock::Sandstone) => (110, (0.9, 2.4), (-0.02, 0.14)),
        Some(Rock::Quartzite) => (60, (1.2, 3.2), (0.03, 0.16)),
        Some(Rock::Granite) => (90, (1.0, 5.0), (0.02, 0.12)),
        Some(Rock::Basalt) => (120, (1.0, 2.8), (-0.06, 0.12)),
        // Round balls of iron, dark on a pale ground, as on Meridiani on Mars.
        Some(Rock::Ironstone) => (900, (0.9, 0.9), (-0.16, 0.1)),
        // Pale chips.
        Some(Rock::Limestone | Rock::Marble) => (420, (0.9, 3.2), (0.07, 0.14)),
        None => (230, (0.9, 2.4), (-0.006, 0.12)),
    };
    Stones { count, size, tone }
}

/// The ground tile of a rock, one byte for each pixel. `None`: a world with no
/// geology. The worker thread that makes a zone asks for it first, so the main
/// thread finds it ready.
pub fn tile(rock: Option<Rock>) -> &'static [u8] {
    static MADE: [OnceLock<Vec<u8>>; Rock::ALL.len() + 1] =
        [const { OnceLock::new() }; Rock::ALL.len() + 1];
    let i = rock.and_then(|r| Rock::ALL.iter().position(|a| *a == r));
    MADE[i.map_or(0, |i| i + 1)].get_or_init(|| tones(rock))
}

fn tones(rock: Option<Rock>) -> Vec<u8> {
    let n = GROUND_PX;
    let mut tone: Vec<f32> = (0..n * n)
        .map(|i| floor_of(rock, (i % n) as f32, (i / n) as f32))
        .collect();
    lay(&mut tone, &stones_of(rock));
    // The shader lays the tile over itself two times near the eye: a dark spot
    // on a dark spot was a burn mark.
    for t in tone.iter_mut().filter(|_| rock.is_some()) {
        let deep = (-*t).max(0.0);
        *t = t.max(0.0) * 0.8 - deep / (1.0 + 4.0 * deep);
    }
    let mean = tone.iter().sum::<f32>() / tone.len() as f32;
    tone.iter()
        .map(|t| (MEAN * (1.0 + t - mean)).clamp(0.0, 255.0) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = Option<Rock>> {
        std::iter::once(None).chain(Rock::ALL.into_iter().map(Some))
    }

    #[test]
    fn each_rock_has_a_ground_of_its_own_and_the_same_mean() {
        let made: Vec<_> = all().map(tones).collect();
        for (i, a) in made.iter().enumerate() {
            let mean = a.iter().map(|v| f32::from(*v)).sum::<f32>() / a.len() as f32;
            // A bright spot can be cut at 255.
            assert!((mean - MEAN).abs() < 4.0, "{i}: {mean}");
            assert!(made[..i].iter().all(|b| b != a), "{i} has a twin");
        }
    }

    #[test]
    fn the_tile_fits_to_itself() {
        let n = GROUND_PX as usize;
        for rock in all() {
            let t = tones(rock);
            let step = |a: usize, b: usize| f32::from(t[a]) - f32::from(t[b]);
            let mean =
                |f: &dyn Fn(usize) -> f32| (0..n).map(|i| f(i).abs()).sum::<f32>() / n as f32;
            let across = mean(&|y| step(y * n, y * n + n - 1));
            let inside = (1..n)
                .map(|x| mean(&|y| step(y * n + x, y * n + x - 1)))
                .fold(0.0, f32::max);
            assert!(across <= inside * 1.35, "{rock:?}: {across} over {inside}");
            let down = mean(&|x| step(x, (n - 1) * n + x));
            let inside = (1..n)
                .map(|y| mean(&|x| step(y * n + x, (y - 1) * n + x)))
                .fold(0.0, f32::max);
            assert!(down <= inside * 1.35, "{rock:?}: {down} over {inside}");
        }
    }
}

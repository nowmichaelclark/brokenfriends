//! The outline of a cave mouth, by the rock that it opens in (2026-12-29).
//!
//! A round hole is what water leaves in rock with no beds and no cracks, and a
//! mouth seldom stays like that: frost, roots and its own weight break it along
//! the planes that the rock has. So a mouth is a few pieces of air side by side,
//! each with straight sides:
//!
//! - **Beds** (limestone, sandstone, gypsum, salt): whole beds fell out. The
//!   mouth is a wide low slot under one strong bed, or a stair of beds upside
//!   down.
//! - **Blocks** (granite, quartzite): blocks between upright cracks fell out,
//!   each to its own height, all with the same lean.
//! - **Columns** (basalt): the ends of the columns make a roof of small steps.
//! - **A crack** (any hard rock): a tall split that leans and closes at its top.
//! - **Weak rock** (mudstone, ironstone, ice): a low arch, with more to one side.

use super::dig::{dir, Sect};
use crate::caves::build::Rng;
use crate::geology::Rock;

/// One piece of a mouth: its section, and how far it stands to the side.
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub side: f32,
    pub sect: Sect,
}

/// The pieces of a mouth of about `half` and `high` metres. `right`: the
/// heading of the side that counts as plus.
pub(super) fn parts(rock: Rock, r: &mut Rng, half: f32, high: f32, right: f32) -> Vec<Part> {
    let sign = if r.f() < 0.5 { 1.0 } else { -1.0 };
    let lean = |k: f32| dir(right).map(|d| d * k * sign);
    let part = |side: f32, wide: f32, tall: f32, prof: [f32; 4]| Part {
        side: side * half * sign,
        sect: Sect::slot((wide * half).max(0.9), (tall * high).max(1.9))
            .prof(prof)
            .round((0.42 * wide * half).clamp(0.35, 1.3)),
    };
    let square = [1.0, 1.0, 1.0, 0.96];
    let hard = !matches!(rock, Rock::Mudstone | Rock::Ironstone | Rock::Salt);
    if hard && r.f() < 0.22 {
        let mut p = part(0.0, 0.62, 1.25, [1.0, 0.82, 0.52, 0.16]);
        p.sect = p.sect.lean(lean(r.range(0.1, 0.34)));
        return vec![p, part(r.range(0.3, 0.7), 0.45, 0.42, square)];
    }
    match rock {
        Rock::Limestone | Rock::Sandstone | Rock::Gypsum | Rock::Salt => {
            if r.f() < 0.5 {
                vec![
                    part(0.0, r.range(1.15, 1.5), r.range(0.36, 0.5), square),
                    part(r.range(0.1, 0.5), 0.5, 0.95, [1.0, 1.0, 0.9, 0.7]),
                ]
            } else {
                let off = r.range(-0.3, 0.3);
                vec![
                    part(0.0, 1.12, r.range(0.34, 0.46), square),
                    part(off, 0.76, r.range(0.62, 0.76), square),
                    part(1.5 * off, r.range(0.32, 0.5), 1.0, square),
                ]
            }
        }
        Rock::Granite | Rock::Quartzite => {
            let k = lean(r.range(0.0, 0.18));
            let mut list = vec![
                part(0.0, 0.5, 1.0, square),
                part(r.range(0.45, 0.7), 0.42, r.range(0.45, 0.8), square),
                part(-r.range(0.4, 0.65), 0.4, r.range(0.35, 0.62), square),
            ];
            for p in &mut list {
                p.sect = p.sect.lean(k);
            }
            list
        }
        Rock::Basalt => {
            let n = ((half / 0.8) as usize).clamp(3, 7);
            (0..n)
                .map(|i| {
                    let t = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    let tall = (1.02 - 0.5 * t * t) * r.range(0.72, 1.08);
                    part(t * (1.0 - 1.0 / n as f32), 1.15 / n as f32, tall, square)
                })
                .collect()
        }
        Rock::Marble | Rock::Mudstone | Rock::Ironstone | Rock::Ice => {
            let mut p = part(0.0, 1.0, r.range(0.7, 1.0), [1.0, 0.98, 0.78, 0.36]);
            p.sect = p.sect.round(0.8).lean(lean(r.range(0.0, 0.25)));
            vec![p, part(0.6, 0.55, 0.5, [1.0, 1.0, 0.85, 0.5])]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mouth_is_as_wide_as_asked_and_no_circle() {
        for rock in Rock::ALL {
            for seed in 0..20 {
                let (half, high) = (4.0, 6.0);
                let list = parts(rock, &mut Rng::new(seed, 3), half, high, 0.7);
                assert!(!list.is_empty());
                for p in &list {
                    assert!(p.sect.half >= 0.9 && p.sect.high >= 1.9, "{rock:?}");
                    let reach = p.side.abs() + p.sect.half;
                    assert!(reach <= 1.6 * half, "{rock:?}: {reach} m to the side");
                    assert!(p.sect.high <= 1.3 * high, "{rock:?}: {} m", p.sect.high);
                }
                // All of them together let the bear in.
                let wide: f32 = list.iter().map(|p| p.sect.half * p.sect.prof[1]).sum();
                assert!(wide > 2.0, "{rock:?}: {wide}");
            }
        }
    }
}

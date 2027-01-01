//! The bear puts a limb back on (Mikey, 2027-01-01: "is there a button for the
//! bear to re attach it's limbs? If not, there should be and a bit of an
//! animation for each limb, but also a different animation depending on if the
//! bear is crawling, or hopping, only has one arm to re-attach, etc."). No Godot
//! types. `sew_pose.rs` has the poses, and `bear/sew_glue.rs` does it in the
//! world.
//!
//! What the bear does depends on the limb, on the limbs that it still has, and
//! on where it is ([`way`]). All ways have the same four parts:
//!
//! 1. The limb hops up to its place ([`PICK`]).
//! 2. The bear fits it on ([`FIT`]).
//! 3. Three stitches. After the last one ([`SEWN`]) the limb works.
//! 4. The bear tries the limb.

use crate::limbs::LimbSet;

/// The ends of the parts, from 0 (the start) to 1 (the end).
pub const PICK: f32 = 0.20;
pub const FIT: f32 = 0.34;
pub const SEWN: f32 = 0.82;
/// The stitches between `FIT` and `SEWN`.
pub const STITCHES: f32 = 3.0;

/// Where the bear is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Ground,
    Water,
    Wall,
    Rope,
}

/// How the bear holds its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    /// On two legs, or on the last one.
    Stands,
    /// On one leg, with a small hop for each stitch.
    Hops,
    /// On its seat.
    Sits,
    /// It rolls from its belly onto its back.
    OnItsBack,
    /// It rolls over the limb, from side to side.
    Rolls,
    /// On its back in the water, as an otter.
    Floats,
    /// It stays as it is, on a wall or on a rope.
    Holds,
}

/// What the bear does to put one limb back on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    /// The limb that goes on: left arm, right arm, left leg, right leg.
    pub limb: usize,
    pub stance: Stance,
    /// The arm that pulls the thread. `None`: the bear does it with its mouth.
    pub paw: Option<usize>,
    /// The arm or the leg that holds the loose limb.
    pub holds: Option<usize>,
}

impl Way {
    /// A short name for the events and the films.
    pub fn name(&self) -> &'static str {
        let arm = self.limb < 2;
        match (self.stance, self.paw, self.holds) {
            (Stance::Stands, ..) => "stands_one_paw",
            (Stance::Hops, ..) => "hops_one_paw",
            (Stance::Sits, Some(_), Some(_)) => "sits_two_paws",
            (Stance::Sits, Some(_), None) => "sits_one_paw",
            (Stance::Sits, None, _) if arm => "sits_foot_lifts_arm",
            (Stance::Sits, None, _) => "sits_foot_stamps",
            (Stance::OnItsBack, ..) if arm => "on_its_back_arm",
            (Stance::OnItsBack, ..) => "on_its_back_leg",
            (Stance::Rolls, ..) if arm => "rolls_on_shoulder",
            (Stance::Rolls, ..) => "rolls_on_hip",
            (Stance::Floats, Some(_), _) => "floats_paws",
            (Stance::Floats, None, _) => "floats_mouth",
            (Stance::Holds, Some(_), _) => "holds_on_one_paw",
            (Stance::Holds, None, _) => "holds_on_mouth",
        }
    }

    /// How long it takes, in seconds. Fewer helpers need more time.
    pub fn seconds(&self) -> f32 {
        let helpers = match (self.paw, self.holds) {
            (Some(_), Some(_)) => 2.0,
            (Some(_), None) => 2.3,
            (None, Some(_)) => 2.6,
            (None, None) => 2.9,
        };
        helpers
            + if self.stance == Stance::OnItsBack {
                0.7
            } else {
                0.0
            }
    }
}

/// What a bear with the limbs `has` does to put `limb` back on.
pub fn way(limb: usize, has: LimbSet, place: Place) -> Way {
    let limb = limb.min(3);
    let has = has.with(limb, false);
    // The arm on the other side does it. For a leg, the arm on the same side
    // holds the leg.
    let across = [1, 0, 1, 0][limb];
    let beside = 1 - across;
    let (paw, holds) = if limb < 2 {
        (has.has(across).then_some(across), None)
    } else {
        match (has.has(across), has.has(beside)) {
            (true, true) => (Some(across), Some(beside)),
            (true, false) => (Some(across), None),
            (false, true) => (Some(beside), None),
            (false, false) => (None, None),
        }
    };
    // Without an arm, a foot helps: the one on the side of the limb first.
    let foot = [2 + limb % 2, 3 - limb % 2]
        .into_iter()
        .find(|&leg| has.has(leg));
    let feet = if paw.is_none() { foot } else { holds };
    let (stance, paw, holds) = match place {
        // The last paw stays on the wall or on the rope.
        Place::Wall => (Stance::Holds, None, None),
        Place::Rope if limb >= 2 && has.arms() == 2 => (Stance::Holds, paw, None),
        Place::Rope => (Stance::Holds, None, None),
        Place::Water => (Stance::Floats, paw, feet),
        Place::Ground => match (limb < 2, has.arms(), has.legs()) {
            (true, 1, 2) => (Stance::Stands, paw, None),
            (true, 1, 1) => (Stance::Hops, paw, None),
            (_, 1, 0) => (Stance::OnItsBack, paw, None),
            (_, 0, 0) => (Stance::Rolls, None, None),
            _ => (Stance::Sits, paw, feet),
        },
    };
    Way {
        limb,
        stance,
        paw,
        holds,
    }
}

/// The limb that goes on first: an arm for a bear without arms, because it can
/// sew with it; then a leg for a bear without legs; then the nearest one.
/// `near` has each limb and how far away it is.
pub fn first(near: &[(usize, f32)], has: LimbSet) -> Option<usize> {
    let needs = |limb: usize| match limb {
        0 | 1 if has.arms() == 0 => 0,
        2 | 3 if has.legs() == 0 => 1,
        _ => 2,
    };
    near.iter()
        .min_by(|a, b| needs(a.0).cmp(&needs(b.0)).then(a.1.total_cmp(&b.1)))
        .map(|n| n.0)
}

/// The stitch now: which one (0 to 2), and how far through it (0 to 1). `None`
/// before the first one and after the last one.
pub fn stitch(part: f32) -> Option<(usize, f32)> {
    let t = (part - FIT) / (SEWN - FIT) * STITCHES;
    (0.0..STITCHES)
        .contains(&t)
        .then(|| (t as usize, t.fract()))
}

/// How far the loose limb is from its seam (1: in the paw, 0: on). Each stitch
/// pulls it nearer.
pub fn gap(part: f32) -> f32 {
    let soft = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    match stitch(part) {
        Some((n, t)) => {
            // The pull is in the second half of a stitch.
            let done = n as f32 + soft((t - 0.45) / 0.4);
            0.35 * (1.0 - done / STITCHES)
        }
        None if part >= SEWN => 0.0,
        None => 1.0 - 0.65 * soft((part - PICK) / (FIT - PICK)),
    }
}

/// The limb in words, for the hint on the screen.
pub fn words(limb: usize) -> &'static str {
    ["left arm", "right arm", "left leg", "right leg"][limb.min(3)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &str) -> LimbSet {
        (0..4).fold(LimbSet::ALL, |s, i| {
            s.with(i, text.contains(['L', 'R', 'l', 'r'][i]))
        })
    }

    #[test]
    fn each_bear_has_its_own_way() {
        let name = |limb, has: &str| way(limb, set(has), Place::Ground).name();
        assert_eq!(name(0, "Rlr"), "stands_one_paw");
        assert_eq!(name(0, "Rl"), "hops_one_paw");
        assert_eq!(name(0, "R"), "on_its_back_arm");
        assert_eq!(name(0, "lr"), "sits_foot_lifts_arm");
        assert_eq!(name(1, "l"), "sits_foot_lifts_arm");
        assert_eq!(name(1, ""), "rolls_on_shoulder");
        assert_eq!(name(2, "LRr"), "sits_two_paws");
        assert_eq!(name(2, "LR"), "sits_two_paws");
        assert_eq!(name(2, "Lr"), "sits_one_paw");
        assert_eq!(name(3, "L"), "on_its_back_leg");
        assert_eq!(name(3, "l"), "sits_foot_stamps");
        assert_eq!(name(3, ""), "rolls_on_hip");
    }

    #[test]
    fn a_way_uses_only_limbs_that_the_bear_has() {
        for bits in 0..16 {
            let has = (0..4).fold(LimbSet::ALL, |s, i| s.with(i, bits & (1 << i) != 0));
            for limb in (0..4).filter(|&i| !has.has(i)) {
                for place in [Place::Ground, Place::Water, Place::Wall, Place::Rope] {
                    let w = way(limb, has, place);
                    for helper in [w.paw, w.holds].into_iter().flatten() {
                        assert!(has.has(helper) && helper != limb, "{w:?}");
                    }
                    assert!(w.paw.is_none_or(|p| p < 2 && w.holds != Some(p)), "{w:?}");
                    assert!((1.5..3.5).contains(&w.seconds()));
                    // One paw stays on the rope, and both on the wall.
                    if place == Place::Rope && w.paw.is_some() {
                        assert_eq!(has.arms(), 2);
                    }
                }
            }
        }
    }

    #[test]
    fn the_limb_that_helps_most_goes_first() {
        let near = [(2, 0.1), (0, 0.4), (1, 0.3)];
        assert_eq!(first(&near, set("r")), Some(1));
        assert_eq!(first(&[(0, 0.1), (3, 0.4)], set("R")), Some(3));
        assert_eq!(first(&[(0, 0.2), (3, 0.4)], set("Rl")), Some(0));
        assert_eq!(first(&[], set("")), None);
    }

    #[test]
    fn each_stitch_pulls_the_limb_nearer() {
        let mut last = 1.0;
        for i in 0..=200 {
            let now = gap(i as f32 / 200.0);
            assert!(now <= last + 1e-4 && last - now < 0.12, "{i}: {last} {now}");
            last = now;
        }
        assert_eq!(last, 0.0);
        assert_eq!(stitch(FIT + 0.01).map(|s| s.0), Some(0));
        assert_eq!(stitch(SEWN - 0.01).map(|s| s.0), Some(2));
        assert!(stitch(0.1).is_none() && stitch(0.9).is_none());
    }
}

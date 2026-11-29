//! The looks of a zone that the seed chooses: sky, smog, ground colours
//! and rock (`plan/recipe.md`, S-218). The struct is empty for now. The
//! rows S-221, S-224 and S-225 fill it.
//!
//! This file is the "system file" of the looks. It has its own knob
//! table, `seeded` and `fix`, so the rows of the other systems never
//! change it.

use crate::recipe::{Dials, Draw, Knob};

/// The seeded looks of one zone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LookParams {}

/// The seeded values of the looks. None yet.
pub const KNOBS: &[Knob] = &[];

/// Makes the looks of a zone from the base, the dials and the draws.
/// For now it gives `base` back.
pub fn seeded(base: &LookParams, _dials: &Dials, _draw: &Draw) -> LookParams {
    base.clone()
}

/// Repairs the rules between the looks. None yet.
pub fn fix(_params: &mut LookParams) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_dials_give_the_base() {
        let base = LookParams::default();
        assert_eq!(seeded(&base, &Dials::plain(), &Draw::new(1, 0)), base);
    }
}

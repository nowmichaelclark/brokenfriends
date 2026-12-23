//! Random use of the dev menu for the autoplay (`--bf-autoplay-menu`).
//!
//! A new zone, a system that goes off or a jump to a cave mouth can come
//! at a bad time: while a zone is in work, in a tumble, on a wall. This
//! part has no Godot code. `crate::autoplay` asks it for the next action
//! and gives the action to `BfDevMenu`, as a button press does.

use super::autoplay::Rng;
use super::menu::{Action, LIMB_NAMES, VIEW_STEPS};

/// The seeds of the new zones: 1 to this number.
const SEEDS: u64 = 60;

/// Chooses the time and the kind of the next menu action. The same seed
/// gives the same list.
#[derive(Clone, Debug)]
pub struct MenuBot {
    rng: Rng,
    wait_s: f32,
}

impl MenuBot {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0x3E9B_0077),
            wait_s: 3.0,
        }
    }

    /// Gives the action of this step, if one is due.
    pub fn step(&mut self, dt: f32) -> Option<Action> {
        self.wait_s -= dt;
        if self.wait_s > 0.0 {
            return None;
        }
        // Often two actions come close together, before the first is done.
        self.wait_s = self.rng.range(0.1, 2.5);
        Some(self.pick())
    }

    fn pick(&mut self) -> Action {
        let rng = &mut self.rng;
        match rng.next_u64() % 24 {
            0..=1 => Action::MakeZone(1 + (rng.next_u64() % SEEDS) as i64),
            2 => Action::NewZone,
            3 => Action::SetRecipe(rng.chance(0.5)),
            4..=6 => Action::NextObstacle,
            7..=9 => Action::NearestMouth,
            10..=11 => Action::Tumble(rng.chance(0.5)),
            12..=14 => {
                let limb = LIMB_NAMES[(rng.next_u64() % 4) as usize];
                Action::SetLimb(limb, rng.chance(0.4))
            }
            15 => Action::RestoreLimbs,
            16 => Action::ToggleScatter,
            17 => Action::ToggleRocks,
            18 => Action::ToggleWater,
            19..=20 => Action::ToggleCaves,
            21 => Action::ToggleCaveHaze,
            22 => Action::ToggleOverlay,
            _ => {
                let i = rng.next_u64() as usize % VIEW_STEPS.len();
                Action::SetViewDistance(VIEW_STEPS[i])
            }
        }
    }
}

/// True if the ground or the place of the bear can change after an action,
/// so a bear below the ground for a moment is not a find.
pub fn moves_the_world(action: Action) -> bool {
    matches!(
        action,
        Action::MakeZone(_)
            | Action::NewZone
            | Action::SetRecipe(_)
            | Action::NextObstacle
            | Action::NearestMouth
            | Action::ToggleRocks
            | Action::ToggleCaves
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actions(seed: u64, seconds: f32) -> Vec<Action> {
        let mut bot = MenuBot::new(seed);
        let steps = (seconds * 60.0) as usize;
        (0..steps).filter_map(|_| bot.step(1.0 / 60.0)).collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_actions() {
        assert_eq!(actions(3, 60.0), actions(3, 60.0));
        assert_ne!(actions(3, 60.0), actions(4, 60.0));
    }

    #[test]
    fn it_uses_each_part_of_the_menu() {
        let list = actions(1, 1200.0);
        // About one action each 1.3 s.
        assert!((800..1100).contains(&list.len()), "{}", list.len());
        let has = |f: fn(&Action) -> bool| assert!(list.iter().any(f));
        has(|a| matches!(a, Action::MakeZone(s) if (1..=60).contains(s)));
        has(|a| matches!(a, Action::NewZone));
        has(|a| matches!(a, Action::SetRecipe(_)));
        has(|a| matches!(a, Action::NextObstacle));
        has(|a| matches!(a, Action::NearestMouth));
        has(|a| matches!(a, Action::Tumble(_)));
        has(|a| matches!(a, Action::SetLimb(_, false)));
        has(|a| matches!(a, Action::RestoreLimbs));
        has(|a| matches!(a, Action::ToggleScatter));
        has(|a| matches!(a, Action::ToggleRocks));
        has(|a| matches!(a, Action::ToggleWater));
        has(|a| matches!(a, Action::ToggleCaves));
        has(|a| matches!(a, Action::ToggleCaveHaze));
        has(|a| matches!(a, Action::ToggleOverlay));
        has(|a| matches!(a, Action::SetViewDistance(None)));
        has(|a| matches!(a, Action::SetViewDistance(Some(_))));
        // Never an action that stops the bot or writes files.
        assert!(!list.iter().any(|a| matches!(
            a,
            Action::SavePlaytest
                | Action::StartTest(_)
                | Action::StartAutoplay
                | Action::StopTest
                | Action::ToggleFlyCamera
        )));
    }
}

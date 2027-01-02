//! The right trigger and the rope (Mikey, 2027-01-01), with no Godot types:
//! "the left trigger aims the rope throwing and the right trigger throws a rope
//! then yanks when the right trigger is released", and "rt without using lt just
//! aims the rope at the best location". The best place is in `rope_best.rs`.
//!
//! - A press throws. While the spike still comes back, the press waits for it,
//!   as long as the player holds the trigger.
//! - Letting go yanks the spike out. If it is not in the rock yet, the bear
//!   yanks as soon as it is.
//! - With the switch `release` on 1, letting go does nothing, and the next press
//!   yanks.

/// Where the spike is, for the trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spike {
    /// In the paw, and the paw is free.
    InPaw,
    /// The bear winds up, or the spike flies out.
    OnItsWay,
    /// In the rock.
    Holds,
    /// The bear pulls it out, or it comes back.
    Back,
    /// The bear left it somewhere: the trigger does nothing.
    Away,
}

/// What the bear must do in this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Nothing,
    Throw,
    /// The press waits for the spike.
    Waits,
    /// The press that waited does not count any more.
    Forget,
    Yank,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trigger {
    was_down: bool,
    /// A press that has not thrown yet.
    due: bool,
    /// The player let go before the spike was in the rock.
    yanks: bool,
}

impl Trigger {
    /// Tells if the player holds it.
    pub fn held(&self) -> bool {
        self.was_down
    }

    /// One step. `toggles`: the next press yanks, and not the release.
    pub fn step(&mut self, down: bool, spike: Spike, toggles: bool) -> Does {
        let was = std::mem::replace(&mut self.was_down, down);
        if spike == Spike::Away {
            (self.due, self.yanks) = (false, false);
            return Does::Nothing;
        }
        match (was, down) {
            (false, true) => match spike {
                Spike::InPaw | Spike::Back => self.due = true,
                Spike::Holds if toggles => return Does::Yank,
                // The player holds on again in time.
                Spike::OnItsWay | Spike::Holds => self.yanks = false,
                Spike::Away => {}
            },
            (true, false) if self.due => {
                self.due = false;
                return Does::Forget;
            }
            (true, false) if !toggles => self.yanks = true,
            _ => {}
        }
        match spike {
            Spike::InPaw if self.due => {
                self.due = false;
                self.yanks = false;
                Does::Throw
            }
            Spike::Back if self.due => Does::Waits,
            Spike::Holds if self.yanks => {
                self.yanks = false;
                Does::Yank
            }
            Spike::OnItsWay => {
                self.due = false;
                Does::Nothing
            }
            Spike::InPaw | Spike::Back => {
                self.yanks = false;
                Does::Nothing
            }
            Spike::Holds | Spike::Away => Does::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Spike::*;

    #[test]
    fn a_press_throws_and_the_release_yanks() {
        let mut t = Trigger::default();
        assert_eq!(t.step(false, InPaw, false), Does::Nothing);
        assert_eq!(t.step(true, InPaw, false), Does::Throw);
        for spike in [OnItsWay, OnItsWay, Holds, Holds] {
            assert_eq!(t.step(true, spike, false), Does::Nothing);
        }
        assert_eq!(t.step(false, Holds, false), Does::Yank);
        assert_eq!(t.step(false, Back, false), Does::Nothing);
        assert_eq!(t.step(false, InPaw, false), Does::Nothing);
    }

    #[test]
    fn a_short_press_throws_and_yanks_when_the_spike_holds() {
        let mut t = Trigger::default();
        assert_eq!(t.step(true, InPaw, false), Does::Throw);
        assert_eq!(t.step(false, OnItsWay, false), Does::Nothing);
        assert_eq!(t.step(false, Holds, false), Does::Yank);
        // A throw that missed yanks nothing later.
        assert_eq!(t.step(true, InPaw, false), Does::Throw);
        assert_eq!(t.step(false, OnItsWay, false), Does::Nothing);
        assert_eq!(t.step(false, Back, false), Does::Nothing);
        assert_eq!(t.step(false, Holds, false), Does::Nothing);
    }

    #[test]
    fn a_second_press_on_the_way_holds_on_again() {
        let mut t = Trigger::default();
        t.step(true, InPaw, false);
        t.step(false, OnItsWay, false);
        t.step(true, OnItsWay, false);
        assert_eq!(t.step(true, Holds, false), Does::Nothing);
        assert_eq!(t.step(false, Holds, false), Does::Yank);
    }

    #[test]
    fn a_press_waits_for_the_spike_while_the_player_holds_it() {
        let mut t = Trigger::default();
        assert_eq!(t.step(true, Back, false), Does::Waits);
        assert_eq!(t.step(true, Back, false), Does::Waits);
        assert_eq!(t.step(true, InPaw, false), Does::Throw);
        let mut t = Trigger::default();
        assert_eq!(t.step(true, Back, false), Does::Waits);
        assert_eq!(t.step(false, Back, false), Does::Forget);
        assert_eq!(t.step(false, InPaw, false), Does::Nothing);
    }

    #[test]
    fn a_spike_that_the_bear_planted_by_hand_comes_out_at_the_release() {
        let mut t = Trigger::default();
        assert_eq!(t.step(false, Holds, false), Does::Nothing);
        assert_eq!(t.step(true, Holds, false), Does::Nothing);
        assert_eq!(t.step(false, Holds, false), Does::Yank);
    }

    #[test]
    fn with_the_switch_the_next_press_yanks() {
        let mut t = Trigger::default();
        assert_eq!(t.step(true, InPaw, true), Does::Throw);
        assert_eq!(t.step(false, OnItsWay, true), Does::Nothing);
        assert_eq!(t.step(false, Holds, true), Does::Nothing);
        assert_eq!(t.step(true, Holds, true), Does::Yank);
        // The same press does not throw again.
        assert_eq!(t.step(true, InPaw, true), Does::Nothing);
    }

    #[test]
    fn a_rope_that_the_bear_left_does_nothing_and_remembers_nothing() {
        let mut t = Trigger::default();
        for down in [true, true, false, true, false] {
            assert_eq!(t.step(down, Spike::Away, false), Does::Nothing);
        }
        // The press that called the rope back throws nothing.
        t.step(true, Spike::Away, false);
        assert_eq!(t.step(true, Spike::InPaw, false), Does::Nothing);
        assert_eq!(t.step(false, Spike::InPaw, false), Does::Nothing);
        assert_eq!(t.step(true, Spike::InPaw, false), Does::Throw);
    }
}

//! The switches of the bear and its rope (S-270), with no Godot types. Mikey,
//! 2026-12-31: "If you're not sure about something then you can add it as
//! optional or toggleable in game". The dev menu shows them on the page "Bear
//! and rope", `--bf-bear=throw:2,rappel:0` sets them on the command line, and the
//! replay tape writes each change.
//!
//! To add a switch: a line in `SWITCHES`, and a read of `Options::is_on` where the
//! move is.

/// One switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    /// The short name, for the command line and the tape.
    pub key: &'static str,
    /// The text in the dev menu.
    pub label: &'static str,
    /// The names of its values. The first one is 0.
    pub values: &'static [&'static str],
    /// The value at the start of the game.
    pub start: u8,
}

const OFF_ON: &[&str] = &["off", "on"];

const fn on(key: &'static str, label: &'static str) -> Switch {
    Switch {
        key,
        label,
        values: OFF_ON,
        start: 1,
    }
}

const fn off(key: &'static str, label: &'static str) -> Switch {
    let mut switch = on(key, label);
    switch.start = 0;
    switch
}

/// All switches, in the order of the menu.
pub const SWITCHES: [Switch; 13] = [
    Switch {
        key: "throw",
        label: "Throw and yank",
        values: &[
            "fast (the first one)",
            "like a rope",
            "like a heavy rope (slower)",
        ],
        // Mikey, 2027-01-01: "Like a heavy rope".
        start: 2,
    },
    Switch {
        key: "release",
        label: "Letting go of the throw trigger (RT)",
        values: &["yanks the spike", "keeps it, press again to yank"],
        start: 0,
    },
    on("give", "The rope gives a little when it catches the bear"),
    on("slip", "The rope slips sideways over an edge"),
    on(
        "rappel",
        "Rappel: feet on the wall (X walks, X + jog bounds)",
    ),
    on(
        "hurry",
        "Jog on the rope: faster up (tires more), faster down",
    ),
    on("edge", "X at an edge, spike planted: over it backwards"),
    on(
        "lift",
        "The bear pulls itself up over the ground in a swing",
    ),
    on("low_jump", "A short press of jump is a low jump"),
    off(
        "camera",
        "The camera turns on the rope, until you turn the look",
    ),
    off(
        "feet_first",
        "In a swing, the feet meet a wall by themselves",
    ),
    off("heave", "A slower pull over the edge of a wall"),
    off(
        "sew_auto",
        "A limb goes back on by itself when the bear stands at it",
    ),
];

/// The values of all switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options([u8; SWITCHES.len()]);

impl Default for Options {
    fn default() -> Options {
        Options(std::array::from_fn(|i| SWITCHES[i].start))
    }
}

impl Options {
    fn index(key: &str) -> Option<usize> {
        SWITCHES.iter().position(|s| s.key == key)
    }

    /// The value of a switch. An unknown name is 0.
    pub fn get(&self, key: &str) -> u8 {
        Self::index(key).map_or(0, |i| self.0[i])
    }

    /// Tells if a switch is not at 0.
    pub fn is_on(&self, key: &str) -> bool {
        self.get(key) > 0
    }

    /// Sets a switch. Gives false if there is no such switch or value.
    pub fn set(&mut self, key: &str, value: u8) -> bool {
        match Self::index(key) {
            Some(i) if usize::from(value) < SWITCHES[i].values.len() => {
                self.0[i] = value;
                true
            }
            _ => false,
        }
    }

    /// The value after this one (or before it, with `by` less than 0). It goes
    /// round.
    pub fn next(&self, key: &str, by: i32) -> u8 {
        let Some(i) = Self::index(key) else {
            return 0;
        };
        let count = SWITCHES[i].values.len() as i32;
        (i32::from(self.0[i]) + by).rem_euclid(count) as u8
    }

    /// The switches that are not at their start value, for the tape.
    pub fn changed(&self) -> impl Iterator<Item = (&'static str, u8)> + '_ {
        SWITCHES
            .iter()
            .zip(self.0)
            .filter(|(s, value)| s.start != *value)
            .map(|(s, value)| (s.key, value))
    }

    /// The line of a switch in the menu.
    pub fn line(&self, i: usize) -> String {
        let s = &SWITCHES[i];
        let value = s.values[usize::from(self.0[i])];
        if s.values.len() > 2 {
            format!("{}: {value}   (left, right: change)", s.label)
        } else {
            format!("{}: {value}", s.label)
        }
    }

    /// Reads `throw:2,rappel:0`. Gives the parts that it does not know.
    pub fn read(&mut self, text: &str) -> Vec<String> {
        text.split(',')
            .filter(|part| !part.trim().is_empty())
            .filter(|part| {
                let (key, value) = part.split_once(':').unwrap_or((part, "1"));
                !value
                    .trim()
                    .parse()
                    .is_ok_and(|value| self.set(key.trim(), value))
            })
            .map(str::to_string)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_switch_has_its_own_name_and_a_value_to_start_with() {
        for (i, s) in SWITCHES.iter().enumerate() {
            assert!(usize::from(s.start) < s.values.len(), "{}", s.key);
            assert!(s.values.len() >= 2);
            assert!(!s.key.contains([' ', ':', ',']));
            // It fits on a line of the menu.
            assert!(Options::default().line(i).len() < 90, "{}", s.key);
            assert_eq!(SWITCHES.iter().filter(|o| o.key == s.key).count(), 1);
        }
    }

    #[test]
    fn a_change_goes_round_and_shows() {
        let mut o = Options::default();
        assert_eq!(o.changed().count(), 0);
        assert_eq!(o.get("throw"), 2);
        assert!(o.set("throw", o.next("throw", 1)));
        assert_eq!(o.get("throw"), 0);
        assert_eq!(o.next("throw", 1), 1);
        assert_eq!(o.next("throw", -1), 2);
        assert_eq!(o.changed().collect::<Vec<_>>(), [("throw", 0)]);
        assert!(!o.set("throw", 3) && !o.set("wings", 1));
        assert!(!o.is_on("wings"));
    }

    #[test]
    fn the_command_line_sets_them() {
        let mut o = Options::default();
        assert_eq!(o.read("throw:0, rappel:0"), Vec::<String>::new());
        assert_eq!((o.get("throw"), o.is_on("rappel")), (0, false));
        assert_eq!(o.read("rappel,wings:1,throw:9"), ["wings:1", "throw:9"]);
        assert!(o.is_on("rappel"));
    }
}

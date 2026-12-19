//! The music of Ballad Falls, made live in the game (Mikey, 2026-12-19).
//!
//! This module has no Godot code. It holds the Ballad Falls core
//! (`dlcore`) and its player. The player makes a loop from a seed and a
//! request, as the Ballad Falls app does. `fill` renders the next frames
//! as stereo samples. No audio file is made or read: the synth plays in
//! the game. `crate::music` feeds these frames to Godot.
//!
//! The core comes from the `balladfalls` repo at one commit
//! (`rust/Cargo.toml`). The workflow `core-bump.yml` opens a pull request
//! when Ballad Falls changes, so the game gets each update of the core.

use dlcore::player::{Player, Request};
use dlcore::Core;

/// The core and the player of one loop, ready to render.
pub struct MusicFeed {
    core: Box<Core>,
    player: Box<Player>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl MusicFeed {
    /// Makes the loop of `seed` and `request` at `rate` Hz, in stereo.
    /// `request` is in Ballad Falls' words: `""`, `bpm=90`, a vibe.
    pub fn new(seed: u32, request: &str, rate: f64) -> Result<MusicFeed, String> {
        let req = Request::parse(request).map_err(|e| format!("music request {request:?}: {e}"))?;
        if !(22_050.0..=192_000.0).contains(&rate) {
            return Err(format!("music: the rate {rate} Hz is out of range"));
        }
        // The core and the player are megabytes. They are made on a thread
        // with a big stack, then boxed (as Ballad Falls' dlrender does).
        let stack = (std::mem::size_of::<Core>() + std::mem::size_of::<Player>()) * 4 + (16 << 20);
        let made = std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || {
                let mut core = Box::new(Core::new());
                let mut player = Box::new(Player::new());
                core.init(rate);
                core.quality(true);
                core.set_layout(2);
                player.attach(&mut *core, rate, true);
                player.set_trim(false);
                player.load(seed, &req);
                player.ready(&mut *core);
                (core, player)
            })
            .map_err(|e| format!("music: {e}"))?
            .join()
            .map_err(|_| "music: the core did not start".to_string())?;
        Ok(MusicFeed {
            core: made.0,
            player: made.1,
            left: Vec::new(),
            right: Vec::new(),
        })
    }

    /// Renders the next `frames` frames. Returns the left and the right
    /// samples. The buffers are kept, so a steady call size allocates
    /// nothing after the first call.
    pub fn fill(&mut self, frames: usize) -> Result<(&[f32], &[f32]), String> {
        self.left.resize(frames, 0.0);
        self.right.resize(frames, 0.0);
        let player = &mut self.player;
        let mut out: [&mut [f32]; 2] = [&mut self.left, &mut self.right];
        self.core
            .render_with(&mut out, |core| {
                player.decide(core);
            })
            .map_err(|e| e.message().to_string())?;
        Ok((&self.left, &self.right))
    }

    /// The tempo of the loop in beats a minute.
    pub fn bpm(&self) -> f64 {
        self.player.generator().spec().bpm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(feed: &mut MusicFeed, frames: usize, calls: usize) -> Vec<f32> {
        let mut all = Vec::new();
        for _ in 0..calls {
            let (l, r) = feed.fill(frames).unwrap();
            all.extend(l.iter().zip(r).flat_map(|(&a, &b)| [a, b]));
        }
        all
    }

    #[test]
    fn the_same_seed_makes_the_same_sound() {
        let mut a = MusicFeed::new(1, "", 48_000.0).unwrap();
        let mut b = MusicFeed::new(1, "", 48_000.0).unwrap();
        // Two seconds, in calls of the size Godot often asks for.
        assert_eq!(take(&mut a, 800, 120), take(&mut b, 800, 120));
    }

    #[test]
    fn the_split_of_the_calls_does_not_change_the_sound() {
        let mut a = MusicFeed::new(3, "bpm=100", 44_100.0).unwrap();
        let mut b = MusicFeed::new(3, "bpm=100", 44_100.0).unwrap();
        assert_eq!(take(&mut a, 441, 200), take(&mut b, 1470, 60));
    }

    #[test]
    fn the_music_sounds_and_stays_in_range() {
        let mut feed = MusicFeed::new(1, "", 48_000.0).unwrap();
        let s = take(&mut feed, 1024, 140); // about 3 s
        let peak = s.iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert!(peak > 0.01 && peak <= 1.0, "peak {peak}");
        assert!(s.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_request_sets_the_tempo() {
        let feed = MusicFeed::new(1, "bpm=90", 48_000.0).unwrap();
        assert!((feed.bpm() - 90.0).abs() < 1e-9, "{}", feed.bpm());
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(MusicFeed::new(1, "nonsense=,", 48_000.0).is_err());
        assert!(MusicFeed::new(1, "", 8_000.0).is_err());
    }
}

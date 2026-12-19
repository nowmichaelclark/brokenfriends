//! `BfMusic`: plays Ballad Falls' music live in the game (Mikey,
//! 2026-12-19).
//!
//! The node makes an `AudioStreamPlayer` with an `AudioStreamGenerator`.
//! Each frame, it asks `MusicFeed` (`crate::music_feed`) for as many
//! frames as the generator has room for and pushes them. The synth runs
//! in Rust. There is no audio file.

use crate::music_feed::MusicFeed;
use godot::classes::{
    AudioServer, AudioStreamGenerator, AudioStreamGeneratorPlayback, AudioStreamPlayer, INode,
};
use godot::prelude::*;

/// The group that holds the music node.
pub const MUSIC_GROUP: &str = "bf_music";

#[derive(GodotClass)]
#[class(base=Node)]
pub struct BfMusic {
    base: Base<Node>,
    /// The Ballad Falls seed of the loop.
    #[export]
    seed: i64,
    /// The request, in Ballad Falls' words (`bpm=90`, a vibe, or empty).
    #[export]
    request: GString,
    /// The volume of the music in dB.
    #[export]
    volume_db: f32,
    /// Start the loop when the game starts.
    #[export]
    autoplay: bool,
    /// The seconds of sound that wait in the generator. More is safer
    /// against a slow frame. Less makes a change of loop start sooner.
    #[export]
    buffer_seconds: f32,
    feed: Option<MusicFeed>,
    player: Option<Gd<AudioStreamPlayer>>,
    playback: Option<Gd<AudioStreamGeneratorPlayback>>,
    frames: PackedVector2Array,
}

#[godot_api]
impl INode for BfMusic {
    fn init(base: Base<Node>) -> Self {
        Self {
            base,
            seed: 1,
            request: GString::new(),
            volume_db: -8.0,
            autoplay: true,
            buffer_seconds: 0.3,
            feed: None,
            player: None,
            playback: None,
            frames: PackedVector2Array::new(),
        }
    }

    fn ready(&mut self) {
        self.base_mut().add_to_group(MUSIC_GROUP);
        if self.autoplay {
            let (seed, request) = (self.seed, self.request.to_string());
            self.start(seed, &request);
        }
    }

    fn process(&mut self, _delta: f64) {
        self.push();
    }

    fn exit_tree(&mut self) {
        // Let go of the stream, so that Godot frees it at exit.
        self.stop();
        if let Some(mut p) = self.player.take() {
            p.set_stream(Option::<&Gd<godot::classes::AudioStream>>::None);
        }
    }
}

#[godot_api]
impl BfMusic {
    /// Starts the loop of `seed` and `request`. A loop that plays stops.
    #[func]
    pub fn play_loop(&mut self, seed: i64, request: GString) {
        self.start(seed, &request.to_string());
    }

    /// Stops the music.
    #[func]
    pub fn stop(&mut self) {
        if let Some(p) = self.player.as_mut() {
            p.stop();
        }
        self.feed = None;
        self.playback = None;
    }

    /// Plays the node's own loop (its `seed` and `request`) again.
    #[func]
    pub fn play_default(&mut self) {
        let (seed, request) = (self.seed, self.request.to_string());
        self.start(seed, &request);
    }

    /// True while a loop plays.
    #[func]
    pub fn is_playing(&self) -> bool {
        self.feed.is_some()
    }
}

impl BfMusic {
    fn start(&mut self, seed: i64, request: &str) {
        self.stop();
        let rate = f64::from(AudioServer::singleton().get_mix_rate());
        let seed = u32::try_from(seed.clamp(0, i64::from(u32::MAX))).unwrap_or(0);
        let feed = match MusicFeed::new(seed, request, rate) {
            Ok(f) => f,
            Err(e) => {
                godot_error!("BfMusic: {e}");
                return;
            }
        };
        if self.player.is_none() {
            let mut p = AudioStreamPlayer::new_alloc();
            p.set_name("Generator");
            self.base_mut().add_child(&p);
            self.player = Some(p);
        }
        let mut stream = AudioStreamGenerator::new_gd();
        stream.set_mix_rate(rate as f32);
        stream.set_buffer_length(self.buffer_seconds.clamp(0.05, 2.0));
        let volume = self.volume_db;
        let Some(p) = self.player.as_mut() else {
            return;
        };
        p.set_stream(&stream);
        p.set_volume_db(volume);
        p.play();
        self.playback = p
            .get_stream_playback()
            .and_then(|pb| pb.try_cast::<AudioStreamGeneratorPlayback>().ok());
        if self.playback.is_none() {
            godot_error!("BfMusic: no generator playback");
            return;
        }
        godot_print!("BfMusic: seed {seed} at {:.1} bpm, {rate} Hz", feed.bpm());
        self.feed = Some(feed);
        self.push();
    }

    /// Fills the generator's free room with new frames.
    fn push(&mut self) {
        let (Some(feed), Some(pb)) = (self.feed.as_mut(), self.playback.as_mut()) else {
            return;
        };
        let room = usize::try_from(pb.get_frames_available()).unwrap_or(0);
        if room == 0 {
            return;
        }
        match feed.fill(room) {
            Ok((l, r)) => {
                self.frames.resize(room);
                let out = self.frames.as_mut_slice();
                for i in 0..room {
                    out[i] = Vector2::new(l[i], r[i]);
                }
                pb.push_buffer(&self.frames);
            }
            Err(e) => {
                godot_error!("BfMusic: {e}");
                self.feed = None;
            }
        }
    }
}

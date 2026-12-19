//! The frames of a Bent Fables scene, drawn in the game (R33).
//!
//! This module has no Godot code. It loads a scene with Bent Fables'
//! scene player (the `bentfables` library) and draws the frame of a time
//! as RGBA bytes. `crate::cutscene` shows the bytes. There is no video
//! file: the scene plays from its JSON files and its PNG parts.

use bentfables::grain::Grain;
use bentfables::music::Music;
use bentfables::stage::Stage;
use std::path::Path;
use tiny_skia::{FilterQuality, Pixmap};

/// A loaded scene and its picture buffer.
pub struct SceneFrames {
    stage: Stage,
    grain: Grain,
    pix: Pixmap,
    /// The last drawn frame, so a frame is drawn one time only.
    last: Option<u32>,
}

impl SceneFrames {
    /// Loads the scene at `path` to draw at `width` pixels (the height is
    /// 3/4 of it, as in Bent Fables).
    pub fn load(path: &Path, width: u32) -> Result<SceneFrames, String> {
        let width = width.clamp(64, 3840);
        let height = width * 3 / 4;
        let mut stage = Stage::load(path)?;
        // Bilinear, as the puppet window: fast enough for a game frame.
        stage.quality = FilterQuality::Bilinear;
        stage.keep_small_levels(width);
        let grain = Grain::new(stage.seed, stage.grain, width, height);
        let pix = Pixmap::new(width, height).ok_or("cutscene: no picture buffer")?;
        Ok(SceneFrames {
            stage,
            grain,
            pix,
            last: None,
        })
    }

    pub fn width(&self) -> u32 {
        self.pix.width()
    }

    pub fn height(&self) -> u32 {
        self.pix.height()
    }

    /// The length of the scene in seconds.
    pub fn length(&self) -> f32 {
        self.stage.length
    }

    /// The music of the scene, if it has one.
    pub fn music(&self) -> Option<&Music> {
        self.stage.music.as_ref()
    }

    /// The drawn frame of time `t` (Bent Fables draws at `drawn_fps`, not
    /// at the game's rate).
    pub fn frame_of(&self, t: f32) -> u32 {
        let fps = self.stage.drawn_fps.max(1) as f32;
        (t.max(0.0) * fps).floor() as u32
    }

    /// Draws the frame of time `t` if it is new. Returns the RGBA bytes
    /// (opaque, so premultiplied is the same as straight), or `None` if
    /// the frame did not change.
    pub fn draw(&mut self, t: f32) -> Option<&[u8]> {
        let frame = self.frame_of(t);
        if self.last == Some(frame) {
            return None;
        }
        self.last = Some(frame);
        let fps = self.stage.drawn_fps.max(1) as f32;
        self.stage.draw(frame as f32 / fps, &mut self.pix);
        self.grain.apply(&mut self.pix);
        Some(self.pix.data())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_scene() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../game/cutscenes/scenes/kurd-man-test.scene.json")
    }

    #[test]
    fn the_test_scene_loads_and_draws() {
        let mut s = SceneFrames::load(&test_scene(), 320).unwrap();
        assert_eq!((s.width(), s.height()), (320, 240));
        assert!(s.length() > 1.0);
        let m = s.music().unwrap();
        assert_eq!((m.seed, m.request.as_str()), (1, "bpm=100"));
        let a = s.draw(0.0).unwrap().to_vec();
        assert_eq!(a.len(), 320 * 240 * 4);
        // Opaque, and not one flat grey.
        assert!(a.chunks(4).all(|p| p[3] == 255));
        let (lo, hi) = a
            .chunks(4)
            .fold((255u8, 0u8), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])));
        assert!(hi - lo > 60, "contrast {lo}..{hi}");
    }

    #[test]
    fn a_frame_is_drawn_one_time_and_the_same_each_time() {
        let mut s = SceneFrames::load(&test_scene(), 160).unwrap();
        let first = s.draw(2.4).unwrap().to_vec();
        assert!(s.draw(2.4 + 0.1 / s.stage.drawn_fps as f32).is_none());
        let mut again = SceneFrames::load(&test_scene(), 160).unwrap();
        assert_eq!(first, again.draw(2.4).unwrap());
        // The man moves: a later frame differs.
        assert_ne!(first, s.draw(3.5).unwrap());
    }

    #[test]
    fn a_missing_scene_is_an_error() {
        assert!(SceneFrames::load(Path::new("no/such.scene.json"), 320).is_err());
    }
}

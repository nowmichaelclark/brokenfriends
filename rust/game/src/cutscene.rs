//! `BfCutscene`: plays a Bent Fables scene on the screen (R33).
//!
//! The scene plays from its files with Bent Fables' own scene player
//! (`crate::cutscene_frame`). Each new drawn frame goes into an
//! `ImageTexture` on a full-screen `TextureRect`. If the scene has music,
//! `BfMusic` plays the scene's seed and request live while the scene
//! plays, then goes back to its own loop. There is no video file.
//!
//! The scene files are in `game/cutscenes/`. Godot does not import them
//! (`.gdignore`). The game reads them from the project folder, or from
//! the `cutscenes` folder next to the exported game.

use crate::cutscene_frame::SceneFrames;
use crate::music::{BfMusic, MUSIC_GROUP};
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::image::Format;
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{
    CanvasLayer, ColorRect, ICanvasLayer, Image, ImageTexture, Os, ProjectSettings, TextureRect,
};
use godot::prelude::*;
use std::path::PathBuf;

/// The group that holds the cutscene node.
pub const CUTSCENE_GROUP: &str = "bf_cutscene";

#[derive(GodotClass)]
#[class(base=CanvasLayer)]
pub struct BfCutscene {
    base: Base<CanvasLayer>,
    /// The width in pixels that the scene is drawn at. The height is 3/4
    /// of it. The texture is scaled to the screen.
    #[export]
    draw_width: i32,
    frames: Option<SceneFrames>,
    time: f32,
    rect: Option<Gd<TextureRect>>,
    back: Option<Gd<ColorRect>>,
    texture: Option<Gd<ImageTexture>>,
    bytes: PackedByteArray,
}

#[godot_api]
impl ICanvasLayer for BfCutscene {
    fn init(base: Base<CanvasLayer>) -> Self {
        Self {
            base,
            draw_width: 960,
            frames: None,
            time: 0.0,
            rect: None,
            back: None,
            texture: None,
            bytes: PackedByteArray::new(),
        }
    }

    fn ready(&mut self) {
        self.base_mut().add_to_group(CUTSCENE_GROUP);
        // Above the debug overlay (100), below the dev menu (105).
        self.base_mut().set_layer(102);
        let mut back = ColorRect::new_alloc();
        back.set_color(Color::BLACK);
        back.set_anchors_preset(LayoutPreset::FULL_RECT);
        back.set_mouse_filter(MouseFilter::IGNORE);
        let mut rect = TextureRect::new_alloc();
        rect.set_anchors_preset(LayoutPreset::FULL_RECT);
        rect.set_expand_mode(ExpandMode::IGNORE_SIZE);
        rect.set_stretch_mode(StretchMode::KEEP_ASPECT_CENTERED);
        rect.set_mouse_filter(MouseFilter::IGNORE);
        self.base_mut().add_child(&back);
        self.base_mut().add_child(&rect);
        self.base_mut().set_visible(false);
        self.rect = Some(rect);
        self.back = Some(back);
    }

    fn process(&mut self, delta: f64) {
        if self.frames.is_none() {
            return;
        }
        self.time += delta as f32;
        let length = self.frames.as_ref().map_or(0.0, SceneFrames::length);
        if self.time >= length {
            self.finish();
            return;
        }
        self.show(self.time);
    }
}

#[godot_api]
impl BfCutscene {
    /// Emitted when a scene ends.
    #[signal]
    fn finished();

    /// Plays the scene at `scene` (a path in `game/`, such as
    /// `cutscenes/scenes/kurd-man-test.scene.json`). Returns false if it
    /// cannot load.
    #[func]
    pub fn play(&mut self, scene: GString) -> bool {
        let path = find(&scene.to_string());
        let frames = match SceneFrames::load(&path, self.draw_width.max(64) as u32) {
            Ok(f) => f,
            Err(e) => {
                godot_error!("BfCutscene: {}: {e}", path.display());
                return false;
            }
        };
        godot_print!(
            "BfCutscene: playing {} ({:.1} s, {}x{})",
            path.display(),
            frames.length(),
            frames.width(),
            frames.height()
        );
        if let Some(m) = frames.music() {
            if let Some(mut music) = music_node(&self.base()) {
                music
                    .bind_mut()
                    .play_loop(i64::from(m.seed), GString::from(m.request.as_str()));
            }
        }
        self.frames = Some(frames);
        self.time = 0.0;
        self.texture = None;
        self.show(0.0);
        self.base_mut().set_visible(true);
        true
    }

    /// True while a scene plays.
    #[func]
    pub fn is_playing(&self) -> bool {
        self.frames.is_some()
    }
}

impl BfCutscene {
    /// Puts the frame of time `t` on the screen, if it is a new frame.
    fn show(&mut self, t: f32) {
        let Some(frames) = self.frames.as_mut() else {
            return;
        };
        let (w, h) = (frames.width() as i32, frames.height() as i32);
        let Some(rgba) = frames.draw(t) else {
            return;
        };
        self.bytes.resize(rgba.len());
        self.bytes.as_mut_slice().copy_from_slice(rgba);
        let Some(image) = Image::create_from_data(w, h, false, Format::RGBA8, &self.bytes) else {
            godot_error!("BfCutscene: no image");
            return;
        };
        match self.texture.as_mut() {
            Some(tex) => tex.update(&image),
            None => {
                self.texture = ImageTexture::create_from_image(&image);
                if let (Some(rect), Some(tex)) = (self.rect.as_mut(), self.texture.as_ref()) {
                    rect.set_texture(tex);
                }
            }
        }
    }

    fn finish(&mut self) {
        let had_music = self.frames.as_ref().is_some_and(|f| f.music().is_some());
        self.frames = None;
        self.base_mut().set_visible(false);
        if had_music {
            if let Some(mut music) = music_node(&self.base()) {
                music.bind_mut().play_default();
            }
        }
        godot_print!("BfCutscene: done");
        self.base_mut().emit_signal("finished", &[]);
    }
}

fn music_node(base: &Gd<CanvasLayer>) -> Option<Gd<BfMusic>> {
    base.get_tree()
        .get_first_node_in_group(MUSIC_GROUP)?
        .try_cast::<BfMusic>()
        .ok()
}

/// The file of `scene`: in the project folder (an editor run), else in
/// the folder of the exported game.
fn find(scene: &str) -> PathBuf {
    let rel = scene.trim_start_matches("res://");
    let in_project = PathBuf::from(
        ProjectSettings::singleton()
            .globalize_path(&format!("res://{rel}"))
            .to_string(),
    );
    if in_project.is_file() {
        return in_project;
    }
    let exe = PathBuf::from(Os::singleton().get_executable_path().to_string());
    exe.parent().map_or(in_project.clone(), |d| d.join(rel))
}

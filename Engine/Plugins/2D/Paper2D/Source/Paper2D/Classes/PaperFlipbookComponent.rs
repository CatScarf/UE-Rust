use crate::paper_flipbook::{EFlipbookCollisionMode, UPaperFlipbook};
use crate::paper_sprite::{read_f32, read_i32, read_imported_field, read_object_array};
use crate::paper_sprite_component::read_sprite_color;
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Debug, PartialEq)]
pub struct UPaperFlipbookComponent {
    pub source_flipbook: Option<String>,
    pub play_rate: f32,
    pub looping: bool,
    pub reverse_playback: bool,
    pub playing: bool,
    pub accumulated_time: f32,
    pub cached_frame_index: i32,
    pub sprite_color: [f32; 4],
    pub override_materials: Vec<Option<String>>,
}

impl Default for UPaperFlipbookComponent {
    /// Match UE UPaperFlipbookComponent defaults (auto-playing, looping forward at 1x speed).
    fn default() -> Self {
        Self {
            source_flipbook: None,
            play_rate: 1.,
            looping: true,
            reverse_playback: false,
            playing: true,
            accumulated_time: 0.,
            cached_frame_index: 0,
            sprite_color: [1.; 4],
            override_materials: Vec::new(),
        }
    }
}

impl UPaperFlipbookComponent {
    /// Decode UPaperFlipbookComponent settings from serialized property tags.
    pub fn read_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let bool_or = |name: &str, def: bool| {
            tags.iter()
                .find(|t| t.name == name)
                .map_or(def, |t| t.flags & 16 != 0)
        };
        let override_materials = match tags.iter().find(|t| t.name == "OverrideMaterials") {
            Some(tag) => read_object_array(package, tag)?,
            None => Vec::new(),
        };
        Ok(Self {
            source_flipbook: read_imported_field(package, tags, "SourceFlipbook")?,
            play_rate: read_f32(tags, "PlayRate", 1.)?,
            looping: bool_or("bLooping", true),
            reverse_playback: bool_or("bReversePlayback", false),
            playing: bool_or("bPlaying", true),
            accumulated_time: read_f32(tags, "AccumulatedTime", 0.)?,
            cached_frame_index: read_i32(tags, "CachedFrameIndex", 0)?,
            sprite_color: read_sprite_color(tags, [1.; 4])?,
            override_materials,
        })
    }

    /// Resolve the sprite rendered at the component's current playback timestamp or cached frame.
    pub fn active_sprite<'a>(&self, flipbook: &'a UPaperFlipbook) -> Option<&'a str> {
        flipbook
            .get_sprite_at_time(self.accumulated_time, true)
            .or_else(|| flipbook.get_sprite_at_frame(self.cached_frame_index))
    }

    /// Resolve the sprite whose BodySetup provides collision for the flipbook's collision mode.
    pub fn collision_sprite<'a>(&self, flipbook: &'a UPaperFlipbook) -> Option<&'a str> {
        match flipbook.collision_source {
            EFlipbookCollisionMode::NoCollision => None,
            EFlipbookCollisionMode::FirstFrameCollision => flipbook.get_sprite_at_frame(0),
            EFlipbookCollisionMode::EachFrameCollision => self.active_sprite(flipbook),
        }
    }

    /// Advance accumulated playback time and keep CachedFrameIndex synchronized with UE rules.
    pub fn tick(&mut self, delta_seconds: f32, flipbook: &UPaperFlipbook) {
        if !self.playing || delta_seconds <= 0. {
            return;
        }
        let duration = flipbook.get_total_duration();
        let step = if self.reverse_playback { -1. } else { 1. } * self.play_rate * delta_seconds;
        let next = self.accumulated_time + step;
        if duration <= 0. {
            self.accumulated_time = next.max(0.);
            self.cached_frame_index = 0;
            return;
        }
        if self.looping {
            self.accumulated_time = ((next % duration) + duration) % duration;
        } else {
            self.accumulated_time = next.clamp(0., duration);
            if next <= 0. || next >= duration {
                self.playing = false;
            }
        }
        self.cached_frame_index = flipbook
            .get_key_frame_index_at_time(self.accumulated_time, true)
            .map_or(0, |i| i as i32);
    }
}

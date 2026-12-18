use crate::paper_sprite::{DEFAULT_SPRITE_MATERIAL, read_f32, read_i32, read_imported_field};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EFlipbookCollisionMode {
    #[default]
    NoCollision,
    FirstFrameCollision,
    EachFrameCollision,
}

impl EFlipbookCollisionMode {
    /// Decode EFlipbookCollisionMode enum from property tag byte or scoped name.
    pub fn from_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let Some(tag) = tags.iter().find(|t| t.name == "CollisionSource") else {
            return Ok(Self::NoCollision);
        };
        if let [byte] = tag.data {
            return Ok(match byte {
                0 => Self::NoCollision,
                1 => Self::FirstFrameCollision,
                2 => Self::EachFrameCollision,
                _ => return Err(format!("Unsupported EFlipbookCollisionMode ordinal {byte}")),
            });
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Read CollisionSource: {e}"))?;
        Ok(match name.rsplit("::").next() {
            Some("NoCollision") => Self::NoCollision,
            Some("FirstFrameCollision") => Self::FirstFrameCollision,
            Some("EachFrameCollision") => Self::EachFrameCollision,
            _ => return Err(format!("Unsupported EFlipbookCollisionMode {name}")),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FPaperFlipbookKeyFrame {
    pub sprite: Option<String>,
    pub frame_run: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UPaperFlipbook {
    pub frames_per_second: f32,
    pub key_frames: Vec<FPaperFlipbookKeyFrame>,
    pub default_material: String,
    pub collision_source: EFlipbookCollisionMode,
}

impl Default for UPaperFlipbook {
    /// Match UE defaults for newly constructed flipbooks.
    fn default() -> Self {
        Self {
            frames_per_second: 15.,
            key_frames: Vec::new(),
            default_material: DEFAULT_SPRITE_MATERIAL.to_owned(),
            collision_source: EFlipbookCollisionMode::NoCollision,
        }
    }
}

impl UPaperFlipbook {
    /// Decode a UPaperFlipbook asset export from serialized package bytes.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("PaperFlipbook package: {e}"))?;
        let export = package
            .exports
            .iter()
            .find(|e| e.asset && package.object(e.class) == Ok("PaperFlipbook"))
            .ok_or("Missing PaperFlipbook asset export")?;
        let tags = FPropertyTag::read(bytes, &package, export)
            .map_err(|e| format!("PaperFlipbook properties: {e}"))?;
        Self::from_tags(&package, &tags)
    }

    /// Populate UPaperFlipbook from decoded export tags.
    pub fn from_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let version = package.summary.property_version();
        let default_material = read_imported_field(package, tags, "DefaultMaterial")?
            .unwrap_or_else(|| DEFAULT_SPRITE_MATERIAL.to_owned());
        let mut key_frames = Vec::new();
        if let Some(tag) = tags.iter().find(|t| t.name == "KeyFrames") {
            let entries = tag
                .structures(&package.names, version, "PaperFlipbookKeyFrame")
                .map_err(|e| format!("Flipbook KeyFrames: {e}"))?;
            for entry in &entries {
                key_frames.push(FPaperFlipbookKeyFrame {
                    sprite: read_imported_field(package, entry, "Sprite")?,
                    frame_run: read_i32(entry, "FrameRun", 1)?.max(0),
                });
            }
        }
        Ok(Self {
            frames_per_second: read_f32(tags, "FramesPerSecond", 15.)?,
            key_frames,
            default_material,
            collision_source: EFlipbookCollisionMode::from_tags(package, tags)?,
        })
    }

    /// Total number of frames across all keyframe run durations.
    pub fn get_num_frames(&self) -> i32 {
        self.key_frames
            .iter()
            .fold(0i32, |sum, kf| sum.saturating_add(kf.frame_run.max(0)))
    }

    /// Playback duration in seconds derived from total frames and FPS.
    pub fn get_total_duration(&self) -> f32 {
        if self.frames_per_second > 0. {
            self.get_num_frames() as f32 / self.frames_per_second
        } else {
            0.
        }
    }

    /// Locate the active keyframe index at a playback timestamp matching UE GetKeyFrameIndexAtTime.
    pub fn get_key_frame_index_at_time(&self, seconds: f32, clamp_to_ends: bool) -> Option<usize> {
        if self.key_frames.is_empty() {
            return None;
        }
        let duration = self.get_total_duration();
        if duration <= 0. || self.frames_per_second <= 0. {
            return Some(0);
        }
        let wrapped = if seconds < 0. {
            if clamp_to_ends {
                0.
            } else {
                duration - ((-seconds) % duration)
            }
        } else if clamp_to_ends {
            seconds.min(duration)
        } else {
            seconds % duration
        };
        let target_frame = wrapped * self.frames_per_second;
        let mut cursor = 0.0f32;
        for (index, kf) in self.key_frames.iter().enumerate() {
            cursor += kf.frame_run.max(0) as f32;
            if target_frame < cursor {
                return Some(index);
            }
        }
        Some(self.key_frames.len() - 1)
    }

    /// Return the sprite package bound at a given playback timestamp.
    pub fn get_sprite_at_time(&self, seconds: f32, clamp_to_ends: bool) -> Option<&str> {
        self.get_key_frame_index_at_time(seconds, clamp_to_ends)
            .and_then(|i| self.key_frames.get(i))
            .and_then(|kf| kf.sprite.as_deref())
    }

    /// Return the sprite package visible at a discrete frame index.
    pub fn get_sprite_at_frame(&self, frame_index: i32) -> Option<&str> {
        if self.key_frames.is_empty() {
            return None;
        }
        let clamped = frame_index.max(0);
        let mut cursor = 0i32;
        for kf in &self.key_frames {
            cursor = cursor.saturating_add(kf.frame_run.max(0));
            if clamped < cursor {
                return kf.sprite.as_deref();
            }
        }
        self.key_frames.last().and_then(|kf| kf.sprite.as_deref())
    }
}

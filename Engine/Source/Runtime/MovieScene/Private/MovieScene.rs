use crate::movie_scene_binding::FMovieSceneBinding;
use crate::movie_scene_channel::{FFrameNumber, FFrameRate};
use crate::movie_scene_folder::UMovieSceneFolder;
use crate::movie_scene_marked_frame::FMovieSceneMarkedFrame;
use crate::movie_scene_possessable::FMovieScenePossessable;
use crate::movie_scene_signed_object::UMovieSceneSignedObject;
use crate::movie_scene_spawnable::FMovieSceneSpawnable;
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;
use crate::movie_scene_track::UMovieSceneTrack;

/// Clock source selection matching UE 6 EUpdateClockSource.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EUpdateClockSource {
    #[default]
    Tick = 0,
    Platform = 1,
    Audio = 2,
    RelativeTimecode = 3,
    Timecode = 4,
    PlayEveryFrame = 5,
    Custom = 6,
}

/// Core Sequencer timeline container matching UE 6 UMovieScene.
#[derive(Debug, Clone, PartialEq)]
pub struct UMovieScene {
    pub base: UMovieSceneSignedObject,
    pub spawnables: Vec<FMovieSceneSpawnable>,
    pub possessables: Vec<FMovieScenePossessable>,
    pub object_bindings: Vec<FMovieSceneBinding>,
    pub tracks: Vec<UMovieSceneTrack>,
    pub camera_cut_track: Option<UMovieSceneTrack>,
    pub playback_range: FMovieSceneFrameRange,
    pub tick_resolution: FFrameRate,
    pub display_rate: FFrameRate,
    pub clock_source: EUpdateClockSource,
    pub marked_frames: Vec<FMovieSceneMarkedFrame>,
    pub root_folders: Vec<UMovieSceneFolder>,
    pub read_only: bool,
}

impl Default for UMovieScene {
    /// Initialize UMovieScene with UE 6 default 24000 tick resolution and 30 fps display rate.
    fn default() -> Self {
        Self {
            base: UMovieSceneSignedObject::default(),
            spawnables: Vec::new(),
            possessables: Vec::new(),
            object_bindings: Vec::new(),
            tracks: Vec::new(),
            camera_cut_track: None,
            playback_range: FMovieSceneFrameRange::new(0, 24000 * 5),
            tick_resolution: FFrameRate {
                numerator: 24000,
                denominator: 1,
            },
            display_rate: FFrameRate {
                numerator: 30,
                denominator: 1,
            },
            clock_source: EUpdateClockSource::Tick,
            marked_frames: Vec::new(),
            root_folders: Vec::new(),
            read_only: false,
        }
    }
}

impl UMovieScene {
    /// Find an object binding by its GUID.
    pub fn find_binding(&self, guid: u128) -> Option<&FMovieSceneBinding> {
        self.object_bindings.iter().find(|b| b.object_guid == guid)
    }

    /// Add a sorted marked frame bookmark and return its insertion index.
    pub fn add_marked_frame(&mut self, frame: FMovieSceneMarkedFrame) -> usize {
        let idx = self
            .marked_frames
            .partition_point(|m| m.frame_number <= frame.frame_number);
        self.marked_frames.insert(idx, frame);
        self.base.mark_as_changed();
        idx
    }

    /// Find the next marked frame strictly after `from_frame`.
    pub fn find_next_marked_frame(
        &self,
        from_frame: FFrameNumber,
    ) -> Option<&FMovieSceneMarkedFrame> {
        self.marked_frames
            .iter()
            .find(|m| m.frame_number > from_frame)
    }
}

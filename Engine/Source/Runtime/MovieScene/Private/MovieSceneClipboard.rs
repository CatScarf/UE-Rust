use crate::movie_scene_channel::FFrameNumber;

/// Single copied keyframe entry in a clipboard track matching UE 6 FMovieSceneClipboardKey.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneClipboardKey {
    pub time: FFrameNumber,
    pub numeric_value: f64,
}

/// Clipboard key track matching UE 6 FMovieSceneClipboardKeyTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneClipboardKeyTrack {
    pub name: String,
    pub keys: Vec<FMovieSceneClipboardKey>,
}

/// Sequencer copy/paste keyframe clipboard matching UE 6 FMovieSceneClipboard.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneClipboard {
    pub tracks: Vec<FMovieSceneClipboardKeyTrack>,
}

impl FMovieSceneClipboard {
    /// Return the earliest keyframe time across all clipboard tracks.
    pub fn get_min_time(&self) -> Option<FFrameNumber> {
        self.tracks
            .iter()
            .flat_map(|t| t.keys.iter().map(|k| k.time))
            .min()
    }
}

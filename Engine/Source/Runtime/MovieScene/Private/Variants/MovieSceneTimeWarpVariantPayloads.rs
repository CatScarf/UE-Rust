use crate::movie_scene_channel::{FFrameNumber, FFrameRate};

/// Fixed frame hold payload matching UE 6 FMovieSceneTimeWarpFixedFrame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTimeWarpFixedFrame {
    pub frame_number: FFrameNumber,
}

/// Frame rate quantization payload matching UE 6 FMovieSceneTimeWarpFrameRate.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTimeWarpFrameRate {
    pub frame_rate: FFrameRate,
}

/// Discrete loop interval payload matching UE 6 FMovieSceneTimeWarpLoop.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTimeWarpLoop {
    pub duration: FFrameNumber,
}

/// Discrete clamp boundary payload matching UE 6 FMovieSceneTimeWarpClamp.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTimeWarpClamp {
    pub max: FFrameNumber,
}

/// Floating loop duration payload matching UE 6 FMovieSceneTimeWarpLoopFloat.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneTimeWarpLoopFloat {
    pub duration: f32,
}

/// Floating clamp boundary payload matching UE 6 FMovieSceneTimeWarpClampFloat.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneTimeWarpClampFloat {
    pub max: f32,
}

use crate::movie_scene_channel::{FFrameNumber, FFrameRate};

/// Default legacy conversion frame rate (60000 ticks/sec) matching UE 6 GetLegacyConversionFrameRate.
pub fn get_legacy_conversion_frame_rate() -> FFrameRate {
    FFrameRate {
        numerator: 60000,
        denominator: 1,
    }
}

/// Upgrade a legacy floating-point time in seconds into an integer FFrameNumber.
pub fn upgrade_legacy_movie_scene_time(
    frame_rate: FFrameRate,
    legacy_seconds: f32,
) -> FFrameNumber {
    let ticks = (legacy_seconds as f64) * (frame_rate.numerator as f64)
        / (frame_rate.denominator.max(1) as f64);
    FFrameNumber(ticks.round() as i32)
}

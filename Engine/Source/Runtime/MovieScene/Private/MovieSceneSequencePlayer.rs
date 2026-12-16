use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime};
use crate::movie_scene_player::IMovieScenePlayer;
use crate::movie_scene_sequence::UMovieSceneSequence;
use crate::movie_scene_spawn_register::FMovieSceneSpawnRegister;
use crate::movie_scene_time_controller::{EMovieScenePlayerStatus, FMovieSceneTimeController};

/// Playback configuration matching UE 6 FMovieSceneSequencePlaybackSettings.
#[derive(Debug, Clone, PartialEq)]
pub struct FMovieSceneSequencePlaybackSettings {
    pub auto_play: bool,
    pub loop_count: i32,
    pub play_rate: f32,
    pub start_time: f32,
    pub random_start_time: bool,
    pub pause_at_end: bool,
    pub finish_completion_state_override: bool,
}

impl Default for FMovieSceneSequencePlaybackSettings {
    /// Initialize playback settings with unit play rate and single pass.
    fn default() -> Self {
        Self {
            auto_play: false,
            loop_count: 0,
            play_rate: 1.0,
            start_time: 0.0,
            random_start_time: false,
            pause_at_end: false,
            finish_completion_state_override: false,
        }
    }
}

/// Full-featured runtime sequence player matching UE 6 UMovieSceneSequencePlayer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSequencePlayer {
    pub sequence: Option<UMovieSceneSequence>,
    pub playback_settings: FMovieSceneSequencePlaybackSettings,
    pub status: EMovieScenePlayerStatus,
    pub reverse_playback: bool,
    pub start_time: FFrameNumber,
    pub duration_frames: i32,
    pub duration_sub_frames: f32,
    pub current_num_loops: i32,
    pub time_controller: FMovieSceneTimeController,
    pub spawn_register: FMovieSceneSpawnRegister,
}

impl UMovieSceneSequencePlayer {
    /// Initialize player bounds and frame rate from `sequence`.
    pub fn initialize(
        &mut self,
        sequence: UMovieSceneSequence,
        settings: FMovieSceneSequencePlaybackSettings,
    ) {
        let range = sequence.movie_scene.playback_range;
        let rate = sequence.movie_scene.tick_resolution;
        self.start_time = range.lower;
        self.duration_frames = range.size();
        self.playback_settings = settings;
        self.time_controller = FMovieSceneTimeController {
            current_time: FFrameTime::from_frame(range.lower.0),
            display_rate: rate,
            play_rate: self.playback_settings.play_rate as f64,
            status: EMovieScenePlayerStatus::Stopped,
            accumulated_seconds: 0.0,
        };
        self.sequence = Some(sequence);
    }

    /// Start forward playback from current position.
    pub fn play(&mut self) {
        self.reverse_playback = false;
        self.status = EMovieScenePlayerStatus::Playing;
        self.time_controller.start_playing(
            self.time_controller.current_time,
            self.time_controller.display_rate,
        );
    }

    /// Start reverse playback from current position.
    pub fn play_reverse(&mut self) {
        self.reverse_playback = true;
        self.status = EMovieScenePlayerStatus::Playing;
        self.time_controller.start_playing(
            self.time_controller.current_time,
            self.time_controller.display_rate,
        );
    }

    /// Pause playback preserving current time.
    pub fn pause(&mut self) {
        self.status = EMovieScenePlayerStatus::Paused;
        self.time_controller.status = EMovieScenePlayerStatus::Paused;
    }

    /// Stop playback and rewind to start frame.
    pub fn stop(&mut self) {
        self.status = EMovieScenePlayerStatus::Stopped;
        self.time_controller.stop_playing();
        self.time_controller.current_time = FFrameTime::from_frame(self.start_time.0);
        self.current_num_loops = 0;
    }

    /// Advance playback by `delta_seconds`, handling looping and end-of-range clamping.
    pub fn update(&mut self, delta_seconds: f32) -> FFrameTime {
        if self.status != EMovieScenePlayerStatus::Playing {
            return self.time_controller.current_time;
        }
        let signed_rate = if self.reverse_playback {
            -self.playback_settings.play_rate
        } else {
            self.playback_settings.play_rate
        };
        let mut next = self.time_controller.tick(delta_seconds, signed_rate);
        let start_f = self.start_time.0 as f64;
        let end_f = (self.start_time.0 + self.duration_frames.max(0)) as f64;
        if self.duration_frames > 0 {
            let hit_end = (!self.reverse_playback && next.as_decimal() >= end_f)
                || (self.reverse_playback && next.as_decimal() <= start_f);
            if hit_end {
                let infinite_loop = self.playback_settings.loop_count < 0;
                if infinite_loop || self.current_num_loops < self.playback_settings.loop_count {
                    self.current_num_loops += 1;
                    let wrapped = if self.reverse_playback {
                        end_f
                    } else {
                        start_f
                    };
                    next = FFrameTime::from_decimal(wrapped);
                    self.time_controller.current_time = next;
                } else {
                    let clamped = next.as_decimal().clamp(start_f, end_f);
                    next = FFrameTime::from_decimal(clamped);
                    self.time_controller.current_time = next;
                    if self.playback_settings.pause_at_end {
                        self.pause();
                    } else {
                        self.status = EMovieScenePlayerStatus::Stopped;
                        self.time_controller.stop_playing();
                    }
                }
            }
        }
        next
    }

    /// Return current playback position in seconds.
    pub fn get_current_time_seconds(&self) -> f64 {
        let rate: FFrameRate = self.time_controller.display_rate;
        rate.as_seconds(self.time_controller.current_time)
    }
}

impl IMovieScenePlayer for UMovieSceneSequencePlayer {
    /// Return current player status.
    fn get_playback_status(&self) -> EMovieScenePlayerStatus {
        self.status
    }

    /// Set player status.
    fn set_playback_status(&mut self, status: EMovieScenePlayerStatus) {
        self.status = status;
    }

    /// Borrow spawn register.
    fn get_spawn_register(&self) -> &FMovieSceneSpawnRegister {
        &self.spawn_register
    }

    /// Mutably borrow spawn register.
    fn get_spawn_register_mut(&mut self) -> &mut FMovieSceneSpawnRegister {
        &mut self.spawn_register
    }
}

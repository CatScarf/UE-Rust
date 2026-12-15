/// Tick rate and frame conversion for a Quartz clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FQuartzClockTickRate {
    pub tick_rate: f32,
    pub samples_per_tick: f64,
}

impl Default for FQuartzClockTickRate {
    /// Create a quarter-note rate at 120 beats per second.
    fn default() -> Self {
        Self {
            tick_rate: 2.0,
            samples_per_tick: 24000.0,
        }
    }
}

impl FQuartzClockTickRate {
    /// Return the tick rate in beats per second.
    pub fn get_tick_rate(&self) -> f32 {
        self.tick_rate
    }

    /// Return the audio frames per tick.
    pub fn get_samples_per_tick(&self) -> f64 {
        self.samples_per_tick
    }
}

/// Musical time signature used to count bars and beats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FQuartzTimeSignature {
    pub num_beats: i32,
    pub beat_type: i32,
}

impl Default for FQuartzTimeSignature {
    /// Create a 4/4 time signature.
    fn default() -> Self {
        Self {
            num_beats: 4,
            beat_type: 4,
        }
    }
}

/// Cached transport position of a Quartz clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FQuartzTransportTimeStamp {
    pub bars: i32,
    pub beat: i32,
    pub beat_fraction: f32,
    pub seconds: f64,
}

/// Simplified Quartz transport clock with metronome beat counting.
#[derive(Clone, Debug)]
pub struct FQuartzClock {
    pub name: String,
    pub tick_rate: FQuartzClockTickRate,
    pub time_signature: FQuartzTimeSignature,
    pub sample_rate: f32,
    pub b_is_running: bool,
    pub b_is_paused: bool,
    pub b_shutdown: bool,
    pub run_time_seconds: f64,
    pub beat_count: f64,
    pub timestamp: FQuartzTransportTimeStamp,
    pub pending_event_count: usize,
    pub tick_delay_frames: i32,
}

impl FQuartzClock {
    /// Create a running clock with an initial sample rate.
    pub fn new(
        name: &str,
        tick_rate: FQuartzClockTickRate,
        time_signature: FQuartzTimeSignature,
        sample_rate: f32,
    ) -> Self {
        let mut clock = Self {
            name: name.to_string(),
            tick_rate,
            time_signature,
            sample_rate,
            b_is_running: true,
            b_is_paused: false,
            b_shutdown: false,
            run_time_seconds: 0.0,
            beat_count: 0.0,
            timestamp: FQuartzTransportTimeStamp::default(),
            pending_event_count: 0,
            tick_delay_frames: 0,
        };
        clock.update_timestamp();
        clock
    }

    /// Change the tick rate and recompute frames per tick.
    pub fn change_tick_rate(&mut self, new_tick_rate: FQuartzClockTickRate, num_frames_left: i32) {
        self.tick_rate = new_tick_rate;
        self.tick_rate.samples_per_tick =
            self.tick_rate.samples_per_tick.max(0.0) + num_frames_left.max(0) as f64;
    }

    /// Change the musical time signature.
    pub fn change_time_signature(&mut self, new_time_signature: FQuartzTimeSignature) {
        self.time_signature = new_time_signature;
        self.update_timestamp();
    }

    /// Resume playback.
    pub fn resume(&mut self) {
        self.b_is_running = true;
        self.b_is_paused = false;
    }

    /// Pause playback without resetting the transport.
    pub fn pause(&mut self) {
        self.b_is_paused = true;
    }

    /// Restart the transport and optionally pause immediately.
    pub fn restart(&mut self, pause_after: bool) {
        self.run_time_seconds = 0.0;
        self.beat_count = 0.0;
        self.timestamp = FQuartzTransportTimeStamp::default();
        self.b_is_running = true;
        self.b_is_paused = pause_after;
    }

    /// Stop the clock and clear pending events.
    pub fn stop(&mut self, cancel_pending_events: bool) {
        self.b_is_running = false;
        self.b_is_paused = true;
        if cancel_pending_events {
            self.pending_event_count = 0;
        }
    }

    /// Update the mixer sample rate used to translate frames into time.
    pub fn set_sample_rate(&mut self, new_sample_rate: f32) {
        self.sample_rate = new_sample_rate;
    }

    /// Reset the transport and optionally schedule a reset delay.
    pub fn reset_transport(&mut self, num_frames_to_tick_before_reset: i32) {
        self.tick_delay_frames = num_frames_to_tick_before_reset.max(0);
        self.timestamp = FQuartzTransportTimeStamp::default();
        self.run_time_seconds = 0.0;
        self.beat_count = 0.0;
    }

    /// Add extra frames to the next tick delay.
    pub fn add_to_tick_delay(&mut self, num_frames_of_delay_to_add: i32) {
        self.tick_delay_frames = self
            .tick_delay_frames
            .saturating_add(num_frames_of_delay_to_add.max(0));
    }

    /// Replace the next tick delay.
    pub fn set_tick_delay(&mut self, num_frames_of_delay: i32) {
        self.tick_delay_frames = num_frames_of_delay.max(0);
    }

    /// Shut the clock down and clear pending events.
    pub fn shutdown(&mut self) {
        self.b_shutdown = true;
        self.b_is_running = false;
        self.pending_event_count = 0;
    }

    /// Return the current tick rate.
    pub fn get_tick_rate(&self) -> FQuartzClockTickRate {
        self.tick_rate
    }

    /// Return the clock name.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// Return whether any quantized events are pending.
    pub fn has_pending_events(&self) -> bool {
        self.pending_event_count > 0
    }

    /// Return the pending quantized event count.
    pub fn num_pending_events(&self) -> i32 {
        self.pending_event_count as i32
    }

    /// Return whether the clock is running and not paused.
    pub fn is_running(&self) -> bool {
        self.b_is_running && !self.b_is_paused && !self.b_shutdown
    }

    /// Return the current transport timestamp.
    pub fn get_current_timestamp(&self) -> FQuartzTransportTimeStamp {
        self.timestamp
    }

    /// Return total transport elapsed seconds.
    pub fn get_estimated_run_time(&self) -> f32 {
        self.run_time_seconds as f32
    }

    /// Advance the clock by one sample-accurate tick span in frames.
    pub fn tick(&mut self, in_num_frames_until_next_tick: i32) {
        if !self.is_running() || self.sample_rate <= 0.0 {
            return;
        }
        let mut frames = in_num_frames_until_next_tick.max(0);
        if self.tick_delay_frames > 0 {
            let consumed = frames.min(self.tick_delay_frames);
            self.tick_delay_frames -= consumed;
            frames -= consumed;
        }
        if frames > 0 {
            let delta_seconds = frames as f64 / self.sample_rate as f64;
            self.advance_time(delta_seconds);
        }
    }

    /// Advance the clock using a wall-clock delta without an audio device.
    pub fn low_resolution_tick(&mut self, in_delta_time_seconds: f32) {
        if !self.is_running() || self.b_shutdown {
            return;
        }
        self.advance_time(in_delta_time_seconds.max(0.0) as f64);
    }

    /// Advance transport time, beat count and cached timestamp.
    fn advance_time(&mut self, delta_seconds: f64) {
        self.run_time_seconds += delta_seconds;
        self.beat_count = self.run_time_seconds * self.tick_rate.tick_rate as f64;
        self.update_timestamp();
    }

    /// Recompute bars, beat and fractional beat from the beat count.
    fn update_timestamp(&mut self) {
        let beats_per_bar = self.time_signature.num_beats.max(1) as f64;
        self.timestamp.seconds = self.run_time_seconds;
        let bars = (self.beat_count / beats_per_bar).floor();
        let beat = (self.beat_count - bars * beats_per_bar).floor();
        let fraction = self.beat_count - bars * beats_per_bar - beat;
        self.timestamp.bars = bars as i32;
        self.timestamp.beat = beat as i32;
        self.timestamp.beat_fraction = fraction as f32;
    }
}

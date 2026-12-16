use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub const NUM_QUARTZ_QUANTIZATIONS: usize = 18;
pub const HEADLESS_CLOCK_SAMPLE_RATE: f64 = 100_000.0;

/// Quantization boundary grid used by Quartz clocks and commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EQuartzCommandQuantization {
    Bar,
    Beat,
    ThirtySecondNote,
    SixteenthNote,
    EighthNote,
    QuarterNote,
    HalfNote,
    WholeNote,
    DottedSixteenthNote,
    DottedEighthNote,
    DottedQuarterNote,
    DottedHalfNote,
    DottedWholeNote,
    SixteenthNoteTriplet,
    EighthNoteTriplet,
    QuarterNoteTriplet,
    HalfNoteTriplet,
    Tick,
    Count,
    None,
}

impl EQuartzCommandQuantization {
    /// Return the zero-based table slot for grid quantizations below `Count`.
    pub fn as_index(self) -> Option<usize> {
        let index = match self {
            Self::Bar => 0,
            Self::Beat => 1,
            Self::ThirtySecondNote => 2,
            Self::SixteenthNote => 3,
            Self::EighthNote => 4,
            Self::QuarterNote => 5,
            Self::HalfNote => 6,
            Self::WholeNote => 7,
            Self::DottedSixteenthNote => 8,
            Self::DottedEighthNote => 9,
            Self::DottedQuarterNote => 10,
            Self::DottedHalfNote => 11,
            Self::DottedWholeNote => 12,
            Self::SixteenthNoteTriplet => 13,
            Self::EighthNoteTriplet => 14,
            Self::QuarterNoteTriplet => 15,
            Self::HalfNoteTriplet => 16,
            Self::Tick => 17,
            Self::Count | Self::None => return None,
        };
        Some(index)
    }

    /// Reconstruct a grid quantization variant from its zero-based slot.
    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Bar),
            1 => Some(Self::Beat),
            2 => Some(Self::ThirtySecondNote),
            3 => Some(Self::SixteenthNote),
            4 => Some(Self::EighthNote),
            5 => Some(Self::QuarterNote),
            6 => Some(Self::HalfNote),
            7 => Some(Self::WholeNote),
            8 => Some(Self::DottedSixteenthNote),
            9 => Some(Self::DottedEighthNote),
            10 => Some(Self::DottedQuarterNote),
            11 => Some(Self::DottedHalfNote),
            12 => Some(Self::DottedWholeNote),
            13 => Some(Self::SixteenthNoteTriplet),
            14 => Some(Self::EighthNoteTriplet),
            15 => Some(Self::QuarterNoteTriplet),
            16 => Some(Self::HalfNoteTriplet),
            17 => Some(Self::Tick),
            _ => None,
        }
    }

    /// Return the UE display label matching upstream log formatting.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bar => "Bar",
            Self::Beat => "Beat",
            Self::ThirtySecondNote | Self::Tick => "ThirtySecondNote",
            Self::SixteenthNote => "SixteenthNote",
            Self::EighthNote => "EighthNote",
            Self::QuarterNote => "QuarterNote",
            Self::HalfNote => "HalfNote",
            Self::WholeNote | Self::DottedWholeNote => "WholeNote",
            Self::DottedSixteenthNote => "DottedSixteenthNote",
            Self::DottedEighthNote => "DottedEighthNote",
            Self::DottedQuarterNote => "DottedQuarterNote",
            Self::DottedHalfNote => "DottedHalfNote",
            Self::SixteenthNoteTriplet => "SixteenthNoteTriplet",
            Self::EighthNoteTriplet => "EighthNoteTriplet",
            Self::QuarterNoteTriplet => "QuarterNoteTriplet",
            Self::HalfNoteTriplet => "HalfNoteTriplet",
            Self::None => "None",
            Self::Count => "",
        }
    }
}

/// Time signature denominator note values supported by Quartz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EQuartzTimeSignatureQuantization {
    HalfNote,
    QuarterNote,
    EighthNote,
    SixteenthNote,
    ThirtySecondNote,
    Count,
}

/// Convert a time signature denominator into the matching command quantization.
pub fn time_signature_quantization_to_command_quantization(
    beat_type: EQuartzTimeSignatureQuantization,
) -> EQuartzCommandQuantization {
    match beat_type {
        EQuartzTimeSignatureQuantization::HalfNote => EQuartzCommandQuantization::HalfNote,
        EQuartzTimeSignatureQuantization::QuarterNote => EQuartzCommandQuantization::QuarterNote,
        EQuartzTimeSignatureQuantization::EighthNote => EQuartzCommandQuantization::EighthNote,
        EQuartzTimeSignatureQuantization::SixteenthNote => {
            EQuartzCommandQuantization::SixteenthNote
        }
        EQuartzTimeSignatureQuantization::ThirtySecondNote => {
            EQuartzCommandQuantization::ThirtySecondNote
        }
        EQuartzTimeSignatureQuantization::Count => EQuartzCommandQuantization::Count,
    }
}

/// Reference frame from which a quantization boundary multiplier is counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EQuarztQuantizationReference {
    BarRelative,
    TransportRelative,
    CurrentTimeRelative,
    Count,
}

impl EQuarztQuantizationReference {
    /// Return the UE label used in diagnostic boundary strings.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BarRelative => "BarRelative",
            Self::TransportRelative => "TransportRelative",
            Self::CurrentTimeRelative => "CurrentTimeRelative",
            Self::Count => "",
        }
    }
}

/// Delegate category dispatched across the Quartz cross-thread queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EQuartzDelegateType {
    MetronomeTick,
    CommandEvent,
    Count,
}

/// Non-uniform pulse override segment used in odd time signatures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FQuartzPulseOverrideStep {
    pub number_of_pulses: i32,
    pub pulse_duration: EQuartzCommandQuantization,
}

impl Default for FQuartzPulseOverrideStep {
    /// Create a single-pulse default beat override step.
    fn default() -> Self {
        Self {
            number_of_pulses: 1,
            pulse_duration: EQuartzCommandQuantization::Beat,
        }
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

impl FQuartzTimeSignature {
    /// Build a time signature from a beat count and UE denominator enum.
    pub fn from_quantization(num_beats: i32, beat_type: EQuartzTimeSignatureQuantization) -> Self {
        let denom = match beat_type {
            EQuartzTimeSignatureQuantization::HalfNote => 2,
            EQuartzTimeSignatureQuantization::QuarterNote => 4,
            EQuartzTimeSignatureQuantization::EighthNote => 8,
            EQuartzTimeSignatureQuantization::SixteenthNote => 16,
            EQuartzTimeSignatureQuantization::ThirtySecondNote => 32,
            EQuartzTimeSignatureQuantization::Count => 4,
        };
        Self {
            num_beats,
            beat_type: denom,
        }
    }

    /// Return the UE time signature quantization corresponding to `beat_type`.
    pub fn beat_type_quantization(&self) -> EQuartzTimeSignatureQuantization {
        match self.beat_type {
            2 => EQuartzTimeSignatureQuantization::HalfNote,
            4 => EQuartzTimeSignatureQuantization::QuarterNote,
            8 => EQuartzTimeSignatureQuantization::EighthNote,
            16 => EQuartzTimeSignatureQuantization::SixteenthNote,
            32 => EQuartzTimeSignatureQuantization::ThirtySecondNote,
            _ => EQuartzTimeSignatureQuantization::QuarterNote,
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

impl FQuartzTransportTimeStamp {
    /// Return whether bars, beats, and fractional beat are all at transport origin.
    pub fn is_zero(&self) -> bool {
        self.bars == 0 && self.beat == 0 && self.beat_fraction.abs() < 1.0e-6
    }

    /// Reset bars, beats, and fractional beat while leaving elapsed seconds intact.
    pub fn reset(&mut self) {
        self.bars = 0;
        self.beat = 0;
        self.beat_fraction = 0.0;
    }
}

/// Settings used to construct or reconfigure a Quartz clock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FQuartzClockSettings {
    pub time_signature: FQuartzTimeSignature,
    pub b_ignore_level_change: bool,
    pub pulse_overrides: Vec<FQuartzPulseOverrideStep>,
}

/// Tick rate and frame conversion for a Quartz clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FQuartzClockTickRate {
    pub tick_rate: f32,
    pub samples_per_tick: f64,
}

impl Default for FQuartzClockTickRate {
    /// Create a default quarter-note rate matching UE's initial 60 BPM clock seed.
    fn default() -> Self {
        Self::from_bpm(60.0, 44_100.0)
    }
}

impl FQuartzClockTickRate {
    /// Construct a tick rate from quarter-note BPM at a specific sample rate.
    pub fn from_bpm(bpm: f64, sample_rate: f64) -> Self {
        let mut rate = Self {
            tick_rate: 1.0,
            samples_per_tick: 1.0,
        };
        rate.set_beats_per_minute(bpm, sample_rate);
        rate
    }

    /// Return the tick rate in ticks per second.
    pub fn get_tick_rate(&self) -> f32 {
        self.tick_rate
    }

    /// Return the audio frames per 1/32nd-note tick.
    pub fn get_samples_per_tick(&self) -> f64 {
        self.samples_per_tick
    }

    /// Return the audio frames per 1/32nd-note tick (UE `GetFramesPerTick`).
    pub fn get_frames_per_tick(&self) -> f64 {
        self.samples_per_tick
    }

    /// Update the tick rate from an explicit frame count per tick at `sample_rate`.
    pub fn set_frames_per_tick(&mut self, in_new_frames_per_tick: i32, sample_rate: f64) {
        self.samples_per_tick = in_new_frames_per_tick.max(1) as f64;
        self.recalculate_from_frames_per_tick(sample_rate);
    }

    /// Update the tick rate from milliseconds per tick at `sample_rate`.
    pub fn set_milliseconds_per_tick(&mut self, ms_per_tick: f64, sample_rate: f64) {
        let sr = sample_rate.max(1.0);
        self.samples_per_tick = ((ms_per_tick * sr) / 1000.0).max(1.0);
        self.recalculate_from_frames_per_tick(sr);
    }

    /// Update the tick rate from seconds per tick at `sample_rate`.
    pub fn set_seconds_per_tick(&mut self, seconds_per_tick: f64, sample_rate: f64) {
        self.set_milliseconds_per_tick(seconds_per_tick * 1000.0, sample_rate);
    }

    /// Update the tick rate from 1/32nd notes per minute at `sample_rate`.
    pub fn set_thirty_second_notes_per_minute(&mut self, tsnpm: f64, sample_rate: f64) {
        let sr = sample_rate.max(1.0);
        let safe_rate = tsnpm.max(1.0e-6);
        self.samples_per_tick = ((60.0 * sr) / safe_rate).max(1.0);
        self.recalculate_from_frames_per_tick(sr);
    }

    /// Update the tick rate from quarter-note beats per minute at `sample_rate`.
    pub fn set_beats_per_minute(&mut self, bpm: f64, sample_rate: f64) {
        let sr = sample_rate.max(1.0);
        let safe_bpm = bpm.max(1.0e-6);
        self.samples_per_tick = ((7.5 * sr) / safe_bpm).max(1.0);
        self.recalculate_from_frames_per_tick(sr);
    }

    /// Rescale `samples_per_tick` when changing from `old_sample_rate` to `new_sample_rate`.
    pub fn set_sample_rate_scaled(&mut self, old_sample_rate: f64, new_sample_rate: f64) {
        let old_sr = old_sample_rate.max(1.0);
        let new_sr = new_sample_rate.max(1.0);
        self.samples_per_tick = ((new_sr / old_sr) * self.samples_per_tick).max(1.0);
        self.recalculate_from_frames_per_tick(new_sr);
    }

    /// Recompute `tick_rate` (ticks/sec) from `samples_per_tick` and `sample_rate`.
    fn recalculate_from_frames_per_tick(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(1.0);
        let frames = self.samples_per_tick.max(1.0);
        self.tick_rate = (sr / frames) as f32;
    }

    /// Return seconds per tick at `sample_rate`.
    pub fn get_seconds_per_tick(&self, sample_rate: f64) -> f64 {
        self.samples_per_tick / sample_rate.max(1.0)
    }

    /// Return milliseconds per tick at `sample_rate`.
    pub fn get_milliseconds_per_tick(&self, sample_rate: f64) -> f64 {
        self.get_seconds_per_tick(sample_rate) * 1000.0
    }

    /// Return 1/32nd notes per minute at `sample_rate`.
    pub fn get_thirty_second_notes_per_minute(&self, sample_rate: f64) -> f64 {
        (60.0 * sample_rate.max(1.0)) / self.samples_per_tick.max(1.0)
    }

    /// Return quarter-note beats per minute at `sample_rate`.
    pub fn get_beats_per_minute(&self, sample_rate: f64) -> f64 {
        self.get_thirty_second_notes_per_minute(sample_rate) / 8.0
    }

    /// Return audio frames spanned by one occurrence of `duration`.
    pub fn get_frames_per_duration(&self, duration: EQuartzCommandQuantization) -> f64 {
        let f = self.samples_per_tick;
        let dotted_16th = f * 3.0;
        let triplet_16th = 4.0 * f / 3.0;
        match duration {
            EQuartzCommandQuantization::None | EQuartzCommandQuantization::Count => 0.0,
            EQuartzCommandQuantization::Tick | EQuartzCommandQuantization::ThirtySecondNote => f,
            EQuartzCommandQuantization::SixteenthNote => f * 2.0,
            EQuartzCommandQuantization::EighthNote => f * 4.0,
            EQuartzCommandQuantization::Beat | EQuartzCommandQuantization::QuarterNote => f * 8.0,
            EQuartzCommandQuantization::HalfNote => f * 16.0,
            EQuartzCommandQuantization::Bar | EQuartzCommandQuantization::WholeNote => f * 32.0,
            EQuartzCommandQuantization::DottedSixteenthNote => dotted_16th,
            EQuartzCommandQuantization::DottedEighthNote => dotted_16th * 2.0,
            EQuartzCommandQuantization::DottedQuarterNote => dotted_16th * 4.0,
            EQuartzCommandQuantization::DottedHalfNote => dotted_16th * 8.0,
            EQuartzCommandQuantization::DottedWholeNote => dotted_16th * 16.0,
            EQuartzCommandQuantization::SixteenthNoteTriplet => triplet_16th,
            EQuartzCommandQuantization::EighthNoteTriplet => triplet_16th * 2.0,
            EQuartzCommandQuantization::QuarterNoteTriplet => triplet_16th * 4.0,
            EQuartzCommandQuantization::HalfNoteTriplet => triplet_16th * 8.0,
        }
    }

    /// Return audio frames spanned by one time-signature denominator unit.
    pub fn get_frames_per_ts_duration(&self, duration: EQuartzTimeSignatureQuantization) -> f64 {
        self.get_frames_per_duration(time_signature_quantization_to_command_quantization(
            duration,
        ))
    }

    /// Return whether `samples_per_tick` meets the minimum frame resolution threshold.
    pub fn is_valid(&self, threshold: i32) -> bool {
        self.samples_per_tick >= threshold.max(1) as f64
    }

    /// Check whether two tick rates represent the same frame period across sample rates.
    pub fn is_same_tick_rate(&self, other: &Self, self_sr: f64, other_sr: f64) -> bool {
        let mut temp = *other;
        if (self_sr - other_sr).abs() > 1.0e-6 {
            temp.set_sample_rate_scaled(other_sr, self_sr);
        }
        (self.samples_per_tick - temp.samples_per_tick).abs() < 1.0e-6
    }
}

/// Target musical boundary and scheduling behavior for a quantized command.
#[derive(Clone, Debug, PartialEq)]
pub struct FQuartzQuantizationBoundary {
    pub quantization: EQuartzCommandQuantization,
    pub multiplier: f32,
    pub counting_reference_point: EQuarztQuantizationReference,
    pub b_fire_on_clock_start: bool,
    pub b_cancel_command_if_clock_is_not_running: bool,
    pub b_reset_clock_on_queued: bool,
    pub b_resume_clock_on_queued: bool,
}

impl Default for FQuartzQuantizationBoundary {
    /// Create a default `None` boundary matching UE 6 `FQuartzQuantizationBoundary()`.
    fn default() -> Self {
        Self::new(
            EQuartzCommandQuantization::None,
            1.0,
            EQuarztQuantizationReference::BarRelative,
            true,
        )
    }
}

impl FQuartzQuantizationBoundary {
    /// Construct a quantization boundary matching UE's four-argument constructor.
    pub fn new(
        quantization: EQuartzCommandQuantization,
        multiplier: f32,
        counting_reference_point: EQuarztQuantizationReference,
        b_fire_on_clock_start: bool,
    ) -> Self {
        Self {
            quantization,
            multiplier,
            counting_reference_point,
            b_fire_on_clock_start,
            b_cancel_command_if_clock_is_not_running: false,
            b_reset_clock_on_queued: false,
            b_resume_clock_on_queued: false,
        }
    }

    /// Format the boundary configuration for Quartz debug logging.
    pub fn description(&self) -> String {
        format!(
            "Quant:({}) - Mult:({:.6}) - Ref:({})",
            self.quantization.as_str(),
            self.multiplier,
            self.counting_reference_point.as_str()
        )
    }
}

/// Metronome event payload dispatched from a clock to subscribed listeners.
#[derive(Clone, Debug, PartialEq)]
pub struct FQuartzMetronomeDelegateData {
    pub bar: i32,
    pub beat: i32,
    pub beat_fraction: f32,
    pub quantization: EQuartzCommandQuantization,
    pub clock_name: String,
    pub frame_offset: i32,
}

/// Cross-thread queue receiving metronome notifications for one subscriber handle.
#[derive(Default)]
pub struct FQuartzMetronomeEventSink {
    pub events: Mutex<VecDeque<FQuartzMetronomeDelegateData>>,
}

impl FQuartzMetronomeEventSink {
    /// Push one metronome notification for consumption on the listener thread.
    pub fn push(&self, data: FQuartzMetronomeDelegateData) {
        let mut guard = self.events.lock().unwrap_or_else(|p| p.into_inner());
        guard.push_back(data);
    }

    /// Drain all buffered metronome notifications in arrival order.
    pub fn drain(&self) -> Vec<FQuartzMetronomeDelegateData> {
        let mut guard = self.events.lock().unwrap_or_else(|p| p.into_inner());
        guard.drain(..).collect()
    }
}

/// Shared pointer identity used to subscribe and unsubscribe a listener cleanly.
pub type MetronomeCommandQueuePtr = Arc<FQuartzMetronomeEventSink>;

/// Sample-accurate musical metronome tracking bars, beats, odd meters, and subscribers.
#[derive(Clone, Debug)]
pub struct FQuartzMetronome {
    clock_name: String,
    current_time_stamp: FQuartzTransportTimeStamp,
    current_time_signature: FQuartzTimeSignature,
    pulse_overrides: Vec<FQuartzPulseOverrideStep>,
    current_tick_rate: FQuartzClockTickRate,
    sample_rate: f64,
    musical_durations_in_frames: [f64; NUM_QUARTZ_QUANTIZATIONS],
    frames_left_in_musical_duration: [f64; NUM_QUARTZ_QUANTIZATIONS],
    pulse_durations: Vec<f64>,
    pulse_duration_index: i32,
    time_since_start: f64,
    listener_flags: u32,
    last_tick_counter: u64,
    subscriptions: [Vec<MetronomeCommandQueuePtr>; NUM_QUARTZ_QUANTIZATIONS],
}

impl FQuartzMetronome {
    /// Construct a metronome for `clock_name` with the specified time signature.
    pub fn new(
        clock_name: &str,
        time_signature: FQuartzTimeSignature,
        pulse_overrides: Vec<FQuartzPulseOverrideStep>,
        sample_rate: f64,
    ) -> Self {
        let sr = sample_rate.max(1.0);
        let tick_rate = FQuartzClockTickRate::from_bpm(60.0, sr);
        let mut metronome = Self {
            clock_name: clock_name.to_string(),
            current_time_stamp: FQuartzTransportTimeStamp::default(),
            current_time_signature: time_signature,
            pulse_overrides,
            current_tick_rate: tick_rate,
            sample_rate: sr,
            musical_durations_in_frames: [0.0; NUM_QUARTZ_QUANTIZATIONS],
            frames_left_in_musical_duration: [0.0; NUM_QUARTZ_QUANTIZATIONS],
            pulse_durations: Vec::new(),
            pulse_duration_index: -1,
            time_since_start: 0.0,
            listener_flags: 0,
            last_tick_counter: 0,
            subscriptions: std::array::from_fn(|_| Vec::new()),
        };
        metronome.recalculate_durations();
        metronome
    }

    /// Advance the metronome by `num_samples` audio frames and dispatch boundary events.
    pub fn tick(&mut self, num_samples: i32, _frames_of_latency: i32) {
        self.last_tick_counter = self.last_tick_counter.saturating_add(1);
        let mut pending: [Vec<i32>; NUM_QUARTZ_QUANTIZATIONS] = std::array::from_fn(|_| Vec::new());
        for (slot, entry) in pending.iter_mut().enumerate() {
            let mut event_frame = self.frames_left_in_musical_duration[slot] as i32;
            self.frames_left_in_musical_duration[slot] -= num_samples as f64;
            if self.frames_left_in_musical_duration[slot] < 0.0 {
                self.collect_boundary_events(slot, &mut event_frame, entry);
            }
        }
        self.update_timestamp_from_events(num_samples, &pending);
        self.fire_events(&pending);
    }

    /// Accumulate wrapped boundary triggers within the current block for one slot.
    fn collect_boundary_events(
        &mut self,
        slot: usize,
        event_frame: &mut i32,
        out_frames: &mut Vec<i32>,
    ) {
        let is_odd_beat = slot == 1 && !self.pulse_durations.is_empty();
        if !is_odd_beat {
            let duration = self.musical_durations_in_frames[slot].max(1.0);
            loop {
                out_frames.push(*event_frame);
                *event_frame += duration as i32;
                self.frames_left_in_musical_duration[slot] += duration;
                if self.frames_left_in_musical_duration[slot] > 0.0 {
                    break;
                }
            }
            return;
        }
        loop {
            out_frames.push(*event_frame);
            self.pulse_duration_index =
                if self.pulse_duration_index + 1 >= self.pulse_durations.len() as i32 {
                    0
                } else {
                    self.pulse_duration_index + 1
                };
            let idx = self.pulse_duration_index as usize;
            *event_frame += self.musical_durations_in_frames[slot] as i32;
            self.frames_left_in_musical_duration[slot] += self.pulse_durations[idx];
            self.musical_durations_in_frames[slot] = self.pulse_durations[idx];
            if self.frames_left_in_musical_duration[slot] > 0.0 {
                break;
            }
        }
    }

    /// Update bars, beat, beat fraction, and elapsed seconds after counting events.
    fn update_timestamp_from_events(
        &mut self,
        num_samples: i32,
        pending: &[Vec<i32>; NUM_QUARTZ_QUANTIZATIONS],
    ) {
        if !pending[0].is_empty() {
            self.current_time_stamp.bars += 1;
            self.current_time_stamp.beat = 1;
        } else if !pending[1].is_empty() {
            self.current_time_stamp.beat += 1;
        }
        let beat_len = if !self.pulse_durations.is_empty() {
            let idx = self.pulse_duration_index.max(0) as usize % self.pulse_durations.len();
            self.pulse_durations[idx]
        } else {
            self.musical_durations_in_frames[1]
        };
        self.current_time_stamp.beat_fraction = if beat_len > 0.0 {
            1.0 - (self.frames_left_in_musical_duration[1] as f32 / beat_len as f32)
        } else {
            0.0
        };
        self.time_since_start += num_samples as f64 / self.sample_rate.max(1.0);
        self.current_time_stamp.seconds = self.time_since_start;
    }

    /// Dispatch triggered subdivision events to subscribed queues.
    fn fire_events(&self, pending: &[Vec<i32>; NUM_QUARTZ_QUANTIZATIONS]) {
        for (slot, frames) in pending.iter().enumerate() {
            if frames.is_empty() {
                continue;
            }
            let Some(quantization) = EQuartzCommandQuantization::from_index(slot) else {
                continue;
            };
            for subscriber in &self.subscriptions[slot] {
                for &frame_offset in frames {
                    subscriber.push(FQuartzMetronomeDelegateData {
                        bar: self.current_time_stamp.bars,
                        beat: self.current_time_stamp.beat,
                        beat_fraction: self.current_time_stamp.beat_fraction,
                        quantization,
                        clock_name: self.clock_name.clone(),
                        frame_offset,
                    });
                }
            }
        }
    }

    /// Scale countdown timers cleanly to a new tick rate starting `num_frames_left` ahead.
    pub fn set_tick_rate(&mut self, new_tick_rate: FQuartzClockTickRate, num_frames_left: i32) {
        let same_rate = (new_tick_rate.get_frames_per_tick()
            - self.current_tick_rate.get_frames_per_tick())
        .abs()
            < 1.0e-5;
        let initialized = self.musical_durations_in_frames[0] > 0.0;
        if same_rate && initialized {
            return;
        }
        let ratio = new_tick_rate.get_frames_per_tick()
            / self.current_tick_rate.get_frames_per_tick().max(1.0);
        let offset = num_frames_left as f64;
        for value in &mut self.frames_left_in_musical_duration {
            *value = offset + ratio * (*value - offset);
        }
        self.current_tick_rate = new_tick_rate;
        self.recalculate_durations();
    }

    /// Update sample rate while preserving tempo and scaling countdown frames.
    pub fn set_sample_rate(&mut self, new_sample_rate: f64) {
        let old_sr = self.sample_rate.max(1.0);
        let new_sr = new_sample_rate.max(1.0);
        self.current_tick_rate
            .set_sample_rate_scaled(old_sr, new_sr);
        self.sample_rate = new_sr;
        self.recalculate_durations();
    }

    /// Replace the active time signature and optional odd-meter pulse overrides.
    pub fn set_time_signature(
        &mut self,
        new_sig: FQuartzTimeSignature,
        pulse_overrides: Vec<FQuartzPulseOverrideStep>,
    ) {
        self.current_time_signature = new_sig;
        self.pulse_overrides = pulse_overrides;
        self.recalculate_durations();
    }

    /// Reset transport counters, pulse index, and countdown timers to zero.
    pub fn reset_transport(&mut self) {
        self.current_time_stamp.reset();
        self.frames_left_in_musical_duration.fill(0.0);
        self.time_since_start = 0.0;
        self.pulse_duration_index = -1;
    }

    /// Compute audio frames remaining until the next occurrence of `boundary`.
    pub fn get_frames_until_boundary(&self, mut boundary: FQuartzQuantizationBoundary) -> f64 {
        let Some(slot) = boundary.quantization.as_index() else {
            return 0.0;
        };
        if boundary.multiplier < 1.0 {
            boundary.multiplier = 1.0;
        }
        let mut frames = self.frames_left_in_musical_duration[slot];
        let mut num_durations_left = boundary.multiplier as i32 - 1;
        let is_simple = (boundary.multiplier - 1.0).abs() < 1.0e-5
            && boundary.counting_reference_point != EQuarztQuantizationReference::BarRelative;
        if self.current_time_stamp.is_zero() && !boundary.b_fire_on_clock_start {
            frames = self.musical_durations_in_frames[slot];
            if num_durations_left == 0 {
                return frames;
            }
        } else if is_simple || self.current_time_stamp.is_zero() {
            return frames;
        }
        num_durations_left = self.adjust_durations_for_reference(&mut boundary, num_durations_left);
        frames + self.accumulate_remaining_frames(&boundary, num_durations_left)
    }

    /// Adjust whole multiples left according to `CountingReferencePoint`.
    fn adjust_durations_for_reference(
        &self,
        boundary: &mut FQuartzQuantizationBoundary,
        mut num_durations_left: i32,
    ) -> i32 {
        match boundary.counting_reference_point {
            EQuarztQuantizationReference::CurrentTimeRelative => num_durations_left,
            EQuarztQuantizationReference::TransportRelative => {
                let mut current =
                    self.count_num_subdivisions_since_start(boundary.quantization) as i32;
                let mult_i = (boundary.multiplier as i32).max(1);
                if current >= mult_i {
                    current %= mult_i;
                }
                num_durations_left - current
            }
            EQuarztQuantizationReference::BarRelative => {
                let per_bar = self.count_num_subdivisions_per_bar(boundary.quantization);
                let occurred = self.count_num_subdivisions_since_bar_start(boundary.quantization);
                if per_bar < 1.0 && per_bar.abs() > 1.0e-6 {
                    let bars_remaining = (1.0 / per_bar) - (occurred - 1.0);
                    boundary.multiplier = bars_remaining;
                    boundary.quantization = EQuartzCommandQuantization::Bar;
                    num_durations_left = bars_remaining as i32 - 1;
                } else {
                    let per_bar_i = (per_bar as i32).max(1);
                    num_durations_left = (num_durations_left % per_bar_i) - occurred as i32;
                }
                if num_durations_left < 0 {
                    num_durations_left += per_bar as i32;
                }
                num_durations_left
            }
            EQuarztQuantizationReference::Count => num_durations_left,
        }
    }

    /// Sum frame durations across `num_durations_left` plus any fractional multiplier tail.
    fn accumulate_remaining_frames(
        &self,
        boundary: &FQuartzQuantizationBoundary,
        num_durations_left: i32,
    ) -> f64 {
        let fractional = boundary.multiplier.fract() as f64;
        if boundary.quantization == EQuartzCommandQuantization::Beat
            && !self.pulse_durations.is_empty()
        {
            let mut idx = self.pulse_duration_index.max(0) as usize % self.pulse_durations.len();
            let mut total = 0.0;
            for _ in 0..num_durations_left {
                idx = (idx + 1) % self.pulse_durations.len();
                total += self.pulse_durations[idx];
            }
            idx = (idx + 1) % self.pulse_durations.len();
            return total + fractional * self.pulse_durations[idx];
        }
        let slot = boundary.quantization.as_index().unwrap_or(0);
        let mult = num_durations_left as f64 + fractional;
        mult * self.musical_durations_in_frames[slot]
    }

    /// Return how many subdivisions of `subdivision` fit in a full bar.
    pub fn count_num_subdivisions_per_bar(&self, subdivision: EQuartzCommandQuantization) -> f32 {
        if subdivision == EQuartzCommandQuantization::Beat && !self.pulse_durations.is_empty() {
            return self.pulse_durations.len() as f32;
        }
        let Some(slot) = subdivision.as_index() else {
            return 0.0;
        };
        let denom = self.musical_durations_in_frames[slot];
        if denom > 0.0 {
            (self.musical_durations_in_frames[0] / denom) as f32
        } else {
            0.0
        }
    }

    /// Return how many subdivisions have elapsed since the start of the current bar.
    pub fn count_num_subdivisions_since_bar_start(
        &self,
        subdivision: EQuartzCommandQuantization,
    ) -> f32 {
        if subdivision == EQuartzCommandQuantization::Bar {
            return 0.0;
        }
        if subdivision == EQuartzCommandQuantization::Beat && !self.pulse_durations.is_empty() {
            return 1.0 + self.pulse_duration_index as f32;
        }
        let bar_len = self.musical_durations_in_frames[0];
        let bar_progress = if bar_len > 0.0 {
            1.0 - (self.frames_left_in_musical_duration[0] as f32 / bar_len as f32)
        } else {
            0.0
        };
        1.0 + bar_progress * self.count_num_subdivisions_per_bar(subdivision)
    }

    /// Return cumulative subdivisions elapsed since transport start.
    pub fn count_num_subdivisions_since_start(
        &self,
        subdivision: EQuartzCommandQuantization,
    ) -> f32 {
        let per_bar = self.count_num_subdivisions_per_bar(subdivision) as i32;
        let in_bar = self.count_num_subdivisions_since_bar_start(subdivision) as i32;
        ((self.current_time_stamp.bars - 1) * per_bar + in_bar) as f32
    }

    /// Fill normalized `[0..1)` phases for every grid subdivision duration.
    pub fn calculate_duration_phases(&self, out_phases: &mut [f32; NUM_QUARTZ_QUANTIZATIONS]) {
        for (slot, out) in out_phases.iter_mut().enumerate() {
            let len = self.musical_durations_in_frames[slot];
            *out = if len > 0.0 {
                1.0 - (self.frames_left_in_musical_duration[slot] as f32 / len as f32)
            } else {
                0.0
            };
        }
    }

    /// Recompute duration table in audio frames from current tempo and time signature.
    fn recalculate_durations(&mut self) {
        self.pulse_durations.clear();
        for slot in 0..NUM_QUARTZ_QUANTIZATIONS {
            if let Some(q) = EQuartzCommandQuantization::from_index(slot) {
                self.musical_durations_in_frames[slot] =
                    self.current_tick_rate.get_frames_per_duration(q);
            }
        }
        let beat_q = self.current_time_signature.beat_type_quantization();
        let beat_frames = self.current_tick_rate.get_frames_per_ts_duration(beat_q);
        let bar_len = self.current_time_signature.num_beats.max(1) as f64 * beat_frames;
        self.musical_durations_in_frames[0] = bar_len;
        self.musical_durations_in_frames[1] = beat_frames;
        if !self.pulse_overrides.is_empty() {
            self.rebuild_pulse_overrides(bar_len);
        }
    }

    /// Build non-uniform odd-meter beat durations bounded to `bar_len`.
    fn rebuild_pulse_overrides(&mut self, bar_len: f64) {
        let mut length_counter = 0.0;
        let mut step_len = 0.0;
        for step in &self.pulse_overrides {
            for _ in 0..step.number_of_pulses.max(0) {
                step_len = self
                    .current_tick_rate
                    .get_frames_per_duration(step.pulse_duration);
                length_counter += step_len;
                self.pulse_durations.push(step_len);
            }
        }
        if length_counter > bar_len || self.pulse_durations.is_empty() || step_len <= 0.0 {
            return;
        }
        while length_counter + step_len <= bar_len {
            self.pulse_durations.push(step_len);
            length_counter += step_len;
        }
        let first = self.pulse_durations[0];
        if self
            .pulse_durations
            .iter()
            .all(|v| (*v - first).abs() < 1.0e-5)
        {
            self.musical_durations_in_frames[1] = first;
            self.pulse_durations.clear();
        }
    }

    /// Subscribe a queue to receive notifications for one quantization boundary.
    pub fn subscribe_to_time_division(
        &mut self,
        queue: MetronomeCommandQueuePtr,
        quantization: EQuartzCommandQuantization,
    ) {
        let Some(slot) = quantization.as_index() else {
            return;
        };
        if !self.subscriptions[slot]
            .iter()
            .any(|q| Arc::ptr_eq(q, &queue))
        {
            self.subscriptions[slot].push(queue);
        }
        self.listener_flags |= 1 << slot;
    }

    /// Subscribe a queue to receive notifications for every quantization boundary.
    pub fn subscribe_to_all_time_divisions(&mut self, queue: MetronomeCommandQueuePtr) {
        for slot in 0..NUM_QUARTZ_QUANTIZATIONS {
            if !self.subscriptions[slot]
                .iter()
                .any(|q| Arc::ptr_eq(q, &queue))
            {
                self.subscriptions[slot].push(Arc::clone(&queue));
            }
            self.listener_flags |= 1 << slot;
        }
    }

    /// Unsubscribe a queue from a single quantization boundary.
    pub fn unsubscribe_from_time_division(
        &mut self,
        queue: &MetronomeCommandQueuePtr,
        quantization: EQuartzCommandQuantization,
    ) {
        let Some(slot) = quantization.as_index() else {
            return;
        };
        self.subscriptions[slot].retain(|q| !Arc::ptr_eq(q, queue));
        if self.subscriptions[slot].is_empty() {
            self.listener_flags &= !(1 << slot);
        }
    }

    /// Unsubscribe a queue from every quantization boundary.
    pub fn unsubscribe_from_all_time_divisions(&mut self, queue: &MetronomeCommandQueuePtr) {
        for (slot, list) in self.subscriptions.iter_mut().enumerate() {
            list.retain(|q| !Arc::ptr_eq(q, queue));
            if list.is_empty() {
                self.listener_flags &= !(1 << slot);
            }
        }
    }

    /// Borrow the active tick rate.
    pub fn get_tick_rate(&self) -> &FQuartzClockTickRate {
        &self.current_tick_rate
    }

    /// Return the sample rate driving frame conversions.
    pub fn get_sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Borrow the active time signature.
    pub fn get_time_signature(&self) -> &FQuartzTimeSignature {
        &self.current_time_signature
    }

    /// Borrow the active optional pulse overrides.
    pub fn get_pulse_overrides(&self) -> &[FQuartzPulseOverrideStep] {
        &self.pulse_overrides
    }

    /// Return the most recently computed transport timestamp.
    pub fn get_time_stamp(&self) -> FQuartzTransportTimeStamp {
        self.current_time_stamp
    }

    /// Return total elapsed run time in seconds since transport reset.
    pub fn get_time_since_start(&self) -> f64 {
        self.time_since_start
    }

    /// Return the monotonic tick counter captured at the last metronome update.
    pub fn get_last_tick_counter(&self) -> u64 {
        self.last_tick_counter
    }
}

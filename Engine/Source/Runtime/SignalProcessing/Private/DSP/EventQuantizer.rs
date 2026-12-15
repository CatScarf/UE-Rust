use crate::dsp;
use std::sync::Arc;

/// Quantization intervals supported by the event quantizer.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EEventQuantization {
    None = 0,
    Bars8 = 1,
    Bars4 = 2,
    Bars2 = 3,
    Bar = 4,
    HalfNote = 5,
    HalfNoteTriplet = 6,
    QuarterNote = 7,
    QuarterNoteTriplet = 8,
    EighthNote = 9,
    EighthNoteTriplet = 10,
    SixteenthNote = 11,
    SixteenthNoteTriplet = 12,
    ThirtySecondNote = 13,
    Count = 14,
}

impl EEventQuantization {
    /// Convert the enum variant to its array index.
    pub fn index(self) -> usize {
        self as usize
    }

    /// Convert an array index back to a quantization interval.
    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::None),
            1 => Some(Self::Bars8),
            2 => Some(Self::Bars4),
            3 => Some(Self::Bars2),
            4 => Some(Self::Bar),
            5 => Some(Self::HalfNote),
            6 => Some(Self::HalfNoteTriplet),
            7 => Some(Self::QuarterNote),
            8 => Some(Self::QuarterNoteTriplet),
            9 => Some(Self::EighthNote),
            10 => Some(Self::EighthNoteTriplet),
            11 => Some(Self::SixteenthNote),
            12 => Some(Self::SixteenthNoteTriplet),
            13 => Some(Self::ThirtySecondNote),
            _ => None,
        }
    }
}

/// Settings controlling timing and quantization of audio events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FEventQuantizationSettings {
    pub sample_rate: u32,
    pub num_channels: u32,
    pub beats_per_minute: f32,
    pub beats_per_bar: u32,
    pub global_quantization: EEventQuantization,
    pub beat_division: u16,
}

impl Default for FEventQuantizationSettings {
    /// Create the engine default quantization settings.
    fn default() -> Self {
        Self {
            sample_rate: 0,
            num_channels: 2,
            beats_per_minute: 90.0,
            beats_per_bar: 4,
            global_quantization: EEventQuantization::Bar,
            beat_division: 4,
        }
    }
}

/// Event listener notified when a quantization boundary fires.
pub trait IQuantizedEventListener {
    /// Handle one quantization event with its bar and beat position.
    fn on_event(&self, event_quantization_type: EEventQuantization, bars: i32, beat: f32);
}

/// User callback queued on one quantization state.
pub type FEventQuantizerEvent = Box<dyn FnMut(&mut FEventQuantizer, u32)>;

/// Timing state for one quantization interval.
struct FEventQuantizationState {
    frame_count: u32,
    event_frame_duration: u32,
    queued_events: Vec<FEventQuantizerEvent>,
    event_listeners: Vec<Arc<dyn IQuantizedEventListener>>,
}

impl FEventQuantizationState {
    /// Create an uninitialized quantization state.
    fn new() -> Self {
        Self {
            frame_count: 0,
            event_frame_duration: u32::MAX,
            queued_events: Vec::new(),
            event_listeners: Vec::new(),
        }
    }
}

/// Selects either the BPM notification state or one quantization state.
#[derive(Clone, Copy)]
enum EQuantizationStateRef {
    Bpm,
    Index(usize),
}

const NUM_QUANTIZATION_STATES: usize = EEventQuantization::Count as usize;

/// Quantizes queued events and listener notifications to musical timing.
pub struct FEventQuantizer {
    frame_count: u32,
    num_frames_per_bar: u32,
    num_frames_per_beat: u32,
    quantization_settings: FEventQuantizationSettings,
    event_quantization_for_settings_change: EEventQuantization,
    event_quantization_states: Vec<FEventQuantizationState>,
    bpm_quantization_state: FEventQuantizationState,
    b_quantization_settings_set: bool,
    b_reset_event_state: bool,
}

impl Default for FEventQuantizer {
    /// Create an event quantizer before any settings are applied.
    fn default() -> Self {
        Self {
            frame_count: 0,
            num_frames_per_bar: 0,
            num_frames_per_beat: 0,
            quantization_settings: FEventQuantizationSettings::default(),
            event_quantization_for_settings_change: EEventQuantization::Bar,
            event_quantization_states: (0..NUM_QUANTIZATION_STATES)
                .map(|_| FEventQuantizationState::new())
                .collect(),
            bpm_quantization_state: FEventQuantizationState::new(),
            b_quantization_settings_set: false,
            b_reset_event_state: false,
        }
    }
}

impl FEventQuantizer {
    /// Create an event quantizer before any settings are applied.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set and validate the quantization settings.
    pub fn set_quantization_settings(&mut self, in_settings: FEventQuantizationSettings) {
        if self.quantization_settings == in_settings {
            return;
        }
        if !self.b_quantization_settings_set {
            self.set_quantization_settings_internal(in_settings);
        } else {
            self.bpm_quantization_state
                .queued_events
                .push(Box::new(move |quantizer, _offset| {
                    quantizer.set_quantization_settings_internal(in_settings);
                }));
        }
    }

    /// Return the current quantization settings.
    pub fn get_quantization_settings(&self) -> &FEventQuantizationSettings {
        &self.quantization_settings
    }

    /// Set the BPM, applying it at the next quantization boundary.
    pub fn set_bpm(&mut self, in_bpm: f32) {
        if !self.b_quantization_settings_set
            || dsp::is_nearly_equal(self.quantization_settings.beats_per_minute, in_bpm)
        {
            return;
        }
        self.bpm_quantization_state
            .queued_events
            .push(Box::new(move |quantizer, _offset| {
                quantizer.set_bpm_internal(in_bpm);
                quantizer.b_reset_event_state = true;
            }));
    }

    /// Return the current BPM.
    pub fn get_bpm(&self) -> f32 {
        self.quantization_settings.beats_per_minute
    }

    /// Set the beat division, applying it at the next quantization boundary.
    pub fn set_beat_division(&mut self, in_beat_division: u16) {
        if self.quantization_settings.beat_division == in_beat_division {
            return;
        }
        self.bpm_quantization_state
            .queued_events
            .push(Box::new(move |quantizer, _offset| {
                quantizer.quantization_settings.beat_division =
                    round_up_to_power_of_two(in_beat_division);
                quantizer.set_bpm_internal(quantizer.quantization_settings.beats_per_minute);
                quantizer.b_reset_event_state = true;
            }));
    }

    /// Return the current beat division.
    pub fn get_beat_division(&self) -> u16 {
        self.quantization_settings.beat_division
    }

    /// Return elapsed playback time in seconds.
    pub fn get_playback_time_seconds(&self) -> f32 {
        self.frame_count as f32 / self.quantization_settings.sample_rate as f32
    }

    /// Return the duration of a number of bars and beats in frames.
    pub fn get_duration_in_frames(&self, num_bars: i32, num_beats: f32) -> u32 {
        let quantized_frames = self.quantization_settings.beats_per_bar as f32
            * num_bars as f32
            * self.num_frames_per_beat as f32;
        (quantized_frames + num_beats * self.num_frames_per_beat as f32) as u32
    }

    /// Notify listeners and queued events for the next audio block.
    pub fn notify_events(&mut self, num_frames: i32) {
        if !self.b_quantization_settings_set {
            return;
        }
        self.notify_event_for_state(
            EQuantizationStateRef::Bpm,
            EEventQuantization::Count,
            true,
            num_frames,
        );
        for state_index in 0..NUM_QUANTIZATION_STATES {
            if let Some(event_type) = EEventQuantization::from_index(state_index) {
                self.notify_event_for_state(
                    EQuantizationStateRef::Index(state_index),
                    event_type,
                    false,
                    num_frames,
                );
            }
        }
        if self.b_reset_event_state {
            self.b_reset_event_state = false;
            self.reset_event_state();
        }
        self.frame_count = self.frame_count.saturating_add(num_frames.max(0) as u32);
    }

    /// Queue a callback for one quantization interval.
    pub fn enqueue_event(
        &mut self,
        in_quantization: EEventQuantization,
        lambda: FEventQuantizerEvent,
    ) {
        if let Some(state) = self
            .event_quantization_states
            .get_mut(in_quantization.index())
        {
            state.queued_events.push(lambda);
        }
    }

    /// Register a listener for one quantization interval.
    pub fn register_listener_for_event(
        &mut self,
        in_listener: Arc<dyn IQuantizedEventListener>,
        in_quantization: EEventQuantization,
    ) {
        if in_quantization == EEventQuantization::None {
            return;
        }
        if let Some(state) = self
            .event_quantization_states
            .get_mut(in_quantization.index())
            && !state
                .event_listeners
                .iter()
                .any(|listener| Arc::ptr_eq(listener, &in_listener))
        {
            state.event_listeners.push(in_listener);
        }
    }

    /// Unregister a listener from every quantization interval.
    pub fn unregister_listener(&mut self, in_listener: &Arc<dyn IQuantizedEventListener>) {
        for state in &mut self.event_quantization_states {
            state
                .event_listeners
                .retain(|listener| !Arc::ptr_eq(listener, in_listener));
        }
    }

    /// Unregister a listener from one quantization interval.
    pub fn unregister_listener_for_event(
        &mut self,
        in_listener: &Arc<dyn IQuantizedEventListener>,
        in_quantization: EEventQuantization,
    ) {
        if let Some(state) = self
            .event_quantization_states
            .get_mut(in_quantization.index())
        {
            state
                .event_listeners
                .retain(|listener| !Arc::ptr_eq(listener, in_listener));
        }
    }

    /// Apply and cache validated quantization settings immediately.
    fn set_quantization_settings_internal(&mut self, in_settings: FEventQuantizationSettings) {
        self.quantization_settings = in_settings;
        self.quantization_settings.beats_per_bar = self.quantization_settings.beats_per_bar.max(1);
        let bpm_truncated = self.quantization_settings.beats_per_minute as u32;
        self.quantization_settings.beats_per_minute = bpm_truncated.max(1) as f32;
        self.quantization_settings.num_channels = self.quantization_settings.num_channels.max(1);
        self.quantization_settings.beat_division =
            round_up_to_power_of_two(self.quantization_settings.beat_division);
        self.set_bpm_internal(self.quantization_settings.beats_per_minute);
        if !self.b_quantization_settings_set && in_settings.sample_rate > 0 {
            self.b_quantization_settings_set = true;
            self.reset_event_state();
        } else {
            self.b_reset_event_state = true;
        }
    }

    /// Store the BPM without rescheduling event timing.
    fn set_bpm_internal(&mut self, in_bpm: f32) {
        self.quantization_settings.beats_per_minute = in_bpm;
    }

    /// Recompute event durations and trigger the next quantization event.
    fn reset_event_state(&mut self) {
        let quarter_note_time = 60.0 / self.quantization_settings.beats_per_minute.max(1.0);
        let beat_division = self.quantization_settings.beat_division as f32;
        let beat_time_seconds = 4.0 * quarter_note_time / beat_division.max(1.0);
        self.num_frames_per_beat =
            (beat_time_seconds * self.quantization_settings.sample_rate as f32) as u32;
        self.num_frames_per_bar =
            (self.quantization_settings.beats_per_bar * self.num_frames_per_beat).max(32);
        for state_index in 0..NUM_QUANTIZATION_STATES {
            let Some(quantization_type) = EEventQuantization::from_index(state_index) else {
                continue;
            };
            let event_frame_duration = match quantization_type {
                EEventQuantization::None => 1,
                EEventQuantization::Bars8 => self.num_frames_per_bar * 8,
                EEventQuantization::Bars4 => self.num_frames_per_bar * 4,
                EEventQuantization::Bars2 => self.num_frames_per_bar * 2,
                EEventQuantization::Bar => self.num_frames_per_bar,
                EEventQuantization::HalfNote => self.num_frames_per_bar / 2,
                EEventQuantization::HalfNoteTriplet => self.num_frames_per_bar / 3,
                EEventQuantization::QuarterNote => self.num_frames_per_beat,
                EEventQuantization::QuarterNoteTriplet => {
                    (self.num_frames_per_beat as f32 * 2.0 / 3.0) as u32
                }
                EEventQuantization::EighthNote => self.num_frames_per_beat / 2,
                EEventQuantization::EighthNoteTriplet => self.num_frames_per_beat / 3,
                EEventQuantization::SixteenthNote => self.num_frames_per_beat / 4,
                EEventQuantization::SixteenthNoteTriplet => self.num_frames_per_beat / 6,
                EEventQuantization::ThirtySecondNote => self.num_frames_per_beat / 8,
                EEventQuantization::Count => 0,
            };
            let state = &mut self.event_quantization_states[state_index];
            state.event_frame_duration = event_frame_duration;
            state.frame_count = event_frame_duration.saturating_sub(1);
        }
        self.bpm_quantization_state.frame_count = 0;
        self.bpm_quantization_state.event_frame_duration = self
            .event_quantization_states
            .get(self.event_quantization_for_settings_change.index())
            .map(|state| state.event_frame_duration)
            .unwrap_or(1);
        self.frame_count = 0;
    }

    /// Dispatch events and listeners for one quantization state.
    fn notify_event_for_state(
        &mut self,
        state_ref: EQuantizationStateRef,
        event_type: EEventQuantization,
        b_is_quantization_event: bool,
        num_frames: i32,
    ) {
        let (frame_count, event_frame_duration) = {
            let state = self.get_state(state_ref);
            (state.frame_count, state.event_frame_duration)
        };
        assert_ne!(frame_count, u32::MAX);
        assert_ne!(event_frame_duration, u32::MAX);
        let num_frames = num_frames.max(0) as u32;
        let next_frame_count = frame_count.saturating_add(num_frames);
        if next_frame_count >= event_frame_duration {
            let mut next_event_frame_start = (event_frame_duration - frame_count - 1) as i32;
            let mut post_event_frames_remaining = num_frames as i32 - next_event_frame_start;
            let mut num_events_fired = 0i32;
            let mut b_reset_frame_count = false;
            loop {
                let copied_events = self.take_queued_events(state_ref);
                for mut event in copied_events {
                    event(self, next_event_frame_start as u32);
                }
                if event_type == EEventQuantization::None || b_is_quantization_event {
                    b_reset_frame_count = true;
                    break;
                }
                let frame_count_with_offset = self
                    .frame_count
                    .saturating_add(next_event_frame_start as u32);
                let num_bars = (frame_count_with_offset / self.num_frames_per_bar.max(1)) as i32;
                let beat_divisor = self.num_frames_per_beat.saturating_sub(1).max(1);
                let num_beats_from_start = frame_count_with_offset / beat_divisor;
                let num_beats_in_bar =
                    (num_beats_from_start % self.quantization_settings.beats_per_bar.max(1)) as f32;
                let listeners = self.get_state(state_ref).event_listeners.clone();
                for listener in listeners {
                    listener.on_event(event_type, num_bars, num_beats_in_bar);
                }
                next_event_frame_start += event_frame_duration as i32;
                post_event_frames_remaining -= event_frame_duration as i32;
                num_events_fired += 1;
                if post_event_frames_remaining < 0 {
                    break;
                }
            }
            let temp = next_frame_count as i32
                - num_events_fired.saturating_mul(event_frame_duration as i32);
            self.get_state_mut(state_ref).frame_count = temp.max(0) as u32;
            if b_reset_frame_count {
                self.get_state_mut(state_ref).frame_count = 0;
            }
        } else {
            self.get_state_mut(state_ref).frame_count = next_frame_count;
        }
        let final_state = self.get_state(state_ref);
        assert!(final_state.frame_count < final_state.event_frame_duration);
    }

    /// Return one quantization state immutably.
    fn get_state(&self, state_ref: EQuantizationStateRef) -> &FEventQuantizationState {
        match state_ref {
            EQuantizationStateRef::Bpm => &self.bpm_quantization_state,
            EQuantizationStateRef::Index(index) => &self.event_quantization_states[index],
        }
    }

    /// Return one quantization state mutably.
    fn get_state_mut(&mut self, state_ref: EQuantizationStateRef) -> &mut FEventQuantizationState {
        match state_ref {
            EQuantizationStateRef::Bpm => &mut self.bpm_quantization_state,
            EQuantizationStateRef::Index(index) => &mut self.event_quantization_states[index],
        }
    }

    /// Remove all queued events from one quantization state.
    fn take_queued_events(
        &mut self,
        state_ref: EQuantizationStateRef,
    ) -> Vec<FEventQuantizerEvent> {
        std::mem::take(&mut self.get_state_mut(state_ref).queued_events)
    }
}

/// Round a beat division up to its next power of two.
fn round_up_to_power_of_two(value: u16) -> u16 {
    if value <= 1 {
        1
    } else {
        value.next_power_of_two()
    }
}

use crate::FSourceId;
use crate::quartz_metronome;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

static NEXT_AUDIO_COMPONENT_CMD_ID: AtomicU32 = AtomicU32::new(0);

/// Lifecycle stage reported by a quantized command delegate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EQuartzCommandDelegateSubType {
    CommandOnFailedToQueue,
    CommandOnQueued,
    CommandOnCanceled,
    CommandOnAboutToStart,
    CommandOnStarted,
    Count,
}

/// Supported quantized Quartz command kinds matching UE 6 `EQuartzCommandType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EQuartzCommandType {
    PlaySound,
    QueueSoundToPlay,
    RetriggerSound,
    TickRateChange,
    TransportReset,
    StartOtherClock,
    Notify,
    Custom,
}

/// Resolution status returned when preparing a quantized sound playback request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EQuartzPlaybackResolveResult {
    NoHandle,
    ClockMissing,
    Valid,
}

/// Timer tracking message propagation latency between threads.
#[derive(Clone, Copy, Debug, Default)]
pub struct FQuartzLatencyTimer {
    start: Option<Instant>,
    end: Option<Instant>,
}

impl FQuartzLatencyTimer {
    /// Record the starting timestamp for an in-flight message.
    pub fn start_timer(&mut self) {
        self.start = Some(Instant::now());
        self.end = None;
    }

    /// Clear recorded start and stop timestamps.
    pub fn reset_timer(&mut self) {
        self.start = None;
        self.end = None;
    }

    /// Record the completion timestamp for an in-flight message.
    pub fn stop_timer(&mut self) {
        self.end = Some(Instant::now());
    }

    /// Return elapsed milliseconds while the timer is actively running.
    pub fn get_current_time_passed_ms(&self) -> f64 {
        match (self.start, self.end) {
            (Some(start), None) => start.elapsed().as_secs_f64() * 1000.0,
            _ => 0.0,
        }
    }

    /// Return measured elapsed milliseconds once the timer has stopped.
    pub fn get_results_milliseconds(&self) -> f64 {
        match (self.start, self.end) {
            (Some(start), Some(end)) => end.saturating_duration_since(start).as_secs_f64() * 1000.0,
            _ => 0.0,
        }
    }

    /// Return whether `start_timer` has been invoked.
    pub fn has_timer_started(&self) -> bool {
        self.start.is_some()
    }

    /// Return whether `stop_timer` has been invoked.
    pub fn has_timer_stopped(&self) -> bool {
        self.end.is_some()
    }
}

/// Cross-thread message timing wrapper attached to Quartz events and commands.
#[derive(Clone, Copy, Debug)]
pub struct FQuartzCrossThreadMessage {
    timer: MutexFallbackTimer,
}

#[derive(Clone, Copy, Debug, Default)]
struct MutexFallbackTimer {
    inner: FQuartzLatencyTimer,
}

impl Default for FQuartzCrossThreadMessage {
    /// Construct a message wrapper and start its latency timer automatically.
    fn default() -> Self {
        Self::new(true)
    }
}

impl FQuartzCrossThreadMessage {
    /// Construct a message wrapper with optional automatic timer start.
    pub fn new(b_auto_start: bool) -> Self {
        let mut timer = FQuartzLatencyTimer::default();
        if b_auto_start {
            timer.start_timer();
        }
        Self {
            timer: MutexFallbackTimer { inner: timer },
        }
    }

    /// Mark the moment this message left its originating thread.
    pub fn request_sent(&mut self) {
        self.timer.inner.start_timer();
    }

    /// Stop the timer upon receipt and return measured latency in milliseconds.
    pub fn request_received(&mut self) -> f64 {
        self.timer.inner.stop_timer();
        self.timer.inner.get_results_milliseconds()
    }
}

/// Accumulator tracking minimum, maximum, and running average Quartz latency.
#[derive(Debug)]
pub struct FQuartLatencyTracker {
    pending: Mutex<VecDeque<f32>>,
    num_entries: i64,
    lifetime_average: f32,
    min: f32,
    max: f32,
}

impl Default for FQuartLatencyTracker {
    /// Initialize latency bounds matching UE 6 `FQuartLatencyTracker`.
    fn default() -> Self {
        Self {
            pending: Mutex::new(VecDeque::new()),
            num_entries: 0,
            lifetime_average: 0.0,
            min: f32::MAX,
            max: f32::MIN,
        }
    }
}

impl FQuartLatencyTracker {
    /// Enqueue one latency sample in milliseconds.
    pub fn push_latency_tracker_result(&mut self, result_ms: f64) {
        if let Ok(mut queue) = self.pending.lock() {
            queue.push_back(result_ms as f32);
        }
        self.digest_queue();
    }

    /// Digest queued samples and return the lifetime average latency in milliseconds.
    pub fn get_lifetime_average_latency(&mut self) -> f32 {
        self.digest_queue();
        self.lifetime_average
    }

    /// Digest queued samples and return the minimum observed latency in milliseconds.
    pub fn get_min_latency(&mut self) -> f32 {
        self.digest_queue();
        if self.num_entries == 0 { 0.0 } else { self.min }
    }

    /// Digest queued samples and return the maximum observed latency in milliseconds.
    pub fn get_max_latency(&mut self) -> f32 {
        self.digest_queue();
        if self.num_entries == 0 { 0.0 } else { self.max }
    }

    /// Fold all queued latency samples into summary statistics.
    fn digest_queue(&mut self) {
        let drained: Vec<f32> = match self.pending.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(poison) => poison.into_inner().drain(..).collect(),
        };
        for value in drained {
            self.num_entries += 1;
            let count = self.num_entries as f32;
            self.lifetime_average = (self.lifetime_average * (count - 1.0) + value) / count;
            self.min = self.min.min(value);
            self.max = self.max.max(value);
        }
    }
}

/// Anticipatory notification offset specified either in milliseconds or musical subdivisions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FQuartzOffset {
    Milliseconds(f64),
    Musical(quartz_metronome::EQuartzCommandQuantization, f64),
}

impl Default for FQuartzOffset {
    /// Default to zero millisecond offset.
    fn default() -> Self {
        Self::Milliseconds(0.0)
    }
}

impl FQuartzOffset {
    /// Set the offset explicitly in milliseconds.
    pub fn set_offset_in_milliseconds(&mut self, ms: f64) {
        *self = Self::Milliseconds(ms);
    }

    /// Set the offset in multiples of a musical quantization duration.
    pub fn set_offset_musical(
        &mut self,
        duration: quartz_metronome::EQuartzCommandQuantization,
        multiplier: f64,
    ) {
        *self = Self::Musical(duration, multiplier);
    }

    /// Convert the configured offset to integer audio frames (DEV-007 corrected ms-to-sec scale).
    pub fn get_offset_in_audio_frames(
        &self,
        tick_rate: &quartz_metronome::FQuartzClockTickRate,
        sample_rate: f64,
    ) -> i32 {
        match *self {
            Self::Milliseconds(ms) => ((ms / 1000.0) * sample_rate.max(1.0)) as i32,
            Self::Musical(quant, multiplier) => {
                if quant == quartz_metronome::EQuartzCommandQuantization::None {
                    0
                } else {
                    (multiplier * tick_rate.get_frames_per_duration(quant)) as i32
                }
            }
        }
    }
}

/// Command lifecycle event payload sent to game-thread delegates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FQuartzQuantizedCommandDelegateData {
    pub command_type: EQuartzCommandType,
    pub delegate_sub_type: EQuartzCommandDelegateSubType,
    pub delegate_id: i32,
}

/// Scheduling metadata sent back when a `QueueSoundToPlay` command hits its anticipatory boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct FAudioComponentCommandInfo {
    pub subscriber: Option<FQuartzGameThreadSubscriber>,
    pub anticipatory_boundary: quartz_metronome::FQuartzQuantizationBoundary,
    pub command_id: u32,
}

impl Default for FAudioComponentCommandInfo {
    /// Construct an empty command info without allocating an ID.
    fn default() -> Self {
        Self {
            subscriber: None,
            anticipatory_boundary: quartz_metronome::FQuartzQuantizationBoundary::default(),
            command_id: u32::MAX,
        }
    }
}

impl FAudioComponentCommandInfo {
    /// Allocate a unique command identifier matching UE 6 `FAudioComponentCommandInfo`.
    pub fn new(
        subscriber: Option<FQuartzGameThreadSubscriber>,
        anticipatory_boundary: quartz_metronome::FQuartzQuantizationBoundary,
    ) -> Self {
        Self {
            subscriber,
            anticipatory_boundary,
            command_id: NEXT_AUDIO_COMPONENT_CMD_ID.fetch_add(1, Ordering::Relaxed),
        }
    }
}

/// Message dispatched when a queued audio component reaches its queue boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct FQuartzQueueCommandData {
    pub audio_component_command_info: FAudioComponentCommandInfo,
    pub clock_name: String,
}

/// Thread-safe multi-channel queue receiving metronome, command, and queue notifications.
#[derive(Default)]
pub struct FQuartzSubscriberCommandQueue {
    metronome_sink: quartz_metronome::MetronomeCommandQueuePtr,
    command_events: Mutex<VecDeque<FQuartzQuantizedCommandDelegateData>>,
    queue_events: Mutex<VecDeque<FQuartzQueueCommandData>>,
}

impl FQuartzSubscriberCommandQueue {
    /// Return the underlying metronome sink handle shared with `FQuartzMetronome`.
    pub fn metronome_sink(&self) -> quartz_metronome::MetronomeCommandQueuePtr {
        Arc::clone(&self.metronome_sink)
    }

    /// Enqueue one command lifecycle notification.
    pub fn push_command_event(&self, data: FQuartzQuantizedCommandDelegateData) {
        let mut guard = self
            .command_events
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.push_back(data);
    }

    /// Enqueue one queued sound playback notification.
    pub fn push_queue_event(&self, data: FQuartzQueueCommandData) {
        let mut guard = self.queue_events.lock().unwrap_or_else(|p| p.into_inner());
        guard.push_back(data);
    }

    /// Enqueue one metronome subdivision notification.
    pub fn push_metronome_event(&self, data: quartz_metronome::FQuartzMetronomeDelegateData) {
        self.metronome_sink.push(data);
    }

    /// Drain all buffered metronome notifications.
    pub fn drain_metronome_events(&self) -> Vec<quartz_metronome::FQuartzMetronomeDelegateData> {
        self.metronome_sink.drain()
    }

    /// Drain all buffered command notifications.
    pub fn drain_command_events(&self) -> Vec<FQuartzQuantizedCommandDelegateData> {
        let mut guard = self
            .command_events
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.drain(..).collect()
    }

    /// Drain all buffered queue-to-play notifications.
    pub fn drain_queue_events(&self) -> Vec<FQuartzQueueCommandData> {
        let mut guard = self.queue_events.lock().unwrap_or_else(|p| p.into_inner());
        guard.drain(..).collect()
    }
}

/// Game-thread handle subscribed to command and metronome events from a clock.
#[derive(Clone, Debug)]
pub struct FQuartzGameThreadSubscriber {
    offset: FQuartzOffset,
    queue: Arc<FQuartzSubscriberCommandQueue>,
    b_offset_converted_to_frames: bool,
    b_has_been_notified_of_about_to_start: bool,
    offset_in_audio_frames: i32,
}

impl std::fmt::Debug for FQuartzSubscriberCommandQueue {
    /// Format a compact debug representation for subscriber queues.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FQuartzSubscriberCommandQueue").finish()
    }
}

impl std::fmt::Debug for quartz_metronome::FQuartzMetronomeEventSink {
    /// Format a compact debug representation for metronome sinks.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FQuartzMetronomeEventSink").finish()
    }
}

impl PartialEq for FQuartzGameThreadSubscriber {
    /// Compare subscribers by anticipation offset and queue identity.
    fn eq(&self, other: &Self) -> bool {
        self.offset == other.offset && Arc::ptr_eq(&self.queue, &other.queue)
    }
}

impl FQuartzGameThreadSubscriber {
    /// Construct a subscriber wrapping a shared cross-thread queue and anticipation offset.
    pub fn new(queue: Arc<FQuartzSubscriberCommandQueue>, offset: FQuartzOffset) -> Self {
        Self {
            offset,
            queue,
            b_offset_converted_to_frames: false,
            b_has_been_notified_of_about_to_start: false,
            offset_in_audio_frames: 0,
        }
    }

    /// Borrow the underlying metronome sink pointer for clock subscription calls.
    pub fn metronome_sink(&self) -> quartz_metronome::MetronomeCommandQueuePtr {
        self.queue.metronome_sink()
    }

    /// Push a command event and latch `CommandOnAboutToStart` deduplication.
    pub fn push_command_event(&mut self, data: FQuartzQuantizedCommandDelegateData) {
        self.queue.push_command_event(data);
        if !self.b_has_been_notified_of_about_to_start {
            self.b_has_been_notified_of_about_to_start =
                data.delegate_sub_type == EQuartzCommandDelegateSubType::CommandOnAboutToStart;
        }
    }

    /// Push a metronome notification onto the subscriber queue.
    pub fn push_metronome_event(&self, data: quartz_metronome::FQuartzMetronomeDelegateData) {
        self.queue.push_metronome_event(data);
    }

    /// Push a queue-command notification onto the subscriber queue.
    pub fn push_queue_event(&self, data: FQuartzQueueCommandData) {
        self.queue.push_queue_event(data);
    }

    /// Convert the subscriber anticipation offset into integer audio frames.
    pub fn finalize_offset(
        &mut self,
        tick_rate: &quartz_metronome::FQuartzClockTickRate,
        sample_rate: f64,
    ) -> i32 {
        self.b_offset_converted_to_frames = true;
        self.offset_in_audio_frames = self
            .offset
            .get_offset_in_audio_frames(tick_rate, sample_rate);
        self.offset_in_audio_frames
    }

    /// Return the finalized anticipation offset in audio frames.
    pub fn get_offset_as_audio_frames(&self) -> i32 {
        self.offset_in_audio_frames
    }

    /// Return whether `CommandOnAboutToStart` was already emitted for this subscriber.
    pub fn has_been_notified_of_about_to_start(&self) -> bool {
        self.b_has_been_notified_of_about_to_start
    }
}

/// Concrete behavior carried by a scheduled Quartz command.
#[derive(Clone, Debug)]
pub enum FQuartzCommandKind {
    PlaySound {
        source_id: Option<FSourceId>,
        b_is_canceled: bool,
    },
    QueueSoundToPlay {
        audio_component_data: FAudioComponentCommandInfo,
        clock_name: String,
        anticipatory_frames: i32,
    },
    TickRateChange {
        tick_rate: quartz_metronome::FQuartzClockTickRate,
    },
    TransportReset,
    StartOtherClock {
        name_of_clock_to_start: String,
    },
    Notify {
        offset_in_ms: f32,
        sample_rate: f32,
    },
    Custom {
        name: String,
        is_clock_altering: bool,
        requires_audio_device: bool,
    },
}

/// Side effect produced by executing a quantized command against its clock or source manager.
#[derive(Clone, Debug, PartialEq)]
pub enum FQuartzCommandEffect {
    ChangeTickRate {
        tick_rate: quartz_metronome::FQuartzClockTickRate,
        num_frames_left: i32,
    },
    ResetTransport {
        delay_frames: i32,
    },
    StartOtherClock {
        other_clock_name: String,
        num_frames_left: i32,
    },
    PauseSource(FSourceId),
    StartSource {
        source_id: FSourceId,
        sub_buffer_delay_frames: i32,
    },
    CancelSource(FSourceId),
    PushQueueEvent(FQuartzQueueCommandData),
}

/// Request data built on the game thread before queueing a quantized command on a clock.
#[derive(Clone, Debug)]
pub struct FQuartzQuantizedRequestData {
    pub clock_name: String,
    pub other_clock_name: String,
    pub quantized_command: Option<Arc<Mutex<FQuartzQuantizedCommand>>>,
    pub quantization_boundary: quartz_metronome::FQuartzQuantizationBoundary,
    pub game_thread_subscribers: Vec<FQuartzGameThreadSubscriber>,
    pub game_thread_delegate_id: i32,
}

impl Default for FQuartzQuantizedRequestData {
    /// Create a default tick-quantized request matching UE 6 `FQuartzQuantizedRequestData`.
    fn default() -> Self {
        Self {
            clock_name: String::new(),
            other_clock_name: String::new(),
            quantized_command: None,
            quantization_boundary: quartz_metronome::FQuartzQuantizationBoundary::new(
                quartz_metronome::EQuartzCommandQuantization::Tick,
                1.0,
                quartz_metronome::EQuarztQuantizationReference::BarRelative,
                true,
            ),
            game_thread_subscribers: Vec::new(),
            game_thread_delegate_id: -1,
        }
    }
}

/// Initialization payload supplied when a quantized command reaches a clock.
#[derive(Clone, Debug, Default)]
pub struct FQuartzQuantizedCommandInitInfo {
    pub clock_name: String,
    pub other_clock_name: String,
    pub quantized_command: Option<Arc<Mutex<FQuartzQuantizedCommand>>>,
    pub quantization_boundary: quartz_metronome::FQuartzQuantizationBoundary,
    pub game_thread_subscribers: Vec<FQuartzGameThreadSubscriber>,
    pub game_thread_delegate_id: i32,
    pub sample_rate: f32,
    pub source_id: Option<FSourceId>,
    pub frame_override_amount: i32,
    pub anticipatory_frames: i32,
}

impl FQuartzQuantizedCommandInitInfo {
    /// Convert game-thread request data into audio-thread command init info.
    pub fn from_request(
        req: FQuartzQuantizedRequestData,
        sample_rate: f32,
        source_id: Option<FSourceId>,
    ) -> Self {
        Self {
            clock_name: req.clock_name,
            other_clock_name: req.other_clock_name,
            quantized_command: req.quantized_command,
            quantization_boundary: req.quantization_boundary,
            game_thread_subscribers: req.game_thread_subscribers,
            game_thread_delegate_id: req.game_thread_delegate_id,
            sample_rate,
            source_id,
            frame_override_amount: 0,
            anticipatory_frames: 0,
        }
    }
}

/// Quantized command instance queued on a clock until its target musical boundary.
#[derive(Clone, Debug)]
pub struct FQuartzQuantizedCommand {
    pub kind: FQuartzCommandKind,
    pub subscribers: Vec<FQuartzGameThreadSubscriber>,
    pub delegate_id: i32,
    pub message_timer: FQuartzCrossThreadMessage,
}

impl FQuartzQuantizedCommand {
    /// Construct a quantized play command.
    pub fn play_sound() -> Self {
        Self::with_kind(FQuartzCommandKind::PlaySound {
            source_id: None,
            b_is_canceled: false,
        })
    }

    /// Construct a quantized queue command with anticipatory AudioComponent metadata.
    pub fn queue_sound(info: FAudioComponentCommandInfo) -> Self {
        Self::with_kind(FQuartzCommandKind::QueueSoundToPlay {
            audio_component_data: info,
            clock_name: String::new(),
            anticipatory_frames: 0,
        })
    }

    /// Construct a quantized tempo/tick-rate change command.
    pub fn tick_rate_change(tick_rate: quartz_metronome::FQuartzClockTickRate) -> Self {
        Self::with_kind(FQuartzCommandKind::TickRateChange { tick_rate })
    }

    /// Construct a quantized transport reset command.
    pub fn transport_reset() -> Self {
        Self::with_kind(FQuartzCommandKind::TransportReset)
    }

    /// Construct a quantized command starting another clock on a boundary.
    pub fn start_other_clock(other_clock_name: &str) -> Self {
        Self::with_kind(FQuartzCommandKind::StartOtherClock {
            name_of_clock_to_start: other_clock_name.to_string(),
        })
    }

    /// Construct a quantized notification command with optional millisecond offset.
    pub fn notify(offset_in_ms: f32) -> Self {
        Self::with_kind(FQuartzCommandKind::Notify {
            offset_in_ms,
            sample_rate: 0.0,
        })
    }

    /// Wrap any command kind with an active cross-thread message timer.
    pub fn with_kind(kind: FQuartzCommandKind) -> Self {
        Self {
            kind,
            subscribers: Vec::new(),
            delegate_id: -1,
            message_timer: FQuartzCrossThreadMessage::new(true),
        }
    }

    /// Return the UE diagnostic command name.
    pub fn get_command_name(&self) -> &str {
        match &self.kind {
            FQuartzCommandKind::PlaySound { .. } => "Play Command",
            FQuartzCommandKind::QueueSoundToPlay { .. } => "Queue Command",
            FQuartzCommandKind::TickRateChange { .. } => "Tick Rate Change Command",
            FQuartzCommandKind::TransportReset => "Transport Reset Command",
            FQuartzCommandKind::StartOtherClock { .. } => "Start Other Clock Command",
            FQuartzCommandKind::Notify { .. } => "Notify Command",
            FQuartzCommandKind::Custom { name, .. } => name.as_str(),
        }
    }

    /// Return the UE command type discriminator.
    pub fn get_command_type(&self) -> EQuartzCommandType {
        match &self.kind {
            FQuartzCommandKind::PlaySound { .. } => EQuartzCommandType::PlaySound,
            FQuartzCommandKind::QueueSoundToPlay { .. } => EQuartzCommandType::QueueSoundToPlay,
            FQuartzCommandKind::TickRateChange { .. } => EQuartzCommandType::TickRateChange,
            FQuartzCommandKind::TransportReset => EQuartzCommandType::TransportReset,
            FQuartzCommandKind::StartOtherClock { .. } => EQuartzCommandType::StartOtherClock,
            FQuartzCommandKind::Notify { .. } => EQuartzCommandType::Notify,
            FQuartzCommandKind::Custom { .. } => EQuartzCommandType::Custom,
        }
    }

    /// Return whether this command executes in the clock-altering pass before normal commands.
    pub fn is_clock_altering(&self) -> bool {
        match &self.kind {
            FQuartzCommandKind::TickRateChange { .. }
            | FQuartzCommandKind::TransportReset
            | FQuartzCommandKind::StartOtherClock { .. } => true,
            FQuartzCommandKind::Custom {
                is_clock_altering, ..
            } => *is_clock_altering,
            _ => false,
        }
    }

    /// Return whether executing this command requires an audio device.
    pub fn requires_audio_device(&self) -> bool {
        match &self.kind {
            FQuartzCommandKind::PlaySound { .. }
            | FQuartzCommandKind::QueueSoundToPlay { .. }
            | FQuartzCommandKind::Notify { .. } => true,
            FQuartzCommandKind::Custom {
                requires_audio_device,
                ..
            } => *requires_audio_device,
            _ => false,
        }
    }

    /// Apply queue-time subscriber binding and emit any immediate source/clock effects.
    pub fn on_queued(
        &mut self,
        init_info: &FQuartzQuantizedCommandInitInfo,
        tick_rate: &quartz_metronome::FQuartzClockTickRate,
    ) -> (f64, Vec<FQuartzCommandEffect>) {
        let latency_ms = self.message_timer.request_received();
        for sub in &init_info.game_thread_subscribers {
            if !self.subscribers.contains(sub) {
                self.subscribers.push(sub.clone());
            }
        }
        self.delegate_id = init_info.game_thread_delegate_id;
        self.broadcast_delegate(EQuartzCommandDelegateSubType::CommandOnQueued);
        let mut effects = Vec::new();
        match &mut self.kind {
            FQuartzCommandKind::PlaySound {
                source_id,
                b_is_canceled,
            } => {
                *source_id = init_info.source_id;
                *b_is_canceled = false;
                if let Some(id) = *source_id {
                    effects.push(FQuartzCommandEffect::PauseSource(id));
                }
            }
            FQuartzCommandKind::QueueSoundToPlay {
                audio_component_data,
                clock_name,
                anticipatory_frames,
            } => {
                *clock_name = init_info.clock_name.clone();
                *anticipatory_frames = tick_rate.get_frames_per_duration(
                    audio_component_data.anticipatory_boundary.quantization,
                ) as i32;
            }
            FQuartzCommandKind::StartOtherClock {
                name_of_clock_to_start,
            } => {
                if !init_info.other_clock_name.is_empty() {
                    *name_of_clock_to_start = init_info.other_clock_name.clone();
                }
            }
            FQuartzCommandKind::Notify { sample_rate, .. } => {
                *sample_rate = init_info.sample_rate;
            }
            _ => {}
        }
        (latency_ms, effects)
    }

    /// Finalize subscriber anticipation offsets once the deadline is computed.
    pub fn on_scheduled(
        &mut self,
        tick_rate: &quartz_metronome::FQuartzClockTickRate,
        sample_rate: f64,
    ) {
        for sub in &mut self.subscribers {
            sub.finalize_offset(tick_rate, sample_rate);
        }
    }

    /// Emit `CommandOnAboutToStart` for subscribers whose anticipation window has elapsed.
    pub fn update(&mut self, num_frames_until_deadline: i32) {
        let data = FQuartzQuantizedCommandDelegateData {
            command_type: self.get_command_type(),
            delegate_sub_type: EQuartzCommandDelegateSubType::CommandOnAboutToStart,
            delegate_id: self.delegate_id,
        };
        for sub in &mut self.subscribers {
            if !sub.has_been_notified_of_about_to_start()
                && sub.get_offset_as_audio_frames() >= num_frames_until_deadline
            {
                sub.push_command_event(data);
            }
        }
    }

    /// Emit `CommandOnAboutToStart` to subscribers not yet notified.
    pub fn about_to_start(&mut self) {
        let data = FQuartzQuantizedCommandDelegateData {
            command_type: self.get_command_type(),
            delegate_sub_type: EQuartzCommandDelegateSubType::CommandOnAboutToStart,
            delegate_id: self.delegate_id,
        };
        for sub in &mut self.subscribers {
            if !sub.has_been_notified_of_about_to_start() {
                sub.push_command_event(data);
            }
        }
    }

    /// Allow Queue/Notify commands to adjust deadline frames prior to scheduling.
    pub fn override_frames_until_exec(&self, frames_until_exec: i32) -> i32 {
        match &self.kind {
            FQuartzCommandKind::QueueSoundToPlay {
                anticipatory_frames,
                ..
            } => (frames_until_exec - *anticipatory_frames).max(0),
            FQuartzCommandKind::Notify {
                offset_in_ms,
                sample_rate,
            } => {
                let delta = ((*offset_in_ms as f64 / 1000.0) * *sample_rate as f64) as i32;
                (frames_until_exec + delta).max(0)
            }
            _ => frames_until_exec,
        }
    }

    /// Execute final boundary action and emit `CommandOnStarted` to subscribers.
    pub fn on_final_callback(&mut self, in_num_frames_left: i32) -> Vec<FQuartzCommandEffect> {
        self.broadcast_delegate(EQuartzCommandDelegateSubType::CommandOnStarted);
        let mut effects = Vec::new();
        match &mut self.kind {
            FQuartzCommandKind::PlaySound {
                source_id,
                b_is_canceled,
            } => {
                if *b_is_canceled {
                    if let Some(id) = *source_id {
                        effects.push(FQuartzCommandEffect::CancelSource(id));
                    }
                } else if let Some(id) = *source_id {
                    effects.push(FQuartzCommandEffect::StartSource {
                        source_id: id,
                        sub_buffer_delay_frames: in_num_frames_left.max(0),
                    });
                }
            }
            FQuartzCommandKind::QueueSoundToPlay {
                audio_component_data,
                clock_name,
                ..
            } => {
                if let Some(sub) = &audio_component_data.subscriber {
                    sub.push_queue_event(FQuartzQueueCommandData {
                        audio_component_command_info: audio_component_data.clone(),
                        clock_name: clock_name.clone(),
                    });
                }
            }
            FQuartzCommandKind::TickRateChange { tick_rate } => {
                effects.push(FQuartzCommandEffect::ChangeTickRate {
                    tick_rate: *tick_rate,
                    num_frames_left: in_num_frames_left,
                });
            }
            FQuartzCommandKind::TransportReset => {
                effects.push(FQuartzCommandEffect::ResetTransport {
                    delay_frames: in_num_frames_left,
                });
            }
            FQuartzCommandKind::StartOtherClock {
                name_of_clock_to_start,
            } => {
                effects.push(FQuartzCommandEffect::StartOtherClock {
                    other_clock_name: name_of_clock_to_start.clone(),
                    num_frames_left: in_num_frames_left,
                });
            }
            FQuartzCommandKind::Notify { .. } | FQuartzCommandKind::Custom { .. } => {}
        }
        effects
    }

    /// Cancel this command before execution and emit `CommandOnCanceled`.
    pub fn cancel(&mut self) -> Vec<FQuartzCommandEffect> {
        self.broadcast_delegate(EQuartzCommandDelegateSubType::CommandOnCanceled);
        let mut effects = Vec::new();
        if let FQuartzCommandKind::PlaySound {
            source_id,
            b_is_canceled,
        } = &mut self.kind
        {
            *b_is_canceled = true;
            if let Some(id) = *source_id {
                effects.push(FQuartzCommandEffect::CancelSource(id));
            }
        }
        effects
    }

    /// Record queue failure onto request subscribers and broadcast `CommandOnFailedToQueue`.
    pub fn failed_to_queue(&mut self, request: &FQuartzQuantizedRequestData) {
        for sub in &request.game_thread_subscribers {
            if !self.subscribers.contains(sub) {
                self.subscribers.push(sub.clone());
            }
        }
        self.delegate_id = request.game_thread_delegate_id;
        self.broadcast_delegate(EQuartzCommandDelegateSubType::CommandOnFailedToQueue);
    }

    /// Send one delegate event to every bound game-thread subscriber.
    fn broadcast_delegate(&mut self, sub_type: EQuartzCommandDelegateSubType) {
        if self.subscribers.is_empty() {
            return;
        }
        let data = FQuartzQuantizedCommandDelegateData {
            command_type: self.get_command_type(),
            delegate_sub_type: sub_type,
            delegate_id: self.delegate_id,
        };
        for sub in &mut self.subscribers {
            sub.push_command_event(data);
        }
    }
}

/// Handle retained by an audio voice to cancel a pending quantized play command.
#[derive(Clone, Debug, Default)]
pub struct FQuartzQuantizedCommandHandle {
    pub owning_clock_name: String,
    pub command_ptr: Option<Arc<Mutex<FQuartzQuantizedCommand>>>,
    pub has_mixer_device: bool,
}

impl FQuartzQuantizedCommandHandle {
    /// Clear the stored clock name and command reference.
    pub fn reset(&mut self) {
        self.owning_clock_name.clear();
        self.command_ptr = None;
        self.has_mixer_device = false;
    }
}

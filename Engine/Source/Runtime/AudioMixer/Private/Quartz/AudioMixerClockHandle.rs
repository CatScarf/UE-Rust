use crate::audio_mixer_clock::{FClockCommandFn, FQuartzClockProxy};
use crate::quartz_clock_handle_errors::should_raise_clock_handle_script_errors;
use crate::quartz_metronome;
use crate::quartz_quantized_commands;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, Weak};

pub type FMetronomeCallback =
    Arc<dyn Fn(&quartz_metronome::FQuartzMetronomeDelegateData) + Send + Sync>;
pub type FCommandCallback =
    Arc<dyn Fn(&quartz_quantized_commands::FQuartzQuantizedCommandDelegateData) + Send + Sync>;

thread_local! {
    static SCRIPT_CAPTURE: RefCell<Option<FQuartzScriptErrorLog>> = const { RefCell::new(None) };
}

/// Captured script error and warning log recorded during Quartz clock/subsystem operations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FQuartzScriptErrorLog {
    pub raised_errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Execute `action` inside a scoped capture buffer matching UE's script exception capture.
pub fn capture_quartz_script_errors<T>(action: impl FnOnce() -> T) -> (T, FQuartzScriptErrorLog) {
    let previous =
        SCRIPT_CAPTURE.with(|cell| cell.borrow_mut().replace(FQuartzScriptErrorLog::default()));
    let result = action();
    let captured = SCRIPT_CAPTURE.with(|cell| {
        let current = cell.borrow_mut().take().unwrap_or_default();
        if let Some(prev) = previous {
            *cell.borrow_mut() = Some(prev);
        }
        current
    });
    (result, captured)
}

/// Record one raised script error message in the active thread-local capture buffer.
pub fn record_script_error(message: impl Into<String>) {
    let text = message.into();
    SCRIPT_CAPTURE.with(|cell| {
        if let Some(log) = cell.borrow_mut().as_mut() {
            log.raised_errors.push(text);
        }
    });
}

/// Log a warning and optionally raise a script error matching `au.Quartz.RaiseClockHandleScriptErrors`.
pub fn raise_clock_handle_error(caller: &str, clock_name: &str) {
    let message = if clock_name.is_empty() {
        format!("{caller}: this clock handle isn't connected to a clock")
    } else {
        format!("{caller}: the clock '{clock_name}' no longer exists")
    };
    SCRIPT_CAPTURE.with(|cell| {
        if let Some(log) = cell.borrow_mut().as_mut() {
            log.warnings.push(message.clone());
        }
    });
    if should_raise_clock_handle_script_errors() {
        record_script_error(message);
    }
}

/// Shared registry of active Quartz clock handles pumped each game-thread subsystem tick.
#[derive(Debug)]
pub struct FQuartzTickableObjectsManager {
    pub latency_tracker: quartz_quantized_commands::FQuartLatencyTracker,
    subscribers: Vec<Weak<Mutex<UQuartzClockHandle>>>,
    update_index: usize,
    pub max_subscribers_to_update_per_tick: i32,
}

impl Default for FQuartzTickableObjectsManager {
    /// Construct a tickable-object manager updating all live handles per tick.
    fn default() -> Self {
        Self {
            latency_tracker: quartz_quantized_commands::FQuartLatencyTracker::default(),
            subscribers: Vec::new(),
            update_index: 0,
            max_subscribers_to_update_per_tick: -1,
        }
    }
}

impl FQuartzTickableObjectsManager {
    /// Construct a tickable-object manager capped to `limit` subscribers per tick.
    pub fn with_max_subscribers_per_tick(limit: i32) -> Self {
        Self {
            max_subscribers_to_update_per_tick: limit,
            ..Self::default()
        }
    }

    /// Subscribe a handle pointer without duplicating existing registrations.
    pub fn subscribe_to_quartz_tick(&mut self, handle: &Arc<Mutex<UQuartzClockHandle>>) {
        if !self
            .subscribers
            .iter()
            .any(|w| w.ptr_eq(&Arc::downgrade(handle)))
        {
            self.subscribers.push(Arc::downgrade(handle));
        }
    }

    /// Unsubscribe a handle pointer from per-frame Quartz ticks.
    pub fn unsubscribe_from_quartz_tick(&mut self, handle: &Arc<Mutex<UQuartzClockHandle>>) {
        let weak = Arc::downgrade(handle);
        self.subscribers.retain(|w| !w.ptr_eq(&weak));
    }

    /// Return whether at least one subscribed handle remains tickable.
    pub fn is_tickable(&self) -> bool {
        self.subscribers.iter().any(|w| {
            w.upgrade()
                .map(|h| {
                    h.lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .quartz_is_tickable()
                })
                .unwrap_or(false)
        })
    }

    /// Tick all or an amortized slice of subscribed Quartz handles.
    pub fn tick(&mut self, delta_time: f32) {
        self.subscribers.retain(|w| w.strong_count() > 0);
        let total = self.subscribers.len();
        if total == 0 {
            self.update_index = 0;
            return;
        }
        let limit = self.max_subscribers_to_update_per_tick;
        if limit <= 0 || (total as i32) <= limit {
            let snapshot = self.subscribers.clone();
            for weak in snapshot {
                Self::tick_weak_handle(&weak, delta_time);
            }
            self.update_index = 0;
            return;
        }
        for _ in 0..limit {
            if self.subscribers.is_empty() {
                self.update_index = 0;
                break;
            }
            if self.update_index >= self.subscribers.len() {
                self.update_index = 0;
            }
            let weak = self.subscribers[self.update_index].clone();
            Self::tick_weak_handle(&weak, delta_time);
            self.update_index += 1;
            if self.update_index >= self.subscribers.len() {
                self.update_index = 0;
            }
        }
    }

    /// Pump queued notifications on one live weak handle if still tickable.
    fn tick_weak_handle(weak: &Weak<Mutex<UQuartzClockHandle>>, delta_time: f32) {
        let Some(arc) = weak.upgrade() else {
            return;
        };
        let mut handle = arc.lock().unwrap_or_else(|p| p.into_inner());
        if handle.quartz_is_tickable() {
            handle.quartz_tick(delta_time);
        }
    }
}

/// Game-thread handle used to manipulate and subscribe to a Quartz clock.
pub struct UQuartzClockHandle {
    raw_handle: FQuartzClockProxy,
    current_clock_id: String,
    has_audio_device: bool,
    b_initialized: bool,
    notification_offset: quartz_quantized_commands::FQuartzOffset,
    command_queue: Arc<quartz_quantized_commands::FQuartzSubscriberCommandQueue>,
    metronome_listeners: [Vec<FMetronomeCallback>; quartz_metronome::NUM_QUARTZ_QUANTIZATIONS],
    command_listeners: Vec<Option<FCommandCallback>>,
    pub received_metronome_events: Vec<quartz_metronome::FQuartzMetronomeDelegateData>,
    pub received_command_events:
        Vec<quartz_quantized_commands::FQuartzQuantizedCommandDelegateData>,
    pub received_queue_events: Vec<quartz_quantized_commands::FQuartzQueueCommandData>,
}

impl std::fmt::Debug for UQuartzClockHandle {
    /// Format identity and subscription status for debugging.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UQuartzClockHandle")
            .field("current_clock_id", &self.current_clock_id)
            .field("has_audio_device", &self.has_audio_device)
            .field("b_initialized", &self.b_initialized)
            .finish()
    }
}

impl Default for UQuartzClockHandle {
    /// Construct an unconnected clock handle matching `NewObject<UQuartzClockHandle>()`.
    fn default() -> Self {
        Self::new()
    }
}

impl UQuartzClockHandle {
    /// Construct an unconnected clock handle ready to subscribe to a Quartz clock.
    pub fn new() -> Self {
        Self {
            raw_handle: FQuartzClockProxy::default(),
            current_clock_id: String::new(),
            has_audio_device: true,
            b_initialized: false,
            notification_offset: quartz_quantized_commands::FQuartzOffset::default(),
            command_queue: Arc::new(
                quartz_quantized_commands::FQuartzSubscriberCommandQueue::default(),
            ),
            metronome_listeners: std::array::from_fn(|_| Vec::new()),
            command_listeners: Vec::new(),
            received_metronome_events: Vec::new(),
            received_command_events: Vec::new(),
            received_queue_events: Vec::new(),
        }
    }

    /// Initialize this handle for world ticking and attach an audio-device flag.
    pub fn init(&mut self, has_audio_device: bool) {
        self.b_initialized = true;
        self.has_audio_device = has_audio_device;
    }

    /// Bind this handle to `clock_name` and optional live `FQuartzClockProxy`.
    pub fn subscribe_to_clock(
        &mut self,
        clock_name: &str,
        proxy: Option<&FQuartzClockProxy>,
        has_audio_device: bool,
    ) {
        self.current_clock_id = clock_name.to_string();
        self.has_audio_device = has_audio_device;
        if let Some(p) = proxy {
            self.raw_handle = p.clone();
        }
    }

    /// Return whether any queued notifications or active delegates require pumping.
    pub fn quartz_is_tickable(&self) -> bool {
        self.b_initialized
    }

    /// Return whether this handle should auto-unsubscribe after its clock vanishes.
    pub fn should_unsubscribe(&self) -> bool {
        !self.raw_handle.is_valid()
    }

    /// Drain queued audio-render-thread events and dispatch matching callbacks.
    pub fn quartz_tick(&mut self, _delta_time: f32) {
        for event in self.command_queue.drain_metronome_events() {
            if let Some(slot) = event.quantization.as_index() {
                for cb in &self.metronome_listeners[slot] {
                    cb(&event);
                }
            }
            self.received_metronome_events.push(event);
        }
        for event in self.command_queue.drain_command_events() {
            if event.delegate_id >= 0
                && let Some(Some(cb)) = self.command_listeners.get(event.delegate_id as usize)
            {
                cb(&event);
            }
            self.received_command_events.push(event);
        }
        for event in self.command_queue.drain_queue_events() {
            self.received_queue_events.push(event);
        }
    }

    /// Register a command event callback and return its delegate identifier.
    pub fn add_command_delegate(&mut self, callback: Option<FCommandCallback>) -> i32 {
        let Some(cb) = callback else {
            return -1;
        };
        let id = self.command_listeners.len() as i32;
        self.command_listeners.push(Some(cb));
        id
    }

    /// Register a metronome callback for a specific boundary division.
    pub fn add_metronome_bp_delegate(
        &mut self,
        quantization: quartz_metronome::EQuartzCommandQuantization,
        callback: Option<FMetronomeCallback>,
    ) {
        let (Some(slot), Some(cb)) = (quantization.as_index(), callback) else {
            return;
        };
        self.metronome_listeners[slot].push(cb);
    }

    /// Construct a `FQuartzGameThreadSubscriber` backed by this handle's command queue.
    pub fn get_quartz_subscriber(&self) -> quartz_quantized_commands::FQuartzGameThreadSubscriber {
        quartz_quantized_commands::FQuartzGameThreadSubscriber::new(
            Arc::clone(&self.command_queue),
            self.notification_offset,
        )
    }

    /// Set anticipatory command notification offset in milliseconds.
    pub fn set_notification_anticipation_ms(&mut self, ms: f64) {
        self.notification_offset.set_offset_in_milliseconds(ms);
    }

    /// Set anticipatory command notification offset as a musical quantization duration.
    pub fn set_notification_anticipation_musical(
        &mut self,
        duration: quartz_metronome::EQuartzCommandQuantization,
        multiplier: f64,
    ) {
        self.notification_offset
            .set_offset_musical(duration, multiplier);
    }

    /// Borrow the underlying notification offset configuration.
    pub fn get_quartz_offset(&self) -> &quartz_quantized_commands::FQuartzOffset {
        &self.notification_offset
    }

    /// Return the name of the clock associated with this handle.
    pub fn get_clock_name(&self) -> &str {
        &self.current_clock_id
    }

    /// Return whether the referenced clock currently exists.
    pub fn does_clock_exist(&self) -> bool {
        self.raw_handle.does_clock_exist()
    }

    /// Return whether the referenced clock is currently running.
    pub fn is_clock_running(&self) -> bool {
        self.raw_handle.is_clock_running()
    }

    /// Return duration in seconds of `multiplier` units of `quantization`.
    pub fn get_duration_of_quantization_type_in_seconds(
        &self,
        quantization: quartz_metronome::EQuartzCommandQuantization,
        multiplier: f32,
    ) -> f32 {
        self.raw_handle
            .get_duration_of_quantization_type_in_seconds(quantization, multiplier)
    }

    /// Return the current transport timestamp reported by the clock proxy.
    pub fn get_current_timestamp(&self) -> quartz_metronome::FQuartzTransportTimeStamp {
        self.raw_handle.get_current_clock_timestamp()
    }

    /// Return estimated run time in seconds from the clock proxy.
    pub fn get_estimated_run_time(&self) -> f32 {
        self.raw_handle.get_estimated_clock_run_time_seconds()
    }

    /// Send a queued command or record a clock-unreachable error with the caller method name.
    fn send_command_or_raise(&self, caller: &str, cmd: FClockCommandFn) -> bool {
        if !self.raw_handle.send_command_to_clock(cmd) {
            raise_clock_handle_error(caller, &self.current_clock_id);
            return false;
        }
        true
    }

    /// Start or resume the bound clock.
    pub fn start_clock(&self) -> bool {
        self.send_command_or_raise(
            "UQuartzClockHandle::StartClock",
            Box::new(|clock| clock.resume()),
        )
    }

    /// Stop the bound clock and optionally cancel pending commands.
    pub fn stop_clock(&self, cancel_pending_events: bool) -> bool {
        self.send_command_or_raise(
            "UQuartzClockHandle::StopClock",
            Box::new(move |clock| clock.stop(cancel_pending_events)),
        )
    }

    /// Pause the bound clock without discarding musical position.
    pub fn pause_clock(&self) -> bool {
        self.send_command_or_raise(
            "UQuartzClockHandle::PauseClock",
            Box::new(|clock| clock.pause()),
        )
    }

    /// Resume playback on the bound clock.
    pub fn resume_clock(&self) -> bool {
        self.send_command_or_raise(
            "UQuartzClockHandle::ResumeClock",
            Box::new(|clock| clock.resume()),
        )
    }

    /// Schedule an un-quantized bar-boundary transport reset (legacy helper).
    pub fn reset_transport(&mut self, callback: Option<FCommandCallback>) -> bool {
        let boundary = quartz_metronome::FQuartzQuantizationBoundary::new(
            quartz_metronome::EQuartzCommandQuantization::Bar,
            1.0,
            crate::quartz_metronome::EQuarztQuantizationReference::BarRelative,
            true,
        );
        let data = self.build_request_data(
            quartz_quantized_commands::FQuartzCommandKind::TransportReset,
            "",
            boundary,
            callback,
        );
        let has_dev = self.has_audio_device;
        self.send_command_or_raise(
            "UQuartzClockHandle::ResetTransport",
            Box::new(move |clock| clock.add_quantized_request_deferred(data, has_dev)),
        )
    }

    /// Schedule a transport reset at `boundary`.
    pub fn reset_transport_quantized(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
    ) -> bool {
        let data = self.build_request_data(
            quartz_quantized_commands::FQuartzCommandKind::TransportReset,
            "",
            boundary,
            callback,
        );
        let has_dev = self.has_audio_device;
        self.send_command_or_raise(
            "UQuartzClockHandle::ResetTransportQuantized",
            Box::new(move |clock| clock.add_quantized_request_deferred(data, has_dev)),
        )
    }

    /// Request a notification delegate at `boundary` plus optional `offset_ms`.
    pub fn notify_on_quantization_boundary(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        offset_ms: f32,
    ) -> bool {
        let data = self.build_request_data(
            quartz_quantized_commands::FQuartzCommandKind::Notify {
                offset_in_ms: offset_ms,
                sample_rate: 0.0,
            },
            "",
            boundary,
            callback,
        );
        let has_dev = self.has_audio_device;
        self.send_command_or_raise(
            "UQuartzClockHandle::NotifyOnQuantizationBoundary",
            Box::new(move |clock| clock.add_quantized_request_deferred(data, has_dev)),
        )
    }

    /// Schedule starting another named clock on `boundary`.
    pub fn start_other_clock(
        &mut self,
        other_clock_name: &str,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
    ) -> bool {
        if other_clock_name == self.current_clock_id {
            return false;
        }
        let data = self.build_request_data(
            quartz_quantized_commands::FQuartzCommandKind::StartOtherClock {
                name_of_clock_to_start: other_clock_name.to_string(),
            },
            other_clock_name,
            boundary,
            callback,
        );
        let has_dev = self.has_audio_device;
        self.send_command_or_raise(
            "UQuartzClockHandle::StartOtherClock",
            Box::new(move |clock| clock.add_quantized_request_deferred(data, has_dev)),
        )
    }

    /// Enqueue a deferred `QueueSoundToPlay` command on `boundary`.
    pub fn queue_quantized_sound(
        &mut self,
        info: quartz_quantized_commands::FAudioComponentCommandInfo,
        callback: Option<FCommandCallback>,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
    ) -> bool {
        let data = self.build_request_data(
            quartz_quantized_commands::FQuartzCommandKind::QueueSoundToPlay {
                audio_component_data: info,
                clock_name: self.current_clock_id.clone(),
                anticipatory_frames: 0,
            },
            "",
            boundary,
            callback,
        );
        let has_dev = self.has_audio_device;
        self.send_command_or_raise(
            "UQuartzClockHandle::QueueQuantizedSound",
            Box::new(move |clock| clock.add_quantized_request_deferred(data, has_dev)),
        )
    }

    /// Subscribe to metronome events at one boundary division.
    pub fn subscribe_to_quantization_event(
        &mut self,
        quantization: quartz_metronome::EQuartzCommandQuantization,
        callback: Option<FMetronomeCallback>,
    ) -> bool {
        if quantization == quartz_metronome::EQuartzCommandQuantization::None {
            return false;
        }
        let sub = self.get_quartz_subscriber();
        let sent = self.send_command_or_raise(
            "UQuartzClockHandle::SubscribeToQuantizationEvent",
            Box::new(move |clock| clock.subscribe_subscriber_to_time_division(&sub, quantization)),
        );
        if sent {
            self.add_metronome_bp_delegate(quantization, callback);
        }
        sent
    }

    /// Subscribe to metronome events across every quantization division.
    pub fn subscribe_to_all_quantization_events(
        &mut self,
        callback: Option<FMetronomeCallback>,
    ) -> bool {
        let sub = self.get_quartz_subscriber();
        let sent = self.send_command_or_raise(
            "UQuartzClockHandle::SubscribeToAllQuantizationEvents",
            Box::new(move |clock| clock.subscribe_subscriber_to_all(&sub)),
        );
        if !sent {
            return false;
        }
        for slot in 0..(quartz_metronome::NUM_QUARTZ_QUANTIZATIONS - 1) {
            if let Some(q) = quartz_metronome::EQuartzCommandQuantization::from_index(slot) {
                self.add_metronome_bp_delegate(q, callback.clone());
            }
        }
        true
    }

    /// Unsubscribe quietly from a boundary division without raising errors on dead clocks.
    pub fn unsubscribe_from_time_division(
        &self,
        quantization: quartz_metronome::EQuartzCommandQuantization,
    ) {
        let sink = self.command_queue.metronome_sink();
        self.raw_handle
            .send_command_to_clock(Box::new(move |clock| {
                clock.unsubscribe_from_time_division(&sink, quantization);
            }));
    }

    /// Unsubscribe quietly from all boundary divisions without raising errors on dead clocks.
    pub fn unsubscribe_from_all_time_divisions(&self) {
        let sink = self.command_queue.metronome_sink();
        self.raw_handle
            .send_command_to_clock(Box::new(move |clock| {
                clock.unsubscribe_from_all_time_divisions(&sink);
            }));
    }

    /// Change clock speed in milliseconds per tick on `boundary`.
    pub fn set_milliseconds_per_tick(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        milliseconds_per_tick: f32,
    ) -> bool {
        if milliseconds_per_tick <= 0.0 || milliseconds_per_tick.abs() < 1.0e-6 {
            return false;
        }
        let mut rate = quartz_metronome::FQuartzClockTickRate::default();
        rate.set_milliseconds_per_tick(
            milliseconds_per_tick as f64,
            self.raw_handle.get_sample_rate(),
        );
        self.set_tick_rate_internal(
            "UQuartzClockHandle::SetMillisecondsPerTick",
            boundary,
            callback,
            rate,
        )
    }

    /// Change clock speed in ticks per second on `boundary`.
    pub fn set_ticks_per_second(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        ticks_per_second: f32,
    ) -> bool {
        if ticks_per_second <= 0.0 || ticks_per_second.abs() < 1.0e-6 {
            return false;
        }
        let mut rate = quartz_metronome::FQuartzClockTickRate::default();
        rate.set_seconds_per_tick(
            1.0 / ticks_per_second as f64,
            self.raw_handle.get_sample_rate(),
        );
        self.set_tick_rate_internal(
            "UQuartzClockHandle::SetTicksPerSecond",
            boundary,
            callback,
            rate,
        )
    }

    /// Change clock speed in seconds per tick on `boundary`.
    pub fn set_seconds_per_tick(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        seconds_per_tick: f32,
    ) -> bool {
        if seconds_per_tick <= 0.0 || seconds_per_tick.abs() < 1.0e-6 {
            return false;
        }
        let mut rate = quartz_metronome::FQuartzClockTickRate::default();
        rate.set_seconds_per_tick(seconds_per_tick as f64, self.raw_handle.get_sample_rate());
        self.set_tick_rate_internal(
            "UQuartzClockHandle::SetSecondsPerTick",
            boundary,
            callback,
            rate,
        )
    }

    /// Change clock speed in 1/32nd notes per minute on `boundary`.
    pub fn set_thirty_second_notes_per_minute(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        tsnpm: f32,
    ) -> bool {
        if tsnpm <= 0.0 || tsnpm.abs() < 1.0e-6 {
            return false;
        }
        let mut rate = quartz_metronome::FQuartzClockTickRate::default();
        rate.set_thirty_second_notes_per_minute(tsnpm as f64, self.raw_handle.get_sample_rate());
        self.set_tick_rate_internal(
            "UQuartzClockHandle::SetThirtySecondNotesPerMinute",
            boundary,
            callback,
            rate,
        )
    }

    /// Change clock speed in quarter-note beats per minute on `boundary`.
    pub fn set_beats_per_minute(
        &mut self,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        bpm: f32,
    ) -> bool {
        if bpm <= 0.0 || bpm.abs() < 1.0e-6 {
            return false;
        }
        let mut rate = quartz_metronome::FQuartzClockTickRate::default();
        rate.set_beats_per_minute(bpm as f64, self.raw_handle.get_sample_rate());
        self.set_tick_rate_internal(
            "UQuartzClockHandle::SetBeatsPerMinute",
            boundary,
            callback,
            rate,
        )
    }

    /// Send a scheduled tick-rate change command onto the bound clock.
    fn set_tick_rate_internal(
        &mut self,
        caller: &str,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
        new_tick_rate: quartz_metronome::FQuartzClockTickRate,
    ) -> bool {
        let data = self.build_request_data(
            quartz_quantized_commands::FQuartzCommandKind::TickRateChange {
                tick_rate: new_tick_rate,
            },
            "",
            boundary,
            callback,
        );
        let has_dev = self.has_audio_device;
        self.send_command_or_raise(
            caller,
            Box::new(move |clock| clock.add_quantized_request_deferred(data, has_dev)),
        )
    }

    /// Query the current tick rate from the clock proxy if still valid.
    pub fn get_current_tick_rate(&self) -> Option<quartz_metronome::FQuartzClockTickRate> {
        if self.raw_handle.is_valid() {
            Some(self.raw_handle.get_tick_rate())
        } else {
            None
        }
    }

    /// Return current milliseconds per tick or `0.0` if disconnected.
    pub fn get_milliseconds_per_tick(&self) -> f32 {
        self.get_current_tick_rate()
            .map(|r| r.get_milliseconds_per_tick(self.raw_handle.get_sample_rate()) as f32)
            .unwrap_or(0.0)
    }

    /// Return current ticks per second or `0.0` if disconnected.
    pub fn get_ticks_per_second(&self) -> f32 {
        let Some(rate) = self.get_current_tick_rate() else {
            return 0.0;
        };
        let sec = rate.get_seconds_per_tick(self.raw_handle.get_sample_rate());
        if sec.abs() > 1.0e-9 {
            (1.0 / sec) as f32
        } else {
            0.0
        }
    }

    /// Return current seconds per tick or `0.0` if disconnected.
    pub fn get_seconds_per_tick(&self) -> f32 {
        self.get_current_tick_rate()
            .map(|r| r.get_seconds_per_tick(self.raw_handle.get_sample_rate()) as f32)
            .unwrap_or(0.0)
    }

    /// Return current 1/32nd notes per minute or `0.0` if disconnected.
    pub fn get_thirty_second_notes_per_minute(&self) -> f32 {
        self.get_current_tick_rate()
            .map(|r| r.get_thirty_second_notes_per_minute(self.raw_handle.get_sample_rate()) as f32)
            .unwrap_or(0.0)
    }

    /// Return current beats per minute or `0.0` if disconnected.
    pub fn get_beats_per_minute(&self) -> f32 {
        self.get_current_tick_rate()
            .map(|r| r.get_beats_per_minute(self.raw_handle.get_sample_rate()) as f32)
            .unwrap_or(0.0)
    }

    /// Estimate fractional beat progress `[0, 1)` incorporating phase and millisecond offsets.
    pub fn get_beat_progress_percent(
        &self,
        quantization: quartz_metronome::EQuartzCommandQuantization,
        mut phase_offset: f32,
        ms_offset: f32,
    ) -> f32 {
        if !self.raw_handle.is_valid()
            || quantization == quartz_metronome::EQuartzCommandQuantization::None
        {
            return 0.0;
        }
        let ms_in_quant = 1000.0
            * self
                .raw_handle
                .get_duration_of_quantization_type_in_seconds(quantization, 1.0);
        if ms_in_quant.abs() > 1.0e-6 {
            phase_offset += ms_offset / ms_in_quant;
        }
        (phase_offset + self.raw_handle.get_beat_progress_percent(quantization)).rem_euclid(1.0)
    }

    /// Build request metadata binding this handle's subscriber queue and delegate callback.
    pub fn build_request_data(
        &mut self,
        kind: quartz_quantized_commands::FQuartzCommandKind,
        other_clock_name: &str,
        boundary: quartz_metronome::FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
    ) -> quartz_quantized_commands::FQuartzQuantizedRequestData {
        let mut req = quartz_quantized_commands::FQuartzQuantizedRequestData {
            clock_name: self.current_clock_id.clone(),
            other_clock_name: other_clock_name.to_string(),
            quantized_command: Some(Arc::new(Mutex::new(
                quartz_quantized_commands::FQuartzQuantizedCommand::with_kind(kind),
            ))),
            quantization_boundary: boundary,
            game_thread_subscribers: Vec::new(),
            game_thread_delegate_id: -1,
        };
        req.game_thread_subscribers
            .push(self.get_quartz_subscriber());
        req.game_thread_delegate_id = self.add_command_delegate(callback);
        req
    }
}

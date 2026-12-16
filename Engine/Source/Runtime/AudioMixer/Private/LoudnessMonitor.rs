use crate::loudness_accumulator::{
    FGatedLoudnessHistogram, FLoudnessHistogram, FLoudnessSlidingWindow, bs1770,
};
use crate::loudness_block_meter::{FLoudnessBlock, FLoudnessBlockMeter};
use crossbeam_queue::ArrayQueue;
use hashbrown::HashMap;
use signal_processing::audio_channel_utils::EAudioMixerChannel;
use signal_processing::dsp::convert_to_decibels_with_floor;
use smallvec::SmallVec;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Unique handle identifying an open measurement segment.
pub type FLoudnessSegmentId = i32;

const MAX_OPEN_SEGMENTS: usize = 8;
const RENDER_BLOCK_QUEUE_CAPACITY: usize = 128;
const SEGMENT_START_TRANSITION_BLOCKS: i32 = 2;
const GAIN_CHANGE_TRANSITION_BLOCKS: i32 = 3;
const INJECT_CHUNK_FRAMES: usize = 1024;
const PRECEDING_SHORT_TERM_BLOCKS: f64 = (FLoudnessSlidingWindow::NUM_SHORT_TERM_BLOCKS
    - FLoudnessSlidingWindow::NUM_MOMENTARY_BLOCKS) as f64;

static NEXT_MONITOR_INSTANCE_ID: AtomicU32 = AtomicU32::new(1);
static NEXT_SEGMENT_ID: AtomicI32 = AtomicI32::new(1);

/// Runtime settings mirroring `au.LoudnessMonitor.*` console variables.
#[derive(Clone, Debug, PartialEq)]
pub struct FLoudnessMonitorConfig {
    pub b_enabled: bool,
    pub b_true_peak_enabled: bool,
    pub inject_mode: i32,
    pub inject_level_dbfs: f32,
    pub inject_frequency_hz: f32,
    pub b_inject_audible: bool,
    pub inject_burst_on_sec: f32,
    pub inject_burst_period_sec: f32,
    pub jump_threshold_lu: f32,
    pub jump_floor_lufs: f32,
    pub jump_debounce_sec: f32,
    pub loud_ceiling_lufs: f32,
    pub very_loud_ceiling_lufs: f32,
}

impl Default for FLoudnessMonitorConfig {
    /// Initialize defaults matching UE 6 `au.LoudnessMonitor.*` CVar initial values.
    fn default() -> Self {
        Self {
            b_enabled: false,
            b_true_peak_enabled: true,
            inject_mode: 0,
            inject_level_dbfs: -14.0,
            inject_frequency_hz: 1000.0,
            b_inject_audible: false,
            inject_burst_on_sec: 1.0,
            inject_burst_period_sec: 10.0,
            jump_threshold_lu: 10.0,
            jump_floor_lufs: -20.0,
            jump_debounce_sec: 2.0,
            loud_ceiling_lufs: -14.0,
            very_loud_ceiling_lufs: -10.0,
        }
    }
}

/// Optional per-segment jump and ceiling overrides matching `FLoudnessSegmentSettings`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FLoudnessSegmentSettings {
    pub jump_threshold_lu: Option<f32>,
    pub jump_floor_lufs: Option<f32>,
    pub jump_debounce_sec: Option<f32>,
    pub loud_ceiling_lufs: Option<f32>,
    pub very_loud_ceiling_lufs: Option<f32>,
}

/// Summary statistics emitted at checkpoint or end matching `FLoudnessSummary`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLoudnessSummary {
    pub measured_sec: f32,
    pub excluded_sec: f32,
    pub silent_sec: f32,
    pub integrated_lufs: Option<f32>,
    pub loudness_range_lu: Option<f32>,
    pub max_momentary_lufs: f32,
    pub max_short_term_lufs: f32,
    pub loudness_jump_count: i32,
    pub max_loudness_jump_lu: f32,
    pub max_peak_db: f32,
    pub b_peak_is_true_peak: bool,
    pub clipped_sec: f32,
    pub loud_sec: f32,
    pub very_loud_sec: f32,
    pub short_term_histogram_sec: [f32; Self::NUM_SHORT_TERM_HISTOGRAM_BUCKETS],
    pub user_gain_db: f32,
    pub b_user_gain_changed: bool,
    pub b_is_synthetic: bool,
}

impl FLoudnessSummary {
    pub const HEURISTIC_VERSION: i32 = 2;
    pub const NUM_SHORT_TERM_HISTOGRAM_BUCKETS: usize = 14;
    pub const SHORT_TERM_HISTOGRAM_MIN_LUFS: f32 = -50.0;
    pub const SHORT_TERM_HISTOGRAM_BUCKET_WIDTH_LU: f32 = 3.0;
}

impl Default for FLoudnessSummary {
    fn default() -> Self {
        Self {
            measured_sec: 0.0,
            excluded_sec: 0.0,
            silent_sec: 0.0,
            integrated_lufs: None,
            loudness_range_lu: None,
            max_momentary_lufs: bs1770::MIN_LUFS,
            max_short_term_lufs: bs1770::MIN_LUFS,
            loudness_jump_count: 0,
            max_loudness_jump_lu: 0.0,
            max_peak_db: bs1770::MIN_LUFS,
            b_peak_is_true_peak: true,
            clipped_sec: 0.0,
            loud_sec: 0.0,
            very_loud_sec: 0.0,
            short_term_histogram_sec: [0.0; Self::NUM_SHORT_TERM_HISTOGRAM_BUCKETS],
            user_gain_db: 0.0,
            b_user_gain_changed: false,
            b_is_synthetic: false,
        }
    }
}

/// Uncompensated live 100ms block reading matching `FLoudnessLiveReading`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLoudnessLiveReading {
    pub momentary_lufs: f32,
    pub short_term_lufs: f32,
    pub peak_db: f32,
    pub b_peak_is_true_peak: bool,
}

impl Default for FLoudnessLiveReading {
    fn default() -> Self {
        Self {
            momentary_lufs: bs1770::MIN_LUFS,
            short_term_lufs: bs1770::MIN_LUFS,
            peak_db: bs1770::MIN_LUFS,
            b_peak_is_true_peak: false,
        }
    }
}

struct FRenderBlock {
    block: FLoudnessBlock,
    generation: u32,
    b_excluded: bool,
    b_injected: bool,
    b_discontinuity: bool,
    num_dropped_before: i32,
}

#[derive(Default)]
struct FBlockCounts {
    measured: i64,
    excluded: i64,
    silent: i64,
    clipped: i64,
    loud: i64,
    very_loud: i64,
    short_term_histogram: [i64; FLoudnessSummary::NUM_SHORT_TERM_HISTOGRAM_BUCKETS],
}

struct FSegment {
    block_duration_sec: f32,
    jump_threshold_lu: f32,
    jump_floor_lufs: f32,
    jump_debounce_blocks: i64,
    loud_ceiling_lufs: f32,
    very_loud_ceiling_lufs: f32,
    sliding_loudness: FLoudnessSlidingWindow,
    num_audible_blocks_in_a_row: usize,
    momentary_histogram: FGatedLoudnessHistogram,
    short_term_histogram: FLoudnessHistogram,
    summary: FLoudnessSummary,
    num_blocks: FBlockCounts,
    compensation_amplitude: f32,
    compensation_power: f64,
    b_user_gain_muted: bool,
    num_transition_blocks: i32,
    block_index: i64,
    last_jump_block_index: i64,
}

impl FSegment {
    /// Construct one accumulating measurement segment from overrides and defaults.
    fn new(
        settings: &FLoudnessSegmentSettings,
        config: &FLoudnessMonitorConfig,
        block_duration_sec: f32,
    ) -> Self {
        let debounce_sec = settings
            .jump_debounce_sec
            .unwrap_or(config.jump_debounce_sec);
        Self {
            block_duration_sec,
            jump_threshold_lu: settings
                .jump_threshold_lu
                .unwrap_or(config.jump_threshold_lu),
            jump_floor_lufs: settings.jump_floor_lufs.unwrap_or(config.jump_floor_lufs),
            jump_debounce_blocks: (debounce_sec / block_duration_sec.max(1.0e-6)).ceil() as i64,
            loud_ceiling_lufs: settings
                .loud_ceiling_lufs
                .unwrap_or(config.loud_ceiling_lufs),
            very_loud_ceiling_lufs: settings
                .very_loud_ceiling_lufs
                .unwrap_or(config.very_loud_ceiling_lufs),
            sliding_loudness: FLoudnessSlidingWindow::default(),
            num_audible_blocks_in_a_row: 0,
            momentary_histogram: FGatedLoudnessHistogram::default(),
            short_term_histogram: FLoudnessHistogram::default(),
            summary: FLoudnessSummary::default(),
            num_blocks: FBlockCounts::default(),
            compensation_amplitude: 1.0,
            compensation_power: 1.0,
            b_user_gain_muted: false,
            num_transition_blocks: SEGMENT_START_TRANSITION_BLOCKS,
            block_index: 0,
            last_jump_block_index: i64::from(i32::MIN),
        }
    }

    /// Update linear post-dynamics user gain compensated out of measurements.
    fn set_user_gain(&mut self, in_linear_gain: f32) {
        let new_db = linear_to_db(in_linear_gain);
        if (new_db - self.summary.user_gain_db).abs() > 1.0e-6 {
            self.summary.b_user_gain_changed |= self.num_blocks.measured > 0;
            if self.block_index > 0 {
                self.num_transition_blocks = self
                    .num_transition_blocks
                    .max(GAIN_CHANGE_TRANSITION_BLOCKS);
            }
        }
        self.summary.user_gain_db = new_db;
        self.b_user_gain_muted = in_linear_gain <= 1.0e-8;
        self.compensation_amplitude = if self.b_user_gain_muted {
            1.0
        } else {
            1.0 / in_linear_gain
        };
        let amp64 = f64::from(self.compensation_amplitude);
        self.compensation_power = amp64 * amp64;
    }

    fn add_excluded_blocks(&mut self, count: i64) {
        self.num_blocks.excluded += count;
        self.sliding_loudness.reset();
    }

    fn add_dropped_blocks(&mut self, count: i64) {
        self.block_index += count;
        self.add_excluded_blocks(count);
    }

    fn reset_sliding_loudness(&mut self) {
        self.sliding_loudness.reset();
        self.num_audible_blocks_in_a_row = 0;
    }

    /// Fold one 100ms block into histograms, ceilings, and jump detector.
    fn add_block(&mut self, block: &FLoudnessBlock, b_excluded: bool, b_injected: bool) {
        self.block_index += 1;
        let in_transition = self.num_transition_blocks > 0;
        self.num_transition_blocks = (self.num_transition_blocks - 1).max(0);
        if b_excluded || self.b_user_gain_muted || in_transition {
            self.add_excluded_blocks(1);
            return;
        }
        self.num_blocks.measured += 1;
        self.summary.b_is_synthetic |= b_injected;
        self.summary.max_peak_db = self
            .summary
            .max_peak_db
            .max(linear_to_db(block.peak * self.compensation_amplitude));
        self.summary.b_peak_is_true_peak &= block.b_is_true_peak;
        if block.num_clipped_samples > 0 {
            self.num_blocks.clipped += 1;
        }

        let comp_ms = block.weighted_mean_square * self.compensation_power;
        self.sliding_loudness.add_block(comp_ms);
        let abs_gate = bs1770::lufs_to_mean_square(bs1770::ABSOLUTE_GATE_LUFS);
        self.num_audible_blocks_in_a_row = if comp_ms > abs_gate {
            self.num_audible_blocks_in_a_row + 1
        } else {
            0
        };
        if !self.sliding_loudness.is_momentary_valid() {
            return;
        }

        let mom_ms = self.sliding_loudness.get_momentary_mean_square();
        let mom_lufs = bs1770::mean_square_to_lufs(mom_ms);
        self.momentary_histogram.add(mom_ms);
        self.summary.max_momentary_lufs = self.summary.max_momentary_lufs.max(mom_lufs);
        if mom_lufs <= bs1770::ABSOLUTE_GATE_LUFS {
            self.num_blocks.silent += 1;
        }
        if !self.sliding_loudness.is_short_term_valid() {
            return;
        }

        let st_ms = self.sliding_loudness.get_short_term_mean_square();
        let st_lufs = bs1770::mean_square_to_lufs(st_ms);
        self.short_term_histogram.add(st_ms);
        self.summary.max_short_term_lufs = self.summary.max_short_term_lufs.max(st_lufs);
        if st_lufs > bs1770::ABSOLUTE_GATE_LUFS {
            let bucket = (((st_lufs - FLoudnessSummary::SHORT_TERM_HISTOGRAM_MIN_LUFS)
                / FLoudnessSummary::SHORT_TERM_HISTOGRAM_BUCKET_WIDTH_LU)
                .floor() as isize)
                .clamp(
                    0,
                    FLoudnessSummary::NUM_SHORT_TERM_HISTOGRAM_BUCKETS as isize - 1,
                ) as usize;
            self.num_blocks.short_term_histogram[bucket] += 1;
        }
        if st_lufs > self.loud_ceiling_lufs {
            self.num_blocks.loud += 1;
        }
        if st_lufs > self.very_loud_ceiling_lufs {
            self.num_blocks.very_loud += 1;
        }

        self.evaluate_jump(mom_ms, mom_lufs, st_ms);
    }

    fn evaluate_jump(&mut self, mom_ms: f64, mom_lufs: f32, st_ms: f64) {
        if mom_lufs < self.jump_floor_lufs
            || self.num_audible_blocks_in_a_row < FLoudnessSlidingWindow::NUM_SHORT_TERM_BLOCKS
        {
            return;
        }
        let st_len = FLoudnessSlidingWindow::NUM_SHORT_TERM_BLOCKS as f64;
        let mom_len = FLoudnessSlidingWindow::NUM_MOMENTARY_BLOCKS as f64;
        let preceding_ms =
            ((st_ms * st_len - mom_ms * mom_len) / PRECEDING_SHORT_TERM_BLOCKS).max(0.0);
        let preceding_lufs = bs1770::mean_square_to_lufs(preceding_ms);
        let jump_lu = mom_lufs - preceding_lufs;
        self.summary.max_loudness_jump_lu = self.summary.max_loudness_jump_lu.max(jump_lu);
        if jump_lu >= self.jump_threshold_lu
            && self.block_index - self.last_jump_block_index >= self.jump_debounce_blocks
        {
            self.summary.loudness_jump_count += 1;
            self.last_jump_block_index = self.block_index;
        }
    }

    fn make_summary(&self) -> FLoudnessSummary {
        let to_sec = |n: i64| -> f32 { (n as f64 * f64::from(self.block_duration_sec)) as f32 };
        let mut out = self.summary;
        out.measured_sec = to_sec(self.num_blocks.measured);
        out.excluded_sec = to_sec(self.num_blocks.excluded);
        out.silent_sec = to_sec(self.num_blocks.silent);
        out.clipped_sec = to_sec(self.num_blocks.clipped);
        out.loud_sec = to_sec(self.num_blocks.loud);
        out.very_loud_sec = to_sec(self.num_blocks.very_loud);
        for (i, dst) in out.short_term_histogram_sec.iter_mut().enumerate() {
            *dst = to_sec(self.num_blocks.short_term_histogram[i]);
        }
        out.integrated_lufs = self.momentary_histogram.compute_gated_loudness();
        out.loudness_range_lu = self.short_term_histogram.compute_loudness_range();
        out
    }
}

type LiveListener = Box<dyn FnMut(&FLoudnessLiveReading) + Send>;

struct RenderPipeline {
    meter: FLoudnessBlockMeter,
    inject_scratch: Vec<f32>,
    inject_phase: f64,
    inject_elapsed_frames: i64,
    inject_noise_state: u32,
    last_inject_mode: i32,
    num_mismatched_frames: i32,
    b_tap_buffer_since_render_exit: bool,
    meter_generation: u32,
    b_block_excluded: bool,
    b_block_injected: bool,
    b_pending_discontinuity: bool,
}

/// Real-time BS.1770 output and submix loudness monitor matching `Audio::FLoudnessMonitor`.
pub struct FLoudnessMonitor {
    config: Arc<Mutex<FLoudnessMonitorConfig>>,
    instance_id: u32,
    sample_rate: f32,
    block_duration_sec: f32,
    render: Mutex<RenderPipeline>,
    b_output_is_null_device: AtomicBool,
    render_blocks: ArrayQueue<FRenderBlock>,
    b_render_active: AtomicBool,
    render_selection: AtomicU32,
    num_pending_dropped_blocks: AtomicI32,
    b_tap_silent: AtomicBool,
    tapped_submix_id: AtomicI32,
    meter_num_channels: AtomicI32,
    num_mismatched_buffers: AtomicI32,
    b_true_peak_requested: AtomicBool,
    sliding_loudness: FLoudnessSlidingWindow,
    segments: HashMap<FLoudnessSegmentId, FSegment>,
    drained_generation: u32,
    live_reading: Option<FLoudnessLiveReading>,
    pending_live_readings: Vec<FLoudnessLiveReading>,
    next_listener_id: u64,
    live_listeners: Vec<(u64, LiveListener)>,
}

impl FLoudnessMonitor {
    /// Construct a monitor tracking `in_channel_types` at `in_sample_rate`.
    pub fn new(
        in_channel_types: &[EAudioMixerChannel],
        in_sample_rate: f32,
        config: Arc<Mutex<FLoudnessMonitorConfig>>,
    ) -> Self {
        let meter = FLoudnessBlockMeter::new(in_channel_types, in_sample_rate);
        let block_duration_sec = meter.get_num_frames_per_block() as f32 / in_sample_rate.max(1.0);
        let inject_scratch = vec![0.0; INJECT_CHUNK_FRAMES * in_channel_types.len()];
        let true_peak = config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .b_true_peak_enabled;
        Self {
            config,
            instance_id: NEXT_MONITOR_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
            sample_rate: in_sample_rate,
            block_duration_sec,
            render: Mutex::new(RenderPipeline {
                meter,
                inject_scratch,
                inject_phase: 0.0,
                inject_elapsed_frames: 0,
                inject_noise_state: 0x9E37_79B9,
                last_inject_mode: 0,
                num_mismatched_frames: 0,
                b_tap_buffer_since_render_exit: false,
                meter_generation: 0,
                b_block_excluded: false,
                b_block_injected: false,
                b_pending_discontinuity: false,
            }),
            b_output_is_null_device: AtomicBool::new(false),
            render_blocks: ArrayQueue::new(RENDER_BLOCK_QUEUE_CAPACITY),
            b_render_active: AtomicBool::new(false),
            render_selection: AtomicU32::new(0),
            num_pending_dropped_blocks: AtomicI32::new(0),
            b_tap_silent: AtomicBool::new(false),
            tapped_submix_id: AtomicI32::new(-1),
            meter_num_channels: AtomicI32::new(in_channel_types.len() as i32),
            num_mismatched_buffers: AtomicI32::new(0),
            b_true_peak_requested: AtomicBool::new(true_peak),
            sliding_loudness: FLoudnessSlidingWindow::default(),
            segments: HashMap::new(),
            drained_generation: 0,
            live_reading: None,
            pending_live_readings: Vec::new(),
            next_listener_id: 0,
            live_listeners: Vec::new(),
        }
    }

    /// Return unique instance id for monitor lifecycle identity across device re-inits.
    pub fn get_instance_id(&self) -> u32 {
        self.instance_id
    }

    /// Return whether `au.LoudnessMonitor.Enabled` currently permits measurement.
    pub fn is_enabled(&self) -> bool {
        self.config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .b_enabled
    }

    /// Return shared configuration handle so tests/CVars can adjust monitor knobs.
    pub fn config(&self) -> &Arc<Mutex<FLoudnessMonitorConfig>> {
        &self.config
    }

    /// Return whether a non-null submix tap is currently selected as measurement source.
    pub fn is_measuring_submix_tap(&self) -> bool {
        (self.render_selection.load(Ordering::Relaxed) & 1) != 0
    }

    /// Select a submix id to tap (`Some(id)`) or restore final mixer device output (`None`).
    pub fn set_measured_submix_tap(&mut self, submix_id: Option<u32>) {
        let new_val = submix_id.map(|id| id as i32).unwrap_or(-1);
        if self.tapped_submix_id.load(Ordering::Relaxed) == new_val {
            return;
        }
        self.drain_render_blocks();
        self.tapped_submix_id.store(new_val, Ordering::Release);
        self.advance_selection(submix_id.is_some());
    }

    /// Adopt a new channel layout on device swap cleanly across render callbacks.
    pub fn on_device_swap(&self, in_channel_types: &[EAudioMixerChannel]) {
        let mut r = self.render.lock().unwrap_or_else(|p| p.into_inner());
        r.meter = FLoudnessBlockMeter::new(in_channel_types, self.sample_rate);
        r.inject_scratch = vec![0.0; INJECT_CHUNK_FRAMES * in_channel_types.len()];
        r.meter
            .set_true_peak_enabled(self.b_true_peak_requested.load(Ordering::Relaxed));
        self.meter_num_channels
            .store(in_channel_types.len() as i32, Ordering::Relaxed);
        r.b_block_excluded = false;
        r.b_block_injected = false;
        r.b_pending_discontinuity = true;
    }

    /// Process a submix buffer when `submix_id` matches the active submix tap.
    pub fn on_new_submix_buffer(&self, submix_id: u32, audio_data: &[f32], num_channels: i32) {
        let sel = self.render_selection.load(Ordering::Acquire);
        if (sel & 1) != 0 && self.tapped_submix_id.load(Ordering::Acquire) == submix_id as i32 {
            let mut r = self.render.lock().unwrap_or_else(|p| p.into_inner());
            r.b_tap_buffer_since_render_exit = true;
            self.measure_buffer(&mut r, audio_data, num_channels, false, sel);
        }
    }

    /// Process the mixer's final output buffer, injecting configured test signals if requested.
    pub fn on_render_exit(
        &self,
        output_buffer: &mut [f32],
        num_channels: i32,
        b_output_is_null_device: bool,
    ) {
        self.b_output_is_null_device
            .store(b_output_is_null_device, Ordering::Relaxed);
        let cfg = self
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        self.b_true_peak_requested
            .store(cfg.b_true_peak_enabled, Ordering::Relaxed);

        let mut r = self.render.lock().unwrap_or_else(|p| p.into_inner());
        let mut b_injected_audible = false;
        if cfg.inject_mode != 0
            && cfg.b_inject_audible
            && self.b_render_active.load(Ordering::Relaxed)
            && num_channels == r.meter.get_num_channels()
            && num_channels > 0
            && output_buffer.len().is_multiple_of(num_channels as usize)
        {
            let ch = num_channels as usize;
            let frames = output_buffer.len() / ch;
            let mut offset = 0usize;
            while offset < frames {
                let chunk_frames = INJECT_CHUNK_FRAMES.min(frames - offset);
                let slice = &mut output_buffer[offset * ch..(offset + chunk_frames) * ch];
                b_injected_audible |= add_injected_signal(&mut r, &cfg, self.sample_rate, slice);
                offset += chunk_frames;
            }
        } else if cfg.inject_mode == 0 {
            r.last_inject_mode = 0;
        }

        let sel = self.render_selection.load(Ordering::Acquire);
        if (sel & 1) == 0 {
            self.measure_buffer(&mut r, output_buffer, num_channels, b_injected_audible, sel);
        } else if !r.b_tap_buffer_since_render_exit
            && self.b_render_active.load(Ordering::Relaxed)
            && num_channels > 0
        {
            let frames = output_buffer.len() as i32 / num_channels;
            self.add_unmeasured_frames(&mut r, frames);
            self.b_tap_silent.store(true, Ordering::Relaxed);
        }
        r.b_tap_buffer_since_render_exit = false;
    }

    /// Open a new measurement segment, or return `-1` when disabled or over limit.
    pub fn begin_segment(&mut self, settings: FLoudnessSegmentSettings) -> FLoudnessSegmentId {
        if !self.is_enabled() {
            return -1;
        }
        self.drain_render_blocks();
        if self.segments.len() >= MAX_OPEN_SEGMENTS {
            return -1;
        }
        let seg_id = NEXT_SEGMENT_ID.fetch_add(1, Ordering::Relaxed);
        let cfg = self
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        self.segments.insert(
            seg_id,
            FSegment::new(&settings, &cfg, self.block_duration_sec),
        );
        self.update_render_active();
        seg_id
    }

    /// Snapshot cumulative measurements without closing `seg_id`.
    pub fn checkpoint_segment(&mut self, seg_id: FLoudnessSegmentId) -> Option<FLoudnessSummary> {
        if !self.is_enabled() {
            return None;
        }
        self.drain_render_blocks();
        self.segments.get(&seg_id).map(FSegment::make_summary)
    }

    /// Return final measurements and close `seg_id`.
    pub fn end_segment(&mut self, seg_id: FLoudnessSegmentId) -> Option<FLoudnessSummary> {
        if !self.is_enabled() {
            self.update_render_active();
            return None;
        }
        self.drain_render_blocks();
        let seg = self.segments.remove(&seg_id)?;
        self.update_render_active();
        Some(seg.make_summary())
    }

    /// Apply main user gain compensation to `seg_id` cleanly across blocks.
    pub fn set_segment_user_gain(&mut self, seg_id: FLoudnessSegmentId, linear_gain: f32) {
        self.drain_render_blocks();
        if let Some(seg) = self.segments.get_mut(&seg_id) {
            seg.set_user_gain(linear_gain);
        }
    }

    /// Return number of currently open loudness segments.
    pub fn get_num_open_segments(&self) -> usize {
        self.segments.len()
    }

    /// Subscribe a live 100ms block reading listener; returns `0` if monitoring is disabled.
    pub fn add_live_reading_listener(
        &mut self,
        cb: impl FnMut(&FLoudnessLiveReading) + Send + 'static,
    ) -> u64 {
        if !self.is_enabled() {
            return 0;
        }
        self.next_listener_id += 1;
        let id = self.next_listener_id;
        self.live_listeners.push((id, Box::new(cb)));
        self.update_render_active();
        id
    }

    /// Unsubscribe a live reading listener by handle id.
    pub fn remove_live_reading_listener(&mut self, handle: u64) {
        self.live_listeners.retain(|(id, _)| *id != handle);
        self.update_render_active();
    }

    /// Return most recent uncompensated live reading when enabled and active.
    pub fn get_live_reading(&self) -> Option<FLoudnessLiveReading> {
        if self.is_enabled() {
            self.live_reading
        } else {
            None
        }
    }

    /// Drain render blocks and dispatch live reading notifications on the game thread.
    pub fn tick(&mut self) {
        let cfg = self
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        self.b_true_peak_requested
            .store(cfg.b_true_peak_enabled, Ordering::Relaxed);
        self.update_render_active();
        self.drain_render_blocks();
        if self.pending_live_readings.is_empty() || !cfg.b_enabled {
            self.pending_live_readings.clear();
            return;
        }
        let batch = std::mem::take(&mut self.pending_live_readings);
        for reading in &batch {
            for (_, listener) in &mut self.live_listeners {
                listener(reading);
            }
        }
    }

    fn advance_selection(&mut self, b_submix_tap: bool) {
        let cur_gen = self.render_selection.load(Ordering::Relaxed) >> 1;
        let next_sel = ((cur_gen + 1) << 1) | u32::from(b_submix_tap);
        self.render_selection.store(next_sel, Ordering::Release);
        self.live_reading = None;
        self.pending_live_readings.clear();
    }

    fn update_render_active(&mut self) {
        let enabled = self.is_enabled();
        if !enabled {
            self.segments.clear();
            self.pending_live_readings.clear();
            self.live_listeners.clear();
        }
        let should_be_active =
            enabled && (!self.segments.is_empty() || !self.live_listeners.is_empty());
        if should_be_active == self.b_render_active.load(Ordering::Relaxed) {
            return;
        }
        if should_be_active {
            self.advance_selection(self.is_measuring_submix_tap());
        } else {
            self.live_reading = None;
        }
        self.b_render_active
            .store(should_be_active, Ordering::Relaxed);
    }

    fn drain_render_blocks(&mut self) {
        while let Some(rb) = self.render_blocks.pop() {
            let cur_gen = self.render_selection.load(Ordering::Acquire) >> 1;
            if cur_gen != self.drained_generation {
                self.reset_sliding_loudness();
                self.drained_generation = cur_gen;
            }
            if rb.generation != cur_gen {
                continue;
            }
            if rb.num_dropped_before > 0 {
                self.account_for_dropped_blocks(rb.num_dropped_before);
            }
            if rb.b_discontinuity {
                self.reset_sliding_loudness();
            }
            if rb.b_excluded {
                self.sliding_loudness.reset();
                self.live_reading = None;
            } else {
                self.sliding_loudness
                    .add_block(rb.block.weighted_mean_square);
            }
            for seg in self.segments.values_mut() {
                seg.add_block(&rb.block, rb.b_excluded, rb.b_injected);
            }
            if !rb.b_excluded
                && self.sliding_loudness.is_momentary_valid()
                && self.b_render_active.load(Ordering::Relaxed)
            {
                let reading = FLoudnessLiveReading {
                    momentary_lufs: bs1770::mean_square_to_lufs(
                        self.sliding_loudness.get_momentary_mean_square(),
                    ),
                    short_term_lufs: if self.sliding_loudness.is_short_term_valid() {
                        bs1770::mean_square_to_lufs(
                            self.sliding_loudness.get_short_term_mean_square(),
                        )
                    } else {
                        bs1770::MIN_LUFS
                    },
                    peak_db: linear_to_db(rb.block.peak),
                    b_peak_is_true_peak: rb.block.b_is_true_peak,
                };
                self.live_reading = Some(reading);
                if !self.live_listeners.is_empty()
                    && self.pending_live_readings.len() < RENDER_BLOCK_QUEUE_CAPACITY
                {
                    self.pending_live_readings.push(reading);
                }
            }
        }
        if self.render_blocks.is_empty() {
            let dropped = self.num_pending_dropped_blocks.swap(0, Ordering::AcqRel);
            if dropped > 0 {
                self.account_for_dropped_blocks(dropped);
            }
        }
    }

    fn reset_sliding_loudness(&mut self) {
        self.sliding_loudness.reset();
        for seg in self.segments.values_mut() {
            seg.reset_sliding_loudness();
        }
    }

    fn account_for_dropped_blocks(&mut self, count: i32) {
        self.sliding_loudness.reset();
        for seg in self.segments.values_mut() {
            seg.add_dropped_blocks(i64::from(count));
        }
    }

    fn add_unmeasured_frames(&self, r: &mut RenderPipeline, in_num_frames: i32) {
        r.num_mismatched_frames += in_num_frames;
        let per_block = r.meter.get_num_frames_per_block().max(1);
        let missed = r.num_mismatched_frames / per_block;
        if missed > 0 {
            r.num_mismatched_frames -= missed * per_block;
            self.num_pending_dropped_blocks
                .fetch_add(missed, Ordering::AcqRel);
        }
    }

    fn measure_buffer(
        &self,
        r: &mut RenderPipeline,
        buffer: &[f32],
        num_channels: i32,
        b_injected: bool,
        selection: u32,
    ) {
        if !self.b_render_active.load(Ordering::Relaxed) {
            return;
        }
        let gen_id = selection >> 1;
        r.meter
            .set_true_peak_enabled(self.b_true_peak_requested.load(Ordering::Relaxed));
        if gen_id != r.meter_generation {
            r.meter.reset();
            r.b_block_excluded = false;
            r.b_block_injected = false;
            r.num_mismatched_frames = 0;
            r.meter_generation = gen_id;
        }
        let expected_ch = r.meter.get_num_channels();
        if num_channels != expected_ch
            || num_channels <= 0
            || !buffer.len().is_multiple_of(expected_ch as usize)
        {
            self.num_mismatched_buffers.fetch_add(1, Ordering::Relaxed);
            let partial = r.meter.get_num_frames_in_block();
            r.meter.reset();
            r.b_block_excluded = false;
            r.b_block_injected = false;
            r.b_pending_discontinuity = true;
            let extra = if num_channels > 0 {
                buffer.len() as i32 / num_channels
            } else {
                0
            };
            self.add_unmeasured_frames(r, partial + extra);
            return;
        }

        let b_excluded = self.b_output_is_null_device.load(Ordering::Relaxed);
        let cfg = self
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if cfg.inject_mode != 0 && !cfg.b_inject_audible {
            let ch = expected_ch as usize;
            let frames = buffer.len() / ch;
            let mut offset = 0usize;
            while offset < frames {
                let chunk_frames = INJECT_CHUNK_FRAMES.min(frames - offset);
                let sample_count = chunk_frames * ch;
                let mut scratch: SmallVec<[f32; 256]> = SmallVec::new();
                scratch.extend_from_slice(&buffer[offset * ch..offset * ch + sample_count]);
                let inj = add_injected_signal(r, &cfg, self.sample_rate, &mut scratch);
                measure_chunk(
                    r,
                    &self.render_blocks,
                    &self.num_pending_dropped_blocks,
                    &scratch,
                    gen_id,
                    b_excluded,
                    inj,
                );
                offset += chunk_frames;
            }
            return;
        }
        measure_chunk(
            r,
            &self.render_blocks,
            &self.num_pending_dropped_blocks,
            buffer,
            gen_id,
            b_excluded,
            b_injected,
        );
    }
}

fn measure_chunk(
    r: &mut RenderPipeline,
    render_blocks: &ArrayQueue<FRenderBlock>,
    num_pending_dropped: &AtomicI32,
    chunk: &[f32],
    generation: u32,
    b_excluded: bool,
    b_injected: bool,
) {
    r.b_block_excluded |= b_excluded;
    r.b_block_injected |= b_injected;
    let meter = &mut r.meter;
    let mut b_excl = r.b_block_excluded;
    let mut b_inj = r.b_block_injected;
    let mut b_disc = r.b_pending_discontinuity;

    meter.process_audio(chunk, |block| {
        let dropped = num_pending_dropped.swap(0, Ordering::Relaxed);
        let rb = FRenderBlock {
            block: *block,
            generation,
            b_excluded: b_excl || block.b_has_non_finite,
            b_injected: b_inj,
            b_discontinuity: b_disc,
            num_dropped_before: dropped,
        };
        if render_blocks.push(rb).is_ok() {
            b_disc = false;
        } else {
            num_pending_dropped.fetch_add(dropped + 1, Ordering::Relaxed);
        }
        b_excl = b_excluded;
        b_inj = b_injected;
    });

    r.b_block_excluded = b_excl;
    r.b_block_injected = b_inj;
    r.b_pending_discontinuity = b_disc;
    if r.meter.get_num_frames_in_block() == 0 {
        r.b_block_excluded = false;
        r.b_block_injected = false;
    }
}

fn add_injected_signal(
    r: &mut RenderPipeline,
    cfg: &FLoudnessMonitorConfig,
    sample_rate: f32,
    out_chunk: &mut [f32],
) -> bool {
    let mode = cfg.inject_mode;
    if mode != r.last_inject_mode {
        r.inject_phase = 0.0;
        r.inject_elapsed_frames = 0;
        r.last_inject_mode = mode;
    }
    let ch = r.meter.get_num_channels().max(1) as usize;
    let frames = out_chunk.len() / ch;
    let start_frame = r.inject_elapsed_frames;
    r.inject_elapsed_frames += frames as i64;

    let period = (f64::from(cfg.inject_burst_period_sec) * f64::from(sample_rate))
        .round()
        .max(1.0) as i64;
    let burst_on = (f64::from(cfg.inject_burst_on_sec) * f64::from(sample_rate)).round() as i64;
    let amp = 10.0f32.powf(cfg.inject_level_dbfs / 20.0);
    let noise_amp = amp * 1.5f32.sqrt();
    let phase_inc = std::f64::consts::TAU
        * f64::from(cfg.inject_frequency_hz.clamp(1.0, sample_rate * 0.5))
        / f64::from(sample_rate.max(1.0));
    let inj_ch = ch.min(2);

    let mut any = false;
    for frame in 0..frames {
        if mode == 3 && ((start_frame + frame as i64) % period) >= burst_on {
            continue;
        }
        any = true;
        let sample = if mode == 2 {
            r.inject_noise_state ^= r.inject_noise_state << 13;
            r.inject_noise_state ^= r.inject_noise_state >> 17;
            r.inject_noise_state ^= r.inject_noise_state << 5;
            noise_amp * ((r.inject_noise_state as f32 / u32::MAX as f32) * 2.0 - 1.0)
        } else {
            let s = amp * (r.inject_phase.sin() as f32);
            r.inject_phase = (r.inject_phase + phase_inc) % std::f64::consts::TAU;
            s
        };
        for c in 0..inj_ch {
            out_chunk[frame * ch + c] += sample;
        }
    }
    any
}

fn linear_to_db(in_linear: f32) -> f32 {
    if in_linear > 0.0 {
        convert_to_decibels_with_floor(in_linear, -160.0).max(bs1770::MIN_LUFS)
    } else {
        bs1770::MIN_LUFS
    }
}

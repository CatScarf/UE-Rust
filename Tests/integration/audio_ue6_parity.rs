use crate::integration::sim_oracle;
use audio_mixer::audio_device_notification_subsystem::EAudioDeviceChangedState;
use audio_mixer::audio_output_watchdog as watchdog;
use audio_mixer::loudness_accumulator::{
    FGatedLoudnessHistogram, FLoudnessHistogram, FLoudnessSlidingWindow, bs1770,
};
use audio_mixer::loudness_block_meter::FLoudnessBlockMeter;
use audio_mixer::loudness_monitor as monitor;
use niagara::vector_vm::FVectorVMRandomStream;
use signal_processing::audio_channel_utils::EAudioMixerChannel;
use signal_processing::dsp::convert_to_decibels;
use signal_processing::sample_rate_converter::FSampleRateConverter;
use std::sync::{Arc, Mutex};

const TEST_SAMPLE_RATE: f32 = 48_000.0;
const TEST_CALLBACK_FRAMES: usize = 480;
const SEGMENT_START_EXCLUDED_SEC: f32 = 0.3;
const TEST_SAMPLE_RATES: [f32; 5] = [22_050.0, 32_000.0, 44_100.0, 48_000.0, 96_000.0];

/// Build the white-box audio values compared against the external oracle.
fn whitebox_entries() -> Vec<(&'static str, Vec<u32>)> {
    let mut converter = FSampleRateConverter::new();
    converter.init(2.0, 1);
    let mut ratio_two = Vec::new();
    converter.process_full_buffer_f32(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0], &mut ratio_two);
    let ratio_two_words = ratio_two.iter().map(|value| value.to_bits()).collect();

    let mut converter = FSampleRateConverter::new();
    converter.init(0.5, 1);
    let mut ratio_half = Vec::new();
    converter.process_full_buffer_f32(&[0.0, 1.0, 2.0, 3.0], &mut ratio_half);
    let ratio_half_words = ratio_half.iter().map(|value| value.to_bits()).collect();

    let mut converter = FSampleRateConverter::new();
    converter.init(1.0, 1);
    let mut pcm = Vec::new();
    converter.process_full_buffer_i16(&[0, 32767, -32768, 16384], &mut pcm);
    let pcm_words = pcm.iter().map(|value| value.to_bits()).collect();

    let mut stream = FVectorVMRandomStream::new(5678);
    let random_words = (0..4).map(|_| stream.get_fraction().to_bits()).collect();
    vec![
        ("sample_rate_ratio2_output", ratio_two_words),
        ("sample_rate_ratio0_5_output", ratio_half_words),
        ("sample_rate_i16_ratio1_output", pcm_words),
        ("random_stream_5678", random_words),
    ]
}

fn check_near(label: &str, actual: f32, expected: f32, tol: f32) -> Result<(), String> {
    if (actual - expected).abs() <= tol {
        Ok(())
    } else {
        Err(format!(
            "{label}: actual={actual:.4} expected={expected:.4} tol={tol:.4}"
        ))
    }
}

struct StereoSineMeasurement {
    sample_rate: f32,
    meter: FLoudnessBlockMeter,
    sliding: FLoudnessSlidingWindow,
    momentary_hist: FGatedLoudnessHistogram,
    short_term_hist: FLoudnessHistogram,
    last_momentary_lufs: f32,
    last_short_term_lufs: f32,
    max_true_peak: f32,
    num_true_peak_blocks: i32,
    num_clipped_samples: i32,
    phase: f64,
}

impl StereoSineMeasurement {
    fn new(sample_rate: f32) -> Self {
        let channels = [
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
        ];
        Self {
            sample_rate,
            meter: FLoudnessBlockMeter::new(&channels, sample_rate),
            sliding: FLoudnessSlidingWindow::default(),
            momentary_hist: FGatedLoudnessHistogram::default(),
            short_term_hist: FLoudnessHistogram::default(),
            last_momentary_lufs: bs1770::MIN_LUFS,
            last_short_term_lufs: bs1770::MIN_LUFS,
            max_true_peak: 0.0,
            num_true_peak_blocks: 0,
            num_clipped_samples: 0,
            phase: 0.0,
        }
    }

    fn add_sine(&mut self, freq: f32, amplitude_dbfs: f32, seconds: f32) {
        let amp = 10.0f32.powf(amplitude_dbfs / 20.0);
        let phase_inc = std::f64::consts::TAU * f64::from(freq) / f64::from(self.sample_rate);
        let mut buf = vec![0.0f32; TEST_CALLBACK_FRAMES * 2];
        let mut rem = (seconds * self.sample_rate).round() as usize;
        while rem > 0 {
            let frames = rem.min(TEST_CALLBACK_FRAMES);
            for frame in 0..frames {
                let sample = amp * (self.phase.sin() as f32);
                buf[frame * 2] = sample;
                buf[frame * 2 + 1] = sample;
                self.phase = (self.phase + phase_inc) % std::f64::consts::TAU;
            }
            self.meter.process_audio(&buf[..frames * 2], |blk| {
                self.sliding.add_block(blk.weighted_mean_square);
                self.max_true_peak = self.max_true_peak.max(blk.peak);
                if blk.b_is_true_peak {
                    self.num_true_peak_blocks += 1;
                }
                self.num_clipped_samples += blk.num_clipped_samples;
                if self.sliding.is_momentary_valid() {
                    let ms = self.sliding.get_momentary_mean_square();
                    self.last_momentary_lufs = bs1770::mean_square_to_lufs(ms);
                    self.momentary_hist.add(ms);
                }
                if self.sliding.is_short_term_valid() {
                    let ms = self.sliding.get_short_term_mean_square();
                    self.last_short_term_lufs = bs1770::mean_square_to_lufs(ms);
                    self.short_term_hist.add(ms);
                }
            });
            rem -= frames;
        }
    }
}

struct MonitorHarness {
    sample_rate: f32,
    cfg: Arc<Mutex<monitor::FLoudnessMonitorConfig>>,
    mon: monitor::FLoudnessMonitor,
    phase: f64,
}

impl MonitorHarness {
    fn new(sample_rate: f32, enabled: bool) -> Self {
        let cfg = Arc::new(Mutex::new(monitor::FLoudnessMonitorConfig {
            b_enabled: enabled,
            ..monitor::FLoudnessMonitorConfig::default()
        }));
        let channels = [
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
        ];
        let mon = monitor::FLoudnessMonitor::new(&channels, sample_rate, Arc::clone(&cfg));
        Self {
            sample_rate,
            cfg,
            mon,
            phase: 0.0,
        }
    }

    fn render_sine(&mut self, drain_seg: monitor::FLoudnessSegmentId, dbfs: f32, seconds: f32) {
        let amp = 10.0f32.powf(dbfs / 20.0);
        let phase_inc = std::f64::consts::TAU * 1000.0 / f64::from(self.sample_rate);
        let frames_per_sec = self.sample_rate.round() as usize;
        let mut buf = vec![0.0f32; TEST_CALLBACK_FRAMES * 2];
        let total = (seconds * self.sample_rate).round() as usize;
        let mut offset = 0usize;
        while offset < total {
            let frames = TEST_CALLBACK_FRAMES.min(total - offset);
            for f in 0..frames {
                let s = amp * (self.phase.sin() as f32);
                buf[f * 2] = s;
                buf[f * 2 + 1] = s;
                self.phase = (self.phase + phase_inc) % std::f64::consts::TAU;
            }
            self.mon.on_render_exit(&mut buf[..frames * 2], 2, false);
            if (offset + frames) / frames_per_sec != offset / frames_per_sec {
                let _ = self.mon.checkpoint_segment(drain_seg);
            }
            offset += frames;
        }
    }
}

/// Port UE 6 `LoudnessAccumulatorTest.cpp` (`HistogramGating` and `Sliding`).
fn verify_loudness_accumulator_ue6() -> Result<(), String> {
    let mut high = FGatedLoudnessHistogram::default();
    for _ in 0..10 {
        high.add(bs1770::lufs_to_mean_square(20.0));
        high.add(bs1770::lufs_to_mean_square(40.0));
    }
    check_near(
        "overflow gated loudness",
        high.compute_gated_loudness().unwrap_or(bs1770::MIN_LUFS),
        40.0,
        0.1,
    )?;
    check_near(
        "overflow LRA",
        high.compute_loudness_range().unwrap_or(0.0),
        20.0,
        0.2,
    )?;

    let mut above = FGatedLoudnessHistogram::default();
    let mut below = FGatedLoudnessHistogram::default();
    for _ in 0..10 {
        above.add(bs1770::lufs_to_mean_square(-69.0));
        below.add(bs1770::lufs_to_mean_square(-71.0));
    }
    check_near(
        "above -70 LUFS gate",
        above.compute_gated_loudness().unwrap_or(bs1770::MIN_LUFS),
        -69.0,
        0.1,
    )?;
    if below.compute_gated_loudness().is_some() {
        return Err("Below -70 LUFS gate should return None".to_string());
    }

    let mut edge = FGatedLoudnessHistogram::default();
    for _ in 0..90 {
        edge.add(bs1770::lufs_to_mean_square(-30.01));
    }
    for _ in 0..10 {
        edge.add(bs1770::lufs_to_mean_square(-10.46));
    }
    check_near(
        "gate inside bin",
        edge.compute_gated_loudness().unwrap_or(bs1770::MIN_LUFS),
        -20.05,
        0.1,
    )?;

    let mut sliding = FLoudnessSlidingWindow::default();
    for _ in 0..(FLoudnessSlidingWindow::NUM_SHORT_TERM_BLOCKS - 1) {
        sliding.add_block(bs1770::lufs_to_mean_square(-40.0));
    }
    if sliding.is_short_term_valid() {
        return Err("Short-term must require 3s of blocks".to_string());
    }
    for _ in 0..FLoudnessSlidingWindow::NUM_MOMENTARY_BLOCKS {
        sliding.add_block(bs1770::lufs_to_mean_square(-20.0));
    }
    check_near(
        "momentary 400ms",
        bs1770::mean_square_to_lufs(sliding.get_momentary_mean_square()),
        -20.0,
        0.01,
    )?;
    if !sliding.is_short_term_valid() {
        return Err("Short-term must be valid after 3s".to_string());
    }
    check_near(
        "short-term mix",
        bs1770::mean_square_to_lufs(sliding.get_short_term_mean_square()),
        -28.48,
        0.1,
    )?;
    sliding.reset();
    if sliding.is_momentary_valid() {
        return Err("Reset must empty sliding window".to_string());
    }
    Ok(())
}

/// Port UE 6 `LoudnessBlockMeterTest.cpp` (EBU Tech 3341/3342, sample rates, true peak, surround).
fn verify_loudness_block_meter_ue6() -> Result<(), String> {
    for &sr in &TEST_SAMPLE_RATES {
        let mut m = StereoSineMeasurement::new(sr);
        m.add_sine(1000.0, -23.0, 20.0);
        check_near("momentary", m.last_momentary_lufs, -23.0, 0.1)?;
        check_near("short-term", m.last_short_term_lufs, -23.0, 0.1)?;
        let integrated = m
            .momentary_hist
            .compute_gated_loudness()
            .unwrap_or(bs1770::MIN_LUFS);
        check_near("integrated", integrated, -23.0, 0.1)?;
        check_near(
            "true peak",
            convert_to_decibels(m.max_true_peak),
            -23.0,
            0.5,
        )?;
        if m.num_clipped_samples != 0 {
            return Err("No clipped samples expected at -23 dBFS".to_string());
        }
    }

    // EBU Tech 3341 case 4 (absolute + relative gate).
    let mut gate = StereoSineMeasurement::new(TEST_SAMPLE_RATE);
    gate.add_sine(1000.0, -72.0, 10.0);
    gate.add_sine(1000.0, -36.0, 10.0);
    gate.add_sine(1000.0, -23.0, 60.0);
    gate.add_sine(1000.0, -36.0, 10.0);
    gate.add_sine(1000.0, -72.0, 10.0);
    check_near(
        "EBU 3341 case 4",
        gate.momentary_hist
            .compute_gated_loudness()
            .unwrap_or(bs1770::MIN_LUFS),
        -23.0,
        0.1,
    )?;

    // EBU Tech 3342 case 1 (LRA 10 LU).
    let mut lra = StereoSineMeasurement::new(TEST_SAMPLE_RATE);
    lra.add_sine(1000.0, -20.0, 20.0);
    lra.add_sine(1000.0, -30.0, 20.0);
    check_near(
        "EBU 3342 LRA 10",
        lra.short_term_hist.compute_loudness_range().unwrap_or(-1.0),
        10.0,
        1.0,
    )?;

    // Inter-sample true peak vs sample peak at fs/4, 45 degrees off peak.
    let mut tp = StereoSineMeasurement::new(TEST_SAMPLE_RATE);
    tp.phase = std::f64::consts::FRAC_PI_4;
    tp.add_sine(TEST_SAMPLE_RATE / 4.0, -6.0, 1.0);
    check_near(
        "inter-sample true peak",
        convert_to_decibels(tp.max_true_peak),
        -6.0,
        0.5,
    )?;
    if tp.num_true_peak_blocks == 0 {
        return Err("Expected settled true-peak blocks".to_string());
    }

    let mut sp = StereoSineMeasurement::new(TEST_SAMPLE_RATE);
    sp.meter.set_true_peak_enabled(false);
    sp.phase = std::f64::consts::FRAC_PI_4;
    sp.add_sine(TEST_SAMPLE_RATE / 4.0, -6.0, 1.0);
    check_near(
        "sample peak misses inter-sample peak",
        convert_to_decibels(sp.max_true_peak),
        -9.01,
        0.2,
    )?;
    if sp.num_true_peak_blocks != 0 {
        return Err("Expected zero true-peak blocks when disabled".to_string());
    }

    // Surround channel weight (+1.5 dB for BackRight in Quad layout).
    let quad = [
        EAudioMixerChannel::FrontLeft,
        EAudioMixerChannel::FrontRight,
        EAudioMixerChannel::BackLeft,
        EAudioMixerChannel::BackRight,
    ];
    let mut qm = FLoudnessBlockMeter::new(&quad, TEST_SAMPLE_RATE);
    let mut qs = FLoudnessSlidingWindow::default();
    let mut qbuf = vec![0.0f32; TEST_CALLBACK_FRAMES * 4];
    let amp = 10.0f32.powf(-23.0 / 20.0);
    let mut ph = 0.0f64;
    for _ in 0..100 {
        for f in 0..TEST_CALLBACK_FRAMES {
            qbuf[f * 4 + 3] = amp * (ph.sin() as f32);
            ph = (ph + std::f64::consts::TAU * 1000.0 / f64::from(TEST_SAMPLE_RATE))
                % std::f64::consts::TAU;
        }
        qm.process_audio(&qbuf, |b| qs.add_block(b.weighted_mean_square));
    }
    check_near(
        "quad back-right surround weight",
        bs1770::mean_square_to_lufs(qs.get_momentary_mean_square()),
        -23.0 - 3.01 + 1.5,
        0.2,
    )?;
    Ok(())
}

/// Port UE 6 `LoudnessMonitorTest.cpp` (`Segment`, `UserGain`, `Jump`, `Transitions`, `Disabled`, `SubmixTap`, `Inject`).
fn verify_loudness_monitor_ue6() -> Result<(), String> {
    // 1. Segment lifecycle + short-term histogram.
    let mut h = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    let seg = h.mon.begin_segment(monitor::FLoudnessSegmentSettings {
        jump_threshold_lu: Some(10.0),
        jump_floor_lufs: Some(-20.0),
        ..monitor::FLoudnessSegmentSettings::default()
    });
    if seg < 0 {
        return Err("Expected open segment id".to_string());
    }
    h.render_sine(seg, -23.0, 10.0);
    let ck = h
        .mon
        .checkpoint_segment(seg)
        .ok_or_else(|| "Checkpoint missing".to_string())?;
    if h.mon.get_num_open_segments() != 1 {
        return Err("Segment must stay open after checkpoint".to_string());
    }
    h.render_sine(seg, -23.0, 10.0);
    let fin = h
        .mon
        .end_segment(seg)
        .ok_or_else(|| "End summary missing".to_string())?;
    check_near(
        "measured_sec",
        fin.measured_sec,
        20.0 - SEGMENT_START_EXCLUDED_SEC,
        0.15,
    )?;
    if fin.measured_sec <= ck.measured_sec {
        return Err("Checkpoint must be cumulative".to_string());
    }
    check_near(
        "integrated",
        fin.integrated_lufs.unwrap_or(bs1770::MIN_LUFS),
        -23.0,
        0.1,
    )?;
    check_near(
        "LRA steady",
        fin.loudness_range_lu.unwrap_or(-1.0),
        0.0,
        0.2,
    )?;
    if fin.loudness_jump_count != 0 || h.mon.get_num_open_segments() != 0 {
        return Err("Unexpected jumps or open segment count".to_string());
    }
    let bidx = ((-23.0 - monitor::FLoudnessSummary::SHORT_TERM_HISTOGRAM_MIN_LUFS)
        / monitor::FLoudnessSummary::SHORT_TERM_HISTOGRAM_BUCKET_WIDTH_LU)
        .floor() as usize;
    if fin.short_term_histogram_sec[bidx - 1] + fin.short_term_histogram_sec[bidx] <= 15.0 {
        return Err("Short-term histogram did not land near -23 LUFS".to_string());
    }

    // 2. UserGainCompensation + muted exclusion.
    let mut gh = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    let gseg = gh
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    gh.mon.set_segment_user_gain(gseg, 0.5);
    gh.render_sine(gseg, -23.0 - 6.0206, 10.0);
    gh.mon.set_segment_user_gain(gseg, 0.0);
    gh.render_sine(gseg, -90.0, 5.0);
    let gsum = gh
        .mon
        .end_segment(gseg)
        .ok_or_else(|| "User gain summary missing".to_string())?;
    check_near(
        "compensated integrated",
        gsum.integrated_lufs.unwrap_or(bs1770::MIN_LUFS),
        -23.0,
        0.1,
    )?;
    check_near(
        "muted excluded",
        gsum.excluded_sec,
        5.0 + SEGMENT_START_EXCLUDED_SEC,
        0.15,
    )?;
    check_near("muted not silent", gsum.silent_sec, 0.0, 0.01)?;
    if !gsum.b_user_gain_changed {
        return Err("Expected b_user_gain_changed".to_string());
    }

    // 3. LoudnessJump (2 blasts vs silence->blast = 0 jumps).
    let mut jh = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    let jsettings = monitor::FLoudnessSegmentSettings {
        jump_threshold_lu: Some(10.0),
        jump_floor_lufs: Some(-20.0),
        jump_debounce_sec: Some(2.0),
        very_loud_ceiling_lufs: Some(-10.0),
        ..monitor::FLoudnessSegmentSettings::default()
    };
    let jseg = jh.mon.begin_segment(jsettings);
    jh.render_sine(jseg, -40.0, 5.0);
    jh.render_sine(jseg, -10.0, 1.0);
    jh.render_sine(jseg, -40.0, 5.0);
    jh.render_sine(jseg, -10.0, 1.0);
    let jsum = jh
        .mon
        .end_segment(jseg)
        .ok_or_else(|| "Jump summary".to_string())?;
    if jsum.loudness_jump_count != 2
        || jsum.max_loudness_jump_lu <= 20.0
        || jsum.very_loud_sec != 0.0
    {
        return Err(format!("Jump mismatch: {jsum:?}"));
    }

    let mut sh = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    let sseg = sh.mon.begin_segment(jsettings);
    sh.render_sine(sseg, -200.0, 5.0);
    sh.render_sine(sseg, -10.0, 1.0);
    let ssum = sh
        .mon
        .end_segment(sseg)
        .ok_or_else(|| "Silence summary".to_string())?;
    if ssum.loudness_jump_count != 0 || ssum.max_loudness_jump_lu >= 1.0 {
        return Err(format!("No jump expected out of silence: {ssum:?}"));
    }

    // 4. Transitions (late segment + channel-count mismatch exclusion).
    let mut th = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    let tseg = th
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    th.render_sine(tseg, -40.0, 10.0);
    let late = th.mon.begin_segment(monitor::FLoudnessSegmentSettings {
        jump_threshold_lu: Some(10.0),
        jump_floor_lufs: Some(-60.0),
        ..monitor::FLoudnessSegmentSettings::default()
    });
    th.render_sine(tseg, -23.0, 10.0);
    let before_gain = th
        .mon
        .checkpoint_segment(tseg)
        .map(|s| s.measured_sec)
        .unwrap_or(0.0);
    th.mon.set_segment_user_gain(tseg, 0.5);
    th.render_sine(tseg, -23.0 - 6.0206, 10.0);
    let late_sum = th
        .mon
        .end_segment(late)
        .ok_or_else(|| "Late summary".to_string())?;
    let gain_sum = th
        .mon
        .end_segment(tseg)
        .ok_or_else(|| "Gain summary".to_string())?;
    if late_sum.loudness_jump_count != 0 || gain_sum.measured_sec <= before_gain + 9.0 {
        return Err("Transition segment expectations failed".to_string());
    }
    check_near(
        "gain transition integrated",
        gain_sum.integrated_lufs.unwrap_or(bs1770::MIN_LUFS),
        -23.0,
        0.2,
    )?;

    let mut sw = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    let swseg = sw
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    sw.render_sine(swseg, -23.0, 2.0);
    let before_swap = sw
        .mon
        .checkpoint_segment(swseg)
        .map(|s| s.measured_sec)
        .unwrap_or(0.0);
    let mut surr = vec![0.5f32; TEST_CALLBACK_FRAMES * 8];
    for _ in 0..100 {
        sw.mon.on_render_exit(&mut surr, 8, false);
    }
    let swsum = sw
        .mon
        .end_segment(swseg)
        .ok_or_else(|| "Swap summary".to_string())?;
    check_near(
        "mismatched no measure",
        swsum.measured_sec,
        before_swap,
        0.01,
    )?;
    if swsum.excluded_sec <= 0.9 {
        return Err("Mismatched buffers must accumulate excluded_sec".to_string());
    }

    // 5. Disabled drops open segments cleanly.
    let mut dh = MonitorHarness::new(TEST_SAMPLE_RATE, false);
    if dh
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default())
        != -1
    {
        return Err("Disabled monitor must refuse BeginSegment".to_string());
    }
    dh.cfg.lock().unwrap_or_else(|p| p.into_inner()).b_enabled = true;
    let dseg1 = dh
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    let _dseg2 = dh
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    dh.render_sine(dseg1, -23.0, 2.0);
    dh.cfg.lock().unwrap_or_else(|p| p.into_inner()).b_enabled = false;
    if dh.mon.end_segment(dseg1).is_some() || dh.mon.get_num_open_segments() != 0 {
        return Err("Disabling must drop all open segments".to_string());
    }

    // 6. SubmixTap + silent tap exclusion.
    let mut tap_h = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    tap_h.mon.set_measured_submix_tap(Some(42));
    if !tap_h.mon.is_measuring_submix_tap() {
        return Err("Expected submix tap selected".to_string());
    }
    let tap_seg = tap_h
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    let sub_amp = 10.0f32.powf(-23.0 / 20.0);
    let phase_inc = std::f64::consts::TAU * 1000.0 / f64::from(TEST_SAMPLE_RATE);
    let mut ph = 0.0f64;
    let mut sub_buf = vec![0.0f32; TEST_CALLBACK_FRAMES * 2];
    let mut out_buf = vec![0.5f32; TEST_CALLBACK_FRAMES * 2];
    let other_buf = vec![0.5f32; TEST_CALLBACK_FRAMES * 2];
    let cb_per_sec = (TEST_SAMPLE_RATE / TEST_CALLBACK_FRAMES as f32).round() as usize;
    for cb in 0..(cb_per_sec * 10) {
        for f in 0..TEST_CALLBACK_FRAMES {
            let s = sub_amp * (ph.sin() as f32);
            sub_buf[f * 2] = s;
            sub_buf[f * 2 + 1] = s;
            ph = (ph + phase_inc) % std::f64::consts::TAU;
        }
        tap_h.mon.on_new_submix_buffer(42, &sub_buf, 2);
        tap_h.mon.on_new_submix_buffer(99, &other_buf, 2);
        tap_h.mon.on_render_exit(&mut out_buf, 2, false);
        if (cb + 1) % cb_per_sec == 0 {
            let _ = tap_h.mon.checkpoint_segment(tap_seg);
        }
    }
    let tap_sum = tap_h
        .mon
        .end_segment(tap_seg)
        .ok_or_else(|| "Tap summary".to_string())?;
    check_near(
        "tap integrated",
        tap_sum.integrated_lufs.unwrap_or(bs1770::MIN_LUFS),
        -23.0,
        0.1,
    )?;

    let mut silent_tap = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    silent_tap.mon.set_measured_submix_tap(Some(42));
    let st_seg = silent_tap
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    let mut out_s = vec![0.1f32; TEST_CALLBACK_FRAMES * 2];
    for _ in 0..(cb_per_sec * 2) {
        silent_tap.mon.on_render_exit(&mut out_s, 2, false);
    }
    let st_sum = silent_tap
        .mon
        .end_segment(st_seg)
        .ok_or_else(|| "Silent tap".to_string())?;
    if st_sum.measured_sec != 0.0 || (st_sum.excluded_sec - 2.0).abs() > 0.15 {
        return Err(format!("Silent tap expected 2s excluded: {st_sum:?}"));
    }

    // 7. Test-signal injection mode 1 (meter-only) and mode 3 (bursts -> 3 jumps).
    let mut ih = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    {
        let mut c = ih.cfg.lock().unwrap_or_else(|p| p.into_inner());
        c.inject_mode = 1;
        c.b_inject_audible = false;
        c.inject_level_dbfs = -20.0;
        c.inject_frequency_hz = 1000.0;
    }
    let iseg = ih
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    ih.render_sine(iseg, -200.0, 10.0);
    let mut silence = vec![0.0f32; TEST_CALLBACK_FRAMES * 2];
    ih.mon.on_render_exit(&mut silence, 2, false);
    if silence.iter().any(|s| s.abs() > 0.0) {
        return Err("Meter-only injection must leave output untouched".to_string());
    }
    let isum = ih
        .mon
        .end_segment(iseg)
        .ok_or_else(|| "Inject summary".to_string())?;
    check_near(
        "injected sine level",
        isum.integrated_lufs.unwrap_or(bs1770::MIN_LUFS),
        -20.0,
        0.2,
    )?;
    if !isum.b_is_synthetic {
        return Err("Injected segment must be synthetic".to_string());
    }

    let mut bh = MonitorHarness::new(TEST_SAMPLE_RATE, true);
    {
        let mut c = bh.cfg.lock().unwrap_or_else(|p| p.into_inner());
        c.inject_mode = 3;
        c.b_inject_audible = false;
        c.inject_level_dbfs = -8.0;
        c.inject_burst_on_sec = 1.0;
        c.inject_burst_period_sec = 6.0;
        c.jump_threshold_lu = 10.0;
        c.jump_floor_lufs = -20.0;
        c.jump_debounce_sec = 2.0;
    }
    let bseg = bh
        .mon
        .begin_segment(monitor::FLoudnessSegmentSettings::default());
    bh.render_sine(bseg, -40.0, 20.0);
    let bsum = bh
        .mon
        .end_segment(bseg)
        .ok_or_else(|| "Burst summary".to_string())?;
    if bsum.loudness_jump_count != 3 {
        return Err(format!(
            "Expected 3 burst jumps, got {}",
            bsum.loudness_jump_count
        ));
    }
    Ok(())
}

/// Port UE 6 `AudioDeviceHealthTest.cpp` plus deterministic watchdog state-machine parity.
fn verify_audio_output_watchdog_ue6() -> Result<(), String> {
    if watchdog::EAudioDeviceHealthReason::NullRenderFallback.as_str() != "NullRenderFallback" {
        return Err("LexToString(NullRenderFallback) mismatch".to_string());
    }

    let csv_path =
        std::env::temp_dir().join(format!("ue_rust_device_health_{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&csv_path);
    watchdog::FAudioOutputWatchdog::configure_csv_sink(true, Some(csv_path.clone()));

    let observed = Arc::new(Mutex::new(Vec::<watchdog::FAudioDeviceHealthReport>::new()));
    let obs_clone = Arc::clone(&observed);
    let handle = watchdog::FAudioOutputWatchdog::add_health_event_listener(move |r| {
        obs_clone
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(r.clone());
    });

    watchdog::FAudioOutputWatchdog::debug_emit_report(
        watchdog::EAudioDeviceHealthReason::Stall,
        true,
    );
    watchdog::FAudioOutputWatchdog::debug_emit_report(
        watchdog::EAudioDeviceHealthReason::NullRenderFallback,
        true,
    );
    watchdog::FAudioOutputWatchdog::remove_health_event_listener(handle);
    watchdog::FAudioOutputWatchdog::configure_csv_sink(false, None);

    {
        let ev = observed.lock().unwrap_or_else(|p| p.into_inner());
        if ev.len() != 2
            || ev[0].reason != watchdog::EAudioDeviceHealthReason::Stall
            || !ev[0].b_is_synthetic
            || ev[1].reason != watchdog::EAudioDeviceHealthReason::NullRenderFallback
        {
            return Err(format!("Unexpected DebugEmitReport events: {ev:?}"));
        }
    }
    let csv = std::fs::read_to_string(&csv_path).map_err(|e| format!("Read CSV sink: {e}"))?;
    let _ = std::fs::remove_file(&csv_path);
    if !csv.contains("TimestampUtc,Reason,DurationMs")
        || !csv.contains(",Stall,")
        || !csv.contains(",NullRenderFallback,")
    {
        return Err(format!("CSV sink content mismatch: {csv}"));
    }

    // Deterministic Stall -> Recovered, Corrupt 5-clean-tick re-arm, NullRenderFallback, DeviceLost settle, and session cap.
    let mut wd = watchdog::FAudioOutputWatchdog::new(
        watchdog::FAudioPlatformDeviceInfo {
            device_id: "Endpoint-A".to_string(),
            sample_rate: 48_000,
            num_channels: 2,
            b_is_system_default: true,
        },
        "WASAPI".to_string(),
        10.0,
    );
    wd.config_mut().b_enabled = true;
    wd.config_mut().max_events_per_session = 6;
    let snap = watchdog::FAudioWatchdogPlatformSnapshot {
        platform_api: "WASAPI".to_string(),
        underrun_count: 0,
        b_using_null_device: false,
    };

    // Stall past 2000ms then recover.
    wd.tick_at(12.5, &snap);
    wd.on_render_exit(&[0.0; 16], 3, 13.0);
    wd.tick_at(13.5, &snap);

    // Corrupt edge + 5 clean ticks re-arm.
    wd.on_render_exit(&[f32::NAN; 4], 1, 14.0);
    wd.tick_at(14.5, &snap);
    for step in 1..=5 {
        let t = 14.5 + step as f64;
        wd.on_render_exit(&[0.1; 4], 1, t - 0.1);
        wd.tick_at(t, &snap);
    }
    wd.on_render_exit(&[f32::INFINITY; 4], 1, 20.0);
    wd.tick_at(20.5, &snap);

    // DeviceLost via StateChanged(Unplugged) -> 1.0s settle -> Recovered.
    wd.handle_device_state_changed("endpoint-a", EAudioDeviceChangedState::Unplugged, 21.0);
    wd.on_render_exit(&[0.0; 4], 1, 22.0);
    wd.tick_at(22.1, &snap);
    wd.on_render_exit(&[0.0; 4], 1, 23.0);
    wd.tick_at(23.2, &snap);

    let reasons: Vec<watchdog::EAudioDeviceHealthReason> =
        wd.emitted_reports().iter().map(|r| r.reason).collect();
    let expected = [
        watchdog::EAudioDeviceHealthReason::Stall,
        watchdog::EAudioDeviceHealthReason::Recovered,
        watchdog::EAudioDeviceHealthReason::Corrupt,
        watchdog::EAudioDeviceHealthReason::Corrupt,
        watchdog::EAudioDeviceHealthReason::DeviceLost,
        watchdog::EAudioDeviceHealthReason::Recovered,
    ];
    if reasons != expected {
        return Err(format!("Watchdog transition mismatch: got {reasons:?}"));
    }
    if wd.events_this_session() != 4 {
        return Err(format!(
            "Session cap must count failures only (Recovered exempt), got {}",
            wd.events_this_session()
        ));
    }
    Ok(())
}

/// Compare audio white-box state with the optional UE6 oracle snapshot and run UE6 audio parity tests.
pub fn run() -> Result<(), String> {
    sim_oracle::check_entries("audio_whitebox.txt", &whitebox_entries())?;
    verify_loudness_accumulator_ue6()?;
    verify_loudness_block_meter_ue6()?;
    verify_loudness_monitor_ue6()?;
    verify_audio_output_watchdog_ue6()?;
    Ok(())
}

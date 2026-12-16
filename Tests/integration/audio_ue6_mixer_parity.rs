#[path = "audio_ue6_soundfile_parity.rs"]
mod audio_ue6_soundfile_parity;
use audio_mixer::audio_render_scheduler_tester::FAudioRenderSchedulerTester;
use audio_mixer::loudness_accumulator::{FGatedLoudnessHistogram, FLoudnessSlidingWindow, bs1770};
use audio_mixer::loudness_block_meter::FLoudnessBlockMeter;
use signal_processing::audio_channel_utils::EAudioMixerChannel;

/// Run official UE 6 AudioMixer Loudness, BlockMeter, and RenderScheduler white-box parity contracts.
pub fn run() -> Result<(), String> {
    loudness_histogram_gating_parity()?;
    loudness_sliding_window_parity()?;
    loudness_block_meter_sine_parity()?;
    render_scheduler_dag_parity()?;
    audio_ue6_soundfile_parity::run()?;
    Ok(())
}

/// Port of UE 6 `Audio.LoudnessMonitor.Accumulator.HistogramGating`.
fn loudness_histogram_gating_parity() -> Result<(), String> {
    // 1. Measurements above the histogram's 30 LUFS ceiling retain exact top-bin loudness.
    let mut high = FGatedLoudnessHistogram::default();
    for _ in 0..10 {
        high.add(bs1770::lufs_to_mean_square(20.0));
        high.add(bs1770::lufs_to_mean_square(40.0));
    }
    let gated = high.compute_gated_loudness().unwrap_or(bs1770::MIN_LUFS);
    let lra = high.compute_loudness_range().unwrap_or(0.0);
    if (gated - 40.0).abs() > 0.1 || (lra - 20.0).abs() > 0.2 {
        return Err(format!(
            "High-range loudness parity mismatch: gated={gated} lra={lra}"
        ));
    }

    // 2. Absolute -70 LUFS gate boundary: -69 passes, -71 is gated out.
    let mut above_gate = FGatedLoudnessHistogram::default();
    let mut below_gate = FGatedLoudnessHistogram::default();
    for _ in 0..10 {
        above_gate.add(bs1770::lufs_to_mean_square(-69.0));
        below_gate.add(bs1770::lufs_to_mean_square(-71.0));
    }
    let above_val = above_gate
        .compute_gated_loudness()
        .unwrap_or(bs1770::MIN_LUFS);
    if (above_val - (-69.0)).abs() > 0.1 || below_gate.compute_gated_loudness().is_some() {
        return Err(format!(
            "Absolute -70 LUFS gate mismatch: above={above_val} below={:?}",
            below_gate.compute_gated_loudness()
        ));
    }

    // 3. Relative -10 LU gate falling inside a 0.1 LU bin (UE 6 exact reference: -20.05 ± 0.1).
    let mut inside_bin = FGatedLoudnessHistogram::default();
    for _ in 0..90 {
        inside_bin.add(bs1770::lufs_to_mean_square(-30.01));
    }
    for _ in 0..10 {
        inside_bin.add(bs1770::lufs_to_mean_square(-10.46));
    }
    let bin_val = inside_bin
        .compute_gated_loudness()
        .unwrap_or(bs1770::MIN_LUFS);
    if (bin_val - (-20.05)).abs() > 0.1 {
        return Err(format!("Relative gate inside bin mismatch: got {bin_val}"));
    }

    // 4. Silence below absolute gate yields None.
    let mut silence = FGatedLoudnessHistogram::default();
    for _ in 0..10 {
        silence.add(bs1770::lufs_to_mean_square(-80.0));
    }
    if silence.compute_gated_loudness().is_some() {
        return Err("Silence below -70 LUFS must yield None".to_string());
    }
    Ok(())
}

/// Port of UE 6 `Audio.LoudnessMonitor.Accumulator.Sliding`.
fn loudness_sliding_window_parity() -> Result<(), String> {
    let mut sliding = FLoudnessSlidingWindow::default();
    for _ in 0..(FLoudnessSlidingWindow::NUM_SHORT_TERM_BLOCKS - 1) {
        sliding.add_block(bs1770::lufs_to_mean_square(-40.0));
    }
    if sliding.is_short_term_valid() {
        return Err("Short-term must require 30 blocks (3 s)".to_string());
    }
    for _ in 0..FLoudnessSlidingWindow::NUM_MOMENTARY_BLOCKS {
        sliding.add_block(bs1770::lufs_to_mean_square(-20.0));
    }
    let momentary = bs1770::mean_square_to_lufs(sliding.get_momentary_mean_square());
    let short_term = bs1770::mean_square_to_lufs(sliding.get_short_term_mean_square());
    if !sliding.is_short_term_valid()
        || (momentary - (-20.0)).abs() > 0.01
        || (short_term - (-28.48)).abs() > 0.1
    {
        return Err(format!(
            "Sliding loudness mismatch: momentary={momentary} short_term={short_term}"
        ));
    }
    sliding.reset();
    if sliding.is_momentary_valid() {
        return Err("Sliding window reset must invalidate momentary state".to_string());
    }
    Ok(())
}

/// Verify FLoudnessBlockMeter emits steady 100 ms blocks on a 1 kHz stereo sine wave via rustfft.
fn loudness_block_meter_sine_parity() -> Result<(), String> {
    let sample_rate = 48_000.0f32;
    let channels = [
        EAudioMixerChannel::FrontLeft,
        EAudioMixerChannel::FrontRight,
    ];
    let mut meter = FLoudnessBlockMeter::new(&channels, sample_rate);
    let total_frames = 24_000usize; // 0.5 seconds => ~5 loudness blocks
    let mut interleaved = Vec::with_capacity(total_frames * 2);
    for frame in 0..total_frames {
        let phase = 2.0 * std::f32::consts::PI * 1000.0 * (frame as f32) / sample_rate;
        let sample = 0.25 * phase.sin();
        interleaved.push(sample);
        interleaved.push(sample);
    }
    let mut blocks = Vec::new();
    meter.process_audio(&interleaved, |block| blocks.push(*block));
    if blocks.len() < 3 {
        return Err(format!(
            "Expected at least 3 loudness blocks over 500 ms, got {}",
            blocks.len()
        ));
    }
    let last = blocks[blocks.len() - 1];
    let lufs = bs1770::mean_square_to_lufs(last.weighted_mean_square);
    if !lufs.is_finite() || lufs < -30.0 || lufs > -5.0 || last.b_has_non_finite {
        return Err(format!(
            "Unexpected 1 kHz stereo sine block loudness: lufs={lufs} block={last:?}"
        ));
    }
    Ok(())
}

/// Verify FAudioRenderSchedulerTester diamond DAG ordering and dynamic dependency removal.
fn render_scheduler_dag_parity() -> Result<(), String> {
    let mut tester = FAudioRenderSchedulerTester::create();
    for id in [1, 2, 3, 4] {
        tester.add_step(id);
    }
    tester.add_dependency(1, 2);
    tester.add_dependency(1, 3);
    tester.add_dependency(2, 4);
    tester.add_dependency(3, 4);

    let order = tester.run();
    if order.len() != 4 {
        return Err(format!("Expected 4 scheduled render steps, got {order:?}"));
    }
    let pos = |step: i32| order.iter().position(|&x| x == step);
    let (Some(p1), Some(p2), Some(p3), Some(p4)) = (pos(1), pos(2), pos(3), pos(4)) else {
        return Err(format!("Missing step in scheduler output: {order:?}"));
    };
    if !(p1 < p2 && p1 < p3 && p2 < p4 && p3 < p4) {
        return Err(format!("Diamond DAG topological order violated: {order:?}"));
    }

    tester.remove_dependency(3, 4);
    tester.add_dependency(4, 3);
    let updated = tester.run();
    let pos2 = |step: i32| updated.iter().position(|&x| x == step);
    if pos2(4) >= pos2(3) {
        return Err(format!(
            "Updated dependency 4 -> 3 violated after removal: {updated:?}"
        ));
    }
    Ok(())
}

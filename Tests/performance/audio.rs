use audio_mixer::{FMixerSourceManager, FPlaybackParameters};
use std::{path::Path, sync::Arc};
use ue_engine::sound_wave::USoundWave;

/// Decode the engine's original tone and noise packages without opening an output device.
pub fn run(engine: &Path) -> Result<(), String> {
    let root = engine.join("Content/EngineSounds");
    if !root
        .try_exists()
        .map_err(|e| format!("Engine sound directory: {e}"))?
    {
        return Ok(());
    }
    for name in ["WhiteNoise", "1kSineTonePing"] {
        let path = root.join(format!("{name}.uasset"));
        let bytes = std::fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let start = std::time::Instant::now();
        let wave = USoundWave::read(&bytes).map_err(|e| format!("Decode {name}: {e}"))?;
        let peak = wave.samples().iter().map(|v| v.abs()).fold(0_f32, f32::max);
        if peak <= 0. || wave.duration() <= 0. {
            return Err(format!("Silent source {name}"));
        }
        let expected = if name == "WhiteNoise" {
            (17280, 44100)
        } else {
            (13241, 48000)
        };
        if (wave.frames(), wave.sample_rate) != expected {
            return Err(format!("Unexpected source {name}"));
        }
        eprintln!(
            "SoundWave {name} frames={} channels={} rate={} peak={peak} decode={:?}",
            wave.frames(),
            wave.channels,
            wave.sample_rate,
            start.elapsed()
        );
        if name == "1kSineTonePing" {
            spectrum(wave.samples(), usize::from(wave.channels), wave.sample_rate)
                .map_err(|e| format!("Check tone: {e}"))?;
        }
        render(Arc::new(wave)).map_err(|e| format!("Render {name}: {e}"))?;
    }
    Ok(())
}

/// Validate the decoded real spectrum against time-domain energy and the known tone.
fn spectrum(samples: &[f32], channels: usize, rate: u32) -> Result<(), String> {
    use rustfft::{FftPlanner, num_complex::Complex32};
    let mut data: Vec<_> = samples
        .iter()
        .step_by(channels)
        .take(8192)
        .map(|&x| Complex32::new(x, 0.))
        .collect();
    let n = data.len();
    if n < 2 || !n.is_multiple_of(2) {
        return Err(format!("Invalid tone length {n}"));
    }
    let energy: f64 = data.iter().map(|v| f64::from(v.norm_sqr())).sum();
    FftPlanner::<f32>::new()
        .plan_fft_forward(n)
        .process(&mut data);
    let mut peak = 0;
    let mut packed = 0.;
    for (index, v) in data[..=n / 2].iter().enumerate() {
        if v.norm_sqr() > data[peak].norm_sqr() {
            peak = index;
        }
        let weight = if index == 0 || index == n / 2 { 1. } else { 2. };
        packed += weight * f64::from(v.norm_sqr());
    }
    let resolution = f64::from(rate) / n as f64;
    let frequency = peak as f64 * resolution;
    if (packed / n as f64 - energy).abs() > energy * 1e-5 || (frequency - 1000.).abs() > resolution
    {
        return Err(format!(
            "Unexpected tone spectrum at {frequency} Hz, energy {packed} for {energy}"
        ));
    }
    Ok(())
}

/// Check that pan and pitch ramps are phase-continuous across arbitrary callback boundaries.
fn render(wave: Arc<USoundWave>) -> Result<(), String> {
    let setup = || -> Result<FMixerSourceManager, String> {
        let mut mixer =
            FMixerSourceManager::new(48000, 8).map_err(|e| format!("Stereo bus: {e}"))?;
        for i in 0..8 {
            let pan = i as f32 / 3.5 - 1.;
            let id = mixer
                .play(
                    wave.clone(),
                    FPlaybackParameters {
                        volume: 0.125,
                        pan,
                        looping: Some(true),
                        ..Default::default()
                    },
                )
                .map_err(|e| format!("Play {i}: {e}"))?;
            mixer
                .update(id, 0.1, -pan, 0.75 + i as f32 * 0.0625, 4096)
                .map_err(|e| format!("Pitch ramp {i}: {e}"))?;
        }
        Ok(mixer)
    };
    let mut reference = setup().map_err(|e| format!("Reference voices: {e}"))?;
    let mut mixer = setup().map_err(|e| format!("Streaming voices: {e}"))?;
    let mut full = vec![[0.; 2]; 48000];
    let mut blocks = vec![[0.; 2]; 48000];
    reference.mix(&mut full);
    let start = std::time::Instant::now();
    for chunk in blocks.chunks_mut(257) {
        mixer.mix(chunk);
    }
    let elapsed = start.elapsed();
    if full != blocks || !blocks.iter().flatten().any(|v| v.abs() > 0.) {
        return Err("Streaming mix lost phase or signal".into());
    }
    eprintln!(
        "SoundWave stereo voices={} frames={} time={elapsed:?}",
        mixer.active(),
        blocks.len()
    );
    Ok(())
}

use crate::{FPlaybackParameters, resampler::FMultichannelLinearResampler};
use std::sync::Arc;
use ue_engine::sound_wave::USoundWave;

pub(super) struct FMixerSource {
    wave: Arc<USoundWave>,
    sampler: FMultichannelLinearResampler,
    base_ratio: f64,
    looping: bool,
    gain: [f32; 2],
    target: [f32; 2],
    ramp: usize,
    stopping: bool,
    paused: bool,
}

impl FMixerSource {
    /// Create a playback cursor without duplicating the immutable PCM data.
    pub(super) fn new(
        wave: Arc<USoundWave>,
        rate: u32,
        params: FPlaybackParameters,
    ) -> Result<Self, String> {
        if !matches!(wave.channels, 1 | 2) {
            return Err(format!(
                "Stereo output cannot map {} channels",
                wave.channels
            ));
        }
        if !params.start_time.is_finite() || params.start_time < 0. {
            return Err("Invalid sound start time".into());
        }
        let looping = params.looping.unwrap_or(wave.looping);
        let mut frame = (params.start_time * f64::from(wave.sample_rate)) as usize;
        if looping {
            frame %= wave.frames()
        }
        if frame >= wave.frames() {
            return Err(format!("Start frame {frame} exceeds source"));
        }
        let base_ratio = f64::from(wave.sample_rate) * f64::from(wave.pitch) / f64::from(rate);
        let mut voice = Self {
            wave,
            sampler: FMultichannelLinearResampler::new(frame, base_ratio),
            base_ratio,
            looping,
            gain: [0.; 2],
            target: [0.; 2],
            ramp: 0,
            stopping: false,
            paused: false,
        };
        voice
            .update(params.volume, params.pan, params.pitch, 0)
            .map_err(|e| format!("Initial sound parameters: {e}"))?;
        Ok(voice)
    }

    /// Route mono voices with constant power and apply balance independently to stereo sources.
    pub(super) fn update(
        &mut self,
        volume: f32,
        pan: f32,
        pitch: f32,
        frames: usize,
    ) -> Result<(), String> {
        if self.stopping {
            return Err("Cannot update a releasing voice".into());
        }
        let level = volume * self.wave.volume;
        let ratio = self.base_ratio * f64::from(pitch);
        if !level.is_finite()
            || level < 0.
            || !(-1. ..=1.).contains(&pan)
            || !ratio.is_finite()
            || ratio <= 0.
            || ratio > 1024.
        {
            return Err(format!("Invalid gain {level}, pan {pan} or rate {ratio}"));
        }
        self.target = if self.wave.channels == 1 {
            [
                ((1. - pan) * 0.5).sqrt() * level,
                ((1. + pan) * 0.5).sqrt() * level,
            ]
        } else {
            [(1. - pan).min(1.) * level, (1. + pan).min(1.) * level]
        };
        self.ramp = frames;
        if frames == 0 {
            self.gain = self.target
        }
        self.sampler.set_frame_ratio(ratio, frames);
        Ok(())
    }

    /// Freeze the source cursor and its ramps without releasing the voice.
    pub(super) fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Fade a playing source to zero and release it on the final ramp frame.
    pub(super) fn release(&mut self, frames: usize) {
        self.ramp = frames;
        self.target = [0.; 2];
        self.stopping = true;
        self.paused = false;
    }

    /// Mix the voice into a caller-owned stereo block and report whether it remains live.
    pub(super) fn mix(&mut self, output: &mut [[f32; 2]]) -> (bool, usize) {
        if self.paused {
            return (true, output.len());
        }
        if self.wave.channels == 1 {
            self.render::<1>(output)
        } else {
            self.render::<2>(output)
        }
    }

    /// Preserve phase and gain interpolation across arbitrary device callback boundaries.
    fn render<const N: usize>(&mut self, output: &mut [[f32; 2]]) -> (bool, usize) {
        let source = self.wave.samples().as_chunks::<N>().0;
        for (index, frame) in output.iter_mut().enumerate() {
            let Some(input) = self.sampler.next(source, self.looping) else {
                return (false, index);
            };
            if self.ramp > 0 {
                for (v, target) in self.gain.iter_mut().zip(self.target) {
                    *v += (target - *v) / self.ramp as f32;
                }
                self.ramp -= 1;
            }
            frame[0] += input[0] * self.gain[0];
            frame[1] += input[N - 1] * self.gain[1];
            if self.stopping && self.ramp == 0 {
                return (false, index + 1);
            }
        }
        (
            self.looping || self.sampler.position() < source.len(),
            output.len(),
        )
    }
}

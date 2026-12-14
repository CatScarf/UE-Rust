use std::{collections::BTreeMap, sync::Arc};
use ue_engine::sound_wave::USoundWave;

use signal_processing as resampler;
#[path = "AudioMixerSource.rs"]
mod source;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FSourceId(u64);

#[derive(Clone, Copy)]
pub struct FPlaybackParameters {
    pub volume: f32,
    pub pan: f32,
    pub pitch: f32,
    pub looping: Option<bool>,
    pub start_time: f64,
    pub delay: f64,
}

impl Default for FPlaybackParameters {
    /// Inherit looping from the asset and leave its pitch and volume unchanged.
    fn default() -> Self {
        Self {
            volume: 1.,
            pan: 0.,
            pitch: 1.,
            looping: None,
            start_time: 0.,
            delay: 0.,
        }
    }
}

pub struct FMixerSourceManager {
    sample_rate: u32,
    limit: usize,
    serial: u64,
    sources: BTreeMap<FSourceId, source::FMixerSource>,
}

impl FMixerSourceManager {
    /// Initialize the stereo mix clock independently of the platform audio backend.
    pub fn new(sample_rate: u32, limit: usize) -> Result<Self, String> {
        if !(8000..=384000).contains(&sample_rate) || limit == 0 {
            return Err(format!(
                "Invalid mixer configuration {sample_rate} Hz with {limit} voices"
            ));
        }
        Ok(Self {
            sample_rate,
            limit,
            serial: 0,
            sources: BTreeMap::new(),
        })
    }

    /// Allocate a stable source handle without recycling IDs held by finished components.
    pub fn play(
        &mut self,
        wave: Arc<USoundWave>,
        params: FPlaybackParameters,
    ) -> Result<FSourceId, String> {
        if self.sources.len() >= self.limit {
            return Err(format!("All {} mixer voices are busy", self.limit));
        }
        let source = source::FMixerSource::new(wave, self.sample_rate, params)
            .map_err(|e| format!("Create audio source: {e}"))?;
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or("Audio source ID exhausted")?;
        let id = FSourceId(self.serial);
        self.sources.insert(id, source);
        Ok(id)
    }

    /// Roll back allocation if any connected wave fails to join the mix.
    pub fn play_cue(
        &mut self,
        cue: &ue_engine::sound_cue::USoundCue,
    ) -> Result<Vec<FSourceId>, String> {
        if cue.instances.is_empty() || cue.instances.len() > self.limit - self.sources.len() {
            return Err(format!(
                "Cannot allocate {} cue voices",
                cue.instances.len()
            ));
        }
        let mut handles = Vec::with_capacity(cue.instances.len());
        for instance in &cue.instances {
            let params = FPlaybackParameters {
                volume: instance.volume,
                pitch: instance.pitch,
                looping: Some(instance.looping),
                delay: instance.start,
                ..Default::default()
            };
            match self.play(instance.wave.clone(), params) {
                Ok(id) => handles.push(id),
                Err(e) => {
                    for id in handles {
                        self.sources.remove(&id);
                    }
                    return Err(format!("Create cue voice: {e}"));
                }
            }
        }
        Ok(handles)
    }

    /// Ramp volume, pan and pitch to new values over a device-frame interval.
    pub fn update(
        &mut self,
        id: FSourceId,
        volume: f32,
        pan: f32,
        pitch: f32,
        frames: usize,
    ) -> Result<(), String> {
        self.sources
            .get_mut(&id)
            .ok_or_else(|| format!("Missing audio source {id:?}"))?
            .update(volume, pan, pitch, frames)
            .map_err(|e| format!("Update {id:?}: {e}"))
    }

    /// Pause or resume a retained voice without seeking.
    pub fn pause(&mut self, id: FSourceId, paused: bool) -> Result<(), String> {
        let source = self
            .sources
            .get_mut(&id)
            .ok_or_else(|| format!("Cannot pause missing source {id:?}"))?;
        source.pause(paused);
        Ok(())
    }

    /// Stop immediately or let the voice release into the next mixer blocks.
    pub fn stop(&mut self, id: FSourceId, frames: usize) -> bool {
        if frames == 0 {
            return self.sources.remove(&id).is_some();
        }
        if let Some(source) = self.sources.get_mut(&id) {
            source.release(frames);
            true
        } else {
            false
        }
    }

    /// Accumulate active sources into the stereo bus and discard completed voices.
    pub fn mix(&mut self, output: &mut [[f32; 2]]) -> usize {
        output.fill([0.; 2]);
        let mut valid = 0;
        self.sources.retain(|_, voice| {
            let (keep, frames) = voice.mix(output);
            valid = valid.max(frames);
            keep
        });
        valid
    }

    /// Report the number of allocated voices including paused and releasing sources.
    pub fn active(&self) -> usize {
        self.sources.len()
    }
}

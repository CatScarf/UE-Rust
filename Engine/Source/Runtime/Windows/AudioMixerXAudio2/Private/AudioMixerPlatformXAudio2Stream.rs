use super::{BLOCK, FMixerPlatformXAudio2, RATE};
use audio_mixer::{FMixerSourceManager, FPlaybackParameters};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use ue_engine::sound_wave::USoundWave;

pub struct FAudioMixerStream {
    cancel: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<Result<u64, String>>>,
}

impl FAudioMixerStream {
    /// Start a dedicated render thread for a single preview source and its platform buffers.
    pub fn play(
        wave: Arc<USoundWave>,
        params: FPlaybackParameters,
        volume: f32,
    ) -> Result<Self, String> {
        let mut mixer =
            FMixerSourceManager::new(RATE, 1).map_err(|e| format!("Initialize mixer: {e}"))?;
        mixer
            .play(wave, params)
            .map_err(|e| format!("Prepare preview: {e}"))?;
        Self::start(mixer, volume).map_err(|e| format!("Start wave: {e}"))
    }

    /// Admit a complete cue to one shared sample clock and platform voice.
    pub fn play_cue(cue: &ue_engine::sound_cue::USoundCue, volume: f32) -> Result<Self, String> {
        let mut mixer = FMixerSourceManager::new(RATE, cue.instances.len())
            .map_err(|e| format!("Cue mixer: {e}"))?;
        mixer
            .play_cue(cue)
            .map_err(|e| format!("Prepare sound cue: {e}"))?;
        Self::start(mixer, volume).map_err(|e| format!("Start cue: {e}"))
    }

    /// Hand off a ready-to-mix source set to the platform thread.
    fn start(mixer: FMixerSourceManager, volume: f32) -> Result<Self, String> {
        if !(0. ..=1.).contains(&volume) {
            return Err(format!("Invalid output level {volume}"));
        }
        let (cancel, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("AudioMixerRenderThread".into())
            .spawn(move || {
                Self::render(mixer, volume, receiver)
                    .map_err(|e| format!("Audio render thread: {e}"))
            })
            .map_err(|e| format!("Start audio worker: {e}"))?;
        Ok(Self {
            cancel,
            worker: Some(worker),
        })
    }

    /// Fill reclaimed buffers on the device clock and drain the last block before returning.
    fn render(
        mut mixer: FMixerSourceManager,
        volume: f32,
        cancel: mpsc::Receiver<()>,
    ) -> Result<u64, String> {
        let mut device =
            FMixerPlatformXAudio2::open(volume).map_err(|e| format!("Audio device: {e}"))?;
        let interval = Duration::from_secs_f64(BLOCK as f64 / f64::from(RATE) * 0.5);
        let mut last_progress = Instant::now();
        let mut samples = 0;
        let mut submitted = 0_u64;
        loop {
            let position = device.reclaim().map_err(|e| format!("Poll XAudio2: {e}"))?;
            if position != samples {
                samples = position;
                last_progress = Instant::now();
            }
            while mixer.active() > 0 {
                let Some(mut block) = device.free.pop() else {
                    break;
                };
                let frames = mixer.mix(&mut block);
                if frames == 0 {
                    device.free.push(block);
                    break;
                }
                submitted += frames as u64;
                device
                    .submit(block, frames, mixer.active() == 0)
                    .map_err(|e| format!("Queue audio: {e}"))?;
            }
            if device.pending.is_empty() {
                return Ok(submitted);
            }
            if last_progress.elapsed() > Duration::from_secs(2) {
                return Err("Audio endpoint stopped consuming buffers".into());
            }
            match cancel.recv_timeout(interval) {
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(samples),
            }
        }
    }

    /// Report completion without blocking the UI event loop.
    pub fn finished(&self) -> bool {
        self.worker
            .as_ref()
            .is_none_or(thread::JoinHandle::is_finished)
    }

    /// Wait for natural completion or return the worker's platform error.
    pub fn wait(mut self) -> Result<u64, String> {
        self.join().map_err(|e| format!("Finish playback: {e}"))
    }

    /// Signal cancellation before synchronizing with the audio thread.
    pub fn stop(mut self) -> Result<u64, String> {
        self.request_stop();
        self.join().map_err(|e| format!("Stop playback: {e}"))
    }

    /// Treat an already closed receiver as a completed playback request.
    fn request_stop(&self) {
        if self.cancel.send(()).is_err() {
            tracing::debug!("Audio render worker already exited")
        }
    }

    /// Consume the worker handle exactly once and preserve any endpoint failure.
    fn join(&mut self) -> Result<u64, String> {
        let handle = self.worker.take().ok_or("Audio worker already joined")?;
        handle
            .join()
            .map_err(|_| "Audio worker panicked")?
            .map_err(|e| format!("Render stream: {e}"))
    }
}

impl Drop for FAudioMixerStream {
    /// Cancel looping playback when the editor or owning preview closes.
    fn drop(&mut self) {
        if self.worker.is_some() {
            self.request_stop();
            if let Err(error) = self.join() {
                tracing::warn!(%error,"Audio shutdown failed")
            }
        }
    }
}

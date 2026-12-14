use audio_mixer_xaudio2::FAudioMixerStream;
use std::sync::Arc;
use ue_engine::sound_wave::USoundWave;

#[derive(Default)]
pub(super) struct FPreviewAudioComponent {
    active: Option<(usize, FAudioMixerStream)>,
}

impl FPreviewAudioComponent {
    /// Resolve the currently previewed tile without touching the audio device from Slate.
    pub(super) fn playing(&self) -> Option<usize> {
        self.active.as_ref().map(|(index, _)| *index)
    }

    /// Stop a previous source before activating the next content browser sound.
    pub(super) fn toggle(&mut self, index: usize, path: &std::path::Path) -> Result<(), String> {
        let playing = self.playing() == Some(index);
        self.stop().map_err(|e| format!("Replace preview: {e}"))?;
        if playing {
            return Ok(());
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let wave = USoundWave::read(&bytes).map_err(|e| format!("Load {}: {e}", path.display()))?;
        let stream = FAudioMixerStream::play(Arc::new(wave), Default::default(), 1.)
            .map_err(|e| format!("Play {}: {e}", path.display()))?;
        self.active = Some((index, stream));
        Ok(())
    }

    /// Release the previous project or tile's preview and surface any pending device error.
    pub(super) fn stop(&mut self) -> Result<(), String> {
        if let Some((_, stream)) = self.active.take() {
            stream.stop().map_err(|e| format!("Stop preview: {e}"))?;
        }
        Ok(())
    }

    /// Reap completed sources and request another repaint while the stop button remains live.
    pub(super) fn tick(&mut self) -> Result<bool, String> {
        if self
            .active
            .as_ref()
            .is_some_and(|(_, stream)| stream.finished())
        {
            let (_, stream) = self.active.take().ok_or("No active preview")?;
            stream.wait().map_err(|e| format!("Preview failed: {e}"))?;
        }
        Ok(self.active.is_some())
    }
}

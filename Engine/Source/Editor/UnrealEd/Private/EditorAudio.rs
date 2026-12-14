use audio_mixer_xaudio2::FAudioMixerStream;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use ue_engine::{sound_cue::USoundCue, sound_wave::USoundWave};

pub(super) struct FPreviewAudioComponent {
    active: Option<(Option<usize>, FAudioMixerStream)>,
    enabled: bool,
    volume: f32,
    cues: BTreeMap<String, USoundCue>,
    play_order: u32,
}

impl Default for FPreviewAudioComponent {
    /// Start an editor session with an empty set of lazily loaded notifications.
    fn default() -> Self {
        Self {
            active: None,
            enabled: true,
            volume: 1.,
            cues: BTreeMap::new(),
            play_order: 0,
        }
    }
}

impl FPreviewAudioComponent {
    /// Apply each editor preference layer in installation, project and user order.
    pub(super) fn configure(&mut self, file: &ue_core::config::FConfigFile) -> Result<(), String> {
        const SECTION: &str = "/Script/UnrealEd.LevelEditorMiscSettings";
        if let Some(enabled) = file.get_bool(SECTION, "bEnableEditorSounds") {
            self.enabled = enabled
        }
        if let Some(value) = file.repeated(SECTION, "EditorVolumeLevel").last() {
            let level = value
                .parse::<f32>()
                .map_err(|e| format!("EditorVolumeLevel {value}: {e}"))?;
            if !level.is_finite() {
                return Err("Nonfinite preview volume".into());
            }
            self.volume = level.clamp(0., 1.);
        }
        Ok(())
    }

    /// Resolve the current content tile separately from editor notifications.
    pub(super) fn playing(&self) -> Option<usize> {
        self.active.as_ref().and_then(|(index, _)| *index)
    }

    /// Reuse installed editor cues across play, simulation and possession transitions.
    pub(super) fn notify(
        &mut self,
        event: &str,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<(), String> {
        if !self.enabled || self.volume == 0. {
            return Ok(());
        }
        if !self.cues.contains_key(event) {
            let package = format!("/Engine/EditorSounds/GamePreview/{event}_Cue");
            let Some(file) = resolve(&package).map_err(|e| format!("Find {package}: {e}"))? else {
                return Ok(());
            };
            let bytes =
                std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
            let cue = USoundCue::read(&bytes, &resolve, self.play_order)
                .map_err(|e| format!("Decode {event}: {e}"))?;
            self.cues.insert(event.to_owned(), cue);
        }
        self.stop()
            .map_err(|e| format!("End previous notification: {e}"))?;
        let cue = self.cues.get(event).ok_or("Missing cached notification")?;
        let stream = FAudioMixerStream::play_cue(cue, self.volume)
            .map_err(|e| format!("Preview {event}: {e}"))?;
        self.active = Some((None, stream));
        Ok(())
    }

    /// Toggle a wave or connected sound cue without opening an asset editor.
    pub(super) fn toggle(
        &mut self,
        index: usize,
        path: &Path,
        is_cue: bool,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<(), String> {
        let playing = self.playing() == Some(index);
        self.stop().map_err(|e| format!("Replace preview: {e}"))?;
        if playing {
            return Ok(());
        }
        self.play_order = self.play_order.wrapping_add(1);
        let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let stream = if is_cue {
            let cue = USoundCue::read(&bytes, &resolve, self.play_order)
                .map_err(|e| format!("Load cue {}: {e}", path.display()))?;
            FAudioMixerStream::play_cue(&cue, self.volume)
        } else {
            let wave =
                USoundWave::read(&bytes).map_err(|e| format!("Load {}: {e}", path.display()))?;
            FAudioMixerStream::play(Arc::new(wave), Default::default(), self.volume)
        }
        .map_err(|e| format!("Play {}: {e}", path.display()))?;
        self.active = Some((Some(index), stream));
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

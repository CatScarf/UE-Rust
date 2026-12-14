use std::path::Path;
use ue_engine::sound_cue::USoundCue;

/// Resolve the editor's installed sound cues and drain the decoded players without a live device.
pub fn run(engine: &Path) -> Result<(), String> {
    let root = engine.join("Content/EditorSounds");
    if !root
        .try_exists()
        .map_err(|e| format!("Editor sounds: {e}"))?
    {
        return Ok(());
    }
    let resolve =
        |package: &str| ue_core::paths::FPaths::engine_asset(&engine.join("Content"), package);
    let start = std::time::Instant::now();
    let mut total = 0;
    for event in [
        "GamePreview/StartPlayInEditor",
        "GamePreview/EndPlayInEditor",
        "GamePreview/StartSimulate",
        "GamePreview/EndSimulate",
        "GamePreview/PossessPlayer",
        "GamePreview/EjectFromPlayer",
        "Notifications/CompileSuccess",
        "Notifications/CompileFailed",
        "Notifications/CompileStart",
    ] {
        let file = root.join(format!("{event}_Cue.uasset"));
        let data = std::fs::read(&file).map_err(|e| format!("Read {event}: {e}"))?;
        let cue = USoundCue::read(&data, &resolve, 0).map_err(|e| format!("{event}: {e}"))?;
        if !cue.duration.is_finite() || cue.duration <= 0. || cue.duration > 10. {
            return Err(format!("Invalid {event} duration {}", cue.duration));
        }
        if event == "GamePreview/StartPlayInEditor"
            && !matches!(cue.instances.as_slice(),[instance] if instance.volume==0.25 && !instance.looping && instance.pitch==1.)
        {
            return Err("Unexpected StartPlayInEditor player settings".into());
        }
        let mut mixer = audio_mixer::FMixerSourceManager::new(48000, 16)
            .map_err(|e| format!("Cue bus: {e}"))?;
        mixer
            .play_cue(&cue)
            .map_err(|e| format!("Play {event}: {e}"))?;
        let expected = cue.duration * 48000.;
        let mut frames = 0;
        let mut block = [[0.; 2]; 512];
        while mixer.active() > 0 && frames < 480000 {
            let n = mixer.mix(&mut block);
            if n == 0 {
                return Err(format!("No cue progress for {event}"));
            }
            frames += n;
        }
        if (frames as f64 - expected).abs() > 1.01 {
            return Err(format!("Cue {event} length {frames} vs {expected}"));
        }
        total += frames;
    }
    eprintln!(
        "SoundCue editor frames={total} decode and mix={:?}",
        start.elapsed()
    );
    Ok(())
}

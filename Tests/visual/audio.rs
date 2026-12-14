use audio_mixer::FPlaybackParameters;
use audio_mixer_xaudio2::FAudioMixerStream;
use ue_engine::sound_wave::USoundWave;

/// Exercise the Windows preview output at zero source volume without changing the endpoint.
pub fn run() -> Result<(), String> {
    let Some(engine) = std::env::var_os("UE_ENGINE_DIR") else {
        return Ok(());
    };
    let path = std::path::PathBuf::from(engine).join("Content/EngineSounds/1kSineTonePing.uasset");
    if !path.try_exists().map_err(|e| format!("Check tone: {e}"))? {
        return Ok(());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Read tone: {e}"))?;
    let wave = USoundWave::read(&bytes).map_err(|e| format!("Decode tone: {e}"))?;
    let expected = wave.frames() as u64;
    let params = FPlaybackParameters {
        looping: Some(false),
        ..Default::default()
    };
    let stream = FAudioMixerStream::play(std::sync::Arc::new(wave), params, 0.)
        .map_err(|e| format!("Play tone: {e}"))?;
    let frames = stream.wait().map_err(|e| format!("Drain tone: {e}"))?;
    if frames != expected {
        return Err(format!("Unexpected XAudio2 frame count {frames}"));
    }
    eprintln!("XAudio2 muted source={expected} drained={frames}");
    overlay(&path).map_err(|e| format!("Content browser sound button: {e}"))
}

/// Paint a real registered sound through the drawer and check that its hover button owns the hit.
fn overlay(path: &std::path::Path) -> Result<(), String> {
    use level_editor::{Action, SLevelEditor};
    use slate_core::Point;
    let mut asset =
        asset_registry::FAssetData::read(path).map_err(|e| format!("Read tone metadata: {e}"))?;
    asset.package_name = format!("/Game/{}", asset.name);
    let mut registry = asset_registry::FAssetRegistry::default();
    registry.assets.push(asset);
    let mut editor = SLevelEditor::new("Audio".into());
    editor.set_content("Audio".into(), registry, None);
    editor.execute(Action::ContentDrawer);
    editor.tick_drawer(std::time::Instant::now() + std::time::Duration::from_secs(1));
    let plain = editor.paint(1920, 1080, Point { x: 0, y: 0 });
    let tile = plain.anchor(Action::Asset(0)).ok_or("Missing sound tile")?;
    let point = Point {
        x: tile.min.x + tile.width() / 2,
        y: tile.min.y + tile.width() / 2,
    };
    if plain.anchor(Action::PreviewSound(0)).is_some() {
        return Err("Unexpected idle preview button".into());
    }
    let hover = editor.paint(1920, 1080, point);
    let button = hover
        .anchor(Action::PreviewSound(0))
        .ok_or("Missing audio button")?;
    if !button.contains(point) || hover.at(point) != Some(Action::PreviewSound(0)) {
        return Err("Sound preview lost hit priority".into());
    }
    eprintln!(
        "SoundWave hover={}x{} selection preserved",
        button.width(),
        button.height()
    );
    Ok(())
}

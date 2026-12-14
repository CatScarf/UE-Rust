use audio_mixer::{FMixerSourceManager, FPlaybackParameters};
use std::sync::Arc;
use ue_engine::sound_wave::USoundWave;

/// Exercise stereo interpolation, looping, pause and release across unequal mixer blocks.
pub fn run() -> Result<(), String> {
    let mut bytes = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    bytes.extend(24000_u32.to_le_bytes());
    bytes.extend(96000_u32.to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data\x08\0\0\0");
    for value in [0_i16, 16384, 16384, -16384] {
        bytes.extend(value.to_le_bytes())
    }
    let wave = Arc::new(USoundWave::from_wave(&bytes).map_err(|e| format!("Stereo fixture: {e}"))?);
    let mut mixer =
        FMixerSourceManager::new(48000, 2).map_err(|e| format!("Create stereo bus: {e}"))?;
    let id = mixer
        .play(
            wave.clone(),
            FPlaybackParameters {
                looping: Some(true),
                ..Default::default()
            },
        )
        .map_err(|e| format!("Loop fixture: {e}"))?;
    let mut block = [[0.; 2]; 3];
    mixer.mix(&mut block);
    assert_eq!(block, [[0., 0.5], [0.25, 0.], [0.5, -0.5]]);
    mixer
        .pause(id, true)
        .map_err(|e| format!("Pause stereo: {e}"))?;
    mixer.mix(&mut block);
    assert_eq!(block, [[0.; 2]; 3]);
    mixer
        .pause(id, false)
        .map_err(|e| format!("Resume stereo: {e}"))?;
    mixer.mix(&mut block);
    assert_eq!(block, [[0.25, 0.], [0., 0.5], [0.25, 0.]]);
    assert!(mixer.stop(id, 2));
    mixer.mix(&mut block);
    assert_eq!(block, [[0.25, -0.25], [0.; 2], [0.; 2]]);
    assert_eq!(mixer.active(), 0);
    mixer
        .play(
            wave.clone(),
            FPlaybackParameters {
                pitch: 2.,
                ..Default::default()
            },
        )
        .map_err(|e| format!("One shot: {e}"))?;
    mixer.mix(&mut block);
    assert_eq!(block, [[0., 0.5], [0.5, -0.5], [0.; 2]]);
    assert_eq!(mixer.active(), 0);
    let cue = ue_engine::sound_cue::USoundCue {
        instances: vec![ue_engine::sound_cue::FWaveInstance {
            wave,
            volume: 0.5,
            pitch: 2.,
            start: 4. / 48000.,
            looping: false,
        }],
        duration: 6. / 48000.,
    };
    mixer
        .play_cue(&cue)
        .map_err(|e| format!("Schedule cue: {e}"))?;
    assert_eq!(mixer.mix(&mut block), 3);
    assert_eq!(block, [[0.; 2]; 3]);
    assert_eq!(mixer.mix(&mut block), 3);
    assert_eq!(block, [[0.; 2], [0., 0.25], [0.25, -0.25]]);
    assert_eq!(mixer.active(), 0);
    Ok(())
}

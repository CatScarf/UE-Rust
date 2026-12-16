use crate::audio_output_watchdog::FAudioPlatformDeviceInfo;
use crate::bus::FAudioBusKey;
use crate::mixer_device::FMixerDevice;
use crate::sound_file::FSoundFileDescription;
use crate::sound_file_io_enums::{sound_file_channel_map, sound_file_format};
use crate::sound_file_io_manager::FSoundFileIOManager;
use crate::submix::FSoundEffectSubmixPtr;
use signal_processing::constant_q::FPseudoConstantQ;
use std::path::{Path, PathBuf};

/// Musical note names for 12-tone equal-temperament spectral band construction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EMusicalNoteName {
    #[default]
    C = 0,
    Db = 1,
    D = 2,
    Eb = 3,
    E = 4,
    F = 5,
    Gb = 6,
    G = 7,
    Ab = 8,
    A = 9,
    Bb = 10,
    B = 11,
}

/// Blueprint mirror of `Audio::EAudioMixerStreamDataFormat::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioMixerStreamDataFormatType {
    #[default]
    Unknown,
    Float,
    Int16,
    Unsupported,
}

/// Format a stream data format enum matching `DataFormatAsString`.
pub fn data_format_as_string(format_type: EAudioMixerStreamDataFormatType) -> &'static str {
    match format_type {
        EAudioMixerStreamDataFormatType::Unknown => "Unknown",
        EAudioMixerStreamDataFormatType::Float => "Float",
        EAudioMixerStreamDataFormatType::Int16 => "Int16",
        EAudioMixerStreamDataFormatType::Unsupported => "Unsupported",
    }
}

/// Blueprint mirror of `Audio::EAudioMixerChannel::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioMixerChannelType {
    #[default]
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    BackLeft,
    BackRight,
    FrontLeftOfCenter,
    FrontRightOfCenter,
    BackCenter,
    SideLeft,
    SideRight,
    TopCenter,
    TopFrontLeft,
    TopFrontCenter,
    TopFrontRight,
    TopBackLeft,
    TopBackCenter,
    TopBackRight,
    Unknown,
}

impl EAudioMixerChannelType {
    /// Return canonical display name matching `ToString(EAudioMixerChannelType)`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FrontLeft => "FrontLeft",
            Self::FrontRight => "FrontRight",
            Self::FrontCenter => "FrontCenter",
            Self::LowFrequency => "LowFrequency",
            Self::BackLeft => "BackLeft",
            Self::BackRight => "BackRight",
            Self::FrontLeftOfCenter => "FrontLeftOfCenter",
            Self::FrontRightOfCenter => "FrontRightOfCenter",
            Self::BackCenter => "BackCenter",
            Self::SideLeft => "SideLeft",
            Self::SideRight => "SideRight",
            Self::TopCenter => "TopCenter",
            Self::TopFrontLeft => "TopFrontLeft",
            Self::TopFrontCenter => "TopFrontCenter",
            Self::TopFrontRight => "TopFrontRight",
            Self::TopBackLeft => "TopBackLeft",
            Self::TopBackCenter => "TopBackCenter",
            Self::TopBackRight => "TopBackRight",
            Self::Unknown => "Unknown",
        }
    }
}

/// Result status returned by `SwapAudioOutputDevice`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESwapAudioOutputDeviceResultState {
    Failure,
    Success,
    #[default]
    None,
}

/// Render execution mode matching `EAudioDeviceRenderMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EAudioDeviceRenderMode {
    #[default]
    Realtime = 0,
    NonRealtime = 1,
    Deterministic = 2,
}

/// Export format for recorded submix output matching `EAudioRecordingExportType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioRecordingExportType {
    SoundWave,
    #[default]
    WavFile,
}

/// Frequency band preset for `MakePresetSpectralAnalysisBandSettings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioSpectrumBandPresetType {
    #[default]
    KickDrum,
    SnareDrum,
    Voice,
    Cymbals,
}

/// Single band specification returned by spectral analysis band helpers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSoundSubmixSpectralAnalysisBandSettings {
    pub band_frequency: f32,
    pub attack_time_msec: i32,
    pub release_time_msec: i32,
    pub q_factor: f32,
}

/// Result payload returned by `SwapAudioOutputDevice`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSwapAudioOutputResult {
    pub current_device_id: String,
    pub requested_device_id: String,
    pub result: ESwapAudioOutputDeviceResultState,
}

/// Blueprint-readable audio output device description matching `FAudioOutputDeviceInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FAudioOutputDeviceInfo {
    pub name: String,
    pub device_id: String,
    pub num_channels: i32,
    pub sample_rate: i32,
    pub format: EAudioMixerStreamDataFormatType,
    pub output_channel_array: Vec<EAudioMixerChannelType>,
    pub b_is_system_default: bool,
    pub b_is_current_device: bool,
}

impl Default for FAudioOutputDeviceInfo {
    /// Initialize default output device metadata.
    fn default() -> Self {
        Self {
            name: String::new(),
            device_id: String::new(),
            num_channels: 0,
            sample_rate: 0,
            format: EAudioMixerStreamDataFormatType::Unknown,
            output_channel_array: Vec::new(),
            b_is_system_default: true,
            b_is_current_device: false,
        }
    }
}

/// Single source effect chain entry matching `FSourceEffectChainEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSourceEffectChainEntry {
    pub preset_id: u32,
    pub b_bypass: bool,
}

/// Source effect preset chain asset matching `USoundEffectSourcePresetChain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct USoundEffectSourcePresetChain {
    pub unique_id: u32,
    pub chain: Vec<FSourceEffectChainEntry>,
    pub b_play_effect_chain_tails: bool,
}

/// Validate a Blueprint bounce WAV file name and relative subfolder matching `Audio::CanWriteBouncedWavFile`.
pub fn can_write_bounced_wav_file(file_name: &str, file_path: &str) -> bool {
    if file_name.is_empty() || has_control_or_nul(file_name) || has_control_or_nul(file_path) {
        return false;
    }
    if file_name == "." || file_name == ".." {
        return false;
    }
    if file_name.ends_with('.') || file_name.ends_with(' ') {
        return false;
    }
    if file_name.chars().any(is_invalid_filename_char) {
        return false;
    }
    if is_windows_reserved_device_name(file_name) {
        return false;
    }
    if !file_path.is_empty() {
        if is_absolute_or_drive_prefixed(file_path) {
            return false;
        }
        let mut depth: i32 = 0;
        for segment in file_path.split(['/', '\\']) {
            if segment.is_empty() || segment == "." {
                continue;
            }
            if segment == ".." {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
                continue;
            }
            if segment.ends_with('.') || segment.ends_with(' ') {
                return false;
            }
            if segment.chars().any(is_invalid_filename_char)
                || is_windows_reserved_device_name(segment)
            {
                return false;
            }
            depth += 1;
        }
    }
    true
}

fn has_control_or_nul(s: &str) -> bool {
    s.chars()
        .any(|c| c == '\0' || (c as u32) < 0x20 || c == '\x7F')
}

fn is_invalid_filename_char(c: char) -> bool {
    matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

fn is_absolute_or_drive_prefixed(path: &str) -> bool {
    if path.starts_with('/') || path.starts_with('\\') {
        return true;
    }
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_windows_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Mark the matching device entry as `b_is_current_device = true` matching `MarkCurrentOutputDevice`.
pub fn mark_current_output_device(
    in_out_devices: &mut [FAudioOutputDeviceInfo],
    current_device_id: &str,
) {
    for dev in in_out_devices {
        dev.b_is_current_device = dev.device_id == current_device_id;
    }
}

/// Return true if `current_device` satisfies `accepted_device_ids` (or system default when empty).
pub fn is_on_requested_output_device(
    accepted_device_ids: &[String],
    current_device: &FAudioPlatformDeviceInfo,
) -> bool {
    if accepted_device_ids.is_empty() {
        current_device.b_is_system_default
    } else {
        accepted_device_ids
            .iter()
            .any(|id| id == &current_device.device_id)
    }
}

/// Static Blueprint function library matching `UAudioMixerBlueprintLibrary`.
pub struct UAudioMixerBlueprintLibrary;

impl UAudioMixerBlueprintLibrary {
    /// Format `FAudioOutputDeviceInfo` into the exact human-readable UE 6 layout string.
    pub fn conv_audio_output_device_info_to_string(info: &FAudioOutputDeviceInfo) -> String {
        let mut out = format!(
            "Device Name: {}, \nDevice Id: {}, \nNum Channels: {}, \nSample Rate: {}, \nFormat: {},  \nIs System Default: {}, \n",
            info.name,
            info.device_id,
            info.num_channels,
            info.sample_rate,
            data_format_as_string(info.format),
            u32::from(info.b_is_system_default),
        );
        out.push_str("Output Channel Array: \n");
        let count = info.num_channels.max(0) as usize;
        for i in 0..count {
            if let Some(ch) = info.output_channel_array.get(i) {
                out.push_str(&format!("\t{i}: {} \n", ch.as_str()));
            }
        }
        out
    }

    /// Add a submix effect to the master submix on `device`.
    pub fn add_master_submix_effect(device: &mut FMixerDevice, effect: FSoundEffectSubmixPtr) {
        let main_id = device.source_manager.get_master_submix_id();
        let _ = Self::add_submix_effect(device, main_id, effect);
    }

    /// Remove all instances of `preset_id` from the master submix on `device`.
    pub fn remove_master_submix_effect(device: &mut FMixerDevice, preset_id: u32) {
        let main_id = device.source_manager.get_master_submix_id();
        Self::remove_submix_effect(device, main_id, preset_id);
    }

    /// Clear all effects on the master submix on `device`.
    pub fn clear_master_submix_effects(device: &mut FMixerDevice) {
        let main_id = device.source_manager.get_master_submix_id();
        Self::clear_submix_effects(device, main_id);
    }

    /// Append a submix effect to `submix_id` and return the new effect count.
    pub fn add_submix_effect(
        device: &mut FMixerDevice,
        submix_id: u32,
        effect: FSoundEffectSubmixPtr,
    ) -> i32 {
        let Some(submix) = device.source_manager.get_submix(submix_id) else {
            return 0;
        };
        let mut guard = submix.lock().unwrap_or_else(|p| p.into_inner());
        guard.add_sound_effect_submix(effect);
        guard.get_num_effects() as i32
    }

    /// Remove effects matching `preset_id` from `submix_id`.
    pub fn remove_submix_effect(device: &mut FMixerDevice, submix_id: u32, preset_id: u32) {
        if let Some(submix) = device.source_manager.get_submix(submix_id) {
            submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove_sound_effect_submix(preset_id);
        }
    }

    /// Remove the effect at `chain_index` from `submix_id`.
    pub fn remove_submix_effect_at_index(
        device: &mut FMixerDevice,
        submix_id: u32,
        chain_index: i32,
    ) {
        if chain_index < 0 {
            return;
        }
        if let Some(submix) = device.source_manager.get_submix(submix_id) {
            submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove_sound_effect_submix_at_index(chain_index as usize);
        }
    }

    /// Replace the effect at `chain_index` on `submix_id`.
    pub fn replace_submix_effect(
        device: &mut FMixerDevice,
        submix_id: u32,
        chain_index: i32,
        effect: FSoundEffectSubmixPtr,
    ) {
        if chain_index < 0 {
            return;
        }
        if let Some(submix) = device.source_manager.get_submix(submix_id) {
            submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .replace_sound_effect_submix(chain_index as usize, effect);
        }
    }

    /// Clear all effects on `submix_id`.
    pub fn clear_submix_effects(device: &mut FMixerDevice, submix_id: u32) {
        if let Some(submix) = device.source_manager.get_submix(submix_id) {
            submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear_sound_effect_submixes();
        }
    }

    /// Override the submix effect chain with a fade duration in seconds.
    pub fn set_submix_effect_chain_override(
        device: &mut FMixerDevice,
        submix_id: u32,
        chain: Vec<FSoundEffectSubmixPtr>,
        fade_time_sec: f32,
    ) {
        if chain.is_empty() {
            return;
        }
        if let Some(submix) = device.source_manager.get_submix(submix_id) {
            submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .set_submix_effect_chain_override(chain, fade_time_sec);
        }
    }

    /// Clear any active effect chain override on `submix_id`.
    pub fn clear_submix_effect_chain_override(
        device: &mut FMixerDevice,
        submix_id: u32,
        fade_time_sec: f32,
    ) {
        if let Some(submix) = device.source_manager.get_submix(submix_id) {
            submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear_submix_effect_chain_override(fade_time_sec);
        }
    }

    /// Start recording master output on `device`.
    pub fn start_recording_output(device: &mut FMixerDevice, expected_duration: f32) {
        device.start_recording(expected_duration);
    }

    /// Pause active recording on `device`.
    pub fn pause_recording_output(device: &mut FMixerDevice) {
        device.pause_recording();
    }

    /// Resume paused recording on `device`.
    pub fn resume_recording_output(device: &mut FMixerDevice) {
        device.resume_recording();
    }

    /// Stop recording and write a validated WAV under `bounce_root/path/name.wav`.
    pub fn stop_recording_output_to_wav(
        device: &mut FMixerDevice,
        bounce_root: &Path,
        name: &str,
        rel_path: &str,
    ) -> Result<PathBuf, String> {
        if !can_write_bounced_wav_file(name, rel_path) {
            let _ = device.stop_recording();
            return Err(format!(
                "Refusing to write wav file '{name}' in '{rel_path}'"
            ));
        }
        let (samples, channels, sample_rate) = device.stop_recording();
        if samples.is_empty() || channels == 0 || sample_rate <= 0.0 {
            return Err("Nothing was recorded".to_string());
        }
        let mut dir = bounce_root.to_path_buf();
        if !rel_path.is_empty() {
            dir.push(rel_path);
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("Create bounce directory: {e}"))?;
        let file_name = if name.ends_with(".wav") {
            name.to_string()
        } else {
            format!("{name}.wav")
        };
        let out_path = dir.join(file_name);

        let desc = FSoundFileDescription {
            num_frames: (samples.len() / channels) as i64,
            sample_rate: sample_rate.round() as i32,
            num_channels: channels as i32,
            format_flags: sound_file_format::WAV | sound_file_format::PCM_SIGNED_16,
            num_sections: 1,
            b_is_seekable: 1,
        };
        let mut ch_map = vec![sound_file_channel_map::Type::Invalid; channels];
        crate::sound_file_io_manager_impl::get_default_mappings_for_channel_number(
            channels as i32,
            &mut ch_map,
        );
        let mgr = FSoundFileIOManager::new();
        let mut writer = mgr.create_sound_file_writer();
        writer.init(&desc, &ch_map, 1.0);
        let mut written = 0;
        writer.write_samples_f32(&samples, samples.len() as i64, &mut written);
        writer.release();
        let mut encoded = None;
        writer.get_data(&mut encoded);
        let bytes = encoded.ok_or_else(|| "WAV encoder produced no data".to_string())?;
        std::fs::write(&out_path, bytes).map_err(|e| format!("Write WAV file: {e}"))?;
        Ok(out_path)
    }

    /// Build 12-TET musically spaced spectral analysis bands matching `MakeMusicalSpectralAnalysisBandSettings`.
    pub fn make_musical_spectral_analysis_band_settings(
        num_semitones: i32,
        starting_note: EMusicalNoteName,
        starting_octave: i32,
        attack_time_msec: i32,
        release_time_msec: i32,
    ) -> Vec<FSoundSubmixSpectralAnalysisBandSettings> {
        let num_notes = num_semitones.clamp(0, 10_000);
        let start_oct = starting_octave.clamp(-1, 10);
        let attack = attack_time_msec.clamp(0, 10_000);
        let release = release_time_msec.clamp(0, 10_000);
        let bands_per_octave = 12.0f32;
        let q_factor = 1.0 / (2.0f32.powf(1.0 / bands_per_octave) - 1.0);

        let mut note_index = (starting_note as i32) - (EMusicalNoteName::A as i32);
        note_index += 12 * (start_oct - 4);
        let start_freq = 440.0 * 2.0f32.powf(note_index as f32 / 12.0);

        (0..num_notes)
            .map(|i| FSoundSubmixSpectralAnalysisBandSettings {
                band_frequency: FPseudoConstantQ::get_constant_q_center_frequency(
                    i,
                    start_freq,
                    bands_per_octave,
                ),
                q_factor,
                attack_time_msec: attack,
                release_time_msec: release,
            })
            .collect()
    }

    /// Build logarithmically spaced spectral bands matching `MakeFullSpectrumSpectralAnalysisBandSettings`.
    pub fn make_full_spectrum_spectral_analysis_band_settings(
        num_bands: i32,
        min_frequency: f32,
        max_frequency: f32,
        attack_time_msec: i32,
        release_time_msec: i32,
    ) -> Vec<FSoundSubmixSpectralAnalysisBandSettings> {
        let bands = num_bands.clamp(0, 10_000);
        let min_f = min_frequency.clamp(20.0, 20_000.0);
        let max_f = max_frequency.clamp(min_f, 20_000.0);
        let attack = attack_time_msec.clamp(0, 10_000);
        let release = release_time_msec.clamp(0, 10_000);

        let num_octaves = (max_f / min_f).ln() / 2.0f32.ln();
        let bands_per_octave = (bands as f32) / num_octaves.max(0.01);
        let q_factor = 1.0 / (2.0f32.powf(1.0 / bands_per_octave.max(0.01)) - 1.0);

        (0..bands)
            .map(|i| FSoundSubmixSpectralAnalysisBandSettings {
                band_frequency: FPseudoConstantQ::get_constant_q_center_frequency(
                    i,
                    min_f,
                    bands_per_octave.max(0.01),
                ),
                q_factor,
                attack_time_msec: attack,
                release_time_msec: release,
            })
            .collect()
    }

    /// Build instrument-preset spectral bands matching `MakePresetSpectralAnalysisBandSettings`.
    pub fn make_preset_spectral_analysis_band_settings(
        preset: EAudioSpectrumBandPresetType,
        num_bands: i32,
        attack_time_msec: i32,
        release_time_msec: i32,
    ) -> Vec<FSoundSubmixSpectralAnalysisBandSettings> {
        let (min_f, max_f) = match preset {
            EAudioSpectrumBandPresetType::KickDrum => (40.0, 100.0),
            EAudioSpectrumBandPresetType::SnareDrum => (150.0, 4500.0),
            EAudioSpectrumBandPresetType::Voice => (300.0, 3000.0),
            EAudioSpectrumBandPresetType::Cymbals => (6000.0, 16_000.0),
        };
        Self::make_full_spectrum_spectral_analysis_band_settings(
            num_bands,
            min_f,
            max_f,
            attack_time_msec,
            release_time_msec,
        )
    }

    /// Start an audio bus on `device`'s bus subsystem.
    pub fn start_audio_bus(
        device: &mut FMixerDevice,
        bus_id: u32,
        bus_name: &str,
        num_channels: usize,
    ) {
        device.bus_subsystem.start_audio_bus_by_id(
            bus_id,
            bus_name,
            num_channels,
            false,
            Some(&mut device.source_manager),
        );
    }

    /// Stop an audio bus on `device`'s bus subsystem.
    pub fn stop_audio_bus(device: &mut FMixerDevice, bus_id: u32) {
        device.bus_subsystem.stop_audio_bus(
            FAudioBusKey::with_object_id(bus_id),
            Some(&mut device.source_manager),
        );
    }

    /// Query whether `bus_id` is active on `device`'s bus subsystem.
    pub fn is_audio_bus_active(device: &FMixerDevice, bus_id: u32) -> bool {
        device
            .bus_subsystem
            .is_audio_bus_active(FAudioBusKey::with_object_id(bus_id))
    }

    /// Append a source effect entry to a preset chain.
    pub fn add_source_effect_to_preset_chain(
        preset_chain: &mut USoundEffectSourcePresetChain,
        entry: FSourceEffectChainEntry,
    ) {
        preset_chain.chain.push(entry);
    }

    /// Remove a source effect entry by index from a preset chain.
    pub fn remove_source_effect_from_preset_chain(
        preset_chain: &mut USoundEffectSourcePresetChain,
        entry_index: i32,
    ) {
        if entry_index >= 0 && (entry_index as usize) < preset_chain.chain.len() {
            preset_chain.chain.remove(entry_index as usize);
        }
    }

    /// Toggle bypass on an entry inside a source effect preset chain.
    pub fn set_bypass_source_effect_chain_entry(
        preset_chain: &mut USoundEffectSourcePresetChain,
        entry_index: i32,
        b_bypassed: bool,
    ) {
        if entry_index >= 0 && (entry_index as usize) < preset_chain.chain.len() {
            preset_chain.chain[entry_index as usize].b_bypass = b_bypassed;
        }
    }

    /// Return entry count in a source effect preset chain.
    pub fn get_number_of_entries_in_source_effect_chain(
        preset_chain: &USoundEffectSourcePresetChain,
    ) -> i32 {
        preset_chain.chain.len() as i32
    }
}

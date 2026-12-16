use crate::FMixerSourceManager;
use crate::audio_bus_subsystem::UAudioBusSubsystem;
use crate::audio_mixer_clock_manager::{FPersistentQuartzSubsystemData, FQuartzClockManager};
use crate::bus::FAudioBusKey;
use crate::channel_maps::EMonoChannelUpmixMethod;
use crate::submix::{FMixerSubmix, FSoundEffectSubmixPtr};
use crate::submix_effect_eq::FSubmixEffectSubmixEQ;
use crate::submix_effect_reverb::FSubmixEffectReverb;
use signal_processing::multithreaded_patching::{FPatchOutput, FPatchOutputStrongPtr};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Required submix slots owned by the mixer device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ERequiredSubmixes {
    Main,
    BaseDefault,
    Reverb,
    Eq,
    Count,
}

/// Timing snapshot shared between the audio render and game threads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAudioThreadTimingData {
    pub start_time: f64,
    pub audio_thread_time: f64,
    pub audio_render_thread_time: f64,
    pub audio_thread_time_jitter_delta: f64,
}

impl Default for FAudioThreadTimingData {
    /// Initialize the timing snapshot with the UE defaults.
    fn default() -> Self {
        Self {
            start_time: 0.0,
            audio_thread_time: 0.0,
            audio_render_thread_time: 0.0,
            audio_thread_time_jitter_delta: 0.05,
        }
    }
}

/// Timing data used to interpolate the audio clock between callbacks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FAudioClockTimingData {
    pub update_time: f64,
}

impl FAudioClockTimingData {
    /// Interpolate the audio clock from the last update timestamp.
    pub fn get_interpolated_audio_clock(
        &self,
        in_audio_clock: f64,
        in_audio_clock_delta: f64,
    ) -> f64 {
        if self.update_time > 0.0 && in_audio_clock_delta > 0.0 {
            let target_clock = in_audio_clock + in_audio_clock_delta;
            let current_delta_seconds = platform_seconds() - self.update_time;
            let alpha = (current_delta_seconds / in_audio_clock_delta).clamp(0.0, 1.0);
            in_audio_clock + (target_clock - in_audio_clock) * alpha
        } else {
            in_audio_clock
        }
    }
}

/// Thread-safe map of object identifiers to submix instances.
#[derive(Default)]
pub struct FSubmixMap {
    submix_map: BTreeMap<u32, Arc<Mutex<FMixerSubmix>>>,
}

impl FSubmixMap {
    /// Insert or replace a submix by object identifier.
    pub fn add(&mut self, object_id: u32, mixer_submix: Arc<Mutex<FMixerSubmix>>) {
        self.submix_map.insert(object_id, mixer_submix);
    }

    /// Find a submix by object identifier.
    pub fn find_ref(&self, object_id: u32) -> Option<Arc<Mutex<FMixerSubmix>>> {
        self.submix_map.get(&object_id).cloned()
    }

    /// Remove a submix by object identifier.
    pub fn remove(&mut self, object_id: u32) -> bool {
        self.submix_map.remove(&object_id).is_some()
    }

    /// Clear all submix entries.
    pub fn reset(&mut self) {
        self.submix_map.clear();
    }

    /// Return all registered object identifiers.
    pub fn get_keys(&self) -> Vec<u32> {
        self.submix_map.keys().copied().collect()
    }
}

/// CPU mixer device coordinating the source manager and render clock.
pub struct FMixerDevice {
    pub source_manager: FMixerSourceManager,
    pub sample_rate: f32,
    pub num_output_channels: usize,
    pub num_output_frames: usize,
    pub audio_clock: f64,
    pub audio_clock_delta: f64,
    pub audio_thread_timing: FAudioThreadTimingData,
    pub audio_clock_timing: FAudioClockTimingData,
    pub submixes: FSubmixMap,
    pub bus_subsystem: UAudioBusSubsystem,
    pub quantized_event_clock_manager: FQuartzClockManager,
    pub quartz_subsystem_data: Arc<Mutex<FPersistentQuartzSubsystemData>>,
    required_submix_ids: [Option<u32>; 4],
    pub b_initialized: bool,
    pub master_fade_volume: f32,
    pub mono_channel_upmix_method: EMonoChannelUpmixMethod,
}

impl FMixerDevice {
    /// Create a mixer device with the requested output layout.
    pub fn new(
        sample_rate: u32,
        num_output_channels: usize,
        num_output_frames: usize,
    ) -> Result<Self, String> {
        if num_output_channels == 0 || num_output_frames == 0 {
            return Err(format!(
                "Invalid mixer output layout: {num_output_channels} channels, {num_output_frames} frames"
            ));
        }
        let source_manager = FMixerSourceManager::new(sample_rate, 32)
            .map_err(|e| format!("Create source manager: {e}"))?;
        Ok(Self {
            source_manager,
            sample_rate: sample_rate as f32,
            num_output_channels,
            num_output_frames,
            audio_clock: 0.0,
            audio_clock_delta: num_output_frames as f64 / sample_rate as f64,
            audio_thread_timing: FAudioThreadTimingData::default(),
            audio_clock_timing: FAudioClockTimingData::default(),
            submixes: FSubmixMap::default(),
            bus_subsystem: UAudioBusSubsystem::new(),
            quantized_event_clock_manager: FQuartzClockManager::with_audio_device(
                sample_rate as f32,
            ),
            quartz_subsystem_data: Arc::new(Mutex::new(FPersistentQuartzSubsystemData::default())),
            required_submix_ids: [None; 4],
            b_initialized: false,
            master_fade_volume: 1.0,
            mono_channel_upmix_method: EMonoChannelUpmixMethod::EqualPower,
        })
    }

    /// Initialize UE required Main, BaseDefault, Reverb, and Eq submixes and wire effect control.
    pub fn init_required_submixes(&mut self) -> Result<[u32; 4], String> {
        let main_id = self.source_manager.get_master_submix_id();
        let base_default_id = self.source_manager.add_submix("BaseDefault")?;
        let reverb_id = self.source_manager.add_submix("Reverb")?;
        let eq_id = self.source_manager.add_submix("Eq")?;

        let mut reverb = FSubmixEffectReverb::new();
        reverb.init(self.sample_rate);
        let reverb_ptr: FSoundEffectSubmixPtr = Arc::new(Mutex::new(reverb));
        if let Some(reverb_submix) = self.source_manager.get_submix(reverb_id) {
            reverb_submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .add_sound_effect_submix(reverb_ptr);
            self.source_manager
                .get_effects_manager()
                .set_master_reverb_submix(Some(Arc::clone(&reverb_submix)));
            self.submixes.add(reverb_id, reverb_submix);
        }

        let mut eq = FSubmixEffectSubmixEQ::new();
        eq.init(self.sample_rate);
        let eq_ptr: FSoundEffectSubmixPtr = Arc::new(Mutex::new(eq));
        if let Some(eq_submix) = self.source_manager.get_submix(eq_id) {
            eq_submix
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .add_sound_effect_submix(eq_ptr);
            self.source_manager
                .get_effects_manager()
                .set_master_eq_submix(Some(Arc::clone(&eq_submix)));
            self.submixes.add(eq_id, eq_submix);
        }

        self.source_manager
            .set_submix_parent(base_default_id, main_id)?;
        self.source_manager.set_submix_parent(reverb_id, main_id)?;
        self.source_manager.set_submix_parent(eq_id, main_id)?;
        if let Some(main_submix) = self.source_manager.get_submix(main_id) {
            self.submixes.add(main_id, main_submix);
        }
        if let Some(base_submix) = self.source_manager.get_submix(base_default_id) {
            self.submixes.add(base_default_id, base_submix);
        }
        self.required_submix_ids = [
            Some(main_id),
            Some(base_default_id),
            Some(reverb_id),
            Some(eq_id),
        ];
        Ok([main_id, base_default_id, reverb_id, eq_id])
    }

    /// Return the submix identifier initialized for one required submix slot.
    pub fn get_required_submix_id(&self, slot: ERequiredSubmixes) -> Option<u32> {
        let index = match slot {
            ERequiredSubmixes::Main => 0,
            ERequiredSubmixes::BaseDefault => 1,
            ERequiredSubmixes::Reverb => 2,
            ERequiredSubmixes::Eq => 3,
            ERequiredSubmixes::Count => return None,
        };
        self.required_submix_ids[index]
    }

    /// Allocate a patch output endpoint sized for the mixer's block geometry.
    pub fn make_patch(&self, frames: usize, channels: usize, gain: f32) -> FPatchOutputStrongPtr {
        let capacity = (frames * channels * 2).max(1) as i32;
        Arc::new(FPatchOutput::new(capacity, gain))
    }

    /// Register a submix output tap onto an audio bus via the audio bus subsystem.
    pub fn register_audio_bus_to_submix(
        &mut self,
        submix_id: u32,
        bus_key: FAudioBusKey,
        bus_channels: usize,
    ) -> Result<(), String> {
        let submix = self
            .source_manager
            .get_submix(submix_id)
            .ok_or_else(|| format!("Missing submix {submix_id}"))?;
        self.bus_subsystem.register_audio_bus_to_submix(
            &submix,
            bus_key,
            self.num_output_frames,
            bus_channels,
        );
        self.bus_subsystem
            .flush_pending_actions(&mut self.source_manager);
        Ok(())
    }

    /// Detach a submix output tap from an audio bus via the audio bus subsystem.
    pub fn unregister_audio_bus_from_submix(
        &mut self,
        submix_id: u32,
        bus_key: FAudioBusKey,
    ) -> Result<(), String> {
        let submix = self
            .source_manager
            .get_submix(submix_id)
            .ok_or_else(|| format!("Missing submix {submix_id}"))?;
        self.bus_subsystem
            .unregister_audio_bus_from_submix(&submix, bus_key);
        Ok(())
    }

    /// Initialize the CPU render path.
    pub fn initialize_hardware(&mut self) -> bool {
        self.b_initialized = true;
        self.audio_thread_timing.start_time = platform_seconds();
        true
    }

    /// Tear down the CPU render path.
    pub fn teardown_hardware(&mut self) {
        self.b_initialized = false;
    }

    /// Fade the master output in.
    pub fn fade_in(&mut self) {
        self.master_fade_volume = 1.0;
    }

    /// Fade the master output out.
    pub fn fade_out(&mut self) {
        self.master_fade_volume = 0.0;
    }

    /// Return the current audio clock in seconds.
    pub fn get_audio_time(&self) -> f64 {
        self.audio_clock
    }

    /// Return the interpolated audio clock between buffer callbacks.
    pub fn get_interpolated_audio_clock(&self) -> f64 {
        self.audio_clock_timing
            .get_interpolated_audio_clock(self.audio_clock, self.audio_clock_delta)
    }

    /// Return the number of currently active source voices.
    pub fn get_num_active_sources(&self) -> i32 {
        self.source_manager.active() as i32
    }

    /// Return the mixed source manager for direct source control.
    pub fn get_source_manager(&self) -> &FMixerSourceManager {
        &self.source_manager
    }

    /// Return the mixed source manager mutably.
    pub fn get_source_manager_mut(&mut self) -> &mut FMixerSourceManager {
        &mut self.source_manager
    }

    /// Render one interleaved stereo output block through the source manager.
    pub fn on_process_audio_stream(&mut self, output: &mut [f32]) -> bool {
        if !self.b_initialized {
            return false;
        }
        let channels = self.num_output_channels.max(1);
        let frames = output.len() / channels;
        if frames == 0 {
            return true;
        }
        self.bus_subsystem
            .flush_pending_actions(&mut self.source_manager);
        self.quantized_event_clock_manager
            .update_with_source_manager(frames as i32, &mut self.source_manager);
        let mut scratch = vec![[0.0f32; 2]; frames];
        let mixed = self.source_manager.mix(&mut scratch).min(frames);
        output.fill(0.0);
        for frame in 0..mixed {
            for channel in 0..channels.min(2) {
                output[frame * channels + channel] =
                    scratch[frame][channel] * self.master_fade_volume;
            }
            for channel in 2..channels {
                output[frame * channels + channel] = 0.0;
            }
        }
        self.audio_clock += frames as f64 / self.sample_rate.max(1.0) as f64;
        self.audio_clock_timing.update_time = platform_seconds();
        true
    }
}

/// Return the current wall-clock time in seconds.
fn platform_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

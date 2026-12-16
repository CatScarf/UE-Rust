use crate::mixer_device::FMixerDevice;
use signal_processing::channel_map;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Mono-to-front-pair upmix method configured on the mixer device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMonoChannelUpmixMethod {
    Linear,
    #[default]
    EqualPower,
    FullVolume,
}

#[derive(Default)]
struct FChannelMapCaches {
    channel_map_cache: Vec<Vec<f32>>,
    vorbis_channel_map_cache: Vec<Vec<f32>>,
}

/// Return the process-wide channel map cache.
fn channel_map_caches() -> &'static Mutex<FChannelMapCaches> {
    static CACHES: OnceLock<Mutex<FChannelMapCaches>> = OnceLock::new();
    CACHES.get_or_init(|| Mutex::new(FChannelMapCaches::default()))
}

/// Lock the channel map cache, recovering from poisoned guards.
fn lock_caches() -> MutexGuard<'static, FChannelMapCaches> {
    match channel_map_caches().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Convert the mixer setting to the signal-processing upmix method.
fn map_upmix_method(method: EMonoChannelUpmixMethod) -> channel_map::EChannelMapMonoUpmixMethod {
    match method {
        EMonoChannelUpmixMethod::Linear => channel_map::EChannelMapMonoUpmixMethod::Linear,
        EMonoChannelUpmixMethod::EqualPower => channel_map::EChannelMapMonoUpmixMethod::EqualPower,
        EMonoChannelUpmixMethod::FullVolume => channel_map::EChannelMapMonoUpmixMethod::FullVolume,
    }
}

/// Build one non-Vorbis cache entry for a source/output pair.
fn cache_channel_map_into(
    caches: &mut FChannelMapCaches,
    upmix_method: EMonoChannelUpmixMethod,
    num_source_channels: i32,
    num_output_channels: i32,
    b_is_center_channel_only: bool,
) {
    let cache_id = FMixerDevice::get_channel_map_cache_id(
        num_source_channels,
        num_output_channels,
        b_is_center_channel_only,
    );
    let Some(cache_entry) = caches.channel_map_cache.get_mut(cache_id as usize) else {
        return;
    };
    let params = channel_map::FChannelMapParams {
        num_input_channels: num_source_channels,
        num_output_channels,
        order: channel_map::EChannelMapOrder::OutputMajorOrder,
        mono_upmix_method: map_upmix_method(upmix_method),
        b_is_center_channel_only,
    };
    cache_entry.clear();
    let _ = channel_map::create_2d_channel_map(&params, cache_entry);
}

/// Fill the entire cache when it has not been initialized yet.
fn initialize_caches(caches: &mut FChannelMapCaches, upmix_method: EMonoChannelUpmixMethod) {
    if !caches.channel_map_cache.is_empty() {
        return;
    }
    caches.channel_map_cache = vec![Vec::new(); 128];
    caches.vorbis_channel_map_cache = vec![Vec::new(); 8];
    for output_channel_count in 1..=8 {
        for input_channel_count in 1..=8 {
            cache_channel_map_into(
                caches,
                upmix_method,
                input_channel_count,
                output_channel_count,
                true,
            );
            cache_channel_map_into(
                caches,
                upmix_method,
                input_channel_count,
                output_channel_count,
                false,
            );
        }
        let mut map = Vec::new();
        let _ = channel_map::create_vorbis_2d_channel_map(
            output_channel_count,
            channel_map::EChannelMapOrder::OutputMajorOrder,
            &mut map,
        );
        if let Some(entry) = caches
            .vorbis_channel_map_cache
            .get_mut(output_channel_count as usize - 1)
        {
            *entry = map;
        }
    }
}

impl FMixerDevice {
    /// Compute the dense cache index for a source/output channel pair.
    pub fn get_channel_map_cache_id(
        num_source_channels: i32,
        num_output_channels: i32,
        b_is_center_channel_only: bool,
    ) -> i32 {
        let max_channels = channel_map::CHANNEL_MAP_MAX_NUM_CHANNELS as i32;
        if num_source_channels <= 0
            || num_output_channels <= 0
            || num_source_channels > max_channels
            || num_output_channels > max_channels
        {
            return 0;
        }
        let mut index = (num_source_channels - 1) + max_channels * (num_output_channels - 1);
        if b_is_center_channel_only {
            index += max_channels * max_channels;
        }
        index
    }

    /// Fill the channel map for the device's configured output channel count.
    pub fn get_2d_channel_map(
        &self,
        b_is_vorbis: bool,
        num_source_channels: i32,
        b_is_center_channel_only: bool,
        out_channel_map: &mut Vec<f32>,
    ) {
        self.get_2d_channel_map_for_output(
            b_is_vorbis,
            num_source_channels,
            self.num_output_channels as i32,
            b_is_center_channel_only,
            out_channel_map,
        );
    }

    /// Fill the channel map for an explicit output channel count.
    pub fn get_2d_channel_map_for_output(
        &self,
        b_is_vorbis: bool,
        num_source_channels: i32,
        num_output_channels: i32,
        b_is_center_channel_only: bool,
        out_channel_map: &mut Vec<f32>,
    ) {
        Self::get_2d_channel_map_static(
            b_is_vorbis,
            num_source_channels,
            num_output_channels,
            b_is_center_channel_only,
            self.mono_channel_upmix_method,
            out_channel_map,
        );
    }

    /// Fill the cached 2D channel map for an explicit upmix method and channel layout.
    pub fn get_2d_channel_map_static(
        b_is_vorbis: bool,
        num_source_channels: i32,
        num_output_channels: i32,
        b_is_center_channel_only: bool,
        mono_upmix_method: EMonoChannelUpmixMethod,
        out_channel_map: &mut Vec<f32>,
    ) {
        let max_channels = channel_map::CHANNEL_MAP_MAX_NUM_CHANNELS;
        if num_source_channels <= 0
            || num_output_channels <= 0
            || num_source_channels > max_channels as i32
            || num_output_channels > max_channels as i32
        {
            out_channel_map.resize(out_channel_map.len() + max_channels * max_channels, 0.0);
            return;
        }
        let mut caches = lock_caches();
        initialize_caches(&mut caches, mono_upmix_method);
        if b_is_vorbis && num_source_channels == 6 {
            if let Some(map) = caches
                .vorbis_channel_map_cache
                .get(num_output_channels as usize - 1)
            {
                out_channel_map.clear();
                out_channel_map.extend_from_slice(map);
            }
            return;
        }
        let cache_id = Self::get_channel_map_cache_id(
            num_source_channels,
            num_output_channels,
            b_is_center_channel_only,
        );
        if let Some(map) = caches.channel_map_cache.get(cache_id as usize) {
            out_channel_map.clear();
            out_channel_map.extend_from_slice(map);
        }
    }

    /// Cache one non-Vorbis channel map configuration.
    pub fn cache_channel_map(
        &self,
        num_source_channels: i32,
        num_output_channels: i32,
        b_is_center_channel_only: bool,
    ) {
        let max_channels = channel_map::CHANNEL_MAP_MAX_NUM_CHANNELS as i32;
        if num_source_channels <= 0
            || num_output_channels <= 0
            || num_source_channels > max_channels
            || num_output_channels > max_channels
        {
            return;
        }
        let mut caches = lock_caches();
        initialize_caches(&mut caches, self.mono_channel_upmix_method);
        cache_channel_map_into(
            &mut caches,
            self.mono_channel_upmix_method,
            num_source_channels,
            num_output_channels,
            b_is_center_channel_only,
        );
    }

    /// Initialize the process-wide channel map caches.
    pub fn initialize_channel_maps(&self) {
        let mut caches = lock_caches();
        initialize_caches(&mut caches, self.mono_channel_upmix_method);
    }

    /// Return the configured mono upmix method.
    pub fn get_mono_channel_upmix_method(&self) -> EMonoChannelUpmixMethod {
        self.mono_channel_upmix_method
    }
}

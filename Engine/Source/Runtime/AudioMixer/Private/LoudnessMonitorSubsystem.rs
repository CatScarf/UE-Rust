use crate::audio_mixer_engine_subsystem::UAudioMixerEngineSubsystem;
use crate::loudness_monitor::{
    FLoudnessLiveReading, FLoudnessMonitor, FLoudnessSegmentId, FLoudnessSegmentSettings,
    FLoudnessSummary,
};
use crate::mixer_device::FMixerDevice;

/// Game-thread subsystem managing per-device loudness segments matching `ULoudnessMonitorSubsystem`.
#[derive(Default)]
pub struct ULoudnessMonitorSubsystem {
    pub engine_subsystem: UAudioMixerEngineSubsystem,
    measured_submix_id: Option<u32>,
    registered_submix_id: Option<u32>,
    registered_submix_monitor_id: u32,
}

impl ULoudnessMonitorSubsystem {
    /// Construct a loudness monitor subsystem instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return whether the device supports monitoring and `au.LoudnessMonitor.Enabled` is active.
    pub fn is_measurement_available(&self) -> bool {
        self.engine_subsystem
            .get_mixer_device(FMixerDevice::is_loudness_measurement_available)
            .unwrap_or(false)
    }

    /// Open a segment, creating the device's loudness monitor on demand if enabled.
    pub fn begin_segment(&mut self, settings: FLoudnessSegmentSettings) -> FLoudnessSegmentId {
        let measured = self.measured_submix_id;
        let registered_submix = self.registered_submix_id;
        let registered_monitor_id = self.registered_submix_monitor_id;
        let Some(result) = self.engine_subsystem.get_mutable_mixer_device(|dev| {
            let monitor = dev.get_or_create_loudness_monitor()?;
            apply_submix_state(monitor, measured, registered_submix, registered_monitor_id);
            let mon_id = monitor.get_instance_id();
            let seg = monitor.begin_segment(settings);
            Some((seg, mon_id))
        }) else {
            return -1;
        };
        if let Some((seg_id, mon_id)) = result {
            self.registered_submix_id = measured;
            self.registered_submix_monitor_id = mon_id;
            seg_id
        } else {
            -1
        }
    }

    /// Return cumulative segment summary without closing it.
    pub fn checkpoint_segment(&self, seg_id: FLoudnessSegmentId) -> Option<FLoudnessSummary> {
        self.engine_subsystem
            .get_mutable_mixer_device(|dev| {
                dev.get_loudness_monitor_mut()
                    .and_then(|mon| mon.checkpoint_segment(seg_id))
            })
            .flatten()
    }

    /// Close `seg_id` and return final measurement summary.
    pub fn end_segment(&self, seg_id: FLoudnessSegmentId) -> Option<FLoudnessSummary> {
        self.engine_subsystem
            .get_mutable_mixer_device(|dev| {
                dev.get_loudness_monitor_mut()
                    .and_then(|mon| mon.end_segment(seg_id))
            })
            .flatten()
    }

    /// Update linear post-dynamics user gain compensated out of `seg_id`.
    pub fn set_segment_user_gain(&self, seg_id: FLoudnessSegmentId, linear_gain: f32) {
        self.engine_subsystem.get_mutable_mixer_device(|dev| {
            if let Some(mon) = dev.get_loudness_monitor_mut() {
                mon.set_segment_user_gain(seg_id, linear_gain);
            }
        });
    }

    /// Measure `submix_id` instead of final device output, or `None` for final output.
    pub fn set_measured_submix(&mut self, submix_id: Option<u32>) {
        self.measured_submix_id = submix_id;
        let registered = self.registered_submix_id;
        let reg_mon = self.registered_submix_monitor_id;
        if let Some(Some(mon_id)) = self.engine_subsystem.get_mutable_mixer_device(|dev| {
            let monitor = dev.get_or_create_loudness_monitor()?;
            apply_submix_state(monitor, submix_id, registered, reg_mon);
            Some(monitor.get_instance_id())
        }) {
            self.registered_submix_id = submix_id;
            self.registered_submix_monitor_id = mon_id;
        }
    }

    /// Return whether a submix tap is currently measured instead of final device output.
    pub fn is_measuring_submix(&self) -> bool {
        self.engine_subsystem
            .get_mixer_device(|dev| {
                dev.get_loudness_monitor()
                    .is_some_and(FLoudnessMonitor::is_measuring_submix_tap)
            })
            .unwrap_or(false)
    }

    /// Subscribe to live 100ms block loudness readings, creating the monitor on first use.
    pub fn add_live_reading_listener(
        &mut self,
        cb: impl FnMut(&FLoudnessLiveReading) + Send + 'static,
    ) -> u64 {
        let measured = self.measured_submix_id;
        let registered = self.registered_submix_id;
        let reg_mon = self.registered_submix_monitor_id;
        let Some(Some((handle, mon_id))) = self.engine_subsystem.get_mutable_mixer_device(|dev| {
            let monitor = dev.get_or_create_loudness_monitor()?;
            apply_submix_state(monitor, measured, registered, reg_mon);
            let mon_id = monitor.get_instance_id();
            Some((monitor.add_live_reading_listener(cb), mon_id))
        }) else {
            return 0;
        };
        self.registered_submix_id = measured;
        self.registered_submix_monitor_id = mon_id;
        handle
    }

    /// Unsubscribe a live reading listener by handle.
    pub fn remove_live_reading_listener(&self, handle: u64) {
        self.engine_subsystem.get_mutable_mixer_device(|dev| {
            if let Some(mon) = dev.get_loudness_monitor_mut() {
                mon.remove_live_reading_listener(handle);
            }
        });
    }

    /// Return most recent uncompensated live reading from the device monitor.
    pub fn get_live_reading(&self) -> Option<FLoudnessLiveReading> {
        self.engine_subsystem
            .get_mixer_device(|dev| {
                dev.get_loudness_monitor()
                    .and_then(FLoudnessMonitor::get_live_reading)
            })
            .flatten()
    }
}

fn apply_submix_state(
    monitor: &mut FLoudnessMonitor,
    measured_submix_id: Option<u32>,
    _registered_submix_id: Option<u32>,
    _registered_monitor_id: u32,
) {
    monitor.set_measured_submix_tap(measured_submix_id);
}

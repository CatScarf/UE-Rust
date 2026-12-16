/// Capture parameters matching `FNiagaraSimCacheCaptureParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSimCacheCaptureParameters {
    pub num_frames: i32,
    pub capture_rate: i32,
    pub capture_all_frames_immediately: bool,
    pub immediate_capture_delta_time: f32,
}

impl Default for FNiagaraSimCacheCaptureParameters {
    /// Construct single-frame default capture parameters.
    fn default() -> Self {
        Self {
            num_frames: 1,
            capture_rate: 1,
            capture_all_frames_immediately: false,
            immediate_capture_delta_time: 1.0 / 60.0,
        }
    }
}

/// Async Blueprint action driving multi-frame sim-cache capture (`UAsyncNiagaraCaptureSimCache`).
#[derive(Clone, Debug)]
pub struct UAsyncNiagaraCaptureSimCache {
    pub sim_cache_id: u64,
    pub component_id: Option<u64>,
    pub capture_parameters: FNiagaraSimCacheCaptureParameters,
    pub is_running: bool,
    pub completed: bool,
    pub capture_succeeded: bool,
}

impl UAsyncNiagaraCaptureSimCache {
    /// Configure multi-frame capture clamping `num_frames` and `capture_rate` >= 1 (`CaptureNiagaraSimCacheMultiFrame`).
    pub fn capture_multi_frame(
        sim_cache_id: u64,
        component_id: Option<u64>,
        num_frames: i32,
        capture_rate: i32,
        advance_simulation: bool,
        advance_delta_time: f32,
    ) -> Self {
        Self {
            sim_cache_id,
            component_id,
            capture_parameters: FNiagaraSimCacheCaptureParameters {
                num_frames: num_frames.max(1),
                capture_rate: capture_rate.max(1),
                capture_all_frames_immediately: advance_simulation,
                immediate_capture_delta_time: advance_delta_time,
            },
            is_running: false,
            completed: false,
            capture_succeeded: false,
        }
    }

    /// Configure capture-until-complete (`num_frames = 0`) matching `CaptureNiagaraSimCacheUntilComplete`.
    pub fn capture_until_complete(
        sim_cache_id: u64,
        component_id: Option<u64>,
        capture_rate: i32,
        advance_simulation: bool,
        advance_delta_time: f32,
    ) -> Self {
        Self {
            sim_cache_id,
            component_id,
            capture_parameters: FNiagaraSimCacheCaptureParameters {
                num_frames: 0,
                capture_rate: capture_rate.max(1),
                capture_all_frames_immediately: advance_simulation,
                immediate_capture_delta_time: advance_delta_time,
            },
            is_running: false,
            completed: false,
            capture_succeeded: false,
        }
    }

    /// Begin capture matching `UAsyncNiagaraCaptureSimCache::Activate`.
    pub fn activate(&mut self) {
        self.is_running = true;
        self.completed = false;
    }

    /// Finish capture early when cancelled matching `Cancel` -> `SetReadyToDestroy`.
    pub fn cancel(&mut self, cache_valid: bool) {
        if self.is_running {
            self.capture_finished(cache_valid);
        }
    }

    /// Complete capture and broadcast success matching `CaptureFinished` & `SetReadyToDestroy`.
    pub fn capture_finished(&mut self, cache_valid: bool) {
        if self.is_running {
            self.is_running = false;
            self.completed = true;
            self.capture_succeeded = cache_valid;
            self.component_id = None;
        }
    }
}

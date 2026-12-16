/// Capture configuration matching UE `FNiagaraSimCacheCaptureParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSimCacheCaptureParameters {
    pub append_to_sim_cache: bool,
    pub capture_fixed_number_of_frames: bool,
    pub num_frames: u32,
    pub capture_rate: u32,
    pub use_timeout: bool,
    pub timeout_frame_count: u32,
    pub capture_all_frames_immediately: bool,
    pub immediate_capture_delta_time: f32,
}

impl Default for FNiagaraSimCacheCaptureParameters {
    /// Construct default capture parameters matching UE `FNiagaraSimCacheCaptureParameters`.
    fn default() -> Self {
        Self {
            append_to_sim_cache: false,
            capture_fixed_number_of_frames: true,
            num_frames: 1,
            capture_rate: 1,
            use_timeout: true,
            timeout_frame_count: 10,
            capture_all_frames_immediately: false,
            immediate_capture_delta_time: 1.0 / 60.0,
        }
    }
}

impl FNiagaraSimCacheCaptureParameters {
    /// Clamp invalid zero rates/deltas matching `FNiagaraSimCacheCaptureParameters::Sanitize`.
    pub fn sanitize(&mut self) {
        if self.capture_rate == 0 {
            self.capture_rate = 1;
        }
        if self.num_frames == 0 {
            self.num_frames = 1;
        }
        if self.immediate_capture_delta_time <= 0.0 {
            self.immediate_capture_delta_time = 1.0 / 60.0;
        }
    }
}

/// Target capture sink interface modeling `UNiagaraSimCache` + `UNiagaraComponent` pair.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSimCacheCaptureSession {
    pub component_active: bool,
    pub has_world: bool,
    pub cache_valid: bool,
    pub begin_write_calls: u32,
    pub begin_append_calls: u32,
    pub end_write_calls: u32,
    pub advance_calls: u32,
    pub total_advanced_time: f32,
    pub written_frames: u32,
    pub fail_next_write_count: u32,
}

impl FNiagaraSimCacheCaptureSession {
    /// Advance simulated component by one step.
    pub fn advance_simulation(&mut self, delta_time: f32) {
        self.advance_calls += 1;
        self.total_advanced_time += delta_time;
    }

    /// Write a single frame, honoring simulated transient write failures.
    pub fn write_frame(&mut self) -> bool {
        if self.fail_next_write_count > 0 {
            self.fail_next_write_count -= 1;
            return false;
        }
        if !self.cache_valid {
            return false;
        }
        self.written_frames += 1;
        true
    }
}

/// SimCache frame recorder state machine matching UE `FNiagaraSimCacheCapture`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSimCacheCapture {
    pub capture_parameters: FNiagaraSimCacheCaptureParameters,
    pub capture_frame_counter: u32,
    pub timeout_counter: u32,
    pub ticker_active: bool,
    pub capture_complete_broadcasts: u32,
    pub active_capture: bool,
}

impl FNiagaraSimCacheCapture {
    /// Finish capture, remove ticker, call `EndWrite`, and broadcast completion (`FinishCapture`).
    pub fn finish_capture(&mut self, session: Option<&mut FNiagaraSimCacheCaptureSession>) {
        self.ticker_active = false;
        if let Some(s) = session {
            s.end_write_calls += 1;
        }
        self.active_capture = false;
        self.capture_complete_broadcasts += 1;
    }

    /// Start immediate or ticker-monitored capture matching `CaptureNiagaraSimCache`.
    pub fn capture_niagara_sim_cache(
        &mut self,
        session: Option<&mut FNiagaraSimCacheCaptureSession>,
        mut params: FNiagaraSimCacheCaptureParameters,
    ) {
        params.sanitize();
        self.capture_parameters = params;
        self.capture_frame_counter = 0;
        self.timeout_counter = 0;

        let Some(s) = session else {
            self.finish_capture(None);
            return;
        };

        self.active_capture = true;
        if self.capture_parameters.append_to_sim_cache {
            s.begin_append_calls += 1;
        } else {
            s.begin_write_calls += 1;
        }

        if self.capture_parameters.capture_all_frames_immediately {
            let max_guard = 10_000u32;
            let mut steps = 0u32;
            while self.active_capture && steps < max_guard {
                s.advance_simulation(self.capture_parameters.immediate_capture_delta_time);
                self.on_frame_tick(s);
                steps += 1;
            }
        } else if s.has_world {
            self.ticker_active = true;
        } else {
            self.finish_capture(Some(s));
        }
    }

    /// Capture a single frame synchronously matching `CaptureCurrentFrameImmediate`.
    pub fn capture_current_frame_immediate(
        session: Option<&mut FNiagaraSimCacheCaptureSession>,
        advance_simulation: bool,
        advance_delta_time: f32,
    ) -> bool {
        let Some(s) = session else {
            return false;
        };
        if advance_simulation {
            s.advance_simulation(advance_delta_time);
        }
        s.begin_write_calls += 1;
        let _ = s.write_frame();
        s.end_write_calls += 1;
        s.cache_valid
    }

    /// Advance one tick of capture state matching `FNiagaraSimCacheCapture::OnFrameTick`.
    pub fn on_frame_tick(&mut self, session: &mut FNiagaraSimCacheCaptureSession) -> bool {
        if !self.active_capture || !session.component_active {
            self.finish_capture(Some(session));
            return true;
        }

        if self
            .capture_frame_counter
            .is_multiple_of(self.capture_parameters.capture_rate)
            && !session.write_frame()
        {
            if !session.cache_valid {
                self.finish_capture(Some(session));
                return true;
            }
            if self.capture_parameters.use_timeout {
                let prev = self.timeout_counter;
                self.timeout_counter += 1;
                if prev > self.capture_parameters.timeout_frame_count {
                    self.finish_capture(Some(session));
                }
            }
            return true;
        }

        self.timeout_counter = 0;
        self.capture_frame_counter += 1;

        let target_limit = self
            .capture_parameters
            .capture_rate
            .saturating_mul(self.capture_parameters.num_frames.saturating_sub(1));
        if self.capture_parameters.capture_fixed_number_of_frames
            && self.capture_frame_counter > target_limit
        {
            self.finish_capture(Some(session));
            return true;
        }
        true
    }
}

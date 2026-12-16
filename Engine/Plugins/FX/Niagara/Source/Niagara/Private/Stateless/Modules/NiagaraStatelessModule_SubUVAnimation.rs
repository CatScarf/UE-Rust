/// Sub-UV playback mode matching UE `ENSMSubUVAnimation_Mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ENSMSubUVAnimationMode {
    #[default]
    DirectSet = 0,
    InfiniteLoop = 1,
    Linear = 2,
    Random = 3,
}

/// Shader parameters packed by `UNiagaraStatelessModule_SubUVAnimation::SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSubUVAnimationShaderParams {
    pub mode: i32,
    pub num_frames: f32,
    pub initial_frame_scale: f32,
    pub initial_frame_bias: f32,
    pub initial_frame_rate_change: f32,
    pub anim_frame_start: f32,
    pub anim_frame_range: f32,
    pub rate_scale: f32,
}

/// Stateless Sub-UV animation module matching UE `UNiagaraStatelessModule_SubUVAnimation`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleSubUVAnimation {
    pub enabled: bool,
    pub num_frames: i32,
    pub animation_mode: ENSMSubUVAnimationMode,
    pub frame_index_min: i32,
    pub frame_index_max: i32,
    pub start_frame_range_override: Option<i32>,
    pub end_frame_range_override: Option<i32>,
    pub loops_per_second: f32,
    pub random_change_interval: f32,
}

impl Default for UNiagaraStatelessModuleSubUVAnimation {
    /// Construct a default linear Sub-UV animation module with 16 frames.
    fn default() -> Self {
        Self {
            enabled: true,
            num_frames: 16,
            animation_mode: ENSMSubUVAnimationMode::Linear,
            frame_index_min: 0,
            frame_index_max: 0,
            start_frame_range_override: None,
            end_frame_range_override: None,
            loops_per_second: 1.0,
            random_change_interval: 0.0,
        }
    }
}

impl UNiagaraStatelessModuleSubUVAnimation {
    /// Build shader parameters matching `BuildEmitterData` + `SetShaderParameters`.
    pub fn build_shader_parameters(&self) -> FSubUVAnimationShaderParams {
        if !self.enabled || self.num_frames <= 1 {
            return FSubUVAnimationShaderParams::default();
        }
        let max_idx = self.num_frames - 1;
        let frame_start = self
            .start_frame_range_override
            .map_or(0, |v| v.clamp(0, max_idx));
        let frame_end = self
            .end_frame_range_override
            .map_or(max_idx, |v| v.clamp(0, max_idx));
        let f_num_frames = self.num_frames as f32;

        let mut initial_min = 0i32;
        let mut initial_max = 0i32;
        let mut initial_rate_change = 0.0f32;
        let mut anim_start = 0i32;
        let mut anim_range = 0i32;
        let mut rate_scale = 0.0f32;

        match self.animation_mode {
            ENSMSubUVAnimationMode::DirectSet => {
                initial_min = self.frame_index_min;
                // Add 1 so flooring [0, 1) * scale + bias can reach frame_index_max.
                initial_max = self.frame_index_max + 1;
            }
            ENSMSubUVAnimationMode::InfiniteLoop => {
                anim_start = frame_start;
                anim_range = frame_end - frame_start;
                rate_scale = self.loops_per_second;
            }
            ENSMSubUVAnimationMode::Linear => {
                anim_start = frame_start;
                anim_range = frame_end - frame_start;
                rate_scale = 1.0;
            }
            ENSMSubUVAnimationMode::Random => {
                initial_min = frame_start;
                initial_max = frame_end + 1;
                initial_rate_change = if self.random_change_interval > 0.0 {
                    1.0 / self.random_change_interval
                } else {
                    0.0
                };
            }
        }

        FSubUVAnimationShaderParams {
            mode: self.animation_mode as i32,
            num_frames: f_num_frames,
            initial_frame_scale: (initial_max - initial_min) as f32,
            initial_frame_bias: initial_min as f32,
            initial_frame_rate_change: initial_rate_change,
            anim_frame_start: (anim_start as f32) / f_num_frames,
            anim_frame_range: (anim_range as f32) / f_num_frames,
            rate_scale,
        }
    }

    /// Compute `SubImageIndex` per particle matching `NSMSubUVAnimationPrivate::ParticleSimulate`.
    pub fn simulate_particles<R>(
        &self,
        ages: &[f32],
        normalized_ages: &[f32],
        mut rand_for_seed: R,
    ) -> Vec<f32>
    where
        R: FnMut(usize, u32) -> f32,
    {
        let params = self.build_shader_parameters();
        let count = ages.len().min(normalized_ages.len());
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let age = ages[i];
            let norm_age = normalized_ages[i];
            let seed_offset = (age * params.initial_frame_rate_change).max(0.0) as u32;
            let mut sub_image = (rand_for_seed(i, seed_offset) * params.initial_frame_scale)
                .floor()
                + params.initial_frame_bias;

            if params.mode == ENSMSubUVAnimationMode::InfiniteLoop as i32 {
                let interp = age * params.rate_scale;
                let t = params.anim_frame_start + interp * params.anim_frame_range;
                sub_image = (t - t.floor()) * params.num_frames;
            } else if params.mode == ENSMSubUVAnimationMode::Linear as i32 {
                let interp = norm_age * params.rate_scale;
                let t =
                    (params.anim_frame_start + interp * params.anim_frame_range).clamp(0.0, 1.0);
                sub_image = t * params.num_frames;
            }
            out.push(sub_image);
        }
        out
    }
}

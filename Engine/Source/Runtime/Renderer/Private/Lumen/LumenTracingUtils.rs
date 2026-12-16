use render_core::FShaderParameters;

/// Per-view sky controls shared by card queries, screen probes and reflection hits.
pub(super) struct FLumenCardTracingParameters {
    bias: f32,
    leaking_color: [f32; 3],
    inv_full_distance: f32,
    roughness: f32,
    average_albedo: f32,
}

impl FLumenCardTracingParameters {
    /// Resolve the blended volume against the same distance bound as the trace.
    pub(super) fn new(
        view: &ue_engine::FSceneView,
        tracing: ue_engine::scalability::FLumenTracingSettings,
    ) -> Self {
        let settings = &view.post_process;
        let [bias, roughness, average_albedo] = tracing.skylight();
        let strength = settings.lumen_skylight_leaking.max(0.);
        let distance = settings
            .lumen_full_skylight_leaking_distance
            .max(0.1)
            .min(settings.lumen_max_trace_distance.clamp(0.01, 1048576.));
        Self {
            bias,
            leaking_color: std::array::from_fn(|i| {
                strength * settings.lumen_skylight_leaking_tint[i]
            }),
            inv_full_distance: distance.recip(),
            roughness,
            average_albedo,
        }
    }

    /// Elide the optional lighting rows when no channel requests leaking.
    pub(super) fn row_count(&self) -> usize {
        2 * usize::from(self.leaking_color.iter().any(|&v| v > 0.))
    }

    /// Store the optional record address separately from the sky footprint bias.
    pub(super) fn bind(&self, capture: &mut [f32; 9], offset: usize) -> Result<(), String> {
        if self.row_count() > 0 {
            if !(1..=1 << 24).contains(&offset) {
                return Err(format!(
                    "Sky tracing row {offset} exceeds the scene address range"
                ));
            }
            capture[7] = offset as f32;
        }
        capture[8] = self.bias;
        Ok(())
    }

    /// Pack the directional sky sample and reflected diffuse response together.
    pub(super) fn upload(&self, data: &mut FShaderParameters) {
        if self.row_count() > 0 {
            data.push(self.leaking_color, self.inv_full_distance);
            data.push([self.roughness, self.average_albedo, 0.], 0.);
        }
    }
}

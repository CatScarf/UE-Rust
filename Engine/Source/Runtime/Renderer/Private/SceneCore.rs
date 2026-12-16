use ue_engine::height_fog::UExponentialHeightFogComponent;
#[derive(Debug, Clone, Copy)]
pub struct FExponentialHeightFogSceneInfo {
    pub fog_data: [FHeightFogLayer; 2],
    pub start_distance: f32,
    pub end_distance: f32,
    pub fog_cutoff_distance: f32,
    pub fog_max_opacity: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct FHeightFogLayer {
    pub height: f32,
    pub density: f32,
    pub height_falloff: f32,
}

impl FHeightFogLayer {
    /// Convert artist units before evaluating the exponential distribution.
    fn new(height: f32, density: f32, falloff: f32) -> Self {
        Self {
            height,
            density: density / 1000.,
            height_falloff: falloff / 1000.,
        }
    }

    /// Collapse the altitude-dependent factor with the renderer's finite exponent range.
    pub fn origin_factor(self, height: f32) -> f32 {
        let power = (-self.height_falloff * (height - self.height)).clamp(-125., 126.);
        self.density * 2.0f32.powf(power)
    }
}

impl FExponentialHeightFogSceneInfo {
    /// Build both absolute layer heights from the component transform.
    pub fn new(component: &UExponentialHeightFogComponent, height: f32) -> Self {
        let second = component.second_fog_data;
        Self {
            fog_data: [
                FHeightFogLayer::new(height, component.density, component.falloff),
                FHeightFogLayer::new(
                    height + second.fog_height_offset,
                    second.fog_density,
                    second.fog_height_falloff,
                ),
            ],
            start_distance: component.start,
            end_distance: component.end,
            fog_cutoff_distance: component.cutoff,
            fog_max_opacity: component.opacity,
        }
    }

    /// Bound the observer relative to the lowest active layer for perspective views.
    pub fn max_observer_height(&self) -> f32 {
        self.fog_data
            .iter()
            .filter(|layer| layer.density > 0.)
            .map(|layer| layer.height + 65536.)
            .fold(f32::MAX, f32::min)
    }
}

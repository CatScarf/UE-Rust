use crate::sky_atmosphere::FSkyAtmosphereSceneProxy;
use render_core::FShaderParameters;
use ue_engine::{
    directional_light::UDirectionalLightComponent, height_fog::UExponentialHeightFogComponent,
};

use crate::scene_core::FExponentialHeightFogSceneInfo;
pub(super) struct FFogView<'a> {
    pub component: &'a UExponentialHeightFogComponent,
    pub height: f32,
    pub camera_height: f32,
    pub capture_height: Option<f32>,
    pub atmosphere: Option<&'a FSkyAtmosphereSceneProxy<'a>>,
    pub fallback: Option<&'a UDirectionalLightComponent>,
    pub secondary: Option<&'a UDirectionalLightComponent>,
    pub ambient: [f32; 3],
    pub light_factors: usize,
    pub tracing: ue_engine::scalability::FLumenTracingSettings,
}

#[derive(Clone, Copy, Debug)]
pub struct FFogUniformParameters {
    pub exponential_fog_parameters: [f32; 4],
    pub exponential_fog_parameters2: [f32; 4],
    pub exponential_fog_parameters3: [f32; 4],
    pub exponential_fog_color_parameter: [f32; 4],
    pub end_distance: f32,
    pub end_distance_sqr: f32,
}

impl FFogUniformParameters {
    /// Collapse both exponential terms at the bounded observer altitude.
    pub fn init_fog_constants(
        info: &FExponentialHeightFogSceneInfo,
        camera_height: f32,
        color: [f32; 3],
    ) -> Self {
        let [first, second] = info.fog_data;
        let max_height = info.max_observer_height();
        let observer = camera_height.min(max_height);
        let cutoff = if info.fog_cutoff_distance > 0. {
            info.fog_cutoff_distance
        } else {
            f32::MAX
        };
        Self {
            exponential_fog_parameters: [
                first.origin_factor(observer),
                first.height_falloff,
                max_height,
                info.start_distance,
            ],
            exponential_fog_parameters2: [
                second.origin_factor(observer),
                second.height_falloff,
                second.density,
                second.height,
            ],
            exponential_fog_parameters3: [first.density, first.height, 0., cutoff],
            exponential_fog_color_parameter: [
                color[0],
                color[1],
                color[2],
                1. - info.fog_max_opacity,
            ],
            end_distance: info.end_distance,
            end_distance_sqr: if info.end_distance > 0. {
                info.end_distance * info.end_distance
            } else {
                f32::MAX
            },
        }
    }
}

impl FFogView<'_> {
    pub const ROWS: usize = 8;

    /// Select the primary atmosphere light before falling back to the scene sun.
    fn sun(&self) -> Option<&UDirectionalLightComponent> {
        self.atmosphere.map(|p| p.sun).or(self.fallback)
    }

    /// Evaluate the component's directional tint against the primary source luminance.
    fn directional_tint(&self) -> [f32; 3] {
        let Some(sun) = self.sun() else {
            return [0.; 3];
        };
        let [r, g, b] = sun.irradiance();
        let luminance = r * 0.3 + g * 0.59 + b * 0.11;
        self.component
            .directional_inscattering_luminance
            .map(|c| c * luminance)
    }

    /// Fold ground transmittance into each atmosphere light before phase normalization.
    fn atmosphere_inscattering(&self, light: Option<&UDirectionalLightComponent>) -> [f32; 3] {
        let tint = self.directional_tint();
        let (Some(proxy), Some(light)) = (self.atmosphere, light) else {
            return tint;
        };
        let scale = proxy.sky.height_fog_contribution * (1. / (4. * std::f32::consts::PI));
        let transmission = proxy.prepare_sun_light_proxy(light);
        let energy = light.irradiance();
        std::array::from_fn(|i| tint[i] + energy[i] * transmission[i] * scale)
    }

    /// Keep visibility decisions independent for raster, hit lighting and sky capture.
    fn visibility(&self) -> u32 {
        let component = self.component;
        u32::from(component.render_in_main_pass)
            | (u32::from(component.visible_in_reflections && self.tracing.height_fog) << 1)
            | (u32::from(
                component.visible_in_real_time_sky_captures && self.capture_height.is_some(),
            ) << 2)
            | (u32::from(component.visible_in_reflection_captures) << 3)
            | (u32::from(self.tracing.sample_height_fog_on_gi()) << 4)
    }

    /// Pack the GPU parameters before the optional spherical harmonic coefficients.
    pub fn upload(&self, data: &mut FShaderParameters) {
        let layer = self.component;
        let info = FExponentialHeightFogSceneInfo::new(layer, self.height);
        let color =
            std::array::from_fn(|c| layer.luminance[c] + layer.ambient[c] * self.ambient[c]);
        let fog = FFogUniformParameters::init_fog_constants(&info, self.camera_height, color);
        let [density, falloff, maximum, start] = fog.exponential_fog_parameters;
        let [second, falloff2, density2, height2] = fog.exponential_fog_parameters2;
        let [base, height, _, cutoff] = fog.exponential_fog_parameters3;
        data.push([density, falloff, start], layer.opacity);
        data.push(color, cutoff);
        data.push(
            [
                fog.end_distance,
                self.light_factors as f32,
                self.capture_height.unwrap_or_default(),
            ],
            maximum,
        );
        data.push([second, falloff2, density2], height2);
        data.push(
            [base, height, self.visibility() as f32],
            fog.end_distance_sqr,
        );
        let sun = self.sun();
        let start = sun.map_or(-1., |_| {
            layer.directional_inscattering_start_distance.max(0.)
        });
        data.push(sun.map_or([0.; 3], |s| s.direction), start);
        data.push(
            self.atmosphere_inscattering(sun),
            layer
                .directional_inscattering_exponent
                .clamp(0.000001, 1000.),
        );
        let secondary = self.secondary.filter(|_| self.atmosphere.is_some());
        data.push(
            self.atmosphere_inscattering(secondary),
            f32::from(secondary.is_some()),
        );
    }
}

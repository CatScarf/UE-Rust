use ue_core::transform::FTransform;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRectLightSettings {
    pub source_width: f32,
    pub source_height: f32,
    pub barn_door_angle: f32,
    pub barn_door_length: f32,
    pub light_function_cone_angle: f32,
    pub legacy_doubling: bool,
    pub broken_ev_math: bool,
}

impl Default for FRectLightSettings {
    /// Initialize Unreal's rectangular area emitter defaults before applying serialized overrides.
    fn default() -> Self {
        Self {
            source_width: 64.,
            source_height: 64.,
            barn_door_angle: 88.,
            barn_door_length: 20.,
            light_function_cone_angle: 0.,
            legacy_doubling: false,
            broken_ev_math: false,
        }
    }
}

impl FRectLightSettings {
    /// Clamp source width to the minimum emitter extent allowed by the scene proxy.
    pub fn clamped_width(self) -> f32 {
        self.source_width.max(1.)
    }

    /// Clamp source height to the minimum emitter extent allowed by the scene proxy.
    pub fn clamped_height(self) -> f32 {
        self.source_height.max(1.)
    }

    /// Compute the cosine of the clamped barn door flare angle for shader occlusion.
    pub fn barn_door_cos_angle(self) -> f32 {
        self.barn_door_angle.clamp(0., 88.).to_radians().cos()
    }

    /// Clamp the effective barn door depth to match the hardware light proxy.
    pub fn effective_barn_door_length(self) -> f32 {
        self.barn_door_length.max(0.1)
    }

    /// Draw the rectangular emitter quad and attenuation envelope in unscaled light space.
    pub fn wire(
        self,
        pose: FTransform,
        attenuation_radius: f32,
        mut emit: impl FnMut([f32; 3], [f32; 3], u32),
    ) {
        let radius = f64::from(attenuation_radius);
        if radius > 0. {
            crate::primitive_drawing::wire_sphere_auto_sides(pose, radius, |a, b| {
                emit(a, b, 0xc8ffff)
            });
        }
        let hw = f64::from(0.5 * self.clamped_width());
        let hh = f64::from(0.5 * self.clamped_height());
        let corner = |y: f64, z: f64| {
            let p = pose.position([0., y, z]);
            [p[0] as f32, p[1] as f32, p[2] as f32]
        };
        let corners = [
            corner(-hw, -hh),
            corner(hw, -hh),
            corner(hw, hh),
            corner(-hw, hh),
        ];
        for i in 0..4 {
            emit(corners[i], corners[(i + 1) % 4], 0xe7ef00);
        }
    }
}

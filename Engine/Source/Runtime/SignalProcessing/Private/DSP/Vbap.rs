/// Speaker description for discrete panning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSpeaker {
    pub azimuth_degrees: f32,
    pub elevation_degrees: f32,
    pub channel_id: u32,
    pub channel_index: i32,
}

/// Source direction and mirroring options.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FInputParams {
    pub azimuth_degrees: f32,
    pub elevation_degrees: f32,
    pub b_allow_azimuth_mirroring: bool,
}

/// One speaker gain result.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FPanResult {
    pub channel_id: u32,
    pub channel_index: i32,
    pub gain: f32,
}

/// Output gains for a panning query.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FOutputParams {
    pub results: Vec<FPanResult>,
}

impl FOutputParams {
    /// Clear all previous gain results.
    pub fn reset(&mut self) {
        self.results.clear();
    }
}

/// Generic discrete-panner interface.
pub trait IDiscretePanner {
    /// Compute speaker gains for the requested direction.
    fn compute_gains(&self, in_params: &FInputParams, out_results: &mut FOutputParams) -> bool;
}

/// Convert listener-relative azimuth/elevation degrees into a unit vector.
pub fn spherical_to_unit_cartesian(in_azimuth: f32, in_elevation: f32) -> [f32; 3] {
    let azimuth_rads = (in_azimuth - 90.0).to_radians();
    let elevation_rads = (90.0 - in_elevation).to_radians();
    [
        elevation_rads.sin() * azimuth_rads.cos(),
        elevation_rads.sin() * azimuth_rads.sin(),
        elevation_rads.cos(),
    ]
}

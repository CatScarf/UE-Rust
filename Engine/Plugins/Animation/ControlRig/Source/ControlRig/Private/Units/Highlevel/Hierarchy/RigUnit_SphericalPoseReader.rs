use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library as math_lib;
use std::f32::consts::FRAC_1_PI;

/// Quadrant scale factors for a spherical region cone matching UE 6 FRegionScaleFactors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRegionScaleFactors {
    pub positive_width: f32,
    pub negative_width: f32,
    pub positive_height: f32,
    pub negative_height: f32,
}

impl Default for FRegionScaleFactors {
    /// Initialize all four quadrant scale factors to `1.0`.
    fn default() -> Self {
        Self {
            positive_width: 1.0,
            negative_width: 1.0,
            positive_height: 1.0,
            negative_height: 1.0,
        }
    }
}

/// Spherical angular cone region with quadrant scaling matching UE 6 FSphericalRegion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FSphericalRegion {
    pub region_angle_radians: f32,
    pub scale_factors: FRegionScaleFactors,
}

impl Default for FSphericalRegion {
    /// Initialize with `0.1` rad angle and unit quadrant scales.
    fn default() -> Self {
        Self {
            region_angle_radians: 0.1,
            scale_factors: FRegionScaleFactors::default(),
        }
    }
}

impl FSphericalRegion {
    /// Compute the 2D stereographic ellipse semi-axes matching UE 6 GetEllipseWidthAndHeight.
    pub fn ellipse_width_and_height(&self, point_x: f32, point_y: f32) -> (f32, f32) {
        let w = (if point_x > 0.0 {
            self.scale_factors.positive_width
        } else {
            self.scale_factors.negative_width
        }) * self.region_angle_radians
            * FRAC_1_PI;
        let h = (if point_y > 0.0 {
            self.scale_factors.positive_height
        } else {
            self.scale_factors.negative_height
        }) * self.region_angle_radians
            * FRAC_1_PI;
        (w, h)
    }
}

/// Outputs a `[0, 1]` scalar activation based on a bone's spherical orientation matching UE 6 FRigUnit_SphericalPoseReader.
#[derive(Debug, Clone)]
pub struct FRigUnitSphericalPoseReader {
    pub output_param: f32,
    pub driver_item: FRigElementKey,
    pub driver_axis: [f64; 3],
    pub rotation_offset: [f64; 3],
    pub active_region_size: f32,
    pub active_region_scale_factors: FRegionScaleFactors,
    pub falloff_size: f32,
    pub falloff_region_scale_factors: FRegionScaleFactors,
    pub flip_width_scaling: bool,
    pub flip_height_scaling: bool,
    pub optional_parent_item: FRigElementKey,
}

impl Default for FRigUnitSphericalPoseReader {
    /// Initialize with `+X` driver axis, `0.1` active region, and `0.2` falloff size.
    fn default() -> Self {
        Self {
            output_param: 0.0,
            driver_item: FRigElementKey::default(),
            driver_axis: [1.0, 0.0, 0.0],
            rotation_offset: [0.0; 3],
            active_region_size: 0.1,
            active_region_scale_factors: FRegionScaleFactors::default(),
            falloff_size: 0.2,
            falloff_region_scale_factors: FRegionScaleFactors::default(),
            flip_width_scaling: false,
            flip_height_scaling: false,
            optional_parent_item: FRigElementKey::default(),
        }
    }
}

impl FRigUnit for FRigUnitSphericalPoseReader {
    /// Evaluate angular falloff between inner active cone and outer falloff cone.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let Some(idx) = context.hierarchy.index_of(&self.driver_item) else {
            self.output_param = 0.0;
            return;
        };
        let xf = context
            .hierarchy
            .get_transform(idx, ERigTransformType::CurrentLocal);
        let dir =
            math_lib::vec3_safe_normal(math_lib::quat_rotate_vector(xf.rotation, self.driver_axis));
        let ref_dir = math_lib::vec3_safe_normal(self.driver_axis);
        let angle = math_lib::vec3_dot(dir, ref_dir).clamp(-1.0, 1.0).acos() as f32;
        let inner = self.active_region_size.clamp(0.0, 1.0) * std::f32::consts::PI;
        let outer = (inner + self.falloff_size.clamp(0.0, 1.0) * std::f32::consts::PI)
            .min(std::f32::consts::PI);
        if angle <= inner {
            self.output_param = 1.0;
        } else if angle >= outer || (outer - inner).abs() <= 1.0e-6 {
            self.output_param = 0.0;
        } else {
            let t = (angle - inner) / (outer - inner);
            self.output_param = (1.0 - t).clamp(0.0, 1.0);
        }
    }
}

use crate::rig_vm_function_math_quaternion::{
    FRigVMRotator, quat_from_euler_order, quat_to_rotator,
};
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_math_library as math_lib;
use crate::rig_vm_math_library::{
    ERigVMAxis, ERigVMClampSpatialMode, ERigVMEulerRotationOrder, FRigVMMathLibrary,
    FRigVMMirrorSettings,
};
use ue_core::transform::{FQuat, FTransform};

/// Transform accumulation space matching UE 6 ERigVMTransformSpace.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMTransformSpace {
    #[default]
    LocalSpace,
    GlobalSpace,
}

/// Euler transform triple matching UE 6 FEulerTransform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMEulerTransform {
    pub location: [f64; 3],
    pub rotation: FRigVMRotator,
    pub scale: [f64; 3],
}

impl Default for FRigVMEulerTransform {
    /// Construct an identity Euler transform.
    fn default() -> Self {
        Self {
            location: [0.0; 3],
            rotation: FRigVMRotator::default(),
            scale: [1.0; 3],
        }
    }
}

impl FRigVMEulerTransform {
    /// Convert to FTransform matching FEulerTransform::ToFTransform.
    pub fn to_transform(&self) -> FTransform {
        FTransform {
            translation: self.location,
            rotation: self.rotation.to_quat(),
            scale: self.scale,
        }
    }

    /// Construct from FTransform matching FEulerTransform::FromFTransform.
    pub fn from_transform(xform: &FTransform) -> Self {
        Self {
            location: xform.translation,
            rotation: quat_to_rotator(xform.rotation),
            scale: xform.scale,
        }
    }
}

/// Complete transform math node suite matching UE 6 RigVMFunction_MathTransform.
pub struct FRigVMFunctionMathTransformOps;

impl FRigVMFunctionMathTransformOps {
    /// Construct an FTransform from Translation, Rotation, and Scale.
    pub fn make(translation: [f64; 3], rotation: FQuat, scale: [f64; 3]) -> FTransform {
        FTransform {
            translation,
            rotation,
            scale,
        }
    }

    /// Convert EulerTransform into FTransform.
    pub fn from_euler_transform(euler: &FRigVMEulerTransform) -> FTransform {
        euler.to_transform()
    }

    /// Convert FTransform into EulerTransform.
    pub fn to_euler_transform(value: &FTransform) -> FRigVMEulerTransform {
        FRigVMEulerTransform::from_transform(value)
    }

    /// Extract (Forward, Right, Up) unit axes from Value's rotation.
    pub fn to_vectors(value: &FTransform) -> ([f64; 3], [f64; 3], [f64; 3]) {
        math_lib::quat_axes(math_lib::quat_normalize(value.rotation))
    }

    /// Multiply two transforms after normalizing their rotations.
    pub fn mul(a: &FTransform, b: &FTransform) -> FTransform {
        let mut na = *a;
        na.rotation = math_lib::quat_normalize(na.rotation);
        let mut nb = *b;
        nb.rotation = math_lib::quat_normalize(nb.rotation);
        math_lib::transform_multiply(&na, &nb)
    }

    /// Compute Global.GetRelativeTransform(Parent) with normalized rotation.
    pub fn make_relative(global: &FTransform, parent: &FTransform) -> FTransform {
        let mut ng = *global;
        ng.rotation = math_lib::quat_normalize(ng.rotation);
        let mut np = *parent;
        np.rotation = math_lib::quat_normalize(np.rotation);
        let mut local = math_lib::transform_get_relative(&ng, &np);
        local.rotation = math_lib::quat_normalize(local.rotation);
        local
    }

    /// Compute Local * Parent with normalized rotation.
    pub fn make_absolute(local: &FTransform, parent: &FTransform) -> FTransform {
        let mut global = Self::mul(local, parent);
        global.rotation = math_lib::quat_normalize(global.rotation);
        global
    }

    /// Return the unit label for MathTransformAccumulateArray.
    pub fn accumulate_array_label(target_space: ERigVMTransformSpace) -> &'static str {
        if target_space == ERigVMTransformSpace::GlobalSpace {
            "Make Transform Array Absolute"
        } else {
            "Make Transform Array Relative"
        }
    }

    /// Convert an array of transforms between local and global space using optional ParentIndices.
    pub fn accumulate_array(
        transforms: &mut [FTransform],
        parent_indices: &[i32],
        root: &FTransform,
        target_space: ERigVMTransformSpace,
        log: Option<&mut FRigVMLog>,
    ) {
        if transforms.is_empty() {
            return;
        }
        if !parent_indices.is_empty() && parent_indices.len() != transforms.len() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                    "MathTransformAccumulateArray",
                    0,
                    &format!(
                        "If the indices are specified their num ({}) has to match the transforms ({}).",
                        parent_indices.len(),
                        transforms.len()
                    ),
                );
            }
            return;
        }
        if target_space == ERigVMTransformSpace::LocalSpace {
            for idx in (0..transforms.len()).rev() {
                let parent = if parent_indices.is_empty() {
                    if idx == 0 { *root } else { transforms[idx - 1] }
                } else {
                    let pi = parent_indices[idx];
                    if pi < 0 || pi as usize >= idx {
                        *root
                    } else {
                        transforms[pi as usize]
                    }
                };
                transforms[idx] = math_lib::transform_get_relative(&transforms[idx], &parent);
            }
        } else {
            for idx in 0..transforms.len() {
                let parent = if parent_indices.is_empty() {
                    if idx == 0 { *root } else { transforms[idx - 1] }
                } else {
                    let pi = parent_indices[idx];
                    if pi < 0 || pi as usize >= idx {
                        *root
                    } else {
                        transforms[pi as usize]
                    }
                };
                transforms[idx] = math_lib::transform_multiply(&transforms[idx], &parent);
            }
        }
    }

    /// Compute transform inverse matching FTransform::Inverse().
    pub fn inverse(value: &FTransform) -> FTransform {
        math_lib::transform_get_relative(&FTransform::identity(), value)
    }

    /// Interpolate between A and B at parameter T.
    pub fn lerp(a: &FTransform, b: &FTransform, t: f32) -> FTransform {
        FRigVMMathLibrary::lerp_transform(a, b, t)
    }

    /// Select IfTrue or IfFalse based on Condition.
    pub fn select_bool(condition: bool, if_true: FTransform, if_false: FTransform) -> FTransform {
        if condition { if_true } else { if_false }
    }

    /// Rotate and scale a direction vector without translation matching FTransform::TransformVector.
    pub fn rotate_vector(xform: &FTransform, vector: [f64; 3]) -> [f64; 3] {
        math_lib::quat_rotate_vector(xform.rotation, math_lib::vec3_mul(vector, xform.scale))
    }

    /// Transform a 3D position matching FTransform::TransformPosition.
    pub fn transform_vector(xform: &FTransform, location: [f64; 3]) -> [f64; 3] {
        math_lib::transform_position(xform, location)
    }

    /// Build both FTransform and FEulerTransform from Location, Euler Rotation, Order, and Scale.
    pub fn from_srt(
        location: [f64; 3],
        rotation_euler: [f64; 3],
        order: ERigVMEulerRotationOrder,
        scale: [f64; 3],
    ) -> (FTransform, FRigVMEulerTransform) {
        let xform = FTransform {
            translation: location,
            rotation: quat_from_euler_order(rotation_euler, order),
            scale,
        };
        let euler = FRigVMEulerTransform::from_transform(&xform);
        (xform, euler)
    }

    /// Decompose a slice of transforms into separate Translation, Rotation, and Scale vectors.
    pub fn array_to_srt(transforms: &[FTransform]) -> (Vec<[f64; 3]>, Vec<FQuat>, Vec<[f64; 3]>) {
        let mut translations = Vec::with_capacity(transforms.len());
        let mut rotations = Vec::with_capacity(transforms.len());
        let mut scales = Vec::with_capacity(transforms.len());
        for t in transforms {
            translations.push(t.translation);
            rotations.push(t.rotation);
            scales.push(t.scale);
        }
        (translations, rotations, scales)
    }

    /// Clamp a transform's translation spatially inside Space.
    pub fn clamp_spatially(
        value: &FTransform,
        axis: ERigVMAxis,
        mode: ERigVMClampSpatialMode,
        minimum: f32,
        maximum: f32,
        space: FTransform,
    ) -> FTransform {
        let mut out = *value;
        out.translation = FRigVMMathLibrary::clamp_spatially(
            value.translation,
            axis,
            mode,
            minimum,
            maximum,
            space,
        );
        out
    }

    /// Mirror a transform relative to CentralTransform across MirrorAxis.
    pub fn mirror_transform(
        value: &FTransform,
        mirror_axis: ERigVMAxis,
        axis_to_flip: ERigVMAxis,
        central_transform: &FTransform,
    ) -> FTransform {
        let settings = FRigVMMirrorSettings {
            mirror_axis,
            axis_to_flip,
            search_string: String::new(),
            replace_string: String::new(),
        };
        let local = Self::make_relative(value, central_transform);
        let mirrored = settings.mirror_transform(&local);
        Self::make_absolute(&mirrored, central_transform)
    }
}

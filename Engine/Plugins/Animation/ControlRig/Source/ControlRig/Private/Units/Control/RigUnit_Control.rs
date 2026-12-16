use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Per-axis filter flags for FRigUnit_Control matching UE 6 FTransformFilter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FTransformFilter {
    pub translate_x: bool,
    pub translate_y: bool,
    pub translate_z: bool,
    pub rotate_x: bool,
    pub rotate_y: bool,
    pub rotate_z: bool,
    pub scale_x: bool,
    pub scale_y: bool,
    pub scale_z: bool,
}

impl Default for FTransformFilter {
    /// Enable all translation, rotation, and scale channels by default.
    fn default() -> Self {
        Self {
            translate_x: true,
            translate_y: true,
            translate_z: true,
            rotate_x: true,
            rotate_y: true,
            rotate_z: true,
            scale_x: true,
            scale_y: true,
            scale_z: true,
        }
    }
}

/// Legacy transform control unit combining a filtered local transform with a base transform matching UE 6 FRigUnit_Control.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitControl {
    pub transform: FTransform,
    pub base: FTransform,
    pub init_transform: FTransform,
    pub result: FTransform,
    pub filter: FTransformFilter,
    pub is_initialized: bool,
}

impl Default for FRigUnitControl {
    /// Construct an uninitialized identity control unit.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            base: FTransform::identity(),
            init_transform: FTransform::identity(),
            result: FTransform::identity(),
            filter: FTransformFilter::default(),
            is_initialized: false,
        }
    }
}

impl FRigUnitControl {
    /// Filter `transform` by `filter` channel masks.
    pub fn static_filtered_transform(
        transform: &FTransform,
        filter: &FTransformFilter,
    ) -> FTransform {
        FTransform {
            rotation: transform.rotation,
            translation: [
                if filter.translate_x {
                    transform.translation[0]
                } else {
                    0.0
                },
                if filter.translate_y {
                    transform.translation[1]
                } else {
                    0.0
                },
                if filter.translate_z {
                    transform.translation[2]
                } else {
                    0.0
                },
            ],
            scale: [
                if filter.scale_x {
                    transform.scale[0]
                } else {
                    1.0
                },
                if filter.scale_y {
                    transform.scale[1]
                } else {
                    1.0
                },
                if filter.scale_z {
                    transform.scale[2]
                } else {
                    1.0
                },
            ],
        }
    }

    /// Combine filtered local `transform` with `base` matching UE 6 StaticGetResultantTransform.
    pub fn resultant_transform(&self) -> FTransform {
        let filtered = Self::static_filtered_transform(&self.transform, &self.filter);
        FRigVMFunctionMathTransformOps::mul(&filtered, &self.base)
    }

    /// Update `transform` from a global `resultant` transform relative to `base`.
    pub fn set_resultant_transform(&mut self, resultant: &FTransform) {
        self.transform = FRigVMFunctionMathTransformOps::make_relative(resultant, &self.base);
    }
}

impl FRigUnit for FRigUnitControl {
    /// Initialize from `init_transform` on first run and compute `result = Filter(Transform) * Base`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        if !self.is_initialized {
            self.transform = self.init_transform;
            self.is_initialized = true;
        }
        self.result = self.resultant_transform();
    }
}

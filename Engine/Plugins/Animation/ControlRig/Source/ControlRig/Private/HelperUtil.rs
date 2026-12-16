use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_defines::FRigElementKey;
use ue_core::transform::FTransform;

/// Generate a unique name by appending `_0`, `_1`, ... matching UE 6 UtilityHelpers::CreateUniqueName.
pub fn create_unique_name<F>(base_name: &str, mut is_unique: F) -> String
where
    F: FnMut(&str) -> bool,
{
    if is_unique(base_name) {
        return base_name.to_string();
    }
    let mut index = 0usize;
    loop {
        let candidate = format!("{base_name}_{index}");
        if is_unique(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

/// Resolve the reference base transform for a space mode matching UE 6 UtilityHelpers::GetBaseTransformByMode.
pub fn get_base_transform_by_mode<F>(
    mode: ETransformSpaceMode,
    mut transform_getter: F,
    parent_key: &FRigElementKey,
    base_key: &FRigElementKey,
    base_transform: &FTransform,
) -> FTransform
where
    F: FnMut(&FRigElementKey) -> FTransform,
{
    match mode {
        ETransformSpaceMode::LocalSpace => transform_getter(parent_key),
        ETransformSpaceMode::BaseSpace => *base_transform,
        ETransformSpaceMode::BaseJoint => transform_getter(base_key),
        ETransformSpaceMode::GlobalSpace | ETransformSpaceMode::Max => FTransform::identity(),
    }
}

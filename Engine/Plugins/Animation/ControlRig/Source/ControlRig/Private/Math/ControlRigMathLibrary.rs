use rig_vm::rig_vm_math_library as math_lib;
use rig_vm::rig_vm_math_library::{ERigVMAnimEasingType, FRigVMMathLibrary};
use ue_core::transform::{FQuat, FTransform};

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;
/// Nearly-zero threshold matching UE 6 KINDA_SMALL_NUMBER (1e-4).
const KINDA_SMALL_NUMBER: f64 = 1.0e-4;

/// ControlRig kinematic math utilities matching UE 6 FControlRigMathLibrary.
pub struct FControlRigMathLibrary;

impl FControlRigMathLibrary {
    /// Return the unsigned angle in radians between two 3D vectors.
    pub fn angle_between(a: [f64; 3], b: [f64; 3]) -> f32 {
        FRigVMMathLibrary::angle_between(a, b)
    }

    /// Evaluate an animation easing curve matching FRigVMMathLibrary::EaseFloat.
    pub fn ease_float(value: f32, easing_type: ERigVMAnimEasingType) -> f32 {
        FRigVMMathLibrary::ease_float(value, easing_type)
    }

    /// Solve analytical two-bone IK positions and bone orientations matching SolveBasicTwoBoneIK.
    #[allow(clippy::too_many_arguments)]
    pub fn solve_basic_two_bone_ik(
        bone_a: &mut FTransform,
        bone_b: &mut FTransform,
        effector: &mut FTransform,
        pole_vector: [f64; 3],
        primary_axis: [f64; 3],
        secondary_axis: [f64; 3],
        secondary_axis_weight: f32,
        bone_a_length: f32,
        bone_b_length: f32,
        enable_stretch: bool,
        stretch_start_ratio: f32,
        stretch_max_ratio: f32,
    ) {
        let root_pos = bone_a.translation;
        let mut elbow_pos = bone_b.translation;
        let mut effector_pos = effector.translation;
        solve_two_bone_ik_positions(
            root_pos,
            elbow_pos,
            effector_pos,
            pole_vector,
            &mut elbow_pos,
            &mut effector_pos,
            f64::from(bone_a_length),
            f64::from(bone_b_length),
            enable_stretch,
            f64::from(stretch_start_ratio),
            f64::from(stretch_max_ratio),
        );
        bone_b.translation = elbow_pos;
        effector.translation = effector_pos;

        let mut is_fully_extended = false;
        let axis_a = math_lib::quat_rotate_vector(bone_a.rotation, primary_axis);
        let target_a = math_lib::vec3_sub(bone_b.translation, bone_a.translation);
        if math_lib::vec3_len(target_a) > KINDA_SMALL_NUMBER
            && math_lib::vec3_len(axis_a) > KINDA_SMALL_NUMBER
        {
            let target1 = math_lib::vec3_safe_normal(target_a);
            let base_dir = math_lib::vec3_safe_normal(math_lib::vec3_sub(effector_pos, root_pos));
            if (math_lib::vec3_dot(base_dir, target1) - 1.0).abs() < KINDA_SMALL_NUMBER {
                is_fully_extended = true;
            }
            let rot1 = FRigVMMathLibrary::find_quat_between_normals(
                math_lib::vec3_safe_normal(axis_a),
                target1,
            );
            bone_a.rotation = math_lib::quat_normalize(math_lib::quat_mul(rot1, bone_a.rotation));
            apply_secondary_axis_twist(
                bone_a,
                secondary_axis,
                secondary_axis_weight,
                target1,
                if is_fully_extended {
                    math_lib::vec3_sub(pole_vector, root_pos)
                } else {
                    math_lib::vec3_sub(
                        bone_b.translation,
                        math_lib::vec3_scale(
                            math_lib::vec3_add(effector.translation, bone_a.translation),
                            0.5,
                        ),
                    )
                },
            );
        }

        let axis_b = math_lib::quat_rotate_vector(bone_b.rotation, primary_axis);
        let target_b = math_lib::vec3_sub(effector.translation, bone_b.translation);
        if math_lib::vec3_len(target_b) > KINDA_SMALL_NUMBER
            && math_lib::vec3_len(axis_b) > KINDA_SMALL_NUMBER
        {
            let target1 = math_lib::vec3_safe_normal(target_b);
            let rot1 = FRigVMMathLibrary::find_quat_between_normals(
                math_lib::vec3_safe_normal(axis_b),
                target1,
            );
            bone_b.rotation = math_lib::quat_normalize(math_lib::quat_mul(rot1, bone_b.rotation));
            apply_secondary_axis_twist(
                bone_b,
                secondary_axis,
                secondary_axis_weight,
                target1,
                if is_fully_extended {
                    math_lib::vec3_sub(pole_vector, bone_b.translation)
                } else {
                    math_lib::vec3_sub(
                        bone_b.translation,
                        math_lib::vec3_scale(
                            math_lib::vec3_add(effector.translation, bone_a.translation),
                            0.5,
                        ),
                    )
                },
            );
        }
    }
}

/// Apply weighted secondary-axis alignment around primary target direction.
fn apply_secondary_axis_twist(
    bone: &mut FTransform,
    secondary_axis: [f64; 3],
    weight: f32,
    target1: [f64; 3],
    raw_target2: [f64; 3],
) {
    if f64::from(weight) <= SMALL_NUMBER {
        return;
    }
    let axis = math_lib::quat_rotate_vector(bone.rotation, secondary_axis);
    if math_lib::vec3_len(raw_target2) <= KINDA_SMALL_NUMBER
        || math_lib::vec3_len(axis) <= KINDA_SMALL_NUMBER
    {
        return;
    }
    let proj = math_lib::vec3_sub(
        raw_target2,
        math_lib::vec3_scale(target1, math_lib::vec3_dot(raw_target2, target1)),
    );
    let target2 = math_lib::vec3_safe_normal(proj);
    if math_lib::vec3_len(target2) <= KINDA_SMALL_NUMBER {
        return;
    }
    let mut rot2 =
        FRigVMMathLibrary::find_quat_between_normals(math_lib::vec3_safe_normal(axis), target2);
    if (weight - 1.0).abs() > 1.0e-4 {
        let clamped_w = f64::from(weight.clamp(0.0, 1.0));
        rot2 = math_lib::quat_slerp(FQuat([0.0, 0.0, 0.0, 1.0]), rot2, clamped_w);
    }
    bone.rotation = math_lib::quat_normalize(math_lib::quat_mul(rot2, bone.rotation));
}

/// Analytical 2-bone IK position solver matching UE 6 AnimationCore::SolveTwoBoneIK.
#[allow(clippy::too_many_arguments)]
pub fn solve_two_bone_ik_positions(
    root_pos: [f64; 3],
    joint_pos: [f64; 3],
    end_pos: [f64; 3],
    joint_target: [f64; 3],
    out_joint_pos: &mut [f64; 3],
    out_end_pos: &mut [f64; 3],
    upper_limb_length: f64,
    lower_limb_length: f64,
    allow_stretching: bool,
    start_stretch_ratio: f64,
    max_stretch_scale: f64,
) {
    let mut upper_len = if upper_limb_length > SMALL_NUMBER {
        upper_limb_length
    } else {
        math_lib::vec3_len(math_lib::vec3_sub(joint_pos, root_pos))
    };
    let mut lower_len = if lower_limb_length > SMALL_NUMBER {
        lower_limb_length
    } else {
        math_lib::vec3_len(math_lib::vec3_sub(end_pos, joint_pos))
    };
    let max_limb_len = upper_len + lower_len;
    let desired_delta = math_lib::vec3_sub(end_pos, root_pos);
    let mut desired_len = math_lib::vec3_len(desired_delta);
    let desired_dir = if desired_len < SMALL_NUMBER {
        [1.0, 0.0, 0.0]
    } else {
        math_lib::vec3_scale(desired_delta, 1.0 / desired_len)
    };

    if allow_stretching && max_limb_len > SMALL_NUMBER {
        let start_len = start_stretch_ratio.clamp(0.0, 1.0) * max_limb_len;
        if desired_len > start_len && max_stretch_scale > 1.0 {
            let stretch_range = (max_limb_len - start_len).max(SMALL_NUMBER);
            let alpha = ((desired_len - start_len) / stretch_range).clamp(0.0, 1.0);
            let scale = 1.0 + (max_stretch_scale - 1.0) * alpha;
            upper_len *= scale;
            lower_len *= scale;
        }
    }

    let total_len = upper_len + lower_len;
    let joint_target_delta = math_lib::vec3_sub(joint_target, root_pos);
    let pole_proj = math_lib::vec3_sub(
        joint_target_delta,
        math_lib::vec3_scale(
            desired_dir,
            math_lib::vec3_dot(joint_target_delta, desired_dir),
        ),
    );
    let bend_dir = math_lib::vec3_safe_normal(pole_proj);

    if desired_len >= total_len {
        *out_end_pos = math_lib::vec3_add(root_pos, math_lib::vec3_scale(desired_dir, total_len));
        *out_joint_pos = math_lib::vec3_add(root_pos, math_lib::vec3_scale(desired_dir, upper_len));
        return;
    }
    let min_len = (upper_len - lower_len).abs();
    if desired_len < min_len {
        desired_len = min_len;
    }
    *out_end_pos = math_lib::vec3_add(root_pos, math_lib::vec3_scale(desired_dir, desired_len));

    let denom = 2.0 * upper_len * desired_len;
    let cos_angle = if denom > SMALL_NUMBER {
        ((upper_len * upper_len + desired_len * desired_len - lower_len * lower_len) / denom)
            .clamp(-1.0, 1.0)
    } else {
        1.0
    };
    let sin_angle = (1.0 - cos_angle * cos_angle).max(0.0).sqrt();
    let along = math_lib::vec3_scale(desired_dir, upper_len * cos_angle);
    let perp = math_lib::vec3_scale(bend_dir, upper_len * sin_angle);
    *out_joint_pos = math_lib::vec3_add(root_pos, math_lib::vec3_add(along, perp));
}

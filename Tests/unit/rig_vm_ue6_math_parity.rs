use rig_vm::rig_vm_function_math_bool as mb;
use rig_vm::rig_vm_function_math_box::{FRigVMBox, FRigVMFunctionMathBoxOps};
use rig_vm::rig_vm_function_math_color::FRigVMFunctionMathColorOps;
use rig_vm::rig_vm_function_math_double::FRigVMFunctionMathDoubleOps;
use rig_vm::rig_vm_function_math_float::FRigVMFunctionMathFloatOps;
use rig_vm::rig_vm_function_math_int::{FRigVMFunctionMathIntBinary, FRigVMFunctionMathIntOps};
use rig_vm::rig_vm_function_math_matrix::FRigVMFunctionMathMatrixOps;
use rig_vm::rig_vm_function_math_quaternion::{
    FRigVMFunctionMathQuaternionOps, FRigVMRotator, quat_from_ue_euler, quat_to_ue_euler,
};
use rig_vm::rig_vm_function_math_ray::{FRigVMFunctionMathRayOps, FRigVMRay};
use rig_vm::rig_vm_function_math_rbf_interpolate::{
    ERigVMRBFKernelType, ERigVMRBFVectorDistanceType, FRigVMFunctionMathRBFInterpolateOps,
};
use rig_vm::rig_vm_function_math_transform::{
    ERigVMTransformSpace, FRigVMEulerTransform, FRigVMFunctionMathTransformOps,
};
use rig_vm::rig_vm_function_math_vector::FRigVMFunctionMathVectorOps;
use rig_vm::rig_vm_function_noise::FRigVMFunctionNoiseFloat;
use rig_vm::rig_vm_function_random::{FRigVMFunctionRandomFloat, FRigVMFunctionRandomInt};
use rig_vm::rig_vm_function_spring_math::{FRigVMFunctionDampFloat, FRigVMFunctionSpringDampFloat};
use rig_vm::rig_vm_math_library::{ERigVMAxis, ERigVMEulerRotationOrder};
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use std::f32::consts::{FRAC_PI_2, PI};
use ue_core::transform::{FQuat, FTransform};

/// Compare two 3D vectors within tolerance.
fn vec_near(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    (a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol && (a[2] - b[2]).abs() <= tol
}

/// Compare two quaternions within tolerance.
fn quat_near(a: FQuat, b: FQuat, tol: f64) -> bool {
    let direct = (0..4).all(|i| (a.0[i] - b.0[i]).abs() <= tol);
    let negated = (0..4).all(|i| (a.0[i] + b.0[i]).abs() <= tol);
    direct || negated
}

/// Run all 5 official UE 6 RigVM Math test suites plus Int/Double/Color/Box/Ray/Matrix/Noise/Random/Spring/RBF parity.
pub fn run() -> Result<(), String> {
    test_ue6_math_bool_suite()?;
    test_ue6_math_float_and_int_double_suite()?;
    test_ue6_math_vector_suite()?;
    test_ue6_math_quaternion_suite()?;
    test_ue6_math_transform_suite()?;
    test_matrix_box_ray_color_noise_random_spring_rbf()?;
    Ok(())
}

/// Port UE 6 RigVMFunction_MathBoolTests.cpp (Not, And, Nand, Or, Equals, NotEquals, Any, All).
fn test_ue6_math_bool_suite() -> Result<(), String> {
    let mut not_n = mb::FRigVMFunctionMathBoolNot {
        value: true,
        result: false,
    };
    not_n.execute();
    if not_n.result {
        return Err("MathBoolNot(true) failed".into());
    }
    not_n.value = false;
    not_n.execute();
    if !not_n.result {
        return Err("MathBoolNot(false) failed".into());
    }

    for (a, b) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut and_n = mb::FRigVMFunctionMathBoolAnd {
            a,
            b,
            result: false,
        };
        and_n.execute();
        let mut nand_n = mb::FRigVMFunctionMathBoolNand {
            a,
            b,
            result: false,
        };
        nand_n.execute();
        let mut or_n = mb::FRigVMFunctionMathBoolOr {
            a,
            b,
            result: false,
        };
        or_n.execute();
        let mut eq_n = mb::FRigVMFunctionMathBoolEquals {
            a,
            b,
            result: false,
        };
        eq_n.execute();
        let mut neq_n = mb::FRigVMFunctionMathBoolNotEquals {
            a,
            b,
            result: false,
        };
        neq_n.execute();
        if and_n.result != (a && b)
            || nand_n.result != ((!a) && (!b))
            || or_n.result != (a || b)
            || eq_n.result != (a == b)
            || neq_n.result != (a != b)
        {
            return Err(format!("MathBool truth table failed for ({a}, {b})"));
        }
    }

    let mut any_n = mb::FRigVMFunctionMathBoolAny {
        array: vec![true, false, false],
        ..mb::FRigVMFunctionMathBoolAny::default()
    };
    any_n.execute();
    if !any_n.result || any_n.is_empty {
        return Err("MathBoolAny non-empty failed".into());
    }
    any_n.array.clear();
    any_n.execute();
    if any_n.result || !any_n.is_empty {
        return Err("MathBoolAny empty failed".into());
    }

    let mut all_n = mb::FRigVMFunctionMathBoolAll {
        array: vec![true, false, true],
        ..mb::FRigVMFunctionMathBoolAll::default()
    };
    all_n.execute();
    if all_n.result || all_n.is_empty {
        return Err("MathBoolAll mixed failed".into());
    }
    all_n.array.clear();
    all_n.execute();
    if !all_n.result || !all_n.is_empty {
        return Err("MathBoolAll empty failed".into());
    }
    Ok(())
}

/// Port UE 6 RigVMFunction_MathFloatTests.cpp + MathInt + MathDouble parity checks.
fn test_ue6_math_float_and_int_double_suite() -> Result<(), String> {
    if (FRigVMFunctionMathFloatOps::add(2.0, 3.0) - 5.0).abs() > 1e-5
        || (FRigVMFunctionMathFloatOps::sub(2.0, 3.0) - (-1.0)).abs() > 1e-5
        || (FRigVMFunctionMathFloatOps::mul(2.0, 3.0) - 6.0).abs() > 1e-5
        || (FRigVMFunctionMathFloatOps::div(8.0, 2.0, None) - 4.0).abs() > 1e-5
        || (FRigVMFunctionMathFloatOps::modulo(7.0, 5.0, None) - 2.0).abs() > 1e-5
        || (FRigVMFunctionMathFloatOps::pow(2.0, 3.0) - 8.0).abs() > 1e-5
        || (FRigVMFunctionMathFloatOps::sqrt(9.0, None) - 3.0).abs() > 1e-5
    {
        return Err("MathFloat basic arithmetic mismatch".into());
    }
    for (v, expected) in [(2.0, 2.0), (-0.5, 1.5), (3.5, 1.5), (-1.0, 1.0), (5.0, 3.0)] {
        let got = FRigVMFunctionMathFloatOps::wrap(v, 1.0, 3.0);
        if (got - expected).abs() > 1e-5 {
            return Err(format!("MathFloatWrap({v}) = {got}, expected {expected}"));
        }
    }
    if (FRigVMFunctionMathFloatOps::remap(5.0, 2.0, 8.0, 12.0, 18.0, false, None) - 15.0).abs()
        > 1e-5
        || (FRigVMFunctionMathFloatOps::remap(11.0, 2.0, 8.0, 12.0, 18.0, true, None) - 18.0).abs()
            > 1e-5
    {
        return Err("MathFloatRemap mismatch".into());
    }
    let tri = FRigVMFunctionMathFloatOps::law_of_cosine(3.0, 4.0, 5.0);
    if !tri.valid
        || (tri.gamma_angle - FRAC_PI_2).abs() > 0.01
        || (tri.beta_angle - 0.9272).abs() > 0.01
        || (tri.alpha_angle - 0.6435).abs() > 0.01
    {
        return Err("MathFloatLawOfCosine 3-4-5 mismatch".into());
    }
    if (FRigVMFunctionMathFloatOps::array_sum(&[1.1, 2.2, 3.3]) - 6.6).abs() > 0.01
        || (FRigVMFunctionMathFloatOps::array_average(&[1.1, 2.2, 3.3], None) - 2.2).abs() > 0.01
    {
        return Err("MathFloatArray sum/average mismatch".into());
    }
    if (FRigVMFunctionMathFloatOps::deg(PI) - 180.0).abs() > 0.001
        || (FRigVMFunctionMathFloatOps::sin(FRAC_PI_2) - 1.0).abs() > 0.001
        || (FRigVMFunctionMathFloatOps::acos(-1.0, None) - PI).abs() > 0.001
    {
        return Err("MathFloat trig mismatch".into());
    }

    let mut pow_i = FRigVMFunctionMathIntBinary {
        a: 3,
        b: 4,
        result: 0,
    };
    pow_i.pow();
    if pow_i.result != 81 || FRigVMFunctionMathIntOps::to_name(13, 5) != "00013" {
        return Err("MathIntPow or MathIntToName UE 6 test mismatch".into());
    }
    if (FRigVMFunctionMathDoubleOps::wrap(5.0, 1.0, 3.0) - 3.0).abs() > 1e-9 {
        return Err("MathDoubleWrap mismatch".into());
    }
    Ok(())
}

/// Port UE 6 RigVMFunction_MathVectorTests.cpp parity suite.
fn test_ue6_math_vector_suite() -> Result<(), String> {
    if !vec_near(
        FRigVMFunctionMathVectorOps::add([4.0, 6.0, 8.0], [1.0, 2.0, 3.0]),
        [5.0, 8.0, 11.0],
        1e-6,
    ) || !vec_near(
        FRigVMFunctionMathVectorOps::mul([4.0, 6.0, 8.0], [1.0, 2.0, 3.0]),
        [4.0, 12.0, 24.0],
        1e-6,
    ) || !vec_near(
        FRigVMFunctionMathVectorOps::sign([4.1, -2.6, 0.0]),
        [1.0, -1.0, 1.0],
        1e-6,
    ) || !vec_near(
        FRigVMFunctionMathVectorOps::cross([1.0, 0.0, 0.0], [0.0, 2.0, 0.0]),
        [0.0, 0.0, 2.0],
        1e-6,
    ) || (FRigVMFunctionMathVectorOps::dot([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]) - 32.0).abs() > 1e-5
    {
        return Err("MathVector arithmetic/cross/dot mismatch".into());
    }
    if !vec_near(
        FRigVMFunctionMathVectorOps::mirror([1.0, 2.0, 3.0], [0.0, 3.0, 0.0], None),
        [1.0, -2.0, 3.0],
        1e-6,
    ) || (FRigVMFunctionMathVectorOps::angle([-4.0, 0.0, 0.0], [0.0, 3.0, 0.0], None)
        - FRAC_PI_2)
        .abs()
        > 1e-5
        || !FRigVMFunctionMathVectorOps::parallel([-4.0, 0.0, 0.0], [1.0, 0.0, 0.0], None)
        || !FRigVMFunctionMathVectorOps::orthogonal([-4.0, 0.0, 0.0], [0.0, 1.0, 0.0], None)
    {
        return Err("MathVector mirror/angle/parallel/orthogonal mismatch".into());
    }
    Ok(())
}

/// Port UE 6 RigVMFunction_MathQuaternionTests.cpp parity suite.
fn test_ue6_math_quaternion_suite() -> Result<(), String> {
    let q_axis =
        FRigVMFunctionMathQuaternionOps::from_axis_and_angle([3.0, 0.0, 0.0], FRAC_PI_2, None);
    if !vec_near(quat_to_ue_euler(q_axis), [-90.0, 0.0, 0.0], 0.01) {
        return Err(format!(
            "MathQuatFromAxisAndAngle mismatch: {:?}",
            quat_to_ue_euler(q_axis)
        ));
    }
    for order in [
        ERigVMEulerRotationOrder::Xyz,
        ERigVMEulerRotationOrder::Xzy,
        ERigVMEulerRotationOrder::Yxz,
        ERigVMEulerRotationOrder::Yzx,
        ERigVMEulerRotationOrder::Zxy,
        ERigVMEulerRotationOrder::Zyx,
    ] {
        let q_ord = FRigVMFunctionMathQuaternionOps::from_euler([30.0, 20.0, 10.0], order);
        let back = FRigVMFunctionMathQuaternionOps::to_euler(q_ord, order);
        if !vec_near(back, [30.0, 20.0, 10.0], 0.01) {
            return Err(format!(
                "MathQuat Euler {order:?} round-trip mismatch: {back:?}"
            ));
        }
    }
    let q_rot = FRigVMFunctionMathQuaternionOps::from_rotator(FRigVMRotator::new(30.0, 20.0, 10.0));
    if !vec_near(quat_to_ue_euler(q_rot), [10.0, 30.0, 20.0], 0.01) {
        return Err("MathQuatFromRotator mismatch".into());
    }
    let q_two = FRigVMFunctionMathQuaternionOps::from_two_vectors([0.0, 0.0, 2.0], [0.0, 4.0, 0.0]);
    if !vec_near(quat_to_ue_euler(q_two), [90.0, 0.0, 0.0], 0.01) {
        return Err(format!(
            "MathQuatFromTwoVectors mismatch: {:?}",
            quat_to_ue_euler(q_two)
        ));
    }
    let (axis, angle) =
        FRigVMFunctionMathQuaternionOps::to_axis_and_angle(quat_from_ue_euler([-90.0, 0.0, 0.0]));
    if !vec_near(axis, [1.0, 0.0, 0.0], 0.01) || (angle - FRAC_PI_2).abs() > 0.01 {
        return Err("MathQuatToAxisAndAngle mismatch".into());
    }
    let q_mul = FRigVMFunctionMathQuaternionOps::mul(
        quat_from_ue_euler([90.0, 0.0, 0.0]),
        quat_from_ue_euler([0.0, 90.0, 0.0]),
    );
    if !vec_near(quat_to_ue_euler(q_mul), [90.0, 0.0, 90.0], 0.01) {
        return Err(format!(
            "MathQuatMul mismatch: {:?}",
            quat_to_ue_euler(q_mul)
        ));
    }
    let q_slerp = FRigVMFunctionMathQuaternionOps::slerp(
        quat_from_ue_euler([60.0, 0.0, 0.0]),
        quat_from_ue_euler([20.0, 0.0, 0.0]),
        0.5,
    );
    if !vec_near(quat_to_ue_euler(q_slerp), [40.0, 0.0, 0.0], 0.01) {
        return Err("MathQuatSlerp mismatch".into());
    }
    let q_neg =
        FRigVMFunctionMathQuaternionOps::from_axis_and_angle([1.0, 0.0, 0.0], -FRAC_PI_2, None);
    let rot_v = FRigVMFunctionMathQuaternionOps::rotate_vector(q_neg, [0.0, 0.0, 1.0]);
    if !vec_near(rot_v, [0.0, 1.0, 0.0], 0.001) {
        return Err(format!("MathQuatRotateVector mismatch: {rot_v:?}"));
    }
    Ok(())
}

/// Port UE 6 RigVMFunction_MathTransformTests.cpp parity suite.
fn test_ue6_math_transform_suite() -> Result<(), String> {
    let euler = FRigVMEulerTransform {
        location: [1.0, 2.0, 3.0],
        rotation: FRigVMRotator::new(10.0, 20.0, 30.0),
        scale: [4.0, 5.0, 6.0],
    };
    let xf = FRigVMFunctionMathTransformOps::from_euler_transform(&euler);
    if !vec_near(xf.translation, [1.0, 2.0, 3.0], 0.001)
        || !vec_near(quat_to_ue_euler(xf.rotation), [30.0, 10.0, 20.0], 0.01)
        || !vec_near(xf.scale, [4.0, 5.0, 6.0], 0.001)
    {
        return Err("MathTransformFromEulerTransform mismatch".into());
    }

    let a = FTransform {
        translation: [1.0, 2.0, 3.0],
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        scale: [1.0, 1.0, 1.0],
    };
    let b = FTransform {
        translation: [4.0, 5.0, 6.0],
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        scale: [3.0, 3.0, 3.0],
    };
    let prod = FRigVMFunctionMathTransformOps::mul(&a, &b);
    if !vec_near(prod.translation, [7.0, 11.0, 15.0], 0.001) {
        return Err("MathTransformMul mismatch".into());
    }
    let rel = FRigVMFunctionMathTransformOps::make_relative(&prod, &b);
    if !vec_near(rel.translation, [1.0, 2.0, 3.0], 0.001) {
        return Err("MathTransformMakeRelative mismatch".into());
    }
    let inv = FRigVMFunctionMathTransformOps::inverse(&a);
    if !vec_near(inv.translation, [-1.0, -2.0, -3.0], 0.001) {
        return Err("MathTransformInverse mismatch".into());
    }

    let q_neg =
        FRigVMFunctionMathQuaternionOps::from_axis_and_angle([1.0, 0.0, 0.0], -FRAC_PI_2, None);
    let tr = FTransform {
        translation: [1.0, 2.0, 3.0],
        rotation: q_neg,
        scale: [1.0, 1.0, 1.0],
    };
    if !vec_near(
        FRigVMFunctionMathTransformOps::rotate_vector(&tr, [0.0, 0.0, 4.0]),
        [0.0, 4.0, 0.0],
        0.001,
    ) || !vec_near(
        FRigVMFunctionMathTransformOps::transform_vector(&tr, [0.0, 0.0, 4.0]),
        [1.0, 6.0, 3.0],
        0.001,
    ) {
        return Err("MathTransformRotateVector/TransformVector mismatch".into());
    }

    let mut chain = vec![a, a];
    FRigVMFunctionMathTransformOps::accumulate_array(
        &mut chain,
        &[],
        &FTransform::identity(),
        ERigVMTransformSpace::GlobalSpace,
        None,
    );
    if !vec_near(chain[1].translation, [2.0, 4.0, 6.0], 0.001) {
        return Err("MathTransformAccumulateArray GlobalSpace mismatch".into());
    }
    Ok(())
}

/// Verify Matrix, Box, Ray, Color, Noise, Random, SpringMath, and RBFInterpolate nodes.
fn test_matrix_box_ray_color_noise_random_spring_rbf() -> Result<(), String> {
    let xf = FTransform {
        translation: [3.0, 4.0, 5.0],
        rotation: quat_from_ue_euler([15.0, 25.0, 35.0]),
        scale: [2.0, 2.0, 2.0],
    };
    let mat = FRigVMFunctionMathMatrixOps::from_transform(&xf);
    let back = FRigVMFunctionMathMatrixOps::to_transform(&mat);
    let inv_prod =
        FRigVMFunctionMathMatrixOps::mul(&mat, &FRigVMFunctionMathMatrixOps::inverse(&mat));
    if !vec_near(back.translation, xf.translation, 1e-4)
        || !quat_near(back.rotation, xf.rotation, 1e-4)
        || (inv_prod.m[0][0] - 1.0).abs() > 1e-6
    {
        return Err("MathMatrix transform/inverse round-trip failed".into());
    }

    let (bx, _, _, center, _) =
        FRigVMFunctionMathBoxOps::from_array(&[[0.0, 0.0, 0.0], [2.0, 4.0, 6.0]]);
    let (valid_d, dist) = FRigVMFunctionMathBoxOps::get_distance(&bx, [5.0, 2.0, 3.0], false);
    if !FRigVMFunctionMathBoxOps::is_valid(&bx)
        || !vec_near(center, [1.0, 2.0, 3.0], 1e-6)
        || !valid_d
        || (dist - 3.0).abs() > 1e-5
        || (FRigVMFunctionMathBoxOps::get_volume(&bx) - 48.0).abs() > 1e-4
        || FRigVMFunctionMathBoxOps::is_inside(&FRigVMBox::empty(), [0.0; 3])
    {
        return Err("MathBox ops mismatch".into());
    }

    let ray = FRigVMRay {
        origin: [0.0, 0.0, 10.0],
        direction: [0.0, 0.0, -1.0],
    };
    let (hit, ray_dist, ratio) =
        FRigVMFunctionMathRayOps::intersect_plane(&ray, [0.0, 0.0, 2.0], [0.0, 0.0, 1.0]);
    if !vec_near(hit, [0.0, 0.0, 2.0], 1e-5)
        || (ray_dist - 8.0).abs() > 1e-5
        || (ratio - 8.0).abs() > 1e-5
    {
        return Err("MathRayIntersectPlane mismatch".into());
    }

    let hsv_mid = FRigVMFunctionMathColorOps::lerp_using_hsv(
        FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
        FRigVMLinearColor::new(0.0, 1.0, 0.0, 1.0),
        0.5,
    );
    if (hsv_mid.r - 1.0).abs() > 0.01 || (hsv_mid.g - 1.0).abs() > 0.01 {
        return Err("MathColorLerpUsingHSV red->green midpoint mismatch".into());
    }

    let mut noise = FRigVMFunctionNoiseFloat::default();
    noise.execute(0.1);
    if !(0.0..=1.0).contains(&noise.result) {
        return Err("NoiseFloat out of [0, 1]".into());
    }
    let mut ri = FRigVMFunctionRandomInt {
        minimum: 10,
        maximum: 20,
        ..FRigVMFunctionRandomInt::default()
    };
    ri.execute(0.016);
    let mut rf = FRigVMFunctionRandomFloat::default();
    rf.execute(0.016);
    if !(10..=20).contains(&ri.result) || !(0.0..=1.0).contains(&rf.result) {
        return Err("RandomInt/RandomFloat range mismatch".into());
    }

    let mut damp = FRigVMFunctionDampFloat {
        value: 0.0,
        target: 10.0,
        smoothing_time: 0.1,
        result: 0.0,
    };
    damp.execute(0.05);
    let mut spring = FRigVMFunctionSpringDampFloat {
        value: 0.0,
        value_velocity: 0.0,
        target: 10.0,
        smoothing_time: 0.1,
    };
    spring.execute(0.05);
    if damp.result <= 0.0 || spring.value <= 0.0 || spring.value_velocity <= 0.0 {
        return Err("SpringMath Damp/CriticalSpringDamper failed to advance".into());
    }

    let targets = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
    let weights = FRigVMFunctionMathRBFInterpolateOps::vector_weights(
        &targets,
        [0.0, 0.0, 0.0],
        ERigVMRBFVectorDistanceType::Euclidean,
        ERigVMRBFKernelType::Gaussian,
        5.0,
        true,
    );
    let val = FRigVMFunctionMathRBFInterpolateOps::blend_floats(&[1.0, 9.0], &weights);
    if (val - 1.0).abs() > 1e-3 {
        return Err(format!("MathRBFInterpolate exact target mismatch: {val}"));
    }
    let _ = ERigVMAxis::X;
    Ok(())
}

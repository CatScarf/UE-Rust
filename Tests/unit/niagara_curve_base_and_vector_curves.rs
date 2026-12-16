#[path = "niagara_effect_type_texture_and_rt2d.rs"]
mod niagara_effect_type_texture_and_rt2d;
use niagara::niagara_data_interface_curve_base_impl as curve_base;
use niagara::niagara_data_interface_vector_curve_impl as v3_curve;
use niagara::niagara_data_interface_vector2d_curve_impl as v2_curve;
use niagara::niagara_data_interface_vector4_curve_impl as v4_curve;

/// Execute unit tests for CurveBase LUT optimization, exposed texture, and Vector2D/3D/4D curves.
pub fn run() -> Result<(), String> {
    test_vector2d_curve_lut_and_exact()?;
    test_vector3_curve_sync_and_static_buffer()?;
    test_vector4_curve_optimization_and_feedback()?;
    niagara_effect_type_texture_and_rt2d::run()?;
    Ok(())
}

/// Verify Vector2D curve LUT building, optimization compression on linear ramps, and exact sampling.
fn test_vector2d_curve_lut_and_exact() -> Result<(), String> {
    let x = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 0.0), (2.0, 10.0)]);
    let y = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 4.0), (2.0, 4.0)]);
    let mut di = v2_curve::UNiagaraDataInterfaceVector2DCurve::new(x, y);
    if !di.supports_function_hlsl(v2_curve::SAMPLE_VECTOR2D_CURVE_NAME) {
        return Err("Vector2DCurve HLSL name check failed".to_string());
    }
    let mid = di.sample_curve(1.0);
    if (mid[0] - 5.0).abs() > 0.05 || (mid[1] - 4.0).abs() > 1e-4 {
        return Err(format!("Vector2DCurve midpoint mismatch: {mid:?}"));
    }
    // Linear curve optimizes well below 128 samples.
    if di.base.shader_lut.len() >= curve_base::CURVE_LUT_DEFAULT_WIDTH * 2 {
        return Err("Vector2DCurve OptimizeLUT did not compress linear ramp".to_string());
    }
    di.base.use_lut = false;
    let exact = di.sample_curve(0.5);
    if (exact[0] - 2.5).abs() > 1e-5 || (exact[1] - 4.0).abs() > 1e-5 {
        return Err(format!("Vector2DCurve exact sample mismatch: {exact:?}"));
    }
    Ok(())
}

/// Verify Vector3 curve asset sync, exposed 256x1 texture baking, and static GPU float buffer caching.
fn test_vector3_curve_sync_and_static_buffer() -> Result<(), String> {
    let mut di = v3_curve::UNiagaraDataInterfaceVectorCurve::default();
    di.base.expose_curve = true;
    let ramp = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 1.0), (1.0, 3.0)]);
    di.sync_curves_to_asset(&v3_curve::FVectorCurveAssetSource::FloatCurve(ramp));
    let mut ox = [0.0f32; 2];
    let mut oy = [0.0f32; 2];
    let mut oz = [0.0f32; 2];
    di.sample_curve_batch(&[0.0, 1.0], &mut ox, &mut oy, &mut oz);
    if (ox[0] - 1.0).abs() > 0.02 || (oz[1] - 3.0).abs() > 0.02 {
        return Err("VectorCurve batch sample mismatch".to_string());
    }
    let tex = di
        .base
        .exposed_texture_rgba
        .as_ref()
        .ok_or_else(|| "VectorCurve did not bake exposed texture".to_string())?;
    if tex.len() != curve_base::CURVE_EXPOSED_TEXTURE_WIDTH || (tex[0][3] - 1.0).abs() > 1e-5 {
        return Err("VectorCurve exposed texture layout mismatch".to_string());
    }
    let mut static_buf = vec![99.0f32, 100.0f32];
    di.base.cache_static_buffers(&mut static_buf, false, true);
    let params = di.base.set_shader_parameters();
    if params.lut_offset != Some(2) || !di.base.proxy.curve_lut.is_empty() {
        return Err("VectorCurve CacheStaticBuffers offset mismatch".to_string());
    }
    Ok(())
}

/// Verify Vector4 curve sampling, LUT comparison, GPU error check, and extrapolation warning.
fn test_vector4_curve_optimization_and_feedback() -> Result<(), String> {
    let mut r = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 0.0), (1.0, 1.0)]);
    r.post_infinity_extrap = curve_base::ERichCurveExtrapolation::Linear;
    let g = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 1.0), (1.0, 0.0)]);
    let b = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 0.5), (1.0, 0.5)]);
    let a = curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 1.0), (1.0, 1.0)]);

    let mut di = v4_curve::UNiagaraDataInterfaceVector4Curve::new(r, g, b, a);
    let sample = di.sample_curve(0.5);
    if (sample[0] - 0.5).abs() > 0.02
        || (sample[1] - 0.5).abs() > 0.02
        || (sample[2] - 0.5).abs() > 0.02
        || (sample[3] - 1.0).abs() > 0.02
    {
        return Err(format!("Vector4Curve midpoint mismatch: {sample:?}"));
    }
    let (errs_on, warns_on) = di.base.collect_feedback(true, &[("X", &di.x_curve)]);
    if !errs_on.is_empty() || warns_on.len() != 1 {
        return Err("Vector4Curve LUT extrapolation feedback mismatch".to_string());
    }
    di.base.use_lut = false;
    let (errs_off, _) = di.base.collect_feedback(true, &[("X", &di.x_curve)]);
    if errs_off.len() != 1 {
        return Err("Vector4Curve GPU-without-LUT error missing".to_string());
    }
    Ok(())
}

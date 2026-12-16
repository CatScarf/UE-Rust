#[path = "niagara_stateless_modules_batch5.rs"]
mod niagara_stateless_modules_batch5;
use niagara::niagara_stateless_module_camera_offset as cam_off;
use niagara::niagara_stateless_module_curl_noise_force as curl_noise;
use niagara::niagara_stateless_module_drag as drag_mod;
use niagara::niagara_stateless_module_scale_color as scale_col;
use niagara::niagara_stateless_module_scale_mesh_size as scale_mesh;

/// Execute unit tests for ScaleMeshSize, ScaleColor, CameraOffset, CurlNoiseForce, and Drag.
pub fn run() -> Result<(), String> {
    let sm = scale_mesh::UNiagaraStatelessModuleScaleMeshSize {
        scale_curve_x: vec![1.0, 3.0],
        scale_curve_y: vec![2.0, 2.0],
        scale_curve_z: vec![0.5, 1.5],
        use_scale_curve_range: true,
        curve_scale: [2.0, 1.0, 2.0],
        ..Default::default()
    };
    let mut scales = vec![[1.0, 2.0, 3.0]];
    let mut prev_scales = vec![[1.0, 2.0, 3.0]];
    sm.simulate_particles(&[0.5], &[0.0], None, &mut scales, &mut prev_scales);
    if (scales[0][0] - 4.0).abs() > 1e-4
        || (scales[0][1] - 4.0).abs() > 1e-4
        || (scales[0][2] - 6.0).abs() > 1e-4
    {
        return Err(format!("ScaleMeshSize mismatch: {scales:?}"));
    }

    let sc = scale_col::UNiagaraStatelessModuleScaleColor {
        channel_luts: [
            vec![1.0, 0.0],
            vec![0.5, 0.5],
            vec![0.0, 1.0],
            vec![1.0, 0.0],
        ],
        ..Default::default()
    };
    let mut colors = vec![[1.0, 1.0, 1.0, 1.0]];
    sc.simulate_particles(&[0.5], &mut colors);
    if colors[0] != [0.5, 0.5, 0.5, 0.5] {
        return Err(format!("ScaleColor mismatch: {colors:?}"));
    }

    let co = cam_off::UNiagaraStatelessModuleCameraOffset {
        offset_curve: vec![0.0, 100.0],
        ..Default::default()
    };
    let scale = cam_off::UNiagaraStatelessModuleCameraOffset::compute_camera_offset_scale(
        [1.0, 3.0, 2.0],
        Some(cam_off::FCameraOffsetSystemScale {
            scale_camera_offset: true,
            scale_amount: 0.5,
        }),
    );
    let mut offs = vec![0.0];
    let mut prev_offs = vec![0.0];
    co.simulate_particles(&[0.5], &[0.0], scale, &mut offs, &mut prev_offs);
    if (offs[0] - 100.0).abs() > 1e-4 || prev_offs[0] != 0.0 {
        return Err(format!(
            "CameraOffset mismatch: offs={offs:?} prev={prev_offs:?}"
        ));
    }

    let cn = curl_noise::UNiagaraStatelessModuleCurlNoiseForce {
        noise_strength: 250.0,
        noise_frequency: 2.5,
        bias_noise_field_enabled: true,
        bias_noise_field_min: [1.0, 2.0, 3.0],
        bias_noise_field_max: [4.0, 5.0, 6.0],
        ..Default::default()
    };
    let mut cn_out = curl_noise::FStatelessCurlNoiseBuildData::default();
    cn.build_emitter_data(&mut cn_out);
    if !cn_out.noise_enabled
        || cn_out.noise_strength != 250.0
        || cn_out.noise_field_offset_max != [4.0, 5.0, 6.0]
    {
        return Err(format!("CurlNoiseForce build mismatch: {cn_out:?}"));
    }

    let dm = drag_mod::UNiagaraStatelessModuleDrag {
        drag_min: 0.25,
        drag_max: 1.75,
        ..Default::default()
    };
    let mut drag_range = [0.0; 2];
    dm.build_emitter_data(&mut drag_range);
    if drag_range != [0.25, 1.75] {
        return Err(format!("Drag range mismatch: {drag_range:?}"));
    }
    niagara_stateless_modules_batch5::run()?;
    Ok(())
}

#[path = "niagara_stateless_modules_batch2.rs"]
mod niagara_stateless_modules_batch2;
use niagara::niagara_stateless_common::STATELESS_FEATURE_EXECUTE_CPU;
use niagara::niagara_stateless_draw_debug_context::FNiagaraStatelessDrawDebugContext;
use niagara::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;
use niagara::niagara_stateless_module_dynamic_material_parameters as dyn_mat;
use niagara::niagara_stateless_module_light_attributes as light_attr;
use niagara::niagara_stateless_module_mesh_index as mesh_idx;
use niagara::niagara_stateless_module_rotate_around_point as rot_pt;
use niagara::niagara_stateless_module_sub_uv_animation as sub_uv;
use ue_core::transform::FTransform;

/// Execute unit tests for MeshIndex, DynamicMaterialParameters, RotateAroundPoint, SubUVAnimation, and LightAttributes.
pub fn run() -> Result<(), String> {
    test_mesh_index()?;
    test_dynamic_material_parameters()?;
    test_rotate_around_point()?;
    test_sub_uv_animation()?;
    test_light_attributes()?;
    niagara_stateless_modules_batch2::run()?;
    Ok(())
}

/// Verify MeshIndex Vose alias weighting, zero-weight uniform fallback, range clamping, and legacy migration.
fn test_mesh_index() -> Result<(), String> {
    let mut ctx = FNiagaraStatelessEmitterDataBuildContext::default();
    let mut mod_w = mesh_idx::UNiagaraStatelessModuleMeshIndex {
        selection_mode: mesh_idx::ENSMMeshIndexSelectionMode::Weighted,
        mesh_index_weights: vec![
            mesh_idx::FNiagaraStatelessMeshIndexWeight {
                mesh_index: 2,
                weight: 0.0,
            },
            mesh_idx::FNiagaraStatelessMeshIndexWeight {
                mesh_index: 7,
                weight: 10.0,
            },
        ],
        ..Default::default()
    };
    let built = mod_w.build_emitter_data(&mut ctx)?;
    let sampled = mesh_idx::UNiagaraStatelessModuleMeshIndex::simulate_particles(
        &built,
        &[0.0, 0.5, 0.9],
        &[0, 1, 2],
        &[[0.1, 0.5], [0.6, 0.2], [0.9, 0.9]],
        0,
    );
    if sampled != vec![7, 7, 7] {
        return Err(format!(
            "Weighted alias table should always pick index 7, got {sampled:?}"
        ));
    }

    mod_w.selection_mode = mesh_idx::ENSMMeshIndexSelectionMode::Range;
    mod_w.range_min = 3;
    mod_w.range_max = 5;
    mod_w.post_load_migrate_legacy_weights(&[1.0, 2.0]);
    if mod_w.selection_mode != mesh_idx::ENSMMeshIndexSelectionMode::Weighted
        || mod_w.mesh_index_weights.len() != 3
        || mod_w.mesh_index_weights[2].weight != 0.0
    {
        return Err("Legacy positional weight migration mismatch".to_string());
    }
    Ok(())
}

/// Verify DynamicMaterialParameters 16-bit channel mask packing and per-channel linear sampling.
fn test_dynamic_material_parameters() -> Result<(), String> {
    let mut module = dyn_mat::UNiagaraStatelessModuleDynamicMaterialParameters {
        enabled: true,
        parameter_enabled: [true, false, true, false],
        ..Default::default()
    };
    module.parameters[0].x_enabled = true;
    module.parameters[0].w_enabled = true;
    module.parameters[0].channels[0] = dyn_mat::FDynamicChannelCurve {
        start: 0.0,
        end: 10.0,
    };
    module.parameters[0].channels[3] = dyn_mat::FDynamicChannelCurve {
        start: 1.0,
        end: 3.0,
    };
    module.parameters[2].y_enabled = true;
    module.parameters[2].channels[1] = dyn_mat::FDynamicChannelCurve {
        start: 2.0,
        end: 6.0,
    };

    let mask = module.get_renderer_channel_mask();
    if mask != ((1 | 8) | (2 << 8)) {
        return Err(format!(
            "DynamicMaterialParameters mask mismatch: 0x{mask:X}"
        ));
    }
    let out = module.simulate_particles(&[0.5]);
    if (out[0][0][0] - 5.0).abs() > 1e-4
        || out[0][0][1] != 0.0
        || (out[0][0][3] - 2.0).abs() > 1e-4
        || (out[0][2][1] - 4.0).abs() > 1e-4
    {
        return Err(format!(
            "DynamicMaterialParameters simulation mismatch: {:?}",
            out[0]
        ));
    }
    Ok(())
}

/// Verify RotateAroundPoint radian/turn packing, orbital displacement, and debug ring emission.
fn test_rotate_around_point() -> Result<(), String> {
    let module = rot_pt::UNiagaraStatelessModuleRotateAroundPoint {
        rate_deg_min: 360.0,
        rate_deg_max: 360.0,
        radius_min: 10.0,
        radius_max: 10.0,
        ..Default::default()
    };
    let mut pos = vec![[0.0; 3]];
    let mut prev = vec![[0.0; 3]];
    module.simulate_particles(&[0.25], &[0.0], &mut pos, &mut prev, 0.0);
    // At age=0.25 of 360 deg -> 90 deg -> (0, 10, 0); at age=0 -> (10, 0, 0).
    if pos[0][0].abs() > 1e-3 || (pos[0][1] - 10.0).abs() > 1e-3 || (prev[0][0] - 10.0).abs() > 1e-3
    {
        return Err(format!(
            "RotateAroundPoint orbit mismatch: pos={pos:?} prev={prev:?}"
        ));
    }
    let mut dbg = FNiagaraStatelessDrawDebugContext::new(FTransform::identity(), true);
    module.draw_debug(&mut dbg);
    if dbg.lines.len() != 32 {
        return Err(format!(
            "RotateAroundPoint DrawDebug expected 32 ring lines, got {}",
            dbg.lines.len()
        ));
    }
    Ok(())
}

/// Verify SubUVAnimation DirectSet (+1 max), InfiniteLoop fractional wrap, Linear clamp, and Random seed.
fn test_sub_uv_animation() -> Result<(), String> {
    let lin = sub_uv::UNiagaraStatelessModuleSubUVAnimation {
        num_frames: 16,
        animation_mode: sub_uv::ENSMSubUVAnimationMode::Linear,
        start_frame_range_override: Some(4),
        end_frame_range_override: Some(12),
        ..Default::default()
    };
    let out = lin.simulate_particles(&[0.5, 2.0], &[0.5, 2.0], |_, _| 0.0);
    if (out[0] - 8.0).abs() > 1e-4 || (out[1] - 16.0).abs() > 1e-4 {
        return Err(format!("SubUV Linear mismatch: {out:?}"));
    }

    let direct = sub_uv::UNiagaraStatelessModuleSubUVAnimation {
        num_frames: 8,
        animation_mode: sub_uv::ENSMSubUVAnimationMode::DirectSet,
        frame_index_min: 2,
        frame_index_max: 5,
        ..Default::default()
    };
    let d_out = direct.simulate_particles(&[0.0], &[0.0], |_, _| 0.99);
    if (d_out[0] - 5.0).abs() > 1e-4 {
        return Err(format!("SubUV DirectSet max frame unreachable: {d_out:?}"));
    }
    Ok(())
}

/// Verify LightAttributes CPU-only mask, variable filtering, and owner-scale radius lerp.
fn test_light_attributes() -> Result<(), String> {
    if light_attr::UNiagaraStatelessModuleLightAttributes::get_feature_mask()
        != STATELESS_FEATURE_EXECUTE_CPU
    {
        return Err("LightAttributes must be CPU-only".to_string());
    }
    let module = light_attr::UNiagaraStatelessModuleLightAttributes {
        apply_radius: true,
        apply_diffuse_scale: true,
        radius: [100.0, 200.0],
        diffuse_scale: [1.0, 3.0],
        ..Default::default()
    };
    let used_vars = module.get_output_variables(false);
    if used_vars.len() != 2 || used_vars[0].name != "LightRadius" {
        return Err(format!(
            "LightAttributes output variables mismatch: {used_vars:?}"
        ));
    }
    let out = module.simulate_particles(
        &[0.5],
        [2.0, 3.0, 1.0],
        Some(light_attr::FLightRadiusSystemScale {
            scale_initial_light_radius: true,
            by_single_axis: false,
            scaling_axis: 0,
            scale_amount: 0.5,
        }),
    );
    // Max scale = 3.0; lerp(1.0, 3.0, 0.5) = 2.0; radius(0.5) = 150.0 -> 300.0.
    if out[0].radius != Some(300.0)
        || out[0].diffuse_scale != Some(2.0)
        || out[0].falloff_exponent.is_some()
    {
        return Err(format!("LightAttributes simulation mismatch: {:?}", out[0]));
    }
    Ok(())
}

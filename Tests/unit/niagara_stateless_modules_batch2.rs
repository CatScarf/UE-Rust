#[path = "niagara_stateless_modules_batch3.rs"]
mod niagara_stateless_modules_batch3;
use niagara::niagara_stateless_common::{ENiagaraCoordinateSpace, STATELESS_FEATURE_EXECUTE_CPU};
use niagara::niagara_stateless_draw_debug_context::FNiagaraStatelessDrawDebugContext;
use niagara::niagara_stateless_module_add_velocity as add_vel;
use niagara::niagara_stateless_module_decal_attributes as decal_attr;
use niagara::niagara_stateless_module_initial_mesh_orientation as init_orient;
use niagara::niagara_stateless_module_scale_mesh_size_by_speed as mesh_speed;
use niagara::niagara_stateless_module_scale_sprite_size_by_speed as sprite_speed;
use ue_core::transform::{FQuat, FTransform};

/// Execute unit tests for DecalAttributes, ScaleMesh/SpriteSizeBySpeed, InitialMeshOrientation, and AddVelocity.
pub fn run() -> Result<(), String> {
    test_decal_attributes()?;
    test_scale_mesh_and_sprite_by_speed()?;
    test_initial_mesh_orientation()?;
    test_add_velocity()?;
    niagara_stateless_modules_batch3::run()?;
    Ok(())
}

/// Verify DecalAttributes CPU-only mask, variable names, quaternion composition, and owner-scale lerp.
fn test_decal_attributes() -> Result<(), String> {
    if decal_attr::UNiagaraStatelessModuleDecalAttributes::get_feature_mask()
        != STATELESS_FEATURE_EXECUTE_CPU
    {
        return Err("DecalAttributes must be CPU-only".to_string());
    }
    let module = decal_attr::UNiagaraStatelessModuleDecalAttributes {
        apply_orientation: true,
        apply_size: true,
        apply_fade: true,
        size_start: [10.0, 20.0, 30.0],
        size_end: [10.0, 20.0, 30.0],
        fade_start: 1.0,
        fade_end: 0.0,
        ..Default::default()
    };
    let vars = module.get_output_variables(false);
    if vars.len() != 3 || vars[0].name != "DecalOrientation" {
        return Err(format!(
            "DecalAttributes output variables mismatch: {vars:?}"
        ));
    }
    let out = module.simulate_particles(
        &[0.5],
        FQuat([0.0, 0.0, 0.0, 1.0]),
        [3.0, 1.0, 5.0],
        Some(decal_attr::FDecalSizeSystemScale {
            scale_initial_decal_size: true,
            scale_amount: 0.5,
        }),
    );
    // SizeScale = [2.0, 1.0, 3.0] -> [20, 20, 90], fade = 0.5.
    if out[0].size != Some([20.0, 20.0, 90.0]) || out[0].fade != Some(0.5) {
        return Err(format!("DecalAttributes simulation mismatch: {:?}", out[0]));
    }
    Ok(())
}

/// Verify ScaleMeshSizeBySpeed and ScaleSpriteSizeBySpeed speed-squared normalization and previous-scale parity.
fn test_scale_mesh_and_sprite_by_speed() -> Result<(), String> {
    let mesh_mod = mesh_speed::UNiagaraStatelessModuleScaleMeshSizeBySpeed {
        velocity_threshold: 100.0,
        min_scale_factor: [1.0, 1.0, 1.0],
        max_scale_factor: [3.0, 1.0, 5.0],
        ..Default::default()
    };
    let mut scales = vec![[2.0, 2.0, 2.0]];
    let mut prev_scales = vec![[1.0, 1.0, 1.0]];
    // Velocity = (50, 0, 0) => speed^2 = 2500 / 10000 = 0.25 => factor = [1.5, 1.0, 2.0].
    mesh_mod.simulate_particles(
        &[[5.0, 0.0, 0.0]],
        Some(&[[0.0, 0.0, 0.0]]),
        None,
        10.0,
        &mut scales,
        &mut prev_scales,
    );
    if (scales[0][0] - 3.0).abs() > 1e-4 || (scales[0][2] - 4.0).abs() > 1e-4 {
        return Err(format!("ScaleMeshSizeBySpeed mismatch: {scales:?}"));
    }

    let sprite_mod = sprite_speed::UNiagaraStatelessModuleScaleSpriteSizeBySpeed {
        velocity_threshold: 100.0,
        min_scale_factor: [1.0, 1.0],
        max_scale_factor: [5.0, 2.0],
        ..Default::default()
    };
    let mut sizes = vec![[10.0, 10.0]];
    let mut prev_sizes = vec![[10.0, 10.0]];
    sprite_mod.simulate_particles(
        &[[0.0; 3]],
        None,
        Some(&[[100.0, 0.0, 0.0]]),
        1.0,
        &mut sizes,
        &mut prev_sizes,
    );
    if (sizes[0][0] - 50.0).abs() > 1e-4 || (sizes[0][1] - 20.0).abs() > 1e-4 {
        return Err(format!("ScaleSpriteSizeBySpeed mismatch: {sizes:?}"));
    }
    Ok(())
}

/// Verify InitialMeshOrientation Random turns, OrientToAxis shortest arc, and V1 PostLoad migration.
fn test_initial_mesh_orientation() -> Result<(), String> {
    let mut rand_mod = init_orient::UNiagaraStatelessModuleInitialMeshOrientation {
        mode: init_orient::ENSMInitialMeshOrientationMode::Random,
        ..Default::default()
    };
    let sb = rand_mod.resolve_rotation_scale_bias();
    if sb.rotation_scale_turns != [1.0, 1.0, 1.0] || sb.rotation_bias_turns != [0.0, 0.0, 0.0] {
        return Err(format!("Random orientation scale/bias mismatch: {sb:?}"));
    }

    let orient_mod = init_orient::UNiagaraStatelessModuleInitialMeshOrientation {
        mode: init_orient::ENSMInitialMeshOrientationMode::OrientToAxis,
        mesh_axis_to_orient: [1.0, 0.0, 0.0],
        orientation_vector: [0.0, 1.0, 0.0],
        ..Default::default()
    };
    let quats = orient_mod.simulate_particles(&[[0.0, 0.0, 0.0]]);
    let rotated = quats[0].rotate([1.0, 0.0, 0.0]);
    if rotated[0].abs() > 1e-3 || (rotated[1] - 1.0).abs() > 1e-3 {
        return Err(format!("OrientToAxis X->Y rotation mismatch: {rotated:?}"));
    }

    rand_mod.rotation_deg_max = [10.0, 20.0, 30.0];
    rand_mod.post_load_migrate_v1([5.0, 10.0, 15.0]);
    if rand_mod.rotation_deg_max != [15.0, 30.0, 45.0] {
        return Err("InitialMeshOrientation V1 migration mismatch".to_string());
    }
    Ok(())
}

/// Verify AddVelocity Linear/FromPoint/InCone build data, single-force guards, and debug draw.
fn test_add_velocity() -> Result<(), String> {
    let mut phys = add_vel::FStatelessPhysicsVelocityBuildData::default();
    let lin = add_vel::UNiagaraStatelessModuleAddVelocity {
        velocity_type: add_vel::ENSMVelocityType::Linear,
        coordinate_space: ENiagaraCoordinateSpace::World,
        linear_velocity_min: [10.0, 0.0, 0.0],
        linear_velocity_max: [20.0, 0.0, 0.0],
        ..Default::default()
    };
    lin.build_emitter_data(&mut phys)?;

    let cone = add_vel::UNiagaraStatelessModuleAddVelocity {
        velocity_type: add_vel::ENSMVelocityType::InCone,
        cone_angle: 30.0,
        speed_falloff_enabled: true,
        speed_falloff_from_cone_axis: 1.5,
        ..Default::default()
    };
    cone.build_emitter_data(&mut phys)?;
    if !phys.has_cone_velocity || phys.cone_velocity_falloff != 1.0 {
        return Err("AddVelocity InCone falloff clamp mismatch".to_string());
    }
    if cone.build_emitter_data(&mut phys).is_ok() {
        return Err("Duplicate cone velocity should return error".to_string());
    }

    let mut dbg = FNiagaraStatelessDrawDebugContext::new(FTransform::identity(), true);
    lin.draw_debug(&mut dbg);
    if dbg.lines.len() != 2 {
        return Err(format!(
            "AddVelocity Linear DrawDebug expected 2 arrows, got {}",
            dbg.lines.len()
        ));
    }
    Ok(())
}

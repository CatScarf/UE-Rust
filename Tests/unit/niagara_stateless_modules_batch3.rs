#[path = "niagara_stateless_modules_batch4.rs"]
mod niagara_stateless_modules_batch4;
use niagara::niagara_stateless_module_mesh_rotation_rate as mesh_rot;
use niagara::niagara_stateless_module_scale_ribbon_width as scale_rib;
use niagara::niagara_stateless_module_scale_sprite_size as scale_spr;
use niagara::niagara_stateless_module_sprite_facing_and_alignment as spr_face;
use niagara::niagara_stateless_module_sprite_rotation_rate as spr_rot;
use ue_core::transform::FQuat;

/// Execute unit tests for MeshRotationRate, SpriteFacingAndAlignment, SpriteRotationRate, ScaleSpriteSize, and ScaleRibbonWidth.
pub fn run() -> Result<(), String> {
    // MeshRotationRate: 90 deg/s yaw over lifetime 2.0 at age 0.5 -> 90 deg yaw.
    let m_rot = mesh_rot::UNiagaraStatelessModuleMeshRotationRate {
        rotation_rate_deg_min: [0.0, 0.0, 90.0],
        rotation_rate_deg_max: [0.0, 0.0, 90.0],
        ..Default::default()
    };
    let mut quats = vec![FQuat([0.0, 0.0, 0.0, 1.0])];
    let mut prev_quats = vec![FQuat([0.0, 0.0, 0.0, 1.0])];
    m_rot.simulate_particles(
        &[2.0],
        &[0.5],
        &[0.0],
        &[[0.0; 3]],
        &mut quats,
        &mut prev_quats,
    );
    let forward = quats[0].rotate([1.0, 0.0, 0.0]);
    if forward[0].abs() > 1e-3 || (forward[1] - 1.0).abs() > 1e-3 {
        return Err(format!("MeshRotationRate yaw mismatch: {forward:?}"));
    }

    // SpriteFacingAndAlignment.
    let face_mod = spr_face::UNiagaraStatelessModuleSpriteFacingAndAlignment {
        sprite_facing_enabled: true,
        sprite_alignment_enabled: true,
        sprite_facing: [0.0, 0.0, 1.0],
        sprite_alignment: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    let mut facing = vec![[0.0; 3]; 2];
    let mut prev_facing = vec![[0.0; 3]; 2];
    let mut align = vec![[0.0; 3]; 2];
    let mut prev_align = vec![[0.0; 3]; 2];
    face_mod.simulate_particles(
        Some(&mut facing),
        Some(&mut prev_facing),
        Some(&mut align),
        Some(&mut prev_align),
    );
    if facing[1] != [0.0, 0.0, 1.0] || prev_align[0] != [1.0, 0.0, 0.0] {
        return Err("SpriteFacingAndAlignment simulation mismatch".to_string());
    }

    // SpriteRotationRate: rate 180 deg/s, life 2.0, age 0.5 -> +180 deg.
    let s_rot = spr_rot::UNiagaraStatelessModuleSpriteRotationRate {
        rotation_rate_min: 180.0,
        rotation_rate_max: 180.0,
        ..Default::default()
    };
    let mut rots = vec![10.0];
    let mut prev_rots = vec![10.0];
    s_rot.simulate_particles(&[2.0], &[0.5], &[0.25], &[0.0], &mut rots, &mut prev_rots);
    if (rots[0] - 190.0).abs() > 1e-4 || (prev_rots[0] - 100.0).abs() > 1e-4 {
        return Err(format!(
            "SpriteRotationRate mismatch: rots={rots:?} prev={prev_rots:?}"
        ));
    }

    // ScaleSpriteSize & ScaleRibbonWidth.
    let spr_sz = scale_spr::UNiagaraStatelessModuleScaleSpriteSize {
        scale_curve_x: vec![1.0, 3.0],
        scale_curve_y: vec![2.0, 4.0],
        use_scale_curve_range: true,
        curve_scale: [2.0, 0.5],
        ..Default::default()
    };
    let mut sizes = vec![[10.0, 10.0]];
    let mut prev_sizes = vec![[10.0, 10.0]];
    spr_sz.simulate_particles(&[0.5], &[0.0], None, &mut sizes, &mut prev_sizes);
    if (sizes[0][0] - 40.0).abs() > 1e-4 || (sizes[0][1] - 15.0).abs() > 1e-4 {
        return Err(format!("ScaleSpriteSize mismatch: {sizes:?}"));
    }

    let rib_w = scale_rib::UNiagaraStatelessModuleScaleRibbonWidth {
        scale_curve: vec![1.0, 5.0],
        use_scale_curve_range: true,
        curve_scale: 2.0,
        ..Default::default()
    };
    let mut widths = vec![4.0];
    let mut prev_widths = vec![4.0];
    rib_w.simulate_particles(&[0.5], &[0.0], None, &mut widths, &mut prev_widths);
    if (widths[0] - 24.0).abs() > 1e-4 || (prev_widths[0] - 8.0).abs() > 1e-4 {
        return Err(format!(
            "ScaleRibbonWidth mismatch: widths={widths:?} prev={prev_widths:?}"
        ));
    }
    niagara_stateless_modules_batch4::run()?;
    Ok(())
}

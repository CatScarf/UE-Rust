#[path = "niagara_render_params_and_stateless.rs"]
mod niagara_render_params_and_stateless;

use niagara::niagara_data_channel::ETickingGroup;
use niagara::niagara_dynamic_mesh::{FNiagaraDynamicMeshSection, UNiagaraDataInterfaceDynamicMesh};
use niagara::niagara_perf_baseline::{
    EPerfComparisonResult, FNiagaraPerfBaselineStats, UNiagaraBaselineControllerBasic,
};
use niagara::niagara_physics_asset::{FNDIPhysicsAssetBody, UNiagaraDataInterfacePhysicsAsset};
use niagara::niagara_rasterization_grid3d::UNiagaraDataInterfaceRasterizationGrid3D;
use niagara::niagara_rigid_mesh_collision::ERigidCollisionShape;
use niagara::niagara_socket_reader::{
    FNDISocketReaderInstanceData, FSocketTransformEntry, UNiagaraDataInterfaceSocketReader,
};

/// Verify `UNiagaraDataInterfaceDynamicMesh` vertex/triangle editing, bounds, clear-per-frame, and compare.
fn test_dynamic_mesh_di() -> Result<(), String> {
    let di = UNiagaraDataInterfaceDynamicMesh {
        sections: vec![FNiagaraDynamicMeshSection {
            num_triangles: 0,
            material_index: 2,
        }],
        num_vertices: 3,
        num_tex_coords: 1,
        b_has_colors: true,
        b_clear_triangles_per_frame: true,
        ..Default::default()
    };
    let mut inst = di.init_per_instance_data();
    inst.set_vertex_position(0, [0.0, 0.0, 0.0]);
    inst.set_vertex_position(1, [10.0, 0.0, 0.0]);
    inst.set_vertex_position(2, [0.0, 5.0, 2.0]);
    inst.set_vertex_color(1, [1.0, 0.0, 0.0, 1.0]);
    inst.set_vertex_tex_coord(2, 0, [0.5, 0.75]);
    let tri_idx = inst
        .append_triangle(0, [0, 1, 2])
        .ok_or_else(|| "DynamicMesh append_triangle failed".to_string())?;
    inst.recompute_local_bounds();
    if tri_idx != 0
        || inst.get_triangle_vertices(0, 0) != Some([0, 1, 2])
        || inst.local_bounds.max != [10.0, 5.0, 2.0]
    {
        return Err("DynamicMesh triangle or bounds mismatch".to_string());
    }
    let snapshot = inst.clone();
    inst.compare_within_tolerance(&snapshot, 1e-4)?;
    di.per_instance_tick(&mut inst);
    if inst.sections[0].num_triangles != 0 {
        return Err("DynamicMesh b_clear_triangles_per_frame did not clear triangles".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraDataInterfaceRasterizationGrid3D` fixed-point atomic add/min/max quantization.
fn test_rasterization_grid3d_di() -> Result<(), String> {
    let di = UNiagaraDataInterfaceRasterizationGrid3D::new([4, 4, 4], 2, 0.01);
    let mut inst = di.init_per_instance_data();
    inst.interlocked_add_float(1, 2, 3, 0, 1.25);
    inst.interlocked_add_float(1, 2, 3, 0, 0.75);
    inst.interlocked_max_float(1, 2, 3, 1, 3.5);
    inst.interlocked_max_float(1, 2, 3, 1, 1.2);
    let sum = inst.get_float_value(1, 2, 3, 0);
    let max_v = inst.get_float_value(1, 2, 3, 1);
    if (sum - 2.0).abs() > 1e-3 || (max_v - 3.5).abs() > 1e-3 {
        return Err(format!(
            "RasterizationGrid3D quantized values mismatch: sum={sum} max={max_v}"
        ));
    }
    inst.set_float_reset_value(-1.0);
    inst.reset_grid();
    if (inst.get_float_value(0, 0, 0, 0) - (-1.0)).abs() > 1e-3 {
        return Err("RasterizationGrid3D reset_grid did not apply float reset value".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraDataInterfaceSocketReader` filtering, interpolation, velocity, and tick group.
fn test_socket_reader_di() -> Result<(), String> {
    let di = UNiagaraDataInterfaceSocketReader {
        filtered_sockets: vec!["Muzzle".to_string()],
        b_require_current_frame_data: true,
        ..Default::default()
    };
    if di.calculate_tick_group() != ETickingGroup::PostPhysics {
        return Err(
            "SocketReader tick group must be PostPhysics when requiring current frame".to_string(),
        );
    }
    let mut inst = FNDISocketReaderInstanceData::default();
    di.update_sockets(
        &mut inst,
        &[
            FSocketTransformEntry::new("Grip", [0.0, 0.0, 0.0]),
            FSocketTransformEntry::new("Muzzle", [10.0, 0.0, 0.0]),
        ],
        0.5,
    );
    // Filtered sockets are placed first (index 0 = Muzzle, index 1 = Grip)
    if inst.num_filtered_sockets != 1
        || inst.num_unfiltered_sockets != 1
        || inst.find_socket_index("Muzzle") != Some(0)
    {
        return Err("SocketReader filtered-first ordering failed".to_string());
    }
    di.update_sockets(
        &mut inst,
        &[
            FSocketTransformEntry::new("Grip", [0.0, 0.0, 0.0]),
            FSocketTransformEntry::new("Muzzle", [20.0, 0.0, 0.0]),
        ],
        0.5,
    );
    let mid = inst
        .get_socket_position_interpolated(0, 0.5)
        .ok_or_else(|| "Missing interpolated socket position".to_string())?;
    let vel = inst
        .get_socket_velocity(0)
        .ok_or_else(|| "Missing socket velocity".to_string())?;
    if (mid[0] - 15.0).abs() > 1e-4 || (vel[0] - 20.0).abs() > 1e-4 {
        return Err(format!(
            "SocketReader interpolation/velocity mismatch: mid={mid:?} vel={vel:?}"
        ));
    }
    Ok(())
}

/// Verify `FNiagaraPerfBaselineStats`, `UNiagaraBaselineControllerBasic`, and `UNiagaraDataInterfacePhysicsAsset`.
fn test_perf_baseline_and_physics_asset() -> Result<(), String> {
    let mut ctrl = UNiagaraBaselineControllerBasic::default();
    ctrl.test_duration = 1.0;
    ctrl.num_instances = 4;
    ctrl.on_begin_test();
    if !ctrl.on_tick_test(0.5, 100.0, 50.0) || ctrl.on_tick_test(0.5, 140.0, 70.0) {
        return Err("BaselineController duration completion timing mismatch".to_string());
    }
    let baseline = ctrl
        .completed_stats
        .ok_or_else(|| "BaselineController missing completed stats".to_string())?;
    if !baseline.is_valid()
        || (baseline.per_instance_avg_gt - 120.0).abs() > 1e-4
        || (baseline.per_instance_max_gt - 140.0).abs() > 1e-4
    {
        return Err(format!("Baseline stats mismatch: {baseline:?}"));
    }
    let good_stat = FNiagaraPerfBaselineStats {
        per_instance_avg_gt: 125.0,
        per_instance_avg_rt: 60.0,
        per_instance_max_gt: 145.0,
        per_instance_max_rt: 72.0,
    };
    let bad_stat = FNiagaraPerfBaselineStats {
        per_instance_avg_gt: 240.0,
        ..good_stat
    };
    let cmp_good = FNiagaraPerfBaselineStats::compare_detailed(&good_stat, &baseline);
    let cmp_bad = FNiagaraPerfBaselineStats::compare_detailed(&bad_stat, &baseline);
    if cmp_good.overall != EPerfComparisonResult::Good
        || cmp_bad.overall != EPerfComparisonResult::Bad
        || FNiagaraPerfBaselineStats::comparison_result_text(cmp_bad.overall) != "Bad"
    {
        return Err("PerfBaseline comparison classification mismatch".to_string());
    }

    // PhysicsAsset DI articulated bodies
    let di_pa = UNiagaraDataInterfacePhysicsAsset::new("/Game/PA_Character");
    let mut pa_inst = di_pa.init_per_instance_data();
    pa_inst.update_bodies(vec![
        FNDIPhysicsAssetBody {
            bone_index: 3,
            shape: ERigidCollisionShape::Sphere { radius: 5.0 },
            current_center: [0.0, 0.0, 10.0],
            previous_center: [0.0, 0.0, 8.0],
        },
        FNDIPhysicsAssetBody {
            bone_index: 7,
            shape: ERigidCollisionShape::Capsule {
                radius: 2.0,
                half_height: 4.0,
            },
            current_center: [30.0, 0.0, 0.0],
            previous_center: [30.0, 0.0, 0.0],
        },
    ]);
    if pa_inst.get_num_spheres() != 1
        || pa_inst.get_num_capsules() != 1
        || pa_inst.get_num_elements() != 2
    {
        return Err("PhysicsAsset body shape counts mismatch".to_string());
    }
    let hit = pa_inst.get_closest_point([0.0, 0.0, 18.0], 0.5);
    if !hit.b_hit
        || (hit.signed_distance - 3.0).abs() > 1e-4
        || (hit.closest_velocity[2] - 4.0).abs() > 1e-4
        || pa_inst
            .get_closest_element([0.0, 0.0, 18.0], 0.5)
            .map(|(i, _)| i)
            != Some(0)
        || pa_inst.get_body_bone_index(0) != Some(3)
    {
        return Err(format!(
            "PhysicsAsset closest point query mismatch: {hit:?}"
        ));
    }
    Ok(())
}

/// Run all Batch 16 Niagara DynamicMesh, RasterizationGrid3D, SocketReader, PerfBaseline, and PhysicsAsset tests.
pub fn run() -> Result<(), String> {
    test_dynamic_mesh_di()?;
    test_rasterization_grid3d_di()?;
    test_socket_reader_di()?;
    test_perf_baseline_and_physics_asset()?;
    niagara_render_params_and_stateless::run()?;
    Ok(())
}

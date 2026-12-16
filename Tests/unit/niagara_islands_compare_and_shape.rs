#[path = "niagara_gpu_trace_volumes_and_handle.rs"]
mod niagara_gpu_trace_volumes_and_handle;
use std::sync::Arc;

use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_data_channel::{
    ENiagaraResourceAccess, ETickingGroup, FNiagaraDataChannelNamedVariable, UNiagaraDataChannel,
};
use niagara::niagara_data_channel_islands as ndc_isl;
use niagara::niagara_data_channel_variable::FNiagaraTypeDefinition;
use niagara::niagara_data_interface_array_distribution_int as dist_int;
use niagara::niagara_data_interface_export as ndi_exp;
use niagara::niagara_sim_cache::{
    FNiagaraSimCacheCreateParameters, FSimCacheTransform, UNiagaraSimCache,
};
use niagara::niagara_sim_cache_compare::FNiagaraSimCacheCompare;
use niagara::niagara_stateless_module_shape_location as shape_loc;

/// Simple test callback sink implementing `INiagaraParticleCallbackHandler`.
#[derive(Default)]
struct FRecordingExportHandler {
    call_count: usize,
    total_particles: usize,
    last_system_name: String,
}

impl ndi_exp::INiagaraParticleCallbackHandler for FRecordingExportHandler {
    /// Record received particle batch count and owning system name.
    fn receive_particle_data(
        &mut self,
        data: &[ndi_exp::FBasicParticleData],
        system_name: &str,
        _simulation_position_offset: [f64; 3],
    ) {
        self.call_count += 1;
        self.total_particles += data.len();
        self.last_system_name = system_name.to_string();
    }
}

/// Verify DataChannel Islands dynamic growth, max-extent split, and idle pool recycling.
fn test_data_channel_islands() -> Result<(), String> {
    let vars = vec![FNiagaraDataChannelNamedVariable::new(
        "Energy",
        FNiagaraTypeDefinition::Float,
    )];
    let mut ch = UNiagaraDataChannel::new(55, "ExplosionIslands", vars);
    ch.post_load();

    let mut cfg = ndc_isl::UNiagaraDataChannelIslands::new(ch);
    cfg.mode = ndc_isl::ENiagaraDataChannelIslandMode::Dynamic;
    cfg.initial_extents = [100.0, 100.0, 100.0];
    cfg.max_extents = [500.0, 500.0, 500.0];
    cfg.per_element_extents = [50.0, 50.0, 50.0];
    cfg.island_pool_size = 2;

    let mut handler = ndc_isl::UNiagaraDataChannelHandlerIslands::init(cfg);
    handler.begin_frame();
    if handler
        .find_or_create_island([0.0, 0.0, 0.0], ENiagaraResourceAccess::ReadOnly)
        .is_some()
    {
        return Err("ReadOnly island query should not allocate new island".to_string());
    }
    let i0 = handler
        .find_or_create_island([0.0, 0.0, 0.0], ENiagaraResourceAccess::WriteOnly)
        .ok_or_else(|| "Failed to acquire initial island".to_string())?;
    let i0_grown = handler
        .find_or_create_island([200.0, 0.0, 0.0], ENiagaraResourceAccess::WriteOnly)
        .ok_or_else(|| "Failed to grow island within max_extents".to_string())?;
    let i1 = handler
        .find_or_create_island([5000.0, 0.0, 0.0], ENiagaraResourceAccess::WriteOnly)
        .ok_or_else(|| "Failed to spawn distant second island".to_string())?;
    if i0 != i0_grown || i1 == i0 || handler.island_counts() != (2, 0) {
        return Err("DataChannel Islands growth/split mismatch".to_string());
    }

    // Idle frame with no data recycles both islands back to the free pool.
    handler.begin_frame();
    handler.tick(ETickingGroup::PrePhysics);
    handler.end_frame();
    if handler.island_counts() != (0, 2) {
        return Err("Idle islands were not recycled back into free pool".to_string());
    }
    niagara_gpu_trace_volumes_and_handle::run()?;
    Ok(())
}

/// Build a single-frame SimCache with Position and UniqueID for comparison testing.
fn build_compare_cache(x_pos: f32, unique_id: i32) -> Result<UNiagaraSimCache, String> {
    let mut compiled = FNiagaraDataSetCompiledData::new();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "FVector3f".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "UniqueID".to_string(),
        type_name: "int32".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();
    let compiled_arc = Arc::new(compiled);

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::clone(&compiled_arc)), 1);
    if let Ok(buf) = ds.begin_simulate(true) {
        buf.allocate(1, false);
        buf.set_num_instances(1);
        if let Some(px) = buf.get_float_component_mut(0) {
            px[0] = x_pos.to_bits();
        }
        if let Some(uid) = buf.get_int32_component_mut(0) {
            uid[0] = unique_id as u32;
        }
        let _ = ds.end_simulate(true);
    }

    let mut cache = UNiagaraSimCache::default();
    let sys_compiled = FNiagaraDataSetCompiledData::new();
    cache.begin_write(
        "CmpSys",
        FNiagaraSimCacheCreateParameters::create_for_debugging(),
        Some(&sys_compiled),
        &[("E", &compiled_arc, false)],
    );
    cache.write_frame(0.0, 1, FSimCacheTransform::default(), &[&ds])?;
    Ok(cache)
}

/// Verify SimCacheCompare non-deterministic exclusions, tolerances, and Export DI callback batching.
fn test_sim_cache_compare_and_export_di() -> Result<(), String> {
    let lhs = build_compare_cache(10.0, 1)?;
    let rhs_near = build_compare_cache(10.005, 999)?;
    let rhs_far = build_compare_cache(11.0, 999)?;

    let mut cmp = FNiagaraSimCacheCompare::default();
    cmp.compare(&lhs, &rhs_near)?;
    if cmp.compare(&lhs, &rhs_far).is_ok() {
        return Err("SimCacheCompare should fail when diff exceeds tolerance".to_string());
    }
    cmp.set_tolerance_by_name(&lhs, "Pos*", 2.0);
    cmp.compare(&lhs, &rhs_far)?;

    let exp_di = ndi_exp::UNiagaraDataInterfaceExport {
        gpu_allocation_mode: ndi_exp::ENDIExportGPUAllocationMode::PerParticle,
        gpu_allocation_per_particle_size: 2.0,
        ..ndi_exp::UNiagaraDataInterfaceExport::default()
    };
    let mut inst = ndi_exp::FNDIExportInstanceData::new(2);
    let mut handler = FRecordingExportHandler::default();
    if exp_di.compute_gpu_allocation_count(50, 80) != 80
        || inst.flush_post_simulate("Sys", &mut handler) != 0
        || handler.call_count != 0
    {
        return Err("Export DI empty flush or GPU cap mismatch".to_string());
    }
    let rec = ndi_exp::FBasicParticleData {
        position: [1.0, 2.0, 3.0],
        size: 5.0,
        velocity: [0.0, 0.0, 10.0],
    };
    let ignored = inst.export_data(false, rec);
    let ok1 = inst.export_data(true, rec);
    let ok2 = inst.export_data(true, rec);
    let capped = inst.export_data(true, rec);
    let flushed = inst.flush_post_simulate("NS_Sparks", &mut handler);
    if ignored || !ok1 || !ok2 || capped || flushed != 2 || handler.total_particles != 2 {
        return Err("Export DI conditional enqueue/cap/flush failed".to_string());
    }
    Ok(())
}

/// Verify ArrayDistributionInt alias sampling and StatelessModule_ShapeLocation primitives.
fn test_array_distribution_and_shape_location() -> Result<(), String> {
    let di = dist_int::UNiagaraDataInterfaceArrayDistributionInt::from_entries(vec![
        dist_int::FNDIDistributionIntArrayEntry {
            value: 10,
            weight: 0.0,
        },
        dist_int::FNDIDistributionIntArrayEntry {
            value: 20,
            weight: 1.0,
        },
        dist_int::FNDIDistributionIntArrayEntry {
            value: 30,
            weight: 99.0,
        },
    ]);
    if di.length() != 2 || di.get_last_index() != 1 || !di.is_valid_index(1) {
        return Err("ArrayDistributionInt zero-weight filtering failed".to_string());
    }
    let mut hits30 = 0usize;
    for i in 0..100 {
        let v = di.get_random_value((i as f32 + 0.5) / 100.0, ((i * 29) % 100) as f32 / 100.0);
        if v == 10 {
            return Err("Zero-weight entry was returned by ArrayDistributionInt".to_string());
        }
        if v == 30 {
            hits30 += 1;
        }
    }
    if hits30 < 90 {
        return Err(format!(
            "ArrayDistributionInt weight skew unexpected: {hits30}/100"
        ));
    }

    // Sphere restricted to +Z hemisphere flattened onto X=0 plane.
    let mut shape = shape_loc::UNiagaraStatelessModuleShapeLocation {
        shape_primitive: shape_loc::ENSMShapePrimitive::Sphere,
        sphere_radius: [10.0, 10.0],
        sphere_axes: shape_loc::FNiagaraStatelessShapeAxisMask {
            mask: shape_loc::FNiagaraStatelessShapeAxisMask::POS_Y
                | shape_loc::FNiagaraStatelessShapeAxisMask::NEG_Y
                | shape_loc::FNiagaraStatelessShapeAxisMask::POS_Z,
        },
        ..shape_loc::UNiagaraStatelessModuleShapeLocation::default()
    };
    let p_sphere = shape.sample_position([0.2, 0.3, 0.5]);
    let r = (p_sphere[0].powi(2) + p_sphere[1].powi(2) + p_sphere[2].powi(2)).sqrt();
    if p_sphere[0].abs() > 1e-5 || p_sphere[2] < 0.0 || (r - 10.0).abs() > 1e-4 {
        return Err("ShapeLocation Sphere half-space/flattening failed".to_string());
    }

    shape.shape_primitive = shape_loc::ENSMShapePrimitive::Ring;
    shape.ring_radius = 50.0;
    shape.disc_coverage = 0.0;
    let p_ring = shape.sample_position([0.25, 0.5, 0.0]);
    if (p_ring[1] - 50.0).abs() > 1e-4 || p_ring[2].abs() > 1e-6 {
        return Err("ShapeLocation Ring sampling failed".to_string());
    }
    Ok(())
}

/// Run all Batch 23 Islands, SimCacheCompare, Export, ArrayDistributionInt, and ShapeLocation tests.
pub fn run() -> Result<(), String> {
    test_data_channel_islands()?;
    test_sim_cache_compare_and_export_di()?;
    test_array_distribution_and_shape_location()?;
    Ok(())
}

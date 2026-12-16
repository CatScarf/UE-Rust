use std::sync::Arc;

use niagara::UNiagaraSystem;
use niagara::compiled_data::{ENiagaraSimTarget, FNiagaraDataSetCompiledData};
use niagara::niagara_component::{ENiagaraExecutionState, FNiagaraUserParameterValue};
use niagara::niagara_component_renderer_properties as comp_props;
use niagara::niagara_data_interface_int_render_target_2d as ndi_int_rt;
use niagara::niagara_data_interface_rw::FNDIGpuComputeDispatchArgsGenContext;
use niagara::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use niagara::niagara_renderer_readback as readback;
use niagara::niagara_stateless_compute_manager as stateless_mgr;
use niagara::niagara_stateless_emitter_instance::{
    FNiagaraStatelessEmitterConfig, FNiagaraStatelessEmitterInstance, FStatelessBurstSpec,
};
use niagara::niagara_system_instance_controller as ctrl;
use ue_core::transform::FTransform;

/// Verify IntRenderTarget2D atomics, dispatch dimensions, and ComponentRendererProperties.
fn test_int_rt_and_component_renderer_properties() -> Result<(), String> {
    let di = ndi_int_rt::UNiagaraDataInterfaceIntRenderTarget2D {
        size: [8, 4],
        ..ndi_int_rt::UNiagaraDataInterfaceIntRenderTarget2D::default()
    };
    let mut rt = di.init_per_instance_data();
    rt.clear(10);
    let prev_add = rt.atomic_add(2, 1, 5);
    let prev_min = rt.atomic_min(2, 1, 7);
    let prev_max = rt.atomic_max(2, 1, 20);
    let mut ctx = FNDIGpuComputeDispatchArgsGenContext::new(1, [8, 8, 1]);
    rt.get_dispatch_args(&mut ctx);
    if prev_add != Some(10)
        || prev_min != Some(15)
        || prev_max != Some(7)
        || rt.load_int(2, 1) != 20
        || ctx.dispatch_args.element_count != [8, 4, 1]
    {
        return Err("IntRenderTarget2D atomics or dispatch args failed".to_string());
    }

    let mut props = comp_props::UNiagaraComponentRendererProperties {
        component_type: "PointLightComponent".to_string(),
        component_count_limit: 8,
        ..comp_props::UNiagaraComponentRendererProperties::default()
    };
    props
        .property_bindings
        .push(comp_props::FNiagaraComponentPropertyBinding {
            attribute_name: "Particles.LightRadius".to_string(),
            property_name: "AttenuationRadius".to_string(),
            property_type: "float".to_string(),
            ..comp_props::FNiagaraComponentPropertyBinding::default()
        });
    let (_, runtime_props) = props.create_emitter_renderer();
    if !props.is_sim_target_supported(ENiagaraSimTarget::CPUSim)
        || props.is_sim_target_supported(ENiagaraSimTarget::GPUComputeSim)
        || !comp_props::UNiagaraComponentRendererProperties::is_convertible(
            "FLinearColor",
            "FColor",
        )
        || !props.has_property_binding("AttenuationRadius")
        || runtime_props.component_count_limit != 8
        || props.get_bound_attributes().len() != 3
    {
        return Err("ComponentRendererProperties conversion or wiring failed".to_string());
    }
    Ok(())
}

/// Verify SystemInstanceController warmup, revision staleness, solo access, and material overrides.
fn test_system_instance_controller() -> Result<(), String> {
    let sys = Arc::new(UNiagaraSystem::default());
    let mut controller = ctrl::FNiagaraSystemInstanceController::default();
    let params = ctrl::FNiagaraControllerInitParams {
        b_force_solo: true,
        warmup_tick_count: 3,
        warmup_tick_delta: 0.1,
        system_revision: 5,
        ..ctrl::FNiagaraControllerInitParams::default()
    };
    controller.initialize_without_component(
        77,
        sys,
        FTransform::identity(),
        [10.0, 0.0, 0.0],
        params,
    );
    controller.set_variable("Intensity", FNiagaraUserParameterValue::Float(2.5));
    controller.set_material_override(ctrl::FNiagaraMaterialOverride {
        renderer_index: 0,
        material_sub_index: 0,
        material_id: 9001,
    });
    let stepped = controller.advance_simulation(2, 0.05);
    if !controller.is_valid()
        || controller.is_built_against_stale_system(5)
        || !controller.is_built_against_stale_system(6)
        || controller.get_solo_system_instance().is_none()
        || stepped != 2
        || (controller.get_age() - 0.4).abs() > 1e-4
        || controller.get_variable("User.Intensity")
            != Some(&FNiagaraUserParameterValue::Float(2.5))
        || controller.get_material_override(0, 0) != Some(9001)
        || controller.get_used_materials() != vec![9001]
        || controller.get_actual_execution_state() != ENiagaraExecutionState::Active
    {
        return Err("SystemInstanceController lifecycle or overrides failed".to_string());
    }
    controller.release();
    if controller.is_valid() {
        return Err("SystemInstanceController did not clear instance on release".to_string());
    }
    Ok(())
}

/// Verify RendererReadback packed vertex round-trip and StatelessComputeManager buffer recycling.
fn test_renderer_readback_and_stateless_compute_manager() -> Result<(), String> {
    let mut capture = readback::FNiagaraRendererReadbackCapture::default();
    let params = readback::FNiagaraRendererReadbackParameters {
        export_num_tex_coords: 2,
        view_index_to_capture: Some(0),
        ..readback::FNiagaraRendererReadbackParameters::default()
    };
    capture.enqueue_readback(params);
    capture.begin_capture();
    let tri = [
        readback::FNiagaraReadbackVertex {
            position: [1.0, 2.0, 3.0],
            color: [0.5, 0.25, 0.75, 1.0],
            tangent_x: [1.0, 0.0, 0.0],
            tangent_y: [0.0, 1.0, 0.0],
            tangent_z: [0.0, 0.0, 1.0],
            tex_coords: vec![[0.1, 0.2], [0.3, 0.4]],
        },
        readback::FNiagaraReadbackVertex::default(),
        readback::FNiagaraReadbackVertex::default(),
    ];
    let ignored_view = capture.capture_mesh_batch(1, Some(55), &tri);
    let captured = capture.capture_mesh_batch(0, Some(55), &tri);
    capture.end_capture();
    let Some(res) = capture.complete_frame() else {
        return Err("RendererReadback returned no result".to_string());
    };
    if ignored_view
        || !captured
        || res.num_vertices != 3
        || res.sections.len() != 1
        || res.sections[0].material_id != Some(55)
        || res.get_position(0) != [1.0, 2.0, 3.0]
        || res.get_color(0) != [0.5, 0.25, 0.75, 1.0]
        || res.get_tex_coord(0, 1) != [0.3, 0.4]
    {
        return Err("RendererReadback packed vertex round-trip failed".to_string());
    }

    let mut cfg = FNiagaraStatelessEmitterConfig::default();
    cfg.bursts.push(FStatelessBurstSpec {
        spawn_time: 0.0,
        count: 12,
    });
    let mut stateless_em = FNiagaraStatelessEmitterInstance::new(cfg, 1234);
    stateless_em.tick(0.1);

    let compiled = Arc::new(FNiagaraDataSetCompiledData::new());
    let mut count_mgr = FNiagaraGPUInstanceCountManager::new();
    let mut mgr = stateless_mgr::FNiagaraStatelessComputeManager::default();
    mgr.on_pre_init_views();
    let active_n = mgr
        .get_data_buffer(0xABCD, 42, &compiled, &stateless_em, &mut count_mgr)
        .map_or(0, |b| b.get_num_instances());
    let deferred = mgr.on_pre_render(&mut count_mgr);
    if active_n != 12 || deferred != 1 || mgr.cache_counts() != (1, 0) {
        return Err("StatelessComputeManager first-frame allocation failed".to_string());
    }
    mgr.on_post_post_render(&mut count_mgr);
    if mgr.cache_counts() != (0, 1) || !count_mgr.has_entries_pending_free() {
        return Err("StatelessComputeManager post-render recycle failed".to_string());
    }
    // Second frame should reuse the free cache entry matching layout_hash 42.
    let reused_n = mgr
        .get_data_buffer(0xABCD, 42, &compiled, &stateless_em, &mut count_mgr)
        .map_or(0, |b| b.get_num_instances());
    if reused_n != 12 || mgr.cache_counts() != (1, 0) {
        return Err("StatelessComputeManager cache reuse failed".to_string());
    }
    Ok(())
}

/// Run all Batch 21 IntRT2D, ComponentRendererProperties, Controller, Readback, and StatelessCompute tests.
pub fn run() -> Result<(), String> {
    test_int_rt_and_component_renderer_properties()?;
    test_system_instance_controller()?;
    test_renderer_readback_and_stateless_compute_manager()?;
    niagara_types_compile_and_common::run()?;
    Ok(())
}

#[path = "niagara_types_compile_and_common.rs"]
mod niagara_types_compile_and_common;

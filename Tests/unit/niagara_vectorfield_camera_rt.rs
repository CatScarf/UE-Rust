use std::sync::Arc;

use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_data_channel::ETickingGroup;
use niagara::niagara_data_interface_camera as ndi_cam;
use niagara::niagara_data_interface_render_target_2d_array as ndi_rt2da;
use niagara::niagara_data_interface_render_target_cube as ndi_rtcube;
use niagara::niagara_data_interface_rw::FNDIGpuComputeDispatchArgsGenContext;
use niagara::niagara_data_interface_sim_cache_reader as ndi_sc;
use niagara::niagara_data_interface_vector_field as ndi_vf;
use niagara::niagara_sim_cache::{
    FNiagaraSimCacheCreateParameters, FSimCacheTransform, UNiagaraSimCache,
};

/// Verify VectorField trilinear sampling, ISPC parity test case, tiling wrap, and discrete load.
fn test_vector_field_data_interface() -> Result<(), String> {
    // Mirrors UE6 IspcTestNiagaraDataInterfaceVectorField: 10x10x10 filled with (5,6,7), bounds [10,50].
    let static_field = ndi_vf::FVectorFieldStatic::filled(
        [10, 10, 10],
        [10.0, 10.0, 10.0],
        [50.0, 50.0, 50.0],
        10.0,
        [5.0, 6.0, 7.0],
    );
    let di = ndi_vf::UNiagaraDataInterfaceVectorField {
        field: Some(static_field),
        b_tile_x: false,
        b_tile_y: true,
        b_tile_z: false,
    };
    let s = di.sample_vector_field([10.0, 10.0, 10.0]);
    let mut ox = [0.0f32; 2];
    let mut oy = [0.0f32; 2];
    let mut oz = [0.0f32; 2];
    di.sample_vector_field_batch(
        &[10.0, 30.0],
        &[10.0, 30.0],
        &[10.0, 30.0],
        &mut ox,
        &mut oy,
        &mut oz,
    );
    if (s[0] - 5.0).abs() > 1e-5
        || (s[1] - 6.0).abs() > 1e-5
        || (s[2] - 7.0).abs() > 1e-5
        || (ox[1] - 5.0).abs() > 1e-5
        || di.sampler_state_index() != 2
        || di.load_vector_field([9, 9, 9]) != [5.0, 6.0, 7.0]
        || di.load_vector_field([10, 0, 0]) != [0.0, 0.0, 0.0]
    {
        return Err("VectorField sampling/batch/load parity failed".to_string());
    }
    Ok(())
}

/// Verify SimCacheReader emitter binding, attribute reads, position rebasing, and ID lookup.
fn test_sim_cache_reader_data_interface() -> Result<(), String> {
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
        name: "Age".to_string(),
        type_name: "float".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 1,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.requires_persistent_ids = true;
    compiled.build_layout();
    let compiled_arc = Arc::new(compiled);

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::clone(&compiled_arc)), 1);
    if let Ok(buf) = ds.begin_simulate(true) {
        buf.allocate(2, false);
        buf.set_num_instances(2);
        if let Some(px) = buf.get_float_component_mut(0) {
            px[0] = 1.0f32.to_bits();
            px[1] = 2.0f32.to_bits();
        }
        if let Some(py) = buf.get_float_component_mut(1) {
            py[0] = 3.0f32.to_bits();
            py[1] = 4.0f32.to_bits();
        }
        if let Some(pz) = buf.get_float_component_mut(2) {
            pz[0] = 5.0f32.to_bits();
            pz[1] = 6.0f32.to_bits();
        }
        if let Some(age) = buf.get_float_component_mut(3) {
            age[0] = 0.25f32.to_bits();
            age[1] = 0.75f32.to_bits();
        }
        buf.get_id_table_mut().extend_from_slice(&[1, 0]);
        let _ = ds.end_simulate(true);
    }

    let mut cache = UNiagaraSimCache::default();
    let sys_compiled = FNiagaraDataSetCompiledData::new();
    cache.begin_write(
        "TestSys",
        FNiagaraSimCacheCreateParameters::create_for_debugging(),
        Some(&sys_compiled),
        &[("Sparks", &compiled_arc, false)],
    );
    let frame_xform = FSimCacheTransform {
        translation: [10.0, 0.0, 0.0],
        ..FSimCacheTransform::default()
    };
    cache.write_frame(0.0, 1, frame_xform, &[&ds])?;

    let reader_di = ndi_sc::UNiagaraDataInterfaceSimCacheReader {
        sim_cache: Some(Arc::new(cache)),
        emitter_binding: "Sparks".to_string(),
    };
    let target_xform = FSimCacheTransform {
        translation: [30.0, 0.0, 0.0],
        ..FSimCacheTransform::default()
    };
    let inst = reader_di.init_per_instance_data(target_xform);
    let age1 = inst.get_instance_float(0, 1, "Age");
    let pos0_rebased = inst.get_instance_position(0, 0, "Position", true);
    if inst.get_num_frames() != 1
        || inst.get_num_emitters() != 1
        || inst.get_emitter_index() != 0
        || inst.get_num_instances(0) != 2
        || age1 != Some(0.75)
        || pos0_rebased != Some([21.0, 3.0, 5.0])
        || inst.get_instance_index_from_id(0, 0) != 1
    {
        return Err("SimCacheReader instance query or rebasing failed".to_string());
    }
    Ok(())
}

/// Verify Camera DI MPSC distance sorting, closest-N mask, basis vectors, and RT2DArray/Cube.
fn test_camera_and_render_target_interfaces() -> Result<(), String> {
    let cam_di = ndi_cam::UNiagaraDataInterfaceCamera::default();
    if cam_di.calculate_tick_group(true) != ETickingGroup::PostUpdateWork
        || cam_di.calculate_tick_group(false) != ETickingGroup::PrePhysics
    {
        return Err("Camera DI tick group selection failed".to_string());
    }

    let mut cam = ndi_cam::FCameraDataInterfaceInstanceData::default();
    cam.camera_location = [0.0, 0.0, 0.0];
    cam.camera_rotation_deg = [0.0, 90.0, 0.0];
    let props = cam.get_camera_properties();
    if props.forward[1].abs() < 0.99 || props.up[2] < 0.99 {
        return Err("Camera DI rotation basis computation failed".to_string());
    }
    let ids = [
        ndi_cam::FCameraParticleId {
            index: 0,
            acquire_tag: 1,
        },
        ndi_cam::FCameraParticleId {
            index: 1,
            acquire_tag: 1,
        },
        ndi_cam::FCameraParticleId {
            index: 2,
            acquire_tag: 1,
        },
    ];
    let positions = [[50.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
    cam.calculate_particle_distances(&ids, &positions);
    cam.per_instance_tick();
    let mask = cam.get_closest_particles(&ids, 2);
    if mask != vec![false, true, true] {
        return Err("Camera DI closest-particles sort mask mismatch".to_string());
    }

    let rt_arr_di = ndi_rt2da::UNiagaraDataInterfaceRenderTarget2DArray {
        size: [4, 4, 2],
        ..ndi_rt2da::UNiagaraDataInterfaceRenderTarget2DArray::default()
    };
    let mut rt_arr = rt_arr_di.init_per_instance_data();
    let mut ctx = FNDIGpuComputeDispatchArgsGenContext::new(1, [8, 8, 1]);
    rt_arr.get_dispatch_args(&mut ctx);
    let stored = rt_arr.store_texel(1, 2, 1, [0.2, 0.4, 0.6, 1.0]);
    let loaded = rt_arr.load_texel(1, 2, 1);
    if !stored
        || rt_arr.get_num_mip_levels() != 3
        || ctx.dispatch_args.element_count != [4, 4, 2]
        || loaded != [0.2, 0.4, 0.6, 1.0]
    {
        return Err("RenderTarget2DArray store/load/dispatch failed".to_string());
    }

    let rt_cube_di = ndi_rtcube::UNiagaraDataInterfaceRenderTargetCube {
        size: 4,
        ..ndi_rtcube::UNiagaraDataInterfaceRenderTargetCube::default()
    };
    let mut rt_cube = rt_cube_di.init_per_instance_data();
    rt_cube.get_dispatch_args(&mut ctx);
    for y in 0..4 {
        for x in 0..4 {
            let _ = rt_cube.store_face_texel(0, x, y, [1.0, 0.5, 0.25, 1.0]);
        }
    }
    let sample_px = rt_cube.sample_direction([1.0, 0.0, 0.0]);
    if ctx.dispatch_args.element_count != [4, 4, 6]
        || (sample_px[0] - 1.0).abs() > 1e-5
        || (sample_px[1] - 0.5).abs() > 1e-5
    {
        return Err("RenderTargetCube face sampling or dispatch failed".to_string());
    }
    Ok(())
}

/// Run all VectorField, SimCacheReader, Camera, RenderTarget2DArray, and RenderTargetCube tests.
pub fn run() -> Result<(), String> {
    test_vector_field_data_interface()?;
    test_sim_cache_reader_data_interface()?;
    test_camera_and_render_target_interfaces()?;
    niagara_readback_and_controller::run()?;
    Ok(())
}

#[path = "niagara_readback_and_controller.rs"]
mod niagara_readback_and_controller;

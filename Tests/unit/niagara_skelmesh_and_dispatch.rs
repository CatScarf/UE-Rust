use std::f32::consts::TAU;

use niagara::ndi_skeletal_mesh_bone_sampling as skel_bone;
use niagara::ndi_skeletal_mesh_triangle_sampling as skel_tri;
use niagara::ndi_skeletal_mesh_vertex_sampling as skel_vtx;
use niagara::niagara_data_channel::ETickingGroup;
use niagara::niagara_data_interface_rw::FNiagaraSimStageDispatchArgs;
use niagara::niagara_generated_data_audio_sampling as audio_gen;
use niagara::niagara_gpu_compute_dispatch as gpu_disp;
use niagara::niagara_gpu_instance_count_manager::ENiagaraGpuComputeTickStage;

/// Verify skeletal-mesh alias-table area weighting, filtered regions, and skinned triangle velocity.
fn test_skeletal_mesh_triangle_sampling() -> Result<(), String> {
    let mut mesh = skel_tri::FSkeletalMeshTriangleData {
        indices: vec![0, 1, 2, 3, 4, 5],
        bind_positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
        bind_normals: vec![[0.0, 0.0, 1.0]; 6],
        bind_tangents: vec![[1.0, 0.0, 0.0]; 6],
        curr_positions: vec![
            [0.0, 0.0, 2.0],
            [1.0, 0.0, 2.0],
            [0.0, 1.0, 2.0],
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
        prev_positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
        colors: vec![
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ],
        uv_sets: vec![vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
        ]],
        regions: vec![skel_tri::FSkeletalMeshSamplingRegionBuiltData {
            triangle_indices: vec![3],
            area_weighted_sampler: skel_tri::FAreaWeightedTriangleSampler::default(),
        }],
        ..skel_tri::FSkeletalMeshTriangleData::default()
    };
    mesh.build_area_samplers();

    if mesh.get_triangle_count() != 2
        || (mesh.triangle_area(0) - 0.5).abs() > 1e-5
        || (mesh.triangle_area(1) - 50.0).abs() > 1e-4
    {
        return Err("SkeletalMesh triangle area computation mismatch".to_string());
    }

    let mut tri1_hits = 0usize;
    for i in 0..100 {
        let r0 = (i as f32 + 0.5) / 100.0;
        let r1 = ((i * 37) % 100) as f32 / 100.0;
        let coord = mesh.random_triangle(true, r0, r1, 0.25, 0.5);
        if !mesh.is_valid_tri_coord(coord) {
            return Err("Sampled triangle coordinate invalid".to_string());
        }
        if coord.tri == 1 {
            tri1_hits += 1;
        }
    }
    if tri1_hits < 90 {
        return Err(format!(
            "Area-weighted sampling skew unexpected: {tri1_hits}/100"
        ));
    }

    let coord0 = skel_tri::FMeshTriCoordinate {
        tri: 0,
        bary_coord: [0.5, 0.25, 0.25],
    };
    let skinned = mesh.get_skinned_triangle_data_interpolated(coord0, 0.5, 10.0);
    let col = mesh.get_tri_color(coord0);
    let filt = mesh.random_filtered_triangle(true, skel_tri::FSkeletalMeshRandomDraws::default());
    if (skinned.position[2] - 1.0).abs() > 1e-5
        || (skinned.velocity[2] - 20.0).abs() > 1e-5
        || (col[0] - 0.5).abs() > 1e-5
        || (col[1] - 0.25).abs() > 1e-5
        || filt.tri != 1
        || mesh.get_filtered_triangle_count() != 1
        || mesh.get_filtered_triangle_at(0) != 1
    {
        return Err("SkeletalMesh skinned/filtered triangle sampling failed".to_string());
    }
    Ok(())
}

/// Verify skeletal-mesh bone filtering, excluded bone skip, socket composition, and vertex LBS.
fn test_skeletal_mesh_bone_and_vertex_sampling() -> Result<(), String> {
    let mut bones = skel_bone::FSkeletalMeshBoneSampler {
        curr_bones: vec![
            skel_bone::FSkelMeshBoneTransform {
                position: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                parent_index: -1,
            },
            skel_bone::FSkelMeshBoneTransform {
                position: [10.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [2.0, 2.0, 2.0],
                parent_index: 0,
            },
            skel_bone::FSkelMeshBoneTransform {
                position: [20.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                parent_index: 1,
            },
        ],
        prev_bones: vec![
            skel_bone::FSkelMeshBoneTransform::default(),
            skel_bone::FSkelMeshBoneTransform {
                position: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [2.0, 2.0, 2.0],
                parent_index: 0,
            },
            skel_bone::FSkelMeshBoneTransform::default(),
        ],
        filtered_sockets: vec![skel_bone::FSkelMeshSocketDescriptor {
            name: "HandSocket".to_string(),
            bone_index: 1,
            relative_position: [5.0, 0.0, 0.0],
            relative_rotation: [0.0, 0.0, 0.0, 1.0],
            relative_scale: [1.0, 1.0, 1.0],
        }],
        component_world_position: [100.0, 0.0, 0.0],
        component_world_rotation: [0.0, 0.0, 0.0, 1.0],
        component_world_scale: [1.0, 1.0, 1.0],
        ..skel_bone::FSkeletalMeshBoneSampler::default()
    };
    bones.configure_filters(&[1], 0);
    let sock_ws = bones.get_filtered_socket_transform(0, true);
    let interp_bone = bones.get_skinned_bone_data_interpolated(1, 0.5, 10.0, false);
    if bones.get_filtered_bone_count() != 1
        || bones.get_filtered_bone_at(0) != 1
        || bones.get_unfiltered_bone_count() != 1
        || bones.get_unfiltered_bone_at(0) != 2
        || bones.random_bone(0.0) == 0
        || (sock_ws.position[0] - 120.0).abs() > 1e-5
        || (interp_bone.position[0] - 5.0).abs() > 1e-5
        || (interp_bone.velocity[0] - 100.0).abs() > 1e-5
    {
        return Err("SkeletalMesh bone/socket sampling failed".to_string());
    }

    let mut m0 = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut m1 = m0;
    m0[3][0] = 10.0;
    m1[3][0] = 30.0;
    let mut prev_m0 = m0;
    let mut prev_m1 = m1;
    prev_m0[3][0] = 0.0;
    prev_m1[3][0] = 0.0;

    let vsampler = skel_vtx::FSkeletalMeshVertexSampler {
        vertices: vec![skel_vtx::FSkelMeshVertex {
            position: [1.0, 0.0, 0.0],
            influence: skel_vtx::FSkelMeshVertexInfluence {
                bone_indices: [0, 1, 0, 0],
                bone_weights: [0.5, 0.5, 0.0, 0.0],
            },
            uvs: vec![[0.25, 0.75]],
            ..skel_vtx::FSkelMeshVertex::default()
        }],
        filtered_vertices: vec![0],
        curr_bone_matrices: vec![m0, m1],
        prev_bone_matrices: vec![prev_m0, prev_m1],
    };
    let v_skinned = vsampler.get_skinned_vertex_data_interpolated(0, 1.0, 2.0);
    if (v_skinned.position[0] - 21.0).abs() > 1e-5
        || (v_skinned.velocity[0] - 40.0).abs() > 1e-5
        || vsampler.get_vertex_uv(0, 0) != [0.25, 0.75]
    {
        return Err("SkeletalMesh vertex LBS sampling failed".to_string());
    }
    Ok(())
}

/// Verify shared audio sampling channel stripping, FFT sizing, CQT spectrum peak, and GPU dispatch.
fn test_audio_sampling_and_gpu_dispatch() -> Result<(), String> {
    if audio_gen::compute_log2_fft_size(20.0, 48_000.0, 4.0) != 13
        || audio_gen::compute_log2_fft_size(4000.0, 48_000.0, 1.0) != 8
    {
        return Err("AudioSampling log2 FFT sizing mismatch".to_string());
    }

    let registry = audio_gen::FNDIAudioGeneratedData::default();
    let key = audio_gen::FNDIAudioResourceKey {
        submix_id: 99,
        audio_resampling_resolution: 16,
        spectrum_sampling_resolution: 16,
        max_channel_count: 1,
        minimum_frequency: 100.0,
        maximum_frequency: 1600.0,
        noise_floor_db: -60.0,
        b_resample_audio: true,
        b_generate_spectrum: true,
        ..audio_gen::FNDIAudioResourceKey::default()
    };
    let usage = audio_gen::FNDIAudioSharedResourceUsage {
        audio_usage: audio_gen::EAudioBufferUsage::CpuOnly,
        spectrum_usage: audio_gen::ESpectrumBufferUsage::Both,
    };
    let r1 = registry.get_shared_resource(usage, key.clone());
    let r2 = registry.get_shared_resource(usage, key);
    if registry.resource_count() != 1 {
        return Err("Shared audio resource deduplication failed".to_string());
    }

    let sr = 16_000;
    let frames = 256usize;
    let mut stereo = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let s = (TAU * 400.0 * (i as f32) / (sr as f32)).sin();
        stereo.push(s);
        stereo.push(0.0);
    }
    r1.write().push_submix_buffer(&stereo, 2, sr);
    registry.tick(ETickingGroup::PrePhysics);

    {
        let guard = r2.read();
        let (ch, res, wave) = guard.read_audio_buffer();
        let (sch, bands, spec) = guard.read_spectrum_buffer();
        let peak_band = spec
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(idx, _)| idx);
        if (ch, res, wave.len()) != (1, 16, 16)
            || (sch, bands) != (1, 16)
            || !(7..=9).contains(&peak_band)
        {
            return Err(format!(
                "AudioSampling spectrum peak mismatch: band {peak_band}"
            ));
        }
    }

    r1.write().unregister_user(usage);
    r2.write().unregister_user(usage);
    registry.tick(ETickingGroup::PrePhysics);
    if registry.resource_count() != 0 {
        return Err("Unused shared audio resource was not pruned".to_string());
    }

    let mut dispatch = gpu_disp::FNiagaraGpuComputeDispatch::default();
    dispatch.add_gpu_compute_proxy(gpu_disp::FNiagaraGpuComputeProxyEntry {
        proxy_id: 101,
        tick_stage: ENiagaraGpuComputeTickStage::PreInitViews,
        b_requires_global_distance_field: true,
        b_requires_depth_buffer: true,
        count_buffer_estimate: 4,
        ..gpu_disp::FNiagaraGpuComputeProxyEntry::default()
    });
    let off = dispatch.count_manager.acquire_entry();
    let queued = dispatch.queue_proxy_tick(gpu_disp::FNiagaraQueuedGpuTick {
        proxy_id: 101,
        b_reset: true,
        count_buffer_offset: off,
        stages: vec![
            FNiagaraSimStageDispatchArgs {
                element_count: [128, 1, 1],
                ..FNiagaraSimStageDispatchArgs::default()
            },
            FNiagaraSimStageDispatchArgs {
                element_count: [64, 1, 1],
                ..FNiagaraSimStageDispatchArgs::default()
            },
        ],
    });
    let flushed = dispatch.process_pending_ticks_flush(true, 3);
    if !dispatch.uses_global_distance_field()
        || !dispatch.uses_depth_buffer()
        || !queued
        || flushed != 2
        || !dispatch.remove_gpu_compute_proxy(101)
        || dispatch.uses_global_distance_field()
    {
        return Err("NiagaraGpuComputeDispatch batching or feature tracking failed".to_string());
    }
    Ok(())
}

/// Run all SkeletalMesh Triangle/Bone/Vertex sampling, AudioSampling, and GPU dispatch tests.
pub fn run() -> Result<(), String> {
    test_skeletal_mesh_triangle_sampling()?;
    test_skeletal_mesh_bone_and_vertex_sampling()?;
    test_audio_sampling_and_gpu_dispatch()?;
    niagara_vectorfield_camera_rt::run()?;
    Ok(())
}

#[path = "niagara_vectorfield_camera_rt.rs"]
mod niagara_vectorfield_camera_rt;

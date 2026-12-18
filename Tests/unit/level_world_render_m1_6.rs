use std::collections::BTreeMap;
use ue_core::transform::{FQuat, FTransform};
use ue_engine::canvas_render_target_2d::{UCanvas, UCanvasRenderTarget2D};
use ue_engine::data_layer_asset::EDataLayerType;
use ue_engine::data_layer_instance::{EDataLayerRuntimeState, UDataLayerInstance};
use ue_engine::data_layer_manager::UDataLayerManager;
use ue_engine::kismet_rendering::UKismetRenderingLibrary;
use ue_engine::level_streaming::{
    ALevelStreamingVolume, ELevelStreamingState, EStreamingVolumeUsage, ULevelStreaming,
};
use ue_engine::material_compiler::{EBlendMode, FMaterialProgram};
use ue_engine::partition::{FWorldPartitionActorDesc, UWorldPartition};
use ue_engine::post_process_volume::FVolumeBounds;
use ue_engine::scene_capture_component_2d::{
    ECameraProjectionMode, ESceneCaptureCompositeMode, USceneCaptureComponent2D,
};
use ue_engine::texture_render_target::UTextureRenderTarget;
use ue_engine::texture_render_target_2d::{
    ETextureAddress, ETextureRenderTargetFormat, UTextureRenderTarget2D,
};
use ue_engine::world_data_layers::AWorldDataLayers;
use ue_engine::world_partition_runtime_hash::{
    EStreamingSourceTargetState, EWorldPartitionRuntimeCellState, FWorldPartitionStreamingSource,
};
use ue_engine::world_partition_runtime_hash_set::{
    ERuntimePartitionKind, FRuntimePartitionDesc, UWorldPartitionRuntimeHashSet,
};

/// Verify UTextureRenderTarget2D format sizes, mip chains, channel masking, and wrap filtering.
pub fn render_target_resource() -> Result<(), String> {
    assert_eq!(ETextureRenderTargetFormat::RtfR8.bytes_per_pixel(), 1);
    assert_eq!(ETextureRenderTargetFormat::RtfRgba8.bytes_per_pixel(), 4);
    assert_eq!(ETextureRenderTargetFormat::RtfRgba16f.bytes_per_pixel(), 8);
    assert_eq!(ETextureRenderTargetFormat::RtfRgba32f.bytes_per_pixel(), 16);
    assert!(ETextureRenderTargetFormat::RtfRgba16f.is_float());
    assert!(!ETextureRenderTargetFormat::RtfRgba8Srgb.is_float());

    let mut rt = UTextureRenderTarget2D::create(
        16,
        16,
        ETextureRenderTargetFormat::RtfRgba16f,
        [0.25, 0.5, 0.75, 1.0],
        true,
        true,
    )?;
    assert_eq!(rt.calc_memory_bytes(), 16 * 16 * 8);
    let base = UTextureRenderTarget::default();
    assert!((base.display_gamma(true) - 1.0).abs() < 1e-6);
    assert!((base.display_gamma(false) - 2.2).abs() < 1e-6);

    let res = rt.resource.as_mut().ok_or("Missing RT resource")?;
    assert_eq!(res.num_mips, 5);
    assert_eq!(res.mips.len(), 4);
    res.address_x = ETextureAddress::Clamp;
    res.address_y = ETextureAddress::Mirror;
    res.set_pixel(0, 0, [1.0, 0.0, 0.0, 1.0]);
    res.update_mips();
    assert!((res.mips[0][0][0] - (1.0 + 0.75) * 0.25).abs() < 1e-4);
    assert!((res.sample_bilinear([-0.5, 0.0])[0] - 1.0).abs() < 1e-4);
    assert_eq!(res.to_rgba16f().len(), 16 * 16 * 8);
    assert_eq!(res.to_rgba8().len(), 16 * 16 * 4);

    UKismetRenderingLibrary::resize_render_target_2d(&mut rt, 8, 8)?;
    assert_eq!(rt.calc_memory_bytes(), 8 * 8 * 8);
    UKismetRenderingLibrary::release_render_target_2d(&mut rt);
    assert!(UKismetRenderingLibrary::clear_render_target_2d(&mut rt, [0.; 4]).is_err());
    Ok(())
}

/// Verify UCanvasRenderTarget2D quad rotation, pivot mapping, and Kismet material drawing.
pub fn canvas_and_kismet_draw() -> Result<(), String> {
    let mut crt = UCanvasRenderTarget2D::create_canvas_render_target_2d(16, 16)?;
    assert_eq!(crt.get_size(), (16, 16));
    crt.update_resource_with_callback(7, |canvas: &mut UCanvas, target, w, h| {
        assert_eq!((w, h), (16, 16));
        canvas.k2_draw_material(
            target,
            [2., 2.],
            [8., 8.],
            [0., 0.],
            [1., 1.],
            0.,
            [0.5, 0.5],
            |uv| [uv[0], uv[1], 0.5, 1.0],
        )
    })?;
    let px = crt
        .render_target
        .resource
        .as_ref()
        .ok_or("Missing CRT")?
        .get_pixel(6, 6);
    assert!((px[0] - 0.5625).abs() < 1e-4 && (px[2] - 0.5).abs() < 1e-6);

    let mut target = UKismetRenderingLibrary::create_render_target_2d(
        8,
        8,
        ETextureRenderTargetFormat::RtfRgba16f,
        [0.1, 0.2, 0.3, 1.0],
        false,
        false,
    )?;
    let mut add_prog = FMaterialProgram {
        blend: EBlendMode::Additive,
        color: 0,
        instructions: vec![[0., 0.4, 0.3, 0.2]],
        ..FMaterialProgram::default()
    };
    add_prog.emissive_output = Some(0);
    UKismetRenderingLibrary::draw_material_to_render_target(
        &mut target,
        &add_prog,
        &BTreeMap::new(),
        &BTreeMap::new(),
        0.,
    )?;
    let out = target
        .resource
        .as_ref()
        .ok_or("Missing draw target")?
        .get_pixel(3, 3);
    assert!(
        (out[0] - 0.5).abs() < 1e-5 && (out[1] - 0.5).abs() < 1e-5 && (out[2] - 0.5).abs() < 1e-5
    );
    Ok(())
}

/// Verify SceneCaptureComponent2D perspective/ortho ray generation and composite blending.
pub fn scene_capture_projection_and_blend() -> Result<(), String> {
    let mut rt = UTextureRenderTarget2D::create(
        8,
        8,
        ETextureRenderTargetFormat::RtfRgba16f,
        [0.2, 0.4, 0.6, 0.5],
        false,
        false,
    )?;
    let cap = USceneCaptureComponent2D {
        projection_type: ECameraProjectionMode::Perspective,
        fov_angle: 90.,
        overscan: 0.1,
        composite_mode: ESceneCaptureCompositeMode::Additive,
        ..USceneCaptureComponent2D::default()
    };
    let view = cap.capture_view(FTransform::identity(), &rt);
    assert!((view.aspect - 1.0).abs() < 1e-6);
    assert!((view.fov_degrees - 99.0).abs() < 1e-4);
    cap.capture_scene(FTransform::identity(), &mut rt, |_orig, dir| {
        assert!((dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2] - 1.0).abs() < 1e-5);
        [0.3, 0.1, 0.2, 0.8]
    })?;
    let p = rt
        .resource
        .as_ref()
        .ok_or("Missing capture RT")?
        .get_pixel(4, 4);
    assert!((p[0] - 0.5).abs() < 1e-5 && (p[1] - 0.5).abs() < 1e-5 && (p[3] - 0.8).abs() < 1e-5);

    let ortho = USceneCaptureComponent2D {
        projection_type: ECameraProjectionMode::Orthographic,
        ortho_width: 200.,
        composite_mode: ESceneCaptureCompositeMode::Composite,
        ..USceneCaptureComponent2D::default()
    };
    ortho.capture_scene(FTransform::identity(), &mut rt, |_orig, _dir| {
        [0.1, 0.1, 0.1, 0.5]
    })?;
    let cp = rt
        .resource
        .as_ref()
        .ok_or("Missing ortho RT")?
        .get_pixel(2, 2);
    assert!((cp[0] - 0.35).abs() < 1e-4);
    Ok(())
}

/// Verify LevelStreamingVolume policies and dynamic LoadStreamLevel state transitions.
pub fn level_streaming_and_volumes() -> Result<(), String> {
    let vol = ALevelStreamingVolume {
        export: 10,
        label: "StreamVol".into(),
        streaming_level_names: vec!["SubA".into()],
        usage: EStreamingVolumeUsage::LoadingAndVisibility,
        editor_previs_only: false,
        disabled: false,
        bounds: Some(FVolumeBounds {
            center: [100., 0., 0.],
            orientation: FQuat([0., 0., 0., 1.]),
            extent: [50., 50., 50.],
            size: 1_000_000.,
        }),
        transform: FTransform::identity(),
    };
    let mut levels = vec![
        ULevelStreaming {
            object_name: "AlwaysSky".into(),
            is_always_loaded: true,
            world_asset: "/Game/Maps/Sky".into(),
            ..ULevelStreaming::default()
        },
        ULevelStreaming {
            object_name: "DynA".into(),
            world_asset: "/Game/Maps/SubA".into(),
            editor_streaming_volumes: vec![10],
            ..ULevelStreaming::default()
        },
        ULevelStreaming {
            object_name: "DynB".into(),
            world_asset: "/Game/Maps/SubB".into(),
            ..ULevelStreaming::default()
        },
    ];
    ULevelStreaming::evaluate_streaming(&mut levels, std::slice::from_ref(&vol), &[[0., 0., 0.]]);
    assert!(levels[0].should_be_visible);
    assert!(!levels[1].should_be_loaded);
    ULevelStreaming::evaluate_streaming(&mut levels, &[vol], &[[110., 0., 0.]]);
    assert_eq!(levels[1].current_state, ELevelStreamingState::LoadedVisible);
    assert!(ULevelStreaming::load_stream_level(
        &mut levels,
        "SubB",
        false
    ));
    assert_eq!(
        levels[2].current_state,
        ELevelStreamingState::LoadedNotVisible
    );
    Ok(())
}

/// Verify DataLayerManager runtime toggling, Editor-layer rejection, and parent clamping.
pub fn data_layer_hierarchy_and_visibility() -> Result<(), String> {
    let wdl = AWorldDataLayers {
        instances: vec![
            UDataLayerInstance {
                object_name: "ParentDL".into(),
                asset_path: Some("/Game/DL_Parent".into()),
                data_layer_type: EDataLayerType::Runtime,
                initial_runtime_state: EDataLayerRuntimeState::Loaded,
                runtime_state: EDataLayerRuntimeState::Loaded,
                effective_runtime_state: EDataLayerRuntimeState::Loaded,
                ..UDataLayerInstance::default()
            },
            UDataLayerInstance {
                object_name: "ChildDL".into(),
                asset_path: Some("/Game/DL_Child".into()),
                data_layer_type: EDataLayerType::Runtime,
                initial_runtime_state: EDataLayerRuntimeState::Activated,
                runtime_state: EDataLayerRuntimeState::Activated,
                effective_runtime_state: EDataLayerRuntimeState::Activated,
                parent_name: Some("ParentDL".into()),
                ..UDataLayerInstance::default()
            },
            UDataLayerInstance {
                object_name: "EditorDL".into(),
                asset_path: Some("/Game/DL_Editor".into()),
                data_layer_type: EDataLayerType::Editor,
                is_initially_visible: true,
                ..UDataLayerInstance::default()
            },
        ],
        epoch: 0,
    };
    let mut mgr = UDataLayerManager::from_world_data_layers(wdl);
    mgr.world_data_layers.resolve_effective_states();
    assert_eq!(
        mgr.get_effective_runtime_state("/Game/DL_Child"),
        EDataLayerRuntimeState::Loaded
    );
    assert!(!mgr.is_actor_visible(&["/Game/DL_Child".into()]));
    assert!(!mgr.set_data_layer_runtime_state(
        "/Game/DL_Editor",
        EDataLayerRuntimeState::Activated,
        false
    )?);
    assert!(mgr.set_data_layer_runtime_state(
        "ParentDL",
        EDataLayerRuntimeState::Activated,
        false
    )?);
    assert_eq!(
        mgr.get_effective_runtime_state("ChildDL"),
        EDataLayerRuntimeState::Activated
    );
    assert!(mgr.is_actor_visible(&["/Game/DL_Child".into()]));
    Ok(())
}

/// Verify WorldPartitionRuntimeHashSet 2D/3D cell placement, range queries, and DataLayer gating.
pub fn world_partition_runtime_hash_set() -> Result<(), String> {
    let mut wp = UWorldPartition {
        actors: vec![
            FWorldPartitionActorDesc {
                guid: [1; 4],
                class: "StaticMeshActor".into(),
                label: "Near".into(),
                relative: FTransform {
                    translation: [100., 0., 0.],
                    ..FTransform::identity()
                },
                runtime: None,
                editor: None,
                parent: [0; 4],
                folder: [0; 4],
                absolute: [false; 3],
                is_spatially_loaded: true,
                runtime_grid: Some("MainPartition".into()),
                data_layers: Vec::new(),
            },
            FWorldPartitionActorDesc {
                guid: [2; 4],
                class: "StaticMeshActor".into(),
                label: "Far".into(),
                relative: FTransform {
                    translation: [50000., 0., 0.],
                    ..FTransform::identity()
                },
                runtime: None,
                editor: None,
                parent: [0; 4],
                folder: [0; 4],
                absolute: [false; 3],
                is_spatially_loaded: true,
                runtime_grid: Some("MainPartition".into()),
                data_layers: Vec::new(),
            },
            FWorldPartitionActorDesc {
                guid: [3; 4],
                class: "StaticMeshActor".into(),
                label: "Always".into(),
                relative: FTransform::identity(),
                runtime: None,
                editor: None,
                parent: [0; 4],
                folder: [0; 4],
                absolute: [false; 3],
                is_spatially_loaded: false,
                runtime_grid: None,
                data_layers: Vec::new(),
            },
        ],
        transforms: vec![
            FTransform {
                translation: [100., 0., 0.],
                ..FTransform::identity()
            },
            FTransform {
                translation: [50000., 0., 0.],
                ..FTransform::identity()
            },
            FTransform::identity(),
        ],
        ..UWorldPartition::default()
    };
    let _ = &mut wp;
    let mut hash = UWorldPartitionRuntimeHashSet {
        partitions: vec![FRuntimePartitionDesc {
            name: "MainPartition".into(),
            kind: ERuntimePartitionKind::LHGrid,
            cell_size: 1000,
            loading_range: 600.,
            is_2d: true,
            hlod_index: None,
            client_only_visible: false,
        }],
        cells: Vec::new(),
    };
    hash.build_cells(&wp);
    assert_eq!(hash.cells.len(), 3);
    let src = [FWorldPartitionStreamingSource {
        name: "Player".into(),
        location: [0., 0., 9000.],
        target_state: EStreamingSourceTargetState::Activated,
        blocking_source: false,
        priority: 0,
    }];
    let snap = hash.query_streaming(&src, None, &wp);
    assert_eq!(snap.activated_cells, 2);
    assert_eq!(snap.unloaded_cells, 1);
    assert!(snap.visible_actors.contains(&0));
    assert!(!snap.visible_actors.contains(&1));
    assert!(snap.visible_actors.contains(&2));
    assert_eq!(
        hash.cells
            .iter()
            .filter(|c| c.state == EWorldPartitionRuntimeCellState::Activated)
            .count(),
        2
    );
    Ok(())
}

/// Run all M1.6 batch 7B render target, streaming, DataLayer, and WorldPartition checks.
pub fn run() -> Result<(), String> {
    render_target_resource()?;
    canvas_and_kismet_draw()?;
    scene_capture_projection_and_blend()?;
    level_streaming_and_volumes()?;
    data_layer_hierarchy_and_visibility()?;
    world_partition_runtime_hash_set()?;
    Ok(())
}

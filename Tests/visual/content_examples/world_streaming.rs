use std::path::Path;
use ue_engine::UWorld;
use ue_engine::blueprint_generated_class::FLevelScriptBindings;
use ue_engine::material_input::FMaterialGraph;
use ue_engine::texture_render_target_2d::UTextureRenderTarget2D;
use ue_engine::world_partition_runtime_hash::{
    EStreamingSourceTargetState, FWorldPartitionStreamingSource,
};

pub const RENDER_TO_TARGET_MAP: &str = "/Game/Maps/Blueprint/Blueprint_RenderToTarget";
pub const LEVEL_STREAMING_MAP: &str = "/Game/Maps/Level/Level_Streaming";
pub const DATA_LAYERS_MAP: &str = "/Game/Maps/Level/Level_DataLayers";
pub const WP_STREAMING_MAP: &str = "/Game/Maps/Level/Level_WorldPartitionStreaming";

/// Exercise RT assets, ConstructionScript baking, and HeightSim ping-pong in Blueprint_RenderToTarget.
pub fn run_render_to_target(content: &Path, world: &mut UWorld) -> Result<(), String> {
    let mounts = ue_core::paths::FContentMounts::read(content)
        .map_err(|e| format!("RT showcase mounts: {e}"))?;
    for mat_path in [
        "/Game/ExampleContent/Blueprint_RenderToTarget/Materials/HeightSim",
        "/Game/ExampleContent/Blueprint_RenderToTarget/Materials/ComputeNormal",
    ] {
        let file = mounts
            .resolve(mat_path)?
            .ok_or_else(|| format!("Missing {mat_path}"))?;
        let program = FMaterialGraph::load_program(&file, Some(mat_path), |n| mounts.resolve(n))?;
        if program.texture_parameters.is_empty() {
            return Err(format!("Missing dynamic texture parameters in {mat_path}"));
        }
    }
    for rt_path in [
        "/Game/ExampleContent/Blueprint_RenderToTarget/RenderTargets/Height0",
        "/Game/ExampleContent/Blueprint_RenderToTarget/RenderTargets/HeightfieldNormal",
    ] {
        let file = mounts.resolve(rt_path)?.ok_or("Missing RT")?;
        let rt = UTextureRenderTarget2D::read(
            &std::fs::read(&file).map_err(|e| format!("{rt_path}: {e}"))?,
        )?;
        if (rt.size_x, rt.size_y) != (256, 256) {
            return Err(format!(
                "Unexpected RT size on {rt_path}: {}x{}",
                rt.size_x, rt.size_y
            ));
        }
    }

    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_RenderToTarget.umap"))
        .map_err(|e| format!("Read RenderToTarget map: {e}"))?;
    let pkg = core_uobject::package::FPackage::read(&bytes)?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing RenderToTarget partition")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing persistent level")?;
    let mut target_ids = Vec::new();
    let (mut tc_id, mut hp_id, mut ws_id) = (None, None, None);
    for &id in &level.actor_exports {
        let exp = pkg.exports.get(id as usize - 1).ok_or("Missing export")?;
        match pkg.object(exp.class).unwrap_or("") {
            "TextureCreator_C" => {
                tc_id = Some(id);
                target_ids.push(id);
            }
            "HeightfieldPainter_C" => {
                hp_id = Some(id);
                target_ids.push(id);
            }
            "WaterSurface_BP_C" => {
                ws_id = Some(id);
                target_ids.push(id);
            }
            _ => {}
        }
    }
    let (tc_id, hp_id, ws_id) = (
        tc_id.ok_or("Missing TextureCreator")?,
        hp_id.ok_or("Missing HeightfieldPainter")?,
        ws_id.ok_or("Missing WaterSurface_BP")?,
    );
    let mut lights = partition.local_lights.clone();
    let bindings = FLevelScriptBindings::link_many(content, &bytes, partition, &target_ids)?;
    let mut runtime = bindings.instantiate(&mut lights)?;
    runtime.bind_world(world);
    runtime.construct_world(Some(world), tc_id)?;
    let creator_draws = runtime
        .render_target_by_path("/Game/Global/Textures/T_Texture_Creator_RT")
        .and_then(|rt| rt.resource.as_ref())
        .ok_or("TextureCreator failed to populate T_Texture_Creator_RT")?
        .draw_count;
    if creator_draws == 0 {
        return Err("TextureCreator did not draw to render target".into());
    }
    runtime.construct_world(Some(world), hp_id)?;
    runtime.construct_world(Some(world), ws_id)?;
    runtime.begin_play()?;
    for _ in 0..3 {
        runtime.tick(0.05)?;
    }
    let normal_draws = runtime
        .render_target_by_path(
            "/Game/ExampleContent/Blueprint_RenderToTarget/RenderTargets/HeightfieldNormal",
        )
        .and_then(|rt| rt.resource.as_ref())
        .ok_or("WaterSurface_BP did not draw HeightfieldNormal")?
        .draw_count;
    if normal_draws == 0 {
        return Err("HeightfieldNormal draw count stayed 0".into());
    }
    eprintln!(
        "RenderToTarget baked={:?} normal_draws={} creator_draws={}",
        runtime.mesh_override(ws_id, 0).is_some(),
        normal_draws,
        creator_draws
    );
    Ok(())
}

/// Verify LevelStreamingAlwaysLoaded, ALevelStreamingVolume OBB queries, and sublevel loading.
pub fn run_level_streaming(
    content: &Path,
    assets: &[asset_registry::FAssetData],
    config: Option<&ue_core::config::FConfigFile>,
    world: &mut UWorld,
) -> Result<(), String> {
    let folder = content.parent().ok_or("Missing Content parent")?;
    let part = world
        .partition
        .as_ref()
        .ok_or("Missing Level_Streaming partition")?;
    if part.streaming_levels.len() < 6 || part.streaming_volumes.is_empty() {
        return Err(format!(
            "Incomplete streaming metadata: {} levels, {} volumes",
            part.streaming_levels.len(),
            part.streaming_volumes.len()
        ));
    }
    let base_active = world.active_streaming_sublevels(&[[0.; 3]]);
    if !base_active
        .iter()
        .any(|p| p.ends_with("StreamingLevel_Sky"))
    {
        return Err(format!(
            "AlwaysLoaded StreamingLevel_Sky inactive: {base_active:?}"
        ));
    }
    let probes: Vec<[f64; 3]> = world
        .partition
        .as_ref()
        .ok_or("Missing partition")?
        .streaming_volumes
        .iter()
        .map(|v| {
            v.bounds
                .as_ref()
                .map_or(v.transform.translation, |b| b.center)
        })
        .collect();
    let swept = world.active_streaming_sublevels(&probes);
    if swept.len() <= base_active.len() {
        return Err(format!(
            "Streaming volumes did not activate dynamic sublevels: {swept:?}"
        ));
    }
    let map_bytes = std::fs::read(content.join("Maps/Level/Level_Streaming.umap"))
        .map_err(|e| format!("Read Level_Streaming: {e}"))?;
    let pkg = core_uobject::package::FPackage::read(&map_bytes)?;
    let ls_id = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .and_then(|l| {
            l.actor_exports.iter().copied().find(|&id| {
                pkg.exports
                    .get(id as usize - 1)
                    .is_some_and(|e| pkg.object(e.class) == Ok("Level_Streaming_C"))
            })
        })
        .ok_or("Missing Level_Streaming_C script actor")?;
    let mut lights = Vec::new();
    let bindings = FLevelScriptBindings::link_many(
        content,
        &map_bytes,
        world.partition.as_ref().ok_or("Missing partition")?,
        &[ls_id],
    )?;
    let mut runtime = bindings.instantiate(&mut lights)?;
    runtime.bind_world(world);
    runtime.process_event(
        ls_id,
        "BndEvt__TriggerBox5_K2Node_ActorBoundEvent_44_ActorBeginOverlapSignature__DelegateSignature",
        &[core_uobject::frame::Value::Object(ls_id), core_uobject::frame::Value::Object(0)],
    )?;
    runtime.publish(world)?;
    let streamed_three = world.partition.as_ref().is_some_and(|p| {
        p.streaming_levels
            .iter()
            .any(|l| l.world_asset.ends_with("StreamingLevel3") && l.should_be_visible)
    });
    if !streamed_three {
        return Err("LoadStreamLevel did not make StreamingLevel3 visible".into());
    }
    for sub in [
        "/Game/Maps/Level/StreamingLevels/StreamingLevel_Sky",
        "/Game/Maps/Level/StreamingLevels/StreamingLevel1",
        "/Game/Maps/Level/StreamingLevels/StreamingLevel2",
        "/Game/Maps/Level/StreamingLevels/StreamingLevel3",
        "/Game/Maps/Level/StreamingLevels/StreamingLevel4",
        "/Game/Maps/Level/StreamingLevels/StreamingLevel5",
    ] {
        let sub_world = ue_launch::load_map(folder, assets, sub, config)
            .map_err(|e| format!("Load sublevel {sub}: {e}"))?;
        let scene = sub_world
            .geometry
            .as_ref()
            .ok_or("Missing sublevel geometry")?;
        if !scene.unresolved.is_empty() {
            return Err(format!(
                "Unresolved sublevel geometry in {sub}: {:?}",
                scene.unresolved
            ));
        }
    }
    eprintln!(
        "Level_Streaming volumes={} activated={}",
        probes.len(),
        swept.len()
    );
    Ok(())
}

/// Verify initial DataLayers filtering and Blueprint toggle buttons in Level_DataLayers.
pub fn run_data_layers(
    content: &Path,
    assets: &[asset_registry::FAssetData],
    world: &mut UWorld,
) -> Result<(), String> {
    let part = world
        .partition
        .as_ref()
        .ok_or("Missing DataLayers partition")?;
    let mgr = part
        .data_layer_manager
        .as_ref()
        .ok_or("Missing DataLayerManager")?;
    if mgr.get_data_layer_instances().len() < 4 {
        return Err(format!(
            "Expected >= 4 DataLayer instances, got {}",
            mgr.get_data_layer_instances().len()
        ));
    }
    let initial_hidden = world.actors.iter().filter(|a| !a.visible).count();
    if initial_hidden == 0 {
        return Err("Expected initially unloaded DataLayer actors to be hidden".into());
    }
    let mut slots = Vec::new();
    for (slot, desc) in part.actors.iter().enumerate() {
        if desc.label.starts_with("BP_Button_Toggle") {
            slots.push(slot);
        }
    }
    if slots.len() < 2 {
        return Err(format!(
            "Missing DataLayer toggle buttons: found {}",
            slots.len()
        ));
    }
    let mut lights = part.local_lights.clone();
    let bindings = FLevelScriptBindings::for_external_actors(content, assets, part, &slots)?;
    let mut runtime = bindings.instantiate(&mut lights)?;
    runtime.bind_world(world);
    for id in runtime.actor_ids() {
        runtime.process_event(id, "ButtonEnabled", &[])?;
    }
    runtime.publish(world)?;
    let after_enable_hidden = world.actors.iter().filter(|a| !a.visible).count();
    for id in runtime.actor_ids() {
        runtime.process_event(id, "ButtonDisabled", &[])?;
    }
    runtime.publish(world)?;
    let after_disable_hidden = world.actors.iter().filter(|a| !a.visible).count();
    if after_enable_hidden >= initial_hidden || after_disable_hidden < after_enable_hidden {
        return Err(format!(
            "DataLayer toggle failed: initial_hidden={initial_hidden} enabled_hidden={after_enable_hidden} disabled_hidden={after_disable_hidden}"
        ));
    }
    eprintln!(
        "Level_DataLayers initial_hidden={initial_hidden} enabled_hidden={after_enable_hidden} disabled_hidden={after_disable_hidden}"
    );
    Ok(())
}

/// Verify WorldPartitionRuntimeHashSet cell streaming queries and BP_FenceBounds construction.
pub fn run_world_partition(
    content: &Path,
    assets: &[asset_registry::FAssetData],
    world: &mut UWorld,
) -> Result<(), String> {
    let part = world.partition.as_ref().ok_or("Missing WP partition")?;
    let hs = part
        .runtime_hash_set
        .as_ref()
        .ok_or("Missing WorldPartitionRuntimeHashSet")?;
    if hs.cells.len() < 2 {
        return Err(format!("Expected spatial cells, got {}", hs.cells.len()));
    }
    let saved_visibility: Vec<bool> = world.actors.iter().map(|a| a.visible).collect();
    let far = [FWorldPartitionStreamingSource {
        name: "Far".into(),
        location: [-500_000., -500_000., 0.],
        target_state: EStreamingSourceTargetState::Activated,
        blocking_source: false,
        priority: 0,
    }];
    let far_up = world
        .apply_partition_streaming(&far)
        .ok_or("Missing WP hash")?;
    let target_loc = world
        .partition
        .as_ref()
        .and_then(|p| p.transforms.first().map(|t| t.translation))
        .unwrap_or([0.; 3]);
    let near = [FWorldPartitionStreamingSource {
        name: "Near".into(),
        location: target_loc,
        target_state: EStreamingSourceTargetState::Activated,
        blocking_source: false,
        priority: 0,
    }];
    let near_up = world
        .apply_partition_streaming(&near)
        .ok_or("Missing WP hash near")?;
    if near_up.visible_actors.len() <= far_up.visible_actors.len() {
        return Err(format!(
            "Streaming near did not increase visible actors: far={} near={}",
            far_up.visible_actors.len(),
            near_up.visible_actors.len()
        ));
    }
    let fence_slot = world
        .partition
        .as_ref()
        .and_then(|p| {
            p.actors
                .iter()
                .position(|d| d.label.starts_with("SM_Fence"))
        })
        .ok_or("Missing BP_FenceBounds actor")?;
    let part = world.partition.as_ref().ok_or("Missing partition")?;
    let mut lights = part.local_lights.clone();
    let bindings = FLevelScriptBindings::for_external_actors(content, assets, part, &[fence_slot])?;
    let mut runtime = bindings.instantiate(&mut lights)?;
    for id in runtime.actor_ids() {
        runtime.construct_world(Some(world), id)?;
    }
    for (actor, visible) in world.actors.iter_mut().zip(saved_visibility) {
        actor.visible = visible;
    }
    eprintln!(
        "Level_WorldPartitionStreaming cells={} far_vis={} near_vis={}",
        near_up.activated_cells + near_up.unloaded_cells,
        far_up.visible_actors.len(),
        near_up.visible_actors.len()
    );
    Ok(())
}

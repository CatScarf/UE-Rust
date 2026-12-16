#[path = "niagara_hash_visitor_shared_utils_stateless_common_baker_sm_sc.rs"]
mod niagara_hash_visitor_shared_utils_stateless_common_baker_sm_sc;
use std::collections::BTreeMap;

use niagara::niagara_baker_output::UNiagaraBakerOutput;
use niagara::niagara_baker_output_sparse_volume_texture::UNiagaraBakerOutputSparseVolumeTexture;
use niagara::niagara_baker_output_volume_texture::UNiagaraBakerOutputVolumeTexture;
use niagara::niagara_data_channel_asset::{
    FNiagaraDataChannelAssetPayload, UNiagaraDataChannelAsset,
};
use niagara::niagara_data_interface_array_float_impl::UNiagaraDataInterfaceArrayPositionDebug;
use niagara::niagara_events_impl::UNiagaraEventReceiverEmitterActionSpawnParticles;

/// Execute unit tests for Batch 66 array float debug, baker volume outputs, NDC asset, and events.
pub fn run() -> Result<(), String> {
    test_array_position_debug_hud()?;
    test_baker_volume_outputs()?;
    test_ndc_asset_property_copy()?;
    test_event_receiver_action()?;
    niagara_hash_visitor_shared_utils_stateless_common_baker_sm_sc::run()?;
    Ok(())
}

/// Verify LWC world-space conversion and behind-camera Z culling in DrawDebugHud.
fn test_array_position_debug_hud() -> Result<(), String> {
    let mut dbg = UNiagaraDataInterfaceArrayPositionDebug::new([1000.0, 0.0, 0.0]);
    dbg.position_data = vec![[1.0, 2.0, 3.0], [-5.0, 0.0, 0.0]];
    if !dbg.draw_debug_hud(false, |_| 1.0).is_empty() {
        return Err("Non-verbose DrawDebugHud must not draw spheres".to_string());
    }
    let spheres = dbg.draw_debug_hud(true, |w| if w[0] > 1000.0 { 1.0 } else { -1.0 });
    if spheres.len() != 1
        || spheres[0].world_position != [1001.0, 2.0, 3.0]
        || spheres[0].segments != 16
    {
        return Err(format!("ArrayPosition DrawDebugHud mismatch: {spheres:?}"));
    }
    Ok(())
}

/// Verify SparseVolumeTexture and VolumeTexture baker output naming and equality.
fn test_baker_volume_outputs() -> Result<(), String> {
    let svt_a = UNiagaraBakerOutputSparseVolumeTexture {
        base: UNiagaraBakerOutput::new("Smoke"),
        source_binding_name: "Density".to_string(),
        enable_looped_output: true,
        start_time: 0.25,
        blend_duration: 0.5,
        name_number: 3,
        ..Default::default()
    };
    let mut svt_b = svt_a.clone();
    if !svt_a.equals(&svt_b) || svt_a.make_output_name() != "SparseVolume_3" {
        return Err("SparseVolumeTexture baker output mismatch".to_string());
    }
    svt_b.blend_duration = 1.0;
    if svt_a.equals(&svt_b) {
        return Err("SparseVolumeTexture equals should detect blend_duration diff".to_string());
    }

    let vt_a = UNiagaraBakerOutputVolumeTexture {
        base: UNiagaraBakerOutput::new("Fog"),
        source_binding_name: "Grid3D".to_string(),
        export_path_format: "/A".to_string(),
        name_number: 2,
        ..Default::default()
    };
    let mut vt_b = vt_a.clone();
    vt_b.export_path_format = "/B".to_string();
    if !vt_a.equals(&vt_b) || vt_a.make_output_name() != "Volume_2" {
        return Err("VolumeTexture baker output should ignore export path in Equals".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataChannelAsset preserves properties across DataChannel class swaps.
fn test_ndc_asset_property_copy() -> Result<(), String> {
    let mut props = BTreeMap::new();
    props.insert("KeepPreviousFrameData".to_string(), "true".to_string());
    let mut asset = UNiagaraDataChannelAsset {
        data_channel: Some(FNiagaraDataChannelAssetPayload {
            channel_class: "Global".to_string(),
            properties: props,
        }),
        cached_pre_change_data_channel: None,
    };
    asset.pre_edit_change("DataChannel");
    asset.data_channel = Some(FNiagaraDataChannelAssetPayload {
        channel_class: "Islands".to_string(),
        properties: BTreeMap::new(),
    });
    asset.post_edit_change_property("DataChannel");
    let copied = asset
        .data_channel
        .as_ref()
        .and_then(|c| c.properties.get("KeepPreviousFrameData"))
        .map(String::as_str);
    if copied != Some("true") || asset.cached_pre_change_data_channel.is_some() {
        return Err("DataChannelAsset property copy across swap failed".to_string());
    }
    Ok(())
}

/// Verify event receiver spawn burst calculation.
fn test_event_receiver_action() -> Result<(), String> {
    let action = UNiagaraEventReceiverEmitterActionSpawnParticles {
        num_particles: 4,
        source_event_generator: "DeathEvent".to_string(),
        source_emitter: "Parent".to_string(),
    };
    if action.compute_spawn_burst(5) != 20 {
        return Err("Event receiver spawn burst calculation mismatch".to_string());
    }
    Ok(())
}

#[path = "niagara_scalability_tags_simstage_ndcref_settings.rs"]
mod niagara_scalability_tags_simstage_ndcref_settings;
use niagara::niagara_actor::{ANiagaraActor, NIAGARA_ACTOR_FINISH_LIFESPAN};
use niagara::niagara_baker_output::UNiagaraBakerOutput;
use niagara::niagara_baker_output_texture2d::UNiagaraBakerOutputTexture2D;
use niagara::niagara_baker_settings::UNiagaraBakerSettings;
use niagara::niagara_cull_proxy_component::UNiagaraCullProxyComponent;
use niagara::niagara_sim_cache_gpu_resource::{
    FNiagaraSimCacheGpuResource, FSimCacheGpuEmitterFrameInput, FSimCacheGpuFrameInput,
};

/// Execute unit tests for SimCacheGpuResource, BakerOutput, BakerOutputTexture2D, Actor, and CullProxy.
pub fn run() -> Result<(), String> {
    test_sim_cache_gpu_resource()?;
    test_baker_output_and_texture2d()?;
    test_niagara_actor_and_cull_proxy()?;
    niagara_scalability_tags_simstage_ndcref_settings::run()?;
    Ok(())
}

/// Verify FNiagaraSimCacheGpuResource header table layout, word alignment, and byte count.
fn test_sim_cache_gpu_resource() -> Result<(), String> {
    let frames = vec![FSimCacheGpuFrameInput {
        emitter_data: vec![FSimCacheGpuEmitterFrameInput {
            num_instances: 3,
            int32_data: 42i32.to_le_bytes().to_vec(),
            float_data: 1.5f32.to_le_bytes().to_vec(),
            half_data: vec![0x00, 0x3C], // 2 bytes -> rounds up to 1 u32 word
        }],
    }];
    let mut res = FNiagaraSimCacheGpuResource::default();
    res.build_resource(&frames);
    let hdr = res
        .read_frame_header(0, 0)
        .ok_or_else(|| "Missing frame header (0,0)".to_string())?;
    if hdr.num_instances != 3
        || hdr.int_data_offset_words != 4
        || hdr.float_data_offset_words != 5
        || hdr.half_data_offset_words != 6
        || res.gpu_cache_data.len() != 7
        || res.num_bytes() != 28
    {
        return Err(format!("SimCacheGpuResource layout mismatch: {hdr:?}"));
    }
    Ok(())
}

/// Verify UNiagaraBakerOutput sanitization/path formatting and Texture2D atlas warnings/resizing.
fn test_baker_output_and_texture2d() -> Result<(), String> {
    let out = UNiagaraBakerOutput::new("Fire Atlas:01;main,v2");
    if out.output_name != "Fire_Atlas_01_main_v2" {
        return Err(format!(
            "BakerOutput sanitize mismatch: {}",
            out.output_name
        ));
    }
    let asset_path = out.get_asset_path(
        "{AssetFolder}//{AssetName}_{OutputName}_{FrameIndex}",
        "/Game/FX",
        "NS_Fire",
        7,
    );
    if asset_path != "/Game/FX/NS_Fire_Fire_Atlas_01_main_v2_007"
        || out.get_asset_folder("{AssetFolder}/{AssetName}", "/Game/FX", "NS_Fire", 0) != "/Game/FX"
    {
        return Err(format!("BakerOutput asset path mismatch: {asset_path}"));
    }

    let settings = UNiagaraBakerSettings {
        num_frames: 16,
        override_frames_per_dimension: true,
        frames_per_dimension: [4, 4],
        ..Default::default()
    };
    let mut tex_out = UNiagaraBakerOutputTexture2D {
        frame_size: [64, 64],
        atlas_texture_size: [512, 512],
        ..Default::default()
    };
    if tex_out.find_warnings(&settings).len() != 1 {
        return Err("BakerOutputTexture2D missed atlas mismatch warning".to_string());
    }
    tex_out.on_atlas_texture_size_edited(&settings);
    if tex_out.frame_size != [128, 128]
        || tex_out.atlas_texture_size != [512, 512]
        || !tex_out.find_warnings(&settings).is_empty()
    {
        return Err("BakerOutputTexture2D atlas resize mismatch".to_string());
    }
    Ok(())
}

/// Verify ANiagaraActor finish lifespan + ResetInLevel and UNiagaraCullProxyComponent cap/pause/prune.
fn test_niagara_actor_and_cull_proxy() -> Result<(), String> {
    let mut actor = ANiagaraActor {
        asset_path: Some("/Game/FX/NS_Torch".to_string()),
        ..Default::default()
    };
    actor.post_register_all_components();
    actor.set_destroy_on_system_finish(true);
    actor.on_niagara_system_finished();
    if (actor.life_span - NIAGARA_ACTOR_FINISH_LIFESPAN).abs() > 1e-7
        || actor.get_referenced_content_objects() != vec!["/Game/FX/NS_Torch".to_string()]
    {
        return Err("ANiagaraActor finish/referenced objects mismatch".to_string());
    }
    actor.reset_in_level();
    if !actor.component_active || actor.reregister_count != 1 {
        return Err("ANiagaraActor ResetInLevel mismatch".to_string());
    }

    let mut proxy = UNiagaraCullProxyComponent::new("NS_Sparks", 1);
    if proxy.allow_scalability || proxy.creates_own_scene_proxy() {
        return Err("CullProxyComponent defaults mismatch".to_string());
    }
    if !proxy.register_culled_component(10, false)
        || proxy.register_culled_component(20, false)
        || !proxy.register_culled_component(20, true)
        || proxy.paused
        || proxy.csv_stat_num_cull_proxies != "NumCullProxies/NS_Sparks"
    {
        return Err("CullProxyComponent registration/cap mismatch".to_string());
    }
    proxy.instances[0].alive = false;
    if proxy.tick_cull_proxy() != 1 || proxy.dirty_dynamic_data_ids != vec![20] {
        return Err("CullProxyComponent TickCullProxy prune mismatch".to_string());
    }
    proxy.unregister_culled_component(20);
    if !proxy.paused || !proxy.instances.is_empty() {
        return Err("CullProxyComponent pause-on-empty mismatch".to_string());
    }
    Ok(())
}

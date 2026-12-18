use core_uobject::{package::FPackage, property::FPropertyTag};
use slate_rhi_renderer::post_buffer_blur::{FSlatePostBufferBlurProxy, USlatePostBufferBlur};
use std::path::Path;
use ue_engine::UWorld;
use ue_engine::sound_attenuation::EAttenuationShape;
use umg::{EWidgetBlendMode, EWindowVisibility, UWidgetComponent};

pub const AUDIO_MAP: &str = "/Game/Maps/Audio/Audio";
pub const UMG_MAP: &str = "/Game/Maps/UI/UI_UMG";
pub const SLATE_POST_MAP: &str = "/Game/Maps/UI/UI_SlatePostBuffer";
pub const COMMON_UI_MAP: &str = "/Game/Maps/UI/UI_CommonUI";

/// Verify audio components, attenuation curves/LPF, and reverb volumes on Audio.umap.
fn verify_audio_map(world: &UWorld) -> Result<(), String> {
    let partition = world.partition.as_ref().ok_or("Missing Audio partition")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing Audio level")?;
    if !level.component_errors.is_empty() {
        return Err(format!(
            "Audio component errors: {:?}",
            level.component_errors
        ));
    }
    if level.audio_components.len() != 16 || partition.audio_volumes.len() != 2 {
        return Err(format!(
            "Unexpected audio counts components={} volumes={}",
            level.audio_components.len(),
            partition.audio_volumes.len()
        ));
    }
    if level.audio_components.iter().any(|a| a.sound.is_none()) {
        return Err("AudioComponent missing Sound reference".into());
    }
    verify_audio_attenuation(level)?;
    verify_audio_volumes(partition)
}

/// Verify resolved SoundAttenuation assets and inline LPF overrides in Audio.umap.
fn verify_audio_attenuation(level: &ue_engine::level::ULevel) -> Result<(), String> {
    let small = level
        .audio_components
        .iter()
        .filter(|a| {
            a.attenuation_settings.as_deref()
                == Some("/Game/ExampleContent/Audio/Audio/Sound_Basics/Small_Attenuation_200_1000")
        })
        .collect::<Vec<_>>();
    let demo_box = level
        .audio_components
        .iter()
        .filter(|a| {
            a.attenuation_settings.as_deref()
                == Some("/Game/ExampleContent/Audio/Audio/Reverb/DemoDisplay_Box")
        })
        .collect::<Vec<_>>();
    if small.len() != 3 || demo_box.len() != 3 {
        return Err(format!(
            "Unexpected attenuation bindings: small={} box={}",
            small.len(),
            demo_box.len()
        ));
    }
    let att_small = small[0]
        .effective_attenuation()
        .ok_or("Small_Attenuation not resolved")?;
    let att_box = demo_box[0]
        .effective_attenuation()
        .ok_or("DemoDisplay_Box not resolved")?;
    if att_small.falloff_distance != 1000.0 || att_box.attenuation_shape != EAttenuationShape::Box {
        return Err("Mismatched resolved SoundAttenuation settings".into());
    }
    let lpf = level
        .audio_components
        .iter()
        .find(|a| {
            a.sound
                .as_deref()
                .is_some_and(|s| s.ends_with("Basic_SoundActorLPF01"))
        })
        .ok_or("Missing Basic_SoundActorLPF01")?;
    let p_near = lpf.world_transform.position([100.0, 0.0, 0.0]);
    let p_mid = lpf.world_transform.position([600.0, 0.0, 0.0]);
    let p_far = lpf.world_transform.position([1400.0, 0.0, 0.0]);
    let (_, hz_near) = lpf.evaluate_at(p_near, 1.0);
    let (_, hz_mid) = lpf.evaluate_at(p_mid, 1.0);
    let (_, hz_far) = lpf.evaluate_at(p_far, 1.0);
    if !(hz_near > hz_mid && hz_mid > hz_far && (hz_far - 5000.0).abs() < 1.0) {
        return Err(format!(
            "Unexpected LPF response {hz_near} -> {hz_mid} -> {hz_far}"
        ));
    }
    Ok(())
}

/// Verify ReverbVolume interior settings and resolved Auditorium effect in Audio.umap.
fn verify_audio_volumes(partition: &ue_engine::partition::UWorldPartition) -> Result<(), String> {
    let zone = partition
        .audio_volumes
        .iter()
        .find(|v| (v.priority - 1.0).abs() < 1e-4)
        .ok_or("Missing priority=1.0 AudioVolume")?;
    if (zone.ambient_zone_settings.exterior_volume - 0.1).abs() > 1e-4
        || (zone.ambient_zone_settings.interior_lpf - 8572.367).abs() > 1.0
    {
        return Err("Unexpected AudioVolume AmbientZoneSettings".into());
    }
    let effect_vol = partition
        .audio_volumes
        .iter()
        .find(|v| v.settings.resolved_effect.is_some())
        .ok_or("Missing AudioVolume with resolved ReverbEffect")?;
    let effect = effect_vol
        .settings
        .resolved_effect
        .as_ref()
        .ok_or("Missing Auditorium")?;
    if (effect.decay_time - 4.32).abs() > 1e-2 {
        return Err(format!(
            "Unexpected Auditorium decay_time {}",
            effect.decay_time
        ));
    }
    Ok(())
}

/// Verify SlateBlurProcessor CDO, separable Gaussian blur energy, and Widget_Blur_Effect tree.
fn verify_slate_post_buffer(content: &Path) -> Result<(), String> {
    let proc_bytes =
        std::fs::read(content.join("ExampleContent/SlatePostBuffer/SlateBlurProcessor.uasset"))
            .map_err(|e| format!("Read SlateBlurProcessor: {e}"))?;
    let mut blur = USlatePostBufferBlur::read(&proc_bytes)?;
    if (blur.gaussian_blur_strength - 20.0).abs() > 1e-4 {
        return Err(format!(
            "Expected SlateBlurProcessor strength 20, got {}",
            blur.gaussian_blur_strength
        ));
    }
    let mut proxy = FSlatePostBufferBlurProxy::from_asset(&blur);
    blur.gaussian_blur_strength = 12.0;
    proxy.on_update_values_render_thread(&mut blur);
    if (proxy.gaussian_blur_strength_render_thread - 12.0).abs() > 1e-4 {
        return Err("PostBufferBlur proxy did not pick up gamethread update".into());
    }
    proxy.gaussian_blur_strength_render_thread = 6.0;
    proxy.on_update_values_render_thread(&mut blur);
    if (blur.gaussian_blur_strength - 6.0).abs() > 1e-4 {
        return Err("PostBufferBlur object did not sync renderthread update".into());
    }
    verify_blur_filter(&FSlatePostBufferBlurProxy::from_asset(
        &USlatePostBufferBlur::read(&proc_bytes)?,
    ))?;
    verify_blur_widget_asset(content)
}

/// Verify separable Gaussian blur impulse damping and copy passthrough behavior.
fn verify_blur_filter(proxy: &FSlatePostBufferBlurProxy) -> Result<(), String> {
    let mut image = vec![[0u8, 0, 0, 255]; 48 * 48];
    for y in 20..28 {
        for x in 20..28 {
            image[y * 48 + x] = [255, 255, 255, 255];
        }
    }
    let blurred = proxy.post_process(48, 48, &image);
    let energy: i32 = blurred.iter().map(|p| i32::from(p[0])).sum();
    let expected = 64 * 255;
    if (energy - expected).abs() > 256
        || blurred[24 * 48 + 24][0] >= 200
        || blurred[24 * 48 + 29][0] == 0
    {
        return Err(format!(
            "Unexpected Gaussian blur patch sum={energy} center={:?} halo={:?}",
            blurred[24 * 48 + 24],
            blurred[24 * 48 + 29]
        ));
    }
    let zero = FSlatePostBufferBlurProxy::from_asset(&USlatePostBufferBlur {
        gaussian_blur_strength: 0.0,
    });
    if zero.post_process(48, 48, &image) != image {
        return Err("Zero-strength SlatePostBufferBlur did not pass input unchanged".into());
    }
    Ok(())
}

/// Verify Widget_Blur_Effect WidgetBlueprint hierarchy and blur material import.
fn verify_blur_widget_asset(content: &Path) -> Result<(), String> {
    let bytes =
        std::fs::read(content.join("ExampleContent/SlatePostBuffer/Widget_Blur_Effect.uasset"))
            .map_err(|e| format!("Read Widget_Blur_Effect: {e}"))?;
    let pkg = FPackage::read(&bytes).map_err(|e| format!("Decode Widget_Blur_Effect: {e}"))?;
    let mut has_blur_mat = false;
    let mut classes = Vec::new();
    for exp in &pkg.exports {
        let cls = pkg
            .object(exp.class)
            .map_err(|e| format!("Widget class: {e}"))?;
        classes.push(cls);
        if cls == "Image" {
            let tags = FPropertyTag::read(&bytes, &pkg, exp)?;
            if let Some(brush) = tags.iter().find(|t| t.name == "Brush") {
                let inner = FPropertyTag::fields(
                    &mut ue_core::archive::FArchive::new(brush.data),
                    &pkg.names,
                    pkg.summary.property_version(),
                )?;
                if inner.iter().any(|f| {
                    f.name == "ResourceObject"
                        && f.object_index()
                            .ok()
                            .and_then(|i| pkg.imported_package(i).ok().flatten())
                            .is_some_and(|p| p.contains("MI_PopupBlurEffect_Ext"))
                }) {
                    has_blur_mat = true;
                }
            }
        }
    }
    if !has_blur_mat || !classes.contains(&"Overlay") || !classes.contains(&"CanvasPanel") {
        return Err("Widget_Blur_Effect missing expected WidgetTree elements".into());
    }
    Ok(())
}

/// Verify placed WidgetComponents, Blueprint SCS inheritance, and quad geometry on UI maps.
fn verify_ui_map(content: &Path, world: &UWorld, path: &str) -> Result<(), String> {
    let rel = path.strip_prefix("/Game/").ok_or("Invalid UI map path")?;
    let map_bytes = std::fs::read(content.join(rel).with_extension("umap"))
        .map_err(|e| format!("Read {path} map bytes: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing UI partition")?;
    let widgets = UWidgetComponent::read_map(content, &map_bytes, partition)?;
    let expected = match path {
        UMG_MAP => 16,
        COMMON_UI_MAP => 7,
        SLATE_POST_MAP => 1,
        _ => return Ok(()),
    };
    if widgets.len() != expected {
        return Err(format!(
            "Expected {expected} WidgetComponents on {path}, got {}",
            widgets.len()
        ));
    }
    for w in &widgets {
        let Some(corners) = w.world_quad_corners() else {
            return Err(format!("Missing planar corners on {}", w.component_name));
        };
        if !corners.as_flattened().iter().all(|c| c.is_finite()) {
            return Err(format!("Non-finite quad corners on {}", w.component_name));
        }
    }
    if path == UMG_MAP {
        let w3d = widgets
            .iter()
            .find(|w| partition.actors[w.owner].class == "BP_EventDemoTrigger_3D_C")
            .ok_or("Missing BP_EventDemoTrigger_3D_C WidgetComponent")?;
        if w3d.draw_size != [1400, 1024]
            || w3d.pivot != [0.0, 0.0]
            || w3d.blend_mode != EWidgetBlendMode::Transparent
            || w3d.window_visibility != EWindowVisibility::Visible
            || w3d.visible
            || w3d.widget_class.as_deref() != Some("/Game/ExampleContent/UMG/Widget_3DWidgets")
        {
            return Err(format!(
                "Mismatched BP_EventDemoTrigger_3D_C WidgetComponent: {w3d:?}"
            ));
        }
    }
    eprintln!("UI showcase verified path={path} widgets={}", widgets.len());
    Ok(())
}

/// Dispatch Audio and UI M1.5 subsystem checks by active Content Examples map path.
pub fn run(content: &Path, world: &UWorld, path: &str) -> Result<(), String> {
    if path == AUDIO_MAP {
        verify_audio_map(world)
    } else if path == SLATE_POST_MAP {
        verify_slate_post_buffer(content)?;
        verify_ui_map(content, world, path)
    } else if matches!(path, UMG_MAP | COMMON_UI_MAP) {
        verify_ui_map(content, world, path)
    } else {
        Ok(())
    }
}

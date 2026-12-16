use rhi::EFXAAQuality;
use ue_engine::scalability::FQualityLevels;

/// Select desktop FXAA for explicit requests and views without a temporal update path.
pub fn get_fxaa_quality(settings: &FQualityLevels, realtime_update: bool) -> Option<EFXAAQuality> {
    match settings.anti_aliasing_method {
        1 => Some(EFXAAQuality::from_level(settings.fxaa_quality)),
        2 | 4 if !realtime_update => Some(EFXAAQuality::from_level(settings.fxaa_quality)),
        _ => None,
    }
}

use crate::curve_float::UCurveFloat;
use std::path::Path;
use ue_core::config::{FConfigFile, FConfigStruct};

enum EUIScalingRule {
    ShortestSide,
    LongestSide,
    Horizontal,
    Vertical,
    ScaleToFit([f32; 2]),
}

pub struct UUserInterfaceSettings {
    rule: EUIScalingRule,
    application_scale: f32,
    curve: Option<UCurveFloat>,
}

impl UUserInterfaceSettings {
    /// Merge project UI overrides with the installed engine's display settings.
    pub fn load(content: &Path) -> Result<Self, String> {
        let root = content.parent().ok_or("Missing project root")?;
        let config = FConfigFile::optional(&root.join("Config/DefaultEngine.ini"))
            .map_err(|e| format!("UI config: {e}"))?
            .unwrap_or_default();
        let base = std::env::var_os("UE_ENGINE_DIR")
            .map(|engine| FConfigFile::optional(&Path::new(&engine).join("Config/BaseEngine.ini")))
            .transpose()
            .map_err(|e| format!("UI defaults: {e}"))?
            .flatten()
            .unwrap_or_default();
        Self::read(&config, &base).map_err(|e| format!("UI settings: {e}"))
    }

    /// Resolve the native scale rule and inline curve for the project.
    pub fn read(config: &FConfigFile, base: &FConfigFile) -> Result<Self, String> {
        const SECTION: &str = "/Script/Engine.UserInterfaceSettings";
        let field = |key: &str| {
            config
                .values(SECTION, key)
                .last()
                .copied()
                .or_else(|| base.values(SECTION, key).last().copied())
        };
        let application_scale = field("ApplicationScale")
            .unwrap_or("1")
            .parse::<f32>()
            .map_err(|e| format!("Application scale: {e}"))?;
        if !application_scale.is_finite() {
            return Err("Invalid application scale".into());
        }
        let rule = match field("UIScaleRule").unwrap_or("ShortestSide") {
            "ShortestSide" => EUIScalingRule::ShortestSide,
            "LongestSide" => EUIScalingRule::LongestSide,
            "Horizontal" => EUIScalingRule::Horizontal,
            "Vertical" => EUIScalingRule::Vertical,
            "ScaleToFit" => {
                let design = FConfigStruct::parse(
                    field("DesignScreenSize").ok_or("Missing UI design size")?,
                )
                .map_err(|e| format!("Design layout: {e}"))?;
                EUIScalingRule::ScaleToFit([
                    design
                        .scalar("X", 0.)
                        .map_err(|e| format!("Design X: {e}"))?,
                    design
                        .scalar("Y", 0.)
                        .map_err(|e| format!("Design Y: {e}"))?,
                ])
            }
            other => return Err(format!("Unknown scaling rule {other}")),
        };
        let curve = field("UIScaleCurve")
            .map(UCurveFloat::from_config)
            .transpose()
            .map_err(|e| format!("UI curve: {e}"))?
            .flatten();
        Ok(Self {
            rule,
            curve,
            application_scale,
        })
    }

    /// Compute the game layer scale from physical viewport dimensions.
    pub fn dpi_scale(&self, width: i32, height: i32) -> f32 {
        let sample = |v: i32| self.curve.as_ref().map_or(1., |c| c.eval(v as f32));
        let scale = match self.rule {
            EUIScalingRule::ShortestSide => sample(width.min(height)),
            EUIScalingRule::LongestSide => sample(width.max(height)),
            EUIScalingRule::Horizontal => sample(width),
            EUIScalingRule::Vertical => sample(height),
            EUIScalingRule::ScaleToFit([x, y]) if x > 0. && y > 0. => {
                (width as f32 / x).min(height as f32 / y)
            }
            EUIScalingRule::ScaleToFit(_) => 1.,
        };
        (scale * self.application_scale).max(0.01)
    }
}

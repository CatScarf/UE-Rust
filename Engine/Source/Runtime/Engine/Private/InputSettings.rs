use std::collections::BTreeMap;
use ue_core::config::{FConfigFile, FConfigStruct};

const SECTION: &str = "/Script/Engine.InputSettings";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FInputChord {
    pub key: String,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
}

impl FInputChord {
    /// Match a required key and any explicitly requested modifiers.
    pub fn matches(&self, actual: &Self) -> bool {
        (self.key.eq_ignore_ascii_case(&actual.key) || self.key == "AnyKey")
            && (!self.shift || actual.shift)
            && (!self.ctrl || actual.ctrl)
            && (!self.alt || actual.alt)
            && (!self.cmd || actual.cmd)
    }

    /// Prefer the most specific chord when multiple bindings match a press.
    pub fn specificity(&self) -> usize {
        [self.shift, self.alt, self.ctrl, self.cmd]
            .into_iter()
            .filter(|v| *v)
            .count()
    }
}

#[derive(Debug, Clone)]
pub struct FInputAxisProperties {
    pub dead_zone: f32,
    pub sensitivity: f32,
    pub exponent: f32,
    pub invert: bool,
}

impl FInputAxisProperties {
    /// Apply dead-zone remapping before response curvature, scale and inversion.
    pub fn massage(&self, value: f32) -> f32 {
        let magnitude = (value.abs() - self.dead_zone).max(0.) / (1. - self.dead_zone);
        let result = magnitude.powf(self.exponent).copysign(value) * self.sensitivity;
        if self.invert { -result } else { result }
    }
}

#[derive(Clone, Default)]
pub struct UInputSettings {
    pub actions: BTreeMap<String, Vec<FInputChord>>,
    pub axes: BTreeMap<String, Vec<(String, f32)>>,
    pub properties: BTreeMap<String, FInputAxisProperties>,
    pub legacy_scales: bool,
    pub smooth_mouse: bool,
    pub fov_scale: Option<f32>,
}

impl UInputSettings {
    /// Read project input mappings for native and scripted player controllers.
    pub fn project(content: &std::path::Path) -> Result<Self, String> {
        let ini = content
            .parent()
            .ok_or("Missing project directory")?
            .join("Config/DefaultInput.ini");
        if !ini
            .try_exists()
            .map_err(|e| format!("Check input configuration: {e}"))?
        {
            return Ok(Self::default());
        }
        let config = FConfigFile::read(&ini).map_err(|e| format!("Input configuration: {e}"))?;
        Self::read(&config).map_err(|e| format!("Project mappings: {e}"))
    }

    /// Load game mappings after config array additions, removals and clears.
    pub fn read(config: &FConfigFile) -> Result<Self, String> {
        let mut out = Self {
            legacy_scales: config
                .get_bool(SECTION, "bEnableLegacyInputScales")
                .unwrap_or(false),
            smooth_mouse: config
                .get_bool(SECTION, "bEnableMouseSmoothing")
                .unwrap_or(true),
            ..Self::default()
        };
        if config.get_bool(SECTION, "bEnableFOVScaling") == Some(true) {
            let scale = config
                .values(SECTION, "FOVScale")
                .last()
                .copied()
                .unwrap_or("0.01111")
                .parse::<f32>()
                .map_err(|e| format!("FOV scale: {e}"))?;
            if !scale.is_finite() {
                return Err("Invalid FOV scale".into());
            }
            out.fov_scale = Some(scale);
        }
        for raw in config.repeated(SECTION, "ActionMappings") {
            let record = FConfigStruct::parse(raw).map_err(|e| format!("Action mapping: {e}"))?;
            let name = record
                .get("ActionName")
                .map_err(|e| format!("Action name: {e}"))?;
            let chord = FInputChord {
                key: record
                    .get("Key")
                    .map_err(|e| format!("Action {name}: {e}"))?
                    .into(),
                shift: record
                    .flag("bShift")
                    .map_err(|e| format!("Action {name}: {e}"))?,
                ctrl: record
                    .flag("bCtrl")
                    .map_err(|e| format!("Action {name}: {e}"))?,
                alt: record
                    .flag("bAlt")
                    .map_err(|e| format!("Action {name}: {e}"))?,
                cmd: record
                    .flag("bCmd")
                    .map_err(|e| format!("Action {name}: {e}"))?,
            };
            out.actions
                .entry(name.to_ascii_lowercase())
                .or_default()
                .push(chord);
        }
        for raw in config.repeated(SECTION, "AxisMappings") {
            let record = FConfigStruct::parse(raw).map_err(|e| format!("Axis mapping: {e}"))?;
            let name = record
                .get("AxisName")
                .map_err(|e| format!("Axis name: {e}"))?;
            let key = record.get("Key").map_err(|e| format!("Axis {name}: {e}"))?;
            let scale = record
                .scalar("Scale", 1.)
                .map_err(|e| format!("Axis {name}: {e}"))?;
            out.axes
                .entry(name.to_ascii_lowercase())
                .or_default()
                .push((key.into(), scale));
        }
        for raw in config.repeated(SECTION, "AxisConfig") {
            let record = FConfigStruct::parse(raw).map_err(|e| format!("Axis config: {e}"))?;
            let key = record
                .get("AxisKeyName")
                .map_err(|e| format!("Axis key: {e}"))?;
            let tuple = record
                .get("AxisProperties")
                .map_err(|e| format!("Axis {key}: {e}"))?;
            let properties =
                FConfigStruct::parse(tuple).map_err(|e| format!("Properties {key}: {e}"))?;
            let props = FInputAxisProperties {
                dead_zone: properties
                    .scalar("DeadZone", 0.)
                    .map_err(|e| format!("{key}: {e}"))?,
                sensitivity: properties
                    .scalar("Sensitivity", 1.)
                    .map_err(|e| format!("{key}: {e}"))?,
                exponent: properties
                    .scalar("Exponent", 1.)
                    .map_err(|e| format!("{key}: {e}"))?,
                invert: properties
                    .flag("bInvert")
                    .map_err(|e| format!("{key}: {e}"))?,
            };
            if !(0.0..1.0).contains(&props.dead_zone) || props.exponent <= 0. {
                return Err(format!("Invalid axis properties for {key}"));
            }
            out.properties.insert(key.into(), props);
        }
        Ok(out)
    }
}

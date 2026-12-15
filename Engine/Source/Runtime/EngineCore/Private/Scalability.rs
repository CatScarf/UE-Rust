use std::path::Path;
use ue_core::config::FConfigFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FQualityLevels {
    pub post_process_quality: u32,
    pub bloom_quality: u32,
    pub filter_scale_milli: u32,
    pub global_illumination_quality: u32,
    pub diffuse_indirect: bool,
    pub stochastic_interpolation: bool,
    pub history_fix: bool,
    pub trace_budget: u32,
    pub octahedron_resolution: u32,
    pub downsample_factor: u32,
}

impl Default for FQualityLevels {
    /// Use the Epic preset before any device or project overrides are available.
    fn default() -> Self {
        Self {
            post_process_quality: 3,
            bloom_quality: 5,
            filter_scale_milli: 1000,
            global_illumination_quality: 3,
            diffuse_indirect: true,
            stochastic_interpolation: false,
            history_fix: true,
            trace_budget: 150,
            octahedron_resolution: 8,
            downsample_factor: 16,
        }
    }
}

impl FQualityLevels {
    /// Read the last scalar assignment and preserve the previous layer for absent keys.
    fn number(
        config: &FConfigFile,
        section: &str,
        key: &str,
        fallback: u32,
    ) -> Result<u32, String> {
        let values = config.values(section, key);
        let Some(raw) = values.last() else {
            return Ok(fallback);
        };
        let value = raw.split(';').next().unwrap_or_default().trim();
        if value.eq_ignore_ascii_case("true") {
            return Ok(1);
        }
        if value.eq_ignore_ascii_case("false") {
            return Ok(0);
        }
        value
            .parse()
            .map_err(|e| format!("Parse [{section}] {key}={raw}: {e}"))
    }

    /// Select a GI group from saved editor or game settings.
    pub fn load_state(&mut self, config: &FConfigFile) -> Result<(), String> {
        let level = Self::number(
            config,
            "ScalabilityGroups",
            "sg.GlobalIlluminationQuality",
            self.global_illumination_quality,
        )
        .map_err(|e| format!("Read GI scalability level: {e}"))?
        .min(4);
        let post = Self::number(
            config,
            "ScalabilityGroups",
            "sg.PostProcessQuality",
            self.post_process_quality,
        )
        .map_err(|e| format!("Read post process quality: {e}"))?
        .min(4);
        if post != self.post_process_quality {
            self.post_process_quality = post;
            self.bloom_quality = if post < 2 { 4 } else { 5 };
            self.filter_scale_milli = [600, 700, 800, 1000, 1000][post as usize];
        }
        if level != self.global_illumination_quality {
            *self = Self {
                post_process_quality: self.post_process_quality,
                bloom_quality: self.bloom_quality,
                filter_scale_milli: self.filter_scale_milli,
                global_illumination_quality: level,
                diffuse_indirect: level >= 2,
                stochastic_interpolation: level < 3,
                history_fix: level >= 3,
                trace_budget: match level {
                    4 => 350,
                    3 => 150,
                    _ => 100,
                },
                octahedron_resolution: if level == 4 { 16 } else { 8 },
                downsample_factor: match level {
                    4 => 8,
                    3 => 16,
                    _ => 32,
                },
            };
        }
        Ok(())
    }

    /// Resolve scalability CVars in a single layer without modifying project files.
    pub fn apply_section(&mut self, config: &FConfigFile, section: &str) -> Result<(), String> {
        let read = |name: &str, default| {
            Self::number(config, section, name, default)
                .map_err(|e| format!("Resolve Lumen quality: {e}"))
        };
        self.bloom_quality = Self::number(config, section, "r.BloomQuality", self.bloom_quality)
            .map_err(|e| format!("Read bloom quality: {e}"))?
            .min(5);
        if let Some(raw) = config.values(section, "r.Filter.SizeScale").last() {
            let scale = raw
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<f32>()
                .map_err(|e| format!("Invalid filter scale {raw}: {e}"))?;
            if !scale.is_finite() {
                return Err(format!("Invalid filter scale {raw}"));
            }
            self.filter_scale_milli = (scale.clamp(0.1, 10.) * 1000.).round() as u32;
        }
        let enabled = read(
            "r.Lumen.DiffuseIndirect.Allow",
            u32::from(self.diffuse_indirect),
        )?;
        let budget = read(
            "r.Lumen.ScreenProbeGather.RadianceCache.NumProbesToTraceBudget",
            self.trace_budget,
        )?;
        let directions = read(
            "r.Lumen.ScreenProbeGather.TracingOctahedronResolution",
            self.octahedron_resolution,
        )?;
        let spacing = read(
            "r.Lumen.ScreenProbeGather.DownsampleFactor",
            self.downsample_factor,
        )?;
        if directions == 0 || spacing == 0 {
            return Err(format!("Invalid probe grid in [{section}]"));
        }
        let stochastic = read(
            "r.Lumen.ScreenProbeGather.StochasticInterpolation",
            u32::from(self.stochastic_interpolation),
        )?;
        let history_fix = read(
            "r.Lumen.ScreenProbeGather.HistoryFix",
            u32::from(self.history_fix),
        )?;
        self.stochastic_interpolation = stochastic != 0;
        self.history_fix = history_fix != 0;
        self.trace_budget = budget;
        self.diffuse_indirect = enabled != 0;
        self.octahedron_resolution = directions;
        self.downsample_factor = spacing;
        Ok(())
    }

    /// Apply a mounted base or project scalability layer for the active quality group.
    pub fn apply_group(&mut self, config: &FConfigFile) -> Result<(), String> {
        let post = match self.post_process_quality {
            4 => "Cine".to_owned(),
            n => n.to_string(),
        };
        self.apply_section(config, &format!("PostProcessQuality@{post}"))
            .map_err(|e| format!("Apply post process group {post}: {e}"))?;
        let level = match self.global_illumination_quality {
            4 => "Cine".to_owned(),
            n => n.to_string(),
        };
        self.apply_section(config, &format!("GlobalIlluminationQuality@{level}"))
            .map_err(|e| format!("Apply GI group {level}: {e}"))
    }

    /// Load native configuration layers once at startup and when switching projects.
    pub fn load(project: Option<&Path>, editor: bool) -> Result<Self, String> {
        let mut settings = Self::default();
        let root = project.and_then(Path::parent);
        if let Some(dir) = root {
            let layers = if editor {
                [
                    "Config/DefaultEditorSettings.ini",
                    "Saved/Config/WindowsEditor/EditorSettings.ini",
                ]
            } else {
                [
                    "Config/DefaultGameUserSettings.ini",
                    "Saved/Config/Windows/GameUserSettings.ini",
                ]
            };
            for layer in layers {
                if let Some(config) = FConfigFile::optional(&dir.join(layer))
                    .map_err(|e| format!("Load {layer}: {e}"))?
                {
                    settings
                        .load_state(&config)
                        .map_err(|e| format!("Apply {layer}: {e}"))?;
                }
            }
        }
        let engine = std::env::var_os("UE_ENGINE_DIR").map(std::path::PathBuf::from);
        for path in [
            engine.map(|dir| dir.join("Config/BaseScalability.ini")),
            root.map(|dir| dir.join("Config/DefaultScalability.ini")),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(config) =
                FConfigFile::optional(&path).map_err(|e| format!("Read scalability: {e}"))?
            {
                settings
                    .apply_group(&config)
                    .map_err(|e| format!("Apply {}: {e}", path.display()))?;
            }
        }
        if let Some(dir) = root
            && let Some(config) = FConfigFile::optional(&dir.join("Config/DefaultEngine.ini"))
                .map_err(|e| format!("Load renderer overrides: {e}"))?
        {
            for section in [
                "/Script/Engine.RendererSettings",
                "SystemSettings",
                "ConsoleVariables",
            ] {
                settings
                    .apply_section(&config, section)
                    .map_err(|e| format!("Apply project [{section}]: {e}"))?;
            }
        }
        Ok(settings)
    }

    /// Scale the group budget by the post-process volume's final gather update speed.
    pub fn probe_budget(&self, speed: f32) -> u32 {
        (self.trace_budget as f32 * speed.clamp(0.5, 4.)).round() as u32
    }
}

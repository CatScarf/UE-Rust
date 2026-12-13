use ue_core::config::FConfigFile;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EScreenPercentageMode {
    Manual,
    BasedOnDisplayResolution,
    BasedOnDPIScale,
}

#[derive(Clone)]
pub struct FStaticResolutionFractionHeuristic {
    pub mode: [EScreenPercentageMode; 2],
    pub preference: [bool; 2],
    pub manual: f32,
    pub minimum: f32,
    pub maximum: f32,
    curve: [[f32; 2]; 3],
}

impl Default for FStaticResolutionFractionHeuristic {
    /// Supply the desktop and non-realtime defaults when no engine mount is available.
    fn default() -> Self {
        Self {
            mode: [
                EScreenPercentageMode::BasedOnDPIScale,
                EScreenPercentageMode::BasedOnDisplayResolution,
            ],
            preference: [false; 2],
            manual: 100.,
            minimum: 720.,
            maximum: 2160.,
            curve: [[720., 720.], [2160., 1080.], [4320., 1440.]],
        }
    }
}

impl FStaticResolutionFractionHeuristic {
    /// Read an optional finite numeric setting from the last contributing layer.
    fn number(
        layers: &[FConfigFile],
        section: &str,
        key: &str,
        default: f32,
    ) -> Result<f32, String> {
        let Some(raw) = layers
            .iter()
            .rev()
            .find_map(|file| file.values(section, key).last().copied())
        else {
            return Ok(default);
        };
        let value = raw
            .parse::<f32>()
            .map_err(|e| format!("Parse {section}.{key}: {e}"))?;
        if !value.is_finite() || value < 0. {
            return Err(format!("Invalid {section}.{key}: {raw}"));
        }
        Ok(value)
    }

    /// Merge the engine's three display anchors with project rendering settings.
    pub fn apply_curve(&mut self, config: &FConfigFile) -> Result<(), String> {
        let mut curve = self.curve;
        for (pair, prefix) in curve.iter_mut().zip(["Min", "Mid", "Max"]) {
            for (n, kind) in pair.iter_mut().zip(["Display", "Rendering"]) {
                let key = format!("{prefix}{kind}Resolution");
                *n = Self::number(
                    std::slice::from_ref(config),
                    "Rendering.AutoScreenPercentage",
                    &key,
                    *n,
                )
                .map_err(|e| format!("Read automatic screen percentage: {e}"))?;
            }
        }
        if curve[0][0] <= 0.
            || curve.windows(2).any(|pair| pair[0][0] >= pair[1][0])
            || curve
                .iter()
                .flatten()
                .any(|n| *n <= 0. || !Self::pixels(*n).is_finite())
        {
            return Err("Expected increasing display sizes and positive rendering sizes".into());
        }
        self.curve = curve;
        Ok(())
    }

    /// Apply project defaults followed by explicit user preference overrides.
    pub fn apply_settings(&mut self, layers: &[FConfigFile], user: bool) -> Result<(), String> {
        let section = if user {
            "/Script/UnrealEd.EditorPerformanceSettings"
        } else {
            "/Script/UnrealEd.EditorPerformanceProjectSettings"
        };
        for (i, key) in [
            "NonRealtimeScreenPercentageMode",
            "RealtimeScreenPercentageMode",
        ]
        .into_iter()
        .enumerate()
        {
            let Some(raw) = layers
                .iter()
                .rev()
                .find_map(|file| file.values(section, key).last().copied())
            else {
                continue;
            };
            self.mode[i] = match raw.rsplit("::").next().unwrap_or(raw) {
                "ProjectDefault" if user => continue,
                "Manual" => EScreenPercentageMode::Manual,
                "BasedOnDPIScale" => EScreenPercentageMode::BasedOnDPIScale,
                "BasedOnDisplayResolution" => EScreenPercentageMode::BasedOnDisplayResolution,
                _ => return Err(format!("Unknown {section}.{key}: {raw}")),
            };
            self.preference[i] = user;
        }
        for (key, value) in [
            ("ManualScreenPercentage", &mut self.manual),
            ("MinViewportRenderingResolution", &mut self.minimum),
            ("MaxViewportRenderingResolution", &mut self.maximum),
        ] {
            if !user
                || layers
                    .iter()
                    .rev()
                    .find_map(|f| f.get_bool(section, &format!("bOverride{key}")))
                    .unwrap_or(false)
            {
                *value = Self::number(layers, section, key, *value)
                    .map_err(|e| format!("Read viewport limits: {e}"))?;
            }
        }
        Ok(())
    }

    /// Convert a 16:9 vertical resolution target to a pixel budget.
    fn pixels(height: f32) -> f32 {
        height * height * (16. / 9.)
    }

    /// Interpolate pixel budgets and maintain the endpoint ratio outside the curve.
    fn display_target(&self, area: f32) -> f32 {
        let [a, b, c] = self.curve.map(|pair| pair.map(Self::pixels));
        if area <= a[0] {
            return a[1] / a[0];
        }
        if area >= c[0] {
            return c[1] / c[0];
        }
        let (lo, hi) = if area <= b[0] { (a, b) } else { (b, c) };
        let t = (area - lo[0]) / (hi[0] - lo[0]);
        (lo[1] + t * (hi[1] - lo[1])) / area
    }

    /// Resolve a linear render scale against the physical viewport and its pixel budget.
    pub fn resolve(&self, size: [i32; 2], dpi: f32, realtime: bool) -> f32 {
        let area = size[0].max(1) as f32 * size[1].max(1) as f32;
        let mut scale = match self.mode[usize::from(realtime)] {
            EScreenPercentageMode::Manual => self.manual / 100.,
            EScreenPercentageMode::BasedOnDPIScale => 1. / dpi.max(f32::EPSILON),
            EScreenPercentageMode::BasedOnDisplayResolution => self.display_target(area).sqrt(),
        };
        if self.maximum > 0. {
            scale = scale.min((Self::pixels(self.maximum) / area).sqrt());
        }
        if self.minimum > 0. {
            scale = scale.max((Self::pixels(self.minimum) / area).sqrt().min(1.));
        }
        scale.clamp(0.25, 2.)
    }
}

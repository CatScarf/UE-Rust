/// Collision detector settings shared by broad and narrow phase queries.
#[derive(Clone, Debug, PartialEq)]
pub struct FCollisionDetectorSettings {
    pub bounds_expansion: f64,
    pub bounds_velocity_inflation: f64,
    pub max_velocity_bounds_expansion: f64,
    pub bounds_velocity_inflation_macd: f64,
    pub max_velocity_bounds_expansion_macd: f64,
    pub filtering_enabled: bool,
    pub defer_narrow_phase: bool,
    pub allow_manifolds: bool,
    pub allow_manifold_reuse: bool,
    pub allow_ccd: bool,
    pub allow_macd: bool,
    pub evolution_name: String,
}

impl Default for FCollisionDetectorSettings {
    /// Construct the upstream default collision detector settings.
    fn default() -> Self {
        Self {
            bounds_expansion: 0.,
            bounds_velocity_inflation: 0.,
            max_velocity_bounds_expansion: 0.,
            bounds_velocity_inflation_macd: 0.,
            max_velocity_bounds_expansion_macd: 0.,
            filtering_enabled: true,
            defer_narrow_phase: false,
            allow_manifolds: true,
            allow_manifold_reuse: true,
            allow_ccd: true,
            allow_macd: false,
            evolution_name: String::new(),
        }
    }
}

impl FCollisionDetectorSettings {
    /// Return the evolution debug name.
    pub fn get_name(&self) -> &str {
        &self.evolution_name
    }
}

/// Context passed to collision detection and mid-phase generation.
#[derive(Clone, Debug, Default)]
pub struct FCollisionContext {
    pub settings: Option<FCollisionDetectorSettings>,
    pub allocator: Option<usize>,
    pub mid_phase: Option<usize>,
}

impl FCollisionContext {
    /// Construct an empty collision context.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear settings, allocator and mid-phase references.
    pub fn reset(&mut self) {
        self.settings = None;
        self.allocator = None;
        self.mid_phase = None;
    }

    /// Borrow the active detector settings.
    pub fn get_settings(&self) -> Result<&FCollisionDetectorSettings, String> {
        self.settings
            .as_ref()
            .ok_or_else(|| "Collision context has no settings".to_string())
    }

    /// Replace the active detector settings.
    pub fn set_settings(&mut self, settings: FCollisionDetectorSettings) {
        self.settings = Some(settings);
    }

    /// Return the context allocator identifier.
    pub fn get_allocator(&self) -> Option<usize> {
        self.allocator
    }

    /// Replace the context allocator identifier.
    pub fn set_allocator(&mut self, allocator: Option<usize>) {
        self.allocator = allocator;
    }

    /// Return the legacy mid-phase identifier.
    pub fn get_mid_phase(&self) -> Option<usize> {
        self.mid_phase
    }

    /// Replace the legacy mid-phase identifier.
    pub fn set_mid_phase(&mut self, mid_phase: Option<usize>) {
        self.mid_phase = mid_phase;
    }
}

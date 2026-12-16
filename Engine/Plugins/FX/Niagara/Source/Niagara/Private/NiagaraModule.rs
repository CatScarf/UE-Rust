use crate::niagara_component_settings::{
    FNiagaraComponentSettingsState, FNiagaraHardwareEnvironment,
};
use crate::niagara_debugger_client::FNiagaraDebuggerClient;
use crate::niagara_trace::FNiagaraInsights;

/// Asset tag importance classification matching `ENiagaraAssetTagDefinitionImportance`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraAssetTagDefinitionImportance {
    Primary,
    Secondary,
    Internal,
}

/// Asset tag definition matching `FNiagaraAssetTagDefinition` constants in `NiagaraModule.cpp`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraAssetTagDefinition {
    pub display_name: &'static str,
    pub asset_type_mask: u32,
    pub importance: ENiagaraAssetTagDefinitionImportance,
    pub color: [f32; 4],
    pub guid: [u32; 4],
}

/// Bitmask constants matching `ENiagaraAssetLibraryAssetTypes`.
pub const ASSET_TYPE_EMITTERS: u32 = 1 << 0;
pub const ASSET_TYPE_SYSTEMS: u32 = 1 << 1;
pub const ASSET_TYPE_SCRIPTS: u32 = 1 << 2;

/// Built-in internal asset tag definitions matching `INiagaraModule::*TagDefinition`.
pub const INTERNAL_ASSET_TAG_DEFINITIONS: [FNiagaraAssetTagDefinition; 5] = [
    FNiagaraAssetTagDefinition {
        display_name: "Lightweight",
        asset_type_mask: ASSET_TYPE_SYSTEMS,
        importance: ENiagaraAssetTagDefinitionImportance::Primary,
        color: [1.0, 0.0, 0.0, 1.0],
        guid: [0xE173_7BF2, 0x5226_4191, 0xB9B9_AA5F, 0xFB8C_7412],
    },
    FNiagaraAssetTagDefinition {
        display_name: "Template",
        asset_type_mask: ASSET_TYPE_EMITTERS | ASSET_TYPE_SYSTEMS,
        importance: ENiagaraAssetTagDefinitionImportance::Primary,
        color: [1.0, 1.0, 0.0, 1.0],
        guid: [0xFC15_7AFA, 0x5026_4263, 0xB9A9_E658, 0xFFAC_2D22],
    },
    FNiagaraAssetTagDefinition {
        display_name: "Learning Content",
        asset_type_mask: ASSET_TYPE_EMITTERS | ASSET_TYPE_SYSTEMS | ASSET_TYPE_SCRIPTS,
        importance: ENiagaraAssetTagDefinitionImportance::Primary,
        color: [0.0, 1.0, 0.0, 1.0],
        guid: [0xFCF2_1AFA, 0x5076_4BFA, 0xB9B2_E618, 0xF2A0_CD6F],
    },
    FNiagaraAssetTagDefinition {
        display_name: "Hidden in Asset Browser",
        asset_type_mask: ASSET_TYPE_EMITTERS | ASSET_TYPE_SYSTEMS | ASSET_TYPE_SCRIPTS,
        importance: ENiagaraAssetTagDefinitionImportance::Internal,
        color: [0.0, 0.0, 0.0, 1.0],
        guid: [0xC7B2_F2A1, 0x7176_2AFB, 0x51BD_E232, 0x8CA4_BBA3],
    },
    FNiagaraAssetTagDefinition {
        display_name: "Deprecated",
        asset_type_mask: ASSET_TYPE_EMITTERS | ASSET_TYPE_SYSTEMS | ASSET_TYPE_SCRIPTS,
        importance: ENiagaraAssetTagDefinitionImportance::Internal,
        color: [0.0, 0.0, 0.0, 1.0],
        guid: [0xF1F2_F2FB, 0x50C6_4AF9, 0xB6BC_E631, 0x32C4_CC61],
    },
];

/// Map a full-precision Niagara type name to its Half variant matching `FNiagaraTypeDefinition::GetHalfVariant`.
pub fn get_half_variant_type_name(type_name: &str) -> Option<&'static str> {
    match type_name {
        "Float" => Some("Half"),
        "Vec2" => Some("HalfVec2"),
        "Vec3" | "Position" => Some("HalfVec3"),
        "Vec4" | "Color" | "Quat" => Some("HalfVec4"),
        _ => None,
    }
}

/// Return true when `type_name` is one of the 4 half-precision types matching `FNiagaraTypeDefinition::IsHalfType`.
pub fn is_half_type_name(type_name: &str) -> bool {
    matches!(type_name, "Half" | "HalfVec2" | "HalfVec3" | "HalfVec4")
}

/// Niagara runtime module controller matching UE `INiagaraModule`.
#[derive(Clone, Debug)]
pub struct FNiagaraModuleRuntime {
    pub module_started: bool,
    pub engine_global_spawn_count_scale: f32,
    pub engine_global_system_count_scale: f32,
    pub use_global_fx_budget: bool,
    pub max_compile_poll_time_per_frame: f32,
    pub data_channels_enabled: bool,
    pub data_channel_refresh_requested: bool,
    pub data_channel_refresh_count: u32,
    pub data_channel_reinit_count: u32,
    pub compile_poll_cycles: u32,
    pub component_settings: FNiagaraComponentSettingsState,
    pub insights: FNiagaraInsights,
    pub debugger_client: Option<FNiagaraDebuggerClient>,
}

impl Default for FNiagaraModuleRuntime {
    /// Construct unstarted module state with UE 6 default CVar values.
    fn default() -> Self {
        Self {
            module_started: false,
            engine_global_spawn_count_scale: 1.0,
            engine_global_system_count_scale: 1.0,
            use_global_fx_budget: true,
            max_compile_poll_time_per_frame: 0.016,
            data_channels_enabled: true,
            data_channel_refresh_requested: false,
            data_channel_refresh_count: 0,
            data_channel_reinit_count: 0,
            compile_poll_cycles: 0,
            component_settings: FNiagaraComponentSettingsState::default(),
            insights: FNiagaraInsights::default(),
            debugger_client: None,
        }
    }
}

impl FNiagaraModuleRuntime {
    /// Initialize Niagara runtime subsystems matching `INiagaraModule::StartupModule`.
    pub fn startup_module(
        &mut self,
        is_running_cook_commandlet: bool,
        session_id: u64,
        instance_id: u64,
    ) {
        if is_running_cook_commandlet {
            self.data_channels_enabled = false;
        }
        self.debugger_client = Some(FNiagaraDebuggerClient::new(
            session_id,
            instance_id,
            "NiagaraRuntime",
        ));
        self.module_started = true;
    }

    /// Tear down Niagara runtime subsystems matching `INiagaraModule::ShutdownModule`.
    pub fn shutdown_module(&mut self) {
        self.module_started = false;
        self.debugger_client = None;
        self.insights.channel_active = false;
        self.insights.update();
    }

    /// Handle `fx.Niagara.DataChannels.Enabled` updates matching `OnDataChannelsEnabledChanged`.
    pub fn on_data_channels_enabled_changed(
        &mut self,
        requested_enabled: bool,
        is_running_cook_commandlet: bool,
    ) {
        if is_running_cook_commandlet {
            self.data_channels_enabled = false;
            return;
        }
        self.data_channels_enabled = requested_enabled;
        if !self.module_started {
            return;
        }
        self.data_channel_reinit_count += 1;
    }

    /// Per-frame hook updating Insights, component deny-list settings, and scalability (`OnBeginFrame`).
    pub fn on_begin_frame(&mut self, env: &FNiagaraHardwareEnvironment) {
        self.insights.update();
        self.component_settings.update_settings(env);
    }

    /// World-tick-start hook polling compiles within frame budget and refreshing data channels (`OnWorldTickStart`).
    pub fn on_world_tick_start(
        &mut self,
        pending_system_compiles: u32,
        per_poll_seconds: f32,
    ) -> u32 {
        let mut polled = 0u32;
        let mut elapsed = 0.0f32;
        for _ in 0..pending_system_compiles {
            polled += 1;
            elapsed += per_poll_seconds;
            if elapsed > self.max_compile_poll_time_per_frame {
                break;
            }
        }
        self.compile_poll_cycles += polled;
        self.refresh_data_channels();
        polled
    }

    /// Flush deferred data channel refresh flag matching `RefreshDataChannels`.
    pub fn refresh_data_channels(&mut self) -> bool {
        if self.data_channel_refresh_requested {
            self.data_channel_refresh_requested = false;
            self.data_channel_refresh_count += 1;
            return true;
        }
        false
    }

    /// Return all built-in asset tag definitions matching `GetInternalAssetTagDefinitions`.
    pub fn get_internal_asset_tag_definitions(&self) -> &'static [FNiagaraAssetTagDefinition] {
        &INTERNAL_ASSET_TAG_DEFINITIONS
    }
}

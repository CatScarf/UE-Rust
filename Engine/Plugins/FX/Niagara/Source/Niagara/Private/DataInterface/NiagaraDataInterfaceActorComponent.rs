use crate::niagara_types::FNiagaraLWCConverter;
use hashbrown::HashMap;

/// Source resolution priority mode matching UE `ENDIActorComponentSourceMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDIActorComponentSourceMode {
    #[default]
    Default,
    AttachParent,
    LocalPlayer,
}

/// Function upgrade version enum matching `FNiagaraActorDIFunctionVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FNiagaraActorDIFunctionVersion {
    InitialVersion = 0,
    LWCConversion = 1,
}

impl FNiagaraActorDIFunctionVersion {
    /// Latest function signature version.
    pub const LATEST: Self = Self::LWCConversion;
}

/// Snapshot of a bound actor or scene component transform, velocity, and tick groups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FActorComponentSnapshot {
    pub translation: [f64; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub velocity: [f32; 3],
    pub tick_group: u8,
    pub end_tick_group: u8,
}

impl Default for FActorComponentSnapshot {
    /// Construct an identity component transform with zero velocity.
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            velocity: [0.0; 3],
            tick_group: 0,
            end_tick_group: 0,
        }
    }
}

/// Resolution inputs supplied on game-thread tick for `ResolveComponent`.
#[derive(Clone, Debug, Default)]
pub struct FActorComponentResolveContext {
    pub attach_parent: Option<FActorComponentSnapshot>,
    pub local_players: Vec<(i32, FActorComponentSnapshot)>,
    pub user_param_binding: Option<FActorComponentSnapshot>,
    pub source_actor_ref: Option<FActorComponentSnapshot>,
    pub system_lwc_tile_origin: [f64; 3],
}

/// Game-thread per-instance state matching `NDIActorComponentLocal::FInstanceData_GameThread`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FActorComponentInstanceDataGT {
    pub b_cached_valid: bool,
    pub cached_translation: [f32; 3],
    pub cached_rotation: [f32; 4],
    pub cached_scale: [f32; 3],
    pub cached_velocity: [f32; 3],
    pub cached_tick_group: Option<(u8, u8)>,
}

impl Default for FActorComponentInstanceDataGT {
    /// Construct an invalid identity snapshot.
    fn default() -> Self {
        Self {
            b_cached_valid: false,
            cached_translation: [0.0; 3],
            cached_rotation: [0.0, 0.0, 0.0, 1.0],
            cached_scale: [1.0, 1.0, 1.0],
            cached_velocity: [0.0; 3],
            cached_tick_group: None,
        }
    }
}

/// Game-to-render transfer payload matching `NDIActorComponentLocal::FGameToRenderInstanceData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FActorComponentGameToRenderData {
    pub b_cached_valid: bool,
    pub cached_translation: [f32; 3],
    pub cached_rotation: [f32; 4],
    pub cached_scale: [f32; 3],
    pub cached_velocity: [f32; 3],
}

impl Default for FActorComponentGameToRenderData {
    /// Construct an invalid identity render-thread snapshot.
    fn default() -> Self {
        Self {
            b_cached_valid: false,
            cached_translation: [0.0; 3],
            cached_rotation: [0.0, 0.0, 0.0, 1.0],
            cached_scale: [1.0, 1.0, 1.0],
            cached_velocity: [0.0; 3],
        }
    }
}

/// Shader parameters matching `UNiagaraDataInterfaceActorComponent::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FActorComponentShaderParameters {
    pub valid: u32,
    pub matrix: [[f32; 4]; 4],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub velocity: [f32; 3],
}

/// Render-thread proxy matching `NDIActorComponentLocal::FNDIProxy`.
#[derive(Clone, Debug, Default)]
pub struct FActorComponentProxy {
    pub system_instances_to_instance_data_rt: HashMap<u64, FActorComponentGameToRenderData>,
}

impl FActorComponentProxy {
    /// Consume transferred game-thread state matching `ConsumePerInstanceDataFromGameThread`.
    pub fn consume_per_instance_data_from_gt(
        &mut self,
        instance_id: u64,
        from_gt: FActorComponentGameToRenderData,
    ) {
        self.system_instances_to_instance_data_rt
            .insert(instance_id, from_gt);
    }
}

/// Build a row-major TRS 4x4 matrix from translation, quaternion `(x, y, z, w)`, and scale.
fn compose_trs_matrix(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> [[f32; 4]; 4] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let x2 = x + x;
    let y2 = y + y;
    let z2 = z + z;
    let xx = x * x2;
    let xy = x * y2;
    let xz = x * z2;
    let yy = y * y2;
    let yz = y * z2;
    let zz = z * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;

    [
        [
            (1.0 - (yy + zz)) * s[0],
            (xy + wz) * s[0],
            (xz - wy) * s[0],
            0.0,
        ],
        [
            (xy - wz) * s[1],
            (1.0 - (xx + zz)) * s[1],
            (yz + wx) * s[1],
            0.0,
        ],
        [
            (xz + wy) * s[2],
            (yz - wx) * s[2],
            (1.0 - (xx + yy)) * s[2],
            0.0,
        ],
        [t[0], t[1], t[2], 1.0],
    ]
}

/// Actor and component transform/velocity data interface matching `UNiagaraDataInterfaceActorComponent`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceActorComponent {
    pub source_mode: ENDIActorComponentSourceMode,
    pub local_player_index: i32,
    pub source_actor_ref_path: String,
    pub actor_or_component_parameter: String,
    pub b_require_current_frame_data: bool,
    pub instance_data_gt: HashMap<u64, FActorComponentInstanceDataGT>,
    pub proxy: FActorComponentProxy,
}

impl Default for UNiagaraDataInterfaceActorComponent {
    /// Construct with UE defaults (`Default` mode, `b_require_current_frame_data = true`).
    fn default() -> Self {
        Self {
            source_mode: ENDIActorComponentSourceMode::Default,
            local_player_index: 0,
            source_actor_ref_path: String::new(),
            actor_or_component_parameter: String::new(),
            b_require_current_frame_data: true,
            instance_data_gt: HashMap::new(),
            proxy: FActorComponentProxy::default(),
        }
    }
}

impl UNiagaraDataInterfaceActorComponent {
    /// Supported GPU HLSL function names matching `GetFunctionHLSL`.
    pub const GPU_FUNCTIONS: [&'static str; 3] = ["GetMatrix", "GetTransform", "GetVelocity"];

    /// Return true for both CPU and GPU targets matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self) -> bool {
        true
    }

    /// Return true when `function_name` is a supported ActorComponent GPU function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }

    /// Resolve the active component snapshot according to `source_mode` matching `ResolveComponent`.
    pub fn resolve_component(
        &self,
        ctx: &FActorComponentResolveContext,
    ) -> Option<FActorComponentSnapshot> {
        match self.source_mode {
            ENDIActorComponentSourceMode::AttachParent => {
                if let Some(attach) = ctx.attach_parent {
                    return Some(attach);
                }
            }
            ENDIActorComponentSourceMode::LocalPlayer => {
                if let Some((_, snap)) = ctx
                    .local_players
                    .iter()
                    .find(|(idx, _)| *idx == self.local_player_index)
                {
                    return Some(*snap);
                }
            }
            ENDIActorComponentSourceMode::Default => {}
        }
        ctx.user_param_binding.or(ctx.source_actor_ref)
    }

    /// Initialize game-thread per-instance data matching `InitPerInstanceData`.
    pub fn init_per_instance_data(
        &mut self,
        system_instance_id: u64,
        ctx: &FActorComponentResolveContext,
    ) -> bool {
        let mut gt = FActorComponentInstanceDataGT::default();
        if let Some(snap) = self.resolve_component(ctx) {
            gt.cached_tick_group = Some((snap.tick_group, snap.end_tick_group));
        }
        self.instance_data_gt.insert(system_instance_id, gt);
        true
    }

    /// Destroy game-thread and render-thread per-instance data matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.instance_data_gt.remove(&system_instance_id);
        self.proxy
            .system_instances_to_instance_data_rt
            .remove(&system_instance_id);
    }

    /// Cache LWC-rebased transform and velocity on game-thread tick matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        ctx: &FActorComponentResolveContext,
    ) -> bool {
        let resolved = self.resolve_component(ctx);
        let Some(gt) = self.instance_data_gt.get_mut(&system_instance_id) else {
            return true;
        };
        gt.b_cached_valid = false;
        gt.cached_translation = [0.0; 3];
        gt.cached_rotation = [0.0, 0.0, 0.0, 1.0];
        gt.cached_scale = [1.0, 1.0, 1.0];
        gt.cached_velocity = [0.0; 3];
        if let Some(snap) = resolved {
            let converter = FNiagaraLWCConverter::new(ctx.system_lwc_tile_origin);
            gt.b_cached_valid = true;
            gt.cached_translation =
                converter.convert_world_to_simulation_position(snap.translation);
            gt.cached_rotation = snap.rotation;
            gt.cached_scale = snap.scale;
            gt.cached_velocity = snap.velocity;
        }
        if self.b_require_current_frame_data {
            gt.cached_tick_group = resolved.map(|s| (s.tick_group, s.end_tick_group));
        }
        false
    }

    /// Snapshot game-thread state for render-thread transfer matching `ProvidePerInstanceDataForRenderThread`.
    pub fn provide_per_instance_data_for_rt(
        &self,
        system_instance_id: u64,
    ) -> Option<FActorComponentGameToRenderData> {
        self.instance_data_gt
            .get(&system_instance_id)
            .map(|gt| FActorComponentGameToRenderData {
                b_cached_valid: gt.b_cached_valid,
                cached_translation: gt.cached_translation,
                cached_rotation: gt.cached_rotation,
                cached_scale: gt.cached_scale,
                cached_velocity: gt.cached_velocity,
            })
    }

    /// Compute the prerequisite tick group clamped to `[first_tick_group, last_tick_group]` matching `CalculateTickGroup`.
    pub fn calculate_tick_group(
        &self,
        system_instance_id: u64,
        first_tick_group: u8,
        last_tick_group: u8,
    ) -> u8 {
        if self.b_require_current_frame_data
            && let Some(gt) = self.instance_data_gt.get(&system_instance_id)
            && let Some((start_tg, end_tg)) = gt.cached_tick_group
        {
            return start_tg
                .max(end_tg)
                .saturating_add(1)
                .clamp(first_tick_group, last_tick_group);
        }
        first_tick_group
    }

    /// Build shader parameters from render-thread state matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        system_instance_id: u64,
    ) -> FActorComponentShaderParameters {
        let rt = self
            .proxy
            .system_instances_to_instance_data_rt
            .get(&system_instance_id)
            .copied()
            .unwrap_or_default();
        FActorComponentShaderParameters {
            valid: u32::from(rt.b_cached_valid),
            matrix: compose_trs_matrix(rt.cached_translation, rt.cached_rotation, rt.cached_scale),
            rotation: rt.cached_rotation,
            scale: rt.cached_scale,
            velocity: rt.cached_velocity,
        }
    }

    /// Return `(is_valid, matrix)` matching `VMGetMatrix`.
    pub fn vm_get_matrix(&self, system_instance_id: u64) -> (bool, [[f32; 4]; 4]) {
        let gt = self
            .instance_data_gt
            .get(&system_instance_id)
            .copied()
            .unwrap_or_default();
        (
            gt.b_cached_valid,
            compose_trs_matrix(gt.cached_translation, gt.cached_rotation, gt.cached_scale),
        )
    }

    /// Return `(is_valid, position, rotation, scale)` matching `VMGetTransform`.
    pub fn vm_get_transform(
        &self,
        system_instance_id: u64,
    ) -> (bool, [f32; 3], [f32; 4], [f32; 3]) {
        let gt = self
            .instance_data_gt
            .get(&system_instance_id)
            .copied()
            .unwrap_or_default();
        (
            gt.b_cached_valid,
            gt.cached_translation,
            gt.cached_rotation,
            gt.cached_scale,
        )
    }

    /// Return `(is_valid, velocity)` matching `VMGetPhysicsVelocity`.
    pub fn vm_get_physics_velocity(&self, system_instance_id: u64) -> (bool, [f32; 3]) {
        let gt = self
            .instance_data_gt
            .get(&system_instance_id)
            .copied()
            .unwrap_or_default();
        (gt.b_cached_valid, gt.cached_velocity)
    }

    /// Upgrade legacy function signatures to `LWCConversion` matching `UpgradeFunctionCall`.
    pub fn upgrade_function_version(function_name: &str, version: &mut u32) -> bool {
        if *version < FNiagaraActorDIFunctionVersion::LWCConversion as u32
            && Self::supports_gpu_function(function_name)
        {
            *version = FNiagaraActorDIFunctionVersion::LATEST as u32;
            return true;
        }
        false
    }

    /// Compare configuration equality matching `UNiagaraDataInterfaceActorComponent::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.source_actor_ref_path == other.source_actor_ref_path
            && self.actor_or_component_parameter == other.actor_or_component_parameter
            && self.source_mode == other.source_mode
            && self.local_player_index == other.local_player_index
            && self.b_require_current_frame_data == other.b_require_current_frame_data
    }

    /// Copy configuration properties to `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.source_mode = self.source_mode;
        destination.local_player_index = self.local_player_index;
        destination.source_actor_ref_path = self.source_actor_ref_path.clone();
        destination.actor_or_component_parameter = self.actor_or_component_parameter.clone();
        destination.b_require_current_frame_data = self.b_require_current_frame_data;
    }
}

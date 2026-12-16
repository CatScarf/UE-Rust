use std::collections::BTreeMap;

use crate::ndi_render_target_sim_cache_data::UNDIRenderTargetSimCacheData;

/// Maximum texture dimension clamped by `VMSetSize` / `InitPerInstanceData`.
pub const RT2D_MAX_TEXTURE_DIMENSIONS: i32 = 16_384;

/// HLSL template shader path matching `NDIRenderTarget2DLocal::TemplateShaderFile`.
pub const NDI_RT2D_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceRenderTarget2DTemplate.ush";

/// RenderTarget2D function schema versions matching `FNDIRenderTarget2DFunctionVersion`.
pub const RT2D_FUNC_VER_INITIAL: u32 = 0;
/// Added optional `Enabled` input to `SetRenderTargetValue`.
pub const RT2D_FUNC_VER_ADDED_OPTIONAL_EXECUTE: u32 = 1;
/// Added `MipLevel` input to `SampleRenderTargetValue`.
pub const RT2D_FUNC_VER_ADDED_MIP_LEVEL: u32 = 2;
/// Added optional `Execute` input to `SetRenderTargetSize`.
pub const RT2D_FUNC_VER_ADDED_SET_SIZE_EXECUTE: u32 = 3;

/// Mip generation cadence matching `ENiagaraMipMapGeneration`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRt2DMipMapGeneration {
    #[default]
    Disabled,
    PostStage,
    PostSimulate,
}

/// Mip filtering mode matching `ENiagaraMipMapGenerationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRt2DMipMapGenerationType {
    #[default]
    Linear,
    Blur1,
    Blur2,
    Unfiltered,
}

/// Render target pixel format matching `ETextureRenderTargetFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRt2DFormat {
    R8,
    RG8,
    RGBA8,
    RGBA8Srgb,
    R16f,
    RG16f,
    #[default]
    RGBA16f,
    R32f,
    RG32f,
    RGBA32f,
}

impl ENiagaraRt2DFormat {
    /// Return bytes per pixel for memory accounting and sim cache readback.
    pub fn block_bytes(self) -> usize {
        match self {
            Self::R8 => 1,
            Self::RG8 | Self::R16f => 2,
            Self::RGBA8 | Self::RGBA8Srgb | Self::RG16f | Self::R32f => 4,
            Self::RGBA16f | Self::RG32f => 8,
            Self::RGBA32f => 16,
        }
    }
}

/// External user-supplied render target descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FExternalRenderTarget2DDesc {
    pub texture_id: u64,
    pub size: [i32; 2],
    pub auto_generate_mips: bool,
    pub format: ENiagaraRt2DFormat,
    pub mip_count: i32,
}

/// Per-instance game-thread state matching `FRenderTarget2DRWInstanceData_GameThread`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FRenderTarget2DRWInstanceDataGameThread {
    pub size: [i32; 2],
    pub mip_map_generation: ENiagaraRt2DMipMapGeneration,
    pub mip_map_generation_type: ENiagaraRt2DMipMapGenerationType,
    pub format: ENiagaraRt2DFormat,
    pub release_resources: bool,
    pub preview_texture: bool,
    pub target_texture_id: Option<u64>,
    pub target_texture_mips: i32,
    pub owns_allocated_target: bool,
}

impl Default for FRenderTarget2DRWInstanceDataGameThread {
    /// Construct a default game-thread RT2D instance.
    fn default() -> Self {
        Self {
            size: [256, 256],
            mip_map_generation: ENiagaraRt2DMipMapGeneration::Disabled,
            mip_map_generation_type: ENiagaraRt2DMipMapGenerationType::Linear,
            format: ENiagaraRt2DFormat::RGBA16f,
            release_resources: false,
            preview_texture: false,
            target_texture_id: None,
            target_texture_mips: 1,
            owns_allocated_target: false,
        }
    }
}

/// Per-instance render-thread state matching `FRenderTarget2DRWInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FRenderTarget2DRWInstanceDataRenderThread {
    pub size: [i32; 2],
    pub mip_levels: i32,
    pub mip_map_generation: ENiagaraRt2DMipMapGeneration,
    pub mip_map_generation_type: ENiagaraRt2DMipMapGenerationType,
    pub texture_id: Option<u64>,
    pub transient_rdg_bound: bool,
    pub rebuild_mips: bool,
    pub wrote_this_frame: bool,
    pub read_this_frame: bool,
    pub mips_generated_count: u32,
    pub multi_gpu_transfers: u32,
    pub memory_size_bytes: usize,
}

/// Bound shader parameter snapshot returned by `SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRt2DShaderParametersBinding {
    pub texture_size: [i32; 2],
    pub mip_levels: i32,
    pub rw_texture_bound: bool,
    pub srv_texture_bound: bool,
    pub used_black_srv_hazard_fallback: bool,
    pub used_empty_uav_fallback: bool,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxyRenderTarget2DProxy`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyRenderTarget2DProxy {
    pub system_instances_to_proxy_data_rt: BTreeMap<u64, FRenderTarget2DRWInstanceDataRenderThread>,
}

impl FNiagaraDataInterfaceProxyRenderTarget2DProxy {
    /// Generate mips after a simulation stage when configured (`PostStage`).
    pub fn post_stage(&mut self, system_instance_id: u64) -> bool {
        if let Some(proxy_data) = self
            .system_instances_to_proxy_data_rt
            .get_mut(&system_instance_id)
            && proxy_data.rebuild_mips
            && proxy_data.mip_map_generation == ENiagaraRt2DMipMapGeneration::PostStage
        {
            proxy_data.rebuild_mips = false;
            if proxy_data.transient_rdg_bound {
                proxy_data.mips_generated_count += 1;
                return true;
            }
        }
        false
    }

    /// Generate post-simulate mips, flag multi-GPU transfer, and clear per-frame state (`PostSimulate`).
    pub fn post_simulate(&mut self, system_instance_id: u64) {
        let Some(proxy_data) = self
            .system_instances_to_proxy_data_rt
            .get_mut(&system_instance_id)
        else {
            return;
        };
        if proxy_data.rebuild_mips
            && proxy_data.mip_map_generation == ENiagaraRt2DMipMapGeneration::PostSimulate
            && proxy_data.transient_rdg_bound
        {
            proxy_data.mips_generated_count += 1;
        }
        if proxy_data.wrote_this_frame && proxy_data.transient_rdg_bound {
            proxy_data.multi_gpu_transfers += 1;
        }
        proxy_data.rebuild_mips = false;
        proxy_data.read_this_frame = false;
        proxy_data.wrote_this_frame = false;
        proxy_data.transient_rdg_bound = false;
    }

    /// Return direct compute dispatch thread dimensions matching `GetDispatchArgs`.
    pub fn get_dispatch_args(&self, system_instance_id: u64) -> Option<[i32; 2]> {
        self.system_instances_to_proxy_data_rt
            .get(&system_instance_id)
            .map(|d| d.size)
    }
}

/// Upgradeable RT2D function call descriptor matching `UpgradeFunctionCall`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FRt2DFunctionCallInfo {
    pub name: String,
    pub function_version: u32,
    pub input_names: Vec<String>,
}

/// 2D read/write render target data interface matching UE `UNiagaraDataInterfaceRenderTarget2D`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceRenderTarget2D {
    pub size: [i32; 2],
    pub mip_map_generation: ENiagaraRt2DMipMapGeneration,
    pub mip_map_generation_type: ENiagaraRt2DMipMapGenerationType,
    pub override_render_target_format: ENiagaraRt2DFormat,
    pub inherit_user_parameter_settings: bool,
    pub override_format: bool,
    pub preview_render_target: bool,
    pub resolution_multiplier: f32,
    pub next_allocated_texture_id: u64,
    pub proxy: FNiagaraDataInterfaceProxyRenderTarget2DProxy,
}

impl Default for UNiagaraDataInterfaceRenderTarget2D {
    /// Construct UE defaults for `UNiagaraDataInterfaceRenderTarget2D`.
    fn default() -> Self {
        Self {
            size: [256, 256],
            mip_map_generation: ENiagaraRt2DMipMapGeneration::Disabled,
            mip_map_generation_type: ENiagaraRt2DMipMapGenerationType::Linear,
            override_render_target_format: ENiagaraRt2DFormat::RGBA16f,
            inherit_user_parameter_settings: false,
            override_format: false,
            preview_render_target: false,
            resolution_multiplier: 1.0,
            next_allocated_texture_id: 1000,
            proxy: FNiagaraDataInterfaceProxyRenderTarget2DProxy::default(),
        }
    }
}

impl UNiagaraDataInterfaceRenderTarget2D {
    /// Upgrade legacy RT2D function calls through versions 0..3 (`UpgradeFunctionCall`).
    pub fn upgrade_function_call(call: &mut FRt2DFunctionCallInfo) -> bool {
        let mut changed = false;
        if call.function_version < RT2D_FUNC_VER_ADDED_OPTIONAL_EXECUTE
            && call.name == "SetRenderTargetValue"
            && call.input_names.len() == 4
        {
            call.input_names.insert(1, "Enabled".to_string());
            changed = true;
        }
        if call.function_version < RT2D_FUNC_VER_ADDED_MIP_LEVEL
            && call.name == "SampleRenderTargetValue"
        {
            call.input_names.push("MipLevel".to_string());
            changed = true;
        }
        if call.function_version < RT2D_FUNC_VER_ADDED_SET_SIZE_EXECUTE
            && call.name == "SetRenderTargetSize"
            && call.input_names.len() == 3
        {
            call.input_names.push("Execute".to_string());
            changed = true;
        }
        call.function_version = RT2D_FUNC_VER_ADDED_SET_SIZE_EXECUTE;
        changed
    }

    /// Initialize per-instance game-thread data applying `resolution_multiplier` (`InitPerInstanceData`).
    pub fn init_per_instance_data(&self) -> FRenderTarget2DRWInstanceDataGameThread {
        let w = ((self.size[0] as f32 * self.resolution_multiplier) as i32)
            .clamp(1, RT2D_MAX_TEXTURE_DIMENSIONS);
        let h = ((self.size[1] as f32 * self.resolution_multiplier) as i32)
            .clamp(1, RT2D_MAX_TEXTURE_DIMENSIONS);
        FRenderTarget2DRWInstanceDataGameThread {
            size: [w, h],
            mip_map_generation: self.mip_map_generation,
            mip_map_generation_type: self.mip_map_generation_type,
            format: if self.override_format {
                self.override_render_target_format
            } else {
                ENiagaraRt2DFormat::RGBA16f
            },
            release_resources: false,
            preview_texture: self.preview_render_target,
            target_texture_id: None,
            target_texture_mips: 1,
            owns_allocated_target: false,
        }
    }

    /// Destroy per-instance render-thread proxy state (`DestroyPerInstanceData`).
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.proxy
            .system_instances_to_proxy_data_rt
            .remove(&system_instance_id);
    }

    /// Resize render target from single-instance system/emitter VM script (`VMSetSize`).
    pub fn vm_set_size(
        &self,
        inst: &mut FRenderTarget2DRWInstanceDataGameThread,
        num_instances: usize,
        size_x: i32,
        size_y: i32,
        execute: bool,
    ) -> bool {
        let success = num_instances == 1 && size_x >= 0 && size_y >= 0 && execute;
        if success {
            inst.release_resources = false;
            inst.size[0] = ((size_x as f32 * self.resolution_multiplier) as i32)
                .clamp(1, RT2D_MAX_TEXTURE_DIMENSIONS);
            inst.size[1] = ((size_y as f32 * self.resolution_multiplier) as i32)
                .clamp(1, RT2D_MAX_TEXTURE_DIMENSIONS);
        }
        success
    }

    /// Release backing render target and shrink logical size to 1x1 (`VMReleaseResources`).
    pub fn vm_release_resources(
        &self,
        inst: &mut FRenderTarget2DRWInstanceDataGameThread,
        execute: bool,
    ) {
        if execute {
            inst.release_resources = true;
            inst.size = [1, 1];
        }
    }

    /// Compute mip count matching `VMGetNumMipLevels` (`floor_log2(max(w, h)) + 1`).
    pub fn vm_get_num_mip_levels(&self, inst: &FRenderTarget2DRWInstanceDataGameThread) -> i32 {
        if inst.target_texture_id.is_some() {
            inst.target_texture_mips
        } else if inst.mip_map_generation != ENiagaraRt2DMipMapGeneration::Disabled {
            let max_dim = inst.size[0].max(inst.size[1]).max(1) as u32;
            (31 - max_dim.leading_zeros()) as i32 + 1
        } else {
            1
        }
    }

    /// Apply user-parameter texture inheritance matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &self,
        inst: &mut FRenderTarget2DRWInstanceDataGameThread,
        user_target: Option<FExternalRenderTarget2DDesc>,
    ) -> bool {
        if !inst.release_resources {
            if let Some(ext) = user_target
                && inst.target_texture_id != Some(ext.texture_id)
            {
                inst.target_texture_id = Some(ext.texture_id);
                inst.target_texture_mips = ext.mip_count.max(1);
                inst.owns_allocated_target = false;
            }
            if self.inherit_user_parameter_settings
                && let Some(ext) = user_target
            {
                inst.size = ext.size;
                if ext.auto_generate_mips {
                    inst.mip_map_generation =
                        if self.mip_map_generation == ENiagaraRt2DMipMapGeneration::Disabled {
                            ENiagaraRt2DMipMapGeneration::PostStage
                        } else {
                            self.mip_map_generation
                        };
                    inst.mip_map_generation_type = self.mip_map_generation_type;
                } else {
                    inst.mip_map_generation = ENiagaraRt2DMipMapGeneration::Disabled;
                    inst.mip_map_generation_type = ENiagaraRt2DMipMapGenerationType::Unfiltered;
                }
                inst.format = ext.format;
            }
        }
        false
    }

    /// Allocate or release render targets and push render-thread proxy state (`PerInstanceTickPostSimulate`).
    pub fn per_instance_tick_post_simulate(
        &mut self,
        system_instance_id: u64,
        inst: &mut FRenderTarget2DRWInstanceDataGameThread,
    ) -> bool {
        if inst.release_resources {
            inst.target_texture_id = None;
            inst.owns_allocated_target = false;
        } else if !self.inherit_user_parameter_settings && inst.target_texture_id.is_none() {
            self.next_allocated_texture_id += 1;
            inst.target_texture_id = Some(self.next_allocated_texture_id);
            inst.owns_allocated_target = true;
            inst.target_texture_mips =
                if inst.mip_map_generation != ENiagaraRt2DMipMapGeneration::Disabled {
                    let max_dim = inst.size[0].max(inst.size[1]).max(1) as u32;
                    (31 - max_dim.leading_zeros()) as i32 + 1
                } else {
                    1
                };
        }

        let rt = self
            .proxy
            .system_instances_to_proxy_data_rt
            .entry(system_instance_id)
            .or_default();
        rt.size = inst.size;
        rt.mip_levels = if inst.target_texture_id.is_some() {
            inst.target_texture_mips
        } else {
            1
        };
        rt.mip_map_generation = inst.mip_map_generation;
        rt.mip_map_generation_type = inst.mip_map_generation_type;
        rt.texture_id = inst.target_texture_id;
        rt.memory_size_bytes = if inst.target_texture_id.is_some() {
            (inst.size[0].max(0) as usize)
                * (inst.size[1].max(0) as usize)
                * inst.format.block_bytes()
        } else {
            0
        };
        false
    }

    /// Bind shader parameters with read+write hazard protection matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &mut self,
        system_instance_id: u64,
        wants_rw_uav: bool,
        wants_read_srv: bool,
    ) -> FRt2DShaderParametersBinding {
        let Some(rt) = self
            .proxy
            .system_instances_to_proxy_data_rt
            .get_mut(&system_instance_id)
        else {
            return FRt2DShaderParametersBinding::default();
        };
        if !rt.transient_rdg_bound && rt.texture_id.is_some() {
            rt.transient_rdg_bound = true;
        }

        let mut binding = FRt2DShaderParametersBinding {
            texture_size: rt.size,
            mip_levels: rt.mip_levels,
            ..Default::default()
        };
        if wants_rw_uav {
            if rt.transient_rdg_bound {
                binding.rw_texture_bound = true;
                rt.rebuild_mips = true;
                rt.wrote_this_frame = true;
            } else {
                binding.used_empty_uav_fallback = true;
            }
        }
        if wants_read_srv {
            if !wants_rw_uav && rt.transient_rdg_bound {
                rt.read_this_frame = true;
                binding.srv_texture_bound = true;
            } else {
                binding.used_black_srv_hazard_fallback = true;
            }
        }
        binding
    }

    /// Select sim-cache frame using `interp >= 0.5 ? frame_b : frame_a` (`SimCacheReadFrame`).
    pub fn sim_cache_select_frame(
        cache: &UNDIRenderTargetSimCacheData,
        frame_a: usize,
        frame_b: usize,
        frame_interp: f32,
    ) -> Option<usize> {
        let idx = if frame_interp >= 0.5 {
            frame_b
        } else {
            frame_a
        };
        if cache.has_pixel_data(idx) {
            Some(idx)
        } else {
            None
        }
    }
}

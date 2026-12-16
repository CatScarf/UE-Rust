use crate::niagara_types::FNiagaraLWCConverter;
use hashbrown::HashMap;

/// Maximum number of physical Runtime Virtual Texture layers supported by Niagara.
pub const MAX_RVT_LAYERS: usize = 3;

/// Runtime Virtual Texture material layout matching UE `ERuntimeVirtualTextureMaterialType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ERuntimeVirtualTextureMaterialType {
    BaseColor = 0,
    BaseColorNormalRoughness = 1,
    BaseColorNormalSpecular = 2,
    BaseColorNormalSpecularYCoCg = 3,
    BaseColorNormalSpecularMaskYCoCg = 4,
    WorldHeight = 5,
    Displacement = 6,
    #[default]
    Count = 7,
}

/// Function upgrade version enum matching `NDIVirtualTextureLocal::FNDIFunctionVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FNDIVirtualTextureFunctionVersion {
    InitialVersion = 0,
    AddInsideVolumeToSampleRVT = 1,
    AddNewChannels = 2,
}

impl FNDIVirtualTextureFunctionVersion {
    /// Latest function signature version.
    pub const LATEST: Self = Self::AddNewChannels;
}

/// CPU-accessible physical layer image for a Runtime Virtual Texture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FRuntimeVirtualTextureLayer {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<[f32; 4]>,
    pub is_srgb: bool,
    pub texture_uniforms: [u32; 4],
}

impl FRuntimeVirtualTextureLayer {
    /// Return true when this layer holds valid non-empty texel storage.
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.texels.len() == (self.width as usize).saturating_mul(self.height as usize)
    }

    /// Bilinearly sample clamped UV coordinates `[0, 1]` from this layer.
    pub fn sample_bilinear(&self, u: f32, v: f32) -> [f32; 4] {
        if !self.is_valid() {
            return [0.0; 4];
        }
        let w = self.width as usize;
        let h = self.height as usize;
        let fx = (u.clamp(0.0, 1.0) * (w as f32) - 0.5).clamp(0.0, (w - 1) as f32);
        let fy = (v.clamp(0.0, 1.0) * (h as f32) - 0.5).clamp(0.0, (h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let c00 = self.texels[y0 * w + x0];
        let c10 = self.texels[y0 * w + x1];
        let c01 = self.texels[y1 * w + x0];
        let c11 = self.texels[y1 * w + x1];
        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let a = c00[i] + (c10[i] - c00[i]) * tx;
            let b = c01[i] + (c11[i] - c01[i]) * tx;
            out[i] = a + (b - a) * ty;
        }
        out
    }
}

/// Allocated Runtime Virtual Texture descriptor matching `URuntimeVirtualTexture`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FRuntimeVirtualTextureAsset {
    pub material_type: ERuntimeVirtualTextureMaterialType,
    pub page_table_uniforms: [[u32; 4]; 2],
    pub uv_uniforms: [[f64; 4]; 3],
    pub world_height_unpack: [f32; 2],
    pub layers: [Option<FRuntimeVirtualTextureLayer>; MAX_RVT_LAYERS],
}

/// Output flags returned by `GetAttributesValid`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRVTAttributesValid {
    pub base_color_valid: bool,
    pub specular_valid: bool,
    pub roughness_valid: bool,
    pub normal_valid: bool,
    pub world_height_valid: bool,
    pub mask_valid: bool,
    pub displacement_valid: bool,
    pub mask4_valid: bool,
}

/// Sampled surface attributes returned by `SampleRVT`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FRVTSampleResult {
    pub inside_volume: bool,
    pub base_color: [f32; 3],
    pub specular: f32,
    pub roughness: f32,
    pub normal: [f32; 3],
    pub world_height: f32,
    pub mask: f32,
    pub displacement: f32,
    pub mask4: [f32; 4],
}

/// Shader parameters matching `NDIVirtualTextureLocal::FShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDIVirtualTextureShaderParameters {
    pub valid_layers_mask: u32,
    pub material_type: i32,
    pub page_table_uniforms: [[u32; 4]; 2],
    pub uv_uniforms: [[f32; 4]; 3],
    pub world_height_unpack: [f32; 2],
    pub layer_texture_uniforms: [[u32; 4]; MAX_RVT_LAYERS],
}

/// Render-thread per-instance RVT state matching `NDIVirtualTextureLocal::FNDInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIVirtualTextureInstanceDataRT {
    pub layers: [Option<FRuntimeVirtualTextureLayer>; MAX_RVT_LAYERS],
    pub material_type: ERuntimeVirtualTextureMaterialType,
    pub page_table_uniforms: [[u32; 4]; 2],
    pub uv_uniforms: [[f64; 4]; 3],
    pub world_height_unpack: [f32; 2],
}

/// Render-thread proxy storing active RVT instance bindings matching `NDIVirtualTextureLocal::FNDIProxy`.
#[derive(Clone, Debug, Default)]
pub struct FNDIVirtualTextureProxy {
    pub instance_data_rt: HashMap<u64, FNDIVirtualTextureInstanceDataRT>,
}

/// Runtime Virtual Texture sampling data interface matching `UNiagaraDataInterfaceVirtualTexture`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceVirtualTexture {
    pub texture: Option<FRuntimeVirtualTextureAsset>,
    pub texture_user_parameter: String,
    pub proxy: FNDIVirtualTextureProxy,
}

impl UNiagaraDataInterfaceVirtualTexture {
    /// Supported GPU HLSL function names exposed by `UNiagaraDataInterfaceVirtualTexture`.
    pub const GPU_FUNCTIONS: [&'static str; 2] = ["GetAttributesValid", "SampleRVT"];

    /// Return true only for GPU compute simulation targets matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self, is_gpu_compute_sim: bool) -> bool {
        is_gpu_compute_sim
    }

    /// Return true when `function_name` is a supported RVT GPU function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }

    /// Assign the default Runtime Virtual Texture asset matching `SetTexture`.
    pub fn set_texture(&mut self, texture: Option<FRuntimeVirtualTextureAsset>) {
        self.texture = texture;
    }

    /// Initialize per-instance state matching `InitPerInstanceData`.
    pub fn init_per_instance_data(&mut self, system_instance_id: u64) -> bool {
        self.proxy
            .instance_data_rt
            .entry(system_instance_id)
            .or_default();
        true
    }

    /// Remove render-thread state for `system_instance_id` matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.proxy.instance_data_rt.remove(&system_instance_id);
    }

    /// Synchronize active RVT asset (user override or default) into render-thread proxy matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        user_override: Option<&FRuntimeVirtualTextureAsset>,
    ) -> bool {
        let active = user_override.or(self.texture.as_ref());
        let rt_entry = self
            .proxy
            .instance_data_rt
            .entry(system_instance_id)
            .or_default();
        if let Some(rvt) = active {
            rt_entry.material_type = rvt.material_type;
            rt_entry.page_table_uniforms = rvt.page_table_uniforms;
            rt_entry.uv_uniforms = rvt.uv_uniforms;
            rt_entry.world_height_unpack = rvt.world_height_unpack;
            rt_entry.layers = rvt.layers.clone();
        } else {
            *rt_entry = FNDIVirtualTextureInstanceDataRT::default();
        }
        false
    }

    /// Build LWC-rebased shader parameters matching `UNiagaraDataInterfaceVirtualTexture::SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        system_instance_id: u64,
        system_lwc_tile_origin: [f64; 3],
    ) -> FNDIVirtualTextureShaderParameters {
        let Some(inst) = self.proxy.instance_data_rt.get(&system_instance_id) else {
            return FNDIVirtualTextureShaderParameters {
                material_type: ERuntimeVirtualTextureMaterialType::Count as i32,
                ..Default::default()
            };
        };
        let mut valid_mask = 0u32;
        let mut layer_uniforms = [[0u32; 4]; MAX_RVT_LAYERS];
        for (idx, layer_opt) in inst.layers.iter().enumerate() {
            if let Some(layer) = layer_opt
                && layer.is_valid()
            {
                valid_mask |= 1u32 << idx;
                layer_uniforms[idx] = layer.texture_uniforms;
            }
        }
        let converter = FNiagaraLWCConverter::new(system_lwc_tile_origin);
        let origin_rebased = converter.convert_world_to_simulation_position([
            inst.uv_uniforms[0][0],
            inst.uv_uniforms[0][1],
            inst.uv_uniforms[0][2],
        ]);
        FNDIVirtualTextureShaderParameters {
            valid_layers_mask: valid_mask,
            material_type: inst.material_type as i32,
            page_table_uniforms: inst.page_table_uniforms,
            uv_uniforms: [
                [
                    origin_rebased[0],
                    origin_rebased[1],
                    origin_rebased[2],
                    inst.uv_uniforms[0][3] as f32,
                ],
                [
                    inst.uv_uniforms[1][0] as f32,
                    inst.uv_uniforms[1][1] as f32,
                    inst.uv_uniforms[1][2] as f32,
                    inst.uv_uniforms[1][3] as f32,
                ],
                [
                    inst.uv_uniforms[2][0] as f32,
                    inst.uv_uniforms[2][1] as f32,
                    inst.uv_uniforms[2][2] as f32,
                    inst.uv_uniforms[2][3] as f32,
                ],
            ],
            world_height_unpack: inst.world_height_unpack,
            layer_texture_uniforms: layer_uniforms,
        }
    }

    /// Return which material channels are valid for `system_instance_id` matching `GetAttributesValid`.
    pub fn get_attributes_valid(&self, system_instance_id: u64) -> FRVTAttributesValid {
        let Some(inst) = self.proxy.instance_data_rt.get(&system_instance_id) else {
            return FRVTAttributesValid::default();
        };
        match inst.material_type {
            ERuntimeVirtualTextureMaterialType::BaseColor => FRVTAttributesValid {
                base_color_valid: true,
                ..Default::default()
            },
            ERuntimeVirtualTextureMaterialType::BaseColorNormalRoughness => FRVTAttributesValid {
                base_color_valid: true,
                roughness_valid: true,
                normal_valid: true,
                ..Default::default()
            },
            ERuntimeVirtualTextureMaterialType::BaseColorNormalSpecular
            | ERuntimeVirtualTextureMaterialType::BaseColorNormalSpecularYCoCg => {
                FRVTAttributesValid {
                    base_color_valid: true,
                    specular_valid: true,
                    roughness_valid: true,
                    normal_valid: true,
                    ..Default::default()
                }
            }
            ERuntimeVirtualTextureMaterialType::BaseColorNormalSpecularMaskYCoCg => {
                FRVTAttributesValid {
                    base_color_valid: true,
                    specular_valid: true,
                    roughness_valid: true,
                    normal_valid: true,
                    mask_valid: true,
                    ..Default::default()
                }
            }
            ERuntimeVirtualTextureMaterialType::WorldHeight => FRVTAttributesValid {
                world_height_valid: true,
                ..Default::default()
            },
            ERuntimeVirtualTextureMaterialType::Displacement => FRVTAttributesValid {
                displacement_valid: true,
                ..Default::default()
            },
            ERuntimeVirtualTextureMaterialType::Count => FRVTAttributesValid::default(),
        }
    }

    /// Sample Runtime Virtual Texture attributes at `world_position` matching `SampleRVT`.
    pub fn sample_rvt(
        &self,
        system_instance_id: u64,
        world_position: [f64; 3],
    ) -> FRVTSampleResult {
        let Some(inst) = self.proxy.instance_data_rt.get(&system_instance_id) else {
            return FRVTSampleResult::default();
        };
        let rel = [
            world_position[0] - inst.uv_uniforms[0][0],
            world_position[1] - inst.uv_uniforms[0][1],
            world_position[2] - inst.uv_uniforms[0][2],
        ];
        let u = (rel[0] * inst.uv_uniforms[1][0]
            + rel[1] * inst.uv_uniforms[1][1]
            + rel[2] * inst.uv_uniforms[1][2]) as f32;
        let v = (rel[0] * inst.uv_uniforms[2][0]
            + rel[1] * inst.uv_uniforms[2][1]
            + rel[2] * inst.uv_uniforms[2][2]) as f32;
        let inside = (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v);
        let layer0 = inst.layers[0]
            .as_ref()
            .map(|l| l.sample_bilinear(u, v))
            .unwrap_or([0.0; 4]);
        let layer1 = inst.layers[1]
            .as_ref()
            .map(|l| l.sample_bilinear(u, v))
            .unwrap_or([0.0; 4]);
        let layer2 = inst.layers[2]
            .as_ref()
            .map(|l| l.sample_bilinear(u, v))
            .unwrap_or([0.0; 4]);
        let mut out = FRVTSampleResult {
            inside_volume: inside,
            ..Default::default()
        };
        match inst.material_type {
            ERuntimeVirtualTextureMaterialType::BaseColor => {
                out.base_color = [layer0[0], layer0[1], layer0[2]];
            }
            ERuntimeVirtualTextureMaterialType::BaseColorNormalRoughness
            | ERuntimeVirtualTextureMaterialType::BaseColorNormalSpecular
            | ERuntimeVirtualTextureMaterialType::BaseColorNormalSpecularYCoCg
            | ERuntimeVirtualTextureMaterialType::BaseColorNormalSpecularMaskYCoCg => {
                out.base_color = [layer0[0], layer0[1], layer0[2]];
                let nx = layer1[0] * 2.0 - 1.0;
                let ny = layer1[1] * 2.0 - 1.0;
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                out.normal = [nx, ny, nz];
                out.roughness = layer1[2];
                out.specular = layer1[3];
                out.mask = layer2[0];
                out.mask4 = layer2;
            }
            ERuntimeVirtualTextureMaterialType::WorldHeight => {
                out.world_height =
                    layer0[0] * inst.world_height_unpack[0] + inst.world_height_unpack[1];
            }
            ERuntimeVirtualTextureMaterialType::Displacement => {
                out.displacement = layer0[0];
            }
            ERuntimeVirtualTextureMaterialType::Count => {}
        }
        out
    }

    /// Upgrade legacy `SampleRVT` / `GetAttributesValid` signatures matching `UpgradeFunctionCall`.
    pub fn upgrade_function_outputs(
        function_name: &str,
        version: &mut u32,
        outputs: &mut Vec<String>,
    ) -> bool {
        let mut modified = false;
        if *version < FNDIVirtualTextureFunctionVersion::AddInsideVolumeToSampleRVT as u32
            && function_name == "SampleRVT"
        {
            outputs.insert(0, "InsideVolume".to_string());
            modified = true;
        }
        if *version < FNDIVirtualTextureFunctionVersion::AddNewChannels as u32 {
            if function_name == "SampleRVT" {
                outputs.push("Displacement".to_string());
                outputs.push("Mask4".to_string());
                modified = true;
            } else if function_name == "GetAttributesValid" {
                outputs.push("DisplacementValid".to_string());
                outputs.push("Mask4Valid".to_string());
                modified = true;
            }
        }
        *version = FNDIVirtualTextureFunctionVersion::LATEST as u32;
        modified
    }

    /// Compare configuration equality matching `UNiagaraDataInterfaceVirtualTexture::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.texture == other.texture && self.texture_user_parameter == other.texture_user_parameter
    }

    /// Copy configuration properties to `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.texture = self.texture.clone();
        destination.texture_user_parameter = self.texture_user_parameter.clone();
    }
}

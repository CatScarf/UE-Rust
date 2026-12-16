use std::fmt::Write as _;
use std::sync::atomic::{AtomicI32, Ordering};

static GRID3D_USE_RGBA_GRID: AtomicI32 = AtomicI32::new(1);

/// Grid3D attribute storage and retrieval mode matching UE `EGridAttributeRetrievalMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EGridAttributeRetrievalMode {
    RGBAGrid = 0,
    Indirection = 1,
    NoIndirection = 2,
}

/// Named attribute descriptor inside a 3D grid collection matching `FAttributeInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FGrid3DAttributeInfo {
    pub name: String,
    pub num_channels: i32,
    pub attribute_index: i32,
    pub channel_offset: i32,
}

/// Attribute layout helper matching `FNiagaraDataInterfaceRWAttributeHelper`.
#[derive(Clone, Debug, Default)]
pub struct FGrid3DAttributeHelper {
    pub attributes: Vec<FGrid3DAttributeInfo>,
    pub use_indirection: bool,
    pub indirection_array_name: String,
}

impl FGrid3DAttributeHelper {
    /// Add a named attribute with `num_channels` channels, assigning contiguous offsets.
    pub fn add_attribute(&mut self, name: impl Into<String>, num_channels: i32) {
        let ch = num_channels.clamp(1, 4);
        let offset = self.get_total_channels();
        let attr_idx = self.attributes.len() as i32;
        self.attributes.push(FGrid3DAttributeInfo {
            name: name.into(),
            num_channels: ch,
            attribute_index: attr_idx,
            channel_offset: offset,
        });
    }

    /// Return total channel count summed across all registered attributes.
    pub fn get_total_channels(&self) -> i32 {
        self.attributes.iter().map(|a| a.num_channels).sum()
    }

    /// Return total number of registered attributes.
    pub fn get_num_attributes(&self) -> i32 {
        self.attributes.len() as i32
    }

    /// Find an attribute descriptor by name.
    pub fn find_attribute_info(&self, name: &str) -> Option<&FGrid3DAttributeInfo> {
        self.attributes.iter().find(|a| a.name == name)
    }

    /// Return `(type_suffix, swizzle)` strings for `channel_offset` and `num_channels`.
    pub fn get_channel_strings(channel_offset: i32, num_channels: i32) -> (String, String) {
        const CHANNELS: [&str; 4] = ["r", "g", "b", "a"];
        let clamped_num = num_channels.clamp(1, 4);
        let num_str = if clamped_num == 1 {
            String::new()
        } else {
            clamped_num.to_string()
        };
        let mut swizzle = String::with_capacity(clamped_num as usize);
        for i in 0..clamped_num {
            let idx = (channel_offset + i).clamp(0, 3) as usize;
            swizzle.push_str(CHANNELS[idx]);
        }
        (num_str, swizzle)
    }

    /// Format the HLSL attribute index expression for `info` and `sub_channel`.
    pub fn get_attribute_index_expr(
        &self,
        info: &FGrid3DAttributeInfo,
        sub_channel: i32,
    ) -> String {
        let flat = info.channel_offset + sub_channel;
        if self.use_indirection && !self.indirection_array_name.is_empty() {
            format!("{}[{}]", self.indirection_array_name, flat)
        } else {
            flat.to_string()
        }
    }
}

/// HLSL code generator for 3D grid collection attributes matching `FGrid3DCollectionAttributeHlslWriter`.
#[derive(Clone, Debug)]
pub struct FGrid3DCollectionAttributeHlslWriter {
    pub hlsl_symbol: String,
    pub attribute_helper: FGrid3DAttributeHelper,
}

impl FGrid3DCollectionAttributeHlslWriter {
    /// Standard UE Grid3DCollection HLSL uniform suffixes.
    pub const GRID_NAME: &'static str = "_Grid";
    pub const OUTPUT_GRID_NAME: &'static str = "_OutputGrid";
    pub const SAMPLER_NAME: &'static str = "_GridSampler";
    pub const PER_ATTRIBUTE_DATA_NAME: &'static str = "PerAttributeData";
    pub const UNIT_CLAMP_MIN_NAME: &'static str = "UnitClampMin_";
    pub const UNIT_CLAMP_MAX_NAME: &'static str = "UnitClampMax_";
    pub const ONE_OVER_NUM_TILES_NAME: &'static str = "OneOverNumTiles_";

    /// Construct a new HLSL writer for `hlsl_symbol` and `attribute_helper`.
    pub fn new(hlsl_symbol: impl Into<String>, attribute_helper: FGrid3DAttributeHelper) -> Self {
        Self {
            hlsl_symbol: hlsl_symbol.into(),
            attribute_helper,
        }
    }

    /// Configure `fx.Niagara.Grid3D.UseRGBAGrid` CVar state.
    pub fn set_use_rgba_grid_cvar(val: i32) {
        GRID3D_USE_RGBA_GRID.store(val, Ordering::Release);
    }

    /// Return true when RGBA single-texture packing should be used matching `ShouldUseRGBAGrid`.
    pub fn should_use_rgba_grid(total_channels: i32, total_num_attributes: i32) -> bool {
        total_num_attributes == 1
            && total_channels <= 4
            && GRID3D_USE_RGBA_GRID.load(Ordering::Acquire) != 0
    }

    /// Return true when the CVar enables RGBA grid packing matching `SupportsRGBAGrid`.
    pub fn supports_rgba_grid() -> bool {
        GRID3D_USE_RGBA_GRID.load(Ordering::Acquire) == 1
    }

    /// Return true when this writer's attribute layout qualifies for RGBA grid storage.
    pub fn use_rgba_grid(&self) -> bool {
        Self::should_use_rgba_grid(
            self.attribute_helper.get_total_channels(),
            self.attribute_helper.get_num_attributes(),
        )
    }

    /// Format the per-attribute integer pixel offset HLSL expression matching `GetPerAttributePixelOffset`.
    pub fn get_per_attribute_pixel_offset(&self) -> String {
        format!(
            "int3({}_{}[(AttributeIndex * 2) + 0].xyz)",
            self.hlsl_symbol,
            Self::PER_ATTRIBUTE_DATA_NAME
        )
    }

    /// Format the per-attribute UVW offset HLSL expression matching `GetPerAttributeUVWOffset`.
    pub fn get_per_attribute_uvw_offset(&self) -> String {
        format!(
            "{}{}[(AttributeIndex * 2) + 1].xyz",
            Self::PER_ATTRIBUTE_DATA_NAME,
            self.hlsl_symbol
        )
    }

    /// Emit HLSL for reading a named attribute from the input grid SRV matching `WriteGetHLSL`.
    pub fn write_get_hlsl(
        &self,
        storage: EGridAttributeRetrievalMode,
        instance_name: &str,
        attribute_name: &str,
        out_hlsl: &mut String,
    ) -> bool {
        let Some(info) = self.attribute_helper.find_attribute_info(attribute_name) else {
            return false;
        };
        let grid_name = format!("{}{}", self.hlsl_symbol, Self::GRID_NAME);
        if storage == EGridAttributeRetrievalMode::RGBAGrid {
            let (num_str, swizzle) =
                FGrid3DAttributeHelper::get_channel_strings(info.channel_offset, info.num_channels);
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, out float{num_str} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            let _ = writeln!(
                out_hlsl,
                "\tValue = {grid_name}.Load(int4(IndexX, IndexY, IndexZ, 0)).{swizzle};"
            );
            let _ = writeln!(out_hlsl, "}}");
        } else if info.num_channels == 1 {
            let attr_expr = self.attribute_helper.get_attribute_index_expr(info, 0);
            let pix_off = self.get_per_attribute_pixel_offset();
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, out float Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            let _ = writeln!(out_hlsl, "\tint AttributeIndex = {attr_expr};");
            let _ = writeln!(
                out_hlsl,
                "\tint3 PixelOffset = int3(IndexX, IndexY, IndexZ) + {pix_off};"
            );
            let _ = writeln!(
                out_hlsl,
                "\tValue = {grid_name}.Load(int4(PixelOffset, 0));"
            );
            let _ = writeln!(out_hlsl, "}}");
        } else {
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, out float{} Value)",
                info.num_channels
            );
            let _ = writeln!(out_hlsl, "{{");
            let pix_off = self.get_per_attribute_pixel_offset();
            for i in 0..info.num_channels {
                let attr_expr = self.attribute_helper.get_attribute_index_expr(info, i);
                let _ = writeln!(out_hlsl, "\t{{");
                let _ = writeln!(out_hlsl, "\t\tint AttributeIndex = {attr_expr};");
                let _ = writeln!(
                    out_hlsl,
                    "\t\tint3 PixelOffset = int3(IndexX, IndexY, IndexZ) + {pix_off};"
                );
                let _ = writeln!(
                    out_hlsl,
                    "\t\tValue[{i}] = {grid_name}.Load(int4(PixelOffset, 0));"
                );
                let _ = writeln!(out_hlsl, "\t}}");
            }
            let _ = writeln!(out_hlsl, "}}");
        }
        true
    }

    /// Emit HLSL for reading a named attribute from the output grid UAV matching `WriteGetOutputGridHLSL`.
    pub fn write_get_output_grid_hlsl(
        &self,
        storage: EGridAttributeRetrievalMode,
        instance_name: &str,
        attribute_name: &str,
        out_hlsl: &mut String,
    ) -> bool {
        let Some(info) = self.attribute_helper.find_attribute_info(attribute_name) else {
            return false;
        };
        let out_grid = format!("{}{}", self.hlsl_symbol, Self::OUTPUT_GRID_NAME);
        if storage == EGridAttributeRetrievalMode::RGBAGrid {
            let (num_str, swizzle) =
                FGrid3DAttributeHelper::get_channel_strings(info.channel_offset, info.num_channels);
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, out float{num_str} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            let _ = writeln!(
                out_hlsl,
                "\tValue = {out_grid}[int3(IndexX, IndexY, IndexZ)].{swizzle};"
            );
            let _ = writeln!(out_hlsl, "}}");
        } else {
            let pix_off = self.get_per_attribute_pixel_offset();
            let suffix = if info.num_channels == 1 {
                String::new()
            } else {
                info.num_channels.to_string()
            };
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, out float{suffix} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            for i in 0..info.num_channels {
                let attr_expr = self.attribute_helper.get_attribute_index_expr(info, i);
                let target = if info.num_channels == 1 {
                    "Value".to_string()
                } else {
                    format!("Value[{i}]")
                };
                let _ = writeln!(out_hlsl, "\t{{");
                let _ = writeln!(out_hlsl, "\t\tint AttributeIndex = {attr_expr};");
                let _ = writeln!(
                    out_hlsl,
                    "\t\tint3 PixelOffset = int3(IndexX, IndexY, IndexZ) + {pix_off};"
                );
                let _ = writeln!(out_hlsl, "\t\t{target} = {out_grid}[PixelOffset];");
                let _ = writeln!(out_hlsl, "\t}}");
            }
            let _ = writeln!(out_hlsl, "}}");
        }
        true
    }

    /// Emit HLSL for indexed attribute read matching `WriteGetAtIndexHLSL`.
    pub fn write_get_at_index_hlsl(
        &self,
        instance_name: &str,
        num_channels: i32,
        out_hlsl: &mut String,
    ) -> bool {
        if self.attribute_helper.get_num_attributes() > 1 {
            return false;
        }
        let grid_name = format!("{}{}", self.hlsl_symbol, Self::GRID_NAME);
        let (num_str, swizzle) = FGrid3DAttributeHelper::get_channel_strings(0, num_channels);
        let _ = writeln!(
            out_hlsl,
            "void {instance_name}(int IndexX, int IndexY, int IndexZ, int AttributeIndex, out float{num_str} Value)"
        );
        let _ = writeln!(out_hlsl, "{{");
        let _ = writeln!(
            out_hlsl,
            "\tValue = {grid_name}.Load(int4(IndexX, IndexY, IndexZ, 0)).{swizzle};"
        );
        let _ = writeln!(out_hlsl, "}}");
        true
    }

    /// Emit HLSL for indexed attribute write matching `WriteSetAtIndexHLSL`.
    pub fn write_set_at_index_hlsl(
        &self,
        instance_name: &str,
        num_channels: i32,
        out_hlsl: &mut String,
    ) -> bool {
        if self.attribute_helper.get_num_attributes() > 1 {
            return false;
        }
        let out_grid = format!("{}{}", self.hlsl_symbol, Self::OUTPUT_GRID_NAME);
        let (num_str, swizzle) = FGrid3DAttributeHelper::get_channel_strings(0, num_channels);
        let _ = writeln!(
            out_hlsl,
            "void {instance_name}(int IndexX, int IndexY, int IndexZ, int AttributeIndex, float{num_str} Value)"
        );
        let _ = writeln!(out_hlsl, "{{");
        let _ = writeln!(
            out_hlsl,
            "\t{out_grid}[float3(IndexX, IndexY, IndexZ)].{swizzle} = Value;"
        );
        let _ = writeln!(out_hlsl, "}}");
        true
    }

    /// Emit HLSL for indexed attribute sampling (linear or tricubic) matching `WriteSampleAtIndexHLSL`.
    pub fn write_sample_at_index_hlsl(
        &self,
        instance_name: &str,
        num_channels: i32,
        is_cubic: bool,
        out_hlsl: &mut String,
    ) -> bool {
        if self.attribute_helper.get_num_attributes() > 1 {
            return false;
        }
        let grid_name = format!("{}{}", self.hlsl_symbol, Self::GRID_NAME);
        let sampler_name = format!("{}{}", self.hlsl_symbol, Self::SAMPLER_NAME);
        let (num_str, swizzle) = FGrid3DAttributeHelper::get_channel_strings(0, num_channels);
        let _ = writeln!(
            out_hlsl,
            "void {instance_name}(float3 Unit, int AttributeIndex, out float{num_str} Value)"
        );
        let _ = writeln!(out_hlsl, "{{");
        if is_cubic {
            let _ = writeln!(
                out_hlsl,
                "\tValue = SampleTriCubicLagrange_{}({sampler_name}, Unit, 0).{swizzle};",
                self.hlsl_symbol
            );
        } else {
            let _ = writeln!(
                out_hlsl,
                "\tValue = {grid_name}.SampleLevel({sampler_name}, Unit, 0).{swizzle};"
            );
        }
        let _ = writeln!(out_hlsl, "}}");
        true
    }

    /// Emit HLSL for writing a named attribute matching `WriteSetHLSL`.
    pub fn write_set_hlsl(
        &self,
        storage: EGridAttributeRetrievalMode,
        instance_name: &str,
        attribute_name: &str,
        out_hlsl: &mut String,
    ) -> bool {
        let Some(info) = self.attribute_helper.find_attribute_info(attribute_name) else {
            return false;
        };
        let out_grid = format!("{}{}", self.hlsl_symbol, Self::OUTPUT_GRID_NAME);
        if storage == EGridAttributeRetrievalMode::RGBAGrid {
            let (num_str, swizzle) =
                FGrid3DAttributeHelper::get_channel_strings(info.channel_offset, info.num_channels);
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, float{num_str} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            if self.attribute_helper.get_num_attributes() > 1 {
                let total = self.attribute_helper.get_total_channels();
                let _ = writeln!(
                    out_hlsl,
                    "\tfloat{total} TmpValue = {out_grid}.Load(int4(IndexX, IndexY, IndexZ, 0));"
                );
                let _ = writeln!(out_hlsl, "\tTmpValue.{swizzle} = Value;");
                let _ = writeln!(
                    out_hlsl,
                    "\t{out_grid}[float3(IndexX, IndexY, IndexZ)] = TmpValue;"
                );
            } else {
                let _ = writeln!(
                    out_hlsl,
                    "\t{out_grid}[float3(IndexX, IndexY, IndexZ)].{swizzle} = Value;"
                );
            }
            let _ = writeln!(out_hlsl, "}}");
        } else {
            let pix_off = self.get_per_attribute_pixel_offset();
            let suffix = if info.num_channels == 1 {
                String::new()
            } else {
                info.num_channels.to_string()
            };
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(int IndexX, int IndexY, int IndexZ, float{suffix} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            for i in 0..info.num_channels {
                let attr_expr = self.attribute_helper.get_attribute_index_expr(info, i);
                let src = if info.num_channels == 1 {
                    "Value".to_string()
                } else {
                    format!("Value[{i}]")
                };
                let _ = writeln!(out_hlsl, "\t{{");
                let _ = writeln!(out_hlsl, "\t\tint AttributeIndex = {attr_expr};");
                let _ = writeln!(
                    out_hlsl,
                    "\t\tint3 PixelOffset = int3(IndexX, IndexY, IndexZ) + {pix_off};"
                );
                let _ = writeln!(out_hlsl, "\t\t{out_grid}[PixelOffset] = {src};");
                let _ = writeln!(out_hlsl, "\t}}");
            }
            let _ = writeln!(out_hlsl, "}}");
        }
        true
    }

    /// Emit HLSL for sampling a named attribute (linear or tricubic) matching `WriteSampleHLSL`.
    pub fn write_sample_hlsl(
        &self,
        storage: EGridAttributeRetrievalMode,
        instance_name: &str,
        attribute_name: &str,
        is_cubic: bool,
        out_hlsl: &mut String,
    ) -> bool {
        let Some(info) = self.attribute_helper.find_attribute_info(attribute_name) else {
            return false;
        };
        let grid_name = format!("{}{}", self.hlsl_symbol, Self::GRID_NAME);
        let sampler_name = format!("{}{}", self.hlsl_symbol, Self::SAMPLER_NAME);
        if storage == EGridAttributeRetrievalMode::RGBAGrid {
            let (num_str, swizzle) =
                FGrid3DAttributeHelper::get_channel_strings(info.channel_offset, info.num_channels);
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(float3 Unit, out float{num_str} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            if is_cubic {
                let _ = writeln!(
                    out_hlsl,
                    "\tValue = SampleTriCubicLagrange_{}({sampler_name}, Unit, 0).{swizzle};",
                    self.hlsl_symbol
                );
            } else {
                let _ = writeln!(
                    out_hlsl,
                    "\tValue = {grid_name}.SampleLevel({sampler_name}, Unit, 0).{swizzle};"
                );
            }
            let _ = writeln!(out_hlsl, "}}");
        } else {
            let uvw_off = self.get_per_attribute_uvw_offset();
            let suffix = if info.num_channels == 1 {
                String::new()
            } else {
                info.num_channels.to_string()
            };
            let _ = writeln!(
                out_hlsl,
                "void {instance_name}(float3 Unit, out float{suffix} Value)"
            );
            let _ = writeln!(out_hlsl, "{{");
            let _ = writeln!(
                out_hlsl,
                "\tfloat3 TileUVW = clamp(Unit, {}{}, {}{}) * {}{};",
                Self::UNIT_CLAMP_MIN_NAME,
                self.hlsl_symbol,
                Self::UNIT_CLAMP_MAX_NAME,
                self.hlsl_symbol,
                Self::ONE_OVER_NUM_TILES_NAME,
                self.hlsl_symbol
            );
            for i in 0..info.num_channels {
                let attr_expr = self.attribute_helper.get_attribute_index_expr(info, i);
                let dst = if info.num_channels == 1 {
                    "Value".to_string()
                } else {
                    format!("Value[{i}]")
                };
                let _ = writeln!(out_hlsl, "\t{{");
                let _ = writeln!(out_hlsl, "\t\tint AttributeIndex = {attr_expr};");
                let _ = writeln!(out_hlsl, "\t\tfloat3 UVW = TileUVW + {uvw_off};");
                if is_cubic {
                    let _ = writeln!(
                        out_hlsl,
                        "\t\t{dst} = SampleTriCubicLagrange_{}({sampler_name}, UVW, 0);",
                        self.hlsl_symbol
                    );
                } else {
                    let _ = writeln!(
                        out_hlsl,
                        "\t\t{dst} = {grid_name}.SampleLevel({sampler_name}, UVW, 0);"
                    );
                }
                let _ = writeln!(out_hlsl, "\t}}");
            }
            let _ = writeln!(out_hlsl, "}}");
        }
        true
    }

    /// Emit HLSL returning the attribute index matching `WriteAttributeGetIndexHLSL`.
    pub fn write_attribute_get_index_hlsl(
        &self,
        storage: EGridAttributeRetrievalMode,
        instance_name: &str,
        attribute_name: &str,
        out_hlsl: &mut String,
    ) -> bool {
        let Some(info) = self.attribute_helper.find_attribute_info(attribute_name) else {
            return false;
        };
        let _ = writeln!(out_hlsl, "void {instance_name}(out int Value)");
        let _ = writeln!(out_hlsl, "{{");
        if storage == EGridAttributeRetrievalMode::RGBAGrid {
            let _ = writeln!(out_hlsl, "\tValue = 0;");
        } else {
            let attr_expr = self.attribute_helper.get_attribute_index_expr(info, 0);
            let _ = writeln!(out_hlsl, "\tValue = {attr_expr};");
        }
        let _ = writeln!(out_hlsl, "}}");
        true
    }
}

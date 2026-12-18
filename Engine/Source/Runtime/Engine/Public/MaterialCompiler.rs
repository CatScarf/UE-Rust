use crate::material_input::{FExpressionInput as Pin, FMaterialInputs};
use crate::materials::{FMaterialParameterValue as Value, UMaterialInstance, texture::UTexture2D};
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use std::{collections::BTreeMap, fs, path::PathBuf};
use ue_core::archive::FArchive;

#[path = "../Private/Materials/MaterialExpressionNoise.rs"]
mod noise;
pub use noise::FNoiseExpression;
#[path = "../Private/Materials/MaterialExpressionParticleColor.rs"]
mod particle;
#[path = "../Private/Materials/MaterialExpressionDynamicParameter.rs"]
mod particle_program;
pub use particle_program::FParticleMaterialProgram;
#[path = "../Private/Materials/MaterialBuildEngineFixups.rs"]
mod fixups;
#[path = "../Private/Materials/HLSLMaterialTranslator.rs"]
mod translator;
pub use translator::FHLSLMaterialTranslator;
#[path = "../Private/Materials/MaterialExpressions.rs"]
mod spatial;
pub use particle::FParticleSpriteMaterial;
#[path = "../Private/Materials/MaterialUI.rs"]
mod ui;
#[path = "../Private/Materials/MaterialUniformExpressions.rs"]
mod uniform;
#[path = "../Private/Materials/MaterialVertexShader.rs"]
mod vertex;
pub use spatial::FFirstPersonMaterial;
pub use uniform::FMaterialVertexColors;
pub use vertex::{FMaterialVertexParameters, FMaterialVertexShader};

#[path = "../Private/Materials/MaterialInterface.rs"]
mod interface;
pub use interface::{EBlendMode, EDecalBlendMode, EMaterialDomain, EMaterialShadingModel};
type Guid = [u32; 4];
type Resolve<'a> = dyn Fn(&str) -> Result<Option<PathBuf>, String> + 'a;
type Register = usize;

enum Folded {
    Existing(Register),
    Constant([f32; 3]),
}

#[path = "../Private/Materials/MaterialShared.rs"]
mod shared;
pub(crate) use shared::FMaterialTextureData;

#[path = "../Private/Materials/MaterialInstanceDynamic.rs"]
mod dynamic;
pub use dynamic::{EMaterialParameterSource, FMaterialParameterBinding};

#[derive(Clone, PartialEq)]
pub struct FCustomExpression {
    pub output_type: u8,
    pub inputs: Vec<(String, Register, u8)>,
    pub texture_inputs: Vec<(String, usize)>,
    pub code: String,
}

#[derive(Clone, Default)]
pub struct FMaterialProgram {
    pub uses_instance_card_data: bool,
    pub compatible_with_lumen_card_sharing: bool,
    pub parameters: Vec<FMaterialParameterBinding>,
    pub texture_parameters: BTreeMap<usize, String>,
    pub sources: BTreeMap<usize, std::sync::Arc<shared::FMaterialTextureData>>,
    pub instructions: Vec<[f32; 4]>,
    pub textures: std::sync::Arc<Vec<[f32; 4]>>,
    pub roughness: f32,
    pub metallic: f32,
    pub specular: f32,
    pub color: Register,
    pub roughness_output: Option<Register>,
    pub metallic_output: Option<Register>,
    pub specular_output: Option<Register>,
    pub normal_output: Option<Register>,
    pub emissive_output: Option<Register>,
    pub subsurface_output: Option<Register>,
    pub shading_model: EMaterialShadingModel,
    pub domain: EMaterialDomain,
    pub decal_blend_mode: EDecalBlendMode,
    pub volume_domain: bool,
    pub custom_data0: Option<Register>,
    pub blend: EBlendMode,
    pub opacity_output: Option<Register>,
    pub pixel_depth_offset: Option<Register>,
    pub refraction_output: Option<Register>,
    pub ambient_occlusion: Option<Register>,
    pub vertex_shader: Option<std::sync::Arc<FMaterialVertexShader>>,
    pub customized_uvs: Vec<(u8, std::sync::Arc<FMaterialVertexShader>)>,
    pub world_space_normal: bool,
    pub two_sided: bool,
    pub custom_expressions: Vec<FCustomExpression>,
    pub noise_expressions: Vec<FNoiseExpression>,
    pub dims: Vec<u8>,
    pub view_size: bool,
    pub world_to_clip: bool,
}

/// A material texture decoded into RGBA8 mip subresources for hardware sampling.
pub struct FMaterialTexture {
    pub extent: [u32; 2],
    pub srgb: bool,
    pub mips: Vec<Vec<u8>>,
}

impl FMaterialProgram {
    /// Resolve live texture bindings once, retaining their original instruction offsets.
    pub fn texture_bindings(&self) -> Result<Vec<usize>, String> {
        let mut bindings = std::collections::BTreeSet::new();
        for row in &self.instructions {
            if !matches!(row[0] as u8, 11 | 14 | 76..=79) {
                continue;
            }
            let offset = row[3] as usize;
            if row[3] != offset as f32 || offset >= self.textures.len() {
                return Err(format!("Invalid material texture binding {}", row[3]));
            }
            bindings.insert(offset);
        }
        Ok(bindings.into_iter().collect())
    }

    /// Recover the mip chain from material rows without interpreting packed texels as floats.
    pub fn texture_resource(&self, offset: usize) -> Result<FMaterialTexture, String> {
        let &[w, h, gamma, remaining] = self
            .textures
            .get(offset)
            .ok_or_else(|| format!("Missing texture header at {offset}"))?;
        let extent = [w as u32, h as u32];
        if !extent.iter().all(|v| (1..=16384).contains(v))
            || extent.map(|v| v as f32) != [w, h]
            || !matches!(gamma, 0. | 1.)
        {
            return Err(format!("Invalid material texture {w}x{h}, gamma {gamma}"));
        }
        let mut cursor = offset;
        let mut mips = Vec::new();
        let last = Self::last_mip(extent, remaining)
            .map_err(|e| format!("Read texture at {offset}: {e}"))?;
        for mip in 0..=last {
            let [width, height] = extent.map(|v| (v >> mip).max(1));
            let header = [width as f32, height as f32, gamma, (last - mip) as f32];
            if self.textures.get(cursor) != Some(&header) {
                return Err(format!("Invalid texture mip {mip} header at {cursor}"));
            }
            cursor += 1;
            let texels = (width * height) as usize;
            let end = cursor + texels.div_ceil(4);
            let rows = self
                .textures
                .get(cursor..end)
                .ok_or_else(|| format!("Truncated texture mip {mip} at {cursor}"))?;
            let mut bytes = Vec::with_capacity(texels * 4);
            for value in rows.as_flattened().iter().take(texels) {
                let [b, g, r, a] = value.to_le_bytes();
                bytes.extend_from_slice(&[r, g, b, a]);
            }
            mips.push(bytes);
            cursor = end;
        }
        let extent =
            if let Some(image) = self.sources.get(&offset).and_then(|s| s.full_size.as_ref()) {
                let size = [image.width as u32, image.height as u32];
                if size.map(|v| (v / 2).max(1)) != extent {
                    return Err(format!("Invalid resident tail for {size:?}"));
                }
                let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
                for &[b, g, r, a] in &image.pixels {
                    rgba.extend_from_slice(&[r, g, b, a]);
                }
                mips.insert(0, rgba);
                size
            } else {
                extent
            };
        Ok(FMaterialTexture {
            extent,
            srgb: gamma == 1.,
            mips,
        })
    }
}

/// Identify shader code independently of uniform values and texture bindings.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FMaterialShader {
    expressions: Vec<(u8, [usize; 3])>,
    color: usize,
    roughness: Option<Register>,
    metallic: Option<Register>,
    specular: Option<Register>,
    normal: Option<Register>,
    emissive: Option<Register>,
    subsurface: Option<Register>,
    pixel_depth_offset: Option<Register>,
    opacity: Option<Register>,
    refraction: Option<Register>,
    occlusion: Option<Register>,
}

impl FMaterialProgram {
    /// Specialize unlit editor expressions without persisting any material data in the shader tree.
    pub fn editor_emissive(&self, parameter: &str) -> Result<String, String> {
        let shader = FMaterialShader::translate(self)
            .map_err(|e| format!("Validate editor expressions: {e}"))?;
        let output = shader
            .emissive
            .ok_or("Editor material lacks an emissive output")?;
        let binding = self
            .parameters
            .iter()
            .find(|p| {
                p.name.eq_ignore_ascii_case(parameter)
                    && matches!(p.source, EMaterialParameterSource::Rgb)
            })
            .ok_or_else(|| format!("Missing editor vector parameter {parameter}"))?;
        let mut source = String::new();
        for (index, &(op, [a, b, c])) in shader.expressions.iter().enumerate() {
            let expression = if binding.register == index {
                "Tint".to_owned()
            } else {
                match op {
                    0 => {
                        let [_, x, y, z] = self.instructions[index];
                        if ![x, y, z].into_iter().all(f32::is_finite) {
                            return Err(format!("Non-finite editor literal at {index}"));
                        }
                        format!("float3({x:?},{y:?},{z:?})")
                    }
                    2 => "VertexNormal".into(),
                    4 => format!("r{a}+r{b}"),
                    5 => format!("r{a}-r{b}"),
                    6 => format!("r{a}*r{b}"),
                    10 => format!("lerp(r{a},r{b},r{c})"),
                    27 => format!("clamp(r{a},r{b},r{c})"),
                    28 => format!("dot(r{a},r{b}).xxx"),
                    33 => format!("pow(max(r{a},0),r{b})"),
                    41 => "CameraVector".into(),
                    _ => return Err(format!("Unsupported editor expression {index} opcode {op}")),
                }
            };
            source.push_str(&format!("float3 r{index}={expression};\n"));
        }
        source.push_str(&format!("return r{output};\n"));
        Ok(source)
    }
}

impl FMaterialShader {
    /// Validate the instruction graph and preserve only its register dependencies.
    pub fn translate(program: &FMaterialProgram) -> Result<Self, String> {
        if program.output_indices().is_none() {
            return Err("Invalid material output register".into());
        }
        let mut expressions = Vec::new();
        for (index, row) in program.instructions.iter().enumerate() {
            let op = row[0] as u8;
            if !matches!(op, 0..=14 | 21..=36 | 41..=43 | 45..=91) || f32::from(op) != row[0] {
                return Err(format!("Invalid operation at expression {index}"));
            }
            if op == 89 {
                let id = row[3] as usize;
                if row[3] != id as f32 || id >= program.noise_expressions.len() {
                    return Err(format!("Invalid noise index at expression {index}"));
                }
            }
            let mut inputs = [0; 3];
            for i in 0..FMaterialCompiler::arity(row[0]) {
                let register = row[i + 1] as usize;
                if register >= index || register as f32 != row[i + 1] {
                    return Err(format!("Invalid operand {i} at expression {index}"));
                }
                inputs[i] = register;
            }
            // Swizzles and texture output pins are structural channel selections.
            if matches!(op, 3 | 11 | 14) {
                let limit = if op == 3 { 2 } else { 4 };
                for slot in 1..=if op == 3 { 2 } else { 1 } {
                    let channel = row[slot + 1] as usize;
                    if channel > limit || channel as f32 != row[slot + 1] {
                        return Err(format!("Invalid channel at expression {index}"));
                    }
                    inputs[slot] = channel;
                }
            }
            if op == 63 {
                let id = row[1] as usize;
                let custom = program
                    .custom_expressions
                    .get(id)
                    .ok_or_else(|| format!("Invalid custom expression {id} at {index}"))?;
                if row[1] != id as f32
                    || custom.inputs.iter().any(|(_, r, _)| *r >= index)
                    || custom
                        .texture_inputs
                        .iter()
                        .any(|(_, t)| *t >= program.textures.len())
                {
                    return Err(format!("Invalid custom inputs at expression {index}"));
                }
            }
            if op == 51 {
                let channel = row[1] as usize;
                if channel > 4 || row[1] != channel as f32 {
                    return Err(format!("Invalid color channel at expression {index}"));
                }
                inputs[0] = channel;
            }
            expressions.push((op, inputs));
        }
        Ok(Self {
            expressions,
            color: program.color,
            roughness: program.roughness_output,
            metallic: program.metallic_output,
            specular: program.specular_output,
            normal: program.normal_output,
            emissive: program.emissive_output,
            subsurface: program.subsurface_output,
            pixel_depth_offset: program.pixel_depth_offset,
            opacity: program.opacity_output,
            refraction: program.refraction_output,
            occlusion: program.ambient_occlusion,
        })
    }

    /// Emit named HLSL expressions so DXC can eliminate unused channels and derivatives.
    pub fn source(&self) -> String {
        let mut code = String::from(
            "float3 CompiledMaterial(uint base,uint textures,float3 position,float3 normal,float3 dx,float3 dy,float3x2 coords,inout float3 properties,inout float3 materialNormal,inout float3 emission,inout float3 optics)\n{\n    float3x3 zero=0;\n",
        );
        for (i, &(op, inputs)) in self.expressions.iter().enumerate() {
            let mut args = String::new();
            for (slot, input) in inputs.into_iter().enumerate() {
                if slot < FMaterialCompiler::arity(f32::from(op)) {
                    args.push_str(&format!(",r{input}"));
                } else {
                    args.push_str(",zero");
                }
            }
            let row = i + 1;
            let params = match op {
                3 => format!("float4(0,0,{},{})", inputs[1], inputs[2]),
                11 | 14 | 76..=79 => format!("float4(0,0,{},Scene[base+{row}].w)", inputs[1]),
                _ => format!("Scene[base+{row}]"),
            };
            code.push_str(&format!("    float3x3 r{i}=MaterialExpression({op},{params},textures,position,normal,dx,dy,coords{args});\n"));
        }
        for (channel, output) in [
            ("x", self.roughness),
            ("y", self.metallic),
            ("z", self.specular),
        ] {
            if let Some(register) = output {
                code.push_str(&format!(
                    "    properties.{channel}=saturate(r{register}[0].x);\n"
                ));
            }
        }
        if let Some(r) = self.opacity {
            code.push_str(&format!("    optics.x=r{r}[0].x;\n"));
        }
        if let Some(r) = self.occlusion {
            code.push_str(&format!("    optics.z=saturate(r{r}[0].x);\n"));
        }
        if let Some(r) = self.refraction {
            code.push_str(&format!("    optics.y=r{r}[0].x;\n"));
        }
        if let Some(r) = self.emissive {
            code.push_str(&format!("    emission=max(r{r}[0],0);\n"));
        }
        if let Some(r) = self.normal {
            code.push_str(&format!("    materialNormal=r{r}[0];\n"));
        }
        code.push_str(&format!("    return r{}[0];\n}}\n", self.color));
        code
    }
}

#[path = "../Private/Materials/MaterialCompiler/Registers.rs"]
mod registers;
pub use registers::FMaterialRegisters;

impl FMaterialProgram {
    /// Determine simultaneous register demand independently of graph length.
    pub fn registers(&self) -> Result<FMaterialRegisters, String> {
        FMaterialRegisters::allocate(self).map_err(|e| format!("Allocate material registers: {e}"))
    }

    /// Pack base color and two optional one-based property registers into twenty exact bits.
    pub fn output_indices(&self) -> Option<u32> {
        self.registers().ok().map(|layout| layout.outputs(self))
    }

    /// Append tightly packed mip levels with a dimensions and gamma header per level.
    pub fn append_texture(
        &mut self,
        width: usize,
        height: usize,
        pixels: &[[u8; 4]],
        srgb: bool,
    ) -> Result<usize, String> {
        self.append_texture_levels(width, height, pixels, srgb, true)
            .map_err(|e| format!("Append texture chain: {e}"))
    }

    /// Validate the declared resident tail independently of the maximum possible mip count.
    pub fn last_mip([w, h]: [u32; 2], remaining: f32) -> Result<u32, String> {
        let last = remaining as u32;
        if w == 0 || h == 0 || last as f32 != remaining || last > w.max(h).ilog2() {
            return Err(format!("Invalid last mip {remaining} for {w}x{h}"));
        }
        Ok(last)
    }

    /// Pack only the source level when the texture build disables mip generation.
    pub fn append_texture_levels(
        &mut self,
        width: usize,
        height: usize,
        pixels: &[[u8; 4]],
        srgb: bool,
        generate_mips: bool,
    ) -> Result<usize, String> {
        let index = self.textures.len();
        if width == 0 || height == 0 || width.checked_mul(height) != Some(pixels.len()) {
            return Err(format!("Invalid texture extent {width}x{height}"));
        }
        let levels = if generate_mips {
            width.max(height).ilog2()
        } else {
            0
        };
        let mut end = index;
        let mut first = levels + 1;
        for level in (0..=levels).rev() {
            let count = (width >> level).max(1) * (height >> level).max(1);
            let next = end.saturating_add(1 + count.div_ceil(4));
            if next > 2_097_152 {
                break;
            }
            end = next;
            first = level;
        }
        if first > levels {
            return Err("No material texture rows left".into());
        }
        let max_extent = (width.max(height) >> first).max(1);
        let rows = std::sync::Arc::make_mut(&mut self.textures);
        rows.reserve(end - index);
        let mut emit = |w: usize, h: usize, level: &[[u8; 4]]| {
            if w.max(h) > max_extent {
                return;
            }
            let remaining = if generate_mips { w.max(h).ilog2() } else { 0 };
            rows.push([w as f32, h as f32, f32::from(srgb), remaining as f32]);
            for chunk in level.chunks(4) {
                let mut packed = [0.; 4];
                for (slot, pixel) in packed.iter_mut().zip(chunk) {
                    *slot = f32::from_le_bytes(*pixel);
                }
                rows.push(packed);
            }
        };
        if generate_mips {
            texture_compressor::FTextureCompressorModule::generate_mip_chain(
                width, height, pixels, srgb, emit,
            )
            .map_err(|e| format!("Build material texture: {e}"))?;
        } else {
            emit(width, height, pixels);
        }
        Ok(index)
    }
}

#[path = "../Private/Materials/MaterialExpressionTextureObject.rs"]
mod texture_object;

#[path = "../Private/Materials/MaterialAttributeDefinitions.rs"]
mod attributes;

type PinKey = (usize, i32, i32, [i32; 5]);

enum FMaterialArgument {
    Value {
        rgb: Register,
        alpha: Option<Register>,
    },
    Pending(Pin),
}

struct Scope<'a> {
    id: usize,
    bytes: &'a [u8],
    package: &'a FPackage,
    args: BTreeMap<Guid, FMaterialArgument>,
    caller: Option<&'a Scope<'a>>,
}

impl<'a> Scope<'a> {
    /// Construct a top-level scope with no bound function arguments.
    fn root(bytes: &'a [u8], package: &'a FPackage) -> Self {
        Self {
            id: 0,
            bytes,
            package,
            args: BTreeMap::new(),
            caller: None,
        }
    }
}

pub struct FMaterialCompiler<'a> {
    program: FMaterialProgram,
    instances: &'a [UMaterialInstance],
    resolve: &'a Resolve<'a>,
    textures: BTreeMap<String, usize>,
    texture_params: BTreeMap<usize, String>,
    reg_memo: BTreeMap<PinKey, Register>,
    reg_widths: BTreeMap<PinKey, u8>,
    custom_memo: BTreeMap<(usize, i32), usize>,
    collections: BTreeMap<
        String,
        render_assets::material_parameter_collection::UMaterialParameterCollection,
    >,
    last_width: u8,
    attr_memo: BTreeMap<PinKey, attributes::FMaterialAttributes>,
    next_scope: usize,
    remaining: usize,
    dynamic: bool,
    particle: bool,
    sprite_uv: bool,
    sprite_pixel: bool,
    sub_uv_blend: Option<bool>,
    spatial: bool,
    custom: &'a [f32],
    font: Option<(&'a str, std::sync::Arc<FMaterialTextureData>, [f32; 4])>,
}

impl<'a> FMaterialCompiler<'a> {
    /// Share the material scope and parameter overrides between surface and attribute passes.
    fn new(instances: &'a [UMaterialInstance], resolve: &'a Resolve<'a>) -> Self {
        Self {
            program: FMaterialProgram {
                roughness: 0.5,
                specular: 0.5,
                ..Default::default()
            },
            instances,
            resolve,
            textures: BTreeMap::new(),
            texture_params: BTreeMap::new(),
            reg_memo: BTreeMap::new(),
            reg_widths: BTreeMap::new(),
            custom_memo: BTreeMap::new(),
            collections: BTreeMap::new(),
            last_width: 3,
            attr_memo: BTreeMap::new(),
            next_scope: 1,
            remaining: 16384,
            dynamic: false,
            particle: false,
            sprite_uv: false,
            sprite_pixel: false,
            sub_uv_blend: None,
            spatial: false,
            custom: &[],
            font: None,
        }
    }

    /// Compile the scalar opacity mask and retain the material's native clipping threshold.
    pub fn opacity_mask(
        bytes: &[u8],
        package: &FPackage,
        resolve: &'a Resolve<'a>,
    ) -> Result<Option<(FMaterialVertexColors, f32)>, String> {
        let clip = match EBlendMode::read(bytes, package)
            .map_err(|e| format!("Read opacity mode: {e}"))?
        {
            EBlendMode::Opaque => return Ok(None),
            EBlendMode::Masked { clip } => clip,
            EBlendMode::Translucent | EBlendMode::Additive | EBlendMode::Modulate => {
                return Err("Blended materials have no binary coverage".into());
            }
        };
        let fields =
            FMaterialInputs::fields(bytes, package).map_err(|e| format!("Mask fields: {e}"))?;
        let field = Self::field(&fields, "OpacityMask").map_err(|e| format!("Mask root: {e}"))?;
        let pin = Pin::from_package(package, field.data, Some(false))
            .map_err(|e| format!("Mask input: {e}"))?;
        let mut compiler = Self::new(&[], resolve);
        let scope = Scope::root(bytes, package);
        compiler.program.color = match pin.constant {
            Some(Value::Scalar(value)) => compiler.push(0, [value; 3]),
            _ => compiler.emit(&scope, pin, 0),
        }
        .map_err(|e| format!("Compile mask: {e}"))?;
        let mut images = Vec::new();
        let program = compiler
            .finish(Some(&mut images))
            .map_err(|e| format!("Resolve mask: {e}"))?;
        let mask =
            FMaterialVertexColors::link(program, images).map_err(|e| format!("Bind mask: {e}"))?;
        Ok(Some((mask, clip)))
    }

    /// Compile only the graph reachable from BaseColor for immutable mesh coordinates.
    pub fn vertex_colors(
        bytes: &[u8],
        package: &FPackage,
        instances: &'a [UMaterialInstance],
        resolve: &'a Resolve<'a>,
    ) -> Result<FMaterialVertexColors, String> {
        let fields =
            FMaterialInputs::fields(bytes, package).map_err(|e| format!("Surface roots: {e}"))?;
        let field = fields
            .iter()
            .find(|f| f.name == "BaseColor")
            .ok_or("No base color input")?;
        let pin = Pin::from_package(package, field.data, Some(true))
            .map_err(|e| format!("Color input: {e}"))?;
        let mut compiler = Self::new(instances, resolve);
        let scope = Scope::root(bytes, package);
        compiler.program.color = match pin.constant {
            Some(Value::Vector([r, g, b, _])) => compiler.push(0, [r, g, b]),
            _ => compiler.emit(&scope, pin, 0),
        }
        .map_err(|e| format!("Emit base color: {e}"))?;
        let mut images = Vec::new();
        let program = compiler
            .finish(Some(&mut images))
            .map_err(|e| format!("Link base color: {e}"))?;
        let mut colors = FMaterialVertexColors::link(program, images)
            .map_err(|e| format!("Bind vertex expressions: {e}"))?;
        colors.first_person = FFirstPersonMaterial::compile(&scope, &fields, instances, resolve);
        Ok(colors)
    }

    /// Lower particle color outputs to per-draw constants without specializing shader code.
    pub fn compile_particle(
        bytes: &[u8],
        package: &FPackage,
        resolve: &'a Resolve<'a>,
    ) -> Result<FMaterialProgram, String> {
        let mut compiler = Self::new(&[], resolve);
        compiler.particle = true;
        Self::surface(compiler, bytes, package).map_err(|e| format!("Particle mesh material: {e}"))
    }

    /// Compile an already decoded material package, resolving only the required dependencies.
    pub fn compile(
        bytes: &[u8],
        package: &FPackage,
        instances: &'a [UMaterialInstance],
        resolve: &'a Resolve<'a>,
    ) -> Result<FMaterialProgram, String> {
        Self::compile_instance(bytes, package, instances, resolve, &[])
            .map_err(|e| format!("Compile material: {e}"))
    }

    /// Fold section-constant instance inputs before eliminating unreachable texture samples.
    pub(crate) fn compile_instance(
        bytes: &[u8],
        package: &FPackage,
        instances: &'a [UMaterialInstance],
        resolve: &'a Resolve<'a>,
        custom: &'a [f32],
    ) -> Result<FMaterialProgram, String> {
        let mut compiler = Self::new(instances, resolve);
        compiler.custom = custom;
        Self::surface(compiler, bytes, package).map_err(|e| format!("Instance surface: {e}"))
    }

    /// Retain editable global parameter nodes while lowering a runtime material instance.
    pub(crate) fn compile_dynamic(
        bytes: &[u8],
        package: &FPackage,
        instances: &'a [UMaterialInstance],
        resolve: &'a Resolve<'a>,
        custom: &'a [f32],
    ) -> Result<FMaterialProgram, String> {
        let mut compiler = Self::new(instances, resolve);
        compiler.dynamic = true;
        compiler.custom = custom;
        Self::surface(compiler, bytes, package).map_err(|e| format!("Dynamic material: {e}"))
    }

    /// Bind the component tint and the active offline atlas to the original text graph.
    pub(crate) fn compile_text(
        bytes: &[u8],
        package: &FPackage,
        resolve: &'a Resolve<'a>,
        font: &'a str,
        page: std::sync::Arc<FMaterialTextureData>,
        color: [u8; 4],
    ) -> Result<FMaterialProgram, String> {
        let mut compiler = Self::new(&[], resolve);
        compiler.font = Some((font, page, ue_core::color::FLinearColor::from_bgra(color).0));
        Self::surface(compiler, bytes, package).map_err(|e| format!("Text surface: {e}"))
    }

    /// Compile live surface outputs with the primitive's parameter bindings.
    fn surface(
        mut compiler: Self,
        bytes: &[u8],
        package: &FPackage,
    ) -> Result<FMaterialProgram, String> {
        compiler.program.blend =
            EBlendMode::read(bytes, package).map_err(|e| format!("Surface policy: {e}"))?;
        let fields = FMaterialInputs::fields(bytes, package)
            .map_err(|e| format!("Material roots failed: {e}"))?;
        let scope = Scope::root(bytes, package);
        let (model, domain, decal_blend, parent_two_sided) =
            Self::material_settings(&scope).map_err(|e| format!("Material settings: {e}"))?;
        let volume = domain == EMaterialDomain::Volume;
        compiler.program.domain = domain;
        compiler.program.decal_blend_mode = decal_blend;
        compiler.program.volume_domain = volume;
        compiler.program.two_sided =
            UMaterialInstance::is_two_sided(compiler.instances, parent_two_sided);
        if domain == EMaterialDomain::DeferredDecal {
            compiler.program.blend = if decal_blend == EDecalBlendMode::Stain {
                EBlendMode::Modulate
            } else {
                EBlendMode::Translucent
            };
        }
        let shading = model.as_deref().and_then(|s| s.rsplit("::").next());
        let unlit = matches!(shading, Some("MSM_Unlit" | "MLM_Unlit"));
        let model = EMaterialShadingModel::from_name(shading);
        compiler.program.shading_model = model;
        let subsurface = volume || model.has_subsurface_color();
        if subsurface {
            let default = compiler
                .push(0, [1.; 3])
                .map_err(|e| format!("Subsurface default: {e}"))?;
            compiler.program.subsurface_output = Some(default);
        }
        if Self::uses_material_attributes(bytes, package, &fields)? {
            let root = Self::pin(package, &fields, "MaterialAttributes")
                .map_err(|e| format!("Layer root: {e}"))?;
            let values = compiler
                .attributes(&scope, root, 0)
                .map_err(|e| format!("Material layers: {e}"))?;
            compiler
                .bind_attributes(values, &fields)
                .map_err(|e| format!("Bind layer outputs: {e}"))?;
            if compiler.program.domain == EMaterialDomain::DeferredDecal {
                let zero = compiler
                    .push(0, [0.; 3])
                    .map_err(|e| format!("Decal fallback: {e}"))?;
                compiler.program.apply_decal_fixups(zero);
            }
            return compiler
                .finish(None)
                .map_err(|e| format!("Link layer shader: {e}"));
        }
        compiler
            .bind_pre_inputs(&scope, &fields)
            .map_err(|e| format!("Pre-bind normal: {e}"))?;
        let mut color = compiler
            .backwards_compatibility_input_conversion(&scope, &fields, unlit)
            .map_err(|e| format!("Convert legacy inputs: {e}"))?;
        let converted = color.is_some();
        for field in fields {
            let key = field.name.as_str();
            if volume
                && !matches!(
                    key,
                    "BaseColor" | "SubsurfaceColor" | "EmissiveColor" | "AmbientOcclusion"
                )
            {
                continue;
            }
            if key == "FrontMaterial" {
                let front = Pin::read_property(package, &field)
                    .map_err(|e| format!("Front material pin: {e}"))?;
                // The legacy GBuffer path consumes the original pins on converted materials.
                if front.expression != 0 {
                    let node = front
                        .expression
                        .checked_sub(1)
                        .and_then(|id| usize::try_from(id).ok())
                        .and_then(|i| package.exports.get(i))
                        .ok_or("Missing front material node")?;
                    let class = package
                        .object(node.class)
                        .map_err(|e| format!("Front material class: {e}"))?;
                    if class != "MaterialExpressionSubstrateShadingModels" || shading.is_none() {
                        return Err(format!("No legacy shading model for {class}"));
                    }
                }
                continue;
            }
            if matches!(key, "ClearCoat" | "CustomData0")
                && matches!(
                    model,
                    EMaterialShadingModel::Hair | EMaterialShadingModel::Cloth
                )
            {
                compiler
                    .bind_custom_data0(&scope, &field)
                    .map_err(|e| format!("Custom data input: {e}"))?;
                continue;
            }
            if key == "SubsurfaceColor" && model == EMaterialShadingModel::Hair {
                continue;
            }
            if matches!(key, "DiffuseColor" | "SpecularColor")
                || (converted && matches!(key, "BaseColor" | "Specular" | "Metallic"))
            {
                continue;
            }
            if compiler
                .optical_input(&scope, &field)
                .map_err(|e| format!("Material optics: {e}"))?
            {
                continue;
            }
            if key == "SubsurfaceColor" && subsurface {
                let pin = Pin::from_package(package, field.data, Some(true))
                    .map_err(|e| format!("Subsurface pin: {e}"))?;
                if pin.expression != 0 || pin.constant.is_some() {
                    let index = match pin.constant {
                        Some(Value::Vector([r, g, b, _])) => compiler.push(0, [r, g, b]),
                        _ => compiler.emit(&scope, pin, 0),
                    }
                    .map_err(|e| format!("Subsurface expression: {e}"))?;
                    compiler.program.subsurface_output = Some(index);
                }
                continue;
            }
            if key == "EmissiveColor" {
                let pin = Pin::from_package(package, field.data, Some(true))
                    .map_err(|e| format!("Emissive input: {e}"))?;
                if pin.expression != 0 || pin.constant.is_some() {
                    let reg = match pin.constant {
                        Some(Value::Vector([r, g, b, _])) => compiler.push(0, [r, g, b]),
                        _ => compiler.emit(&scope, pin, 0),
                    }
                    .map_err(|e| format!("Emissive color: {e}"))?;
                    if model == EMaterialShadingModel::Unlit
                        || compiler.program.instructions[reg] != [0.; 4]
                        || compiler.program.parameter_slot(reg).is_some()
                    {
                        compiler.program.emissive_output = Some(reg);
                    }
                }
                continue;
            }
            if !matches!(key, "BaseColor" | "Roughness" | "Metallic" | "Specular") {
                if field
                    .types
                    .get(1)
                    .is_some_and(|t| t.ends_with("MaterialInput"))
                {
                    if Pin::tagged(package) {
                        let pin = Pin::from_package(package, field.data, None)
                            .map_err(|e| format!("Legacy {key}: {e}"))?;
                        if key == "WorldPositionOffset" && pin.expression != 0 {
                            compiler
                                .bind_vertex_shader(&scope, pin, None)
                                .map_err(|e| format!("Tagged offset: {e}"))?;
                        } else if key == "Normal" {
                        } else if key == "CustomizedUVs" && pin.expression != 0 {
                            let channel = u8::try_from(field.index).map_err(|_| {
                                format!("Invalid CustomizedUVs index {}", field.index)
                            })?;
                            compiler
                                .bind_customized_uv(&scope, channel, pin, None)
                                .map_err(|e| format!("Tagged customized UV {channel}: {e}"))?;
                        } else if pin.expression != 0 && key == "PixelDepthOffset" {
                            compiler
                                .bind_pixel_depth_offset(&scope, pin, None)
                                .map_err(|e| format!("Tagged pixel depth offset: {e}"))?;
                        } else if pin.expression != 0 {
                            return Err(format!("Unsupported connected input {key}"));
                        }
                        continue;
                    }
                    let mut ar = FArchive::new(field.data);
                    let pin = Pin::package_header(package, &mut ar)
                        .map_err(|e| format!("{key} header failed: {e}"))?;
                    let constant = ar
                        .boolean()
                        .map_err(|e| format!("{key} constant flag failed: {e}"))?;
                    if key == "WorldPositionOffset" && (pin.expression != 0 || constant) {
                        compiler
                            .bind_vertex_shader(
                                &scope,
                                pin,
                                constant.then_some(&field.data[ar.position..]),
                            )
                            .map_err(|e| format!("Vertex deformation: {e}"))?;
                        continue;
                    }
                    if key == "Normal" && (pin.expression != 0 || constant) {
                        continue;
                    }
                    if key == "CustomizedUVs" && (pin.expression != 0 || constant) {
                        let channel = u8::try_from(field.index)
                            .map_err(|_| format!("Invalid CustomizedUVs index {}", field.index))?;
                        compiler
                            .bind_customized_uv(
                                &scope,
                                channel,
                                pin,
                                constant.then_some(&field.data[ar.position..]),
                            )
                            .map_err(|e| format!("Native customized UV {channel}: {e}"))?;
                        continue;
                    }
                    if key == "PixelDepthOffset" && (pin.expression != 0 || constant) {
                        compiler
                            .bind_pixel_depth_offset(
                                &scope,
                                pin,
                                constant.then_some(&field.data[ar.position..]),
                            )
                            .map_err(|e| format!("Native pixel depth offset: {e}"))?;
                        continue;
                    }
                    if pin.expression != 0
                        || (constant && !Self::neutral(key, &field.data[ar.position..]))
                    {
                        return Err(format!("Unsupported input {key}"));
                    }
                }
                continue;
            }
            let pin = Pin::from_package(package, field.data, Some(key == "BaseColor"))
                .map_err(|e| format!("{key} failed: {e}"))?;
            if key == "BaseColor" {
                if pin.expression == 0 && pin.constant.is_none() {
                    continue;
                }
                color = Some(
                    match pin.constant {
                        Some(Value::Vector([r, g, b, _])) => compiler.push(0, [r, g, b]),
                        _ => compiler.emit(&scope, pin, 0),
                    }
                    .map_err(|e| format!("Base color failed: {e}"))?,
                );
                continue;
            }
            if pin.expression == 0 && pin.constant.is_none() {
                continue;
            }
            let register = match pin.constant {
                Some(Value::Scalar(value)) => compiler.push(0, [value; 3]),
                _ => compiler.emit(&scope, pin, 0),
            }
            .map_err(|e| format!("{key} failed: {e}"))?;
            let row = compiler.program.instructions[register];
            match (
                key,
                row[0] == 0. && compiler.program.parameter_slot(register).is_none(),
            ) {
                ("Roughness", true) => compiler.program.roughness = row[1],
                ("Roughness", false) => compiler.program.roughness_output = Some(register),
                ("Specular", true) => compiler.program.specular = row[1],
                ("Specular", false) => compiler.program.specular_output = Some(register),
                (_, true) => compiler.program.metallic = row[1],
                (_, false) => compiler.program.metallic_output = Some(register),
            }
        }
        compiler.program.color = match color {
            Some(index) => index,
            None if volume
                || compiler.program.domain == EMaterialDomain::DeferredDecal
                || compiler.program.emissive_output.is_some()
                || compiler.program.vertex_shader.is_some()
                || compiler.program.normal_output.is_some()
                || compiler.program.roughness_output.is_some()
                || compiler.program.metallic_output.is_some()
                || compiler.program.specular_output.is_some()
                || compiler.program.opacity_output.is_some()
                || compiler.program.ambient_occlusion.is_some()
                || model != EMaterialShadingModel::DefaultLit =>
            {
                compiler
                    .push(0, [0.; 3])
                    .map_err(|e| format!("Default diffuse: {e}"))?
            }
            None => return Err("Missing base color".into()),
        };
        if compiler.program.domain == EMaterialDomain::DeferredDecal {
            let zero = compiler
                .push(0, [0.; 3])
                .map_err(|e| format!("Decal fallback: {e}"))?;
            compiler.program.apply_decal_fixups(zero);
        }
        compiler
            .finish(None)
            .map_err(|e| format!("Finalize material graph: {e}"))
    }

    /// Restrict unused material pins to the default opaque surface configuration.
    fn neutral(key: &str, data: &[u8]) -> bool {
        let expected: &[f32] = match key {
            "Normal" => &[0., 0., 1.],
            "Tangent" => &[1., 0., 0.],
            "EmissiveColor" => &[0.; 4],
            "SubsurfaceColor" if data.len() != 4 => &[1., 1., 1., 0.],
            "Opacity" | "OpacityMask" | "ClearCoat" | "AmbientOcclusion" | "Refraction" => &[1.],
            "ClearCoatRoughness" => &[0.1],
            "CustomizedUVs" => &[0., 0.],
            "SurfaceThickness" => &[0.01],
            "Anisotropy" | "PixelDepthOffset" => &[0.],
            "Displacement" => &[0.5],
            "WorldPositionOffset" => &[0.; 3],
            "SubsurfaceColor" if data.len() == 4 => return data == [255, 255, 255, 0],
            _ => return false,
        };
        data.len() == expected.len() * 4
            && data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| f32::from_le_bytes(*v))
                .eq(expected.iter().copied())
    }

    /// Resolve package imports exclusively through the project and engine mounts.
    fn load(&self, path: &str) -> Result<Vec<u8>, String> {
        let file = (self.resolve)(path)
            .map_err(|e| format!("Mount lookup failed: {e}"))?
            .ok_or_else(|| format!("Missing package {path}"))?;
        fs::read(&file).map_err(|e| format!("Read {} failed: {e}", file.display()))
    }

    /// Pre-compile Normal before BaseColor/Emissive inputs so PixelNormalWS sees bound normal_output.
    fn bind_pre_inputs(&mut self, scope: &Scope<'_>, fields: &[Tag<'_>]) -> Result<(), String> {
        let p = scope.package;
        let Some(field) = fields.iter().find(|f| f.name == "Normal") else {
            return Ok(());
        };
        if !field
            .types
            .get(1)
            .is_some_and(|t| t.ends_with("MaterialInput"))
        {
            return Ok(());
        }
        if Pin::tagged(p) {
            let pin = Pin::from_package(p, field.data, None)
                .map_err(|e| format!("Legacy Normal: {e}"))?;
            if pin.expression != 0 {
                self.bind_normal(scope, pin, None)?;
            }
            return Ok(());
        }
        let mut ar = FArchive::new(field.data);
        let pin = Pin::package_header(p, &mut ar).map_err(|e| format!("Normal header: {e}"))?;
        let constant = ar.boolean().map_err(|e| format!("Normal flag: {e}"))?;
        if pin.expression != 0 || constant {
            self.bind_normal(scope, pin, constant.then_some(&field.data[ar.position..]))?;
        }
        Ok(())
    }

    /// Compile scalar PixelDepthOffset into the fragment shader program when non-zero.
    fn bind_pixel_depth_offset(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        data: Option<&[u8]>,
    ) -> Result<(), String> {
        let pdo = if let Some(data) = data {
            let value = Value::components::<1>(data).map_err(|e| format!("PDO constant: {e}"))?[0];
            if value == 0. {
                return Ok(());
            }
            self.push(0, [value; 3])?
        } else {
            self.emit(scope, pin, 0)?
        };
        if self.program.instructions[pdo] != [0.; 4] || self.program.parameter_slot(pdo).is_some() {
            self.program.pixel_depth_offset = Some(pdo);
        }
        Ok(())
    }

    /// Resolve normal space on the owning material for both tagged and native graph pins.
    fn bind_normal(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        data: Option<&[u8]>,
    ) -> Result<(), String> {
        let asset = scope
            .package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing normal owner")?;
        let props = Tag::read(scope.bytes, scope.package, asset)
            .map_err(|e| format!("Normal space: {e}"))?;
        self.program.world_space_normal = props
            .iter()
            .any(|f| f.name == "bTangentSpaceNormal" && f.flags & 16 == 0);
        let normal = if let Some(data) = data {
            let xyz = Value::components(data).map_err(|e| format!("Normal constant: {e}"))?;
            self.push(0, xyz)
        } else {
            self.emit(scope, pin, 0)
        }
        .map_err(|e| format!("Material normal: {e}"))?;
        if self.program.world_space_normal || self.program.instructions[normal] != [0., 0., 0., 1.]
        {
            self.program.normal_output = Some(normal);
        }
        Ok(())
    }

    /// Count register operands separately from swizzles, texture IDs and literals.
    fn arity(op: f32) -> usize {
        match op as u8 {
            3 | 8 | 9 | 11 | 14 | 21..=25 | 30..=32 | 35 | 42..=44 | 48 | 50 | 59 | 61 | 62 => 1,
            4..=7 | 28 | 33 | 45 | 49 | 54 | 56..=58 | 60 => 2,
            66..=70 | 75..=79 | 81..=83 => 1,
            71 | 87 | 89 | 90 => 2,
            10 | 26 | 27 | 34 | 55 | 80 => 3,
            _ => 0,
        }
    }

    /// Create an isolated child scope with a unique cache identifier.
    fn child_scope<'s>(
        &mut self,
        bytes: &'s [u8],
        package: &'s FPackage,
        args: BTreeMap<Guid, FMaterialArgument>,
    ) -> Scope<'s> {
        let id = self.next_scope;
        self.next_scope += 1;
        Scope {
            id,
            bytes,
            package,
            args,
            caller: None,
        }
    }

    /// Resolve the default UV pin used by samplers and panners.
    fn texture_coordinates(&mut self, tags: &[Tag<'_>]) -> Result<Register, String> {
        let index = match tags
            .iter()
            .find(|t| t.name == "ConstCoordinate")
            .map(|t| t.data)
        {
            None => 0,
            Some([v]) => i32::from(*v),
            Some(data) => FArchive::new(data)
                .i32("ConstCoordinate")
                .map_err(|e| format!("Read default UV: {e}"))?,
        };
        if !(0..8).contains(&index) {
            return Err(format!("Invalid default UV {index}"));
        }
        self.push(12, [1., 1., index as f32])
            .map_err(|e| format!("Default UV {index}: {e}"))
    }

    /// Keep only instructions reachable from material outputs and load live texture sources once.
    fn finish(
        mut self,
        mut images: Option<&mut Vec<uniform::FSourceTexture>>,
    ) -> Result<FMaterialProgram, String> {
        let code = std::mem::take(&mut self.program.instructions);
        let mut live = vec![false; code.len()];
        live[self.program.color] = true;
        for r in [
            self.program.roughness_output,
            self.program.metallic_output,
            self.program.specular_output,
            self.program.normal_output,
            self.program.emissive_output,
            self.program.subsurface_output,
            self.program.pixel_depth_offset,
            self.program.custom_data0,
            self.program.opacity_output,
            self.program.refraction_output,
            self.program.ambient_occlusion,
        ]
        .into_iter()
        .flatten()
        {
            live[r] = true;
        }
        let mut live_custom = vec![false; self.program.custom_expressions.len()];
        for (index, row) in code.iter().enumerate().rev() {
            if live[index] {
                for &operand in &row[1..1 + Self::arity(row[0])] {
                    live[operand as usize] = true;
                }
                if row[0] == 63.
                    && let Some(custom) = self.program.custom_expressions.get(row[1] as usize)
                {
                    live_custom[row[1] as usize] = true;
                    for &(_, r, _) in &custom.inputs {
                        live[r] = true;
                    }
                }
            }
        }
        let mut image_indices = BTreeMap::new();
        let mut registers = vec![0; code.len()];
        let sources = std::mem::take(&mut self.textures);
        let paths: BTreeMap<_, _> = sources.into_iter().map(|(path, id)| (id, path)).collect();
        let slot_params = std::mem::take(&mut self.texture_params);
        for (index, mut row) in code.into_iter().enumerate() {
            if !live[index] {
                continue;
            }
            let count = self.program.instructions.len();

            registers[index] = count;
            let arity = Self::arity(row[0]);
            for operand in &mut row[1..1 + arity] {
                *operand = registers[*operand as usize] as f32;
            }
            if matches!(row[0] as u8, 11 | 14 | 76..=79) {
                let raw_slot = row[3] as usize;
                let resolved = self.resolve_finish_texture(
                    &paths,
                    raw_slot,
                    &mut image_indices,
                    images.as_deref_mut(),
                )?;
                if let Some(param) = slot_params.get(&raw_slot) {
                    self.program
                        .texture_parameters
                        .insert(resolved, param.clone());
                }
                row[3] = resolved as f32;
            }
            self.program.instructions.push(row);
        }
        let mut custom_list = std::mem::take(&mut self.program.custom_expressions);
        for (custom, active) in custom_list.iter_mut().zip(live_custom) {
            if active {
                for (_, r, _) in &mut custom.inputs {
                    *r = registers[*r];
                }
                for (_, tex_id) in &mut custom.texture_inputs {
                    *tex_id = self.resolve_finish_texture(
                        &paths,
                        *tex_id,
                        &mut image_indices,
                        images.as_deref_mut(),
                    )?;
                }
            } else {
                custom.inputs.clear();
                custom.texture_inputs.clear();
            }
        }
        self.program.custom_expressions = custom_list;
        self.program.parameters.retain_mut(|parameter| {
            if !live[parameter.register] {
                return false;
            }
            parameter.register = registers[parameter.register];
            true
        });
        self.program.ambient_occlusion = self.program.ambient_occlusion.map(|r| registers[r]);
        self.program.pixel_depth_offset = self.program.pixel_depth_offset.map(|r| registers[r]);
        self.program.opacity_output = self.program.opacity_output.map(|r| registers[r]);
        self.program.refraction_output = self.program.refraction_output.map(|r| registers[r]);
        self.program.emissive_output = self.program.emissive_output.map(|r| registers[r]);
        self.program.subsurface_output = self.program.subsurface_output.map(|r| registers[r]);
        self.program.custom_data0 = self.program.custom_data0.map(|r| registers[r]);
        self.program.normal_output = self.program.normal_output.map(|r| registers[r]);
        self.program.color = registers[self.program.color];
        self.program.roughness_output = self.program.roughness_output.map(|r| registers[r]);
        self.program.metallic_output = self.program.metallic_output.map(|r| registers[r]);
        self.program.specular_output = self.program.specular_output.map(|r| registers[r]);
        self.program
            .registers()
            .map_err(|e| format!("Validate lowered graph: {e}"))?;
        Ok(self.program)
    }

    /// Reduce arithmetic with known inputs before assigning shader registers.
    fn simplify(&self, op: u8, args: [f32; 3]) -> Option<Folded> {
        let [a, b, t] = args.map(|v| v as usize);
        let literal = |i: usize| {
            let [kind, x, y, z] = *self.program.instructions.get(i)?;
            (kind == 0. && self.program.parameter_slot(i).is_none()).then_some([x, y, z])
        };
        let zero = Some([0.; 3]);
        let one = Some([1.; 3]);
        match op {
            6 | 7 if literal(a) == zero || literal(b) == one => return Some(Folded::Existing(a)),
            6 if literal(b) == zero || literal(a) == one => return Some(Folded::Existing(b)),
            10 if a == b || literal(t) == zero => return Some(Folded::Existing(a)),
            10 if literal(t) == one => return Some(Folded::Existing(b)),
            30 => return Some(Folded::Constant(literal(a)?.map(f32::sin))),
            31 => return Some(Folded::Constant(literal(a)?.map(f32::cos))),
            28 => {
                let x = literal(a)?;
                let y = literal(b)?;
                return Some(Folded::Constant([uniform::dot(x, y); 3]));
            }
            27 => {
                let x = literal(a)?;
                let low = literal(b)?;
                let high = literal(t)?;
                return Some(Folded::Constant(std::array::from_fn(|i| {
                    x[i].max(low[i]).min(high[i])
                })));
            }
            87 if a == b => return Some(Folded::Constant([1.; 3])),
            3..=10 | 21..=25 | 87 => (),
            _ => return None,
        }
        let x = literal(a)?;
        let value = match op {
            3 => [x[b], x[t], x[b]],
            8 => x.map(f32::abs),
            21..=25 => uniform::quantize(op, x),
            9 => x.map(|v| v.clamp(0., 1.)),
            _ => {
                let y = literal(b)?;
                let alpha = if op == 10 { literal(t)? } else { [0.; 3] };
                if op == 7 && y.iter().any(|v| v.abs() < 1e-8) {
                    return None;
                }
                std::array::from_fn(|i| match op {
                    4 => x[i] + y[i],
                    5 => x[i] - y[i],
                    6 => x[i] * y[i],
                    7 => x[i] / y[i],
                    87 => {
                        if y[i] >= x[i] {
                            1.
                        } else {
                            0.
                        }
                    }
                    _ => x[i] + alpha[i] * (y[i] - x[i]),
                })
            }
        };
        Some(Folded::Constant(value))
    }

    /// Deduplicate common subexpressions before the final live register count.
    fn push(&mut self, op: u8, values: [f32; 3]) -> Result<Register, String> {
        let (op, values) = match self.simplify(op, values) {
            Some(Folded::Existing(index)) => return Ok(index),
            Some(Folded::Constant(constant)) => (0, constant),
            None => (op, values),
        };
        let row = [f32::from(op), values[0], values[1], values[2]];
        if let Some(i) = self
            .program
            .instructions
            .iter()
            .enumerate()
            .position(|(index, r)| *r == row && self.program.parameter_slot(index).is_none())
        {
            return Ok(i);
        }
        let index = self.program.instructions.len();
        if self.program.dims.len() < index {
            self.program.dims.resize(index, 3);
        }
        if !values.iter().all(|v| v.is_finite()) {
            return Err("Non-finite material operand".into());
        }
        self.program.instructions.push(row);
        Ok(index)
    }

    /// Resolve a property by its native graph field name.
    fn field<'b, 'c>(fields: &'b [Tag<'c>], key: &str) -> Result<&'b Tag<'c>, String> {
        fields
            .iter()
            .find(|f| f.name == key)
            .ok_or_else(|| format!("No {key} field"))
    }

    /// Read one expression pin with its channel selection.
    fn pin(p: &FPackage, fields: &[Tag<'_>], key: &str) -> Result<Pin, String> {
        let tag = Self::field(fields, key).map_err(|e| format!("Missing pin: {e}"))?;
        Pin::from_package(p, tag.data, None).map_err(|e| format!("Pin {key} failed: {e}"))
    }

    /// Convert an unconnected function preview from its serialized FVector4 including alpha.
    fn preview_constant(package: &FPackage, fields: &[Tag<'_>]) -> Result<[f32; 4], String> {
        let kind = if let Some(tag) = fields.iter().find(|t| t.name == "InputType") {
            package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Preview input type: {e}"))?
        } else {
            "FunctionInput_Vector3".to_owned()
        };
        let mut values = [0.; 4];
        if let Some(tag) = fields.iter().find(|t| t.name == "PreviewValue") {
            match tag.data.len() {
                16 => {
                    values =
                        Value::components(tag.data).map_err(|e| format!("Float preview: {e}"))?
                }
                32 => {
                    for (dst, bytes) in values.iter_mut().zip(tag.data.as_chunks::<8>().0) {
                        *dst = f64::from_le_bytes(*bytes) as f32;
                        if !dst.is_finite() {
                            return Err("Non-finite function preview".into());
                        }
                    }
                }
                n => return Err(format!("Invalid preview vector size {n}")),
            }
        }
        let [x, y, z, w] = values;
        match kind.as_str() {
            "FunctionInput_Scalar" => Ok([x; 4]),
            "FunctionInput_Vector2" => Ok([x, y, 0., 0.]),
            "FunctionInput_Vector3" => Ok([x, y, z, 0.]),
            "FunctionInput_Vector4" => Ok([x, y, z, w]),
            _ => Err(format!("Unsupported unconnected function input {kind}")),
        }
    }

    /// Read a function endpoint identifier without assuming export or pin ordering.
    fn guid(fields: &[Tag<'_>], key: &str) -> Result<Guid, String> {
        let tag = Self::field(fields, key).map_err(|e| format!("Function ID failed: {e}"))?;
        FArchive::new(tag.data)
            .guid()
            .map_err(|e| format!("{key} GUID failed: {e}"))
    }

    /// Resolve an imported function or texture package from its signed object index.
    fn import<'b>(package: &'b FPackage, fields: &[Tag<'_>], key: &str) -> Result<&'b str, String> {
        let index = Self::field(fields, key)
            .map_err(|e| format!("Import failed: {e}"))?
            .object_index()
            .map_err(|e| format!("Bad {key}: {e}"))?;
        package
            .imported_package(index)
            .map_err(|e| format!("{key} import failed: {e}"))?
            .ok_or_else(|| format!("Missing {key}"))
    }

    /// Follow material function redirectors without losing the caller's endpoint identities.
    fn load_function(&self, path: &str) -> Result<(Vec<u8>, FPackage), String> {
        let mut current = path.to_owned();
        let mut visited = std::collections::BTreeSet::new();
        loop {
            if !visited.insert(current.clone()) {
                return Err(format!("Circular function redirect to {current}"));
            }
            let bytes = self
                .load(&current)
                .map_err(|e| format!("Read function {current}: {e}"))?;
            let package =
                FPackage::read(&bytes).map_err(|e| format!("Read {current} header: {e}"))?;
            match core_uobject::redirector::UObjectRedirector::destination(&bytes, &package)
                .map_err(|e| format!("Read {current} redirect: {e}"))?
            {
                Some(dest) => current = dest.to_owned(),
                None => return Ok((bytes, package)),
            }
        }
    }

    /// Inline the requested output after binding caller pins to callee GUIDs.
    fn call<T>(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        output: usize,
        depth: usize,
        compile: fn(&mut Self, &Scope<'_>, Pin, usize) -> Result<T, String>,
    ) -> Result<T, String> {
        let package = scope.package;
        let path = Self::import(package, fields, "MaterialFunction")
            .map_err(|e| format!("Function import failed: {e}"))?;
        let ports = |key: &str, kind: &str| {
            Self::field(fields, key)
                .map_err(|e| format!("Ports failed: {e}"))?
                .structures(&package.names, package.summary.property_version(), kind)
                .map_err(|e| format!("{key} array failed: {e}"))
        };
        let outputs = ports("FunctionOutputs", "FunctionExpressionOutput")
            .map_err(|e| format!("Outputs failed: {e}"))?;
        let target = outputs
            .get(output)
            .ok_or_else(|| format!("Missing output {output} on {path}"))?;
        let id = Self::guid(target, "ExpressionOutputId")
            .map_err(|e| format!("Output identity failed: {e}"))?;
        let (bytes, func) = self
            .load_function(path)
            .map_err(|e| format!("Function {path} failed: {e}"))?;
        let mut args = BTreeMap::new();
        let inputs = if fields.iter().any(|f| f.name == "FunctionInputs") {
            ports("FunctionInputs", "FunctionExpressionInput")
                .map_err(|e| format!("Inputs failed: {e}"))?
        } else {
            Vec::new()
        };
        for row in inputs {
            let key = Self::guid(&row, "ExpressionInputId")
                .map_err(|e| format!("Input identity failed: {e}"))?;
            let pin = Self::pin(package, &row, "Input")
                .map_err(|e| format!("Input on {path} failed: {e}"))?;
            if pin.expression != 0 && args.insert(key, FMaterialArgument::Pending(pin)).is_some() {
                return Err(format!("Duplicate pin {key:x?}"));
            }
        }
        for export in &func.exports {
            if func
                .object(export.class)
                .map_err(|e| format!("Function class failed: {e}"))?
                != "MaterialExpressionFunctionOutput"
            {
                continue;
            }
            let tags = Tag::read(&bytes, &func, export)
                .map_err(|e| format!("{path} output failed: {e}"))?;
            if Self::guid(&tags, "Id").map_err(|e| format!("Output ID failed: {e}"))? != id {
                continue;
            }
            let root =
                Self::pin(&func, &tags, "A").map_err(|e| format!("Function result failed: {e}"))?;
            let mut child = self.child_scope(&bytes, &func, args);
            child.caller = Some(scope);
            return compile(self, &child, root, depth)
                .map_err(|e| format!("{path} output {output} failed: {e}"));
        }
        Err(format!("Unknown output {id:x?} on {path}"))
    }

    /// Resolve one recorded texture table slot into either the GPU material table or CPU images.
    fn resolve_finish_texture<'s>(
        &mut self,
        paths: &'s BTreeMap<usize, String>,
        slot: usize,
        image_indices: &mut BTreeMap<&'s str, usize>,
        images: Option<&mut Vec<uniform::FSourceTexture>>,
    ) -> Result<usize, String> {
        let path = paths
            .get(&slot)
            .ok_or("Missing material texture binding")?
            .as_str();
        if let Some(images) = images {
            if let Some(&id) = image_indices.get(path) {
                return Ok(id);
            }
            let id = images.len();
            let bytes = self
                .load(path)
                .map_err(|e| format!("Vertex texture {path}: {e}"))?;
            let image = uniform::FSourceTexture::read_image(path, &bytes, self.sprite_pixel)
                .map_err(|e| format!("Source {path}: {e}"))?;
            images.push(image);
            image_indices.insert(path, id);
            return Ok(id);
        }
        self.texture(path)
            .map_err(|e| format!("Bind live texture {path}: {e}"))
    }

    /// Pack four BGRA texels per row for the existing scene upload.
    fn texture(&mut self, path: &str) -> Result<usize, String> {
        if let Some((name, source, _)) = &self.font
            && *name == path
        {
            return self
                .program
                .bind_source(source.clone())
                .map_err(|e| format!("Bind font: {e}"));
        }
        if let Some(&index) = self.textures.get(path) {
            return Ok(index);
        }
        if path.starts_with("__DynamicTexture:") {
            let index = self
                .program
                .append_texture_levels(1, 1, &[[0, 0, 0, 255]], false, false)
                .map_err(|e| format!("Dynamic texture {path}: {e}"))?;
            self.textures.insert(path.into(), index);
            return Ok(index);
        }
        let bytes = self
            .load(path)
            .map_err(|e| format!("Texture {path} failed: {e}"))?;
        let index = match self.program.bind_texture(&bytes) {
            Ok(id) => id,
            Err(err) => {
                if let Ok(rt) =
                    crate::texture_render_target_2d::UTextureRenderTarget2D::read(&bytes)
                    && let Some(res) = rt.resource.as_ref()
                {
                    let bgra: Vec<[u8; 4]> = res
                        .pixels
                        .iter()
                        .map(|p| ue_core::color::FLinearColor(*p).to_bgra())
                        .collect();
                    self.program
                        .append_texture_levels(
                            res.width as usize,
                            res.height as usize,
                            &bgra,
                            res.srgb,
                            false,
                        )
                        .map_err(|e| format!("Bind render target {path}: {e}"))?
                } else {
                    return Err(format!("Bind {path}: {err}"));
                }
            }
        };
        self.textures.insert(path.into(), index);
        Ok(index)
    }

    /// Compose selected RGB channels and scalar alpha when a component mask includes channel four.
    fn compose_alpha_mask(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        mask: [bool; 4],
        depth: usize,
    ) -> Result<Register, String> {
        if pin.output != 0 {
            return Err(format!("Unsupported four-channel swizzle {mask:?}"));
        }
        let (alpha, rgb_pre) = if let Some(alpha_src) = self.alpha_pin(scope, pin.clone())? {
            let a = self
                .emit(scope, alpha_src, depth)
                .map_err(|e| format!("Emit alpha: {e}"))?;
            (a, None)
        } else {
            let full = self
                .emit(scope, pin.clone(), depth)
                .map_err(|e| format!("Emit vec4 mask input: {e}"))?;
            if self.last_width != 4 {
                return Err(format!(
                    "Missing alpha output at expr {} out {}",
                    pin.expression, pin.output
                ));
            }
            let a = self.push(70, [full as f32, 0., 0.])?;
            (a, Some(full))
        };
        self.last_width = mask.into_iter().filter(|b| *b).count().clamp(1, 4) as u8;
        let rgb: Vec<usize> = (0..3).filter(|&i| mask[i]).collect();
        if rgb.is_empty() {
            return Ok(alpha);
        }
        let color = match rgb_pre {
            Some(full) => full,
            None => self
                .emit(scope, pin, depth)
                .map_err(|e| format!("Emit mask input: {e}"))?,
        };
        if rgb.len() == 3 {
            return self.push(71, [color as f32, alpha as f32, 0.]);
        }
        let mut channels = Vec::with_capacity(rgb.len() + 1);
        for channel in rgb {
            channels.push(self.push(3, [color as f32, channel as f32, channel as f32])?);
        }
        channels.push(alpha);
        let mut result = None;
        for (axis, reg) in channels.into_iter().enumerate() {
            let mut basis = [0.; 3];
            basis[axis] = 1.;
            let basis = self.push(0, basis)?;
            let term = self.push(6, [reg as f32, basis as f32, 0.])?;
            result = Some(match result {
                Some(acc) => self.push(4, [acc as f32, term as f32, 0.])?,
                None => term,
            });
        }
        result.ok_or_else(|| "Empty alpha mask".into())
    }

    /// Lower component masks to the original expression's alpha output or an RGB swizzle.
    fn component_mask(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        mask: [bool; 4],
        depth: usize,
    ) -> Result<Register, String> {
        let pin =
            Self::pin(scope.package, tags, "Input").map_err(|e| format!("Mask source: {e}"))?;
        if mask[3] {
            return self.compose_alpha_mask(scope, pin, mask, depth);
        }
        let mut selected = (0..3).filter(|&i| mask[i]);
        let first = selected.next().ok_or("No channels selected")?;
        let second = selected.next().unwrap_or(first);
        let source = self
            .emit(scope, pin, depth)
            .map_err(|e| format!("Emit mask input: {e}"))?;
        if selected.next().is_some() {
            return Ok(source);
        }
        self.push(3, [source as f32, first as f32, second as f32])
            .map_err(|e| format!("Emit swizzle: {e}"))
    }

    /// Rotate XY around a texture pivot while retaining the original third coordinate.
    fn rotate_uv(
        &mut self,
        uv: Register,
        [x, y]: [f32; 2],
        angle: Register,
    ) -> Result<Register, String> {
        if self.program.parameter_slot(angle).is_none()
            && self.program.instructions[angle] == [0.; 4]
        {
            return Ok(uv);
        }
        let sine = self
            .push(30, [angle as f32, 0., 0.])
            .map_err(|e| format!("Rotation sine: {e}"))?;
        let cosine = self
            .push(31, [angle as f32, 0., 0.])
            .map_err(|e| format!("Rotation cosine: {e}"))?;
        let origin = self
            .push(0, [x, y, 0.])
            .map_err(|e| format!("UV pivot: {e}"))?;
        let centered = self
            .push(5, [uv as f32, origin as f32, 0.])
            .map_err(|e| format!("Subtract pivot: {e}"))?;
        let swapped = self
            .push(3, [centered as f32, 1., 0.])
            .map_err(|e| format!("Swap XY: {e}"))?;
        let xy = self
            .push(0, [1., 1., 0.])
            .map_err(|e| format!("Rotation plane: {e}"))?;
        let z = self
            .push(0, [0., 0., 1.])
            .map_err(|e| format!("Rotation depth: {e}"))?;
        let signs = self
            .push(0, [-1., 1., 0.])
            .map_err(|e| format!("Rotation signs: {e}"))?;
        let scaled = self
            .push(6, [cosine as f32, xy as f32, 0.])
            .map_err(|e| format!("Rotation scale: {e}"))?;
        let diagonal = self
            .push(4, [scaled as f32, z as f32, 0.])
            .map_err(|e| format!("Preserve rotation depth: {e}"))?;
        let off_diagonal = self
            .push(6, [sine as f32, signs as f32, 0.])
            .map_err(|e| format!("Rotation cross terms: {e}"))?;
        let u = self
            .push(6, [centered as f32, diagonal as f32, 0.])
            .map_err(|e| format!("Scale XY: {e}"))?;
        let v = self
            .push(6, [swapped as f32, off_diagonal as f32, 0.])
            .map_err(|e| format!("Scale YX: {e}"))?;
        let rotated = self
            .push(4, [u as f32, v as f32, 0.])
            .map_err(|e| format!("Rotate axes: {e}"))?;
        self.push(4, [rotated as f32, origin as f32, 0.])
            .map_err(|e| format!("Restore pivot: {e}"))
    }

    /// Remap a pin to its scalar alpha source when a downstream node requests channel four.
    fn alpha_pin(&self, scope: &Scope<'_>, pin: Pin) -> Result<Option<Pin>, String> {
        let mut pin = pin
            .routed(scope.bytes, scope.package, self.instances)
            .map_err(|e| format!("Route alpha source: {e}"))?;
        if pin.expression <= 0 {
            return Ok(None);
        }
        let source = scope
            .package
            .exports
            .get(pin.expression as usize - 1)
            .ok_or("Missing mask source")?;
        let class = scope
            .package
            .object(source.class)
            .map_err(|e| format!("Read mask source class: {e}"))?;
        if pin.output != 0 && class != "MaterialExpressionMaterialFunctionCall" {
            return Ok(None);
        }
        match class {
            "MaterialExpressionConstant4Vector"
            | "MaterialExpressionFunctionInput"
            | "MaterialExpressionAppendVector" => {
                pin.mask = [1, 0, 0, 0, 1];
            }
            "MaterialExpressionCustom"
            | "MaterialExpressionSceneColor"
            | "MaterialExpressionSceneTexture"
            | "MaterialExpressionTextureSample"
            | "MaterialExpressionTextureSampleParameter2D"
            | "MaterialExpressionSpriteTextureSampler"
            | "MaterialExpressionVectorParameter"
            | "MaterialExpressionCollectionParameter"
            | "MaterialExpressionVertexColor"
            | "MaterialExpressionParticleColor" => {
                pin.output = 4;
                pin.mask = [1, 0, 0, 0, 1];
            }
            "MaterialExpressionFunctionOutput" => {
                let tags = Tag::read(scope.bytes, scope.package, source)
                    .map_err(|e| format!("Read FunctionOutput alpha tags: {e}"))?;
                let a = Self::pin(scope.package, &tags, "A")
                    .map_err(|e| format!("FunctionOutput alpha pin: {e}"))?;
                return self.alpha_pin(scope, a);
            }
            "MaterialExpressionMaterialFunctionCall" => {
                pin.mask = [1, 0, 0, 0, 1];
            }
            _ => return Ok(None),
        }
        Ok(Some(pin))
    }

    /// Lower an If node using strict comparison semantics and optional thresholded equality branch.
    fn emit_if(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let pin_opt = |key: &str| -> Result<Option<Pin>, String> {
            let Some(tag) = tags.iter().find(|t| t.name == key) else {
                return Ok(None);
            };
            Pin::from_package(p, tag.data, None)
                .map(|v| (v.expression != 0).then_some(v))
                .map_err(|e| format!("If.{key}: {e}"))
        };
        let a = self
            .emit(
                scope,
                Self::pin(p, tags, "A").map_err(|e| format!("If.A: {e}"))?,
                depth,
            )
            .map_err(|e| format!("If.A: {e}"))?;
        let b = if let Some(pin) = pin_opt("B")? {
            self.emit(scope, pin, depth)
                .map_err(|e| format!("If.B: {e}"))?
        } else {
            let value = match tags.iter().find(|f| f.name == "ConstB") {
                Some(tag) => {
                    Value::components::<1>(tag.data).map_err(|e| format!("If.ConstB: {e}"))?[0]
                }
                None => 0.,
            };
            self.push(0, [value; 3])
                .map_err(|e| format!("If default B: {e}"))?
        };
        let gt = self
            .emit(
                scope,
                Self::pin(p, tags, "AGreaterThanB")
                    .map_err(|e| format!("If.AGreaterThanB: {e}"))?,
                depth,
            )
            .map_err(|e| format!("If.AGreaterThanB: {e}"))?;
        let lt = self
            .emit(
                scope,
                Self::pin(p, tags, "ALessThanB").map_err(|e| format!("If.ALessThanB: {e}"))?,
                depth,
            )
            .map_err(|e| format!("If.ALessThanB: {e}"))?;
        let b_minus_a = self.push(5, [b as f32, a as f32, 0.])?;
        let branch = self.push(55, [b_minus_a as f32, lt as f32, gt as f32])?;
        let Some(eq_pin) = pin_opt("AEqualsB")? else {
            return Ok(branch);
        };
        let eq = self
            .emit(scope, eq_pin, depth)
            .map_err(|e| format!("If.AEqualsB: {e}"))?;
        let threshold = match tags.iter().find(|f| f.name == "EqualsThreshold") {
            Some(tag) => {
                Value::components::<1>(tag.data).map_err(|e| format!("If.EqualsThreshold: {e}"))?[0]
            }
            None => 0.00001,
        };
        let diff = self.push(5, [a as f32, b as f32, 0.])?;
        let dist = self.push(8, [diff as f32, 0., 0.])?;
        let tol = self.push(0, [threshold; 3])?;
        let exceeds = self.push(5, [dist as f32, tol as f32, 0.])?;
        self.push(55, [exceeds as f32, branch as f32, eq as f32])
    }

    /// Lower connected native expressions once per caller scope and reuse shared DAG results.
    fn emit(&mut self, scope: &Scope<'_>, pin: Pin, depth: usize) -> Result<Register, String> {
        let key = (scope.id, pin.expression, pin.output, pin.mask);
        if let Some(&reg) = self.reg_memo.get(&key) {
            self.last_width = self.reg_widths.get(&key).copied().unwrap_or(3);
            return Ok(reg);
        }
        if depth >= 96 || self.remaining == 0 {
            return Err("Material expansion limit reached".into());
        }
        self.remaining -= 1;
        self.last_width = 3;
        let reg = self.emit_uncached(scope, pin, depth + 1)?;
        self.reg_memo.insert(key, reg);
        self.reg_widths.insert(key, self.last_width);
        if reg >= self.program.dims.len() {
            self.program.dims.resize(reg + 1, 3);
        }
        if self.last_width == 1 || self.last_width == 4 {
            self.program.dims[reg] = self.last_width;
        }
        Ok(reg)
    }

    /// Forward an alpha request through a nested MaterialFunctionCall output pin.
    fn emit_alpha(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        depth: usize,
    ) -> Result<Register, String> {
        let target = self
            .alpha_pin(scope, pin)?
            .ok_or("Missing function alpha output")?;
        let reg = self.emit(scope, target, depth)?;
        self.last_width = 1;
        Ok(reg)
    }

    /// Lower recognized HLSL custom nodes after compiling their bound named inputs.
    /// Lower HLSL custom nodes, retaining spatial CPU fast paths when available.
    fn emit_custom(
        &mut self,
        scope: &Scope<'_>,
        export_index: i32,
        tags: &[Tag<'_>],
        pin_output: i32,
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let text = |key: &str| {
            tags.iter()
                .find(|t| t.name == key)
                .and_then(|t| FArchive::new(t.data).string().ok())
                .unwrap_or_default()
        };
        let code = text("Code");
        let compact: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        let rows = if let Some(tag) = tags.iter().find(|t| t.name == "Inputs") {
            tag.structures(&p.names, p.summary.property_version(), "CustomInput")
                .map_err(|e| format!("Custom inputs: {e}"))?
        } else {
            Vec::new()
        };
        let mut inputs = Vec::new();
        let mut texture_inputs = Vec::new();
        for row in rows {
            let name = match Self::field(&row, "InputName") {
                Ok(t) if t.types.first().map(String::as_str) == Some("StrProperty") => {
                    FArchive::new(t.data)
                        .string()
                        .map(|s| s.trim_end_matches('\0').to_owned())
                }
                Ok(t) => p.names.resolve(&mut FArchive::new(t.data)),
                Err(_) => Ok(String::new()),
            }
            .map_err(|e| format!("Custom input name: {e}"))?;
            if name.is_empty() || name == "None" {
                continue;
            }
            let pin =
                Self::pin(p, &row, "Input").map_err(|e| format!("Custom input {name}: {e}"))?;
            if pin.expression == 0 {
                inputs.push((name, self.push(0, [0.; 3])?, 1));
            } else if let Some(tex) = self
                .texture_object(scope, &pin, depth)
                .map_err(|e| format!("Custom texture {name}: {e}"))?
            {
                let next = self.textures.len();
                let id = *self.textures.entry(tex.path).or_insert(next);
                texture_inputs.push((name, id));
            } else {
                let r = self
                    .emit(scope, pin, depth)
                    .map_err(|e| format!("Custom {name}: {e}"))?;
                inputs.push((name, r, self.last_width));
            }
        }
        match (compact.as_str(), inputs.as_slice()) {
            ("length(x)" | "return length(x);", [(n, x, _)]) if n == "x" => {
                self.last_width = 1;
                return self.push(if self.spatial { 15 } else { 62 }, [*x as f32, 0., 0.]);
            }
            ("sign(x)" | "return sign(x);", [(n, x, w)]) if n == "x" => {
                self.last_width = *w;
                return self.push(if self.spatial { 16 } else { 61 }, [*x as f32, 0., 0.]);
            }
            ("GetPrimitiveData(Parameters).LocalObjectBoundsMin.xyz", []) => {
                self.last_width = 3;
                return self.push(85, [0.; 3]);
            }
            ("GetPrimitiveData(Parameters).LocalObjectBoundsMax.xyz", []) => {
                self.last_width = 3;
                return self.push(86, [0.; 3]);
            }
            _ => {}
        }
        if self.spatial || self.sprite_pixel {
            return Err(format!(
                "Unsupported Custom ({}): {code}",
                text("Description")
            ));
        }
        let output_type = Self::custom_output_type(p, tags)?;
        let normalized = Self::normalize_custom_code(&code);
        let id = if let Some(&existing) = self.custom_memo.get(&(scope.id, export_index)) {
            existing
        } else {
            self.program.world_to_clip |= normalized.contains("WorldToClip");
            self.program.view_size |= normalized.contains("ViewSizeAndInvSize")
                || normalized.contains("BufferSizeAndInvSize");
            let index = self.program.custom_expressions.len();
            self.program.custom_expressions.push(FCustomExpression {
                output_type,
                inputs,
                texture_inputs,
                code: normalized,
            });
            self.custom_memo.insert((scope.id, export_index), index);
            index
        };
        self.last_width = if pin_output == 4 { 1 } else { output_type };
        self.push(63, [id as f32, pin_output as f32, f32::from(output_type)])
    }

    /// Parse ECustomMaterialOutputType to vector channel count 1..=4.
    fn custom_output_type(package: &FPackage, tags: &[Tag<'_>]) -> Result<u8, String> {
        let Some(tag) = tags.iter().find(|t| t.name == "OutputType") else {
            return Ok(3);
        };
        if let [byte] = tag.data {
            return Ok(byte.saturating_add(1).min(4));
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Read Custom OutputType: {e}"))?;
        match name.rsplit("::").next() {
            Some("CMOT_Float1") => Ok(1),
            Some("CMOT_Float2") => Ok(2),
            Some("CMOT_Float3") => Ok(3),
            Some("CMOT_Float4") => Ok(4),
            _ => Err(format!("Unsupported Custom OutputType {name}")),
        }
    }

    /// Ensure expression-only custom snippets return their value cleanly in HLSL functions.
    fn normalize_custom_code(code: &str) -> String {
        let trimmed = code.trim();
        let has_return = trimmed
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|word| word == "return");
        if has_return || trimmed.ends_with(';') {
            code.to_owned()
        } else {
            format!("return ({trimmed});")
        }
    }

    /// Compile SceneColor or SceneDepth using Coordinates or OffsetFraction input modes.
    fn emit_scene_sample(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        color: bool,
        output: usize,
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let offset_mode = match tags.iter().find(|t| t.name == "InputMode") {
            None => false,
            Some(t) if t.data.len() == 1 => t.data[0] == 1,
            Some(t) => {
                p.names
                    .resolve(&mut FArchive::new(t.data))
                    .map_err(|e| format!("Read InputMode: {e}"))?
                    .rsplit("::")
                    .next()
                    == Some("OffsetFraction")
            }
        };
        let linked = tags
            .iter()
            .find(|t| t.name == "Input")
            .map(|t| Pin::from_package(p, t.data, None))
            .transpose()
            .map_err(|e| format!("Read scene sample input: {e}"))?
            .filter(|pin| pin.expression != 0);
        let coords = if let Some(pin) = linked {
            self.emit(scope, pin, depth)
                .map_err(|e| format!("Compile scene sample coords: {e}"))?
        } else if offset_mode {
            let [x, y] = Self::read_vec2_tag(tags, "ConstInput")?;
            self.push(0, [x, y, 0.])?
        } else {
            self.push(64, [0.; 3])?
        };
        self.program.view_size = true;
        let op = if color { 67 } else { 66 };
        self.last_width = if color && output != 4 { 4 } else { 1 };
        self.push(op, [coords as f32, f32::from(offset_mode), output as f32])
    }

    /// Parse a 2D vector property serialized as floats or LWC doubles.
    fn read_vec2_tag(tags: &[Tag<'_>], name: &str) -> Result<[f32; 2], String> {
        let Some(tag) = tags.iter().find(|t| t.name == name) else {
            return Ok([0.; 2]);
        };
        let [x, y] = match tag.data.len() {
            8 => Value::components::<2>(tag.data)?,
            16 => [
                f64::from_le_bytes(tag.data[0..8].try_into().map_err(|_| "vec2 X")?) as f32,
                f64::from_le_bytes(tag.data[8..16].try_into().map_err(|_| "vec2 Y")?) as f32,
            ],
            n => return Err(format!("Invalid 2D vector size {n} for {name}")),
        };
        if !x.is_finite() || !y.is_finite() {
            return Err(format!("Non-finite 2D constant {name}"));
        }
        Ok([x, y])
    }

    /// Compile SceneTexture (SceneColor, SceneDepth, CustomDepth, CustomStencil, Size, InvSize).
    fn emit_scene_texture(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        output: usize,
        depth: usize,
    ) -> Result<Register, String> {
        self.program.view_size = true;
        if matches!(output, 1 | 2) {
            self.last_width = 2;
            return self.push(65, [f32::from(output == 2), 0., 0.]);
        }
        let id = Self::scene_texture_id(scope.package, tags)?;
        let linked = tags
            .iter()
            .find(|t| t.name == "Coordinates")
            .map(|t| Pin::from_package(scope.package, t.data, None))
            .transpose()
            .map_err(|e| format!("Read SceneTexture coords: {e}"))?
            .filter(|pin| pin.expression != 0);
        let coords = if let Some(pin) = linked {
            self.emit(scope, pin, depth)
                .map_err(|e| format!("Compile SceneTexture coords: {e}"))?
        } else {
            self.push(64, [0.; 3])?
        };
        self.last_width = if output == 4 || !matches!(id, 0 | 4) {
            1
        } else {
            4
        };
        self.push(68, [coords as f32, f32::from(id), output as f32])
    }

    /// Resolve ESceneTextureId to canonical shader lookup slots 0..=4.
    fn scene_texture_id(package: &FPackage, tags: &[Tag<'_>]) -> Result<u8, String> {
        let Some(tag) = tags.iter().find(|t| t.name == "SceneTextureId") else {
            return Ok(0);
        };
        if let [byte] = tag.data {
            return match byte {
                0 => Ok(0),
                1 => Ok(1),
                13 => Ok(2),
                14 => Ok(4),
                25 => Ok(3),
                _ => Err(format!("Unsupported SceneTextureId ordinal {byte}")),
            };
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Read SceneTextureId: {e}"))?;
        match name.rsplit("::").next() {
            Some("PPI_SceneColor") => Ok(0),
            Some("PPI_SceneDepth") => Ok(1),
            Some("PPI_CustomDepth") => Ok(2),
            Some("PPI_PostProcessInput0") => Ok(4),
            Some("PPI_CustomStencil") => Ok(3),
            _ => Err(format!("Unsupported SceneTextureId {name}")),
        }
    }

    /// Compile TransformPosition across Local, World, and TranslatedWorld spaces.
    fn emit_transform_position(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let space = |key: &str| -> Result<u8, String> {
            let Some(tag) = tags.iter().find(|t| t.name == key) else {
                return Ok(0);
            };
            if let [byte] = tag.data {
                return match *byte {
                    0 | 6 | 7 => Ok(0),
                    1 => Ok(1),
                    2 => Ok(2),
                    _ => Err(format!("Unsupported position space ordinal {byte}")),
                };
            }
            let name = p
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Read {key}: {e}"))?;
            match name.rsplit("::").next() {
                Some(
                    "TRANSFORMPOSSOURCE_Local"
                    | "TRANSFORMPOSSOURCE_Instance"
                    | "TRANSFORMPOSSOURCE_Particle",
                ) => Ok(0),
                Some("TRANSFORMPOSSOURCE_World") => Ok(1),
                Some("TRANSFORMPOSSOURCE_TranslatedWorld") => Ok(2),
                _ => Err(format!("Unsupported position space {name}")),
            }
        };
        let src = space("TransformSourceType")?;
        let dst = space("TransformType")?;
        let pin =
            Self::pin(p, tags, "Input").map_err(|e| format!("TransformPosition.Input: {e}"))?;
        let reg = self
            .emit(scope, pin, depth)
            .map_err(|e| format!("TransformPosition input: {e}"))?;
        let width = self.last_width.min(3);
        self.last_width = width;
        if src == dst {
            return Ok(reg);
        }
        self.push(69, [reg as f32, f32::from(src), f32::from(dst)])
    }

    /// Compile MaterialExpressionViewProperty into View buffer uniforms or constants.
    fn emit_view_property(
        &mut self,
        package: &FPackage,
        tags: &[Tag<'_>],
        output: usize,
    ) -> Result<Register, String> {
        let property = match tags.iter().find(|t| t.name == "Property") {
            Some(t) if t.data.len() == 1 => match t.data[0] {
                0 => "MEVP_BufferSize",
                1 => "MEVP_FieldOfView",
                2 => "MEVP_TanHalfFieldOfView",
                3 => "MEVP_ViewSize",
                4 => "MEVP_WorldSpaceViewPosition",
                5 => "MEVP_WorldSpaceCameraPosition",
                6 => "MEVP_ViewportOffset",
                7 => "MEVP_TemporalSampleCount",
                8 => "MEVP_TemporalSampleIndex",
                9 => "MEVP_TemporalSampleOffset",
                12 => "MEVP_PreExposure",
                14 => "MEVP_ResolutionFraction",
                19 => "MEVP_NearPlane",
                other => return Err(format!("Unsupported view property ordinal {other}")),
            }
            .to_owned(),
            Some(t) => package
                .names
                .resolve(&mut FArchive::new(t.data))
                .map_err(|e| format!("ViewProperty.Property: {e}"))?,
            None => "MEVP_FieldOfView".to_owned(),
        };
        match property.rsplit("::").next() {
            Some("MEVP_BufferSize" | "MEVP_ViewSize") => {
                self.program.view_size = true;
                self.last_width = 2;
                self.push(65, [f32::from(output == 1), 0., 0.])
            }
            Some("MEVP_WorldSpaceViewPosition" | "MEVP_WorldSpaceCameraPosition") => {
                self.last_width = 3;
                self.push(47, [0.; 3])
            }
            Some("MEVP_TemporalSampleCount") => {
                self.last_width = 1;
                self.push(0, [8.; 3])
            }
            Some("MEVP_TemporalSampleIndex") => {
                self.last_width = 1;
                self.push(84, [0.; 3])
            }
            Some("MEVP_TemporalSampleOffset" | "MEVP_ViewportOffset") => {
                self.last_width = 2;
                self.push(0, [0.; 3])
            }
            Some("MEVP_PreExposure" | "MEVP_ResolutionFraction") => {
                self.last_width = 1;
                self.push(0, [1.; 3])
            }
            Some("MEVP_NearPlane") => {
                self.last_width = 1;
                self.push(0, [10.; 3])
            }
            Some("MEVP_FieldOfView") => {
                self.last_width = 2;
                self.push(0, [std::f32::consts::FRAC_PI_2; 3])
            }
            Some("MEVP_TanHalfFieldOfView") => {
                self.last_width = 2;
                self.push(0, [1.; 3])
            }
            _ => Err(format!("Unsupported view property {property}")),
        }
    }

    /// Resolve a vector transform space enum from either legacy byte ordinals or FName tags.
    fn vector_space(
        package: &FPackage,
        tags: &[Tag<'_>],
        key: &str,
        default: &str,
    ) -> Result<String, String> {
        let Some(tag) = tags.iter().find(|field| field.name == key) else {
            return Ok(default.to_owned());
        };
        if let [byte] = tag.data {
            let names = if key == "TransformSourceType" {
                [
                    "TRANSFORMSOURCE_Tangent",
                    "TRANSFORMSOURCE_Local",
                    "TRANSFORMSOURCE_World",
                    "TRANSFORMSOURCE_View",
                    "TRANSFORMSOURCE_Camera",
                    "TRANSFORMSOURCE_ParticleWorld",
                    "TRANSFORMSOURCE_Instance",
                ]
            } else {
                [
                    "TRANSFORM_Tangent",
                    "TRANSFORM_Local",
                    "TRANSFORM_World",
                    "TRANSFORM_View",
                    "TRANSFORM_Camera",
                    "TRANSFORM_ParticleWorld",
                    "TRANSFORM_Instance",
                ]
            };
            return names
                .get(usize::from(*byte))
                .map(|s| (*s).to_owned())
                .ok_or_else(|| format!("Unsupported transform {key} ordinal {byte}"));
        }
        package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map(|s| s.rsplit("::").next().unwrap_or(&s).to_owned())
            .map_err(|e| format!("Transform {key}: {e}"))
    }

    /// Resolve texture binding and UV register for 2D sampling and antialiased mask nodes.
    fn emit_texture_uv_binding(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        parameterized: bool,
        sprite_sampler: bool,
        sub_uv_sprite: bool,
        depth: usize,
    ) -> Result<(Register, bool, String, Option<String>), String> {
        let p = scope.package;
        let has_object = tags
            .iter()
            .find(|tag| tag.name == "TextureObject")
            .map(|tag| Pin::from_package(p, tag.data, None))
            .transpose()
            .map_err(|e| format!("Read sampler object: {e}"))?
            .is_some_and(|v| v.expression != 0);
        let binding = if has_object {
            let object =
                Self::pin(p, tags, "TextureObject").map_err(|e| format!("Sampler object: {e}"))?;
            self.texture_object(scope, &object, depth)
                .map_err(|e| format!("Bind sampler object: {e}"))?
                .ok_or("Expected texture object")?
        } else if sprite_sampler {
            self.sprite_sampler_binding(p, tags)
                .map_err(|e| format!("Sprite sampler texture: {e}"))?
        } else {
            self.texture_binding(p, tags, parameterized)
                .map_err(|e| format!("Sampler texture: {e}"))?
        };
        let linked = tags
            .iter()
            .find(|t| t.name == "Coordinates")
            .map(|t| Pin::from_package(p, t.data, None))
            .transpose()
            .map_err(|e| format!("Decode texture UV: {e}"))?
            .filter(|pin| pin.expression != 0);
        let uv = if self.sprite_pixel && sub_uv_sprite {
            self.push(39, [0.; 3])
                .map_err(|e| format!("SubUV coordinates: {e}"))?
        } else if let Some(link) = linked {
            self.emit(scope, link, depth)
                .map_err(|e| format!("Compile texture UV: {e}"))?
        } else {
            self.texture_coordinates(tags)
                .map_err(|e| format!("Bind default mesh UV: {e}"))?
        };
        Ok((uv, binding.normal, binding.path, binding.param_name))
    }

    /// Parse ETextureColorChannel for AntialiasedTextureMask, defaulting to TCC_Alpha (3).
    fn antialiased_mask_channel(scope: &Scope<'_>, tags: &[Tag<'_>]) -> Result<u8, String> {
        let Some(tag) = tags.iter().find(|t| t.name == "Channel") else {
            return Ok(3);
        };
        if let [byte] = tag.data {
            return (*byte <= 3)
                .then_some(*byte)
                .ok_or_else(|| format!("Unsupported texture color channel ordinal {byte}"));
        }
        let name = scope
            .package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Read AntialiasedTextureMask.Channel: {e}"))?;
        match name.rsplit("::").next() {
            Some("TCC_Red") => Ok(0),
            Some("TCC_Green") => Ok(1),
            Some("TCC_Blue") => Ok(2),
            Some("TCC_Alpha") => Ok(3),
            _ => Err(format!("Unsupported texture color channel {name}")),
        }
    }

    /// Evaluate a single node in a local DAG without inspecting the scope register memo.
    fn emit_uncached(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let pin = pin
            .routed(scope.bytes, p, self.instances)
            .map_err(|e| format!("Route failed: {e}"))?;
        if pin.expression <= 0 || pin.output < 0 {
            return Err("Invalid local material link".into());
        }
        let export = p
            .exports
            .get(pin.expression as usize - 1)
            .ok_or("Missing expression")?;
        let class = p
            .object(export.class)
            .map_err(|e| format!("Node class failed: {e}"))?;
        let kind = class
            .strip_prefix("MaterialExpression")
            .ok_or("Expected expression node")?;
        self.program.uses_instance_card_data |= matches!(
            kind,
            "PerInstanceRandom"
                | "PerInstanceCustomData"
                | "PerInstanceCustomData3Vector"
                | "WorldPosition"
                | "ActorPositionWS"
        );
        let tags = Tag::read(scope.bytes, p, export)
            .map_err(|e| format!("{} tags failed: {e}", export.name))?;
        let input = |this: &mut Self, key: &str| -> Result<usize, String> {
            let next = Self::pin(p, &tags, key).map_err(|e| format!("{kind}.{key} failed: {e}"))?;
            this.emit(scope, next, depth)
                .map_err(|e| format!("{kind}.{key} failed: {e}"))
        };
        let connected = |key: &str| -> Result<bool, String> {
            let Some(tag) = tags.iter().find(|tag| tag.name == key) else {
                return Ok(false);
            };
            Pin::from_package(p, tag.data, None)
                .map(|v| v.expression != 0)
                .map_err(|e| format!("Read {kind}.{key}: {e}"))
        };
        let scalar = |key: &str, default: f32| -> Result<f32, String> {
            let Some(tag) = tags.iter().find(|f| f.name == key) else {
                return Ok(default);
            };
            Ok(Value::components::<1>(tag.data)
                .map_err(|e| format!("{kind}.{key} scalar failed: {e}"))?[0])
        };
        let flag = |key: &str| {
            tags.iter()
                .find(|f| f.name == key)
                .is_some_and(|f| f.flags & 16 != 0)
        };
        let output = pin.output as usize;
        if output != 0
            && !matches!(
                kind,
                "MaterialFunctionCall"
                    | "GetMaterialAttributes"
                    | "BreakMaterialAttributes"
                    | "TextureSample"
                    | "ParticleSubUV"
                    | "TextureSampleParameter2D"
                    | "SpriteTextureSampler"
                    | "FontSampleParameter"
                    | "FontSample"
                    | "ParticleColor"
                    | "Custom"
                    | "SceneColor"
                    | "SceneTexture"
                    | "ScreenPosition"
                    | "DynamicParameter"
                    | "WorldPosition"
                    | "LandscapeGrassOutput"
                    | "VertexColor"
                    | "VectorParameter"
                    | "CollectionParameter"
            )
        {
            return Err(format!("Unsupported {kind} output {output}"));
        }
        match kind {
            "FunctionOutput" => {
                let a = Self::pin(p, &tags, "A")
                    .map_err(|e| format!("FunctionOutput.A failed: {e}"))?;
                if pin.mask == [1, 0, 0, 0, 1] {
                    self.emit_alpha(scope, a, depth)
                } else {
                    self.emit(scope, a, depth)
                }
            }
            "MaterialFunctionCall" => self
                .call(
                    scope,
                    &tags,
                    output,
                    depth,
                    if pin.mask == [1, 0, 0, 0, 1] {
                        Self::emit_alpha
                    } else {
                        Self::emit
                    },
                )
                .map_err(|e| format!("{} failed: {e}", export.name)),
            "FunctionInput" => {
                let alpha = pin.mask == [1, 0, 0, 0, 1];
                let key = Self::guid(&tags, "Id").map_err(|e| format!("Input ID failed: {e}"))?;
                let declared_width = if alpha {
                    Some(1u8)
                } else {
                    tags.iter()
                        .find(|t| t.name == "InputType")
                        .and_then(|t| p.names.resolve(&mut FArchive::new(t.data)).ok())
                        .and_then(|s| match s.rsplit("::").next() {
                            Some("FunctionInput_Scalar") => Some(1u8),
                            Some("FunctionInput_Vector2") => Some(2u8),
                            Some("FunctionInput_Vector4") => Some(4u8),
                            _ => None,
                        })
                };
                if let Some(arg) = scope.args.get(&key) {
                    let reg = match arg {
                        FMaterialArgument::Value { alpha: a, .. } if alpha => {
                            a.ok_or_else(|| "Missing function alpha argument".into())
                        }
                        FMaterialArgument::Value { rgb, .. } => Ok(*rgb),
                        FMaterialArgument::Pending(caller_pin) => {
                            let caller = scope.caller.ok_or("Missing function caller scope")?;
                            let target = if alpha {
                                let class = caller_pin
                                    .routed(caller.bytes, caller.package, self.instances)
                                    .ok()
                                    .and_then(|r| {
                                        caller
                                            .package
                                            .exports
                                            .get(r.expression.checked_sub(1)? as usize)
                                    })
                                    .and_then(|e| caller.package.object(e.class).ok())
                                    .unwrap_or("Unknown");
                                self.alpha_pin(caller, caller_pin.clone())?.ok_or_else(|| {
                                    format!("Missing function alpha argument ({class})")
                                })?
                            } else {
                                caller_pin.clone()
                            };
                            self.emit(caller, target, depth)
                                .map_err(|e| format!("Argument failed: {e}"))
                        }
                    }?;
                    if let Some(width) = declared_width {
                        self.last_width = width;
                    }
                    return Ok(reg);
                }
                if flag("bUsePreviewValueAsDefault") {
                    if tags.iter().any(|t| t.name == "Preview") {
                        let preview = Self::pin(p, &tags, "Preview")
                            .map_err(|e| format!("Preview pin: {e}"))?;
                        if preview.expression != 0 {
                            let target = if alpha {
                                self.alpha_pin(scope, preview)?
                                    .ok_or("Missing function preview alpha")?
                            } else {
                                preview
                            };
                            let reg = self
                                .emit(scope, target, depth)
                                .map_err(|e| format!("Preview link: {e}"))?;
                            if let Some(width) = declared_width {
                                self.last_width = width;
                            }
                            return Ok(reg);
                        }
                    }
                    let [r, g, b, w] = Self::preview_constant(p, &tags)
                        .map_err(|e| format!("Function preview: {e}"))?;
                    self.last_width = declared_width.unwrap_or(3);
                    return self
                        .push(0, if alpha { [w; 3] } else { [r, g, b] })
                        .map_err(|e| format!("Preview literal: {e}"));
                }
                Err(format!("Unbound argument {key:x?}"))
            }
            "StaticBool" => self.push(0, [f32::from(flag("Value")); 3]),
            "StaticBoolParameter" => {
                let name = tags
                    .iter()
                    .find(|t| t.name == "ParameterName")
                    .map(|t| p.names.resolve(&mut FArchive::new(t.data)))
                    .transpose()
                    .map_err(|e| format!("StaticBoolParameter name: {e}"))?
                    .unwrap_or_default();
                let enabled =
                    Pin::static_switch_override(self.instances, &name, flag("DefaultValue"));
                self.push(0, [f32::from(enabled); 3])
            }
            "StaticSwitch" => {
                let enabled = if connected("Value")? {
                    let condition =
                        input(self, "Value").map_err(|e| format!("Switch failed: {e}"))?;
                    let reg = self.program.instructions[condition];
                    if reg[0] != 0. {
                        return Err("Non-constant static switch".into());
                    }
                    reg[1] != 0.
                } else {
                    flag("DefaultValue")
                };
                input(self, if enabled { "A" } else { "B" })
                    .map_err(|e| format!("Switch branch failed: {e}"))
            }
            "ScalarParameter" | "VectorParameter"
                if self.dynamic && tags.iter().any(|f| f.name == "ParameterName") =>
            {
                let reg = self
                    .dynamic_input(scope, &pin, &tags, kind == "VectorParameter")
                    .map_err(|e| format!("Uniform input: {e}"))?;
                self.last_width = if kind == "ScalarParameter" || output != 0 {
                    1
                } else {
                    3
                };
                Ok(reg)
            }
            "ScalarParameter" | "VectorParameter" => {
                let value = pin
                    .evaluate(scope.bytes, p, self.instances)
                    .map_err(|e| format!("Parameter failed: {e}"))?;
                match value {
                    Some(Value::Scalar(x)) => {
                        self.last_width = 1;
                        self.push(0, [x; 3])
                    }
                    Some(Value::Vector([x, y, z, _])) => {
                        self.last_width = if output == 0 { 3 } else { 1 };
                        self.push(0, [x, y, z])
                    }
                    _ => Err("Unsupported input parameter".into()),
                }
            }
            "Constant2Vector" => {
                let x = scalar("R", 0.).map_err(|e| format!("Vector X: {e}"))?;
                let y = scalar("G", 0.).map_err(|e| format!("Vector Y: {e}"))?;
                self.last_width = 2;
                self.push(0, [x, y, 0.])
            }
            "Constant3Vector" | "Constant4Vector" => {
                let [r, g, b, alpha] = if let Some(tag) = tags.iter().find(|t| t.name == "Constant")
                {
                    Value::components(tag.data)
                        .map_err(|e| format!("Constant3Vector color: {e}"))?
                } else {
                    [0.; 4]
                };
                if pin.mask[0] != 0 && pin.mask[4] != 0 && pin.mask[1..4] == [0; 3] {
                    self.last_width = 1;
                    return self.push(0, [alpha; 3]);
                }
                if kind == "Constant4Vector" {
                    let rgb = self.push(0, [r, g, b])?;
                    let a_reg = self.push(0, [alpha; 3])?;
                    self.last_width = 4;
                    return self.push(71, [rgb as f32, a_reg as f32, 0.]);
                }
                self.last_width = 3;
                self.push(0, [r, g, b])
            }
            "BlackBody" => {
                let temperature =
                    input(self, "Temp").map_err(|e| format!("Black body temperature: {e}"))?;
                let [op, kelvin, _, _] = self.program.instructions[temperature];
                if op != 0. {
                    return Err(
                        "Varying black body temperature requires a shader evaluation".into(),
                    );
                }
                let [r, g, b, _] = ue_core::color::FLinearColor::black_body(kelvin).0;
                self.push(0, [r, g, b])
            }
            "FeatureLevelSwitch" => {
                let default =
                    Self::pin(p, &tags, "Default").map_err(|e| format!("Feature default: {e}"))?;
                if default.expression == 0 {
                    return Err("Missing feature level default".into());
                }
                const SM6: usize = 4;
                let mut choice = default;
                if let Some(field) = tags.iter().find(|t| t.name == "Inputs" && t.index == SM6) {
                    let pin = Pin::from_package(p, field.data, None)
                        .map_err(|e| format!("SM6 input: {e}"))?;
                    if pin.expression != 0 {
                        choice = pin;
                    }
                }
                self.emit(scope, choice, depth)
                    .map_err(|e| format!("Feature level: {e}"))
            }
            "Time" => {
                let period = if flag("bOverride_Period") {
                    let period = scalar("Period", 0.).map_err(|e| format!("Time period: {e}"))?;
                    if period == 0. {
                        return self.push(0, [0.; 3]);
                    }
                    period.abs()
                } else {
                    0.
                };
                self.push(29, [f32::from(flag("bIgnorePause")), period, 0.])
            }
            "Sine" | "Cosine" => {
                let mut angle = input(self, "Input").map_err(|e| format!("{kind} angle: {e}"))?;
                let period = scalar("Period", 1.).map_err(|e| format!("{kind} period: {e}"))?;
                if period > 0. {
                    let scale = self
                        .push(0, [std::f32::consts::TAU / period; 3])
                        .map_err(|e| format!("{kind} frequency: {e}"))?;
                    angle = self
                        .push(6, [angle as f32, scale as f32, 0.])
                        .map_err(|e| format!("{kind} phase: {e}"))?;
                }
                self.push(if kind == "Sine" { 30 } else { 31 }, [angle as f32, 0., 0.])
            }
            "BumpOffset" if !self.spatial => {
                let uv =
                    if connected("Coordinate").map_err(|e| format!("Bump coordinate pin: {e}"))? {
                        input(self, "Coordinate")
                    } else {
                        self.texture_coordinates(&tags)
                    }
                    .map_err(|e| format!("Bump coordinates: {e}"))?;
                let height = input(self, "Height").map_err(|e| format!("Bump height: {e}"))?;
                let height = self
                    .push(3, [height as f32, 0., 0.])
                    .map_err(|e| format!("Height channel: {e}"))?;
                let ratio =
                    if connected("HeightRatioInput").map_err(|e| format!("Ratio pin: {e}"))? {
                        let value = input(self, "HeightRatioInput")
                            .map_err(|e| format!("Height ratio: {e}"))?;
                        self.push(3, [value as f32, 0., 0.])
                    } else {
                        let value =
                            scalar("HeightRatio", 0.05).map_err(|e| format!("Bump scale: {e}"))?;
                        self.push(0, [value; 3])
                    }
                    .map_err(|e| format!("Bump ratio: {e}"))?;
                let reference =
                    scalar("ReferencePlane", 0.5).map_err(|e| format!("Reference plane: {e}"))?;
                let plane = self
                    .push(0, [reference; 3])
                    .map_err(|e| format!("Plane constant: {e}"))?;
                let delta = self
                    .push(5, [height as f32, plane as f32, 0.])
                    .map_err(|e| format!("Relative height: {e}"))?;
                let amount = self
                    .push(6, [ratio as f32, delta as f32, 0.])
                    .map_err(|e| format!("Scaled bump: {e}"))?;
                let eye = self
                    .push(41, [0.; 3])
                    .map_err(|e| format!("Camera vector: {e}"))?;
                let tangent = self
                    .push(48, [eye as f32, 0., 0.])
                    .map_err(|e| format!("Tangent view: {e}"))?;
                let xy = self
                    .push(3, [tangent as f32, 0., 1.])
                    .map_err(|e| format!("Projected view: {e}"))?;
                let offset = self
                    .push(6, [xy as f32, amount as f32, 0.])
                    .map_err(|e| format!("UV offset: {e}"))?;
                self.push(4, [uv as f32, offset as f32, 0.])
            }
            "Panner" => {
                let time = if connected("Time").map_err(|e| format!("Panner clock: {e}"))? {
                    input(self, "Time")
                } else {
                    self.push(29, [0.; 3])
                }
                .map_err(|e| format!("Panner time: {e}"))?;
                let speed = if connected("Speed").map_err(|e| format!("Speed input: {e}"))? {
                    input(self, "Speed")
                } else {
                    let x = scalar("SpeedX", 0.).map_err(|e| format!("Panner X: {e}"))?;
                    let y = scalar("SpeedY", 0.).map_err(|e| format!("Panner Y: {e}"))?;
                    self.push(0, [x, y, 0.])
                }
                .map_err(|e| format!("Panner speed: {e}"))?;
                let uv =
                    if connected("Coordinate").map_err(|e| format!("Coordinate input: {e}"))? {
                        input(self, "Coordinate")
                    } else {
                        self.texture_coordinates(&tags)
                    }
                    .map_err(|e| format!("Panner UV: {e}"))?;
                let mut offset = self
                    .push(6, [time as f32, speed as f32, 0.])
                    .map_err(|e| format!("Panner offset: {e}"))?;
                if flag("bFractionalPart") {
                    offset = self
                        .push(23, [offset as f32, 0., 0.])
                        .map_err(|e| format!("Panner fractional offset: {e}"))?;
                }
                self.push(4, [uv as f32, offset as f32, 0.])
            }
            "ConstantBiasScale" => {
                let value = input(self, "Input").map_err(|e| format!("Bias input: {e}"))?;
                let bias = scalar("Bias", 1.).map_err(|e| format!("Bias: {e}"))?;
                let scale = scalar("Scale", 0.5).map_err(|e| format!("Scale: {e}"))?;
                let bias = self
                    .push(0, [bias; 3])
                    .map_err(|e| format!("Bias literal: {e}"))?;
                let scale = self
                    .push(0, [scale; 3])
                    .map_err(|e| format!("Scale literal: {e}"))?;
                let sum = self
                    .push(4, [value as f32, bias as f32, 0.])
                    .map_err(|e| format!("Biased value: {e}"))?;
                self.push(6, [sum as f32, scale as f32, 0.])
            }
            "Desaturation" => {
                let rgb = input(self, "Input").map_err(|e| format!("Luminance input: {e}"))?;
                let factors = if let Some(tag) = tags.iter().find(|t| t.name == "LuminanceFactors")
                {
                    let [r, g, b, _] = Value::components(tag.data)
                        .map_err(|e| format!("Luminance factors: {e}"))?;
                    [r, g, b]
                } else if p.summary.ue5 == 0 {
                    [0.3, 0.59, 0.11]
                } else {
                    [0.2126, 0.7152, 0.0722]
                };
                let weights = self
                    .push(0, factors)
                    .map_err(|e| format!("Luminance literal: {e}"))?;
                let grey = self
                    .push(28, [rgb as f32, weights as f32, 0.])
                    .map_err(|e| format!("Grey: {e}"))?;
                if !connected("Fraction").map_err(|e| format!("Desaturation amount: {e}"))? {
                    return Ok(grey);
                }
                let fraction =
                    input(self, "Fraction").map_err(|e| format!("Luminance mix: {e}"))?;
                self.push(10, [rgb as f32, grey as f32, fraction as f32])
            }
            "Constant" => {
                self.last_width = 1;
                self.push(
                    0,
                    [scalar("R", 0.).map_err(|e| format!("Constant failed: {e}"))?; 3],
                )
            }
            "TextureCoordinate" => {
                let index = if let Some(channel) = tags.iter().find(|t| t.name == "CoordinateIndex")
                {
                    FArchive::new(channel.data)
                        .i32("coordinate index")
                        .map_err(|e| format!("Read texture coordinate channel: {e}"))?
                } else {
                    0
                };
                if !(0..8).contains(&index) {
                    return Err(format!("Invalid UV index {index}"));
                }
                if flag("UnMirrorU") || flag("UnMirrorV") {
                    return Err("Mirrored texture coordinates require the tangent basis".into());
                }
                let u = scalar("UTiling", 1.).map_err(|e| format!("Read U tiling: {e}"))?;
                let v = scalar("VTiling", 1.).map_err(|e| format!("Read V tiling: {e}"))?;
                self.last_width = 2;
                self.push(12, [u, v, index as f32])
            }
            "Length" | "Sign" => {
                let a = input(self, "Input").map_err(|e| format!("{kind} vector: {e}"))?;
                if kind == "Length" {
                    self.last_width = 1;
                }
                let op = match (self.spatial, kind) {
                    (true, "Length") => 15,
                    (true, _) => 16,
                    (false, "Length") => 62,
                    (false, _) => 61,
                };
                self.push(op, [a as f32, 0., 0.])
            }
            "ObjectRadius" if self.spatial || !self.sprite_pixel => self.push(53, [0.; 3]),
            "ObjectPositionWS" | "ActorPositionWS" if !self.spatial && !self.sprite_pixel => {
                self.push(52, [0.; 3])
            }
            "ObjectPositionWS" | "ActorPositionWS" if self.spatial => self.push(17, [0.; 3]),
            "IsFirstPerson" if self.spatial => self.push(18, [0.; 3]),
            "WorldPosition" => self.emit_world_position(p, &tags, output),
            "SphereMask" => {
                let a = input(self, "A").map_err(|e| format!("Sphere center: {e}"))?;
                let b = input(self, "B").map_err(|e| format!("Sphere position: {e}"))?;
                let mut optional = |key: &str, constant: &str, default: f32, factor: f32| {
                    if connected(key).map_err(|e| format!("Check sphere {key}: {e}"))? {
                        input(self, key).map_err(|e| format!("Sphere input {key}: {e}"))
                    } else {
                        let value = scalar(constant, default)
                            .map_err(|e| format!("Sphere constant {key}: {e}"))?;
                        self.push(0, [value * factor; 3])
                            .map_err(|e| format!("Sphere {key}: {e}"))
                    }
                };
                let radius = optional("Radius", "AttenuationRadius", 256., 1.)
                    .map_err(|e| format!("Radius: {e}"))?;
                let hardness = optional("Hardness", "HardnessPercent", 100., 0.01)
                    .map_err(|e| format!("Hardness: {e}"))?;
                let difference = self
                    .push(5, [a as f32, b as f32, 0.])
                    .map_err(|e| format!("Sphere offset: {e}"))?;
                self.push(34, [difference as f32, radius as f32, hardness as f32])
            }
            "PerInstanceCustomData" | "PerInstanceCustomData3Vector" => {
                let vector = kind.ends_with("3Vector");
                let index = if let Some(tag) = tags.iter().find(|t| t.name == "DataIndex") {
                    FArchive::new(tag.data)
                        .count("DataIndex")
                        .map_err(|e| format!("Instance index: {e}"))?
                } else {
                    0
                };
                let width = if vector { 3 } else { 1 };
                if let Some(row) = self.custom.get(index..index + width) {
                    let value = if vector {
                        [row[0], row[1], row[2]]
                    } else {
                        [row[0]; 3]
                    };
                    return self
                        .push(0, value)
                        .map_err(|e| format!("Instance data {index}: {e}"));
                }
                if connected("DefaultValue").map_err(|e| format!("Instance default: {e}"))? {
                    return input(self, "DefaultValue")
                        .map_err(|e| format!("Instance fallback: {e}"));
                }
                let value = if vector {
                    if let Some(tag) = tags.iter().find(|t| t.name == "ConstDefaultValue") {
                        let [r, g, b, _] = Value::components(tag.data)
                            .map_err(|e| format!("Instance color: {e}"))?;
                        [r, g, b]
                    } else {
                        [0.; 3]
                    }
                } else {
                    [scalar("ConstDefaultValue", 0.)
                        .map_err(|e| format!("Instance scalar: {e}"))?; 3]
                };
                self.push(0, value)
            }
            "VertexInterpolator" => {
                let reg = input(self, "Input").map_err(|e| format!("Vertex interpolator: {e}"))?;
                if self.program.instructions[reg][0] != 0. {
                    return Err("Vertex interpolator requires varying data".into());
                }
                Ok(reg)
            }
            "Ceil" | "Floor" | "Frac" | "Round" | "Truncate" => {
                let value = input(self, "Input").map_err(|e| format!("{kind} argument: {e}"))?;
                let op = match kind {
                    "Ceil" => 21,
                    "Floor" => 22,
                    "Frac" => 23,
                    "Round" => 24,
                    _ => 25,
                };
                self.push(op, [value as f32, 0., 0.])
            }
            "Rotator" => {
                let speed = scalar("Speed", 0.25).map_err(|e| format!("Rotation speed: {e}"))?;
                let time = if connected("Time").map_err(|e| format!("Rotation clock: {e}"))? {
                    input(self, "Time")
                } else {
                    self.push(29, [0.; 3])
                }
                .map_err(|e| format!("Rotation time: {e}"))?;
                let rate = self
                    .push(0, [speed; 3])
                    .map_err(|e| format!("Rotation speed literal: {e}"))?;
                let angle = self
                    .push(6, [time as f32, rate as f32, 0.])
                    .map_err(|e| format!("Rotation angle: {e}"))?;
                let uv = if connected("Coordinate").map_err(|e| format!("Rotation UV: {e}"))? {
                    input(self, "Coordinate")
                } else {
                    self.texture_coordinates(&tags)
                }
                .map_err(|e| format!("Rotation coordinates: {e}"))?;
                let x = scalar("CenterX", 0.5).map_err(|e| format!("Rotation center X: {e}"))?;
                let y = scalar("CenterY", 0.5).map_err(|e| format!("Rotation center Y: {e}"))?;
                self.rotate_uv(uv, [x, y], angle)
                    .map_err(|e| format!("Rotate texture: {e}"))
            }
            "SquareRoot" => {
                let value = input(self, "Input").map_err(|e| format!("Square root input: {e}"))?;
                self.push(50, [value as f32, 0., 0.])
            }
            "Fmod" => {
                let a = input(self, "A").map_err(|e| format!("Fmod A: {e}"))?;
                let b = input(self, "B").map_err(|e| format!("Fmod B: {e}"))?;
                self.push(54, [a as f32, b as f32, 0.])
            }
            "If" => self.emit_if(scope, &tags, depth),
            "DepthFade" if !self.sprite_pixel && !self.spatial => {
                let mut operand = |key: &str, field: &str, default: f32| {
                    if connected(key).map_err(|e| format!("Depth fade connection {key}: {e}"))? {
                        input(self, key).map_err(|e| format!("Depth fade {key}: {e}"))
                    } else {
                        let value = scalar(field, default)
                            .map_err(|e| format!("Depth fade {field}: {e}"))?;
                        self.push(0, [value; 3])
                            .map_err(|e| format!("Depth fade constant {field}: {e}"))
                    }
                };
                let alpha = operand("InOpacity", "OpacityDefault", 1.)
                    .map_err(|e| format!("Fade opacity: {e}"))?;
                let distance = operand("FadeDistance", "FadeDistanceDefault", 100.)
                    .map_err(|e| format!("Fade range: {e}"))?;
                self.push(49, [alpha as f32, distance as f32, 0.])
            }
            "PixelDepth" => self.push(13, [0.; 3]),
            "VertexNormalWS" => self.push(2, [0.; 3]),
            "GetMaterialAttributes" | "BreakMaterialAttributes" => self
                .attribute_value(scope, &tags, kind, output, depth)
                .map_err(|e| format!("Read material field: {e}")),
            "Normalize" => {
                let value = input(self, "VectorInput").map_err(|e| format!("Normalize: {e}"))?;
                self.push(32, [value as f32, 0., 0.])
            }
            "DotProduct" => {
                let a = input(self, "A").map_err(|e| format!("Dot A: {e}"))?;
                let b = input(self, "B").map_err(|e| format!("Dot B: {e}"))?;
                self.last_width = 1;
                self.push(28, [a as f32, b as f32, 0.])
            }
            "QualitySwitch" => {
                if let Some(pin) = tags
                    .iter()
                    .find(|tag| tag.name == "Inputs" && tag.index == 1)
                {
                    let link = Pin::from_package(p, pin.data, None)
                        .map_err(|e| format!("High quality input: {e}"))?;
                    if link.expression != 0 {
                        return self
                            .emit(scope, link, depth)
                            .map_err(|e| format!("High quality branch: {e}"));
                    }
                }
                input(self, "Default").map_err(|e| format!("Quality branch: {e}"))
            }
            "Power" => {
                let base = input(self, "Base").map_err(|e| format!("Power base: {e}"))?;
                let exp = if connected("Exponent").map_err(|e| format!("Power input: {e}"))? {
                    input(self, "Exponent").map_err(|e| format!("Power exponent: {e}"))?
                } else {
                    let value =
                        scalar("ConstExponent", 2.).map_err(|e| format!("Power literal: {e}"))?;
                    self.push(0, [value; 3])
                        .map_err(|e| format!("Power exponent literal: {e}"))?
                };
                self.push(33, [base as f32, exp as f32, 0.])
            }
            "AppendVector" => {
                if pin.mask == [1, 0, 0, 0, 1] {
                    let b = Self::pin(p, &tags, "B").map_err(|e| format!("Append alpha B: {e}"))?;
                    if Self::is_pair(scope, &tags, "B").unwrap_or(false) {
                        let reg = self
                            .emit(scope, b, depth)
                            .map_err(|e| format!("Append alpha pair: {e}"))?;
                        return self.push(3, [reg as f32, 1., 1.]);
                    }
                    let target = self.alpha_pin(scope, b.clone())?.unwrap_or(b);
                    return self
                        .emit(scope, target, depth)
                        .map_err(|e| format!("Append alpha: {e}"));
                }
                let x = input(self, "A").map_err(|e| format!("Append first component: {e}"))?;
                let wa = self.last_width;
                let y = input(self, "B").map_err(|e| format!("Append second component: {e}"))?;
                let wb = self.last_width;
                let total = (wa + wb).clamp(1, 4);
                if total == 4 && matches!((wa, wb), (3, 1) | (2, 2) | (1, 3)) {
                    let mode = match (wa, wb) {
                        (3, 1) => 0.,
                        (2, 2) => 1.,
                        _ => 2.,
                    };
                    self.last_width = 4;
                    return self.push(71, [x as f32, y as f32, mode]);
                }
                self.last_width = total;
                if wa == 2
                    || Self::is_pair(scope, &tags, "A").map_err(|e| format!("Append width: {e}"))?
                {
                    let xy = self
                        .push(0, [1., 1., 0.])
                        .map_err(|e| format!("XY mask: {e}"))?;
                    let z = self
                        .push(0, [0., 0., 1.])
                        .map_err(|e| format!("Z mask: {e}"))?;
                    let a = self
                        .push(6, [x as f32, xy as f32, 0.])
                        .map_err(|e| format!("XY: {e}"))?;
                    let b = self
                        .push(6, [y as f32, z as f32, 0.])
                        .map_err(|e| format!("Z: {e}"))?;
                    return self
                        .push(4, [a as f32, b as f32, 0.])
                        .map_err(|e| format!("Append XYZ: {e}"));
                }
                let left = self
                    .push(3, [x as f32, 0., 0.])
                    .map_err(|e| format!("First scalar: {e}"))?;
                let right = self
                    .push(3, [y as f32, 0., 0.])
                    .map_err(|e| format!("Second scalar: {e}"))?;
                let axis = self
                    .push(0, [1., 0., 0.])
                    .map_err(|e| format!("U basis: {e}"))?;
                let a = self
                    .push(6, [left as f32, axis as f32, 0.])
                    .map_err(|e| format!("U component: {e}"))?;
                let axis = self
                    .push(0, [0., 1., 0.])
                    .map_err(|e| format!("V basis: {e}"))?;
                let b = self
                    .push(6, [right as f32, axis as f32, 0.])
                    .map_err(|e| format!("V component: {e}"))?;
                self.push(4, [a as f32, b as f32, 0.])
            }
            "ComponentMask" | "StaticComponentMaskParameter" => {
                let mask = if kind == "StaticComponentMaskParameter" {
                    let defaults = ["DefaultR", "DefaultG", "DefaultB", "DefaultA"].map(flag);
                    tags.iter()
                        .find(|t| t.name == "ParameterName")
                        .map(|tag| p.names.resolve(&mut FArchive::new(tag.data)))
                        .transpose()
                        .map_err(|e| format!("Read component mask name: {e}"))?
                        .and_then(|name| UMaterialInstance::component_mask(self.instances, &name))
                        .unwrap_or(defaults)
                } else {
                    ["R", "G", "B", "A"].map(flag)
                };
                let reg = self
                    .component_mask(scope, &tags, mask, depth)
                    .map_err(|e| format!("Compile {kind}: {e}"))?;
                self.last_width = mask.into_iter().filter(|b| *b).count().clamp(1, 4) as u8;
                Ok(reg)
            }
            "Add" | "Subtract" | "Multiply" | "Divide" => {
                let mut operands = [0.; 3];
                let mut width = 1u8;
                for (i, key) in ["A", "B"].into_iter().enumerate() {
                    operands[i] = if connected(key).map_err(|e| format!("Check operand: {e}"))? {
                        input(self, key).map_err(|e| format!("Arithmetic operand failed: {e}"))?
                    } else {
                        let defaults = match kind {
                            "Subtract" => [1., 1.],
                            "Divide" => [1., 2.],
                            _ => [0., 1.],
                        };
                        let value = scalar(&format!("Const{key}"), defaults[i])
                            .map_err(|e| format!("Arithmetic constant failed: {e}"))?;
                        self.push(0, [value; 3])
                            .map_err(|e| format!("Literal failed: {e}"))?
                    } as f32;
                    width = width.max(if connected(key).unwrap_or(false) {
                        self.last_width
                    } else {
                        1
                    });
                }
                self.last_width = width;
                self.push(
                    match kind {
                        "Add" => 4,
                        "Subtract" => 5,
                        "Multiply" => 6,
                        _ => 7,
                    },
                    operands,
                )
            }
            "OneMinus" => {
                let one = self
                    .push(0, [1.; 3])
                    .map_err(|e| format!("OneMinus literal: {e}"))?;
                let value = input(self, "Input").map_err(|e| format!("OneMinus operand: {e}"))?;
                self.push(5, [one as f32, value as f32, 0.])
            }
            "Abs" | "Saturate" => {
                let a =
                    input(self, "Input").map_err(|e| format!("Unary expression failed: {e}"))?;
                self.push(if kind == "Abs" { 8 } else { 9 }, [a as f32, 0., 0.])
            }
            "Clamp" | "Fresnel" => {
                let fresnel = kind == "Fresnel";
                let (keys, fields, defaults) = if fresnel {
                    (
                        ["Normal", "ExponentIn", "BaseReflectFractionIn"],
                        ["", "Exponent", "BaseReflectFraction"],
                        [0., 5., 0.04],
                    )
                } else {
                    let clamp_mode = tags
                        .iter()
                        .find(|t| t.name == "ClampMode")
                        .map(|t| p.names.resolve(&mut FArchive::new(t.data)))
                        .transpose()
                        .map_err(|e| format!("Clamp mode: {e}"))?;
                    if let Some(op) = match clamp_mode.as_deref() {
                        Some("CMODE_ClampMin") => Some((57u8, "Min", "MinDefault", 0.)),
                        Some("CMODE_ClampMax") => Some((56u8, "Max", "MaxDefault", 1.)),
                        None | Some("CMODE_Clamp") => None,
                        Some(other) => return Err(format!("Unsupported clamp mode {other}")),
                    } {
                        let x = input(self, "Input").map_err(|e| format!("Compile Input: {e}"))?;
                        let wx = self.last_width;
                        let mut wb = 1u8;
                        let bound =
                            if connected(op.1).map_err(|e| format!("Clamp input {}: {e}", op.1))? {
                                let out = input(self, op.1)
                                    .map_err(|e| format!("Compile {}: {e}", op.1))?;
                                wb = self.last_width;
                                out
                            } else {
                                let val = scalar(op.2, op.3)
                                    .map_err(|e| format!("Clamp {}: {e}", op.2))?;
                                self.push(0, [val; 3])
                                    .map_err(|e| format!("Constant {}: {e}", op.1))?
                            };
                        self.last_width = wx.max(wb);
                        return self.push(op.0, [x as f32, bound as f32, 0.]);
                    }
                    (
                        ["Input", "Min", "Max"],
                        ["", "MinDefault", "MaxDefault"],
                        [0., 0., 1.],
                    )
                };
                let mut args = [0.; 3];
                let mut width = 1u8;
                for (slot, key) in keys.into_iter().enumerate() {
                    let arg = if connected(key).map_err(|e| format!("{kind} input {key}: {e}"))? {
                        let out = input(self, key).map_err(|e| format!("Compile {key}: {e}"))?;
                        width = width.max(self.last_width);
                        out
                    } else if slot == 0 {
                        if !fresnel {
                            return Err("Missing clamp value".into());
                        }
                        self.push(2, [0.; 3])
                            .map_err(|e| format!("Pixel normal: {e}"))?
                    } else {
                        let value = scalar(fields[slot], defaults[slot])
                            .map_err(|e| format!("{kind} default: {e}"))?;
                        self.push(0, [value; 3])
                            .map_err(|e| format!("Constant {key}: {e}"))?
                    };
                    args[slot] = arg as f32;
                }
                self.last_width = if fresnel { 1 } else { width };
                self.push(if fresnel { 26 } else { 27 }, args)
            }
            "Min" | "Max" | "CrossProduct" => {
                let mut wa = 1u8;
                let a = if connected("A").map_err(|e| format!("{kind}.A check: {e}"))? {
                    let out = input(self, "A").map_err(|e| format!("{kind}.A: {e}"))?;
                    wa = self.last_width;
                    out
                } else if kind != "CrossProduct" {
                    let v = scalar("ConstA", 0.)?;
                    self.push(0, [v; 3])?
                } else {
                    return Err("Missing CrossProduct.A".into());
                };
                let mut wb = 1u8;
                let b = if connected("B").map_err(|e| format!("{kind}.B check: {e}"))? {
                    let out = input(self, "B").map_err(|e| format!("{kind}.B: {e}"))?;
                    wb = self.last_width;
                    out
                } else if kind != "CrossProduct" {
                    let v = scalar("ConstB", 1.)?;
                    self.push(0, [v; 3])?
                } else {
                    return Err("Missing CrossProduct.B".into());
                };
                let op = match kind {
                    "Min" => 56,
                    "Max" => 57,
                    _ => 58,
                };
                self.last_width = if kind == "CrossProduct" {
                    3
                } else {
                    wa.max(wb)
                };
                self.push(op, [a as f32, b as f32, 0.])
            }
            "LinearInterpolate" => {
                let mut operands = [0.; 3];
                let mut width = 1u8;
                for (i, key) in ["A", "B", "Alpha"].into_iter().enumerate() {
                    operands[i] = if connected(key).map_err(|e| format!("Check operand: {e}"))? {
                        let r =
                            input(self, key).map_err(|e| format!("Interpolation failed: {e}"))?;
                        if i < 2 {
                            width = width.max(self.last_width);
                        }
                        r
                    } else {
                        let n = scalar(&format!("Const{key}"), [0., 1., 0.5][i])
                            .map_err(|e| format!("Interpolation default failed: {e}"))?;
                        self.push(0, [n; 3])
                            .map_err(|e| format!("Interpolation literal failed: {e}"))?
                    } as f32;
                }
                self.last_width = width;
                self.push(10, operands)
            }
            "CameraPositionWS" => self.push(47, [0.; 3]),
            "ParticlePositionWS" if self.sprite_pixel => self.push(40, [0.; 3]),
            "CameraVectorWS" if !self.spatial => self.push(41, [0.; 3]),
            "DecalColor" if output <= 5 => {
                let channel = if output == 5 { 0 } else { output };
                self.last_width = if channel == 0 { 4 } else { 1 };
                self.push(72, [channel as f32, 0., 0.])
            }
            "DecalLifetimeOpacity" if output == 0 => {
                self.last_width = 1;
                self.push(73, [0.; 3])
            }
            "DecalDerivative" if output <= 1 => {
                self.last_width = 2;
                self.push(74, [output as f32, 0., 0.])
            }
            "DecalMipmapLevel" if output == 0 => {
                let size =
                    if connected("TextureSize").map_err(|e| format!("Decal mip size link: {e}"))? {
                        input(self, "TextureSize").map_err(|e| format!("Decal mip size: {e}"))?
                    } else {
                        let w = scalar("ConstWidth", 256.)
                            .map_err(|e| format!("Decal mip width: {e}"))?;
                        let h = scalar("ConstHeight", 256.)
                            .map_err(|e| format!("Decal mip height: {e}"))?;
                        self.push(0, [w, h, 0.])
                            .map_err(|e| format!("Decal mip default: {e}"))?
                    };
                self.last_width = 1;
                self.push(75, [size as f32, 0., 0.])
            }
            "PixelNormalWS" if !self.spatial => {
                if let Some(index) = self.program.normal_output {
                    self.push(42, [index as f32, 0., 0.])
                } else {
                    self.push(46, [0.; 3])
                }
            }
            "ReflectionVectorWS" if !self.spatial => {
                let normal = if connected("CustomWorldNormal")
                    .map_err(|e| format!("Reflection normal link: {e}"))?
                {
                    input(self, "CustomWorldNormal").map_err(|e| format!("Custom normal: {e}"))?
                } else if self.sprite_pixel
                    && let Some(index) = self.program.normal_output
                {
                    self.push(42, [index as f32, 0., 0.])
                        .map_err(|e| format!("Shading normal: {e}"))?
                } else {
                    self.push(if self.sprite_pixel { 46 } else { 2 }, [0.; 3])
                        .map_err(|e| format!("Face normal: {e}"))?
                };
                self.push(43, [normal as f32, 0., 0.])
            }
            "Distance" => {
                let a = input(self, "A").map_err(|e| format!("Distance A: {e}"))?;
                let b = input(self, "B").map_err(|e| format!("Distance B: {e}"))?;
                self.last_width = 1;
                self.push(45, [a as f32, b as f32, 0.])
            }
            "DeriveNormalZ" => {
                let xy = input(self, "InXY").map_err(|e| format!("DeriveNormalZ.InXY: {e}"))?;
                let mask_xy = self.push(0, [1., 1., 0.])?;
                let masked = self.push(6, [xy as f32, mask_xy as f32, 0.])?;
                let len_sq = self.push(28, [masked as f32, masked as f32, 0.])?;
                let one = self.push(0, [1.; 3])?;
                let one_minus = self.push(5, [one as f32, len_sq as f32, 0.])?;
                let clamped = self.push(9, [one_minus as f32, 0., 0.])?;
                let z = self.push(50, [clamped as f32, 0., 0.])?;
                let bz = self.push(0, [0., 0., 1.])?;
                let vz = self.push(6, [z as f32, bz as f32, 0.])?;
                self.last_width = 3;
                self.push(4, [masked as f32, vz as f32, 0.])
            }
            "SkyLightEnvMapSample" if !self.spatial && !self.sprite_pixel => {
                let dir = if connected("Direction").map_err(|e| format!("Sky dir link: {e}"))? {
                    input(self, "Direction").map_err(|e| format!("Sky dir: {e}"))?
                } else {
                    self.push(0, [0., 0., 1.])
                        .map_err(|e| format!("Sky dir default: {e}"))?
                };
                let rough =
                    if connected("Roughness").map_err(|e| format!("Sky roughness link: {e}"))? {
                        input(self, "Roughness").map_err(|e| format!("Sky roughness: {e}"))?
                    } else {
                        self.push(0, [0.; 3])
                            .map_err(|e| format!("Sky roughness default: {e}"))?
                    };
                self.push(60, [dir as f32, rough as f32, 0.])
            }
            "Custom" => self.emit_custom(scope, pin.expression, &tags, pin.output, depth),
            "ScreenPosition" if output <= 1 => {
                self.program.view_size |= output == 0;
                self.last_width = 2;
                self.push(64, [output as f32, 0., 0.])
            }
            "ViewSize" | "SceneTexelSize" => {
                self.program.view_size = true;
                self.last_width = 2;
                let inv = kind == "SceneTexelSize";
                self.push(65, [f32::from(inv), 0., 0.])
            }
            "ViewProperty" if !self.sprite_pixel => self.emit_view_property(p, &tags, output),
            "SceneDepth" if !self.sprite_pixel && !self.spatial => {
                self.emit_scene_sample(scope, &tags, false, output, depth)
            }
            "SceneColor" if !self.sprite_pixel && !self.spatial => {
                self.emit_scene_sample(scope, &tags, true, output, depth)
            }
            "SceneTexture" if !self.sprite_pixel && !self.spatial => {
                self.emit_scene_texture(scope, &tags, output, depth)
            }
            "TransformPosition" if !self.sprite_pixel => {
                self.emit_transform_position(scope, &tags, depth)
            }
            "LocalPosition" if !self.sprite_pixel && !self.spatial => {
                let world = self.push(1, [0.; 3])?;
                self.last_width = 3;
                self.push(69, [world as f32, 1., 0.])
            }
            "ParticleColor" if self.sprite_pixel && output <= 4 => {
                self.push(37, [output as f32, 0., 0.])
            }
            "DynamicParameter" if self.sprite_pixel && output < 4 => {
                self.push(38, [output as f32, 0., 0.])
            }
            "ParticleColor" if self.particle && output <= 4 => self
                .particle_channel(output)
                .map_err(|e| format!("Particle color: {e}")),
            // Non-particle vertex factories initialize white particle tint and zero velocity.
            "ParticleColor" if !self.particle && output <= 4 => self.push(0, [1.; 3]),
            "ParticlePositionWS" if !self.particle => self.push(36, [0.; 3]),
            "ParticleSpeed" if !self.particle => self.push(0, [0.; 3]),
            "Transform" => {
                let source =
                    Self::vector_space(p, &tags, "TransformSourceType", "TRANSFORMSOURCE_Tangent")
                        .map_err(|e| format!("Vector source: {e}"))?;
                let target = Self::vector_space(p, &tags, "TransformType", "TRANSFORM_World")
                    .map_err(|e| format!("Vector target: {e}"))?;
                let vector = input(self, "Input").map_err(|e| format!("Transform input: {e}"))?;
                let scalar_tangent = self.last_width == 1;
                match (source.as_str(), target.as_str()) {
                    ("TRANSFORMSOURCE_Tangent", "TRANSFORM_Tangent")
                    | ("TRANSFORMSOURCE_Local", "TRANSFORM_Local")
                    | ("TRANSFORMSOURCE_World", "TRANSFORM_World")
                    | ("TRANSFORMSOURCE_View", "TRANSFORM_View")
                    | ("TRANSFORMSOURCE_Instance", "TRANSFORM_Instance") => Ok(vector),
                    ("TRANSFORMSOURCE_World", "TRANSFORM_Tangent") => {
                        self.last_width = 3;
                        self.push(48, [vector as f32, 0., 0.])
                    }
                    ("TRANSFORMSOURCE_Tangent", "TRANSFORM_World") if !self.spatial => {
                        self.last_width = 3;
                        self.push(83, [vector as f32, f32::from(scalar_tangent), 0.])
                    }
                    ("TRANSFORMSOURCE_View", "TRANSFORM_World") => {
                        self.last_width = 3;
                        self.push(35, [vector as f32, 0., 0.])
                    }
                    (
                        "TRANSFORMSOURCE_Local"
                        | "TRANSFORMSOURCE_Instance"
                        | "TRANSFORMSOURCE_ParticleWorld",
                        "TRANSFORM_World",
                    ) => {
                        self.last_width = 3;
                        self.push(59, [vector as f32, 0., 0.])
                    }
                    _ => Err(format!("Unsupported transform {source} to {target}")),
                }
            }
            "VertexColor" if output <= 4 && self.font.is_some() => {
                let (_, _, value) = self.font.as_ref().ok_or("Missing text tint")?;
                let [r, g, b, _] = *value;
                self.push(
                    0,
                    if output == 0 {
                        [r, g, b]
                    } else {
                        [value[output - 1]; 3]
                    },
                )
            }
            "VertexColor" if output <= 4 && !self.sprite_pixel => {
                self.push(51, [output as f32, 0., 0.])
            }
            "FontSampleParameter" | "FontSample" if output <= 4 => {
                let (name, _, _) = self.font.as_ref().ok_or("Missing font binding")?;
                let next = self.textures.len();
                let index = *self.textures.entry((*name).to_owned()).or_insert(next);
                let uv = self
                    .push(12, [1., 1., 0.])
                    .map_err(|e| format!("Font coordinates: {e}"))?;
                self.push(11, [uv as f32, output as f32, index as f32])
            }
            "TextureSample"
            | "TextureSampleParameter2D"
            | "SpriteTextureSampler"
            | "ParticleSubUV"
                if output <= 4 =>
            {
                if kind == "ParticleSubUV" {
                    if !self.sprite_uv {
                        return Err("SubUV sampling needs a sprite vertex factory".into());
                    }
                    let blend = tags
                        .iter()
                        .find(|f| f.name == "bBlend")
                        .is_none_or(|f| f.flags & 16 != 0);
                    if self
                        .sub_uv_blend
                        .replace(blend)
                        .is_some_and(|prior| prior != blend)
                    {
                        return Err("Mixed SubUV blend modes in one sprite output".into());
                    }
                }
                let (uv, normal, path, param_name) = self.emit_texture_uv_binding(
                    scope,
                    &tags,
                    kind == "TextureSampleParameter2D" || kind == "SpriteTextureSampler",
                    kind == "SpriteTextureSampler",
                    kind == "ParticleSubUV",
                    depth,
                )?;
                let next = self.textures.len();
                let id = *self.textures.entry(path).or_insert(next);
                if let Some(name) = param_name {
                    self.texture_params.entry(id).or_insert(name);
                }
                self.last_width = if output == 0 { 3 } else { 1 };
                self.push(
                    if normal { 14 } else { 11 },
                    [uv as f32, output as f32, id as f32],
                )
            }
            "AntialiasedTextureMask" => {
                let (uv, _, path, param_name) =
                    self.emit_texture_uv_binding(scope, &tags, true, false, false, depth)?;
                let threshold = scalar("Threshold", 0.5)?;
                let channel = Self::antialiased_mask_channel(scope, &tags)?;
                let next = self.textures.len();
                let id = *self.textures.entry(path).or_insert(next);
                if let Some(name) = param_name {
                    self.texture_params.entry(id).or_insert(name);
                }
                self.last_width = 1;
                self.push(76 + channel, [uv as f32, threshold, id as f32])
            }
            "CollectionParameter" if output <= 4 => {
                self.emit_collection_parameter(scope, &tags, output)
            }
            "RotateAboutAxis" => {
                let axis = input(self, "NormalizedRotationAxis")?;
                let angle = input(self, "RotationAngle")?;
                let pivot = input(self, "PivotPoint")?;
                let pos = input(self, "Position")?;
                let period = scalar("Period", 1.0)?.max(1e-6);
                let scale = self.push(0, [std::f32::consts::TAU / period; 3])?;
                let radians = self.push(6, [angle as f32, scale as f32, 0.])?;
                let axis_angle = self.push(71, [axis as f32, radians as f32, 0.])?;
                self.last_width = 3;
                self.push(80, [axis_angle as f32, pivot as f32, pos as f32])
            }
            "DDX" | "DDY" => {
                let value = input(self, "Value")?;
                let width = self.last_width;
                let reg = self.push(if kind == "DDX" { 81 } else { 82 }, [value as f32, 0., 0.])?;
                self.last_width = width;
                Ok(reg)
            }
            "LightVector" if !self.spatial => self.push(0, [0., 0., 1.]),
            "PreviousFrameSwitch" => input(self, "CurrentFrame"),
            "PerInstanceRandom" if output == 0 => {
                self.last_width = 1;
                self.push(0, [0.; 3])
            }
            "Step" => self.emit_step(scope, &tags, depth),
            "EyeAdaptation" if output == 0 => {
                self.last_width = 1;
                self.push(88, [0.; 3])
            }
            "EyeAdaptationInverse" if output == 0 => {
                self.emit_eye_adaptation_inverse(scope, &tags, depth)
            }
            "TwoSidedSign" if output == 0 && (self.spatial || self.sprite_pixel) => {
                self.last_width = 1;
                self.push(0, [1.; 3])
            }
            "TwoSidedSign" if output == 0 => {
                self.last_width = 1;
                if self.program.two_sided {
                    self.push(91, [0.; 3])
                } else {
                    self.push(0, [1.; 3])
                }
            }
            "Noise" if output == 0 && !self.spatial && !self.sprite_pixel => {
                self.emit_noise(scope, &tags, depth)
            }
            "LandscapeLayerBlend" if output == 0 => self
                .blend_landscape_value(scope, &tags, depth)
                .map_err(|e| format!("LandscapeLayerBlend: {e}")),
            "LandscapeLayerCoords" if output == 0 => self.emit_landscape_layer_coords(p, &tags),
            "LandscapeLayerSample" if output == 0 => {
                self.last_width = 1;
                let w = scalar("PreviewWeight", 0.)?;
                self.push(0, [w; 3])
            }
            "LandscapeLayerWeight" if output == 0 => self
                .emit_landscape_layer_weight(scope, &tags, depth)
                .map_err(|e| format!("LandscapeLayerWeight: {e}")),
            "LandscapeVisibilityMask" if output == 0 => {
                self.last_width = 1;
                self.push(0, [1.; 3])
            }
            "LandscapeGrassOutput" => self.emit_landscape_grass_output(scope, &tags, output, depth),
            "TextureProperty" => self.emit_texture_property(scope, &tags, depth),
            _ => Err(format!("Unsupported material expression {kind}")),
        }
    }

    /// Resolve a MaterialParameterCollection scalar or vector parameter constant into registers.
    fn emit_collection_parameter(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        output: usize,
    ) -> Result<Register, String> {
        let path = Self::import(scope.package, tags, "Collection")
            .map_err(|e| format!("Collection reference: {e}"))?;
        if !self.collections.contains_key(path) {
            let (bytes, pkg) = self.load_function(path)?;
            let mpc =
                render_assets::material_parameter_collection::UMaterialParameterCollection::read(
                    &bytes, &pkg,
                )?;
            self.collections.insert(path.to_owned(), mpc);
        }
        let id = Self::guid(tags, "ParameterId").unwrap_or([0; 4]);
        let name = tags
            .iter()
            .find(|t| t.name == "ParameterName")
            .map(|t| scope.package.names.resolve(&mut FArchive::new(t.data)))
            .transpose()
            .map_err(|e| format!("CollectionParameter name: {e}"))?
            .unwrap_or_default();
        match self.collections[path].value(id, &name)? {
            Value::Scalar(v) => {
                self.last_width = 1;
                self.push(0, [v; 3])
            }
            Value::Vector([r, g, b, a]) => {
                if output == 0 {
                    let rgb = self.push(0, [r, g, b])?;
                    let alpha = self.push(0, [a; 3])?;
                    self.last_width = 4;
                    self.push(71, [rgb as f32, alpha as f32, 0.])
                } else {
                    self.last_width = 1;
                    self.push(0, [[r, g, b, a][output - 1]; 3])
                }
            }
            _ => Err(format!("Invalid collection value for {name}")),
        }
    }

    /// Resolve texture extent or texel size from a bound TextureObject pin.
    fn emit_texture_property(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let pin = Self::pin(scope.package, tags, "TextureObject")
            .map_err(|e| format!("TextureProperty.TextureObject: {e}"))?;
        let obj = self
            .texture_object(scope, &pin, depth)?
            .ok_or("TextureProperty requires a TextureObject input")?;
        let bytes = self.load(&obj.path)?;
        let [w, h] = UTexture2D::source_extent(&bytes)?;
        let texel_size = match tags.iter().find(|t| t.name == "Property") {
            Some(t) if t.data.len() == 1 => t.data[0] == 1,
            Some(t) => scope
                .package
                .names
                .resolve(&mut FArchive::new(t.data))
                .map(|n| n.rsplit("::").next() == Some("TMTM_TexelSize"))
                .unwrap_or(false),
            None => false,
        };
        let (x, y) = if texel_size {
            (1.0 / w.max(1) as f32, 1.0 / h.max(1) as f32)
        } else {
            (w as f32, h as f32)
        };
        self.last_width = 2;
        self.push(0, [x, y, 0.])
    }

    /// Detect bUseMaterialAttributes on either EditorOnlyData or the owning UMaterial export.
    fn uses_material_attributes(
        bytes: &[u8],
        package: &FPackage,
        fields: &[Tag<'_>],
    ) -> Result<bool, String> {
        if fields
            .iter()
            .any(|t| t.name == "bUseMaterialAttributes" && t.flags & 16 != 0)
        {
            return Ok(true);
        }
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material export")?;
        let props =
            Tag::read(bytes, package, asset).map_err(|e| format!("Read attribute flag: {e}"))?;
        Ok(props
            .iter()
            .any(|t| t.name == "bUseMaterialAttributes" && t.flags & 16 != 0))
    }

    /// Lower WorldPosition across all coordinate offsets and XYZ/XY/Z output pins.
    fn emit_world_position(
        &mut self,
        p: &FPackage,
        tags: &[Tag<'_>],
        output: usize,
    ) -> Result<Register, String> {
        if output > 2 {
            return Err(format!("Unsupported WorldPosition output {output}"));
        }
        let camera_relative = match tags.iter().find(|f| f.name == "WorldPositionShaderOffset") {
            Some(tag) if tag.data.len() == 1 => matches!(tag.data[0], 2 | 3),
            Some(tag) => {
                let name = p
                    .names
                    .resolve(&mut FArchive::new(tag.data))
                    .map_err(|e| format!("Position coordinates: {e}"))?;
                match name.rsplit("::").next() {
                    Some("WPT_Default" | "WPT_ExcludeAllShaderOffsets") => false,
                    Some("WPT_CameraRelative" | "WPT_CameraRelativeNoOffsets") => true,
                    Some(other) => return Err(format!("Unsupported coordinates {other}")),
                    None => false,
                }
            }
            None => false,
        };
        let base = if self.spatial {
            self.push(if camera_relative { 19 } else { 1 }, [0.; 3])?
        } else {
            let world = self.push(1, [0.; 3])?;
            if camera_relative {
                let origin = self.push(47, [0.; 3])?;
                self.push(5, [world as f32, origin as f32, 0.])?
            } else {
                world
            }
        };
        match output {
            0 => {
                self.last_width = 3;
                Ok(base)
            }
            1 => {
                self.last_width = 2;
                let xy = self.push(0, [1., 1., 0.])?;
                self.push(6, [base as f32, xy as f32, 0.])
            }
            _ => {
                self.last_width = 1;
                self.push(3, [base as f32, 2., 2.])
            }
        }
    }

    /// Compile MaterialExpressionStep matching HLSL step(Y, X) edge semantics.
    fn emit_step(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let mut operand =
            |pin_key: &str, const_key: &str, default: f32| -> Result<(Register, u8), String> {
                let linked = tags
                    .iter()
                    .find(|t| t.name == pin_key)
                    .map(|t| Pin::from_package(p, t.data, None))
                    .transpose()
                    .map_err(|e| format!("Step.{pin_key}: {e}"))?
                    .filter(|pin| pin.expression != 0);
                if let Some(pin) = linked {
                    let r = self
                        .emit(scope, pin, depth)
                        .map_err(|e| format!("Step.{pin_key}: {e}"))?;
                    Ok((r, self.last_width))
                } else {
                    let val = tags
                        .iter()
                        .find(|t| t.name == const_key)
                        .map(|t| Value::components::<1>(t.data))
                        .transpose()
                        .map_err(|e| format!("Step.{const_key}: {e}"))?
                        .map_or(default, |v| v[0]);
                    Ok((self.push(0, [val; 3])?, 1))
                }
            };
        let (y, wy) = operand("Y", "ConstY", 0.)?;
        let (x, wx) = operand("X", "ConstX", 1.)?;
        self.last_width = wy.max(wx);
        self.push(87, [y as f32, x as f32, 0.])
    }

    /// Compile MaterialExpressionEyeAdaptationInverse blending LightValue by Alpha exposure.
    fn emit_eye_adaptation_inverse(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let mut width = 1u8;
        let light = if let Some(tag) = tags.iter().find(|t| t.name == "LightValue") {
            let pin = Pin::from_package(p, tag.data, None)?;
            if pin.expression != 0 {
                let r = self.emit(scope, pin, depth)?;
                width = self.last_width;
                r
            } else {
                self.push(0, [1.; 3])?
            }
        } else {
            self.push(0, [1.; 3])?
        };
        let alpha = if let Some(tag) = tags.iter().find(|t| t.name == "Alpha") {
            let pin = Pin::from_package(p, tag.data, None)?;
            if pin.expression != 0 {
                self.emit(scope, pin, depth)?
            } else {
                self.push(0, [1.; 3])?
            }
        } else {
            self.push(0, [1.; 3])?
        };
        self.last_width = width;
        self.push(90, [light as f32, alpha as f32, 0.])
    }

    /// Compile MaterialExpressionNoise into the program noise table and runtime opcode.
    fn emit_noise(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let (expr, camera_relative) = noise::parse_noise(p, tags)?;
        let pos_pin = tags
            .iter()
            .find(|t| t.name == "Position")
            .map(|t| Pin::from_package(p, t.data, None))
            .transpose()
            .map_err(|e| format!("Noise.Position: {e}"))?
            .filter(|pin| pin.expression != 0);
        let pos = if let Some(pin) = pos_pin {
            let mut reg = self.emit(scope, pin, depth)?;
            if camera_relative {
                let origin = self.push(47, [0.; 3])?;
                reg = self.push(4, [reg as f32, origin as f32, 0.])?;
            }
            reg
        } else {
            self.program.uses_instance_card_data = true;
            self.push(1, [0.; 3])?
        };
        let fw_pin = tags
            .iter()
            .find(|t| t.name == "FilterWidth")
            .map(|t| Pin::from_package(p, t.data, None))
            .transpose()
            .map_err(|e| format!("Noise.FilterWidth: {e}"))?
            .filter(|pin| pin.expression != 0);
        let fw = match fw_pin {
            Some(pin) => self.emit(scope, pin, depth)?,
            None => self.push(0, [0.; 3])?,
        };
        let id = self.program.noise_expressions.len();
        self.program.noise_expressions.push(expr);
        self.last_width = 1;
        self.push(89, [pos as f32, fw as f32, id as f32])
    }

    /// Combine UV0.y and UV1.y for terrain YZ planar mapping mode.
    fn landscape_yz_uv(&mut self) -> Result<Register, String> {
        let uv0 = self.push(12, [1., 1., 0.])?;
        let uv1 = self.push(12, [1., 1., 1.])?;
        let y0 = self.push(3, [uv0 as f32, 1., 1.])?;
        let y1 = self.push(3, [uv1 as f32, 1., 1.])?;
        let ax = self.push(0, [1., 0., 0.])?;
        let ay = self.push(0, [0., 1., 0.])?;
        let u = self.push(6, [y0 as f32, ax as f32, 0.])?;
        let v = self.push(6, [y1 as f32, ay as f32, 0.])?;
        self.push(4, [u as f32, v as f32, 0.])
    }

    /// Lower LandscapeLayerCoords planar mapping, scale, rotation, and pan transforms.
    fn emit_landscape_layer_coords(
        &mut self,
        p: &FPackage,
        tags: &[Tag<'_>],
    ) -> Result<Register, String> {
        let scalar = |key: &str, default: f32| -> Result<f32, String> {
            let Some(t) = tags.iter().find(|t| t.name == key) else {
                return Ok(default);
            };
            Ok(Value::components::<1>(t.data)
                .map_err(|e| format!("LandscapeLayerCoords.{key}: {e}"))?[0])
        };
        let custom = match tags.iter().find(|t| t.name == "CustomUVType") {
            Some(t) if t.data.len() == 1 => t.data[0],
            Some(t) => match p
                .names
                .resolve(&mut FArchive::new(t.data))?
                .rsplit("::")
                .next()
            {
                Some("LCCT_CustomUV0") => 1,
                Some("LCCT_CustomUV1") => 2,
                Some("LCCT_CustomUV2") => 3,
                Some("LCCT_WeightMapUV") => 4,
                _ => 0,
            },
            None => 0,
        };
        if custom > 0 {
            self.last_width = 2;
            return self.push(12, [1., 1., f32::from(custom - 1)]);
        }
        let mapping = match tags.iter().find(|t| t.name == "MappingType") {
            Some(t) if t.data.len() == 1 => t.data[0],
            Some(t) => match p
                .names
                .resolve(&mut FArchive::new(t.data))?
                .rsplit("::")
                .next()
            {
                Some("TCMT_XZ") => 2,
                Some("TCMT_YZ") => 3,
                _ => 0,
            },
            None => 0,
        };
        let raw_scale = scalar("MappingScale", 0.)?;
        let scale = if raw_scale == 0. { 1. } else { 1. / raw_scale };
        let rot = scalar("MappingRotation", 0.)?;
        let (pan_u, pan_v) = (scalar("MappingPanU", 0.)?, scalar("MappingPanV", 0.)?);
        self.last_width = 2;
        if mapping != 3 && rot == 0. && pan_u == 0. && pan_v == 0. {
            return self.push(12, [scale, scale, if mapping == 2 { 1. } else { 0. }]);
        }
        let base_uv = if mapping == 3 {
            self.landscape_yz_uv()?
        } else {
            self.push(12, [1., 1., if mapping == 2 { 1. } else { 0. }])?
        };
        let (rx, ry) = (
            rot.to_radians().cos() * scale,
            rot.to_radians().sin() * scale,
        );
        let row0 = self.push(0, [rx, ry, 0.])?;
        let row1 = self.push(0, [-ry, rx, 0.])?;
        let (du, dv) = (
            self.push(28, [base_uv as f32, row0 as f32, 0.])?,
            self.push(28, [base_uv as f32, row1 as f32, 0.])?,
        );
        let (ax, ay) = (self.push(0, [1., 0., 0.])?, self.push(0, [0., 1., 0.])?);
        let (px, py) = (
            self.push(6, [du as f32, ax as f32, 0.])?,
            self.push(6, [dv as f32, ay as f32, 0.])?,
        );
        let rotated = self.push(4, [px as f32, py as f32, 0.])?;
        let pan = self.push(0, [pan_u, pan_v, 0.])?;
        self.push(4, [rotated as f32, pan as f32, 0.])
    }

    /// Evaluate a requested GrassTypes weight pin on LandscapeGrassOutput or return zero.
    fn emit_landscape_grass_output(
        &mut self,
        scope: &Scope<'_>,
        tags: &[Tag<'_>],
        output: usize,
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let Some(tag) = tags.iter().find(|t| t.name == "GrassTypes") else {
            self.last_width = 1;
            return self.push(0, [0.; 3]);
        };
        let rows = tag
            .structures(&p.names, p.summary.property_version(), "GrassInput")
            .map_err(|e| format!("GrassTypes: {e}"))?;
        if let Some(row) = rows.get(output)
            && let Some(input_tag) = row.iter().find(|t| t.name == "Input")
        {
            let pin = Pin::from_package(p, input_tag.data, None)
                .map_err(|e| format!("GrassTypes[{output}].Input: {e}"))?;
            if pin.expression != 0 {
                self.last_width = 1;
                return self.emit(scope, pin, depth);
            }
        }
        self.last_width = 1;
        self.push(0, [0.; 3])
    }
}

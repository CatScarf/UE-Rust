use rhi::EGBufferChannel as Channel;
use rhi::{ERHITextureComponent as Component, FRHIGBufferTexture};
use std::sync::{Arc, Weak};
use ue_engine::{material_compiler::FMaterialProgram, material_input::FMaterialInputs};

#[derive(Clone, Copy, PartialEq)]
struct Coordinates {
    scale: [f32; 2],
    offset: [f32; 2],
}

impl Coordinates {
    /// Apply an affine texture-coordinate expression before perspective interpolation.
    fn apply(self, uv: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| uv[i] * self.scale[i] + self.offset[i])
    }
}

#[derive(Clone, Copy)]
struct Sample {
    texture: usize,
    uv: Coordinates,
    components: [Component; 3],
}

#[derive(Clone, Copy)]
enum Value {
    Constant([f32; 3]),
    Uv(Coordinates),
    Texture(Sample, [f32; 3]),
}

impl Value {
    /// Fold scalar and vector factors into vertex attributes without changing texture derivatives.
    fn arithmetic(op: u8, left: Self, right: Self) -> Option<Self> {
        match (op, left, right) {
            (6, Self::Texture(s, tint), Self::Constant(k))
            | (6, Self::Constant(k), Self::Texture(s, tint)) => {
                Some(Self::Texture(s, std::array::from_fn(|i| tint[i] * k[i])))
            }
            (4 | 6, Self::Constant(_), Self::Uv(_)) => Self::arithmetic(op, right, left),
            (4..=7, Self::Uv(mut uv), Self::Constant(k)) => {
                for (i, &v) in k[..2].iter().enumerate() {
                    if op == 4 || op == 5 {
                        uv.offset[i] += if op == 4 { v } else { -v }
                    } else {
                        if op == 7 && v.abs() < 1e-8 {
                            return None;
                        }
                        let factor = if op == 6 { v } else { v.recip() };
                        uv.scale[i] *= factor;
                        uv.offset[i] *= factor;
                    }
                }
                Some(Self::Uv(uv))
            }
            _ => None,
        }
    }

    /// Lower a live uniform or single filtered sample with optional channel selection.
    fn resolve(program: &FMaterialProgram, index: usize, budget: &mut usize) -> Option<Self> {
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let &[op, x, y, z] = program.instructions.get(index)?;
        let mut previous = |r: f32| {
            let i = r as usize;
            if i >= index || i as f32 != r {
                return None;
            }
            Self::resolve(program, i, budget)
        };
        match op {
            0. => Some(Self::Constant([x, y, z])),
            12. if z == 0. => Some(Self::Uv(Coordinates {
                scale: [x, y],
                offset: [0.; 2],
            })),
            4. | 5. | 6. | 7. => Self::arithmetic(op as u8, previous(x)?, previous(y)?),
            11. => {
                let Self::Uv(uv) = previous(x)? else {
                    return None;
                };
                let components = match y {
                    0. => [Component::Red, Component::Green, Component::Blue],
                    1. => [Component::Red; 3],
                    2. => [Component::Green; 3],
                    3. => [Component::Blue; 3],
                    4. => [Component::Alpha; 3],
                    _ => return None,
                };
                if z < 0. || z as usize as f32 != z {
                    return None;
                }
                Some(Self::Texture(
                    Sample {
                        texture: z as usize,
                        uv,
                        components,
                    },
                    [1.; 3],
                ))
            }
            3. => {
                let Self::Texture(mut sample, tint) = previous(x)? else {
                    return None;
                };
                let selectors = [y as usize, z as usize, y as usize];
                if selectors.iter().any(|&j| j >= 3) {
                    return None;
                }
                sample.components = selectors.map(|j| sample.components[j]);
                Some(Self::Texture(sample, selectors.map(|j| tint[j])))
            }
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(super) struct FMeshMaterialShader {
    pub pixel_shader: Option<Arc<rhi::FRHIMaterialShader>>,
    pub inputs: FMaterialInputs,
    pub textures: [Option<Arc<FRHIGBufferTexture>>; 2],
    coordinates: [Option<Coordinates>; 2],
}

impl FMeshMaterialShader {
    /// Determine whether the translated pixel stage consumes UV0.
    pub(super) fn uses_uv(&self) -> bool {
        self.coordinates.iter().any(Option::is_some)
    }
    /// Bind an untextured material to the white default resource.
    pub fn uniform(inputs: FMaterialInputs) -> Self {
        Self {
            inputs,
            textures: [None, None],
            pixel_shader: None,
            coordinates: [None, None],
        }
    }

    /// Preserve source UV seams separately for packed surface properties and base color.
    pub fn coordinates(&self, uv: Option<[f32; 2]>) -> Option<[[f32; 2]; 2]> {
        if uv.is_none() && self.coordinates.iter().any(Option::is_some) {
            return None;
        }
        let uv = uv.unwrap_or_default();
        Some(self.coordinates.map(|c| c.map_or([0.; 2], |t| t.apply(uv))))
    }

    /// Merge scalar outputs only when all live samples share a texture and coordinate expression.
    fn lower(
        program: &FMaterialProgram,
        attachment: usize,
    ) -> Option<(FMaterialInputs, [Option<Sample>; 2])> {
        if attachment >= 3
            || program.blend != ue_engine::material_compiler::EBlendMode::Opaque
            || attachment == 0 && program.normal_output.is_some()
            || attachment == 2 && program.ambient_occlusion.is_some()
        {
            return None;
        }
        let (base_color, color) = if attachment != 2 {
            ([0.; 3], None)
        } else {
            match Value::resolve(program, program.color, &mut 128)? {
                Value::Constant(c) => (c, None),
                Value::Texture(sample, tint) => (tint, Some(sample)),
                _ => return None,
            }
        };
        let mut scales = [program.metallic, program.specular, program.roughness];
        let mut packed: Option<Sample> = None;
        for (i, output) in [
            program.metallic_output,
            program.specular_output,
            program.roughness_output,
        ]
        .into_iter()
        .enumerate()
        {
            if attachment != 1 {
                break;
            }
            let Some(register) = output else { continue };
            match Value::resolve(program, register, &mut 128)? {
                Value::Constant(value) => scales[i] = value[0],
                Value::Texture(sample, tint) => {
                    let binding = packed.get_or_insert(Sample {
                        components: [Component::One; 3],
                        ..sample
                    });
                    if sample.uv != binding.uv || sample.texture != binding.texture {
                        return None;
                    }
                    binding.components[i] = sample.components[0];
                    scales[i] = tint[0];
                }
                _ => return None,
            }
        }
        let [metallic, specular, roughness] = scales;
        Some((
            FMaterialInputs {
                base_color,
                metallic,
                specular,
                roughness,
            },
            [packed, color],
        ))
    }

    /// Translate complex material outputs into a mounted pixel-shader permutation.
    #[cfg(windows)]
    fn translated(
        program: &FMaterialProgram,
        attachment: usize,
        cache: &mut FMaterialTextureCache,
    ) -> Result<Option<Self>, String> {
        use ue_engine::material_compiler::FHLSLMaterialTranslator;
        if render_core::global::FGlobalShader::external_root().is_none() {
            return Ok(None);
        }
        let Some(graph) = FHLSLMaterialTranslator::gbuffer(program, attachment)
            .map_err(|e| format!("Translate GBuffer graph: {e}"))?
        else {
            return Ok(None);
        };
        let mut shader = Self::uniform(FMaterialInputs {
            base_color: [1.; 3],
            metallic: program.metallic,
            specular: program.specular,
            roughness: program.roughness,
        });
        let decal = attachment == 8;
        let post_process = attachment == 9;
        let extra_uv_regs = graph.extra_uv_regs();
        let vertex_source = if attachment != 6
            && !decal
            && !post_process
            && let Some(vs) = &program.vertex_shader
            && let Some(source) = vs
                .hlsl_with_interpolant_regs(
                    graph.separate_color,
                    graph.separate_extra_uv,
                    extra_uv_regs,
                )
                .map_err(|e| format!("Translate view vertex shader: {e}"))?
        {
            Some(source)
        } else if graph.separate_color || graph.separate_extra_uv || extra_uv_regs > 0 {
            Some(
                ue_engine::material_compiler::FMaterialVertexShader::passthrough_hlsl_regs(
                    graph.separate_color,
                    graph.separate_extra_uv,
                    extra_uv_regs,
                ),
            )
        } else {
            None
        };
        let vertex_code = if decal {
            Some(cache.decal_vertex_bytecode()?)
        } else if post_process {
            Some(cache.post_process_vertex_bytecode()?)
        } else {
            vertex_source
                .map(|source| {
                    cache
                        .vertex_bytecode(source)
                        .map_err(|e| format!("Compile vertex material: {e}"))
                })
                .transpose()?
        };
        if !decal
            && !post_process
            && (graph.uses_uv
                || (vertex_code.is_some()
                    && program.vertex_shader.as_ref().is_some_and(|v| v.uses_uv())))
        {
            shader.coordinates[1] = Some(Coordinates {
                scale: [1.; 2],
                offset: [0.; 2],
            })
        }
        let mut resources = Vec::with_capacity(graph.textures.len());
        for texture in graph.textures {
            resources.push(
                cache
                    .resolve(
                        program,
                        texture,
                        [
                            Component::Red,
                            Component::Green,
                            Component::Blue,
                            Component::Alpha,
                        ],
                    )
                    .map_err(|e| format!("Material input {texture}: {e}"))?,
            );
        }
        let code = if decal {
            cache
                .decal_bytecode(
                    graph.expressions,
                    resources.len(),
                    !program.parameters.is_empty(),
                )
                .map_err(|e| format!("Compile decal material: {e}"))?
        } else if post_process {
            cache
                .post_process_bytecode(
                    graph.expressions,
                    resources.len(),
                    !program.parameters.is_empty(),
                )
                .map_err(|e| format!("Compile post process material: {e}"))?
        } else {
            cache
                .bytecode(
                    graph.expressions,
                    resources.len(),
                    !program.parameters.is_empty(),
                )
                .map_err(|e| format!("Compile raster material: {e}"))?
        };
        shader.pixel_shader = Some(Arc::new(rhi::FRHIMaterialShader {
            vertex_code,
            code,
            resources,
            uniforms: program
                .uniform_parameters()
                .map_err(|e| format!("Material uniform buffer: {e}"))?,
            attachment,
            decal: attachment == 8,
            decal_outputs: if attachment == 8 {
                program.decal_outputs()
            } else {
                [false; 4]
            },
            decal_modulate: attachment == 8
                && program.decal_blend_mode == ue_engine::material_compiler::EDecalBlendMode::Stain,
            decal_alpha_composite: attachment == 8
                && program.decal_blend_mode
                    == ue_engine::material_compiler::EDecalBlendMode::AlphaComposite,
            vertex_color: graph.vertex_color,
            separate_color: graph.separate_color,
            separate_extra_uv: graph.separate_extra_uv,
            extra_uv: graph.extra_uv,
            object_bounds: graph.object_bounds,
            scene_depth: graph.scene_depth,
            sky_light: graph.sky_light,
            scene_color: graph.scene_color,
            custom_depth: graph.custom_depth,
            custom_stencil: graph.custom_stencil,
            world_to_clip: graph.world_to_clip,
            view_size: graph.view_size,
            world_to_local: graph.world_to_local,
            local_to_world: graph.local_to_world,
            tangent_space: graph.tangent_space,
        }));
        Ok(Some(shader))
    }

    /// Extract each resident mip chain once and retain the native linear or sRGB interpretation.
    fn build(
        program: &FMaterialProgram,
        attachment: usize,
        cache: &mut FMaterialTextureCache,
    ) -> Result<Option<Self>, String> {
        let view_wpo = attachment != 6
            && program
                .vertex_shader
                .as_ref()
                .is_some_and(|v| v.uses_gpu_vertex_shader());
        let Some((inputs, bindings)) = (!view_wpo)
            .then(|| Self::lower(program, attachment))
            .flatten()
        else {
            #[cfg(windows)]
            return Self::translated(program, attachment, cache)
                .map_err(|e| format!("GBuffer permutation: {e}"));
            #[cfg(not(windows))]
            return Ok(None);
        };
        let mut shader = Self::uniform(inputs);
        for (i, slot) in bindings.into_iter().enumerate() {
            let Some(sample) = slot else { continue };
            let [r, g, b] = sample.components;
            shader.coordinates[i] = Some(sample.uv);
            shader.textures[i] = Some(
                cache
                    .resolve(program, sample.texture, [r, g, b, Component::One])
                    .map_err(|e| format!("GBuffer attachment {i}: {e}"))?,
            );
        }
        Ok(Some(shader))
    }
}

type TextureKey = ([u8; 32], [Component; 4]);

#[derive(Default)]
struct FMaterialTextureCache {
    #[cfg(windows)]
    compiler: shader_format_d3d::FMaterialShaderCompiler,
    #[cfg(windows)]
    dynamic_code: std::collections::BTreeMap<(String, usize), Arc<Vec<u8>>>,
    #[cfg(windows)]
    dynamic_vertex: std::collections::BTreeMap<String, Arc<Vec<u8>>>,
    #[cfg(windows)]
    decal_vertex: Option<Arc<Vec<u8>>>,
    #[cfg(windows)]
    dynamic_decal: std::collections::BTreeMap<(String, usize), Arc<Vec<u8>>>,
    #[cfg(windows)]
    post_process_vertex: Option<Arc<Vec<u8>>>,
    #[cfg(windows)]
    dynamic_post_process: std::collections::BTreeMap<(String, usize), Arc<Vec<u8>>>,
    resources: std::collections::BTreeMap<TextureKey, Weak<FRHIGBufferTexture>>,
}

impl FMaterialTextureCache {
    /// Cache compiled DXIL for view-dependent material vertex shaders across draws.
    #[cfg(windows)]
    fn vertex_bytecode(&mut self, source: String) -> Result<Arc<Vec<u8>>, String> {
        if let Some(bytes) = self.dynamic_vertex.get(&source) {
            return Ok(bytes.clone());
        }
        let bytes = Arc::new(
            self.compiler
                .compile_vertex(&source)
                .map_err(|e| format!("Material vertex bytecode: {e}"))?,
        );
        self.dynamic_vertex.insert(source, bytes.clone());
        Ok(bytes)
    }

    /// Cache the shared projected decal cube vertex shader bytecode.
    #[cfg(windows)]
    fn decal_vertex_bytecode(&mut self) -> Result<Arc<Vec<u8>>, String> {
        if let Some(bytes) = &self.decal_vertex {
            return Ok(bytes.clone());
        }
        let bytes = Arc::new(
            self.compiler
                .compile_decal_vertex()
                .map_err(|e| format!("Decal vertex bytecode: {e}"))?,
        );
        self.decal_vertex = Some(bytes.clone());
        Ok(bytes)
    }

    /// Compile and cache a projected decal pixel shader permutation.
    #[cfg(windows)]
    fn decal_bytecode(
        &mut self,
        source: String,
        textures: usize,
        dynamic: bool,
    ) -> Result<Arc<Vec<u8>>, String> {
        let key = (source, textures);
        if dynamic && let Some(bytes) = self.dynamic_decal.get(&key) {
            return Ok(bytes.clone());
        }
        let bytes = Arc::new(
            self.compiler
                .compile_decal(&key.0, textures)
                .map_err(|e| format!("Decal bytecode: {e}"))?,
        );
        if dynamic {
            self.dynamic_decal.insert(key, bytes.clone());
        }
        Ok(bytes)
    }

    /// Cache the shared fullscreen post-process material vertex shader bytecode.
    #[cfg(windows)]
    fn post_process_vertex_bytecode(&mut self) -> Result<Arc<Vec<u8>>, String> {
        if let Some(bytes) = &self.post_process_vertex {
            return Ok(bytes.clone());
        }
        let bytes = Arc::new(
            self.compiler
                .compile_post_process_vertex()
                .map_err(|e| format!("Post process vertex bytecode: {e}"))?,
        );
        self.post_process_vertex = Some(bytes.clone());
        Ok(bytes)
    }

    /// Compile and cache a BeforeTonemapping post-process material pixel shader permutation.
    #[cfg(windows)]
    fn post_process_bytecode(
        &mut self,
        source: String,
        textures: usize,
        dynamic: bool,
    ) -> Result<Arc<Vec<u8>>, String> {
        let key = (source, textures);
        if dynamic && let Some(bytes) = self.dynamic_post_process.get(&key) {
            return Ok(bytes.clone());
        }
        let bytes = Arc::new(
            self.compiler
                .compile_post_process(&key.0, textures)
                .map_err(|e| format!("Post process bytecode: {e}"))?,
        );
        if dynamic {
            self.dynamic_post_process.insert(key, bytes.clone());
        }
        Ok(bytes)
    }

    /// Keep DXIL stable while only uniform values change across draws.
    #[cfg(windows)]
    fn bytecode(
        &mut self,
        source: String,
        textures: usize,
        dynamic: bool,
    ) -> Result<Arc<Vec<u8>>, String> {
        let key = (source, textures);
        if dynamic && let Some(bytes) = self.dynamic_code.get(&key) {
            return Ok(bytes.clone());
        }
        let bytes = Arc::new(
            self.compiler
                .compile(&key.0, textures)
                .map_err(|e| format!("Material bytecode: {e}"))?,
        );
        if dynamic {
            self.dynamic_code.insert(key, bytes.clone());
        }
        Ok(bytes)
    }

    /// Reuse the complete hardware mip chain across instances with identical SRV mappings.
    fn resolve(
        &mut self,
        program: &FMaterialProgram,
        index: usize,
        components: [Component; 4],
    ) -> Result<Arc<FRHIGBufferTexture>, String> {
        let key = program
            .texture_source_id(index)
            .map(|digest| (digest, components));
        if let Some(binding) = key
            .and_then(|id| self.resources.get(&id))
            .and_then(Weak::upgrade)
        {
            return Ok(binding);
        }
        let image = program
            .texture_resource(index)
            .map_err(|e| format!("Decode texture {index}: {e}"))?;
        let binding = Arc::new(FRHIGBufferTexture {
            image: rhi::FRHIMeshTexture {
                extent: image.extent,
                levels: image.mips,
            },
            srgb: image.srgb,
            components,
        });
        if let Some(id) = key {
            self.resources.insert(id, Arc::downgrade(&binding));
        }
        Ok(binding)
    }
}

struct FMaterialEntry {
    program: Weak<FMaterialProgram>,
    shader: Option<FMeshMaterialShader>,
}

#[derive(Default)]
pub(super) struct FMeshPassProcessor {
    textures: FMaterialTextureCache,
    #[cfg(windows)]
    smooth: Option<Arc<rhi::FRHIMaterialShader>>,
    materials: std::collections::BTreeMap<(usize, usize), FMaterialEntry>,
    pub(super) moving_stream: Option<super::base_pass::FDeferredStream>,
    pub(super) deferred_stream: Option<super::base_pass::FDeferredStream>,
    selection: Option<Arc<rhi::FRHIMaterialShader>>,
    card_constants: std::collections::BTreeMap<[u32; 6], FMeshMaterialShader>,
    constants: std::collections::BTreeMap<[u32; 6], FMeshMaterialShader>,
}

impl FMeshPassProcessor {
    /// Route constant surfaces through the same MRT shader path as textured materials.
    pub fn deferred_uniform(
        &mut self,
        inputs: FMaterialInputs,
    ) -> Result<Option<FMeshMaterialShader>, String> {
        self.uniform_pass(inputs, 3)
            .map_err(|e| format!("Deferred uniform: {e}"))
    }

    /// Compile and cache a projected deferred decal pixel shader.
    pub fn decal_material(
        &mut self,
        program: &Arc<FMaterialProgram>,
    ) -> Result<Option<Arc<rhi::FRHIMaterialShader>>, String> {
        let shader = self
            .permutation(program, 8)
            .map_err(|e| format!("Decal graph: {e}"))?;
        Ok(shader.and_then(|s| s.pixel_shader))
    }

    /// Compile and cache a BeforeTonemapping post-process material pixel shader.
    pub fn post_process_material(
        &mut self,
        program: &Arc<FMaterialProgram>,
    ) -> Result<Option<Arc<rhi::FRHIMaterialShader>>, String> {
        let shader = self
            .permutation(program, 9)
            .map_err(|e| format!("Post process graph: {e}"))?;
        Ok(shader.and_then(|s| s.pixel_shader))
    }

    /// Build the capture shader independently of the camera GBuffer permutation.
    pub fn card_material(
        &mut self,
        resource: &ue_engine::material_input::FMaterialResource,
    ) -> Result<Option<Arc<rhi::FRHIMaterialShader>>, String> {
        let shader = if let Some(program) = &resource.program {
            if matches!(
                program.blend,
                ue_engine::material_compiler::EBlendMode::Additive
                    | ue_engine::material_compiler::EBlendMode::Translucent
                    | ue_engine::material_compiler::EBlendMode::Modulate
            ) {
                return Ok(None);
            }
            self.permutation(program, 6)
                .map_err(|e| format!("Card graph: {e}"))?
        } else {
            self.uniform_pass(resource.inputs, 6)
                .map_err(|e| format!("Card constants: {e}"))?
        };
        Ok(shader.and_then(|s| s.pixel_shader))
    }

    /// Cache the uniform shader by pass and all six material properties.
    fn uniform_pass(
        &mut self,
        inputs: FMaterialInputs,
        attachment: usize,
    ) -> Result<Option<FMeshMaterialShader>, String> {
        let cache = if attachment == 6 {
            &mut self.card_constants
        } else {
            &mut self.constants
        };
        let [r, g, b] = inputs.base_color;
        let key = [r, g, b, inputs.metallic, inputs.specular, inputs.roughness].map(f32::to_bits);
        if let Some(shader) = cache.get(&key) {
            return Ok(Some(shader.clone()));
        }
        let program = FMaterialProgram {
            instructions: vec![[0., r, g, b]],
            color: 0,
            metallic: inputs.metallic,
            specular: inputs.specular,
            roughness: inputs.roughness,
            ..Default::default()
        };
        let Some(shader) = FMeshMaterialShader::build(&program, attachment, &mut self.textures)
            .map_err(|e| format!("Constant deferred material: {e}"))?
        else {
            return Ok(None);
        };
        cache.insert(key, shader.clone());
        Ok(Some(shader))
    }

    /// Share one texture-free normal permutation for all smooth static meshes.
    pub fn smooth_normals(&mut self) -> Result<Option<Arc<rhi::FRHIMaterialShader>>, String> {
        #[cfg(windows)]
        {
            if self.smooth.is_none()
                && render_core::global::FGlobalShader::external_root().is_some()
            {
                let expression =
                    ue_engine::material_compiler::FHLSLMaterialTranslator::encode_normal(
                        "DecodeNormal(Parameters.Normal.xyz)",
                    );
                let code = self
                    .textures
                    .compiler
                    .compile(&expression, 0)
                    .map_err(|e| format!("Compile interpolated normals: {e}"))?;
                self.smooth = Some(Arc::new(rhi::FRHIMaterialShader {
                    vertex_code: None,
                    code: Arc::new(code),
                    resources: Vec::new(),
                    uniforms: Vec::new(),
                    attachment: Channel::WorldNormal.attachment(),
                    ..Default::default()
                }));
            }
            Ok(self.smooth.clone())
        }
        #[cfg(not(windows))]
        Ok(None)
    }

    /// Release cached mappings when the owning material is unloaded or replaced.
    pub fn begin(&mut self) {
        self.materials
            .retain(|_, entry| entry.program.strong_count() > 0);
        self.textures
            .resources
            .retain(|_, resource| resource.strong_count() != 0);
    }

    /// Share a compiled binding between all static meshes referencing the same material program.
    pub fn material(
        &mut self,
        program: &Arc<FMaterialProgram>,
        channel: Channel,
    ) -> Result<Option<FMeshMaterialShader>, String> {
        let attachment = if matches!(channel, Channel::Deferred)
            && matches!(
                program.blend,
                ue_engine::material_compiler::EBlendMode::Additive
                    | ue_engine::material_compiler::EBlendMode::Translucent
                    | ue_engine::material_compiler::EBlendMode::Modulate
            ) {
            if program.blend == ue_engine::material_compiler::EBlendMode::Modulate {
                7
            } else {
                4
            }
        } else {
            channel.attachment()
        };
        self.permutation(program, attachment)
            .map_err(|e| format!("Material pass {attachment}: {e}"))
    }

    /// Share a depth-only shader across opaque selections and preserve coverage for cutouts.
    pub fn selection_depth(
        &mut self,
        program: Option<&Arc<FMaterialProgram>>,
    ) -> Result<Arc<rhi::FRHIMaterialShader>, String> {
        if let Some(source) = program
            && (source.opacity_output.is_some()
                || source
                    .vertex_shader
                    .as_ref()
                    .is_some_and(|v| v.uses_gpu_vertex_shader()))
        {
            return self
                .permutation(source, 5)
                .map_err(|e| format!("Selection material: {e}"))?
                .and_then(|s| s.pixel_shader)
                .ok_or_else(|| "Missing selection coverage shader".into());
        }
        if let Some(shader) = &self.selection {
            return Ok(shader.clone());
        }
        let program = FMaterialProgram {
            instructions: vec![[0.; 4]],
            ..Default::default()
        };
        let shader = FMeshMaterialShader::build(&program, 5, &mut self.textures)
            .map_err(|e| format!("Selection depth shader: {e}"))?
            .and_then(|s| s.pixel_shader)
            .ok_or("Missing opaque selection shader")?;
        self.selection = Some(shader.clone());
        Ok(shader)
    }

    /// Cache independent base, selection and translucent permutations of each live graph.
    fn permutation(
        &mut self,
        program: &Arc<FMaterialProgram>,
        attachment: usize,
    ) -> Result<Option<FMeshMaterialShader>, String> {
        let key = (Arc::as_ptr(program) as usize, attachment);
        if let Some(entry) = self.materials.get(&key) {
            return Ok(entry.shader.clone());
        }
        let shader = FMeshMaterialShader::build(program, attachment, &mut self.textures)
            .map_err(|e| format!("Build material binding: {e}"))?;
        self.materials.insert(
            key,
            FMaterialEntry {
                program: Arc::downgrade(program),
                shader: shader.clone(),
            },
        );
        Ok(shader)
    }
}

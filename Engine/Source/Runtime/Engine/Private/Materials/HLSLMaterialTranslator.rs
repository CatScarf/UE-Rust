use super::{FMaterialCompiler, FMaterialProgram, FMaterialShader};

pub struct FHLSLMaterialTranslator {
    pub expressions: String,
    pub textures: Vec<usize>,
    pub uses_uv: bool,
    pub tangent_space: bool,
    pub vertex_color: bool,
    pub separate_color: bool,
    pub separate_extra_uv: bool,
    pub extra_uv: [u8; 7],
    pub object_bounds: bool,
    pub sky_light: bool,
    pub scene_depth: bool,
    pub scene_color: bool,
    pub custom_depth: bool,
    pub custom_stencil: bool,
    pub view_size: bool,
    pub world_to_clip: bool,
    pub world_to_local: bool,
    pub local_to_world: bool,
}
struct FMaterialSlots {
    bounds: Option<usize>,
    world_to_clip: Option<usize>,
    view_size: Option<usize>,
    world_to_local: Option<usize>,
    local_to_world: Option<usize>,
}

struct FCustomHlslContext<'a> {
    helpers: &'a mut String,
    emitted: &'a mut std::collections::BTreeSet<usize>,
    textures: &'a mut Vec<usize>,
    vec4_expr: &'a [bool],
    first_vec4: &'a mut std::collections::BTreeMap<usize, usize>,
}

const EYE_ADAPTATION_HLSL: &str = r#"float EyeAdaptationLookup()
{
    return ResolvedView.PreExposure;
}
float InverseExposureLerp(float Exposure, float Alpha)
{
    return exp(-Alpha * log(max(Exposure, 1e-8f)));
}
float3 EyeAdaptationInverseLookup(float3 LightValue, float Alpha)
{
    return LightValue * InverseExposureLerp(EyeAdaptationLookup(), Alpha);
}
"#;

impl FHLSLMaterialTranslator {
    /// Return the count of 4-float extended UV interpolant slots required beyond ExtraUV.
    pub fn extra_uv_regs(&self) -> u8 {
        u8::from(self.extra_uv[2] != 0)
            + u8::from(self.extra_uv[4] != 0)
            + u8::from(self.extra_uv[6] != 0)
    }

    /// Detect standalone `View.` references without matching `ResolvedView.`.
    fn custom_uses_view(code: &str) -> bool {
        code.match_indices("View.").any(|(idx, _)| {
            idx == 0
                || !code.as_bytes()[idx - 1].is_ascii_alphanumeric()
                    && code.as_bytes()[idx - 1] != b'_'
        })
    }

    /// Emit a standalone CustomExpression helper function once and return its call snippet.
    fn emit_custom_hlsl(
        program: &FMaterialProgram,
        ctx: &mut FCustomHlslContext<'_>,
        target: [usize; 3],
    ) -> Result<(String, Option<String>), String> {
        let [reg, id, out_pin] = target;
        let custom = program
            .custom_expressions
            .get(id)
            .ok_or_else(|| format!("Missing custom expression {id}"))?;
        let types = [
            "MaterialFloat",
            "MaterialFloat2",
            "MaterialFloat3",
            "MaterialFloat4",
        ];
        let mut tex_bindings = Vec::with_capacity(custom.texture_inputs.len());
        for (_, index) in &custom.texture_inputs {
            let binding = if let Some(existing) = ctx.textures.iter().position(|&t| t == *index) {
                existing
            } else {
                let id = ctx.textures.len();
                ctx.textures.push(*index);
                id
            };
            tex_bindings.push(binding);
        }
        let uses_params = custom.code.contains("Parameters");
        let uses_view = Self::custom_uses_view(&custom.code);
        if ctx.emitted.insert(id) {
            let ret = types[(custom.output_type as usize).saturating_sub(1).min(3)];
            let mut params = Vec::new();
            if uses_params {
                params.push("FMaterialPixelParameters Parameters".to_owned());
            }
            if uses_view {
                params.push("FMaterialView View".to_owned());
            }
            for (name, _, w) in &custom.inputs {
                let ty = types[(*w as usize).saturating_sub(1).min(3)];
                params.push(format!("{ty} {name}"));
            }
            for (name, _) in &custom.texture_inputs {
                params.push(format!("Texture2D {name}"));
                params.push(format!("SamplerState {name}Sampler"));
            }
            ctx.helpers.push_str(&format!(
                "{ret} CustomExpression{id}({}) {{\n{}\n}}\n",
                params.join(", "),
                custom.code
            ));
        }
        let mut args = Vec::new();
        if uses_params {
            args.push("(FMaterialPixelParameters)0".to_owned());
        }
        if uses_view {
            args.push("ResolvedView".to_owned());
        }
        for (_, r, w) in &custom.inputs {
            args.push(match w {
                1 => format!("r{r}.x"),
                2 => format!("r{r}.xy"),
                4 if ctx.vec4_expr.get(*r).copied().unwrap_or(false) => format!("r4_{r}"),
                4 => format!("float4(r{r},0)"),
                _ => format!("r{r}"),
            });
        }
        for binding in tex_bindings {
            args.push(format!("MaterialTexture{binding}"));
            args.push("MaterialSampler".to_owned());
        }
        let call = format!("CustomExpression{id}({})", args.join(","));
        if out_pin == 4 {
            let val = if custom.output_type != 4 {
                "float3(0,0,0)".to_owned()
            } else if let Some(&prev) = ctx.first_vec4.get(&id) {
                format!("r4_{prev}.www")
            } else {
                format!("{call}.www")
            };
            return Ok((val, None));
        }
        match custom.output_type {
            1 => Ok((format!("{call}.xxx"), None)),
            2 => Ok((format!("float3({call},0)"), None)),
            4 => {
                ctx.first_vec4.entry(id).or_insert(reg);
                Ok((String::new(), Some(call)))
            }
            _ => Ok((call, None)),
        }
    }

    /// Translate SceneColor, SceneDepth, or SceneTexture reads using view pixel dimensions.
    fn emit_scene_hlsl(
        expressions: &mut String,
        reg: usize,
        op: u8,
        [a, b, t]: [usize; 3],
        offset_flag: bool,
        attachment: usize,
        view_size_slot: Option<usize>,
    ) -> Result<(String, Option<String>), String> {
        if !matches!(attachment, 4 | 9) {
            let fallback = match (op, b, t) {
                (67, _, 4) => "float3(1,1,1)",
                (67, _, _) => return Ok((String::new(), Some("float4(0,0,0,1)".to_owned()))),
                (68, 0 | 4, 4) => "float3(1,1,1)",
                (68, 0 | 4, _) => return Ok((String::new(), Some("float4(0,0,0,1)".to_owned()))),
                (68, 3, _) => "float3(0,0,0)",
                _ => "float3(1000000,1000000,1000000)",
            };
            return Ok((fallback.to_owned(), None));
        }
        let vs = view_size_slot.ok_or("Missing view size uniform slot")?;
        let uv = if op != 68 && offset_flag {
            format!("(In.SvPosition.xy*MaterialUniforms[{vs}].zw+r{a}.xy)")
        } else {
            format!("r{a}.xy")
        };
        expressions.push_str(&format!(
            "int2 px{reg}=clamp(int2(floor({uv}*MaterialUniforms[{vs}].xy)),int2(0,0),int2(MaterialUniforms[{vs}].xy)-1);\n"
        ));
        let depth_load = |tex: &str, exprs: &mut String| {
            exprs.push_str(&format!("float devZ{reg}={tex}.Load(int3(px{reg},0));\n"));
            format!(
                "(devZ{reg}>0?dot(SvPositionToResolvedTranslatedWorld(float4(float2(px{reg})+0.5,devZ{reg},1)),ResolvedView.Forward):1000000.0).xxx"
            )
        };
        let color_load = |alpha: bool, exprs: &mut String| -> (String, Option<String>) {
            exprs.push_str(&format!(
                "uint2 bits{reg}=SceneColorBuffer.Load2((uint(px{reg}.y)*uint(MaterialUniforms[{vs}].x)+uint(px{reg}.x))*8u);\n"
            ));
            if alpha {
                (format!("f16tof32(bits{reg}.y>>16).xxx"), None)
            } else {
                (
                    String::new(),
                    Some(format!(
                        "float4(f16tof32(uint3(bits{reg}.x&65535u,bits{reg}.x>>16,bits{reg}.y&65535u)),f16tof32(bits{reg}.y>>16))"
                    )),
                )
            }
        };
        if matches!((op, b), (68, 4)) {
            expressions.push_str(&format!(
                "float2 sc{reg}=clamp({uv}*MaterialUniforms[{vs}].xy-0.5,0.0,MaterialUniforms[{vs}].xy-1.0);
int2 p0_{reg}=int2(floor(sc{reg}));
int2 p1_{reg}=min(p0_{reg}+1,int2(MaterialUniforms[{vs}].xy)-1);
float2 f{reg}=sc{reg}-float2(p0_{reg});
uint2 b00_{reg}=SceneColorBuffer.Load2((uint(p0_{reg}.y)*uint(MaterialUniforms[{vs}].x)+uint(p0_{reg}.x))*8u);
uint2 b10_{reg}=SceneColorBuffer.Load2((uint(p0_{reg}.y)*uint(MaterialUniforms[{vs}].x)+uint(p1_{reg}.x))*8u);
uint2 b01_{reg}=SceneColorBuffer.Load2((uint(p1_{reg}.y)*uint(MaterialUniforms[{vs}].x)+uint(p0_{reg}.x))*8u);
uint2 b11_{reg}=SceneColorBuffer.Load2((uint(p1_{reg}.y)*uint(MaterialUniforms[{vs}].x)+uint(p1_{reg}.x))*8u);
float4 c00_{reg}=float4(f16tof32(uint3(b00_{reg}.x&65535u,b00_{reg}.x>>16,b00_{reg}.y&65535u)),f16tof32(b00_{reg}.y>>16));
float4 c10_{reg}=float4(f16tof32(uint3(b10_{reg}.x&65535u,b10_{reg}.x>>16,b10_{reg}.y&65535u)),f16tof32(b10_{reg}.y>>16));
float4 c01_{reg}=float4(f16tof32(uint3(b01_{reg}.x&65535u,b01_{reg}.x>>16,b01_{reg}.y&65535u)),f16tof32(b01_{reg}.y>>16));
float4 c11_{reg}=float4(f16tof32(uint3(b11_{reg}.x&65535u,b11_{reg}.x>>16,b11_{reg}.y&65535u)),f16tof32(b11_{reg}.y>>16));
float4 pp{reg}=lerp(lerp(c00_{reg},c10_{reg},f{reg}.x),lerp(c01_{reg},c11_{reg},f{reg}.x),f{reg}.y);
"
            ));
            return Ok(if t == 4 {
                (format!("pp{reg}.www"), None)
            } else {
                (String::new(), Some(format!("pp{reg}")))
            });
        }
        Ok(match (op, b, t) {
            (66, _, _) | (68, 1, 0 | 3) => (depth_load("OpaqueDepth", expressions), None),
            (67, _, _) => color_load(t == 4, expressions),
            (68, 0, _) => color_load(t == 4, expressions),
            (68, 2, 0 | 3) => (depth_load("CustomDepthTex", expressions), None),
            (68, 3, 0 | 3) => (
                format!("float(CustomStencilTex.Load(int3(px{reg},0)).y).xxx"),
                None,
            ),
            (68, _, 4) => ("float3(0,0,0)".to_owned(), None),
            _ => ("float3(0,0,0)".to_owned(), None),
        })
    }

    /// Promote compatible element-wise expressions to float4 whenever an operand carries alpha.
    fn emit_vec4_op(
        program: &FMaterialProgram,
        vec4_expr: &[bool],
        op: u8,
        [a, b, t]: [usize; 3],
    ) -> Option<String> {
        let is4 = |r: usize| vec4_expr.get(r).copied().unwrap_or(false);
        let active = match op {
            8 | 9 | 21..=25 | 30 | 31 | 50 | 61 | 90 => is4(a),
            4..=7 | 33 | 54 | 56 | 57 | 87 => is4(a) || is4(b),
            10 | 27 => is4(a) || is4(b) || is4(t),
            55 => is4(b) || is4(t),
            _ => false,
        };
        if !active {
            return None;
        }
        let as4 = |r: usize| {
            if is4(r) {
                format!("r4_{r}")
            } else if program.dims.get(r) == Some(&1)
                || matches!(
                    program.instructions[r][0] as u8,
                    13 | 28 | 29 | 34 | 45 | 62 | 66 | 70 | 76..=79 | 88 | 89
                )
                || (program.instructions[r][0] == 0.
                    && program.instructions[r][1] == program.instructions[r][2]
                    && program.instructions[r][2] == program.instructions[r][3])
            {
                format!("r{r}.xxxx")
            } else {
                format!("float4(r{r},0)")
            }
        };
        let (x, y, z) = (as4(a), as4(b), as4(t));
        Some(match op {
            4 => format!("{x}+{y}"),
            5 => format!("{x}-{y}"),
            6 => format!("{x}*{y}"),
            7 => format!("{x}/(max(abs({y}),1e-8)*(2*step(0,{y})-1))"),
            8 => format!("abs({x})"),
            9 => format!("saturate({x})"),
            10 => format!("lerp({x},{y},{z})"),
            21..=25 => format!(
                "{}({x})",
                ["ceil", "floor", "frac", "round", "trunc"][usize::from(op - 21)]
            ),
            27 => format!("min(max({x},{y}),{z})"),
            30 => format!("sin({x})"),
            31 => format!("cos({x})"),
            33 => format!("pow(max({x},0.0),{y})"),
            50 => format!("sqrt({x})"),
            54 => format!("fmod({x},{y})"),
            55 => format!("(r{a}.x>0?{y}:{z})"),
            56 => format!("min({x},{y})"),
            57 => format!("max({x},{y})"),
            87 => format!("step({x},{y})"),
            90 => format!("float4(EyeAdaptationInverseLookup({x}.xyz,r{b}.x),{x}.w)"),
            61 => format!("sign({x})"),
            _ => return None,
        })
    }

    /// Transform a position across Local, World, and TranslatedWorld spaces.
    fn emit_transform_hlsl(
        expressions: &mut String,
        reg: usize,
        input: usize,
        src: u8,
        dst: u8,
        slots: &FMaterialSlots,
    ) -> Result<String, String> {
        let dot_rows = |slot: usize, vec: &str| {
            format!(
                "float3(dot(MaterialUniforms[{slot}],float4({vec},1)),dot(MaterialUniforms[{s1}],float4({vec},1)),dot(MaterialUniforms[{s2}],float4({vec},1)))",
                s1 = slot + 1,
                s2 = slot + 2
            )
        };
        let world = match src {
            0 => dot_rows(
                slots.local_to_world.ok_or("Missing LocalToWorld slot")?,
                &format!("r{input}"),
            ),
            1 => format!("r{input}"),
            _ => format!("(r{input}+ResolvedView.Origin)"),
        };
        Ok(match dst {
            0 => {
                expressions.push_str(&format!("float3 w{reg}={world};\n"));
                dot_rows(
                    slots.world_to_local.ok_or("Missing WorldToLocal slot")?,
                    &format!("w{reg}"),
                )
            }
            1 => world,
            _ => format!("({world}-ResolvedView.Origin)"),
        })
    }

    /// Encode the normalized interpolated result in the deferred normal attachment.
    pub fn encode_normal(normal: &str) -> String {
        format!("Out.MRT[0]=float4(EncodeNormal(normalize({normal})),0);\n")
    }

    /// Emit projected deferred decal MRT outputs for BeforeLighting blending.
    fn decal_outputs(
        code: &mut String,
        program: &FMaterialProgram,
        outputs: [(&str, Option<usize>, f32); 3],
        decal_outputs: [bool; 4],
    ) -> Result<(), String> {
        let opacity = program
            .opacity_output
            .map_or_else(|| "1.0".to_owned(), |r| format!("saturate(r{r}.x)"));
        code.push_str(&format!(
            "float DecalOpacity=({opacity})*Parameters.DecalFading;\n"
        ));
        let emissive = program
            .emissive_output
            .map_or_else(|| "float3(0,0,0)".to_owned(), |r| format!("max(r{r},0)"));
        let alpha_composite = program.decal_blend_mode == super::EDecalBlendMode::AlphaComposite;
        if decal_outputs[0] {
            let scaled = if alpha_composite {
                format!("({emissive})*DecalOpacity")
            } else {
                emissive
            };
            code.push_str(&format!("Out.MRT[0]=float4({scaled},DecalOpacity);\n"));
        } else {
            code.push_str("Out.MRT[0]=0;\n");
        }
        if decal_outputs[1] {
            let normal = program.normal_output.map_or_else(
                || "(-Parameters.DecalAxisX)".to_owned(),
                |r| if program.world_space_normal {
                    format!("r{r}")
                } else {
                    format!("normalize(-r{r}.z*Parameters.DecalAxisX+r{r}.y*Parameters.DecalAxisY+r{r}.x*Parameters.DecalAxisZ)")
                },
            );
            code.push_str(&format!(
                "Out.MRT[1]=float4(EncodeNormal(normalize({normal})),DecalOpacity);\n"
            ));
        } else {
            code.push_str("Out.MRT[1]=0;\n");
        }
        if decal_outputs[2] {
            for (field, index, value) in outputs {
                if !value.is_finite() {
                    return Err(format!("Invalid {field} value"));
                }
                let expr = index.map_or_else(|| format!("{value:?}"), |i| format!("r{i}.x"));
                code.push_str(&format!("PixelMaterialInputs.{field}={expr};\n"));
            }
            code.push_str("float noise=InterleavedGradientNoise(In.SvPosition.xy,View.StateFrameIndexMod8);\n");
            code.push_str("float specular=DitherXbits(GetMaterialSpecular(PixelMaterialInputs),noise,1.0/255.0);\n");
            code.push_str("Out.MRT[2]=float4(GetMaterialMetallic(PixelMaterialInputs),specular,GetMaterialRoughness(PixelMaterialInputs),DecalOpacity);\n");
        } else {
            code.push_str("Out.MRT[2]=0;\n");
        }
        if decal_outputs[3] {
            let ao = program
                .ambient_occlusion
                .map_or_else(|| "1.0".to_owned(), |r| format!("r{r}.x"));
            let stain =
                program.decal_blend_mode == super::EDecalBlendMode::Stain || alpha_composite;
            let color_expr = if stain {
                "GetMaterialBaseColor(PixelMaterialInputs)*DecalOpacity".to_owned()
            } else {
                "GetMaterialBaseColor(PixelMaterialInputs)".to_owned()
            };
            code.push_str(&format!("PixelMaterialInputs.BaseColor=r{};\nPixelMaterialInputs.AmbientOcclusion={ao};\nOut.MRT[3]=float4({color_expr},DecalOpacity);\n", program.color));
        } else {
            code.push_str("Out.MRT[3]=0;\n");
        }
        Ok(())
    }

    /// Feed the generated material values to the mounted Lumen card base pass.
    fn card_outputs(
        code: &mut String,
        program: &FMaterialProgram,
        outputs: [(&str, Option<usize>, f32); 3],
        normal: &str,
    ) -> Result<(), String> {
        for (name, output, default) in outputs {
            if !default.is_finite() {
                return Err(format!("Non-finite {name} fallback"));
            }
            let expression = output.map_or_else(|| format!("{default:?}"), |r| format!("r{r}.x"));
            code.push_str(&format!("PixelMaterialInputs.{name}={expression};\n"));
        }
        let emission = program
            .emissive_output
            .map_or_else(|| "float3(0,0,0)".to_owned(), |r| format!("r{r}"));
        let color = program.color;
        if let Some(scatter) = program.subsurface_output {
            code.push_str(&format!(
                "PixelMaterialInputs.Subsurface=float4(r{scatter},0);\n"
            ));
        }
        let model = program.shading_model.shader_id();
        code.push_str(&format!(
            r#"
PixelMaterialInputs.BaseColor=r{color};
PixelMaterialInputs.EmissiveColor={emission};
PixelMaterialInputs.ShadingModel={model};
FMaterialPixelParameters Surface;
Surface.WorldNormal={normal};
FLumenCardBasePassOutput Capture=LumenCardBasePass(PixelMaterialInputs,Surface,In.SvPosition);
Out.MRT[0]=Capture.Target0;
Out.MRT[1]=Capture.Target1;
Out.MRT[2]=Capture.Target2;
"#
        ));
        Ok(())
    }

    /// Return the HLSL expression evaluating front-facing and primitive determinant sign.
    fn facing_sign(attachment: usize) -> &'static str {
        if attachment == 6 {
            "(LumenCardPass.PrimitiveDeterminantSign == 0 ? 1 : LumenCardPass.PrimitiveDeterminantSign * GetFloatFacingSign(In.bIsFrontFace))"
        } else {
            "(ResolvedView.PrimitiveDeterminantSign == 0 ? 1 : ResolvedView.PrimitiveDeterminantSign * GetFloatFacingSign(In.bIsFrontFace))"
        }
    }

    /// Walk backwards from the requested attachment, ignoring expressions used only by other passes.
    pub fn gbuffer(program: &FMaterialProgram, attachment: usize) -> Result<Option<Self>, String> {
        let shader = FMaterialShader::translate(program)
            .map_err(|e| format!("Validate material graph: {e}"))?;
        if (program.domain == super::EMaterialDomain::DeferredDecal) != (attachment == 8) {
            return Ok(None);
        }
        if (program.domain == super::EMaterialDomain::PostProcess) != (attachment == 9) {
            return Ok(None);
        }
        let decal_outputs = if attachment == 8 {
            program.decal_outputs()
        } else {
            [false; 4]
        };
        let mut live = vec![false; program.instructions.len()];
        let outputs = [
            ("Metallic", program.metallic_output, program.metallic),
            ("Specular", program.specular_output, program.specular),
            ("Roughness", program.roughness_output, program.roughness),
        ];
        match attachment {
            0 => {
                if let Some(normal) = program.normal_output {
                    live[normal] = true;
                }
            }
            1 => {
                for (_, index, _) in outputs {
                    if let Some(i) = index {
                        live[i] = true
                    }
                }
            }
            2 => {
                live[program.color] = true;
                if let Some(r) = program.ambient_occlusion {
                    live[r] = true;
                }
            }
            3 | 6 => {
                live[program.color] = true;
                for output in [
                    program.normal_output,
                    program.ambient_occlusion,
                    program.emissive_output,
                    program.subsurface_output,
                    program.custom_data0,
                    program.roughness_output,
                    program.metallic_output,
                    program.specular_output,
                    program.pixel_depth_offset,
                ]
                .into_iter()
                .flatten()
                {
                    live[output] = true;
                }
            }
            5 => {
                if let Some(pdo) = program.pixel_depth_offset {
                    live[pdo] = true;
                }
            }
            4 | 7 | 9 => {
                if let Some(emission) = program.emissive_output {
                    live[emission] = true;
                }
            }
            8 => {
                if decal_outputs[0]
                    && let Some(r) = program.emissive_output
                {
                    live[r] = true;
                }
                if decal_outputs[1]
                    && let Some(r) = program.normal_output
                {
                    live[r] = true;
                }
                if decal_outputs[2] {
                    for (_, index, _) in outputs {
                        if let Some(i) = index {
                            live[i] = true;
                        }
                    }
                }
                if decal_outputs[3] {
                    live[program.color] = true;
                    if let Some(r) = program.ambient_occlusion {
                        live[r] = true;
                    }
                }
            }
            _ => return Err(format!("Unknown GBuffer attachment {attachment}")),
        }
        if let Some(mask) = program.opacity_output {
            live[mask] = true;
        }
        for (i, &(op, inputs)) in shader.expressions.iter().enumerate().rev() {
            if live[i] {
                for &r in &inputs[..FMaterialCompiler::arity(op as f32)] {
                    live[r] = true;
                }
                if op == 63 {
                    let id = program.instructions[i][1] as usize;
                    for &(_, r, _) in &program.custom_expressions[id].inputs {
                        live[r] = true;
                    }
                }
            }
        }
        let any_live = |pred: &dyn Fn(u8, [f32; 4]) -> bool| {
            shader
                .expressions
                .iter()
                .enumerate()
                .zip(&live)
                .any(|((idx, &(op, _)), used)| *used && pred(op, program.instructions[idx]))
        };
        let mut result = Self {
            expressions: String::new(),
            textures: Vec::new(),
            uses_uv: false,
            separate_color: false,
            separate_extra_uv: false,
            extra_uv: [0; 7],
            scene_depth: matches!(attachment, 4 | 9)
                && any_live(&|op, row| op == 49 || op == 66 || (op == 68 && row[2] == 1.)),
            scene_color: matches!(attachment, 4 | 9)
                && any_live(&|op, row| op == 67 || (op == 68 && (row[2] == 0. || row[2] == 4.))),
            custom_depth: matches!(attachment, 4 | 9)
                && any_live(&|op, row| op == 68 && row[2] == 2.),
            custom_stencil: matches!(attachment, 4 | 9)
                && any_live(&|op, row| op == 68 && row[2] == 3.),
            view_size: any_live(&|op, row| {
                (op == 64 && row[1] == 0.)
                    || matches!(op, 65..=68)
                    || (op == 63
                        && (program.custom_expressions[row[1] as usize]
                            .code
                            .contains("ViewSizeAndInvSize")
                            || program.custom_expressions[row[1] as usize]
                                .code
                                .contains("BufferSizeAndInvSize")))
            }),
            world_to_clip: (matches!(attachment, 3 | 5) && program.pixel_depth_offset.is_some())
                || any_live(&|op, row| {
                    op == 63
                        && program.custom_expressions[row[1] as usize]
                            .code
                            .contains("WorldToClip")
                }),
            world_to_local: any_live(&|op, row| op == 69 && row[3] == 0.),
            local_to_world: any_live(&|op, row| (op == 69 && row[2] == 0.) || op == 59),
            sky_light: !matches!(attachment, 5 | 6)
                && shader
                    .expressions
                    .iter()
                    .zip(&live)
                    .any(|((op, _), used)| *used && *op == 60),
            object_bounds: shader
                .expressions
                .iter()
                .zip(&live)
                .any(|((op, _), used)| *used && matches!(op, 52 | 53 | 85 | 86)),
            vertex_color: shader
                .expressions
                .iter()
                .zip(&live)
                .any(|((op, _), used)| *used && *op == 51),
            tangent_space: shader.expressions.iter().zip(&live).any(|((op, _), used)| {
                *used && (matches!(op, 48 | 83) || (*op == 42 && !program.world_space_normal))
            }) || matches!(attachment, 0 | 3 | 6)
                && program.normal_output.is_some()
                && !program.world_space_normal,
        };
        for (row, used) in program.instructions.iter().zip(&live) {
            if !used || row[0] != 12. || row[3] == 0. {
                continue;
            }
            let channel = row[3] as u8;
            if channel > 7 || f32::from(channel) != row[3] {
                return Err(format!("Invalid mesh UV {}", row[3]));
            }
            if result.extra_uv.contains(&channel) {
                continue;
            }
            let slot = result
                .extra_uv
                .iter_mut()
                .find(|c| **c == 0)
                .ok_or("Too many UV interpolants")?;
            *slot = channel;
        }
        result.separate_color =
            result.vertex_color && (result.tangent_space || result.extra_uv[0] != 0);
        result.separate_extra_uv =
            result.extra_uv[0] != 0 && (result.tangent_space || result.extra_uv[2] != 0);
        let mut slot = program.parameters.len();
        let slots = FMaterialSlots {
            bounds: result.object_bounds.then(|| {
                let s = slot;
                slot += 1;
                s
            }),
            world_to_clip: result.world_to_clip.then(|| {
                let s = slot;
                slot += 4;
                s
            }),
            view_size: result.view_size.then(|| {
                let s = slot;
                slot += 1;
                s
            }),
            world_to_local: result.world_to_local.then(|| {
                let s = slot;
                slot += 3;
                s
            }),
            local_to_world: result.local_to_world.then(|| {
                let s = slot;
                slot += 3;
                s
            }),
        };
        let _ = slot;
        if let Some(c) = slots.world_to_clip {
            result.expressions.push_str(&format!("ResolvedView.WorldToClip=float4x4(MaterialUniforms[{c}],MaterialUniforms[{c1}],MaterialUniforms[{c2}],MaterialUniforms[{c3}]);\n", c1 = c + 1, c2 = c + 2, c3 = c + 3));
        }
        if let Some(vs) = slots.view_size {
            result.expressions.push_str(&format!(
                "ResolvedView.ViewSizeAndInvSize=MaterialUniforms[{vs}];\nResolvedView.BufferSizeAndInvSize=MaterialUniforms[{vs}];\n"
            ));
        }
        let mut helpers = String::new();
        let mut emitted_helpers = std::collections::BTreeSet::new();
        let mut emitted_eye_helper = false;
        let mut emitted_noise_helper = false;
        let mut vec4_expr = vec![false; program.instructions.len()];
        let mut first_vec4 = std::collections::BTreeMap::new();
        for (i, &(op, [a, b, t])) in shader.expressions.iter().enumerate() {
            if !live[i] {
                continue;
            }
            let [_, x, y, z] = program.instructions[i];
            if ![x, y, z].iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid expression {i}"));
            }
            let position = if result.tangent_space
                || result.vertex_color
                || result.extra_uv[0] != 0
                || attachment >= 3
            {
                "SvPositionToResolvedTranslatedWorld(In.SvPosition)"
            } else {
                "Parameters.Position.xyz"
            };
            if let Some(rhs) = Self::emit_vec4_op(program, &vec4_expr, op, [a, b, t]) {
                vec4_expr[i] = true;
                result
                    .expressions
                    .push_str(&format!("float4 r4_{i}={rhs};\nfloat3 r{i}=r4_{i}.xyz;\n"));
                continue;
            }
            let expression = match op {
                0 => match program.parameter_slot(i) {
                    Some(slot) => format!("MaterialUniforms[{slot}].xyz"),
                    None => format!("float3({x:?},{y:?},{z:?})"),
                },
                41 => format!("normalize(-({position}))"),
                52 => format!(
                    "MaterialUniforms[{}].xyz",
                    slots.bounds.ok_or("Missing bounds slot")?
                ),
                53 => format!(
                    "MaterialUniforms[{}].www",
                    slots.bounds.ok_or("Missing bounds slot")?
                ),
                51 => format!(
                    "Parameters.{}.{}",
                    if result.separate_color {
                        "Color"
                    } else {
                        "Position"
                    },
                    ["rgb", "rrr", "ggg", "bbb", "aaa"][a]
                ),
                1 => format!("{position} + ResolvedView.Origin"),
                2 => "normalize(DecodeNormal(Parameters.Normal.xyz))".to_owned(),
                3 => format!("float3(r{a}[{b}],r{a}[{t}],r{a}[{b}])"),
                4 => format!("r{a}+r{b}"),
                5 => format!("r{a}-r{b}"),
                6 => format!("r{a}*r{b}"),
                7 => format!("r{a}/(max(abs(r{b}),1e-8)*(2*step(0,r{b})-1))"),
                21..=25 => {
                    let intrinsic =
                        ["ceil", "floor", "frac", "round", "trunc"][usize::from(op - 21)];
                    format!("{intrinsic}(r{a})")
                }
                8 => format!("abs(r{a})"),
                9 => format!("saturate(r{a})"),
                10 => format!("lerp(r{a},r{b},r{t})"),
                11 | 14 | 76..=79 => {
                    let index = z as usize;
                    if index as f32 != z || index >= program.textures.len() {
                        return Err(format!("Invalid texture at expression {i}"));
                    }
                    let binding = if let Some(id) = result.textures.iter().position(|&t| t == index)
                    {
                        id
                    } else {
                        let id = result.textures.len();
                        result.textures.push(index);
                        id
                    };
                    if op >= 76 {
                        let channel = op - 76;
                        format!(
                            "AntialiasedTextureMask(MaterialTexture{binding},MaterialSampler,r{a}.xy,{y:?},{channel}).xxx"
                        )
                    } else {
                        let channel = ["rgb", "rrr", "ggg", "bbb", "aaa"][b];
                        let sample = format!(
                            "Texture2DSample(MaterialTexture{binding},MaterialSampler,r{a}.xy)"
                        );
                        if op == 14 {
                            format!("UnpackNormalMap({sample}).{channel}")
                        } else {
                            format!("{sample}.{channel}")
                        }
                    }
                }
                12 => {
                    let uv = if z == 0. {
                        result.uses_uv = true;
                        "Parameters.UV".to_owned()
                    } else {
                        let src = if result.separate_extra_uv {
                            "Parameters.ExtraUV"
                        } else {
                            "Parameters.Position"
                        };
                        match result.extra_uv.iter().position(|&c| c == z as u8) {
                            Some(0) => format!("{src}.xy"),
                            Some(1) => format!("{src}.zw"),
                            Some(2) => "Parameters.ExtraUV1.xy".to_owned(),
                            Some(3) => "Parameters.ExtraUV1.zw".to_owned(),
                            Some(4) => "Parameters.ExtraUV2.xy".to_owned(),
                            Some(5) => "Parameters.ExtraUV2.zw".to_owned(),
                            _ => "Parameters.ExtraUV3.xy".to_owned(),
                        }
                    };
                    format!("float3({uv}*float2({x:?},{y:?}),0)")
                }
                13 => format!("dot({position},ResolvedView.Forward).xxx"),
                26 => format!(
                    "lerp(r{t}.xxx,1,pow(max(abs(1-max(0,dot(r{a},normalize(-({position}))))),1e-4),r{b}.x))"
                ),
                29 => {
                    let seconds = if x == 0. {
                        "ResolvedView.GameTime"
                    } else {
                        "ResolvedView.RealTime"
                    };
                    if y > 0. {
                        format!("fmod({seconds},{y:?}).xxx")
                    } else {
                        format!("{seconds}.xxx")
                    }
                }
                30 => format!("sin(r{a})"),
                31 => format!("cos(r{a})"),
                32 => format!("normalize(r{a})"),
                // Screen Y increases downward, opposite the positive view-space Y axis.
                36 | 47 => "ResolvedView.Origin".to_owned(),
                54 => format!("fmod(r{a},r{b})"),
                55 => format!("(r{a}.x>0?r{b}:r{t})"),
                56 => format!("min(r{a},r{b})"),
                57 => format!("max(r{a},r{b})"),
                58 => format!("cross(r{a},r{b})"),
                61 => format!("sign(r{a})"),
                62 => format!("length(r{a}).xxx"),
                60 if matches!(attachment, 5 | 6) => "float3(0,0,0)".to_owned(),
                60 => format!(
                    "SkyLightCubemap.SampleLevel(MaterialSampler,r{a},clamp(r{b}.x,0.0,1.0)*7.0).rgb"
                ),
                35 => format!(
                    "r{a}.x*normalize(ResolvedView.SVPositionToTranslatedWorld[0].xyz)-r{a}.y*normalize(ResolvedView.SVPositionToTranslatedWorld[1].xyz)+r{a}.z*ResolvedView.Forward"
                ),
                34 => format!("saturate((1-length(r{a})/max(r{b}.x,1e-5))/max(1-r{t}.x,1e-5)).xxx"),
                43 => format!("reflect(normalize({position}),normalize(r{a}))"),
                45 => format!("length(r{a}-r{b}).xxx"),
                48 => format!(
                    "mul(AssembleTangentToWorld(Parameters.Position.xyz,float4(DecodeNormal(Parameters.Normal.xyz),Parameters.Position.w)),r{a})"
                ),
                49 if attachment == 4 => {
                    result.expressions.push_str(&format!(
                        "float deviceZ{i}=OpaqueDepth.Load(int3(In.SvPosition.xy,0));\n"
                    ));
                    format!(
                        "r{a}*(deviceZ{i}>0?saturate(dot(SvPositionToResolvedTranslatedWorld(float4(In.SvPosition.xy,deviceZ{i},1))-({position}),ResolvedView.Forward)/max(r{b}.x,1e-5)):1)"
                    )
                }
                50 => format!("sqrt(r{a})"),
                33 => format!("pow(max(r{a},0.0),r{b})"),
                28 => format!("dot(r{a},r{b}).xxx"),
                27 => format!("min(max(r{a},r{b}),r{t})"),
                42 => {
                    if !result.tangent_space || program.world_space_normal {
                        format!("normalize(r{a})")
                    } else {
                        format!(
                            "normalize(mul(r{a}, AssembleTangentToWorld(Parameters.Position.xyz, float4(DecodeNormal(Parameters.Normal.xyz),Parameters.Position.w))))"
                        )
                    }
                }
                46 => "normalize(DecodeNormal(Parameters.Normal.xyz))".to_owned(),
                59 => {
                    let slot = slots.local_to_world.ok_or("Missing LocalToWorld slot")?;
                    format!(
                        "float3(dot(MaterialUniforms[{slot}],float4(r{a},0)),dot(MaterialUniforms[{s1}],float4(r{a},0)),dot(MaterialUniforms[{s2}],float4(r{a},0)))",
                        s1 = slot + 1,
                        s2 = slot + 2
                    )
                }
                80 => format!(
                    "RotateAboutAxis({},r{b},r{t})",
                    if vec4_expr.get(a).copied().unwrap_or(false) {
                        format!("r4_{a}")
                    } else {
                        format!("float4(r{a},0)")
                    }
                ),
                81 => format!("ddx(r{a})"),
                82 => format!("ddy(r{a})"),
                83 => {
                    let vec = if y != 0. {
                        format!("float3(0,0,r{a}.x)")
                    } else {
                        format!("r{a}")
                    };
                    format!(
                        "mul({vec},AssembleTangentToWorld(Parameters.Position.xyz,float4(DecodeNormal(Parameters.Normal.xyz),Parameters.Position.w)))"
                    )
                }
                84 => "float(ResolvedView.StateFrameIndexMod8).xxx".to_owned(),
                85 | 86 => {
                    let b = slots.bounds.ok_or("Missing object bounds slot")?;
                    let sign = if op == 85 { "-" } else { "+" };
                    format!("(MaterialUniforms[{b}].xyz{sign}MaterialUniforms[{b}].w)")
                }
                63 => {
                    let mut ctx = FCustomHlslContext {
                        helpers: &mut helpers,
                        emitted: &mut emitted_helpers,
                        textures: &mut result.textures,
                        vec4_expr: &vec4_expr,
                        first_vec4: &mut first_vec4,
                    };
                    let (val, vec4) =
                        Self::emit_custom_hlsl(program, &mut ctx, [i, x as usize, y as usize])?;
                    if let Some(rhs) = vec4 {
                        vec4_expr[i] = true;
                        result
                            .expressions
                            .push_str(&format!("float4 r4_{i}={rhs};\nfloat3 r{i}=r4_{i}.xyz;\n"));
                        continue;
                    }
                    val
                }
                64 => {
                    if x == 0. {
                        let vs = slots.view_size.ok_or("Missing view size slot")?;
                        format!("float3(In.SvPosition.xy*MaterialUniforms[{vs}].zw,0)")
                    } else {
                        "float3(In.SvPosition.xy,0)".to_owned()
                    }
                }
                65 => {
                    let vs = slots.view_size.ok_or("Missing view size slot")?;
                    if x == 0. {
                        format!("float3(MaterialUniforms[{vs}].xy,0)")
                    } else {
                        format!("float3(MaterialUniforms[{vs}].zw,0)")
                    }
                }
                66..=68 => {
                    let (val, vec4) = Self::emit_scene_hlsl(
                        &mut result.expressions,
                        i,
                        op,
                        [a, y as usize, z as usize],
                        y != 0.,
                        attachment,
                        slots.view_size,
                    )?;
                    if let Some(rhs) = vec4 {
                        vec4_expr[i] = true;
                        result
                            .expressions
                            .push_str(&format!("float4 r4_{i}={rhs};\nfloat3 r{i}=r4_{i}.xyz;\n"));
                        continue;
                    }
                    val
                }
                69 => Self::emit_transform_hlsl(
                    &mut result.expressions,
                    i,
                    a,
                    y as u8,
                    z as u8,
                    &slots,
                )?,
                70 => {
                    if vec4_expr.get(a).copied().unwrap_or(false) {
                        format!("r4_{a}.www")
                    } else if program.dims.get(a) == Some(&1) {
                        format!("r{a}.xxx")
                    } else {
                        "float3(0,0,0)".to_owned()
                    }
                }
                71 => {
                    let rhs = match z as u8 {
                        0 => format!("float4(r{a},r{b}.x)"),
                        1 => format!("float4(r{a}.xy,r{b}.xy)"),
                        _ => format!("float4(r{a}.x,r{b})"),
                    };
                    vec4_expr[i] = true;
                    result
                        .expressions
                        .push_str(&format!("float4 r4_{i}={rhs};\nfloat3 r{i}=r4_{i}.xyz;\n"));
                    continue;
                }
                72 => {
                    let yi = y as usize;
                    if yi == 0 {
                        vec4_expr[i] = true;
                        let src = if attachment == 8 {
                            "Parameters.DecalColor"
                        } else {
                            "float4(1,1,1,1)"
                        };
                        result
                            .expressions
                            .push_str(&format!("float4 r4_{i}={src};\nfloat3 r{i}=r4_{i}.xyz;\n"));
                        continue;
                    }
                    if attachment == 8 {
                        let c = ["x", "y", "z", "w"][(yi - 1).min(3)];
                        format!("Parameters.DecalColor.{c}.xxx")
                    } else {
                        "float3(1,1,1)".to_owned()
                    }
                }
                73 => {
                    if attachment == 8 {
                        "Parameters.DecalLifetimeOpacity.xxx".to_owned()
                    } else {
                        "float3(0,0,0)".to_owned()
                    }
                }
                74 => {
                    if attachment == 8 {
                        format!(
                            "float3(ComputeDecal{}(Parameters),0)",
                            if y as usize == 1 { "DDY" } else { "DDX" }
                        )
                    } else {
                        "float3(0,0,0)".to_owned()
                    }
                }
                75 => {
                    if attachment == 8 {
                        format!("ComputeDecalMipmapLevel(Parameters,r{a}.xy).xxx")
                    } else {
                        "float3(0,0,0)".to_owned()
                    }
                }
                87 => format!("step(r{a},r{b})"),
                88 => {
                    if !emitted_eye_helper {
                        helpers.push_str(EYE_ADAPTATION_HLSL);
                        emitted_eye_helper = true;
                    }
                    "EyeAdaptationLookup().xxx".to_owned()
                }
                89 => {
                    if !emitted_noise_helper {
                        helpers.push_str(super::noise::hlsl_noise_helpers());
                        emitted_noise_helper = true;
                    }
                    let noise = program
                        .noise_expressions
                        .get(z as usize)
                        .ok_or_else(|| format!("Missing noise expression {i}"))?;
                    super::noise::format_noise_call(noise, a, b)
                }
                90 => {
                    if !emitted_eye_helper {
                        helpers.push_str(EYE_ADAPTATION_HLSL);
                        emitted_eye_helper = true;
                    }
                    format!("EyeAdaptationInverseLookup(r{a},r{b}.x)")
                }
                91 => {
                    if program.two_sided {
                        format!("{}.xxx", Self::facing_sign(attachment))
                    } else {
                        "float3(1,1,1)".to_owned()
                    }
                }
                _ => return Ok(None),
            };
            result
                .expressions
                .push_str(&format!("float3 r{i}={expression};\n"));
        }
        let code = &mut result.expressions;
        if attachment == 8 {
            Self::decal_outputs(code, program, outputs, decal_outputs)?;
            if !helpers.is_empty() {
                result.expressions = format!("{helpers}// --- MAIN ---\n{}", result.expressions);
            }
            return Ok(Some(result));
        }
        if attachment == 7 {
            if program.blend != super::EBlendMode::Modulate {
                return Err("Non-modulating surface in modulation pass".into());
            }
            let color = program
                .emissive_output
                .map_or_else(|| "float3(0,0,0)".to_owned(), |r| format!("r{r}"));
            code.push_str(&format!("Out.MRT[0]=float4({color},1);\n"));
            if !helpers.is_empty() {
                result.expressions = format!("{helpers}// --- MAIN ---\n{}", result.expressions);
            }
            return Ok(Some(result));
        }
        if attachment == 9 {
            let color = program
                .emissive_output
                .map_or_else(|| "float3(0,0,0)".to_owned(), |r| format!("r{r}"));
            code.push_str(&format!("Out.MRT[0]=float4({color},1);\n"));
            if !helpers.is_empty() {
                result.expressions = format!("{helpers}// --- MAIN ---\n{}", result.expressions);
            }
            return Ok(Some(result));
        }
        if attachment == 4 {
            let color = program
                .emissive_output
                .map_or_else(|| "float3(0,0,0)".to_owned(), |r| format!("r{r}"));
            let opacity = program
                .opacity_output
                .map_or_else(|| "1.0".to_owned(), |r| format!("saturate(r{r}.x)"));
            let coverage = match program.blend {
                super::EBlendMode::Additive => "0.0",
                super::EBlendMode::Translucent => "coverage",
                _ => return Err("Opaque surface in translucent shader".to_owned()),
            };
            code.push_str(&format!(
                "float coverage={opacity};\nOut.MRT[0]=float4({color}*coverage,{coverage});\n"
            ));
            if !helpers.is_empty() {
                result.expressions = format!("{helpers}// --- MAIN ---\n{}", result.expressions);
            }
            return Ok(Some(result));
        }
        if let super::EBlendMode::Masked { clip } = program.blend {
            let value = program
                .opacity_output
                .map_or_else(|| "1.0".to_owned(), |r| format!("r{r}.x"));
            code.push_str(&format!("PixelMaterialInputs.OpacityMask={value};\n"));
            if attachment == 6 {
                code.push_str(&format!("CardMaskThreshold={clip:?};\n"));
            } else {
                code.push_str(&format!(
                    "clip(GetMaterialMaskInputRaw(PixelMaterialInputs)-({clip:?}));\n"
                ));
            }
        }
        if attachment == 5 {
            if matches!(
                program.blend,
                super::EBlendMode::Translucent | super::EBlendMode::Additive
            ) && let Some(r) = program.opacity_output
            {
                code.push_str(&format!("if(r{r}.x<=0)discard;\n"));
            }
            code.push_str("Out.MRT[0]=float4(In.SvPosition.z,0,0,0);\n");
            if let Some(pdo) = program.pixel_depth_offset {
                code.push_str(&format!(
                    "float3 pdoPos=SvPositionToResolvedTranslatedWorld(In.SvPosition)+ResolvedView.Origin+normalize(SvPositionToResolvedTranslatedWorld(In.SvPosition))*max(0.0,r{pdo}.x);\n\
                    float4 pdoClip=mul(float4(pdoPos,1.0),ResolvedView.WorldToClip);\n\
                    Out.Depth=min(saturate(pdoClip.z/max(pdoClip.w,1e-4)),In.SvPosition.z);\n"
                ));
            }
        }
        if matches!(attachment, 0 | 3 | 6) {
            let normal = program.normal_output.map_or_else(
                || "DecodeNormal(Parameters.Normal.xyz)".to_owned(),
                |r| format!("r{r}"),
            );
            let normal = if result.tangent_space
                && program.normal_output.is_some()
                && !program.world_space_normal
            {
                format!(
                    "mul({normal}, AssembleTangentToWorld(Parameters.Position.xyz, float4(DecodeNormal(Parameters.Normal.xyz),Parameters.Position.w)))"
                )
            } else {
                normal
            };
            if attachment == 6 {
                let normal = if program.world_space_normal {
                    normal
                } else {
                    format!("({normal}) * {}", Self::facing_sign(attachment))
                };
                Self::card_outputs(code, program, outputs, &normal)
                    .map_err(|e| format!("Translate Lumen card: {e}"))?;
                if !helpers.is_empty() {
                    result.expressions =
                        format!("{helpers}// --- MAIN ---\n{}", result.expressions);
                }
                return Ok(Some(result));
            }
            let normal = if program.world_space_normal {
                normal
            } else {
                format!("({normal}) * {}", Self::facing_sign(attachment))
            };
            code.push_str(&Self::encode_normal(&normal));
            if attachment == 3 {
                code.push_str("Out.MRT[5]=float4(round(Parameters.Normal.w),0,0,0);\n");
            }
        }
        if matches!(attachment, 1 | 3) {
            for (field, index, value) in outputs {
                if !value.is_finite() {
                    return Err(format!("Invalid {field} value"));
                }
                let expression = index.map_or_else(|| format!("{value:?}"), |i| format!("r{i}.x"));
                code.push_str(&format!("PixelMaterialInputs.{field}={expression};\n"));
            }
            let target = usize::from(attachment == 3);
            let model = program.shading_model.gbuffer_id();
            code.push_str("float noise=InterleavedGradientNoise(In.SvPosition.xy,View.StateFrameIndexMod8);\n");
            code.push_str("float specular=DitherXbits(GetMaterialSpecular(PixelMaterialInputs),noise,1.0/255.0);\n");
            code.push_str(&format!("Out.MRT[{target}]=float4(GetMaterialMetallic(PixelMaterialInputs), specular, GetMaterialRoughness(PixelMaterialInputs),{model}.0/255.0);\n"));
        }
        if matches!(attachment, 2 | 3) {
            let target = if attachment == 3 { 2 } else { 0 };
            let ao = program
                .ambient_occlusion
                .map_or_else(|| "1.0".to_owned(), |r| format!("r{r}.x"));
            code.push_str(&format!("PixelMaterialInputs.BaseColor=r{};\nPixelMaterialInputs.AmbientOcclusion={ao};\nOut.MRT[{target}]=float4(GetMaterialBaseColor(PixelMaterialInputs),GetMaterialAmbientOcclusion(PixelMaterialInputs));\n",program.color));
        }
        if attachment == 3 {
            let emissive = program
                .emissive_output
                .map_or_else(|| "float3(0,0,0)".into(), |r| format!("r{r}"));
            code.push_str(&format!("Out.MRT[3]=float4({emissive},1);\n"));
            let custom = program
                .custom_data0
                .map_or_else(|| "1.0".to_owned(), |r| format!("saturate(r{r}.x)"));
            if program.shading_model == super::EMaterialShadingModel::Hair {
                code.push_str(&format!("Out.MRT[4]=float4(UnitVectorToOctahedron(DecodeNormal(Out.MRT[0].xyz))*0.5+0.5,{custom},0);\n"));
            } else if let Some(scatter) = program.subsurface_output {
                let opacity = if program.shading_model == super::EMaterialShadingModel::Cloth {
                    custom
                } else {
                    program
                        .opacity_output
                        .map_or_else(|| "1.0".to_owned(), |i| format!("saturate(r{i}.x)"))
                };
                code.push_str(&format!(
                    "Out.MRT[4]=float4(sqrt(saturate(r{scatter})),{opacity});\n"
                ));
            } else {
                code.push_str("Out.MRT[4]=0;\n")
            }
            if let Some(pdo) = program.pixel_depth_offset {
                code.push_str(&format!(
                    "float3 pdoPos=SvPositionToResolvedTranslatedWorld(In.SvPosition)+ResolvedView.Origin+normalize(SvPositionToResolvedTranslatedWorld(In.SvPosition))*max(0.0,r{pdo}.x);\n\
                    float4 pdoClip=mul(float4(pdoPos,1.0),ResolvedView.WorldToClip);\n\
                    Out.Depth=min(saturate(pdoClip.z/max(pdoClip.w,1e-4)),In.SvPosition.z);\n"
                ));
            }
        }
        if !helpers.is_empty() {
            result.expressions = format!("{helpers}// --- MAIN ---\n{}", result.expressions);
        }
        Ok(Some(result))
    }
}

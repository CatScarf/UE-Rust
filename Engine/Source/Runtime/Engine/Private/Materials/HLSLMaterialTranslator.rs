use super::{FMaterialCompiler, FMaterialProgram, FMaterialShader};

pub struct FHLSLMaterialTranslator {
    pub expressions: String,
    pub textures: Vec<usize>,
    pub uses_uv: bool,
    pub tangent_space: bool,
    pub vertex_color: bool,
    pub extra_uv: [u8; 2],
    pub object_bounds: bool,
    pub sky_light: bool,
}

impl FHLSLMaterialTranslator {
    /// Encode the normalized interpolated result in the deferred normal attachment.
    pub fn encode_normal(normal: &str) -> String {
        format!("Out.MRT[0]=float4(EncodeNormal(normalize({normal})),0);\n")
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

    /// Walk backwards from the requested attachment, ignoring expressions used only by other passes.
    pub fn gbuffer(program: &FMaterialProgram, attachment: usize) -> Result<Option<Self>, String> {
        let shader = FMaterialShader::translate(program)
            .map_err(|e| format!("Validate material graph: {e}"))?;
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
                ]
                .into_iter()
                .flatten()
                {
                    live[output] = true;
                }
            }
            5 => {}
            4 | 7 => {
                if let Some(emission) = program.emissive_output {
                    live[emission] = true;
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
            }
        }
        let mut result = Self {
            expressions: String::new(),
            textures: Vec::new(),
            uses_uv: false,
            extra_uv: [0; 2],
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
                .any(|((op, _), used)| *used && matches!(op, 52 | 53)),
            vertex_color: shader
                .expressions
                .iter()
                .zip(&live)
                .any(|((op, _), used)| *used && *op == 51),
            tangent_space: shader
                .expressions
                .iter()
                .zip(&live)
                .any(|((op, _), used)| *used && *op == 48)
                || matches!(attachment, 0 | 3 | 6)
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
        if result.extra_uv[0] != 0 && (result.tangent_space || result.vertex_color) {
            return Err("Secondary UVs overlap the tangent or color interpolant".into());
        }
        if result.tangent_space && result.vertex_color {
            return Err("Vertex color and tangent frame require separate interpolants".into());
        }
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
            let expression = match op {
                0 => match program.parameter_slot(i) {
                    Some(slot) => format!("MaterialUniforms[{slot}].xyz"),
                    None => format!("float3({x:?},{y:?},{z:?})"),
                },
                41 => format!("normalize(-({position}))"),
                52 => format!("MaterialUniforms[{}].xyz", program.parameters.len()),
                53 => format!("MaterialUniforms[{}].www", program.parameters.len()),
                51 => format!(
                    "Parameters.Position.{}",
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
                11 | 14 => {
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
                12 => {
                    let uv = if z == 0. {
                        result.uses_uv = true;
                        "Parameters.UV"
                    } else if z as u8 == result.extra_uv[0] {
                        "Parameters.Position.xy"
                    } else {
                        "Parameters.Position.zw"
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
                _ => return Ok(None),
            };
            result
                .expressions
                .push_str(&format!("float3 r{i}={expression};\n"));
        }
        let code = &mut result.expressions;
        if attachment == 7 {
            if program.blend != super::EBlendMode::Modulate {
                return Err("Non-modulating surface in modulation pass".into());
            }
            let color = program
                .emissive_output
                .map_or_else(|| "float3(0,0,0)".to_owned(), |r| format!("r{r}"));
            code.push_str(&format!("Out.MRT[0]=float4({color},1);\n"));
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
                    format!(
                        "({normal}) * (LumenCardPass.PrimitiveDeterminantSign == 0 ? 1 : LumenCardPass.PrimitiveDeterminantSign * GetFloatFacingSign(In.bIsFrontFace))"
                    )
                };
                Self::card_outputs(code, program, outputs, &normal)
                    .map_err(|e| format!("Translate Lumen card: {e}"))?;
                return Ok(Some(result));
            }
            let normal = if program.world_space_normal {
                normal
            } else {
                format!(
                    "({normal}) * (ResolvedView.PrimitiveDeterminantSign == 0 ? 1 : ResolvedView.PrimitiveDeterminantSign * GetFloatFacingSign(In.bIsFrontFace))"
                )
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
        }
        Ok(Some(result))
    }
}

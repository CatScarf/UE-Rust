use super::{FMaterialCompiler, FMaterialProgram, FMaterialShader};

pub struct FHLSLMaterialTranslator {
    pub expressions: String,
    pub textures: Vec<usize>,
    pub uses_uv: bool,
    pub tangent_space: bool,
}

impl FHLSLMaterialTranslator {
    /// Encode the normalized interpolated result in the deferred normal attachment.
    pub fn encode_normal(normal: &str) -> String {
        format!("Out.MRT[0]=float4(EncodeNormal(normalize({normal})),0);\n")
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
            tangent_space: attachment == 0
                && program.normal_output.is_some()
                && !program.world_space_normal,
        };
        for (i, &(op, [a, b, t])) in shader.expressions.iter().enumerate() {
            if !live[i] {
                continue;
            }
            let [_, x, y, z] = program.instructions[i];
            if ![x, y, z].iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid expression {i}"));
            }
            let position = if result.tangent_space {
                "SvPositionToResolvedTranslatedWorld(In.SvPosition)"
            } else {
                "Parameters.Position.xyz"
            };
            let expression = match op {
                0 => format!("float3({x:?},{y:?},{z:?})"),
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
                    result.uses_uv = true;
                    format!("float3(Parameters.UV*float2({x:?},{y:?}),0)")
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
                28 => format!("dot(r{a},r{b}).xxx"),
                27 => format!("min(max(r{a},r{b}),r{t})"),
                _ => return Ok(None),
            };
            result
                .expressions
                .push_str(&format!("float3 r{i}={expression};\n"));
        }
        let code = &mut result.expressions;
        if let super::EBlendMode::Masked { clip } = program.blend {
            let value = program
                .opacity_output
                .map_or_else(|| "1.0".to_owned(), |r| format!("r{r}.x"));
            code.push_str(&format!("PixelMaterialInputs.OpacityMask={value};\nclip(GetMaterialMaskInputRaw(PixelMaterialInputs)-({clip:?}));\n"));
        }
        match attachment {
            0 => {
                let normal = program.normal_output.map_or_else(
                    || "DecodeNormal(Parameters.Normal.xyz)".to_owned(),
                    |r| format!("r{r}"),
                );
                let normal = if result.tangent_space {
                    format!(
                        "mul({normal}, AssembleTangentToWorld(Parameters.Position.xyz, float4(DecodeNormal(Parameters.Normal.xyz),Parameters.Position.w)))"
                    )
                } else {
                    normal
                };
                code.push_str(&Self::encode_normal(&normal));
            }
            1 => {
                for (field, index, value) in outputs {
                    if !value.is_finite() {
                        return Err(format!("Invalid {field} value"));
                    }
                    let expression =
                        index.map_or_else(|| format!("{value:?}"), |i| format!("r{i}.x"));
                    code.push_str(&format!("PixelMaterialInputs.{field}={expression};\n"));
                }
                code.push_str("Out.MRT[0]=float4(GetMaterialMetallic(PixelMaterialInputs), GetMaterialSpecular(PixelMaterialInputs), GetMaterialRoughness(PixelMaterialInputs),1.0/255.0);\n");
            }
            _ => {
                let ao = program
                    .ambient_occlusion
                    .map_or_else(|| "1.0".to_owned(), |r| format!("r{r}.x"));
                code.push_str(&format!("PixelMaterialInputs.BaseColor=r{};\nPixelMaterialInputs.AmbientOcclusion={ao};\nOut.MRT[0]=float4(GetMaterialBaseColor(PixelMaterialInputs),GetMaterialAmbientOcclusion(PixelMaterialInputs));\n",program.color));
            }
        }
        Ok(Some(result))
    }
}

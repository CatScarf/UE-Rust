use super::{FMaterialCompiler, FMaterialProgram, FMaterialShader};

pub struct FHLSLMaterialTranslator {
    pub expressions: String,
    pub textures: Vec<usize>,
    pub uses_uv: bool,
}

impl FHLSLMaterialTranslator {
    /// Walk backwards from the requested property, ignoring unrelated normal and scalar expressions.
    pub fn base_color(program: &FMaterialProgram) -> Result<Option<Self>, String> {
        let shader = FMaterialShader::translate(program)
            .map_err(|e| format!("Validate material graph: {e}"))?;
        let mut live = [false; 64];
        live[program.color] = true;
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
        };
        for (i, &(op, [a, b, t])) in shader.expressions.iter().enumerate() {
            if !live[i] {
                continue;
            }
            let [_, x, y, z] = program.instructions[i];
            if ![x, y, z].iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid expression {i}"));
            }
            let expression = match op {
                0 => format!("float3({x:?},{y:?},{z:?})"),
                1 => "Parameters.Position.xyz + ResolvedView.Origin".to_owned(),
                2 => "normalize(Parameters.Normal.xyz * 2.0 - 1.0)".to_owned(),
                3 => format!("float3(r{a}[{b}],r{a}[{t}],r{a}[{b}])"),
                4 => format!("r{a}+r{b}"),
                5 => format!("r{a}-r{b}"),
                6 => format!("r{a}*r{b}"),
                7 => format!("r{a}/(max(abs(r{b}),1e-8)*(2*step(0,r{b})-1))"),
                8 => format!("abs(r{a})"),
                9 => format!("saturate(r{a})"),
                10 => format!("lerp(r{a},r{b},r{t})"),
                11 => {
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
                    format!(
                        "Texture2DSample(MaterialTexture{binding},MaterialSampler,r{a}.xy).{channel}"
                    )
                }
                12 => {
                    result.uses_uv = true;
                    format!("float3(Parameters.UV*float2({x:?},{y:?}),0)")
                }
                13 => "dot(Parameters.Position.xyz,ResolvedView.Forward).xxx".to_owned(),
                _ => return Ok(None),
            };
            result
                .expressions
                .push_str(&format!("float3 r{i}={expression};\n"));
        }
        result.expressions.push_str(&format!(
            "PixelMaterialInputs.BaseColor=r{};\n",
            program.color
        ));
        Ok(Some(result))
    }
}

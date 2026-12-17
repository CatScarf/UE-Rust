use super::{FMaterialCompiler, FMaterialTexture, Pin, Scope};
use core_uobject::property::FPropertyTag as Tag;

pub struct FParticleMaterialProgram {
    pub instructions: Vec<[f32; 4]>,
    pub outputs: [f32; 4],
    pub cube: Option<FMaterialTexture>,
    pub textures: Vec<FMaterialTexture>,
    pub fade: Option<f32>,
    pub interpolate: bool,
}

impl FParticleMaterialProgram {
    /// Split the typed cube sampler from the packed two-dimensional resource indices.
    fn extract_cube(
        code: &mut [[f32; 4]],
        images: &mut Vec<super::uniform::FSourceTexture>,
    ) -> Result<Option<FMaterialTexture>, String> {
        let Some(slot) = images.iter().position(|image| image.cube) else {
            return Ok(None);
        };
        let cube = images.remove(slot);
        if images.iter().any(|image| image.cube) {
            return Err("Multiple cube samplers".into());
        }
        for row in code {
            if !matches!(row[0] as u8, 11 | 14 | 76..=79) {
                continue;
            }
            let index = row[3] as usize;
            if index == slot {
                if row[0] == 14. {
                    return Err("Cube normal sampler".into());
                }
                row[0] = 44.;
                row[3] = 0.;
            } else if index > slot {
                row[3] -= 1.
            }
        }
        cube.sprite_texture()
            .map(Some)
            .map_err(|e| format!("Cube faces: {e}"))
    }

    /// Lower particle-varying graphs without baking per-instance values into an atlas.
    pub(super) fn compile(
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        resolve: &super::Resolve<'_>,
    ) -> Result<Self, String> {
        let mut compiler = FMaterialCompiler::new(&[], resolve);
        compiler.sprite_uv = true;
        compiler.sprite_pixel = true;
        let mut fade = None;
        for (key, color) in [
            ("Normal", true),
            ("EmissiveColor", true),
            ("Opacity", false),
            ("Refraction", false),
        ] {
            let Some(tag) = fields.iter().find(|f| f.name == key) else {
                continue;
            };
            let mut pin = if key == "Normal" && !Pin::tagged(scope.package) {
                Pin::package_header(
                    scope.package,
                    &mut ue_core::archive::FArchive::new(tag.data),
                )
            } else {
                Pin::from_package(scope.package, tag.data, Some(color))
            }
            .map_err(|e| format!("Particle {key}: {e}"))?;
            if pin.expression == 0 {
                continue;
            }
            if key == "Opacity" {
                let node = scope
                    .package
                    .exports
                    .get((pin.expression - 1) as usize)
                    .ok_or("Missing particle opacity expression")?;
                if scope
                    .package
                    .object(node.class)
                    .map_err(|e| format!("Opacity type: {e}"))?
                    == "MaterialExpressionDepthFade"
                {
                    let properties = Tag::read(scope.bytes, scope.package, node)
                        .map_err(|e| format!("Depth fade properties: {e}"))?;
                    if properties.iter().any(|p| p.name == "FadeDistance") {
                        return Err("Varying depth fade distance".into());
                    }
                    let distance = properties
                        .iter()
                        .find(|p| p.name == "FadeDistanceDefault")
                        .map(|p| super::Value::components::<1>(p.data))
                        .transpose()
                        .map_err(|e| format!("Depth fade constant: {e}"))?
                        .unwrap_or([100.])[0];
                    fade = Some(distance.max(0.0001));
                    pin = FMaterialCompiler::pin(scope.package, &properties, "InOpacity")
                        .map_err(|e| format!("Incoming opacity: {e}"))?;
                }
            }
            let reg = compiler
                .emit(scope, pin, 0)
                .map_err(|e| format!("Particle {key} graph: {e}"))?;
            match key {
                "EmissiveColor" => compiler.program.emissive_output = Some(reg),
                "Normal" => compiler.program.normal_output = Some(reg),
                "Opacity" => compiler.program.opacity_output = Some(reg),
                _ => compiler.program.refraction_output = Some(reg),
            }
        }
        compiler.program.color = compiler
            .program
            .emissive_output
            .or(compiler.program.normal_output)
            .ok_or("No sprite color or distortion normal")?;
        let interpolate = compiler.sub_uv_blend == Some(true);
        let mut images = Vec::new();
        let mut program = compiler
            .finish(Some(&mut images))
            .map_err(|e| format!("Particle registers: {e}"))?;
        let cube = Self::extract_cube(&mut program.instructions, &mut images)
            .map_err(|e| format!("Particle cube binding: {e}"))?;
        if program.instructions.len() > 64 || images.is_empty() || images.len() > 6 {
            return Err(format!(
                "Unsupported sprite program: {} instructions and {} textures",
                program.instructions.len(),
                images.len()
            ));
        }
        for row in &program.instructions {
            if !matches!(row[0] as u8,0|3..=12|14|21..=25|27..=29|32..=34|37..=47) {
                return Err(format!("Unsupported sprite opcode {}", row[0]));
            }
        }
        let outputs = [
            program.emissive_output,
            program.opacity_output,
            program.normal_output,
            program.refraction_output,
        ]
        .map(|r| r.map_or(0., |n| (n + 1) as f32));
        let textures = images
            .into_iter()
            .map(|image| image.sprite_texture())
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Sprite resources: {e}"))?;
        Ok(Self {
            instructions: program.instructions,
            outputs,
            textures,
            cube,
            fade,
            interpolate,
        })
    }
}

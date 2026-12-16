use super::{EBlendMode, FMaterialCompiler, FMaterialInputs, Pin, Scope};
use super::{Resolve, UMaterialInstance, Value, uniform};
use core_uobject::package::FPackage;
use ue_core::{
    color::FLinearColor,
    thumbnail::{EThumbnailPayload, FObjectThumbnail},
};

impl<'a> FMaterialCompiler<'a> {
    /// Compile color and coverage together so both channels reuse shared texture samples.
    pub(crate) fn ui_brush(
        bytes: &[u8],
        package: &FPackage,
        instances: &'a [UMaterialInstance],
        resolve: &'a Resolve<'a>,
    ) -> Result<FObjectThumbnail, String> {
        let mut compiler = Self::new(instances, resolve);
        let blend = EBlendMode::read(bytes, package).map_err(|e| format!("UI blend: {e}"))?;
        if matches!(blend, EBlendMode::Additive | EBlendMode::Modulate) {
            return Err("UI material requires destination blending".into());
        }
        compiler.program.blend = blend;
        let scope = Scope {
            bytes,
            package,
            args: Default::default(),
        };
        let fields =
            FMaterialInputs::fields(bytes, package).map_err(|e| format!("UI outputs: {e}"))?;
        let color = fields
            .iter()
            .find(|t| t.name == "EmissiveColor")
            .ok_or("Missing UI final color")?;
        let pin = Pin::from_package(package, color.data, Some(true))
            .map_err(|e| format!("UI color input: {e}"))?;
        compiler.program.color = match pin.constant {
            Some(Value::Vector([r, g, b, _])) => compiler.push(0, [r, g, b]),
            _ => compiler.emit(&scope, pin, 0),
        }
        .map_err(|e| format!("UI color expression: {e}"))?;
        for tag in fields
            .iter()
            .filter(|t| matches!(t.name.as_str(), "Opacity" | "OpacityMask"))
        {
            compiler
                .optical_input(&scope, tag)
                .map_err(|e| format!("UI alpha: {e}"))?;
        }
        let mut textures = Vec::new();
        let program = compiler
            .finish(Some(&mut textures))
            .map_err(|e| format!("UI graph: {e}"))?;
        FSlateMaterial::new(program, textures)
            .map_err(|e| format!("UI bindings: {e}"))?
            .rasterize()
            .map_err(|e| format!("UI bake: {e}"))
    }
}

struct FSlateMaterial {
    ops: Vec<uniform::FExpression>,
    textures: Vec<uniform::FSourceTexture>,
    color: usize,
    opacity: Option<usize>,
    blend: EBlendMode,
}

impl FSlateMaterial {
    /// Reject view-dependent nodes before allocating the raster cache.
    fn new(
        program: super::FMaterialProgram,
        textures: Vec<uniform::FSourceTexture>,
    ) -> Result<Self, String> {
        let count = program.instructions.len();
        if program.color >= count || program.opacity_output.is_some_and(|r| r >= count) {
            return Err("Invalid UI output register".into());
        }
        let ops = program
            .instructions
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                uniform::FExpression::link(row, i, textures.len())
                    .map_err(|e| format!("Brush instruction {i}: {e}"))
            })
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Brush code: {e}"))?;
        Ok(Self {
            ops,
            textures,
            color: program.color,
            opacity: program.opacity_output,
            blend: program.blend,
        })
    }

    /// Evaluate a material once at each texel center, retaining straight alpha for Slate.
    fn rasterize(self) -> Result<FObjectThumbnail, String> {
        let [width, height] = self.textures.iter().fold([1, 1], |[w, h], texture| {
            let [x, y] = texture.extent();
            [w.max(x), h.max(y)]
        });
        let size = width
            .checked_mul(height)
            .filter(|n| *n <= 1 << 26)
            .ok_or("Excessive brush extent")?;
        let mut compressed = Vec::with_capacity(size * 4);
        let mut registers = vec![[0.; 3]; self.ops.len()];
        for y in 0..height {
            for x in 0..width {
                let uv = [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ];
                for (i, op) in self.ops.iter().enumerate() {
                    registers[i] = op.evaluate(&registers[..i], &self.textures, uv);
                }
                let [r, g, b] = registers[self.color];
                let coverage = self.opacity.map_or(1., |index| registers[index][0]);
                if ![r, g, b, coverage].iter().all(|v| v.is_finite()) {
                    return Err(format!("Invalid UI output at {x},{y}"));
                }
                let alpha = match self.blend {
                    EBlendMode::Masked { clip } => f32::from(u8::from(coverage >= clip)),
                    EBlendMode::Opaque => 1.,
                    _ => coverage,
                };
                compressed.extend_from_slice(&FLinearColor([r, g, b, alpha]).to_bgra());
            }
        }
        Ok(FObjectThumbnail {
            width,
            height,
            encoding: EThumbnailPayload::Bgra8,
            swap_red_blue: false,
            compressed,
        })
    }
}

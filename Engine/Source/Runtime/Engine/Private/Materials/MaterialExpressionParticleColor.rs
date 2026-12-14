use super::{FMaterialCompiler, FMaterialInputs, FMaterialTexture, Pin, Value};
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

#[derive(PartialEq, Eq, Copy, Clone)]
enum Factor {
    Uniform,
    Rgb,
    Alpha,
}

enum Expression {
    Constant(f32),
    Uv([f32; 2]),
    Channel(usize, usize),
    OneMinus(usize),
    Multiply(usize, usize),
    Lerp(usize, usize, usize),
    Clamp(usize, f32, f32),
    Sphere(usize, usize, usize, usize),
}

struct Node {
    factor: Factor,
    expression: Expression,
}

pub struct FParticleSpriteMaterial {
    program: Vec<Node>,
    emissive: usize,
    opacity: usize,
}

impl FParticleSpriteMaterial {
    /// Verify the particle blend contract before factoring out the interpolated vertex color.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing sprite material")?;
        let settings =
            Tag::read(bytes, package, asset).map_err(|e| format!("Read sprite material: {e}"))?;
        for (key, expected) in [
            ("BlendMode", "BLEND_Additive"),
            ("ShadingModel", "MSM_Unlit"),
        ] {
            let field = FMaterialCompiler::field(&settings, key)
                .map_err(|e| format!("Sprite {key}: {e}"))?;
            let value = package
                .names
                .resolve(&mut FArchive::new(field.data))
                .map_err(|e| format!("Read sprite {key}: {e}"))?;
            if !value.ends_with(expected) {
                return Err(format!("Unsupported {key} {value}"));
            }
        }
        let fields = FMaterialInputs::fields(bytes, package)
            .map_err(|e| format!("Read sprite roots: {e}"))?;
        let mut material = Self {
            program: Vec::new(),
            emissive: 0,
            opacity: 0,
        };
        let mut root = |name: &str, factor: Factor| -> Result<usize, String> {
            let tag = FMaterialCompiler::field(&fields, name)
                .map_err(|e| format!("Sprite field {name}: {e}"))?;
            let pin = Pin::read_versioned(
                tag.data,
                factor == Factor::Rgb,
                package.summary.fortnite_main,
            )
            .map_err(|e| format!("Sprite pin {name}: {e}"))?;
            let index = material
                .compile(bytes, package, pin, 0)
                .map_err(|e| format!("Compile {name}: {e}"))?;
            if material.program[index].factor != factor {
                return Err(format!("Cannot factor particle color out of {name}"));
            }
            Ok(index)
        };
        let emissive =
            root("EmissiveColor", Factor::Rgb).map_err(|e| format!("Sprite emission: {e}"))?;
        let opacity = root("Opacity", Factor::Alpha).map_err(|e| format!("Sprite opacity: {e}"))?;
        material.emissive = emissive;
        material.opacity = opacity;
        Ok(material)
    }

    /// Preserve the source graph's component dependencies in a postorder UV program.
    fn compile(
        &mut self,
        bytes: &[u8],
        p: &FPackage,
        pin: Pin,
        depth: usize,
    ) -> Result<usize, String> {
        if depth >= 32 || self.program.len() >= 256 || pin.expression <= 0 {
            return Err("Invalid sprite graph link or expansion limit".into());
        }
        let export = p
            .exports
            .get(pin.expression as usize - 1)
            .ok_or("Missing particle expression")?;
        let class = p
            .object(export.class)
            .map_err(|e| format!("Particle expression type: {e}"))?;
        let kind = class
            .strip_prefix("MaterialExpression")
            .ok_or("Expected material expression")?;
        let fields = Tag::read(bytes, p, export).map_err(|e| format!("Sprite {kind}: {e}"))?;
        let scalar = |name: &str, default: f32| -> Result<f32, String> {
            let Some(tag) = fields.iter().find(|t| t.name == name) else {
                return Ok(default);
            };
            let value = Value::components::<1>(tag.data)
                .map_err(|e| format!("Read {kind}.{name}: {e}"))?[0];
            if !value.is_finite() {
                return Err(format!("Invalid {kind}.{name}"));
            }
            Ok(value)
        };
        let input = |this: &mut Self, name: &str| -> Result<usize, String> {
            let link = FMaterialCompiler::pin(p, &fields, name)
                .map_err(|e| format!("Read {kind}.{name}: {e}"))?;
            this.compile(bytes, p, link, depth + 1)
                .map_err(|e| format!("Compile {kind}.{name}: {e}"))
        };
        use Expression as Op;
        let (factor, expression) = match (kind, pin.output) {
            ("ParticleColor", 0) => (Factor::Rgb, Op::Constant(1.)),
            ("ParticleColor", 4) => (Factor::Alpha, Op::Constant(1.)),
            ("TwoSidedSign", 0) => (Factor::Uniform, Op::Constant(1.)),
            ("Constant", 0) | ("ScalarParameter", 0) => {
                let key = if kind == "Constant" {
                    "R"
                } else {
                    "DefaultValue"
                };
                (
                    Factor::Uniform,
                    Op::Constant(scalar(key, 0.).map_err(|e| format!("Sprite scalar: {e}"))?),
                )
            }
            ("ComponentMask", 0) => {
                let a = input(self, "Input").map_err(|e| format!("Mask input: {e}"))?;
                let enabled = |key: &str| fields.iter().any(|f| f.name == key && f.flags & 16 != 0);
                let channel = match [enabled("R"), enabled("G"), enabled("B"), enabled("A")] {
                    [true, false, false, false] => 0,
                    [false, true, false, false] => 1,
                    mask => return Err(format!("Unsupported sprite mask {mask:?}")),
                };
                (self.program[a].factor, Op::Channel(a, channel))
            }
            ("OneMinus", 0) => {
                let a = input(self, "Input").map_err(|e| format!("Inverse input: {e}"))?;
                if self.program[a].factor != Factor::Uniform {
                    return Err("Non-uniform sprite inverse".into());
                }
                (Factor::Uniform, Op::OneMinus(a))
            }
            ("TextureCoordinate", 0) => {
                if fields.iter().any(|f| {
                    matches!(
                        f.name.as_str(),
                        "CoordinateIndex" | "UnMirrorU" | "UnMirrorV"
                    )
                }) {
                    return Err("Alternate sprite coordinates".into());
                }
                (
                    Factor::Uniform,
                    Op::Uv([
                        scalar("UTiling", 1.).map_err(|e| format!("Sprite U: {e}"))?,
                        scalar("VTiling", 1.).map_err(|e| format!("Sprite V: {e}"))?,
                    ]),
                )
            }
            ("Multiply", 0) => {
                let mut operand = |key: &str| -> Result<usize, String> {
                    if fields.iter().any(|t| t.name == key) {
                        return input(self, key).map_err(|e| format!("Product: {e}"));
                    }
                    let constant = scalar(&format!("Const{key}"), if key == "A" { 0. } else { 1. })
                        .map_err(|e| format!("Product scalar: {e}"))?;
                    self.program.push(Node {
                        factor: Factor::Uniform,
                        expression: Op::Constant(constant),
                    });
                    Ok(self.program.len() - 1)
                };
                let a = operand("A").map_err(|e| format!("Product A: {e}"))?;
                let b = operand("B").map_err(|e| format!("Product B: {e}"))?;
                let factor = match (self.program[a].factor, self.program[b].factor) {
                    (Factor::Uniform, f) | (f, Factor::Uniform) => f,
                    _ => return Err("Nonlinear particle product".into()),
                };
                (factor, Op::Multiply(a, b))
            }
            ("LinearInterpolate", 0) => {
                let a = input(self, "A").map_err(|e| format!("Lerp A: {e}"))?;
                let b = input(self, "B").map_err(|e| format!("Lerp B: {e}"))?;
                let alpha = input(self, "Alpha").map_err(|e| format!("Lerp weight: {e}"))?;
                if self.program[a].factor != self.program[b].factor
                    || self.program[alpha].factor != Factor::Uniform
                {
                    return Err("Nonlinear particle lerp".into());
                }
                (self.program[a].factor, Op::Lerp(a, b, alpha))
            }
            ("Clamp", 0) => {
                let a = input(self, "Input").map_err(|e| format!("Clamp input: {e}"))?;
                let min = scalar("MinDefault", 0.).map_err(|e| format!("Clamp low: {e}"))?;
                let max = scalar("MaxDefault", 1.).map_err(|e| format!("Clamp high: {e}"))?;
                if min > max
                    || self.program[a].factor != Factor::Uniform
                    || fields
                        .iter()
                        .any(|t| matches!(t.name.as_str(), "Min" | "Max" | "ClampMode"))
                {
                    return Err("Unsupported sprite clamp".into());
                }
                (Factor::Uniform, Op::Clamp(a, min, max))
            }
            ("SphereMask", 0) => {
                let a = input(self, "A").map_err(|e| format!("Mask A: {e}"))?;
                let b = input(self, "B").map_err(|e| format!("Mask B: {e}"))?;
                let r = input(self, "Radius").map_err(|e| format!("Mask radius: {e}"))?;
                let h = input(self, "Hardness").map_err(|e| format!("Mask hardness: {e}"))?;
                if [a, b, r, h]
                    .iter()
                    .any(|&i| self.program[i].factor != Factor::Uniform)
                {
                    return Err("Particle-dependent mask".into());
                }
                (Factor::Uniform, Op::Sphere(a, b, r, h))
            }
            _ => return Err(format!("Unsupported sprite {kind} output {}", pin.output)),
        };
        self.program.push(Node { factor, expression });
        Ok(self.program.len() - 1)
    }

    /// Evaluate the UV-dependent part of the camera-facing material at a texel center.
    fn sample(&self, uv: [f32; 2], values: &mut [[f32; 2]]) -> [f32; 2] {
        use Expression as Op;
        for (i, node) in self.program.iter().enumerate() {
            values[i] = match node.expression {
                Op::Constant(c) => [c; 2],
                Op::Channel(a, i) => [values[a][i]; 2],
                Op::OneMinus(a) => values[a].map(|v| 1. - v),
                Op::Uv(scale) => std::array::from_fn(|j| uv[j] * scale[j]),
                Op::Multiply(a, b) => std::array::from_fn(|j| values[a][j] * values[b][j]),
                Op::Lerp(a, b, w) => std::array::from_fn(|j| {
                    values[a][j] + (values[b][j] - values[a][j]) * values[w][j]
                }),
                Op::Clamp(a, min, max) => values[a].map(|c| c.clamp(min, max)),
                Op::Sphere(a, b, r, h) => {
                    let x = values[a][0] - values[b][0];
                    let y = values[a][1] - values[b][1];
                    let distance = (x * x + y * y).sqrt() / values[r][0].max(1e-5);
                    [((1. - distance) / (1. - values[h][0]).max(1e-5)).clamp(0., 1.); 2]
                }
            }
        }
        [values[self.emissive][0], values[self.opacity][0]]
    }

    /// Build the resident texture pyramid for the projected sprite footprint.
    pub fn bake(&self, side: usize) -> Result<FMaterialTexture, String> {
        if !side.is_power_of_two() || side > 2048 {
            return Err(format!("Invalid sprite extent {side}"));
        }
        let mut values = vec![[0.; 2]; self.program.len()];
        let mut pixels = Vec::with_capacity(side * side);
        for i in 0..side * side {
            let uv = [i % side, i / side].map(|v| (v as f32 + 0.5) / side as f32);
            let sample = self.sample(uv, &mut values);
            if !sample.iter().all(|v| v.is_finite()) {
                return Err("Nonfinite sprite sample".into());
            }
            let [c, a] = sample.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
            pixels.push([c, c, c, a]);
        }
        super::FMaterialVertexColors::compress(side, side, &pixels)
            .map_err(|e| format!("Sprite mip levels: {e}"))
    }
}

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
    Uniform(usize),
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
    pub pixel: Option<super::FParticleMaterialProgram>,
    uniform: Vec<super::FMaterialVertexColors>,
    pub translucent: bool,
    pub sub_uv: Option<bool>,
    pub lighting: Option<f32>,
    pub depth_fade: Option<f32>,
    program: Vec<Node>,
    emissive: usize,
    opacity: usize,
}

impl FParticleSpriteMaterial {
    /// Verify the particle blend contract before factoring out the interpolated vertex color.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        Self::read_mounted(bytes, package, &|path| {
            Err(format!("No content mount for {path}"))
        })
        .map_err(|e| format!("Local sprite graph: {e}"))
    }

    /// Resolve material functions and texture dependencies from the owning project mounts.
    pub fn read_mounted(
        bytes: &[u8],
        package: &FPackage,
        resolve: &super::Resolve<'_>,
    ) -> Result<Self, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing sprite material")?;
        let settings =
            Tag::read(bytes, package, asset).map_err(|e| format!("Read sprite material: {e}"))?;
        let setting = |key: &str| -> Result<String, String> {
            let field = FMaterialCompiler::field(&settings, key)
                .map_err(|e| format!("Sprite {key}: {e}"))?;
            package
                .names
                .resolve(&mut FArchive::new(field.data))
                .map(|s| s.rsplit("::").next().unwrap_or(&s).to_owned())
                .map_err(|e| format!("Sprite {key}: {e}"))
        };
        let translucent = match setting("BlendMode")
            .map_err(|e| format!("Particle blend: {e}"))?
            .as_str()
        {
            "BLEND_Additive" => false,
            "BLEND_Translucent" => true,
            other => return Err(format!("Unsupported particle blend {other}")),
        };
        let key = if settings.iter().any(|s| s.name == "LightingModel") {
            "LightingModel"
        } else {
            "ShadingModel"
        };
        let model = if settings.iter().any(|s| s.name == key) {
            setting(key).map_err(|e| format!("Particle shading: {e}"))?
        } else {
            "MSM_DefaultLit".to_owned()
        };
        let lit = match model.as_str() {
            "MLM_Unlit" | "MSM_Unlit" => false,
            "MLM_DefaultLit" | "MSM_DefaultLit" if translucent => true,
            _ => return Err(format!("Unsupported particle lighting {model}")),
        };
        let lighting = if lit {
            let mode = if settings
                .iter()
                .any(|f| f.name == "TranslucencyLightingMode")
            {
                setting("TranslucencyLightingMode")
                    .map_err(|e| format!("Translucency lighting: {e}"))?
            } else {
                "TLM_VolumetricNonDirectional".to_owned()
            };
            Some(match mode.as_str() {
                "TLM_VolumetricNonDirectional" | "TLM_VolumetricPerVertexNonDirectional" => 0.,
                "TLM_VolumetricDirectional" | "TLM_VolumetricPerVertexDirectional" => {
                    let intensity = settings
                        .iter()
                        .find(|f| f.name == "TranslucencyDirectionalLightingIntensity")
                        .map(|tag| Value::components::<1>(tag.data))
                        .transpose()
                        .map_err(|e| format!("Sprite directional intensity: {e}"))?
                        .unwrap_or([1.])[0];
                    if !intensity.is_finite() {
                        return Err("Invalid sprite directional intensity".into());
                    }
                    intensity
                }
                _ => return Err(format!("Unsupported sprite translucency lighting {mode}")),
            })
        } else {
            None
        };

        let fields = FMaterialInputs::fields(bytes, package)
            .map_err(|e| format!("Read sprite roots: {e}"))?;
        let mut material = Self {
            translucent,
            lighting,
            sub_uv: None,
            depth_fade: None,
            uniform: Vec::new(),
            pixel: None,
            program: Vec::new(),
            emissive: 0,
            opacity: 0,
        };
        if !lit
            && package.exports.iter().any(|e| {
                matches!(
                    package.object(e.class),
                    Ok("MaterialExpressionDynamicParameter"
                        | "MaterialExpressionReflectionVectorWS")
                )
            })
        {
            let scope = super::Scope {
                bytes,
                package,
                args: Default::default(),
            };
            let program = super::FParticleMaterialProgram::compile(&scope, &fields, resolve)
                .map_err(|e| format!("Dynamic sprite: {e}"))?;
            material.sub_uv = Some(program.interpolate);
            material.depth_fade = program.fade;
            material.pixel = Some(program);
            return Ok(material);
        }
        let mut root = |name: &str, factor: Factor| -> Result<usize, String> {
            let tag = FMaterialCompiler::field(&fields, name)
                .map_err(|e| format!("Sprite field {name}: {e}"))?;
            let pin = Pin::from_package(package, tag.data, Some(factor == Factor::Rgb))
                .map_err(|e| format!("Sprite pin {name}: {e}"))?;
            let index = material
                .compile(bytes, package, pin, 0, resolve)
                .map_err(|e| format!("Compile {name}: {e}"))?;
            if factor == Factor::Rgb && material.depth_fade.is_some() {
                return Err("Depth fade requires a scalar opacity output".into());
            }
            if material.program[index].factor != factor {
                return Err(format!("Cannot factor particle color out of {name}"));
            }
            Ok(index)
        };
        let emissive = root(if lit { "BaseColor" } else { "EmissiveColor" }, Factor::Rgb)
            .map_err(|e| format!("Sprite emission: {e}"))?;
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
        resolve: &super::Resolve<'_>,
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
            this.compile(bytes, p, link, depth + 1, resolve)
                .map_err(|e| format!("Compile {kind}.{name}: {e}"))
        };
        use Expression as Op;
        let (factor, expression) = match (kind, pin.output) {
            ("DepthFade", 0) => {
                if self.depth_fade.is_some() || depth != 0 {
                    return Err("Depth fade must terminate particle opacity".into());
                }
                if let Some(t) = fields.iter().find(|f| f.name == "FadeDistance")
                    && Pin::from_package(p, t.data, None)
                        .map_err(|e| format!("Depth fade link: {e}"))?
                        .expression
                        != 0
                {
                    return Err("Varying particle fade distance".into());
                }
                let distance = scalar("FadeDistanceDefault", 100.)
                    .map_err(|e| format!("Depth fade distance: {e}"))?;
                self.depth_fade = Some(distance.max(0.0001));
                return input(self, "InOpacity").map_err(|e| format!("Depth fade opacity: {e}"));
            }
            (
                "Power"
                | "ParticleSubUV"
                | "TextureSample"
                | "MaterialFunctionCall"
                | "Add"
                | "Subtract"
                | "Divide",
                _,
            ) => {
                let scope = super::Scope {
                    bytes,
                    package: p,
                    args: Default::default(),
                };
                let mut compiler = FMaterialCompiler::new(&[], resolve);
                compiler.sprite_uv = true;
                compiler.program.color = compiler
                    .emit(&scope, pin, 0)
                    .map_err(|e| format!("Particle UV {kind}: {e}"))?;
                if let Some(blend) = compiler.sub_uv_blend
                    && self.sub_uv.replace(blend).is_some_and(|old| old != blend)
                {
                    return Err(
                        "Particle color and opacity require different SubUV blending".into(),
                    );
                }
                let mut images = Vec::new();
                let program = compiler
                    .finish(Some(&mut images))
                    .map_err(|e| format!("Link particle UV: {e}"))?;
                let index = self.uniform.len();
                self.uniform.push(
                    super::FMaterialVertexColors::link(program, images)
                        .map_err(|e| format!("Particle texture code: {e}"))?,
                );
                (Factor::Uniform, Op::Uniform(index))
            }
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
                // Alpha modulation is bounded in the sprite stream and normalized texture.
                if self.program[a].factor == Factor::Alpha
                    && min == 0.
                    && max == 1.
                    && !fields
                        .iter()
                        .any(|t| matches!(t.name.as_str(), "Min" | "Max" | "ClampMode"))
                {
                    return Ok(a);
                }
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
    fn sample(
        &self,
        uv: [f32; 2],
        values: &mut [[f32; 3]],
        scratch: &mut [[f32; 3]; 64],
    ) -> [f32; 4] {
        use Expression as Op;
        for (i, node) in self.program.iter().enumerate() {
            values[i] = match node.expression {
                Op::Uniform(index) => self.uniform[index].texel(uv, scratch),
                Op::Constant(c) => [c; 3],
                Op::Channel(a, i) => [values[a][i]; 3],
                Op::OneMinus(a) => values[a].map(|v| 1. - v),
                Op::Uv(scale) => [uv[0] * scale[0], uv[1] * scale[1], 0.],
                Op::Multiply(a, b) => std::array::from_fn(|j| values[a][j] * values[b][j]),
                Op::Lerp(a, b, w) => std::array::from_fn(|j| {
                    values[a][j] + (values[b][j] - values[a][j]) * values[w][j]
                }),
                Op::Clamp(a, min, max) => values[a].map(|c| c.clamp(min, max)),
                Op::Sphere(a, b, r, h) => {
                    let x = values[a][0] - values[b][0];
                    let y = values[a][1] - values[b][1];
                    let distance = (x * x + y * y).sqrt() / values[r][0].max(1e-5);
                    [((1. - distance) / (1. - values[h][0]).max(1e-5)).clamp(0., 1.); 3]
                }
            }
        }
        let [r, g, b] = values[self.emissive];
        [r, g, b, values[self.opacity][0]]
    }

    /// Build the resident texture pyramid for the projected sprite footprint.
    pub fn bake(&self, side: usize) -> Result<FMaterialTexture, String> {
        if self.pixel.is_some() {
            return Err("Particle parameters require pixel evaluation".into());
        }
        if !side.is_power_of_two() || side > 2048 {
            return Err(format!("Invalid sprite extent {side}"));
        }
        let mut scratch = [[0.; 3]; 64];
        let mut values = vec![[0.; 3]; self.program.len()];
        let mut pixels = Vec::with_capacity(side * side);
        for i in 0..side * side {
            let uv = [i % side, i / side].map(|v| (v as f32 + 0.5) / side as f32);
            let sample = self.sample(uv, &mut values, &mut scratch);
            if !sample.iter().all(|v| v.is_finite()) {
                return Err("Nonfinite sprite sample".into());
            }
            let rgba = sample.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
            pixels.push(rgba);
        }
        super::FMaterialVertexColors::compress(side, side, &pixels)
            .map_err(|e| format!("Sprite mip levels: {e}"))
    }
}

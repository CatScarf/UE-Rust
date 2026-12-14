use super::{
    FMaterialCompiler, Pin, Resolve, Scope, Tag, UMaterialInstance, Value, uniform::FExpression,
};
use ue_core::archive::FArchive;

type Vector = [f32; 3];

#[derive(Clone)]
enum FPositionOp {
    Math(FExpression),
    World,
    Relative,
    Object,
    FirstPerson,
    Length(usize),
    Sign(usize),
    Sphere(usize, usize, usize),
}

#[derive(Clone)]
struct FPositionProgram {
    ops: Vec<FPositionOp>,
    output: usize,
    kernel: Option<FPositionKernel>,
}

#[derive(Clone)]
enum FPositionKernel {
    CameraCut {
        base: f32,
        radius: f32,
    },
    ObjectBlend {
        base: f32,
        offset: Vector,
        radius: f32,
        softness: f32,
    },
}

impl FPositionKernel {
    /// Fuse radial projection and clip chains only when their inputs are uniform after instance binding.
    fn compile(ops: &[FPositionOp], output: usize) -> Option<Self> {
        use FExpression::{Arithmetic, Constant, Lerp};
        use FPositionOp::{Length, Math, Sign, Sphere};
        let constant = |i: usize| match ops[i] {
            Math(Constant(v)) => Some(v),
            _ => None,
        };
        match ops[output] {
            Math(Lerp(a, b, t)) if matches!(ops[t], FPositionOp::FirstPerson) => {
                let Sign(s) = ops[b] else { return None };
                let Math(Arithmetic(5, l, r)) = ops[s] else {
                    return None;
                };
                let Length(input) = ops[l] else { return None };
                if !matches!(ops[input], FPositionOp::Relative) {
                    return None;
                }
                Some(Self::CameraCut {
                    base: constant(a)?[0],
                    radius: constant(r)?[0],
                })
            }
            Math(Arithmetic(5, a, b)) => {
                let Sphere(delta, r, h) = ops[b] else {
                    return None;
                };
                let Math(Arithmetic(5, center, w)) = ops[delta] else {
                    return None;
                };
                let Math(Arithmetic(4, object, offset)) = ops[center] else {
                    return None;
                };
                if !matches!(ops[object], FPositionOp::Object)
                    || !matches!(ops[w], FPositionOp::World)
                {
                    return None;
                }
                Some(Self::ObjectBlend {
                    base: constant(a)?[0],
                    offset: constant(offset)?,
                    radius: constant(r)?[0].max(1e-5),
                    softness: (1. - constant(h)?[0]).max(1e-5),
                })
            }
            _ => None,
        }
    }

    /// Preserve the expression order at exact zero and at the radial boundary.
    fn sample(&self, position: Vector, object: Vector, view: Vector, first: bool) -> f32 {
        match *self {
            Self::CameraCut { base, radius } => {
                let d = length(position) - radius;
                let sign = if d == 0. { 0. } else { d.signum() };
                base + f32::from(first) * (sign - base)
            }
            Self::ObjectBlend {
                base,
                offset,
                radius,
                softness,
            } => {
                let delta = std::array::from_fn(|i| {
                    (object[i] + view[i] + offset[i]) - (position[i] + view[i])
                });
                base - ((1. - length(delta) / radius) / softness).clamp(0., 1.)
            }
        }
    }
}

impl FPositionProgram {
    /// Link a generated material output without assigning position opcodes to the surface shader.
    fn link(
        compiler: &mut FMaterialCompiler<'_>,
        scope: &Scope<'_>,
        pin: Pin,
    ) -> Result<Self, String> {
        compiler.spatial = true;
        compiler.program.instructions.clear();
        compiler.remaining = 1024;
        let output = if let Some(Value::Scalar(value)) = pin.constant {
            compiler.push(0, [value; 3])
        } else {
            compiler.emit(scope, pin, 0)
        }
        .map_err(|e| format!("Position expression: {e}"))?;
        let rows = &compiler.program.instructions;
        if rows.len() > 64 || output >= rows.len() {
            return Err("Invalid position register table".into());
        }
        let mut ops = Vec::with_capacity(rows.len());
        for (i, &row) in rows.iter().enumerate() {
            let [op, x, y, z] = row;
            let [a, b, c] = [x, y, z].map(|v| v as usize);
            let op = match op as u8 {
                1 => FPositionOp::World,
                15 if a < i => FPositionOp::Length(a),
                16 if a < i => FPositionOp::Sign(a),
                17 => FPositionOp::Object,
                18 => FPositionOp::FirstPerson,
                19 => FPositionOp::Relative,
                20 if a < i && b < i && c < i => FPositionOp::Sphere(a, b, c),
                12 => return Err("Position expression requires mesh coordinates".into()),
                _ => FPositionOp::Math(
                    FExpression::link(row, i, 0).map_err(|e| format!("Position register: {e}"))?,
                ),
            };
            ops.push(op);
        }
        let kernel = FPositionKernel::compile(&ops, output);
        Ok(Self {
            ops,
            output,
            kernel,
        })
    }

    /// Evaluate spatial math with object and vertex positions translated by the same view origin.
    fn evaluate(&self, position: Vector, object: Vector, view: Vector, first: bool) -> f32 {
        if let Some(kernel) = &self.kernel {
            return kernel.sample(position, object, view, first);
        }
        let mut r = [[0.; 3]; 64];
        for (i, op) in self.ops.iter().enumerate() {
            let result = match *op {
                FPositionOp::World => std::array::from_fn(|i| position[i] + view[i]),
                FPositionOp::Object => std::array::from_fn(|i| object[i] + view[i]),
                FPositionOp::Relative => position,
                FPositionOp::FirstPerson => [f32::from(first); 3],
                FPositionOp::Math(ref op) => op.evaluate(&r[..i], &[], [0.; 2]),
                FPositionOp::Length(a) => [length(r[a]); 3],
                FPositionOp::Sign(a) => r[a].map(|v| if v == 0. { 0. } else { v.signum() }),
                FPositionOp::Sphere(a, b, c) => {
                    let ratio = length(r[a]) / r[b][0].max(1e-5);
                    let softness = (1. - r[c][0]).max(1e-5);
                    [((1. - ratio) / softness).clamp(0., 1.); 3]
                }
            };
            r[i] = result
        }
        r[self.output][0]
    }
}

/// Measure a spatial offset in world units.
fn length([x, y, z]: Vector) -> f32 {
    (x * x + y * y + z * z).sqrt()
}

#[derive(Clone, Default)]
pub struct FFirstPersonMaterial {
    alpha: Option<FPositionProgram>,
    mask: Option<FPositionProgram>,
    threshold: f32,
}

impl FFirstPersonMaterial {
    /// Locate the connected custom output or its authored constant when disconnected.
    fn interpolation(
        scope: &Scope<'_>,
        compiler: &mut FMaterialCompiler<'_>,
    ) -> Result<Option<FPositionProgram>, String> {
        let pkg = scope.package;
        for export in &pkg.exports {
            if pkg
                .object(export.class)
                .map_err(|e| format!("Output class: {e}"))?
                != "MaterialExpressionFirstPersonOutput"
            {
                continue;
            }
            let tags = Tag::read(scope.bytes, pkg, export)
                .map_err(|e| format!("First person output: {e}"))?;
            let pin = tags
                .iter()
                .find(|f| f.name == "FirstPersonInterpolationAlpha")
                .map(|f| Pin::link(f.data))
                .transpose()
                .map_err(|e| format!("First person pin: {e}"))?;
            if let Some(p) = pin.filter(|p| p.expression != 0) {
                return FPositionProgram::link(compiler, scope, p)
                    .map(Some)
                    .map_err(|e| format!("Interpolation: {e}"));
            }
            let value = Self::scalar(&tags, "ConstFirstPersonInterpolationAlpha", 1.)
                .map_err(|e| format!("Interpolation default: {e}"))?;
            return Ok(Some(FPositionProgram {
                ops: vec![FPositionOp::Math(FExpression::Constant([value; 3]))],
                output: 0,
                kernel: None,
            }));
        }
        Ok(None)
    }

    /// Read a native scalar property with its class default.
    fn scalar(fields: &[Tag<'_>], key: &str, default: f32) -> Result<f32, String> {
        let Some(field) = fields.iter().find(|f| f.name == key) else {
            return Ok(default);
        };
        let [value] = Value::components(field.data).map_err(|e| format!("Read {key}: {e}"))?;
        Ok(value)
    }

    /// Bind the mask only for a masked surface, retaining the original clip threshold.
    fn opacity(
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        compiler: &mut FMaterialCompiler<'_>,
    ) -> Result<Option<(FPositionProgram, f32)>, String> {
        let pkg = scope.package;
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material asset")?;
        let tags =
            Tag::read(scope.bytes, pkg, asset).map_err(|e| format!("Material flags: {e}"))?;
        let Some(blend) = tags.iter().find(|t| t.name == "BlendMode") else {
            return Ok(None);
        };
        let mode = pkg
            .names
            .resolve(&mut FArchive::new(blend.data))
            .map_err(|e| format!("Blend mode: {e}"))?;
        if mode != "BLEND_Masked" {
            return Ok(None);
        }
        let threshold = Self::scalar(&tags, "OpacityMaskClipValue", 0.3333)
            .map_err(|e| format!("Opacity reference: {e}"))?;
        let Some(field) = fields.iter().find(|t| t.name == "OpacityMask") else {
            return Ok(None);
        };
        let pin = Pin::read_versioned(field.data, false, pkg.summary.fortnite_main)
            .map_err(|e| format!("Opacity link: {e}"))?;
        if pin.expression == 0 && pin.constant.is_none() {
            return Ok(None);
        }
        let code = FPositionProgram::link(compiler, scope, pin)
            .map_err(|e| format!("Opacity expression: {e}"))?;
        Ok(Some((code, threshold)))
    }

    /// Keep independent attribute diagnostics so a missing mask cannot discard the surface color.
    pub(super) fn compile<'a>(
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        instances: &'a [UMaterialInstance],
        resolve: &'a Resolve<'a>,
    ) -> Self {
        let mut compiler = FMaterialCompiler::new(instances, resolve);
        let mut result = Self::default();
        match Self::interpolation(scope, &mut compiler) {
            Ok(program) => result.alpha = program,
            Err(error) => {
                tracing::warn!(%error,material=%scope.package.summary.name,"Unable to bind first-person interpolation")
            }
        }
        match Self::opacity(scope, fields, &mut compiler) {
            Ok(Some((program, threshold))) => {
                result.mask = Some(program);
                result.threshold = threshold
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error,material=%scope.package.summary.name,"Unable to bind spatial opacity mask")
            }
        }
        result
    }

    /// Return the material's clamped blend between ordinary and first-person projection.
    pub fn interpolation_alpha(&self, relative: Vector, object: Vector, view: Vector) -> f32 {
        self.alpha.as_ref().map_or(1., |program| {
            program.evaluate(relative, object, view, true).clamp(0., 1.)
        })
    }

    /// Check whether the surface requires evaluation of spatial opacity.
    pub fn masked(&self) -> bool {
        self.mask.is_some()
    }

    /// Test an interpolated point against the material's opacity reference.
    pub fn visible(&self, relative: Vector, object: Vector, view: Vector, first: bool) -> bool {
        self.mask
            .as_ref()
            .is_none_or(|program| program.evaluate(relative, object, view, first) >= self.threshold)
    }
}

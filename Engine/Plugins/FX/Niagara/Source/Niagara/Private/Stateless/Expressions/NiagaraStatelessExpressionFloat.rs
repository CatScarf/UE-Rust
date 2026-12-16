use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;

const UE_SMALL_NUMBER: f32 = 1.0e-8;

/// Stateless float expression AST matching UE `FNiagaraStatelessExpressionFloat*`.
#[derive(Clone, Debug, PartialEq)]
pub enum FNiagaraStatelessExpressionFloat {
    Constant(f32),
    Binding {
        name: String,
        parameter_offset_bytes: usize,
    },
    Add(Box<Self>, Box<Self>),
    Subtract(Box<Self>, Box<Self>),
    Multiply(Box<Self>, Box<Self>),
    Divide(Box<Self>, Box<Self>),
}

impl Default for FNiagaraStatelessExpressionFloat {
    /// Construct a zero float constant expression.
    fn default() -> Self {
        Self::Constant(0.0)
    }
}

impl FNiagaraStatelessExpressionFloat {
    /// Return true when this expression has no runtime parameter bindings (`IsConstant`).
    pub fn is_constant(&self) -> bool {
        match self {
            Self::Constant(_) => true,
            Self::Binding { .. } => false,
            Self::Add(a, b) | Self::Subtract(a, b) | Self::Multiply(a, b) | Self::Divide(a, b) => {
                a.is_constant() && b.is_constant()
            }
        }
    }

    /// Constant-fold or resolve renderer binding byte offsets matching `Build`.
    pub fn build(&self, build_context: &mut FNiagaraStatelessEmitterDataBuildContext) -> Self {
        if self.is_constant() {
            return Self::Constant(self.evaluate(&[]));
        }
        match self {
            Self::Constant(v) => Self::Constant(*v),
            Self::Binding { name, .. } => {
                let var = FNiagaraVariableBase {
                    name: name.clone(),
                    type_name: "Float".to_string(),
                    ..Default::default()
                };
                let word_offset = build_context.add_renderer_binding(&var, &[]).max(0) as usize;
                Self::Binding {
                    name: name.clone(),
                    parameter_offset_bytes: word_offset * 4,
                }
            }
            Self::Add(a, b) => Self::Add(
                Box::new(a.build(build_context)),
                Box::new(b.build(build_context)),
            ),
            Self::Subtract(a, b) => Self::Subtract(
                Box::new(a.build(build_context)),
                Box::new(b.build(build_context)),
            ),
            Self::Multiply(a, b) => Self::Multiply(
                Box::new(a.build(build_context)),
                Box::new(b.build(build_context)),
            ),
            Self::Divide(a, b) => Self::Divide(
                Box::new(a.build(build_context)),
                Box::new(b.build(build_context)),
            ),
        }
    }

    /// Evaluate expression against raw parameter store bytes matching `EvaluateInternal`.
    pub fn evaluate(&self, param_bytes: &[u8]) -> f32 {
        match self {
            Self::Constant(v) => *v,
            Self::Binding {
                parameter_offset_bytes,
                ..
            } => read_f32(param_bytes, *parameter_offset_bytes),
            Self::Add(a, b) => a.evaluate(param_bytes) + b.evaluate(param_bytes),
            Self::Subtract(a, b) => a.evaluate(param_bytes) - b.evaluate(param_bytes),
            Self::Multiply(a, b) => a.evaluate(param_bytes) * b.evaluate(param_bytes),
            Self::Divide(a, b) => {
                let av = a.evaluate(param_bytes);
                let bv = b.evaluate(param_bytes);
                if bv.abs() > UE_SMALL_NUMBER {
                    av / bv
                } else {
                    0.0
                }
            }
        }
    }
}

/// Read little-endian `f32` at `offset`, returning `0.0` if out of bounds.
pub(crate) fn read_f32(bytes: &[u8], offset: usize) -> f32 {
    bytes
        .get(offset..offset + 4)
        .map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

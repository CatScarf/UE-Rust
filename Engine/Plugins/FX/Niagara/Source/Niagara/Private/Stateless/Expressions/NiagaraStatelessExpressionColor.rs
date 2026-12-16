use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;
use crate::niagara_stateless_expression_float::read_f32;

const UE_SMALL_NUMBER: f32 = 1.0e-8;

/// Stateless linear color expression AST matching UE `FNiagaraStatelessExpressionColor*`.
#[derive(Clone, Debug, PartialEq)]
pub enum FNiagaraStatelessExpressionColor {
    Constant([f32; 4]),
    Binding {
        name: String,
        parameter_offset_bytes: usize,
    },
    FromFloatBinding {
        name: String,
        parameter_offset_bytes: usize,
    },
    Add(Box<Self>, Box<Self>),
    Subtract(Box<Self>, Box<Self>),
    Multiply(Box<Self>, Box<Self>),
    Divide(Box<Self>, Box<Self>),
}

impl Default for FNiagaraStatelessExpressionColor {
    /// Construct a zero linear color constant expression.
    fn default() -> Self {
        Self::Constant([0.0; 4])
    }
}

impl FNiagaraStatelessExpressionColor {
    /// Return true when this expression has no runtime parameter bindings (`IsConstant`).
    pub fn is_constant(&self) -> bool {
        match self {
            Self::Constant(_) => true,
            Self::Binding { .. } | Self::FromFloatBinding { .. } => false,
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
                    type_name: "Color".to_string(),
                    ..Default::default()
                };
                let word_offset = build_context.add_renderer_binding(&var, &[]).max(0) as usize;
                Self::Binding {
                    name: name.clone(),
                    parameter_offset_bytes: word_offset * 4,
                }
            }
            Self::FromFloatBinding { name, .. } => {
                let var = FNiagaraVariableBase {
                    name: name.clone(),
                    type_name: "Float".to_string(),
                    ..Default::default()
                };
                let word_offset = build_context.add_renderer_binding(&var, &[]).max(0) as usize;
                Self::FromFloatBinding {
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
    pub fn evaluate(&self, param_bytes: &[u8]) -> [f32; 4] {
        match self {
            Self::Constant(v) => *v,
            Self::Binding {
                parameter_offset_bytes,
                ..
            } => [
                read_f32(param_bytes, *parameter_offset_bytes),
                read_f32(param_bytes, *parameter_offset_bytes + 4),
                read_f32(param_bytes, *parameter_offset_bytes + 8),
                read_f32(param_bytes, *parameter_offset_bytes + 12),
            ],
            Self::FromFloatBinding {
                parameter_offset_bytes,
                ..
            } => {
                let v = read_f32(param_bytes, *parameter_offset_bytes);
                [v, v, v, v]
            }
            Self::Add(a, b) => {
                let av = a.evaluate(param_bytes);
                let bv = b.evaluate(param_bytes);
                [av[0] + bv[0], av[1] + bv[1], av[2] + bv[2], av[3] + bv[3]]
            }
            Self::Subtract(a, b) => {
                let av = a.evaluate(param_bytes);
                let bv = b.evaluate(param_bytes);
                [av[0] - bv[0], av[1] - bv[1], av[2] - bv[2], av[3] - bv[3]]
            }
            Self::Multiply(a, b) => {
                let av = a.evaluate(param_bytes);
                let bv = b.evaluate(param_bytes);
                [av[0] * bv[0], av[1] * bv[1], av[2] * bv[2], av[3] * bv[3]]
            }
            Self::Divide(a, b) => {
                let av = a.evaluate(param_bytes);
                let bv = b.evaluate(param_bytes);
                [
                    if bv[0].abs() > UE_SMALL_NUMBER {
                        av[0] / bv[0]
                    } else {
                        0.0
                    },
                    if bv[1].abs() > UE_SMALL_NUMBER {
                        av[1] / bv[1]
                    } else {
                        0.0
                    },
                    if bv[2].abs() > UE_SMALL_NUMBER {
                        av[2] / bv[2]
                    } else {
                        0.0
                    },
                    if bv[3].abs() > UE_SMALL_NUMBER {
                        av[3] / bv[3]
                    } else {
                        0.0
                    },
                ]
            }
        }
    }
}

use crate::compiled_data::FNiagaraVariableBase;

/// Recursive stateless expression AST node matching UE `FNiagaraStatelessExpression`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FNiagaraStatelessExpressionNode {
    Constant {
        output_type: String,
    },
    Binding {
        output_type: String,
        binding_name: String,
    },
    Composite {
        output_type: String,
        children: Vec<FNiagaraStatelessExpressionNode>,
    },
}

impl FNiagaraStatelessExpressionNode {
    /// Return output Niagara type definition string matching `GetOutputTypeDef`.
    pub fn output_type(&self) -> &str {
        match self {
            Self::Constant { output_type }
            | Self::Binding { output_type, .. }
            | Self::Composite { output_type, .. } => output_type,
        }
    }

    /// Visit every parameter binding recursively matching `FNiagaraStatelessExpression::ForEachBinding`.
    pub fn for_each_binding<F>(&self, visitor: &mut F)
    where
        F: FnMut(FNiagaraVariableBase),
    {
        match self {
            Self::Constant { .. } => {}
            Self::Binding {
                output_type,
                binding_name,
            } => {
                visitor(FNiagaraVariableBase {
                    name: binding_name.clone(),
                    type_name: output_type.clone(),
                    layout_info: Default::default(),
                });
            }
            Self::Composite { children, .. } => {
                for child in children {
                    child.for_each_binding(visitor);
                }
            }
        }
    }

    /// Rename every matching binding leaf recursively (`FNiagaraStatelessExpression::ReplaceBindingName`).
    pub fn replace_binding_name(&mut self, old_name: &str, new_name: &str) -> usize {
        match self {
            Self::Constant { .. } => 0,
            Self::Binding { binding_name, .. } => {
                if binding_name == old_name {
                    *binding_name = new_name.to_string();
                    1
                } else {
                    0
                }
            }
            Self::Composite { children, .. } => children
                .iter_mut()
                .map(|c| c.replace_binding_name(old_name, new_name))
                .sum(),
        }
    }
}

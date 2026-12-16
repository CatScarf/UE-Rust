use std::collections::BTreeSet;

use crate::compiled_data::FNiagaraVariableBase;

/// Parameter binding kind discovered during reflection walk (`ENiagaraParameterBindingKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraParameterBindingKind {
    ParameterBinding,
    UserParameterBinding,
    VariableAttributeBinding,
    VariableDataInterfaceBinding,
    BindingInterface,
    ScriptVariableBinding,
    Distribution,
    DistributionExpression,
}

/// Distribution evaluation mode matching `ENiagaraDistributionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraParamRefDistributionMode {
    #[default]
    Constant,
    Binding,
    Expression,
}

/// Options controlling recursive reference traversal (`FNiagaraParameterReferenceWalkOptions`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterReferenceWalkOptions {
    pub follow_sub_objects: bool,
}

/// Discovered parameter reference yielded to visitors (`FNiagaraParameterReference`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraParameterReference {
    pub owner_object_id: Option<u64>,
    pub parameter: FNiagaraVariableBase,
    pub aliased_parameter: Option<FNiagaraVariableBase>,
    pub kind: ENiagaraParameterBindingKind,
}

/// Typed property node traversed by `FNiagaraParameterReferenceWalk`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FNiagaraRefPropertyValue {
    ParameterBinding {
        resolved: FNiagaraVariableBase,
        aliased: FNiagaraVariableBase,
    },
    UserParameterBinding(FNiagaraVariableBase),
    VariableAttributeBinding(FNiagaraVariableBase),
    VariableDataInterfaceBinding(FNiagaraVariableBase),
    BindingInterface {
        resolved: FNiagaraVariableBase,
        aliased: FNiagaraVariableBase,
    },
    ScriptVariableBinding(String),
    Distribution {
        mode: ENiagaraParamRefDistributionMode,
        parameter_binding: FNiagaraVariableBase,
        expression_bindings: Vec<FNiagaraVariableBase>,
    },
    NestedStruct(Vec<FNiagaraRefPropertyValue>),
    Array(Vec<FNiagaraRefPropertyValue>),
    Optional(Option<Box<FNiagaraRefPropertyValue>>),
    SubObjectRef {
        object_id: u64,
        in_root_outer: bool,
    },
}

/// Reflected object container holding properties for `FNiagaraParameterReferenceWalk`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraRefObjectGraph {
    pub objects: Vec<(u64, Vec<FNiagaraRefPropertyValue>)>,
}

impl FNiagaraRefObjectGraph {
    /// Look up properties for an object ID.
    pub fn find_object(&self, object_id: u64) -> Option<&[FNiagaraRefPropertyValue]> {
        self.objects
            .iter()
            .find(|(id, _)| *id == object_id)
            .map(|(_, props)| props.as_slice())
    }
}

/// Walker enumerating all Niagara parameter references matching `FNiagaraParameterReferenceWalk`.
pub struct FNiagaraParameterReferenceWalk;

impl FNiagaraParameterReferenceWalk {
    /// Visit every parameter reference reachable from `root_object_id` (`ForEachReference` object overload).
    pub fn for_each_reference_in_object<F>(
        graph: &FNiagaraRefObjectGraph,
        root_object_id: u64,
        options: FNiagaraParameterReferenceWalkOptions,
        mut visitor: F,
    ) where
        F: FnMut(FNiagaraParameterReference),
    {
        let mut visited = BTreeSet::new();
        visited.insert(root_object_id);
        if let Some(props) = graph.find_object(root_object_id) {
            for prop in props {
                walk_property(
                    graph,
                    prop,
                    Some(root_object_id),
                    options,
                    &mut visited,
                    &mut visitor,
                );
            }
        }
    }

    /// Visit every parameter reference inside a standalone struct property list (`ForEachReference` struct overload).
    pub fn for_each_reference_in_struct<F>(
        properties: &[FNiagaraRefPropertyValue],
        options: FNiagaraParameterReferenceWalkOptions,
        mut visitor: F,
    ) where
        F: FnMut(FNiagaraParameterReference),
    {
        let empty_graph = FNiagaraRefObjectGraph::default();
        let mut visited = BTreeSet::new();
        for prop in properties {
            walk_property(
                &empty_graph,
                prop,
                None,
                options,
                &mut visited,
                &mut visitor,
            );
        }
    }
}

/// Recursively visit one property node matching `NiagaraParameterReferencesPrivate::WalkProperty`.
fn walk_property<F>(
    graph: &FNiagaraRefObjectGraph,
    prop: &FNiagaraRefPropertyValue,
    owner_id: Option<u64>,
    options: FNiagaraParameterReferenceWalkOptions,
    visited: &mut BTreeSet<u64>,
    visitor: &mut F,
) where
    F: FnMut(FNiagaraParameterReference),
{
    match prop {
        FNiagaraRefPropertyValue::ParameterBinding { resolved, aliased } => {
            visitor(FNiagaraParameterReference {
                owner_object_id: owner_id,
                parameter: resolved.clone(),
                aliased_parameter: Some(aliased.clone()),
                kind: ENiagaraParameterBindingKind::ParameterBinding,
            });
        }
        FNiagaraRefPropertyValue::UserParameterBinding(var) => {
            visitor(FNiagaraParameterReference {
                owner_object_id: owner_id,
                parameter: var.clone(),
                aliased_parameter: None,
                kind: ENiagaraParameterBindingKind::UserParameterBinding,
            });
        }
        FNiagaraRefPropertyValue::VariableAttributeBinding(var) => {
            visitor(FNiagaraParameterReference {
                owner_object_id: owner_id,
                parameter: var.clone(),
                aliased_parameter: None,
                kind: ENiagaraParameterBindingKind::VariableAttributeBinding,
            });
        }
        FNiagaraRefPropertyValue::VariableDataInterfaceBinding(var) => {
            visitor(FNiagaraParameterReference {
                owner_object_id: owner_id,
                parameter: var.clone(),
                aliased_parameter: None,
                kind: ENiagaraParameterBindingKind::VariableDataInterfaceBinding,
            });
        }
        FNiagaraRefPropertyValue::BindingInterface { resolved, aliased } => {
            visitor(FNiagaraParameterReference {
                owner_object_id: owner_id,
                parameter: resolved.clone(),
                aliased_parameter: Some(aliased.clone()),
                kind: ENiagaraParameterBindingKind::BindingInterface,
            });
        }
        FNiagaraRefPropertyValue::ScriptVariableBinding(name) => {
            visitor(FNiagaraParameterReference {
                owner_object_id: owner_id,
                parameter: FNiagaraVariableBase {
                    name: name.clone(),
                    ..Default::default()
                },
                aliased_parameter: None,
                kind: ENiagaraParameterBindingKind::ScriptVariableBinding,
            });
        }
        FNiagaraRefPropertyValue::Distribution {
            mode,
            parameter_binding,
            expression_bindings,
        } => match mode {
            ENiagaraParamRefDistributionMode::Constant => {}
            ENiagaraParamRefDistributionMode::Binding => {
                visitor(FNiagaraParameterReference {
                    owner_object_id: owner_id,
                    parameter: parameter_binding.clone(),
                    aliased_parameter: None,
                    kind: ENiagaraParameterBindingKind::Distribution,
                });
            }
            ENiagaraParamRefDistributionMode::Expression => {
                for expr_param in expression_bindings {
                    visitor(FNiagaraParameterReference {
                        owner_object_id: owner_id,
                        parameter: expr_param.clone(),
                        aliased_parameter: None,
                        kind: ENiagaraParameterBindingKind::DistributionExpression,
                    });
                }
            }
        },
        FNiagaraRefPropertyValue::NestedStruct(children)
        | FNiagaraRefPropertyValue::Array(children) => {
            for child in children {
                walk_property(graph, child, owner_id, options, visited, visitor);
            }
        }
        FNiagaraRefPropertyValue::Optional(Some(inner)) => {
            walk_property(graph, inner, owner_id, options, visited, visitor);
        }
        FNiagaraRefPropertyValue::Optional(None) => {}
        FNiagaraRefPropertyValue::SubObjectRef {
            object_id,
            in_root_outer,
        } => {
            if options.follow_sub_objects
                && *in_root_outer
                && visited.insert(*object_id)
                && let Some(sub_props) = graph.find_object(*object_id)
            {
                for sub_prop in sub_props {
                    walk_property(graph, sub_prop, Some(*object_id), options, visited, visitor);
                }
            }
        }
    }
}

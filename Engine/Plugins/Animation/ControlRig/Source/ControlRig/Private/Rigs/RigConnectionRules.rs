use crate::rig_hierarchy_defines::{
    ERigElementResolveState, ERigElementType, FRigElementKey, FRigElementResolveResult,
    persistent_name_hash,
};

/// Serialized rule wrapper matching UE 6 FRigConnectionRuleStash.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FRigConnectionRuleStash {
    pub script_struct_path: String,
    pub exported_text: String,
}

impl FRigConnectionRuleStash {
    /// Return true when a valid script struct path is present.
    pub fn is_valid(&self) -> bool {
        !self.script_struct_path.is_empty()
    }

    /// Compute a persistent hash over struct path and exported text.
    pub fn hash_value(&self) -> u32 {
        persistent_name_hash(&self.script_struct_path)
            .wrapping_mul(31)
            .wrapping_add(persistent_name_hash(&self.exported_text))
    }
}

/// Candidate element context passed into connection rules matching UE 6 FRigConnectionRuleInput.
#[derive(Debug, Default, Clone)]
pub struct FRigConnectionRuleInput {
    pub target_key: FRigElementKey,
    pub target_tags: Vec<String>,
    pub target_parent_keys: Vec<FRigElementKey>,
    pub resolved_primary_key: Option<FRigElementKey>,
}

/// Static enum representation of UE 6 connection rule subclasses (`And`, `Or`, `Type`, `Tag`, `ChildOfPrimary`, `ArraySize`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FRigConnectionRule {
    Any,
    And(Vec<FRigConnectionRule>),
    Or(Vec<FRigConnectionRule>),
    Type(ERigElementType),
    Tag(String),
    ChildOfPrimary,
    ArraySize {
        min_connections: Option<i32>,
        max_connections: Option<i32>,
    },
}

impl FRigConnectionRule {
    /// Evaluate this rule against `input`, returning a possible/invalid resolve result.
    pub fn resolve(&self, input: &FRigConnectionRuleInput) -> FRigElementResolveResult {
        let key = input.target_key.clone();
        match self {
            Self::Any => FRigElementResolveResult {
                key,
                state: ERigElementResolveState::PossibleTarget,
                message: String::new(),
            },
            Self::And(children) => {
                for rule in children {
                    let res = rule.resolve(input);
                    if !res.is_valid() {
                        return res;
                    }
                }
                FRigElementResolveResult {
                    key,
                    state: ERigElementResolveState::PossibleTarget,
                    message: String::new(),
                }
            }
            Self::Or(children) => {
                if children.is_empty() {
                    return FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::InvalidTarget,
                        message: "Empty Or rule".to_string(),
                    };
                }
                let mut last_err = String::new();
                for rule in children {
                    let res = rule.resolve(input);
                    if res.is_valid() {
                        return res;
                    }
                    last_err = res.message;
                }
                FRigElementResolveResult {
                    key,
                    state: ERigElementResolveState::InvalidTarget,
                    message: last_err,
                }
            }
            Self::Type(required_type) => {
                if input.target_key.element_type == *required_type {
                    FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::PossibleTarget,
                        message: String::new(),
                    }
                } else {
                    FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::InvalidTarget,
                        message: format!(
                            "Element type {:?} does not match {:?}",
                            input.target_key.element_type, required_type
                        ),
                    }
                }
            }
            Self::Tag(required_tag) => {
                let has_tag = input
                    .target_tags
                    .iter()
                    .any(|t| t.eq_ignore_ascii_case(required_tag));
                if has_tag {
                    FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::PossibleTarget,
                        message: String::new(),
                    }
                } else {
                    FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::InvalidTarget,
                        message: format!("Missing required tag '{required_tag}'"),
                    }
                }
            }
            Self::ChildOfPrimary => {
                let is_child = input
                    .resolved_primary_key
                    .as_ref()
                    .is_some_and(|primary| input.target_parent_keys.contains(primary));
                if is_child {
                    FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::PossibleTarget,
                        message: String::new(),
                    }
                } else {
                    FRigElementResolveResult {
                        key,
                        state: ERigElementResolveState::InvalidTarget,
                        message: "Target is not a child of the primary connector".to_string(),
                    }
                }
            }
            Self::ArraySize { .. } => FRigElementResolveResult {
                key,
                state: ERigElementResolveState::PossibleTarget,
                message: String::new(),
            },
        }
    }

    /// Validate whether an array connector count satisfies an ArraySize rule.
    pub fn validate_array_size(&self, count: i32) -> bool {
        match *self {
            Self::ArraySize {
                min_connections,
                max_connections,
            } => {
                min_connections.is_none_or(|lo| count >= lo)
                    && max_connections.is_none_or(|hi| count <= hi)
            }
            _ => true,
        }
    }
}

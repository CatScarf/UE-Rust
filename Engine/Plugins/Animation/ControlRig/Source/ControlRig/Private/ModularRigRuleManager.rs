use crate::rig_connection_rules::{FRigConnectionRule, FRigConnectionRuleInput};
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines as defs;
use crate::rig_hierarchy_elements::FRigElementPayload;
use crate::rig_module_defines::FRigModuleConnector;
use std::collections::BTreeMap;

/// Candidate resolution outcome state matching UE 6 EModularRigResolveState.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EModularRigResolveState {
    #[default]
    Success = 0,
    Error = 1,
}

/// Resolution result containing valid matches and excluded candidates matching UE 6 FModularRigResolveResult.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigResolveResult {
    pub connector: defs::FRigElementKey,
    pub matches: Vec<defs::FRigElementResolveResult>,
    pub excluded: Vec<defs::FRigElementResolveResult>,
    pub state: EModularRigResolveState,
    pub message: String,
}

impl FModularRigResolveResult {
    /// Return true when at least one valid match was found and state is Success.
    pub fn is_success(&self) -> bool {
        self.state == EModularRigResolveState::Success && !self.matches.is_empty()
    }

    /// Return true when `target` is present in the valid `matches` list.
    pub fn contains_match(&self, target: &defs::FRigElementKey) -> bool {
        self.matches.iter().any(|m| &m.key == target)
    }

    /// Partition `matches` through `predicate`, moving invalidated candidates into `excluded`.
    pub fn filter_matches<F>(&mut self, mut predicate: F)
    where
        F: FnMut(&mut defs::FRigElementResolveResult),
    {
        let previous = std::mem::take(&mut self.matches);
        for mut candidate in previous {
            predicate(&mut candidate);
            if candidate.is_valid() {
                self.matches.push(candidate);
            } else {
                self.excluded.push(candidate);
            }
        }
    }
}

/// Pattern-matching rule evaluator for modular rig connectors matching UE 6 UModularRigRuleManager.
#[derive(Debug, Default, Clone)]
pub struct UModularRigRuleManager {
    pub custom_rules: BTreeMap<defs::FRigElementKey, Vec<FRigConnectionRule>>,
}

impl UModularRigRuleManager {
    /// Resolve all compatible target elements in `hierarchy` for an existing connector element.
    pub fn find_matches_for_connector(
        &self,
        hierarchy: &URigHierarchy,
        connector_key: &defs::FRigElementKey,
        connector_module_name: Option<&str>,
        resolved_primary_key: Option<&defs::FRigElementKey>,
    ) -> FModularRigResolveResult {
        let mut result = FModularRigResolveResult {
            connector: connector_key.clone(),
            ..FModularRigResolveResult::default()
        };
        Self::seed_all_candidates(hierarchy, &mut result);
        Self::filter_incompatible_types(&mut result);
        if let Some(module_name) = connector_module_name {
            Self::filter_same_namespace(hierarchy, module_name, &mut result);
        }
        if let Some(rules) = self.custom_rules.get(connector_key) {
            Self::filter_by_rules(hierarchy, rules, resolved_primary_key, &mut result);
        }
        result.state = if result.matches.is_empty() {
            EModularRigResolveState::Error
        } else {
            EModularRigResolveState::Success
        };
        result
    }

    /// Resolve all compatible targets in `hierarchy` for an exposed module connector description.
    pub fn find_matches_for_module_connector(
        &self,
        hierarchy: &URigHierarchy,
        connector: &FRigModuleConnector,
        rules: &[FRigConnectionRule],
    ) -> FModularRigResolveResult {
        let key =
            defs::FRigElementKey::new(connector.name.clone(), defs::ERigElementType::Connector);
        let mut result = FModularRigResolveResult {
            connector: key,
            ..FModularRigResolveResult::default()
        };
        Self::seed_all_candidates(hierarchy, &mut result);
        Self::filter_incompatible_types(&mut result);
        Self::filter_by_rules(hierarchy, rules, None, &mut result);
        result.state = if result.matches.is_empty() {
            EModularRigResolveState::Error
        } else {
            EModularRigResolveState::Success
        };
        result
    }

    /// Populate `result.matches` with every element in `hierarchy` as a possible target.
    fn seed_all_candidates(hierarchy: &URigHierarchy, result: &mut FModularRigResolveResult) {
        result.matches.reserve(hierarchy.num());
        for elem in &hierarchy.topology.elements {
            result.matches.push(defs::FRigElementResolveResult {
                key: elem.base.key.clone(),
                state: defs::ERigElementResolveState::PossibleTarget,
                message: String::new(),
            });
        }
    }

    /// Exclude curves and connectors matching UE 6 UModularRigRuleManager::FilterIncompatibleTypes.
    fn filter_incompatible_types(result: &mut FModularRigResolveResult) {
        result.filter_matches(|candidate| match candidate.key.element_type {
            defs::ERigElementType::Curve => {
                candidate.state = defs::ERigElementResolveState::InvalidTarget;
                candidate.message = "Cannot connect to curves.".to_string();
            }
            defs::ERigElementType::Connector => {
                candidate.state = defs::ERigElementResolveState::InvalidTarget;
                candidate.message = "Cannot connect to connectors.".to_string();
            }
            _ => {}
        });
    }

    /// Exclude elements belonging to `module_name`'s own namespace.
    fn filter_same_namespace(
        hierarchy: &URigHierarchy,
        module_name: &str,
        result: &mut FModularRigResolveResult,
    ) {
        let prefix = format!(
            "{module_name}{}",
            defs::FRigHierarchyModulePath::MODULE_NAME_SUFFIX
        );
        result.filter_matches(|candidate| {
            let in_same_ns = candidate.key.name.starts_with(&prefix)
                || hierarchy
                    .index_of(&candidate.key)
                    .and_then(|idx| hierarchy.element(idx))
                    .is_some_and(|e| {
                        matches!(e.payload, FRigElementPayload::Connector { .. })
                            && e.base.key.name.starts_with(&prefix)
                    });
            if in_same_ns {
                candidate.state = defs::ERigElementResolveState::InvalidTarget;
                candidate.message = "Cannot connect within the same namespace.".to_string();
            }
        });
    }

    /// Apply every FRigConnectionRule to the remaining candidates.
    fn filter_by_rules(
        hierarchy: &URigHierarchy,
        rules: &[FRigConnectionRule],
        resolved_primary_key: Option<&defs::FRigElementKey>,
        result: &mut FModularRigResolveResult,
    ) {
        if rules.is_empty() {
            return;
        }
        result.filter_matches(|candidate| {
            let mut parent_keys = Vec::new();
            if let Some(mut cur_idx) = hierarchy.index_of(&candidate.key) {
                let mut guard = 0usize;
                while let Some(p_idx) = hierarchy.first_parent_index(cur_idx) {
                    if let Some(p_elem) = hierarchy.element(p_idx) {
                        parent_keys.push(p_elem.base.key.clone());
                    }
                    cur_idx = p_idx;
                    guard += 1;
                    if guard > hierarchy.num() {
                        break;
                    }
                }
            }
            let input = FRigConnectionRuleInput {
                target_key: candidate.key.clone(),
                target_tags: Vec::new(),
                target_parent_keys: parent_keys,
                resolved_primary_key: resolved_primary_key.cloned(),
            };
            for rule in rules {
                let eval = rule.resolve(&input);
                if !eval.is_valid() {
                    candidate.state = defs::ERigElementResolveState::InvalidTarget;
                    candidate.message = eval.message;
                    break;
                }
            }
        });
    }
}

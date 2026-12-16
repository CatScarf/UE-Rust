use crate::rig_hierarchy_defines::{FRigElementKey, FRigHierarchyModulePath};
use crate::rig_promise::FRigPromise;
use crate::rig_promise_resolution::FRigPromiseResolution;
use crate::rig_promise_store::FRigPromiseStore;

/// Parsed semantic address such as `arm_l/bone_ctrl<-1>`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FRigPromiseAddress {
    label: String,
    module_instance: String,
    index: Option<i32>,
    without_brackets: bool,
}

/// Return true if `text` is a valid signed whole integer matching UE 6 IsWholeNumber.
fn is_whole_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Split optional `module/label` syntax into `(module_instance, label)`.
fn split_module_and_label(input: &str) -> (String, String) {
    if let Some((module_part, label_part)) =
        input.split_once(FRigHierarchyModulePath::MODULE_NAME_SUFFIX)
    {
        (module_part.to_string(), label_part.to_string())
    } else {
        (String::new(), input.to_string())
    }
}

/// Parse a semantic promise address, rejecting malformed brackets or indices.
fn parse_address(raw: &str) -> Option<FRigPromiseAddress> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some(bracket_idx) = trimmed.find('<') else {
        let (module_instance, label) = split_module_and_label(trimmed);
        if label.is_empty() {
            return None;
        }
        return Some(FRigPromiseAddress {
            label,
            module_instance,
            index: Some(0),
            without_brackets: true,
        });
    };
    if bracket_idx == 0 || !trimmed.ends_with('>') {
        return None;
    }
    let (module_instance, label) = split_module_and_label(&trimmed[..bracket_idx]);
    if label.is_empty() {
        return None;
    }
    let index_text = &trimmed[bracket_idx + 1..trimmed.len() - 1];
    if index_text.is_empty() {
        return Some(FRigPromiseAddress {
            label,
            module_instance,
            index: None,
            without_brackets: false,
        });
    }
    if !is_whole_number(index_text) {
        return None;
    }
    let parsed_index: i32 = index_text.parse().ok()?;
    Some(FRigPromiseAddress {
        label,
        module_instance,
        index: Some(parsed_index),
        without_brackets: false,
    })
}

/// Semantic label-based promise resolver matching UE 6 FRigPromiseSemanticResolution.
pub struct FRigPromiseSemanticResolution<'a> {
    promise_store: &'a FRigPromiseStore,
    resolution: &'a FRigPromiseResolution,
}

impl<'a> FRigPromiseSemanticResolution<'a> {
    /// Construct a semantic resolver borrowing a store and its resolution map.
    pub fn new(promise_store: &'a FRigPromiseStore, resolution: &'a FRigPromiseResolution) -> Self {
        Self {
            promise_store,
            resolution,
        }
    }

    /// Find the unique promise matching `address` under `get_name`; sets `ambiguous` on collisions.
    fn find_promise_named<F>(
        &self,
        address: &FRigPromiseAddress,
        get_name: F,
        ambiguous: &mut bool,
    ) -> Option<&'a FRigPromise>
    where
        F: Fn(&FRigPromise) -> &str,
    {
        let mut found = None;
        *ambiguous = false;
        let all = self
            .promise_store
            .tenable_promises()
            .iter()
            .chain(self.promise_store.untenable_promises().iter());
        for promise in all {
            if get_name(promise).eq_ignore_ascii_case(&address.label)
                && promise
                    .key
                    .module_name
                    .eq_ignore_ascii_case(&address.module_instance)
            {
                if found.is_some() {
                    *ambiguous = true;
                    return None;
                }
                found = Some(promise);
            }
        }
        found
    }

    /// Resolve by label first, then fall back to derived name when unambiguous.
    fn find_addressed_promise(&self, address: &FRigPromiseAddress) -> Option<&'a FRigPromise> {
        let mut ambiguous = false;
        if let Some(by_label) = self.find_promise_named(address, |p| &p.label, &mut ambiguous) {
            return Some(by_label);
        }
        if ambiguous {
            return None;
        }
        self.find_promise_named(address, |p| &p.derived_name, &mut ambiguous)
    }

    /// Resolve a semantic address string into matching element keys.
    pub fn resolve(&self, address_str: &str) -> Vec<FRigElementKey> {
        let Some(address) = parse_address(address_str) else {
            return Vec::new();
        };
        let Some(promise) = self.find_addressed_promise(&address) else {
            return Vec::new();
        };
        let Some(resolved) = self.resolution.find_resolved_promise(promise) else {
            return Vec::new();
        };
        let Some(requested_index) = address.index else {
            return resolved.elements.clone();
        };
        if address.without_brackets {
            let covers_exactly_one = promise.min_count == 1 && promise.max_count == Some(1);
            if !covers_exactly_one {
                return Vec::new();
            }
        }
        let element_index = if requested_index < 0 {
            resolved.elements.len() as i32 + requested_index
        } else {
            requested_index
        };
        resolved.find_element(element_index).into_iter().collect()
    }

    /// Format the semantic address (e.g. `spine<1>` or `arm_l/bone<0>`) for a resolved element.
    pub fn find_promised_element_label(
        &self,
        element: &FRigElementKey,
        consider_untenable: bool,
    ) -> Option<String> {
        let promise_key = self.resolution.find_promise(element)?;
        let promise = self
            .promise_store
            .tenable_promises()
            .iter()
            .find(|p| &p.key == promise_key)
            .or_else(|| {
                if consider_untenable {
                    self.promise_store
                        .untenable_promises()
                        .iter()
                        .find(|p| &p.key == promise_key)
                } else {
                    None
                }
            })?;
        let resolved = self.resolution.find_resolved_promise(promise)?;
        let idx = resolved.elements.iter().position(|e| e == element)?;
        if promise.key.module_name.is_empty() {
            Some(format!("{}<{idx}>", promise.label))
        } else {
            Some(format!(
                "{}/{}<{idx}>",
                promise.key.module_name, promise.label
            ))
        }
    }
}

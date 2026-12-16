use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey, FRigElementKeyCollection};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Builds an element key chain from `first_item` to `last_item` matching UE 6 FRigUnit_CollectionChainArray.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitCollectionChainArray {
    pub first_item: FRigElementKey,
    pub last_item: FRigElementKey,
    pub reverse: bool,
    pub items: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitCollectionChainArray {
    /// Walk parent links from `last_item` back to `first_item` inside `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.items.clear();
        let Some(mut cur_idx) = context.hierarchy.index_of(&self.last_item) else {
            return;
        };
        let target_idx = context.hierarchy.index_of(&self.first_item);
        let mut chain = Vec::new();
        let mut guard = 0usize;
        while let Some(elem) = context.hierarchy.element(cur_idx) {
            chain.push(elem.base.key.clone());
            if Some(cur_idx) == target_idx {
                break;
            }
            let Some(parent_idx) = context.hierarchy.first_parent_index(cur_idx) else {
                if target_idx.is_some() {
                    chain.clear();
                }
                break;
            };
            cur_idx = parent_idx;
            guard += 1;
            if guard > context.hierarchy.num() {
                chain.clear();
                break;
            }
        }
        if !self.reverse {
            chain.reverse();
        }
        self.items = chain;
    }
}

/// Filters hierarchy items by substring and type mask matching UE 6 FRigUnit_CollectionNameSearchArray.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitCollectionNameSearchArray {
    pub partial_name: String,
    pub type_to_search: u8,
    pub items: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitCollectionNameSearchArray {
    /// Collect every key matching `type_to_search` whose name contains `partial_name`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let mask = if self.type_to_search == 0 {
            ERigElementType::ALL_MASK
        } else {
            self.type_to_search
        };
        self.items = context
            .hierarchy
            .keys_by_type(mask)
            .into_iter()
            .filter(|k| self.partial_name.is_empty() || k.name.contains(&self.partial_name))
            .collect();
    }
}

/// Collection set operations (`Union`, `Intersection`, `Difference`) matching UE 6 FRigUnit_Collection*.
pub struct FRigUnitCollectionOps;

impl FRigUnitCollectionOps {
    /// Return the deduplicated union of collections `a` and `b`.
    pub fn union(
        a: &FRigElementKeyCollection,
        b: &FRigElementKeyCollection,
    ) -> FRigElementKeyCollection {
        let mut out = a.keys.clone();
        for k in &b.keys {
            if !out.contains(k) {
                out.push(k.clone());
            }
        }
        FRigElementKeyCollection { keys: out }
    }

    /// Return keys present in both `a` and `b`.
    pub fn intersection(
        a: &FRigElementKeyCollection,
        b: &FRigElementKeyCollection,
    ) -> FRigElementKeyCollection {
        FRigElementKeyCollection {
            keys: a
                .keys
                .iter()
                .filter(|k| b.keys.contains(k))
                .cloned()
                .collect(),
        }
    }

    /// Return keys present in `a` but not in `b`.
    pub fn difference(
        a: &FRigElementKeyCollection,
        b: &FRigElementKeyCollection,
    ) -> FRigElementKeyCollection {
        FRigElementKeyCollection {
            keys: a
                .keys
                .iter()
                .filter(|k| !b.keys.contains(k))
                .cloned()
                .collect(),
        }
    }
}

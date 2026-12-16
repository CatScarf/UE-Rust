use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Queries an element's parent key matching UE 6 FRigUnit_HierarchyGetParent.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitHierarchyGetParent {
    pub child: FRigElementKey,
    pub default_parent: bool,
    pub parent: FRigElementKey,
    pub cached_child: FCachedRigElement,
}

impl FRigUnit for FRigUnitHierarchyGetParent {
    /// Look up the first parent of `child` inside `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let Some(idx) = context.hierarchy.index_of(&self.child) else {
            self.parent = FRigElementKey::default();
            return;
        };
        self.parent = context
            .hierarchy
            .first_parent_index(idx)
            .and_then(|p| context.hierarchy.element(p))
            .map_or_else(FRigElementKey::default, |e| e.base.key.clone());
    }
}

/// Queries all ancestor keys of `child` matching UE 6 FRigUnit_HierarchyGetParentsItemArray.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitHierarchyGetParentsItemArray {
    pub child: FRigElementKey,
    pub include_child: bool,
    pub reverse: bool,
    pub parents: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitHierarchyGetParentsItemArray {
    /// Walk up the parent chain from `child` collecting ancestors.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.parents.clear();
        let Some(mut idx) = context.hierarchy.index_of(&self.child) else {
            return;
        };
        if self.include_child {
            self.parents.push(self.child.clone());
        }
        let mut guard = 0usize;
        while let Some(p_idx) = context.hierarchy.first_parent_index(idx) {
            if let Some(p_elem) = context.hierarchy.element(p_idx) {
                self.parents.push(p_elem.base.key.clone());
            }
            idx = p_idx;
            guard += 1;
            if guard > context.hierarchy.num() {
                break;
            }
        }
        if !self.reverse {
            self.parents.reverse();
        }
    }
}

/// Queries direct or recursive child keys of `parent` matching UE 6 FRigUnit_HierarchyGetChildren.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitHierarchyGetChildren {
    pub parent: FRigElementKey,
    pub include_parent: bool,
    pub recursive: bool,
    pub children: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitHierarchyGetChildren {
    /// Traverse direct or recursive children of `parent` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.children.clear();
        let Some(root_idx) = context.hierarchy.index_of(&self.parent) else {
            return;
        };
        if self.include_parent {
            self.children.push(self.parent.clone());
        }
        let mut queue = vec![root_idx];
        let mut head = 0usize;
        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            for i in 0..context.hierarchy.num() {
                if context.hierarchy.first_parent_index(i) == Some(cur)
                    && let Some(elem) = context.hierarchy.element(i)
                {
                    self.children.push(elem.base.key.clone());
                    if self.recursive {
                        queue.push(i);
                    }
                }
            }
        }
    }
}

/// Queries sibling elements sharing the same parent as `item` matching UE 6 FRigUnit_HierarchyGetSiblingsItemArray.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitHierarchyGetSiblingsItemArray {
    pub item: FRigElementKey,
    pub include_item: bool,
    pub siblings: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitHierarchyGetSiblingsItemArray {
    /// Collect all elements sharing `item`'s parent index.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.siblings.clear();
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            return;
        };
        let parent_idx = context.hierarchy.first_parent_index(idx);
        for i in 0..context.hierarchy.num() {
            if !self.include_item && i == idx {
                continue;
            }
            if context.hierarchy.first_parent_index(i) == parent_idx
                && let Some(elem) = context.hierarchy.element(i)
            {
                self.siblings.push(elem.base.key.clone());
            }
        }
    }
}

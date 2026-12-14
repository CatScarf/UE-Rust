use crate::{SDockTab, SDockingTabStack};

#[derive(Clone)]
pub struct FTabManager<T, const N: usize> {
    pub stacks: [SDockingTabStack<T>; N],
}

impl<T: SDockTab, const N: usize> FTabManager<T, N> {
    /// Create the initial tab wells in layout order.
    pub fn new(tabs: [T; N]) -> Self {
        Self {
            stacks: tabs.map(SDockingTabStack::new),
        }
    }

    /// Look up the foreground tab in a specific well.
    pub fn active(&self, slot: usize) -> Option<T> {
        self.stacks.get(slot).and_then(SDockingTabStack::foreground)
    }

    /// Check whether a tab is open in any well.
    pub fn visible(&self, tab: T) -> bool {
        self.stacks.iter().any(|s| s.visible(tab))
    }

    /// Activate or close a panel without forgetting its docking position.
    pub fn show(&mut self, tab: T, open: bool) {
        if let Some(stack) = self.stacks.iter_mut().find(|s| s.contains(tab)) {
            stack.show(tab, open);
        }
    }

    /// Register a tab spawner in a well without requiring an additional layout splitter.
    pub fn register(&mut self, tab: T, slot: usize) {
        if !self.stacks.iter().any(|s| s.contains(tab))
            && let Some(stack) = self.stacks.get_mut(slot)
        {
            stack.insert(tab, stack.entries().len());
            stack.show(tab, false);
        }
    }

    /// Move a tab between wells only after checking both endpoints.
    pub fn dock(&mut self, tab: T, slot: usize, index: usize) {
        if slot >= N {
            return;
        }
        if let Some(source) = self.stacks.iter_mut().find(|s| s.visible(tab)) {
            source.remove(tab);
            self.stacks[slot].insert(tab, index);
        }
    }
}

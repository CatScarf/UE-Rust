pub struct FHistoryManager {
    path: Vec<usize>,
    cursor: usize,
}

impl Default for FHistoryManager {
    /// Start at the project root.
    fn default() -> Self {
        Self {
            path: vec![0],
            cursor: 0,
        }
    }
}

impl FHistoryManager {
    /// Return the selected path index.
    pub fn current(&self) -> usize {
        self.path[self.cursor]
    }

    /// Drop the forward branch when navigating to a new directory.
    pub fn add(&mut self, index: usize) {
        if self.current() == index {
            return;
        }
        self.path.truncate(self.cursor + 1);
        self.path.push(index);
        self.cursor += 1;
    }

    /// Return whether the requested visit is still in the history.
    pub fn available(&self, direction: isize) -> bool {
        self.cursor
            .checked_add_signed(direction)
            .is_some_and(|i| i < self.path.len())
    }

    /// Apply a previous or subsequent visit without creating a branch.
    pub fn step(&mut self, direction: isize) {
        if self.available(direction) {
            self.cursor = self.cursor.saturating_add_signed(direction);
        }
    }
}

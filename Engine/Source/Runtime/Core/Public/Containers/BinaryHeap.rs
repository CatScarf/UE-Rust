/// An indexed minimum heap whose keys can be updated without changing external IDs.
#[derive(Clone, Debug)]
pub struct FBinaryHeap<K> {
    heap: Vec<usize>,
    slots: Vec<Option<(usize, K)>>,
}

impl<K> Default for FBinaryHeap<K> {
    /// Start with no heap entries or external indices.
    fn default() -> Self {
        Self {
            heap: Vec::new(),
            slots: Vec::new(),
        }
    }
}

impl<K: Ord + Copy> FBinaryHeap<K> {
    /// Count active entries independently of the highest index.
    pub fn len(&self) -> usize {
        self.heap.len()
    }

    /// Report whether the heap has a root.
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    /// Read an external key without exposing the mutable heap index.
    pub fn key(&self, index: usize) -> Option<K> {
        self.slots.get(index)?.as_ref().map(|entry| entry.1)
    }

    /// Inspect the minimum without removing it.
    pub fn top(&self) -> Option<(usize, K)> {
        let index = *self.heap.first()?;
        Some((index, self.key(index)?))
    }

    /// Compare only keys so equal entries keep the native tie rules.
    fn less(&self, a: usize, b: usize) -> bool {
        self.key(self.heap[a]) < self.key(self.heap[b])
    }

    /// Update both reverse indices when exchanging parent and child.
    fn exchange(&mut self, a: usize, b: usize) {
        self.heap.swap(a, b);
        for pos in [a, b] {
            if let Some(entry) = &mut self.slots[self.heap[pos]] {
                entry.0 = pos;
            }
        }
    }

    /// Move toward the root while the parent is strictly larger.
    fn sift_up(&mut self, mut pos: usize) {
        while pos > 0 {
            let parent = (pos - 1) / 2;
            if !self.less(pos, parent) {
                break;
            }
            self.exchange(pos, parent);
            pos = parent;
        }
    }

    /// Prefer the right child on equal keys and stop before swapping equal levels.
    fn sift_down(&mut self, mut pos: usize) {
        loop {
            let left = 2 * pos + 1;
            let right = left + 1;
            if left >= self.heap.len() {
                break;
            }
            let child = if right < self.heap.len() && !self.less(left, right) {
                right
            } else {
                left
            };
            if !self.less(child, pos) {
                break;
            }
            self.exchange(pos, child);
            pos = child;
        }
    }

    /// Attach a previously unused index, expanding the sparse reverse map if needed.
    pub fn add(&mut self, key: K, index: usize) -> Result<(), String> {
        if self.key(index).is_some() {
            return Err(format!("Duplicate heap index {index}"));
        }
        if index >= self.slots.len() {
            let len = index.checked_add(1).ok_or("Heap slot count overflow")?;
            self.slots
                .try_reserve(len - self.slots.len())
                .map_err(|e| format!("Reserve {len} heap slots: {e}"))?;
            self.slots.resize(len, None);
        }
        let pos = self.heap.len();
        self.slots[index] = Some((pos, key));
        self.heap.push(index);
        self.sift_up(pos);
        Ok(())
    }

    /// Rebalance an indexed entry in the direction selected by its parent.
    pub fn update(&mut self, key: K, index: usize) -> Result<(), String> {
        let slot = self
            .slots
            .get_mut(index)
            .and_then(Option::as_mut)
            .ok_or_else(|| format!("No heap key for index {index}"))?;
        let pos = slot.0;
        slot.1 = key;
        if pos > 0 && self.less(pos, (pos - 1) / 2) {
            self.sift_up(pos);
        } else {
            self.sift_down(pos);
        }
        Ok(())
    }

    /// Replace the removed item with the tail, retaining the original key comparison.
    pub fn remove(&mut self, index: usize) -> Option<K> {
        let (pos, old) = self.slots.get_mut(index)?.take()?;
        self.heap.swap_remove(pos);
        if let Some(&id) = self.heap.get(pos) {
            let (location, key) = self.slots[id].as_mut()?;
            *location = pos;
            if old < *key {
                self.sift_down(pos);
            } else {
                self.sift_up(pos);
            }
        }
        Some(old)
    }

    /// Return and erase the minimum.
    pub fn pop(&mut self) -> Option<(usize, K)> {
        let (index, key) = self.top()?;
        self.remove(index)?;
        Some((index, key))
    }
}

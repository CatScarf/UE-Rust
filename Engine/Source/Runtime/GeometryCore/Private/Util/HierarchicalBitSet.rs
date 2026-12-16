/// 64-ary hierarchical bitmask tree supporting O(log_64 N) insert/remove/find-first matching UE 6 FHierarchicalBitSet.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FHierarchicalBitSet {
    levels: Vec<Vec<u64>>,
    num_indices: usize,
    first_index_lower_bound: usize,
}

impl FHierarchicalBitSet {
    /// Return the number of set indices.
    pub fn num(&self) -> usize {
        self.num_indices
    }

    /// Return true when the set contains no indices.
    pub fn is_empty(&self) -> bool {
        self.num_indices == 0
    }

    /// Return true when `index` is present in the set.
    pub fn contains(&self, index: usize) -> bool {
        let word = index >> 6;
        self.levels
            .first()
            .and_then(|l0| l0.get(word))
            .is_some_and(|&w| (w & (1u64 << (index & 63))) != 0)
    }

    /// Insert `index`, returning true if it was newly added.
    pub fn add(&mut self, index: usize) -> bool {
        if self.contains(index) {
            return false;
        }
        let mut bit = index;
        let mut level = 0usize;
        loop {
            let word = bit >> 6;
            if level >= self.levels.len() {
                self.levels.push(Vec::new());
            }
            if word >= self.levels[level].len() {
                self.levels[level].resize(word + 1, 0);
            }
            let mask = 1u64 << (bit & 63);
            let prev = self.levels[level][word];
            self.levels[level][word] = prev | mask;
            if prev != 0 && self.levels.last().is_some_and(|top| top.len() == 1) {
                break;
            }
            if self.levels[level].len() == 1 && level + 1 >= self.levels.len() {
                break;
            }
            bit = word;
            level += 1;
        }
        while self.levels.last().is_some_and(|top| top.len() > 1) {
            let prev_len = self.levels.last().map_or(0, Vec::len);
            let next_len = prev_len.div_ceil(64);
            let mut next = vec![0u64; next_len];
            if let Some(prev_lvl) = self.levels.last() {
                for (w_idx, &w) in prev_lvl.iter().enumerate() {
                    if w != 0 {
                        next[w_idx >> 6] |= 1u64 << (w_idx & 63);
                    }
                }
            }
            self.levels.push(next);
        }
        if self.num_indices == 0 || index < self.first_index_lower_bound {
            self.first_index_lower_bound = index;
        }
        self.num_indices += 1;
        true
    }

    /// Remove `index`, returning true if it was present.
    pub fn remove(&mut self, index: usize) -> bool {
        if !self.contains(index) {
            return false;
        }
        let mut bit = index;
        for level in &mut self.levels {
            let word = bit >> 6;
            level[word] &= !(1u64 << (bit & 63));
            if level[word] != 0 {
                break;
            }
            bit = word;
        }
        self.num_indices -= 1;
        if self.num_indices == 0 {
            self.first_index_lower_bound = 0;
        }
        true
    }

    /// Return the smallest index in the set, or `None` if empty.
    pub fn find_first(&self) -> Option<usize> {
        if self.num_indices == 0 || self.levels.is_empty() {
            return None;
        }
        let mut word = 0usize;
        for level in self.levels.iter().rev() {
            let w = *level.get(word)?;
            if w == 0 {
                return None;
            }
            let tz = w.trailing_zeros() as usize;
            word = (word << 6) | tz;
        }
        Some(word)
    }

    /// Return the smallest set index `>= start_index`, or `None`.
    pub fn find_next(&self, start_index: usize) -> Option<usize> {
        let l0 = self.levels.first()?;
        let mut word_idx = start_index >> 6;
        if word_idx >= l0.len() {
            return None;
        }
        let masked = l0[word_idx] & (!0u64 << (start_index & 63));
        if masked != 0 {
            return Some((word_idx << 6) | (masked.trailing_zeros() as usize));
        }
        word_idx += 1;
        while word_idx < l0.len() {
            if l0[word_idx] != 0 {
                return Some((word_idx << 6) | (l0[word_idx].trailing_zeros() as usize));
            }
            word_idx += 1;
        }
        None
    }

    /// Remove and return the smallest set index, or `None` if empty.
    pub fn take_first(&mut self) -> Option<usize> {
        let first = self.find_first()?;
        self.remove(first);
        Some(first)
    }

    /// Collect all set indices in ascending order.
    pub fn to_vec(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.num_indices);
        if let Some(l0) = self.levels.first() {
            for (word_idx, &word) in l0.iter().enumerate() {
                let mut w = word;
                while w != 0 {
                    let tz = w.trailing_zeros() as usize;
                    out.push((word_idx << 6) | tz);
                    w &= w - 1;
                }
            }
        }
        out
    }

    /// Clear all bits while keeping allocated level storage.
    pub fn reset(&mut self) {
        for lvl in &mut self.levels {
            lvl.fill(0);
        }
        self.num_indices = 0;
        self.first_index_lower_bound = 0;
    }
}

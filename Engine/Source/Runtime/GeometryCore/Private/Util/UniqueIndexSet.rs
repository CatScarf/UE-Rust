/// Bit-array-backed deduplicated integer index collector matching UE 6 FUniqueIndexSet.
#[derive(Debug, Default, Clone)]
pub struct FUniqueIndexSet {
    max_index: usize,
    bits: Vec<u64>,
    values: Vec<i32>,
}

impl FUniqueIndexSet {
    /// Initialize or reset the set for indices in `[0, max_index]`.
    pub fn initialize(&mut self, max_index: usize, max_values_hint: usize) {
        self.max_index = max_index;
        let need_words = (max_index >> 6) + 1;
        if self.bits.len() < need_words {
            self.bits.resize(need_words, 0);
        }
        self.bits[..need_words].fill(0);
        self.values.clear();
        self.values.reserve(max_values_hint);
    }

    /// Return the number of unique indices stored.
    pub fn num(&self) -> usize {
        self.values.len()
    }

    /// Borrow all collected unique indices in insertion order.
    pub fn indices(&self) -> &[i32] {
        &self.values
    }

    /// Insert `index`, returning true if it was not previously present.
    pub fn add(&mut self, index: i32) -> bool {
        if index < 0 {
            return false;
        }
        let idx = index as usize;
        let word = idx >> 6;
        if word >= self.bits.len() {
            self.bits.resize(word + 1, 0);
            self.max_index = self.max_index.max(idx);
        }
        let mask = 1u64 << (idx & 63);
        if (self.bits[word] & mask) == 0 {
            self.bits[word] |= mask;
            self.values.push(index);
            return true;
        }
        false
    }

    /// Return true when `index` has been inserted.
    pub fn contains(&self, index: i32) -> bool {
        if index < 0 {
            return false;
        }
        let idx = index as usize;
        let word = idx >> 6;
        self.bits
            .get(word)
            .is_some_and(|&w| (w & (1u64 << (idx & 63))) != 0)
    }

    /// Consume and return the accumulated unique index vector.
    pub fn take_values(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.values)
    }
}

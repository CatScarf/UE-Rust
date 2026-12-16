use parking_lot::RwLock;

/// Weighted integer choice entry matching UE `FNDIDistributionIntArrayEntry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNDIDistributionIntArrayEntry {
    pub value: i32,
    pub weight: f32,
}

impl Default for FNDIDistributionIntArrayEntry {
    /// Construct a default entry with value `0` and unit weight `1.0`.
    fn default() -> Self {
        Self {
            value: 0,
            weight: 1.0,
        }
    }
}

/// Precomputed alias-table entry storing probability and alias fallback value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDIDistributionIntTableEntry {
    pub value: i32,
    pub prob: f32,
    pub alias_value: i32,
}

/// Weighted random integer distribution array DI (`UNiagaraDataInterfaceArrayDistributionInt`).
#[derive(Debug, Default)]
pub struct UNiagaraDataInterfaceArrayDistributionInt {
    array_data: RwLock<Vec<FNDIDistributionIntArrayEntry>>,
    built_table: RwLock<Vec<FNDIDistributionIntTableEntry>>,
}

impl UNiagaraDataInterfaceArrayDistributionInt {
    /// Create a weighted distribution array DI and build its O(1) alias table.
    pub fn from_entries(entries: Vec<FNDIDistributionIntArrayEntry>) -> Self {
        let di = Self::default();
        di.set_array_data(entries);
        di
    }

    /// Replace distribution entries and rebuild the O(1) Walker alias table.
    pub fn set_array_data(&self, entries: Vec<FNDIDistributionIntArrayEntry>) {
        *self.array_data.write() = entries;
        self.build_table_data();
    }

    /// Rebuild `built_table` filtering non-positive weights cleanly.
    pub fn build_table_data(&self) {
        let src = self.array_data.read();
        let positive: Vec<FNDIDistributionIntArrayEntry> = src
            .iter()
            .copied()
            .filter(|e| e.weight > 0.0 && e.weight.is_finite())
            .collect();
        drop(src);

        let n = positive.len();
        if n == 0 {
            self.built_table.write().clear();
            return;
        }
        let total_weight: f32 = positive.iter().map(|e| e.weight).sum();
        let avg = total_weight / (n as f32);
        let mut scaled: Vec<f32> = positive.iter().map(|e| e.weight / avg).collect();
        let mut small = Vec::new();
        let mut large = Vec::new();
        for (i, &w) in scaled.iter().enumerate() {
            if w < 1.0 {
                small.push(i);
            } else {
                large.push(i);
            }
        }

        let mut table: Vec<FNDIDistributionIntTableEntry> = positive
            .iter()
            .map(|e| FNDIDistributionIntTableEntry {
                value: e.value,
                prob: 1.0,
                alias_value: e.value,
            })
            .collect();

        while let (Some(s), Some(l)) = (small.pop(), large.pop()) {
            table[s].prob = scaled[s];
            table[s].alias_value = positive[l].value;
            scaled[l] = (scaled[l] + scaled[s]) - 1.0;
            if scaled[l] < 1.0 {
                small.push(l);
            } else {
                large.push(l);
            }
        }
        for idx in large.into_iter().chain(small) {
            table[idx].prob = 1.0;
            table[idx].alias_value = positive[idx].value;
        }
        *self.built_table.write() = table;
    }

    /// Return the number of active positive-weight entries in the built table.
    pub fn length(&self) -> i32 {
        self.built_table.read().len() as i32
    }

    /// Return true when `index` is a valid slot in the built table.
    pub fn is_valid_index(&self, index: i32) -> bool {
        index >= 0 && (index as usize) < self.built_table.read().len()
    }

    /// Return the last valid index, or `-1` when the distribution table is empty.
    pub fn get_last_index(&self) -> i32 {
        self.length() - 1
    }

    /// Fetch the primary integer value at clamped `index`, or `0` when empty.
    pub fn get(&self, index: i32) -> i32 {
        let guard = self.built_table.read();
        if guard.is_empty() {
            return 0;
        }
        let idx = index.clamp(0, (guard.len() - 1) as i32) as usize;
        guard[idx].value
    }

    /// Fetch `(value, prob, alias_value)` for `index`.
    pub fn get_prob_alias(&self, index: i32) -> Option<FNDIDistributionIntTableEntry> {
        let guard = self.built_table.read();
        if index < 0 {
            return None;
        }
        guard.get(index as usize).copied()
    }

    /// Sample a weighted random integer in O(1) using uniform draws `r0, r1` in `[0, 1)`.
    pub fn get_random_value(&self, r0: f32, r1: f32) -> i32 {
        let guard = self.built_table.read();
        let n = guard.len();
        if n == 0 {
            return 0;
        }
        let idx = ((r0.clamp(0.0, 0.999_999_9) * (n as f32)) as usize).min(n - 1);
        let entry = guard[idx];
        if r1 < entry.prob {
            entry.value
        } else {
            entry.alias_value
        }
    }
}

use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};
use std::collections::HashMap;

/// Default maximum cached entries per table matching RigVM.NameCacheMaxSize.
pub const DEFAULT_NAME_CACHE_MAX_SIZE: usize = 4096;

/// Case sensitivity mode matching UE 6 ESearchCase::Type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ERigVMSearchCase {
    CaseSensitive,
    IgnoreCase,
}

/// Cached string/name operation discriminator matching UE 6 ERigVMNameOp.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ERigVMNameOp {
    #[default]
    None,
    Concat,
    Left,
    Right,
    LeftChop,
    RightChop,
    ReplaceCase,
    ReplaceNoCase,
    EndsWithCase,
    EndsWithNoCase,
    StartsWithCase,
    StartsWithNoCase,
    ContainsCase,
    ContainsNoCase,
}

/// Compact cache key identifying a name operation and its hashed operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigVMNameOp {
    op_type: ERigVMNameOp,
    a: u32,
    b: u32,
    c: u32,
}

impl Default for FRigVMNameOp {
    /// Construct an invalid sentinel name operation key.
    fn default() -> Self {
        Self {
            op_type: ERigVMNameOp::None,
            a: u32::MAX,
            b: u32::MAX,
            c: u32::MAX,
        }
    }
}

impl FRigVMNameOp {
    /// Hash a name string into a 32-bit key component.
    pub fn name_hash(name: &str) -> u32 {
        hash_str_u32(name)
    }

    /// Build a concatenation cache key.
    pub fn concat(a: &str, b: &str) -> Self {
        Self {
            op_type: ERigVMNameOp::Concat,
            a: Self::name_hash(a),
            b: Self::name_hash(b),
            c: u32::MAX,
        }
    }

    /// Build a left-prefix cache key.
    pub fn left(a: &str, count: u32) -> Self {
        Self {
            op_type: ERigVMNameOp::Left,
            a: Self::name_hash(a),
            b: count,
            c: u32::MAX,
        }
    }

    /// Build a right-suffix cache key.
    pub fn right(a: &str, count: u32) -> Self {
        Self {
            op_type: ERigVMNameOp::Right,
            a: Self::name_hash(a),
            b: count,
            c: u32::MAX,
        }
    }

    /// Build a left-chop cache key.
    pub fn left_chop(a: &str, count: u32) -> Self {
        Self {
            op_type: ERigVMNameOp::LeftChop,
            a: Self::name_hash(a),
            b: count,
            c: u32::MAX,
        }
    }

    /// Build a right-chop cache key.
    pub fn right_chop(a: &str, count: u32) -> Self {
        Self {
            op_type: ERigVMNameOp::RightChop,
            a: Self::name_hash(a),
            b: count,
            c: u32::MAX,
        }
    }

    /// Build a replace cache key.
    pub fn replace(a: &str, b: &str, c: &str, case: ERigVMSearchCase) -> Self {
        Self {
            op_type: match case {
                ERigVMSearchCase::CaseSensitive => ERigVMNameOp::ReplaceCase,
                ERigVMSearchCase::IgnoreCase => ERigVMNameOp::ReplaceNoCase,
            },
            a: Self::name_hash(a),
            b: Self::name_hash(b),
            c: Self::name_hash(c),
        }
    }

    /// Build an ends-with cache key.
    pub fn ends_with(a: &str, b: &str, case: ERigVMSearchCase) -> Self {
        Self {
            op_type: match case {
                ERigVMSearchCase::CaseSensitive => ERigVMNameOp::EndsWithCase,
                ERigVMSearchCase::IgnoreCase => ERigVMNameOp::EndsWithNoCase,
            },
            a: Self::name_hash(a),
            b: Self::name_hash(b),
            c: u32::MAX,
        }
    }

    /// Build a starts-with cache key.
    pub fn starts_with(a: &str, b: &str, case: ERigVMSearchCase) -> Self {
        Self {
            op_type: match case {
                ERigVMSearchCase::CaseSensitive => ERigVMNameOp::StartsWithCase,
                ERigVMSearchCase::IgnoreCase => ERigVMNameOp::StartsWithNoCase,
            },
            a: Self::name_hash(a),
            b: Self::name_hash(b),
            c: u32::MAX,
        }
    }

    /// Build a contains cache key.
    pub fn contains(a: &str, b: &str, case: ERigVMSearchCase) -> Self {
        Self {
            op_type: match case {
                ERigVMSearchCase::CaseSensitive => ERigVMNameOp::ContainsCase,
                ERigVMSearchCase::IgnoreCase => ERigVMNameOp::ContainsNoCase,
            },
            a: Self::name_hash(a),
            b: Self::name_hash(b),
            c: u32::MAX,
        }
    }

    /// Compute the UE 6 combined hash for this operation key.
    pub fn type_hash(&self) -> u32 {
        hash_combine_u32(
            self.a,
            hash_combine_u32(self.b, hash_combine_u32(self.c, self.op_type as u32)),
        )
    }
}

/// Return true when a name string is empty or "None".
fn is_none_name(name: &str) -> bool {
    name.is_empty() || name.eq_ignore_ascii_case("None")
}

/// Replace all ASCII case-insensitive occurrences of from with to.
fn replace_ignore_ascii_case(input: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return input.to_string();
    }
    let hay = input.as_bytes();
    let needle = from.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < hay.len() {
        if i + needle.len() <= hay.len() && hay[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            out.push_str(to);
            i += needle.len();
        } else {
            let ch = input[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Memoization cache for RigVM FName operations matching UE 6 FRigVMNameCache.
#[derive(Debug, Clone)]
pub struct FRigVMNameCache {
    name_cache: HashMap<FRigVMNameOp, String>,
    bool_cache: HashMap<FRigVMNameOp, bool>,
    max_size: usize,
}

impl Default for FRigVMNameCache {
    /// Create a name cache with the UE 6 default 4096-entry limit.
    fn default() -> Self {
        Self::with_max_size(DEFAULT_NAME_CACHE_MAX_SIZE)
    }
}

impl FRigVMNameCache {
    /// Create a name cache with a custom capacity ceiling.
    pub fn with_max_size(max_size: usize) -> Self {
        Self {
            name_cache: HashMap::new(),
            bool_cache: HashMap::new(),
            max_size,
        }
    }

    /// Clear both cached name and boolean lookup tables.
    pub fn reset(&mut self) {
        self.name_cache.clear();
        self.bool_cache.clear();
    }

    /// Return whether new entries may still be cached under max_size.
    fn check_cache_size(&self) -> bool {
        self.name_cache.len() < self.max_size && self.bool_cache.len() < self.max_size
    }

    /// Concatenate two names with memoization.
    pub fn concat(&mut self, a: &str, b: &str) -> String {
        if is_none_name(a) {
            return b.to_string();
        }
        if is_none_name(b) {
            return a.to_string();
        }
        let op = FRigVMNameOp::concat(a, b);
        if let Some(existing) = self.name_cache.get(&op) {
            return existing.clone();
        }
        let result = format!("{a}{b}");
        if self.check_cache_size() {
            self.name_cache.insert(op, result.clone());
        }
        result
    }

    /// Return the left count characters of a name with memoization.
    pub fn left(&mut self, a: &str, count: u32) -> String {
        if count == 0 || is_none_name(a) {
            return String::new();
        }
        let char_len = a.chars().count();
        if count as usize >= char_len {
            return a.to_string();
        }
        let op = FRigVMNameOp::left(a, count);
        if let Some(existing) = self.name_cache.get(&op) {
            return existing.clone();
        }
        let result: String = a.chars().take(count as usize).collect();
        if self.check_cache_size() {
            self.name_cache.insert(op, result.clone());
        }
        result
    }

    /// Return the right count characters of a name with memoization.
    pub fn right(&mut self, a: &str, count: u32) -> String {
        if count == 0 || is_none_name(a) {
            return String::new();
        }
        let char_len = a.chars().count();
        if count as usize >= char_len {
            return a.to_string();
        }
        let op = FRigVMNameOp::right(a, count);
        if let Some(existing) = self.name_cache.get(&op) {
            return existing.clone();
        }
        let result: String = a.chars().skip(char_len - count as usize).collect();
        if self.check_cache_size() {
            self.name_cache.insert(op, result.clone());
        }
        result
    }

    /// Remove count characters from the right side of a name matching FString::LeftChop.
    pub fn left_chop(&mut self, a: &str, count: u32) -> String {
        if count == 0 || is_none_name(a) {
            return a.to_string();
        }
        let op = FRigVMNameOp::left_chop(a, count);
        if let Some(existing) = self.name_cache.get(&op) {
            return existing.clone();
        }
        let char_len = a.chars().count();
        let keep = char_len.saturating_sub(count as usize);
        let result: String = a.chars().take(keep).collect();
        if self.check_cache_size() {
            self.name_cache.insert(op, result.clone());
        }
        result
    }

    /// Remove count characters from the left side of a name matching FString::RightChop.
    pub fn right_chop(&mut self, a: &str, count: u32) -> String {
        if count == 0 || is_none_name(a) {
            return a.to_string();
        }
        let op = FRigVMNameOp::right_chop(a, count);
        if let Some(existing) = self.name_cache.get(&op) {
            return existing.clone();
        }
        let result: String = a.chars().skip(count as usize).collect();
        if self.check_cache_size() {
            self.name_cache.insert(op, result.clone());
        }
        result
    }

    /// Replace occurrences of b with c inside a with memoization.
    pub fn replace(&mut self, a: &str, b: &str, c: &str, case: ERigVMSearchCase) -> String {
        if is_none_name(a) || is_none_name(b) {
            return a.to_string();
        }
        let op = FRigVMNameOp::replace(a, b, c, case);
        if let Some(existing) = self.name_cache.get(&op) {
            return existing.clone();
        }
        let replacement = if is_none_name(c) { "" } else { c };
        let result = match case {
            ERigVMSearchCase::CaseSensitive => a.replace(b, replacement),
            ERigVMSearchCase::IgnoreCase => replace_ignore_ascii_case(a, b, replacement),
        };
        if self.check_cache_size() {
            self.name_cache.insert(op, result.clone());
        }
        result
    }

    /// Return whether a ends with b with memoization.
    pub fn ends_with(&mut self, a: &str, b: &str, case: ERigVMSearchCase) -> bool {
        if is_none_name(a) || is_none_name(b) {
            return false;
        }
        let op = FRigVMNameOp::ends_with(a, b, case);
        if let Some(existing) = self.bool_cache.get(&op) {
            return *existing;
        }
        let result = match case {
            ERigVMSearchCase::CaseSensitive => a.ends_with(b),
            ERigVMSearchCase::IgnoreCase => {
                a.to_ascii_lowercase().ends_with(&b.to_ascii_lowercase())
            }
        };
        if self.check_cache_size() {
            self.bool_cache.insert(op, result);
        }
        result
    }

    /// Return whether a starts with b with memoization.
    pub fn starts_with(&mut self, a: &str, b: &str, case: ERigVMSearchCase) -> bool {
        if is_none_name(a) || is_none_name(b) {
            return false;
        }
        let op = FRigVMNameOp::starts_with(a, b, case);
        if let Some(existing) = self.bool_cache.get(&op) {
            return *existing;
        }
        let result = match case {
            ERigVMSearchCase::CaseSensitive => a.starts_with(b),
            ERigVMSearchCase::IgnoreCase => {
                a.to_ascii_lowercase().starts_with(&b.to_ascii_lowercase())
            }
        };
        if self.check_cache_size() {
            self.bool_cache.insert(op, result);
        }
        result
    }

    /// Return whether a contains b with memoization.
    pub fn contains(&mut self, a: &str, b: &str, case: ERigVMSearchCase) -> bool {
        if is_none_name(a) || is_none_name(b) {
            return false;
        }
        let op = FRigVMNameOp::contains(a, b, case);
        if let Some(existing) = self.bool_cache.get(&op) {
            return *existing;
        }
        let result = match case {
            ERigVMSearchCase::CaseSensitive => a.contains(b),
            ERigVMSearchCase::IgnoreCase => {
                a.to_ascii_lowercase().contains(&b.to_ascii_lowercase())
            }
        };
        if self.check_cache_size() {
            self.bool_cache.insert(op, result);
        }
        result
    }

    /// Return a reference to the cached name result map.
    pub fn name_cache(&self) -> &HashMap<FRigVMNameOp, String> {
        &self.name_cache
    }

    /// Return a reference to the cached boolean result map.
    pub fn bool_cache(&self) -> &HashMap<FRigVMNameOp, bool> {
        &self.bool_cache
    }
}

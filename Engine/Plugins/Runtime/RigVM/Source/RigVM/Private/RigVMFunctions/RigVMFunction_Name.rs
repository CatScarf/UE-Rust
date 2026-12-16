use crate::rig_vm_function_string::FRigVMFunctionStringToInteger;
use crate::rig_vm_name_cache::{ERigVMSearchCase, FRigVMNameCache};

/// Return true when a RigVM FName string represents NAME_None.
fn is_none_name(name: &str) -> bool {
    name.is_empty() || name.eq_ignore_ascii_case("None")
}

/// Name concatenation node matching UE 6 FRigVMFunction_NameConcat.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionNameConcat {
    pub a: String,
    pub b: String,
    pub result: String,
}

impl FRigVMFunctionNameConcat {
    /// Concatenate A and B using the cached name table.
    pub fn execute(&mut self, cache: &mut FRigVMNameCache) {
        self.result = cache.concat(&self.a, &self.b);
    }
}

/// Name chop/truncate node matching UE 6 FRigVMFunction_NameTruncate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionNameTruncate {
    pub name: String,
    pub count: i32,
    pub from_end: bool,
    pub remainder: String,
    pub chopped: String,
}

impl Default for FRigVMFunctionNameTruncate {
    /// Construct with UE 6 defaults (Count=1, FromEnd=true).
    fn default() -> Self {
        Self {
            name: String::new(),
            count: 1,
            from_end: true,
            remainder: String::new(),
            chopped: String::new(),
        }
    }
}

impl FRigVMFunctionNameTruncate {
    /// Chop Count characters from the start or end of Name via FRigVMNameCache.
    pub fn execute(&mut self, cache: &mut FRigVMNameCache) {
        self.remainder = self.name.clone();
        self.chopped.clear();
        if is_none_name(&self.name) || self.count <= 0 {
            return;
        }
        let n = self.count as u32;
        if self.from_end {
            self.remainder = cache.left_chop(&self.name, n);
            self.chopped = cache.right(&self.name, n);
        } else {
            self.remainder = cache.right_chop(&self.name, n);
            self.chopped = cache.left(&self.name, n);
        }
    }
}

/// Case-insensitive name replacement node matching UE 6 FRigVMFunction_NameReplace.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionNameReplace {
    pub name: String,
    pub old: String,
    pub new_name: String,
    pub result: String,
}

impl FRigVMFunctionNameReplace {
    /// Replace Old with New in Name using IgnoreCase matching UE 6.
    pub fn execute(&mut self, cache: &mut FRigVMNameCache) {
        self.result = cache.replace(
            &self.name,
            &self.old,
            &self.new_name,
            ERigVMSearchCase::IgnoreCase,
        );
    }
}

/// Case-insensitive name suffix test matching UE 6 FRigVMFunction_EndsWith.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionEndsWith {
    pub name: String,
    pub ending: String,
    pub result: bool,
}

impl FRigVMFunctionEndsWith {
    /// Set Result to true if Name ends with Ending (IgnoreCase).
    pub fn execute(&mut self, cache: &mut FRigVMNameCache) {
        self.result = cache.ends_with(&self.name, &self.ending, ERigVMSearchCase::IgnoreCase);
    }
}

/// Case-insensitive name prefix test matching UE 6 FRigVMFunction_StartsWith.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStartsWith {
    pub name: String,
    pub start: String,
    pub result: bool,
}

impl FRigVMFunctionStartsWith {
    /// Set Result to true if Name starts with Start (IgnoreCase).
    pub fn execute(&mut self, cache: &mut FRigVMNameCache) {
        self.result = cache.starts_with(&self.name, &self.start, ERigVMSearchCase::IgnoreCase);
    }
}

/// Case-insensitive name containment test matching UE 6 FRigVMFunction_Contains.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionContains {
    pub name: String,
    pub search: String,
    pub result: bool,
}

impl FRigVMFunctionContains {
    /// Set Result to true if Name contains Search (IgnoreCase).
    pub fn execute(&mut self, cache: &mut FRigVMNameCache) {
        self.result = cache.contains(&self.name, &self.search, ERigVMSearchCase::IgnoreCase);
    }
}

/// Check whether a name is None matching UE 6 FRigVMFunction_IsNone.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionIsNone {
    pub name: String,
    pub result: bool,
}

impl FRigVMFunctionIsNone {
    /// Set Result to true when Name is empty or "None".
    pub fn execute(&mut self) {
        self.result = is_none_name(&self.name);
    }
}

/// Check whether a name is non-None matching UE 6 FRigVMFunction_IsNameValid.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionIsNameValid {
    pub value: String,
    pub result: bool,
}

impl FRigVMFunctionIsNameValid {
    /// Set Result to true when Value is neither empty nor "None".
    pub fn execute(&mut self) {
        self.result = !is_none_name(&self.value);
    }
}

/// Extract numeric suffix from a name matching UE 6 FRigVMFunction_GetNameNumericSuffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionGetNameNumericSuffix {
    pub name: String,
    pub suffix: i32,
    pub success: bool,
}

impl Default for FRigVMFunctionGetNameNumericSuffix {
    /// Construct with UE 6 default Suffix=-1 (INDEX_NONE).
    fn default() -> Self {
        Self {
            name: String::new(),
            suffix: -1,
            success: false,
        }
    }
}

impl FRigVMFunctionGetNameNumericSuffix {
    /// Extract an Unreal "_N" FName number suffix or trailing decimal digits.
    pub fn execute(&mut self) {
        self.suffix = -1;
        self.success = false;
        if is_none_name(&self.name) {
            return;
        }
        // Check UE FName numeric suffix convention ("Base_42") first.
        if let Some((base, num_str)) = self.name.rsplit_once('_')
            && !base.is_empty()
            && !num_str.is_empty()
            && num_str.bytes().all(|b| b.is_ascii_digit())
            && (num_str.len() == 1 || !num_str.starts_with('0'))
            && let Ok(parsed) = num_str.parse::<i32>()
        {
            self.suffix = parsed;
            self.success = true;
            return;
        }
        let mut to_int = FRigVMFunctionStringToInteger {
            value: self.name.clone(),
            chop_left: true,
            chop_right: false,
            result: -1,
            success: false,
        };
        to_int.execute(None);
        self.suffix = to_int.result;
        self.success = to_int.success;
    }
}

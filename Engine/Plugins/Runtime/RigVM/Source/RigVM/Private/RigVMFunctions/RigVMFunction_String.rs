use crate::FRigVMValue;
use crate::rig_vm_dispatch_print::format_rig_vm_value_text;
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_string_utils::join_strings;
use crate::rig_vm_type_utils::can_text_import_resolve_reference;

/// String concatenation node matching UE 6 FRigVMFunction_StringConcat.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringConcat {
    pub a: String,
    pub b: String,
    pub result: String,
}

impl FRigVMFunctionStringConcat {
    /// Concatenate A and B into Result.
    pub fn execute(&mut self) {
        self.result = format!("{}{}", self.a, self.b);
    }
}

/// String chop/truncate node matching UE 6 FRigVMFunction_StringTruncate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringTruncate {
    pub name: String,
    pub count: i32,
    pub from_end: bool,
    pub remainder: String,
    pub chopped: String,
}

impl Default for FRigVMFunctionStringTruncate {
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

impl FRigVMFunctionStringTruncate {
    /// Chop count characters from the start or end of Name.
    pub fn execute(&mut self) {
        self.remainder = self.name.clone();
        self.chopped.clear();
        if self.name.is_empty() || self.count <= 0 {
            return;
        }
        let chars: Vec<char> = self.name.chars().collect();
        let n = self.count as usize;
        if self.from_end {
            let keep = chars.len().saturating_sub(n);
            self.remainder = chars[..keep].iter().collect();
            self.chopped = chars[keep..].iter().collect();
        } else {
            let split = n.min(chars.len());
            self.chopped = chars[..split].iter().collect();
            self.remainder = chars[split..].iter().collect();
        }
    }
}

/// Case-sensitive substring replacement node matching UE 6 FRigVMFunction_StringReplace.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringReplace {
    pub name: String,
    pub old: String,
    pub new_str: String,
    pub result: String,
}

impl FRigVMFunctionStringReplace {
    /// Replace all case-sensitive occurrences of Old with New.
    pub fn execute(&mut self) {
        self.result = if self.old.is_empty() {
            self.name.clone()
        } else {
            self.name.replace(&self.old, &self.new_str)
        };
    }
}

/// Case-sensitive suffix check node matching UE 6 FRigVMFunction_StringEndsWith.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringEndsWith {
    pub name: String,
    pub ending: String,
    pub result: bool,
}

impl FRigVMFunctionStringEndsWith {
    /// Set Result to true if Name ends with Ending.
    pub fn execute(&mut self) {
        self.result = self.name.ends_with(&self.ending);
    }
}

/// Case-sensitive prefix check node matching UE 6 FRigVMFunction_StringStartsWith.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringStartsWith {
    pub name: String,
    pub start: String,
    pub result: bool,
}

impl FRigVMFunctionStringStartsWith {
    /// Set Result to true if Name starts with Start.
    pub fn execute(&mut self) {
        self.result = self.name.starts_with(&self.start);
    }
}

/// Case-sensitive substring containment node matching UE 6 FRigVMFunction_StringContains.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringContains {
    pub name: String,
    pub search: String,
    pub result: bool,
}

impl FRigVMFunctionStringContains {
    /// Set Result to true if Name contains Search.
    pub fn execute(&mut self) {
        self.result = self.name.contains(&self.search);
    }
}

/// String length node matching UE 6 FRigVMFunction_StringLength.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringLength {
    pub value: String,
    pub length: i32,
}

impl FRigVMFunctionStringLength {
    /// Store the character length of Value in Length.
    pub fn execute(&mut self) {
        self.length = self.value.chars().count() as i32;
    }
}

/// Whitespace trim node matching UE 6 FRigVMFunction_StringTrimWhitespace.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringTrimWhitespace {
    pub value: String,
    pub result: String,
}

impl FRigVMFunctionStringTrimWhitespace {
    /// Trim leading and trailing whitespace from Value.
    pub fn execute(&mut self) {
        self.result = self.value.trim().to_string();
    }
}

/// Uppercase conversion node matching UE 6 FRigVMFunction_StringToUppercase.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringToUppercase {
    pub value: String,
    pub result: String,
}

impl FRigVMFunctionStringToUppercase {
    /// Convert Value to uppercase.
    pub fn execute(&mut self) {
        self.result = self.value.to_uppercase();
    }
}

/// Lowercase conversion node matching UE 6 FRigVMFunction_StringToLowercase.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringToLowercase {
    pub value: String,
    pub result: String,
}

impl FRigVMFunctionStringToLowercase {
    /// Convert Value to lowercase.
    pub fn execute(&mut self) {
        self.result = self.value.to_lowercase();
    }
}

/// String reversal node matching UE 6 FRigVMFunction_StringReverse.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringReverse {
    pub value: String,
    pub reverse: String,
}

impl FRigVMFunctionStringReverse {
    /// Reverse the characters of Value into Reverse.
    pub fn execute(&mut self) {
        self.reverse = self.value.chars().rev().collect();
    }
}

/// Left substring node matching UE 6 FRigVMFunction_StringLeft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringLeft {
    pub value: String,
    pub count: i32,
    pub result: String,
}

impl Default for FRigVMFunctionStringLeft {
    /// Construct with UE 6 default Count=1.
    fn default() -> Self {
        Self {
            value: String::new(),
            count: 1,
            result: String::new(),
        }
    }
}

impl FRigVMFunctionStringLeft {
    /// Take up to Count leftmost characters of Value.
    pub fn execute(&mut self) {
        if self.count <= 0 {
            self.result.clear();
        } else {
            self.result = self.value.chars().take(self.count as usize).collect();
        }
    }
}

/// Right substring node matching UE 6 FRigVMFunction_StringRight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringRight {
    pub value: String,
    pub count: i32,
    pub result: String,
}

impl Default for FRigVMFunctionStringRight {
    /// Construct with UE 6 default Count=1.
    fn default() -> Self {
        Self {
            value: String::new(),
            count: 1,
            result: String::new(),
        }
    }
}

impl FRigVMFunctionStringRight {
    /// Take up to Count rightmost characters of Value.
    pub fn execute(&mut self) {
        if self.count <= 0 {
            self.result.clear();
        } else {
            let chars: Vec<char> = self.value.chars().collect();
            let start = chars.len().saturating_sub(self.count as usize);
            self.result = chars[start..].iter().collect();
        }
    }
}

/// Middle slice node matching UE 6 FRigVMFunction_StringMiddle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringMiddle {
    pub value: String,
    pub start: i32,
    pub count: i32,
    pub result: String,
}

impl Default for FRigVMFunctionStringMiddle {
    /// Construct with UE 6 defaults (Start=0, Count=-1).
    fn default() -> Self {
        Self {
            value: String::new(),
            start: 0,
            count: -1,
            result: String::new(),
        }
    }
}

impl FRigVMFunctionStringMiddle {
    /// Extract substring starting at Start with optional Count (-1 means to end).
    pub fn execute(&mut self) {
        let chars: Vec<char> = self.value.chars().collect();
        let len = chars.len() as i32;
        if self.start >= len {
            self.result.clear();
            return;
        }
        let begin = self.start.max(0) as usize;
        if self.count < 0 {
            self.result = chars[begin..].iter().collect();
        } else {
            let take = if self.start < 0 {
                (self.count + self.start).max(0) as usize
            } else {
                self.count as usize
            };
            let end = (begin + take).min(chars.len());
            self.result = chars[begin..end].iter().collect();
        }
    }
}

/// Substring search node matching UE 6 FRigVMFunction_StringFind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringFind {
    pub value: String,
    pub search: String,
    pub found: bool,
    pub index: i32,
}

impl Default for FRigVMFunctionStringFind {
    /// Construct with UE 6 default Index=-1 (INDEX_NONE).
    fn default() -> Self {
        Self {
            value: String::new(),
            search: String::new(),
            found: false,
            index: -1,
        }
    }
}

impl FRigVMFunctionStringFind {
    /// Find the first case-sensitive character index of Search in Value.
    pub fn execute(&mut self) {
        self.index = -1;
        if !self.value.is_empty()
            && !self.search.is_empty()
            && let Some(byte_idx) = self.value.find(&self.search)
        {
            self.index = self.value[..byte_idx].chars().count() as i32;
        }
        self.found = self.index != -1;
    }
}

/// Delimiter string splitter matching UE 6 FRigVMFunction_StringSplit.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringSplit {
    pub value: String,
    pub separator: String,
    pub result: Vec<String>,
}

impl FRigVMFunctionStringSplit {
    /// Split Value on Separator matching UE 6 FString::Split loop semantics.
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        self.result.clear();
        if self.value.is_empty() {
            return;
        }
        if self.separator.is_empty() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                    "StringSplit",
                    0,
                    "Separator is empty.",
                );
            }
            return;
        }
        let mut remaining = self.value.as_str();
        let mut last_right: Option<&str> = None;
        while let Some(pos) = remaining.find(&self.separator) {
            let left = &remaining[..pos];
            let right = &remaining[pos + self.separator.len()..];
            self.result.push(left.to_string());
            last_right = Some(right);
            remaining = right;
        }
        if let Some(right) = last_right
            && !right.is_empty()
        {
            self.result.push(right.to_string());
        }
    }
}

/// String join node matching UE 6 FRigVMFunction_StringJoin.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringJoin {
    pub values: Vec<String>,
    pub separator: String,
    pub result: String,
}

impl FRigVMFunctionStringJoin {
    /// Join Values using Separator matching UE 6 JoinStringsConst.
    pub fn execute(&mut self) {
        self.result.clear();
        if !self.values.is_empty() {
            self.result = join_strings(&self.values, &self.separator, None, None);
        }
    }
}

/// Zero-padded integer formatting node matching UE 6 FRigVMFunction_StringPadInteger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringPadInteger {
    pub value: i32,
    pub digits: i32,
    pub result: String,
}

impl Default for FRigVMFunctionStringPadInteger {
    /// Construct with UE 6 default Digits=4.
    fn default() -> Self {
        Self {
            value: 0,
            digits: 4,
            result: String::new(),
        }
    }
}

impl FRigVMFunctionStringPadInteger {
    /// Format Value padded to Digits (when 2..=16) or as standard decimal integer.
    pub fn execute(&mut self) {
        if (2..=16).contains(&self.digits) {
            let width = self.digits as usize;
            self.result = format!("{:0width$}", self.value);
        } else {
            self.result = self.value.to_string();
        }
    }
}

/// String-to-integer parser matching UE 6 FRigVMFunction_StringToInteger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionStringToInteger {
    pub value: String,
    pub chop_left: bool,
    pub chop_right: bool,
    pub result: i32,
    pub success: bool,
}

impl Default for FRigVMFunctionStringToInteger {
    /// Construct with UE 6 default Result=-1 (INDEX_NONE).
    fn default() -> Self {
        Self {
            value: String::new(),
            chop_left: false,
            chop_right: false,
            result: -1,
            success: false,
        }
    }
}

impl FRigVMFunctionStringToInteger {
    /// Parse Value into i32 applying optional ChopLeft and ChopRight matching UE 6.
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        self.success = false;
        self.result = -1;
        let is_valid_char = |idx: usize, ch: char| ch.is_ascii_digit() || (idx == 0 && ch == '-');
        let mut chars: Vec<char> = self.value.chars().collect();
        if self.chop_left {
            for idx in (0..chars.len()).rev() {
                if !is_valid_char(idx, chars[idx]) {
                    chars.drain(..=idx);
                    break;
                }
            }
        }
        if self.chop_right {
            if let Some(cut) = chars
                .iter()
                .enumerate()
                .find_map(|(idx, &ch)| (!is_valid_char(idx, ch)).then_some(idx))
            {
                chars.truncate(cut);
            }
            while !chars.is_empty() {
                let last_idx = chars.len() - 1;
                if is_valid_char(last_idx, chars[last_idx]) {
                    break;
                }
                chars.pop();
            }
        }
        if chars.is_empty() {
            return;
        }
        for (idx, &ch) in chars.iter().enumerate() {
            if !is_valid_char(idx, ch) {
                if let Some(vm_log) = log {
                    vm_log.report(
                        FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                        "StringToInteger",
                        0,
                        "String contains non-digit characters.",
                    );
                }
                return;
            }
        }
        let s: String = chars.into_iter().collect();
        self.result = s.parse::<i32>().unwrap_or(0);
        self.success = true;
    }
}

/// Generic value-to-string dispatch matching UE 6 FRigDispatch_ToString.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigDispatchToString;

impl FRigDispatchToString {
    /// Format any FRigVMValue into its string representation.
    pub fn execute(value: &FRigVMValue) -> String {
        format_rig_vm_value_text(value)
    }
}

/// Generic string-to-value dispatch matching UE 6 FRigDispatch_FromString.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigDispatchFromString;

impl FRigDispatchFromString {
    /// Parse a string into a target RigVM C++ type while blocking reference-resolving types.
    pub fn execute(
        input: &str,
        target_cpp_type: &str,
        log: Option<&mut FRigVMLog>,
    ) -> Result<FRigVMValue, String> {
        if can_text_import_resolve_reference(target_cpp_type, None) {
            let msg = "From String: the result type can resolve references from text; the output was reset.";
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                    "FromString",
                    0,
                    msg,
                );
            }
            return Err(msg.to_string());
        }
        match target_cpp_type {
            "FName" | "FString" => Ok(FRigVMValue::Name(input.to_string())),
            "bool" => {
                if input.eq_ignore_ascii_case("true") || input == "1" {
                    Ok(FRigVMValue::Bool(true))
                } else if input.eq_ignore_ascii_case("false") || input == "0" {
                    Ok(FRigVMValue::Bool(false))
                } else {
                    Err(format!("Error convert to string: invalid bool '{input}'"))
                }
            }
            "int32" | "int" => input
                .trim()
                .parse::<i32>()
                .map(FRigVMValue::Int)
                .map_err(|e| format!("Error convert to string: {e}")),
            "uint32" => input
                .trim()
                .parse::<u32>()
                .map(FRigVMValue::UInt)
                .map_err(|e| format!("Error convert to string: {e}")),
            "float" => input
                .trim()
                .parse::<f32>()
                .map(FRigVMValue::Float)
                .map_err(|e| format!("Error convert to string: {e}")),
            "double" => input
                .trim()
                .parse::<f64>()
                .map(FRigVMValue::Double)
                .map_err(|e| format!("Error convert to string: {e}")),
            _ => Ok(FRigVMValue::Name(input.to_string())),
        }
    }
}

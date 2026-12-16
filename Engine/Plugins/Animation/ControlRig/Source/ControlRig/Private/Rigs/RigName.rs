/// Lazily-bridged FName / FString wrapper matching UE 6 FRigName.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigName {
    value: Option<String>,
}

impl FRigName {
    /// Construct a rig name from a string slice or owned string.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            value: Some(name.into()),
        }
    }

    /// Return true when a name value has been assigned.
    pub fn is_valid(&self) -> bool {
        self.value.is_some()
    }

    /// Return true when unset, empty, or equal to `"None"`.
    pub fn is_none(&self) -> bool {
        match &self.value {
            None => true,
            Some(s) => s.is_empty() || s.eq_ignore_ascii_case("None"),
        }
    }

    /// Compare two rig names with optional case sensitivity matching FRigName::Equals.
    pub fn equals(&self, other: &Self, case_sensitive: bool) -> bool {
        if self.is_none() && other.is_none() {
            return true;
        }
        let a = self.as_str();
        let b = other.as_str();
        if case_sensitive {
            a == b
        } else {
            a.eq_ignore_ascii_case(b)
        }
    }

    /// Return the character length of the name string.
    pub fn len(&self) -> usize {
        self.value.as_ref().map_or(0, String::len)
    }

    /// Return true when the underlying string has zero length.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Borrow the underlying name string, or `""` when unset.
    pub fn as_str(&self) -> &str {
        self.value.as_deref().unwrap_or("")
    }

    /// Replace the stored name string when changed.
    pub fn set_name(&mut self, name: impl Into<String>) {
        let next = name.into();
        if self.value.as_deref() != Some(next.as_str()) {
            self.value = Some(next);
        }
    }
}

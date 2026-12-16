use crate::FRigVMValue;
use crate::rig_vm_string_utils::join_strings;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};

/// Segment kind along a property path matching UE 6 ERigVMPropertyPathSegmentType.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ERigVMPropertyPathSegmentType {
    StructMember,
    ArrayElement,
    MapValue,
}

/// Single traversal step inside a compiled FRigVMPropertyPath.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMPropertyPathSegment {
    pub segment_type: ERigVMPropertyPathSegmentType,
    pub name: String,
    pub index: i32,
}

/// Parsed property path capable of traversing nested FRigVMValue structs and arrays.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMPropertyPath {
    head_cpp_type: String,
    path: String,
    segments: Vec<FRigVMPropertyPathSegment>,
}

impl FRigVMPropertyPath {
    /// Construct an empty property path.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Parse a segment path such as "[2].Translation.X" against a head C++ type.
    pub fn parse(head_cpp_type: &str, segment_path: &str) -> Self {
        if segment_path.is_empty() {
            return Self::empty();
        }
        let normalized = segment_path.replace(['[', ']'], ".").replace("..", ".");
        let trimmed = normalized.trim_matches('.');
        if trimmed.is_empty() {
            return Self::empty();
        }
        let mut segments = Vec::new();
        for part in trimmed.split('.').filter(|s| !s.is_empty()) {
            if let Ok(array_index) = part.parse::<i32>() {
                segments.push(FRigVMPropertyPathSegment {
                    segment_type: ERigVMPropertyPathSegmentType::ArrayElement,
                    name: String::new(),
                    index: array_index,
                });
            } else {
                segments.push(FRigVMPropertyPathSegment {
                    segment_type: ERigVMPropertyPathSegmentType::StructMember,
                    name: part.to_string(),
                    index: -1,
                });
            }
        }
        let canonical = Self::rebuild_canonical_path(&segments);
        Self {
            head_cpp_type: head_cpp_type.to_string(),
            path: canonical,
            segments,
        }
    }

    /// Build a property path directly from explicit typed segments.
    pub fn from_segments(
        head_cpp_type: impl Into<String>,
        segments: Vec<FRigVMPropertyPathSegment>,
    ) -> Self {
        let path = Self::rebuild_canonical_path(&segments);
        Self {
            head_cpp_type: head_cpp_type.into(),
            path,
            segments,
        }
    }

    /// Format segments into UE 6 canonical notation (e.g. "[2].Translation.X").
    fn rebuild_canonical_path(segments: &[FRigVMPropertyPathSegment]) -> String {
        let mut out = String::new();
        for seg in segments {
            match seg.segment_type {
                ERigVMPropertyPathSegmentType::StructMember => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(&seg.name);
                }
                ERigVMPropertyPathSegmentType::ArrayElement => {
                    out.push('[');
                    out.push_str(&seg.index.to_string());
                    out.push(']');
                }
                ERigVMPropertyPathSegmentType::MapValue => {
                    out.push('[');
                    out.push_str(&seg.name);
                    out.push(']');
                }
            }
        }
        out
    }

    /// Return the canonical string representation of this property path.
    pub fn as_str(&self) -> &str {
        &self.path
    }

    /// Return the head C++ type name for this path.
    pub fn head_cpp_type(&self) -> &str {
        &self.head_cpp_type
    }

    /// Build the nativization identifier matching UE 6 FRigVMPropertyPath::GetName.
    pub fn get_name(&self) -> String {
        let mut parts = Vec::with_capacity(self.segments.len() + 2);
        parts.push("PropertyPath".to_string());
        parts.push(self.head_cpp_type.replace(['<', '>'], "_"));
        for seg in &self.segments {
            if seg.segment_type == ERigVMPropertyPathSegmentType::ArrayElement {
                parts.push(seg.index.to_string());
            } else {
                parts.push(seg.name.clone());
            }
        }
        join_strings(&parts, "_", None, None)
    }

    /// Return the number of segments in the path.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Return true when the path contains at least one segment.
    pub fn is_valid(&self) -> bool {
        !self.segments.is_empty()
    }

    /// Return true when the path contains no segments.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Return the resolved segment slice.
    pub fn segments(&self) -> &[FRigVMPropertyPathSegment] {
        &self.segments
    }

    /// Compute a stable 32-bit hash matching UE 6 GetTypeHash(FRigVMPropertyPath).
    pub fn type_hash(&self) -> u32 {
        if self.is_empty() {
            return 0;
        }
        hash_combine_u32(hash_str_u32(&self.head_cpp_type), hash_str_u32(&self.path))
    }

    /// Traverse a runtime FRigVMValue immutably along all path segments.
    pub fn resolve_value<'a>(&self, root: &'a FRigVMValue) -> Option<&'a FRigVMValue> {
        let mut current = root;
        for seg in &self.segments {
            match seg.segment_type {
                ERigVMPropertyPathSegmentType::StructMember
                | ERigVMPropertyPathSegmentType::MapValue => {
                    let FRigVMValue::Struct(fields) = current else {
                        return None;
                    };
                    current = fields.get(&seg.name)?;
                }
                ERigVMPropertyPathSegmentType::ArrayElement => {
                    let FRigVMValue::Array(items) = current else {
                        return None;
                    };
                    let idx = usize::try_from(seg.index).ok()?;
                    current = items.get(idx)?;
                }
            }
        }
        Some(current)
    }

    /// Traverse a runtime FRigVMValue mutably along all path segments.
    pub fn resolve_value_mut<'a>(&self, root: &'a mut FRigVMValue) -> Option<&'a mut FRigVMValue> {
        let mut current = root;
        for seg in &self.segments {
            match seg.segment_type {
                ERigVMPropertyPathSegmentType::StructMember
                | ERigVMPropertyPathSegmentType::MapValue => {
                    let FRigVMValue::Struct(fields) = current else {
                        return None;
                    };
                    current = fields.get_mut(&seg.name)?;
                }
                ERigVMPropertyPathSegmentType::ArrayElement => {
                    let FRigVMValue::Array(items) = current else {
                        return None;
                    };
                    let idx = usize::try_from(seg.index).ok()?;
                    current = items.get_mut(idx)?;
                }
            }
        }
        Some(current)
    }
}

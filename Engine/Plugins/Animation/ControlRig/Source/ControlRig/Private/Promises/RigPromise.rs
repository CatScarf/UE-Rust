use crate::rig_hierarchy_defines::{ERigControlType, ERigElementType, FRigElementKey};
use std::collections::BTreeMap;

/// Instruction call path distinguishing multiple spawn sites matching UE 6 FRigSpawnCallPath.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigSpawnCallPath {
    pub instruction_indices: Vec<i32>,
}

/// Spawn key pairing a module name with an instruction call path matching UE 6 FRigSpawnKey.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigSpawnKey {
    pub module_name: String,
    pub call_path: FRigSpawnCallPath,
}

/// 128-bit GUID matching UE 6 FGuid for promise identification.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigPromiseGuid {
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub d: u32,
}

impl FRigPromiseGuid {
    /// Construct a GUID from four 32-bit components.
    pub const fn new(a: u32, b: u32, c: u32, d: u32) -> Self {
        Self { a, b, c, d }
    }

    /// Return true when at least one GUID word is non-zero.
    pub const fn is_valid(&self) -> bool {
        (self.a | self.b | self.c | self.d) != 0
    }

    /// Parse a 32-hex-character (or hyphenated) GUID string.
    pub fn parse(text: &str) -> Option<Self> {
        let hex: String = text.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() != 32 {
            return None;
        }
        let a = u32::from_str_radix(&hex[0..8], 16).ok()?;
        let b = u32::from_str_radix(&hex[8..16], 16).ok()?;
        let c = u32::from_str_radix(&hex[16..24], 16).ok()?;
        let d = u32::from_str_radix(&hex[24..32], 16).ok()?;
        Some(Self { a, b, c, d })
    }

    /// Format this GUID as an uppercase 32-character hex string.
    pub fn to_hex_string(&self) -> String {
        format!("{:08X}{:08X}{:08X}{:08X}", self.a, self.b, self.c, self.d)
    }
}

/// Metadata key storing a static element's promise GUID.
pub const PROMISE_ID_METADATA_NAME: &str = "UE_PromiseID";

/// Return true if the element type is a single promisable hierarchy element type.
pub fn is_promisable_element_type(element_type: ERigElementType) -> bool {
    let raw = element_type as u8;
    if raw == 0 || (raw & (raw - 1)) != 0 {
        return false;
    }
    !matches!(
        element_type,
        ERigElementType::Connector
            | ERigElementType::Curve
            | ERigElementType::Physics
            | ERigElementType::Reference
    )
}

/// Look up and parse the static promise GUID stored in element metadata.
pub fn find_static_element_promise_id(
    metadata: &BTreeMap<(FRigElementKey, String), String>,
    element_key: &FRigElementKey,
) -> FRigPromiseGuid {
    metadata
        .get(&(element_key.clone(), PROMISE_ID_METADATA_NAME.to_string()))
        .and_then(|s| FRigPromiseGuid::parse(s))
        .unwrap_or_default()
}

/// Ordered node path reaching a spawn node matching UE 6 FRigPromiseNodePath.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FRigPromiseNodePath {
    pub nodes: Vec<String>,
}

impl FRigPromiseNodePath {
    /// Construct a node path from a list of node object paths.
    pub fn new(nodes: Vec<String>) -> Self {
        Self { nodes }
    }

    /// Return the innermost spawn node path, or empty string if no nodes are recorded.
    pub fn spawn_node(&self) -> &str {
        self.nodes.last().map_or("", String::as_str)
    }

    /// Return true when the path contains no nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// One construction spawn site matching UE 6 FRigPromiseSpawnSite.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FRigPromiseSpawnSite {
    pub call_path: FRigSpawnCallPath,
    pub conditional: bool,
    pub node_path: FRigPromiseNodePath,
}

impl FRigPromiseSpawnSite {
    /// Construct a spawn site from call path, conditional flag, and node path.
    pub fn new(
        call_path: FRigSpawnCallPath,
        conditional: bool,
        node_path: FRigPromiseNodePath,
    ) -> Self {
        Self {
            call_path,
            conditional,
            node_path,
        }
    }
}

/// Key uniquely identifying a promise within a module instance matching UE 6 FRigPromiseKey.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigPromiseKey {
    pub module_name: String,
    pub id: FRigPromiseGuid,
}

impl FRigPromiseKey {
    /// Construct a promise key from a module name and GUID.
    pub fn new(module_name: impl Into<String>, id: FRigPromiseGuid) -> Self {
        Self {
            module_name: module_name.into(),
            id,
        }
    }
}

/// Contract describing an element or range of elements a rig promises to construct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigPromise {
    pub key: FRigPromiseKey,
    pub label: String,
    pub derived_name: String,
    pub element_type: ERigElementType,
    pub control_type: Option<ERigControlType>,
    pub min_count: i32,
    pub max_count: Option<i32>,
    pub description: String,
    pub spawn_sites: Vec<FRigPromiseSpawnSite>,
    pub with_import_skeleton_node: bool,
    pub spawned_on_every_path: bool,
    pub merged_branch_node: String,
}

impl Default for FRigPromise {
    /// Initialize a default single-element promise contract.
    fn default() -> Self {
        Self {
            key: FRigPromiseKey::default(),
            label: String::new(),
            derived_name: String::new(),
            element_type: ERigElementType::None,
            control_type: None,
            min_count: 1,
            max_count: Some(1),
            description: String::new(),
            spawn_sites: Vec::new(),
            with_import_skeleton_node: false,
            spawned_on_every_path: false,
            merged_branch_node: String::new(),
        }
    }
}

impl FRigPromise {
    /// Return true when byte-code derivation indicates promised elements are conditional.
    pub fn is_conditional(&self) -> bool {
        if self.min_count == 0 {
            return true;
        }
        let any_site_conditional = self.spawn_sites.iter().any(|site| site.conditional);
        any_site_conditional && !self.spawned_on_every_path
    }
}

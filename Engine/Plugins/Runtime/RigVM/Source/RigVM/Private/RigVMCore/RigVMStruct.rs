use crate::FRigVMValue;
use crate::rig_vm_external_variable::FRigVMExternalVariable;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_string_utils::join_strings;
use std::collections::{BTreeMap, HashSet};

/// Metadata key constants matching UE 6 FRigVMStruct static FLazyName constants.
pub struct FRigVMStructMeta;

impl FRigVMStructMeta {
    pub const DEPRECATED: &str = "Deprecated";
    pub const INPUT: &str = "Input";
    pub const OUTPUT: &str = "Output";
    pub const IO: &str = "IO";
    pub const HIDDEN: &str = "Hidden";
    pub const VISIBLE: &str = "Visible";
    pub const EXTERNAL_VARIABLE: &str = "ExternalVariable";
    pub const DETAILS_ONLY: &str = "DetailsOnly";
    pub const ABSTRACT: &str = "Abstract";
    pub const CATEGORY: &str = "Category";
    pub const DISPLAY_NAME: &str = "DisplayName";
    pub const MENU_DESC_SUFFIX: &str = "MenuDescSuffix";
    pub const CONSTANT: &str = "Constant";
    pub const NO_OP: &str = "NoOp";
    pub const TITLE_COLOR: &str = "TitleColor";
    pub const NODE_COLOR: &str = "NodeColor";
    pub const ICON: &str = "Icon";
    pub const KEYWORDS: &str = "Keywords";
    pub const FIXED_SIZE_ARRAY: &str = "FixedSizeArray";
    pub const AGGREGATE: &str = "Aggregate";
    pub const VARYING: &str = "Varying";
    pub const PURE: &str = "Pure";
    pub const SINGLETON: &str = "Singleton";
    pub const SLICE_CONTEXT: &str = "SliceContext";
    pub const EXECUTE: &str = "Execute";
    pub const EXECUTE_CONTEXT: &str = "ExecuteContext";
    pub const EXECUTE_PIN: &str = "ExecutePin";
    pub const FOR_LOOP_COUNT: &str = "Count";
    pub const FOR_LOOP_CONTINUE: &str = "Continue";
    pub const FOR_LOOP_COMPLETED: &str = "Completed";
    pub const FOR_LOOP_INDEX: &str = "Index";
    pub const COMPUTE_LAZILY: &str = "Lazy";
    pub const CONTROL_FLOW_BLOCK_TO_RUN: &str = "BlockToRun";
    pub const CONTROL_FLOW_COMPLETED: &str = "Completed";
    pub const CONTROL_FLOW_COUNT: &str = "Count";
    pub const CONTROL_FLOW_INDEX: &str = "Index";
}

/// Reason a RigVM unit node was spawned matching UE 6 ERigVMNodeCreatedReason.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMNodeCreatedReason {
    NodeSpawner,
    ScriptedEvent,
    Paste,
    BackwardsCompatibility,
    #[default]
    Unknown,
}

/// Context provided to FRigVMStruct::OnUnitNodeCreated matching UE 6 FRigVMUnitNodeCreatedContext.
#[derive(Debug, Default, Clone)]
pub struct FRigVMUnitNodeCreatedContext {
    pub node_name: String,
    pub reason: ERigVMNodeCreatedReason,
    pub external_variables: Vec<FRigVMExternalVariable>,
    pub bound_pins: Vec<(String, String)>,
}

impl FRigVMUnitNodeCreatedContext {
    /// Return true when a known creation reason is set.
    pub fn is_valid(&self) -> bool {
        self.reason != ERigVMNodeCreatedReason::Unknown
    }

    /// Find an external variable by exact name.
    pub fn find_variable(&self, variable_name: &str) -> Option<&FRigVMExternalVariable> {
        self.external_variables
            .iter()
            .find(|v| v.def.name == variable_name)
    }

    /// Return the name of the first external variable matching an extended C++ type name.
    pub fn find_first_variable_of_type(&self, cpp_type_name: &str) -> Option<&str> {
        self.external_variables
            .iter()
            .find(|v| v.def.get_extended_cpp_type() == cpp_type_name)
            .map(|v| v.def.name.as_str())
    }

    /// Record a pin-to-variable binding scoped under this node's name.
    pub fn bind_pin_to_external_variable(&mut self, pin_path: &str, variable_path: &str) -> bool {
        if self.node_name.is_empty() || pin_path.is_empty() || variable_path.is_empty() {
            return false;
        }
        self.bound_pins.push((
            format!("{}.{pin_path}", self.node_name),
            variable_path.to_string(),
        ));
        true
    }
}

/// Struct upgrade descriptor matching UE 6 FRigVMStructUpgradeInfo.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMStructUpgradeInfo {
    pub node_path: String,
    pub old_struct: String,
    pub new_struct: String,
    pub new_dispatch_function: String,
    pub default_values: BTreeMap<String, String>,
    pub input_link_map: BTreeMap<String, String>,
    pub output_link_map: BTreeMap<String, String>,
    pub aggregate_pins: Vec<String>,
}

impl FRigVMStructUpgradeInfo {
    /// Return true when both old and new struct names are present and node_path is empty.
    pub fn is_valid(&self) -> bool {
        self.node_path.is_empty() && !self.old_struct.is_empty() && !self.new_struct.is_empty()
    }

    /// Look up the upgraded default value for a pin name.
    pub fn get_default_value_for_pin(&self, pin_name: &str) -> &str {
        self.default_values.get(pin_name).map_or("", String::as_str)
    }

    /// Store an upgraded default value for a pin name.
    pub fn set_default_value_for_pin(
        &mut self,
        pin_name: impl Into<String>,
        default_value: impl Into<String>,
    ) {
        self.default_values
            .insert(pin_name.into(), default_value.into());
    }

    /// Register a pin remap rule for input links, output links, or both.
    pub fn add_remapped_pin(
        &mut self,
        old_pin_path: impl Into<String>,
        new_pin_path: impl Into<String>,
        as_input: bool,
        as_output: bool,
    ) {
        let old_key = old_pin_path.into();
        let new_val = new_pin_path.into();
        if as_input {
            self.input_link_map.insert(old_key.clone(), new_val.clone());
        }
        if as_output {
            self.output_link_map.insert(old_key, new_val);
        }
    }

    /// Remap a pin path (or sub-pin path) using longest-prefix matching like UE 6 RemapPin.
    pub fn remap_pin(&self, pin_path: &str, is_input: bool, contains_node_name: bool) -> String {
        let (node_name, mut rel_path) = if contains_node_name {
            let Some((node, rest)) = pin_path.split_once('.') else {
                return pin_path.to_string();
            };
            (Some(node), rest.to_string())
        } else {
            (None, pin_path.to_string())
        };

        let link_map = if is_input {
            &self.input_link_map
        } else {
            &self.output_link_map
        };

        let mut best_prefix_len = 0usize;
        let mut best_replacement = String::new();
        for (old_key, new_val) in link_map {
            if *old_key == rel_path {
                rel_path = new_val.clone();
                best_replacement.clear();
                break;
            }
            let key_with_dot = format!("{old_key}.");
            if rel_path.starts_with(&key_with_dot) && key_with_dot.len() > best_prefix_len {
                best_prefix_len = key_with_dot.len();
                best_replacement = format!("{new_val}{}", &rel_path[old_key.len()..]);
            }
        }
        if !best_replacement.is_empty() {
            rel_path = best_replacement;
        }
        match node_name {
            Some(node) => format!("{node}.{rel_path}"),
            None => rel_path,
        }
    }

    /// Append an aggregate pin name, computing the next name from the previous pin if blank.
    pub fn add_aggregate_pin(&mut self, pin_name: &str) -> String {
        let resolved = if pin_name.is_empty() {
            let last = self.aggregate_pins.last().map_or("B", String::as_str);
            get_next_aggregate_name(last)
        } else {
            pin_name.to_string()
        };
        self.aggregate_pins.push(resolved.clone());
        resolved
    }
}

/// Compute normalized [0, 1] ratio for index in [0, count) matching FRigVMStruct::GetRatioFromIndex.
pub fn get_ratio_from_index(index: i32, count: i32) -> f32 {
    if count <= 1 {
        return 0.0;
    }
    let clamped = index.clamp(0, count - 1);
    (clamped as f32) / ((count - 1) as f32)
}

/// Derive the next aggregate pin name matching UE 6 FRigVMStruct::GetNextAggregateName.
pub fn get_next_aggregate_name(last_aggregate_pin_name: &str) -> String {
    if last_aggregate_pin_name.is_empty() || last_aggregate_pin_name.eq_ignore_ascii_case("None") {
        return last_aggregate_pin_name.to_string();
    }
    if last_aggregate_pin_name.chars().all(|c| c.is_ascii_digit())
        && let Ok(index) = last_aggregate_pin_name.parse::<i32>()
    {
        return (index + 1).to_string();
    }
    if last_aggregate_pin_name.len() == 1
        && let Some(b) = last_aggregate_pin_name.as_bytes().first().copied()
        && matches!(b, b'a'..=b'y' | b'A'..=b'Y')
    {
        return ((b + 1) as char).to_string();
    }
    if let Some((left, right)) = last_aggregate_pin_name.rsplit_once('_') {
        return format!("{left}_{}", get_next_aggregate_name(right));
    }
    format!("{last_aggregate_pin_name}_1")
}

/// Classify a property's pin direction from its metadata tags matching GetPinDirectionFromProperty.
pub fn get_pin_direction_from_property_meta(meta: &HashSet<&str>) -> ERigVMPinDirection {
    let is_input = meta.contains(FRigVMStructMeta::INPUT);
    let is_output = meta.contains(FRigVMStructMeta::OUTPUT);
    let is_io = meta.contains(FRigVMStructMeta::IO);
    let is_visible = meta.contains(FRigVMStructMeta::VISIBLE);
    let is_external = meta.contains(FRigVMStructMeta::EXTERNAL_VARIABLE);

    if is_external {
        if is_io || is_output || !is_input || meta.contains(FRigVMStructMeta::CONSTANT) {
            return ERigVMPinDirection::Hidden;
        }
        return ERigVMPinDirection::Input;
    }
    if is_visible {
        return ERigVMPinDirection::Visible;
    }
    if is_input {
        return if is_output {
            ERigVMPinDirection::IO
        } else {
            ERigVMPinDirection::Input
        };
    }
    if is_output {
        return ERigVMPinDirection::Output;
    }
    ERigVMPinDirection::Hidden
}

/// Validate control-flow block names matching FRigVMStruct::ValidateControlFlowBlocks.
pub fn validate_control_flow_blocks(blocks: &[&str]) -> Result<(), String> {
    if blocks.is_empty() {
        return Ok(());
    }
    if blocks.last() != Some(&FRigVMStructMeta::CONTROL_FLOW_COMPLETED) {
        return Err("Last control flow block must be 'Completed'".to_string());
    }
    let mut seen = HashSet::with_capacity(blocks.len());
    for block in blocks {
        if !seen.insert(*block) {
            return Err(format!("Duplicate control flow block '{block}'"));
        }
    }
    Ok(())
}

/// Export a runtime FRigVMValue into UE 6 fully qualified text syntax.
pub fn export_value_to_fully_qualified_text(value: &FRigVMValue, use_quotes: bool) -> String {
    match value {
        FRigVMValue::Bool(v) => if *v { "True" } else { "False" }.to_string(),
        FRigVMValue::Int(v) => v.to_string(),
        FRigVMValue::UInt(v) => v.to_string(),
        FRigVMValue::Float(v) => format!("{v:.6}"),
        FRigVMValue::Double(v) => format!("{v:.6}"),
        FRigVMValue::Name(v) => {
            if use_quotes {
                format!("\"{v}\"")
            } else {
                v.clone()
            }
        }
        FRigVMValue::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .map(|item| export_value_to_fully_qualified_text(item, true))
                .collect();
            join_strings(&parts, ",", Some("("), Some(")"))
        }
        FRigVMValue::Struct(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{k}={}",
                        export_value_to_fully_qualified_text(v, use_quotes)
                    )
                })
                .collect();
            join_strings(&parts, ",", Some("("), Some(")"))
        }
    }
}

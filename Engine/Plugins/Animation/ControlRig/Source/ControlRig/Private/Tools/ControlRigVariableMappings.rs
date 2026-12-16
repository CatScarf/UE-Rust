use crate::rig_hierarchy_defines::ERigControlType;
use rig_vm::rig_vm_variant::FRigVMVariant;
use std::collections::BTreeMap;

/// Named curve remapping pair matching UE 6 FControlRigVariableMappings::FControlRigCurveMapping.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigCurveMapping {
    pub target_name: String,
    pub source_name: String,
}

/// Custom property target kind matching UE 6 FCustomPropertyData::ECustomPropertyType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ECustomPropertyType {
    Variable = 0,
    Control = 1,
    #[default]
    Invalid = 2,
}

/// Descriptor for a custom variable or control input binding matching UE 6 FCustomPropertyData.
#[derive(Debug, Clone, PartialEq)]
pub struct FCustomPropertyData {
    pub target_name: String,
    pub property_type: ECustomPropertyType,
    pub control_type: ERigControlType,
    pub value: FRigVMVariant,
}

/// Collection of custom property bindings matching UE 6 FCustomPropertyMappings.
#[derive(Debug, Default, Clone)]
pub struct FCustomPropertyMappings {
    mappings: Vec<FCustomPropertyData>,
}

impl FCustomPropertyMappings {
    /// Reset all registered custom property entries.
    pub fn reset(&mut self) {
        self.mappings.clear();
    }

    /// Add a variable property binding.
    pub fn add_variable(&mut self, target_name: impl Into<String>, value: FRigVMVariant) {
        self.mappings.push(FCustomPropertyData {
            target_name: target_name.into(),
            property_type: ECustomPropertyType::Variable,
            control_type: ERigControlType::EulerTransform,
            value,
        });
    }

    /// Add a control property binding with an explicit control type.
    pub fn add_control(
        &mut self,
        control_type: ERigControlType,
        target_name: impl Into<String>,
        value: FRigVMVariant,
    ) {
        self.mappings.push(FCustomPropertyData {
            target_name: target_name.into(),
            property_type: ECustomPropertyType::Control,
            control_type,
            value,
        });
    }

    /// Return all registered custom property descriptors.
    pub fn mappings(&self) -> &[FCustomPropertyData] {
        &self.mappings
    }
}

/// Variable and curve I/O propagation cache matching UE 6 FControlRigVariableMappings.
#[derive(Debug, Default, Clone)]
pub struct FControlRigVariableMappings {
    pub source_to_dest_names: Vec<(String, String)>,
    pub custom_property_mappings: FCustomPropertyMappings,
    pub input_curve_mappings: Vec<FControlRigCurveMapping>,
    pub output_curve_mappings: Vec<FControlRigCurveMapping>,
    pub curve_input_to_control_index: BTreeMap<String, i32>,
    requires_init_after_construction: bool,
}

impl FControlRigVariableMappings {
    /// Record paired source and destination property names to propagate into the rig.
    pub fn initialize_properties(&mut self, source_names: &[String], dest_names: &[String]) {
        self.source_to_dest_names.clear();
        for (src, dst) in source_names.iter().zip(dest_names.iter()) {
            self.source_to_dest_names.push((src.clone(), dst.clone()));
        }
        self.requires_init_after_construction = !self.source_to_dest_names.is_empty();
    }

    /// Return true when cached bindings must be re-initialized after construction events.
    pub fn requires_init_after_construction(&self) -> bool {
        self.requires_init_after_construction
    }

    /// Propagate source property values into target rig variables using the configured mapping.
    pub fn propagate_input_properties(
        &self,
        source_values: &BTreeMap<String, FRigVMVariant>,
        target_variables: &mut BTreeMap<String, FRigVMVariant>,
    ) -> usize {
        let mut copied = 0;
        for (src, dst) in &self.source_to_dest_names {
            if let Some(val) = source_values.get(src) {
                target_variables.insert(dst.clone(), val.clone());
                copied += 1;
            }
        }
        copied
    }

    /// Propagate custom property bindings into target variables and control values.
    pub fn propagate_custom_input_properties(
        &self,
        target_variables: &mut BTreeMap<String, FRigVMVariant>,
        target_controls: &mut BTreeMap<String, FRigVMVariant>,
    ) -> usize {
        let mut applied = 0;
        for entry in self.custom_property_mappings.mappings() {
            match entry.property_type {
                ECustomPropertyType::Variable => {
                    target_variables.insert(entry.target_name.clone(), entry.value.clone());
                    applied += 1;
                }
                ECustomPropertyType::Control => {
                    target_controls.insert(entry.target_name.clone(), entry.value.clone());
                    applied += 1;
                }
                ECustomPropertyType::Invalid => {}
            }
        }
        applied
    }

    /// Cache sorted input and output curve mappings matching UE 6 CacheCurveMappings.
    pub fn cache_curve_mappings(
        &mut self,
        input_mappings: &BTreeMap<String, String>,
        output_mappings: &BTreeMap<String, String>,
    ) {
        self.input_curve_mappings = input_mappings
            .iter()
            .map(|(src, dst)| FControlRigCurveMapping {
                source_name: src.clone(),
                target_name: dst.clone(),
            })
            .collect();
        self.output_curve_mappings = output_mappings
            .iter()
            .map(|(src, dst)| FControlRigCurveMapping {
                source_name: src.clone(),
                target_name: dst.clone(),
            })
            .collect();
    }

    /// Copy curve input values from animation curves into rig curve storage.
    pub fn update_curve_inputs(
        &self,
        anim_curves: &BTreeMap<String, f32>,
        rig_curves: &mut BTreeMap<String, f32>,
    ) {
        for mapping in &self.input_curve_mappings {
            if let Some(&val) = anim_curves.get(&mapping.source_name) {
                rig_curves.insert(mapping.target_name.clone(), val);
            }
        }
    }

    /// Copy curve output values from rig curve storage back into animation curves.
    pub fn update_curve_outputs(
        &self,
        rig_curves: &BTreeMap<String, f32>,
        anim_curves: &mut BTreeMap<String, f32>,
    ) {
        for mapping in &self.output_curve_mappings {
            if let Some(&val) = rig_curves.get(&mapping.source_name) {
                anim_curves.insert(mapping.target_name.clone(), val);
            }
        }
    }

    /// Clear cached curve-to-control index bindings.
    pub fn reset_curves_input_to_control_cache(&mut self) {
        self.curve_input_to_control_index.clear();
    }
}

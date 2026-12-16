use std::collections::BTreeMap;

/// Input parameter widget hint matching `ENiagaraInputWidgetType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraInputWidgetType {
    #[default]
    Default,
    Slider,
    Volume,
    NumericDropdown,
    EnumStyle,
    SegmentedButtons,
}

impl ENiagaraInputWidgetType {
    /// Parse enum name string matching `UEnum::GetValueByNameString`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Default" => Some(Self::Default),
            "Slider" => Some(Self::Slider),
            "Volume" => Some(Self::Volume),
            "NumericDropdown" => Some(Self::NumericDropdown),
            "EnumStyle" => Some(Self::EnumStyle),
            "SegmentedButtons" => Some(Self::SegmentedButtons),
            _ => None,
        }
    }
}

/// Editor widget customization matching `FNiagaraInputParameterCustomization`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraInputParameterCustomization {
    pub widget_type: ENiagaraInputWidgetType,
    pub has_min_value: bool,
    pub min_value: f32,
    pub has_max_value: bool,
    pub max_value: f32,
    pub has_step_width: bool,
    pub step_width: f32,
}

impl FNiagaraInputParameterCustomization {
    /// Parse `WidgetType`, `ClampMin`, `ClampMax`, and `Delta` metadata matching `MakeFromProperty`.
    pub fn make_from_property_metadata(metadata: &BTreeMap<String, String>) -> Self {
        let mut out = Self::default();
        if let Some(widget_str) = metadata.get("WidgetType")
            && let Some(kind) = ENiagaraInputWidgetType::from_name(widget_str)
        {
            out.widget_type = kind;
        }
        if let Some(min_str) = metadata.get("ClampMin")
            && let Ok(val) = min_str.parse::<f32>()
        {
            out.has_min_value = true;
            out.min_value = val;
        }
        if let Some(max_str) = metadata.get("ClampMax")
            && let Ok(val) = max_str.parse::<f32>()
        {
            out.has_max_value = true;
            out.max_value = val;
        }
        if let Some(delta_str) = metadata.get("Delta")
            && let Ok(val) = delta_str.parse::<f32>()
        {
            out.has_step_width = true;
            out.step_width = val;
        }
        out
    }
}

/// Variable metadata descriptor matching UE `FNiagaraVariableMetaData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraVariableMetaData {
    pub description: String,
    pub category_name: String,
    pub advanced_display: bool,
    pub display_in_overview_stack: bool,
    pub inline_parameter_sort_priority: i32,
    pub edit_condition: String,
    pub visible_condition: String,
    pub property_meta_data: BTreeMap<String, String>,
    pub widget_customization: FNiagaraInputParameterCustomization,
    pub variable_guid: [u32; 4],
    pub cached_namespaceless_variable_name: String,
}

impl FNiagaraVariableMetaData {
    /// Copy user-editable (`CPF_Edit`) fields without overwriting internal GUID/cached name (`CopyUserEditableMetaData`).
    pub fn copy_user_editable_meta_data(&mut self, other: &Self) {
        self.description = other.description.clone();
        self.category_name = other.category_name.clone();
        self.advanced_display = other.advanced_display;
        self.display_in_overview_stack = other.display_in_overview_stack;
        self.inline_parameter_sort_priority = other.inline_parameter_sort_priority;
        self.edit_condition = other.edit_condition.clone();
        self.visible_condition = other.visible_condition.clone();
        self.property_meta_data = other.property_meta_data.clone();
        self.widget_customization = other.widget_customization.clone();
    }
}

use crate::FRigVMValue;
use crate::rig_vm_function::{ERigVMPinDirection, FRigVMExecuteArgument};
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_struct::FRigVMStructMeta;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::TRigVMTypeIndex;
use crate::rig_vm_variant::FRigVMLinearColor;

/// Captured screen print message emitted by FRigVMDispatchPrint when ScreenDuration >= 0.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMPrintScreenMessage {
    pub text: String,
    pub color: FRigVMLinearColor,
    pub duration: f32,
}

/// Debug printing dispatch matching UE 6 FRigVMDispatch_Print.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchPrint;

impl FRigVMDispatchPrint {
    pub const PREFIX_NAME: &str = "Prefix";
    pub const VALUE_NAME: &str = "Value";
    pub const ENABLED_NAME: &str = "Enabled";
    pub const SCREEN_DURATION_NAME: &str = "ScreenDuration";
    pub const SCREEN_COLOR_NAME: &str = "ScreenColor";

    /// Resolve operand index to Prefix, Value, Enabled, ScreenDuration, or ScreenColor.
    pub fn get_argument_name_for_operand_index(
        operand_index: i32,
        total_operands: i32,
    ) -> &'static str {
        const ARGS: [&str; 5] = [
            FRigVMDispatchPrint::PREFIX_NAME,
            FRigVMDispatchPrint::VALUE_NAME,
            FRigVMDispatchPrint::ENABLED_NAME,
            FRigVMDispatchPrint::SCREEN_DURATION_NAME,
            FRigVMDispatchPrint::SCREEN_COLOR_NAME,
        ];
        if total_operands != ARGS.len() as i32
            || operand_index < 0
            || operand_index >= total_operands
        {
            return "None";
        }
        ARGS[operand_index as usize]
    }

    /// Build the five print template arguments.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let string_idx = registry.get_type_index_from_cpp_type("FString");
        let bool_idx = registry.get_type_index_from_cpp_type("bool");
        let float_idx = registry.get_type_index_from_cpp_type("float");
        let color_idx = registry.get_type_index_from_cpp_type("FLinearColor");
        vec![
            FRigVMTemplateArgument::from_types(
                Self::PREFIX_NAME,
                ERigVMPinDirection::Input,
                vec![string_idx],
            ),
            FRigVMTemplateArgument::from_categories(
                Self::VALUE_NAME,
                ERigVMPinDirection::Input,
                vec![
                    ERigVMTemplateTypeCategory::SingleAnyValue,
                    ERigVMTemplateTypeCategory::ArrayAnyValue,
                ],
            ),
            FRigVMTemplateArgument::from_types(
                Self::ENABLED_NAME,
                ERigVMPinDirection::Input,
                vec![bool_idx],
            ),
            FRigVMTemplateArgument::from_types(
                Self::SCREEN_DURATION_NAME,
                ERigVMPinDirection::Input,
                vec![float_idx],
            ),
            FRigVMTemplateArgument::from_types(
                Self::SCREEN_COLOR_NAME,
                ERigVMPinDirection::Input,
                vec![color_idx],
            ),
        ]
    }

    /// Return the single IO ExecuteContext execute argument.
    pub fn get_execute_arguments(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMExecuteArgument> {
        vec![FRigVMExecuteArgument::new(
            FRigVMStructMeta::EXECUTE_CONTEXT,
            ERigVMPinDirection::IO,
            registry.type_index().execute,
        )]
    }

    /// Bind Value to the new type index while preserving fixed input types.
    pub fn on_new_argument_type(
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        map.insert(
            Self::PREFIX_NAME.to_string(),
            registry.get_type_index_from_cpp_type("FString"),
        );
        map.insert(Self::VALUE_NAME.to_string(), type_index);
        map.insert(
            Self::ENABLED_NAME.to_string(),
            registry.get_type_index_from_cpp_type("bool"),
        );
        map.insert(
            Self::SCREEN_DURATION_NAME.to_string(),
            registry.get_type_index_from_cpp_type("float"),
        );
        map.insert(
            Self::SCREEN_COLOR_NAME.to_string(),
            registry.get_type_index_from_cpp_type("FLinearColor"),
        );
        map
    }

    /// Return default pin values for Enabled ("True") and ScreenDuration ("0.0").
    pub fn get_argument_default_value(argument_name: &str) -> &'static str {
        if argument_name == Self::ENABLED_NAME {
            return "True";
        }
        if argument_name == Self::SCREEN_DURATION_NAME {
            return "0.0";
        }
        ""
    }

    /// Mark ScreenColor as DetailsOnly=True matching UE 6.
    pub fn get_argument_meta_data(argument_name: &str, meta_data_key: &str) -> &'static str {
        if argument_name == Self::SCREEN_COLOR_NAME
            && meta_data_key == FRigVMStructMeta::DETAILS_ONLY
        {
            return "True";
        }
        ""
    }

    /// Format a RigVMValue for UE 6 Print output and emit to log and optional screen sink.
    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        vm_name: &str,
        instruction_index: i32,
        prefix: &str,
        value: &FRigVMValue,
        enabled: bool,
        screen_duration: f32,
        screen_color: FRigVMLinearColor,
        log: Option<&mut FRigVMLog>,
        screen_messages: Option<&mut Vec<FRigVMPrintScreenMessage>>,
    ) {
        if !enabled {
            return;
        }
        let exported = format_rig_vm_value_text(value);
        let log_line = format!("{vm_name}[{instruction_index:04}] {prefix}{exported}");
        if let Some(vm_log) = log {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Info, false),
                "Print",
                instruction_index,
                &log_line,
            );
        }
        if screen_duration >= 0.0
            && let Some(messages) = screen_messages
        {
            messages.push(FRigVMPrintScreenMessage {
                text: format!("[{instruction_index:04}] {prefix}{exported}"),
                color: screen_color,
                duration: screen_duration,
            });
        }
    }
}

/// Export an FRigVMValue into Unreal property text representation.
pub fn format_rig_vm_value_text(value: &FRigVMValue) -> String {
    match value {
        FRigVMValue::Bool(v) => {
            if *v {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        FRigVMValue::Int(v) => v.to_string(),
        FRigVMValue::UInt(v) => v.to_string(),
        FRigVMValue::Float(v) => format!("{v}"),
        FRigVMValue::Double(v) => format!("{v}"),
        FRigVMValue::Name(s) => s.clone(),
        FRigVMValue::Array(items) => {
            let parts: Vec<String> = items.iter().map(format_rig_vm_value_text).collect();
            format!("({})", parts.join(","))
        }
        FRigVMValue::Struct(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}={}", format_rig_vm_value_text(v)))
                .collect();
            format!("({})", parts.join(","))
        }
    }
}

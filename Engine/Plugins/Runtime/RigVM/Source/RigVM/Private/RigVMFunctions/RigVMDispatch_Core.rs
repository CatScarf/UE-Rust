use crate::FRigVMValue;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::TRigVMTypeIndex;

/// Base metadata shared by core RigVM dispatch factories matching UE 6 FRigVMDispatch_CoreBase.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchCoreBase;

impl FRigVMDispatchCoreBase {
    pub const CATEGORY: &str = "Core";
    pub const NODE_COLOR: [f32; 4] = [0.762_745, 1.0, 0.0, 0.329_412];
}

/// Core equality dispatch matching UE 6 FRigVMDispatch_CoreEquals.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchCoreEquals {
    pub invert: bool,
}

impl FRigVMDispatchCoreEquals {
    pub const A_NAME: &str = "A";
    pub const B_NAME: &str = "B";
    pub const RESULT_NAME: &str = "Result";

    /// Construct an equality dispatch node.
    pub fn equals() -> Self {
        Self { invert: false }
    }

    /// Construct an inequality dispatch node matching FRigVMDispatch_CoreNotEquals.
    pub fn not_equals() -> Self {
        Self { invert: true }
    }

    /// Map an operand index to its UE 6 argument name.
    pub fn get_argument_name_for_operand_index(
        operand_index: i32,
        total_operands: i32,
    ) -> &'static str {
        const ARGS: [&str; 3] = [
            FRigVMDispatchCoreEquals::A_NAME,
            FRigVMDispatchCoreEquals::B_NAME,
            FRigVMDispatchCoreEquals::RESULT_NAME,
        ];
        if total_operands != ARGS.len() as i32
            || operand_index < 0
            || operand_index >= total_operands
        {
            return "None";
        }
        ARGS[operand_index as usize]
    }

    /// Build the UE 6 template argument descriptors for A, B, and Result.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let cats = vec![
            ERigVMTemplateTypeCategory::SingleAnyValue,
            ERigVMTemplateTypeCategory::ArrayAnyValue,
        ];
        let bool_idx = registry.get_type_index_from_cpp_type("bool");
        vec![
            FRigVMTemplateArgument::from_categories(
                Self::A_NAME,
                ERigVMPinDirection::Input,
                cats.clone(),
            ),
            FRigVMTemplateArgument::from_categories(Self::B_NAME, ERigVMPinDirection::Input, cats),
            FRigVMTemplateArgument::from_types(
                Self::RESULT_NAME,
                ERigVMPinDirection::Output,
                vec![bool_idx],
            ),
        ]
    }

    /// Resolve matching argument types when any operand adopts a concrete type.
    pub fn on_new_argument_type(
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut types = FRigVMTemplateTypeMap::new();
        types.insert(Self::A_NAME.to_string(), type_index);
        types.insert(Self::B_NAME.to_string(), type_index);
        types.insert(
            Self::RESULT_NAME.to_string(),
            registry.get_type_index_from_cpp_type("bool"),
        );
        types
    }

    /// Invert the comparison result when executing as CoreNotEquals.
    pub fn adapt_result(&self, result: bool) -> bool {
        if self.invert { !result } else { result }
    }

    /// Compare two RigVM values using UE 6 exact equality semantics.
    pub fn execute(&self, a: &FRigVMValue, b: &FRigVMValue) -> bool {
        let equal = values_identical(a, b);
        self.adapt_result(equal)
    }
}

/// Core inequality dispatch matching UE 6 FRigVMDispatch_CoreNotEquals.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchCoreNotEquals;

impl FRigVMDispatchCoreNotEquals {
    /// Return the template argument infos for NotEquals.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        FRigVMDispatchCoreEquals::get_argument_infos(registry)
    }

    /// Compare two RigVM values and return true when they differ.
    pub fn execute(a: &FRigVMValue, b: &FRigVMValue) -> bool {
        FRigVMDispatchCoreEquals::not_equals().execute(a, b)
    }
}

/// Compare two FRigVMValue instances with case-sensitive name/string equality and float tolerance.
pub fn values_identical(a: &FRigVMValue, b: &FRigVMValue) -> bool {
    match (a, b) {
        (FRigVMValue::Bool(x), FRigVMValue::Bool(y)) => x == y,
        (FRigVMValue::Int(x), FRigVMValue::Int(y)) => x == y,
        (FRigVMValue::UInt(x), FRigVMValue::UInt(y)) => x == y,
        (FRigVMValue::Float(x), FRigVMValue::Float(y)) => x == y,
        (FRigVMValue::Double(x), FRigVMValue::Double(y)) => x == y,
        (FRigVMValue::Name(x), FRigVMValue::Name(y)) => x == y,
        (FRigVMValue::Array(xs), FRigVMValue::Array(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys.iter())
                    .all(|(lhs, rhs)| values_identical(lhs, rhs))
        }
        (FRigVMValue::Struct(xs), FRigVMValue::Struct(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .all(|(k, v)| ys.get(k).is_some_and(|rv| values_identical(v, rv)))
        }
        _ => false,
    }
}

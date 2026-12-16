use crate::rig_vm_log::ERigVMLogSeverity;

/// Workflow invocation bitflags matching UE 6 ERigVMUserWorkflowType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMUserWorkflowType {
    #[default]
    Invalid = 0,
    NodeContext = 0x01,
    PinContext = 0x02,
    OnPinDefaultChanged = 0x04,
    NodeContextButton = 0x08,
    All = 0x0F,
}

impl ERigVMUserWorkflowType {
    /// Return true when this workflow flag overlaps a requested workflow mask.
    pub const fn matches_mask(self, mask: Self) -> bool {
        ((self as u8) & (mask as u8)) != 0
    }
}

/// Interactive workflow action offered by a RigVM node matching UE 6 FRigVMUserWorkflow.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMUserWorkflow {
    pub title: String,
    pub tooltip: String,
    pub workflow_type: ERigVMUserWorkflowType,
    pub options_class_name: String,
    pub bound: bool,
}

impl FRigVMUserWorkflow {
    /// Construct a bound workflow action descriptor.
    pub fn new(
        title: impl Into<String>,
        tooltip: impl Into<String>,
        workflow_type: ERigVMUserWorkflowType,
        options_class_name: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            tooltip: tooltip.into(),
            workflow_type,
            options_class_name: options_class_name.into(),
            bound: true,
        }
    }

    /// Return true when workflow type, options class, and action binding are all valid.
    pub fn is_valid(&self) -> bool {
        self.workflow_type != ERigVMUserWorkflowType::Invalid
            && !self.options_class_name.is_empty()
            && self.bound
    }

    /// Validate that an options instance matches this workflow's configured options class.
    pub fn validate_options(&self, options: &URigVMUserWorkflowOptions) -> bool {
        options.is_valid() && options.class_name == self.options_class_name
    }
}

/// Captured diagnostic message reported through URigVMUserWorkflowOptions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMWorkflowReport {
    pub severity: ERigVMLogSeverity,
    pub message: String,
}

/// Runtime options object passed to a RigVM workflow action matching URigVMUserWorkflowOptions.
#[derive(Debug, Default, Clone)]
pub struct URigVMUserWorkflowOptions {
    pub class_name: String,
    pub subject_path: String,
    pub workflow: FRigVMUserWorkflow,
    pub editable_property_count: usize,
    pub reports: Vec<FRigVMWorkflowReport>,
}

impl URigVMUserWorkflowOptions {
    /// Return true when a valid subject object path is bound.
    pub fn is_valid(&self) -> bool {
        !self.subject_path.is_empty()
    }

    /// Return true when the options object exposes user-editable properties requiring a dialog.
    pub const fn requires_dialog(&self) -> bool {
        self.editable_property_count > 0
    }

    /// Record a diagnostic report emitted by the workflow callback.
    pub fn report(&mut self, severity: ERigVMLogSeverity, message: impl Into<String>) {
        self.reports.push(FRigVMWorkflowReport {
            severity,
            message: message.into(),
        });
    }

    /// Record an error message on the workflow options.
    pub fn report_error(&mut self, message: impl Into<String>) {
        self.report(ERigVMLogSeverity::Error, message);
    }

    /// Record a warning message on the workflow options.
    pub fn report_warning(&mut self, message: impl Into<String>) {
        self.report(ERigVMLogSeverity::Warning, message);
    }

    /// Record an informational message on the workflow options.
    pub fn report_info(&mut self, message: impl Into<String>) {
        self.report(ERigVMLogSeverity::Info, message);
    }
}

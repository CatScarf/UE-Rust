use crate::rig_hierarchy_defines::FRigElementKey;
use rig_vm::rig_vm_draw_interface::FRigVMDrawInterface;

/// Validation message severity matching UE 6 EMessageSeverity::Type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EControlRigValidationSeverity {
    Error,
    PerformanceWarning,
    Warning,
    Info,
}

/// Recorded validation diagnostic emitted during a validation pass.
#[derive(Debug, Clone, PartialEq)]
pub struct FControlRigValidationReport {
    pub severity: EControlRigValidationSeverity,
    pub key: FRigElementKey,
    pub quality: f32,
    pub message: String,
}

/// Validation report collector and draw interface matching UE 6 FControlRigValidationContext.
#[derive(Debug, Default, Clone)]
pub struct FControlRigValidationContext {
    pub reports: Vec<FControlRigValidationReport>,
    pub draw_interface: FRigVMDrawInterface,
}

impl FControlRigValidationContext {
    /// Clear all previously recorded validation reports.
    pub fn clear(&mut self) {
        self.reports.clear();
    }

    /// Report a general validation message without a specific element key.
    pub fn report(&mut self, severity: EControlRigValidationSeverity, message: impl Into<String>) {
        self.report_with_quality(severity, FRigElementKey::default(), f32::MAX, message);
    }

    /// Report a validation message associated with a rig element key.
    pub fn report_for_key(
        &mut self,
        severity: EControlRigValidationSeverity,
        key: FRigElementKey,
        message: impl Into<String>,
    ) {
        self.report_with_quality(severity, key, f32::MAX, message);
    }

    /// Report a validation message with an explicit quality score.
    pub fn report_with_quality(
        &mut self,
        severity: EControlRigValidationSeverity,
        key: FRigElementKey,
        quality: f32,
        message: impl Into<String>,
    ) {
        self.reports.push(FControlRigValidationReport {
            severity,
            key,
            quality,
            message: message.into(),
        });
    }

    /// Return the human-readable display name for a standard ControlRig event.
    pub fn display_name_for_event(&self, event_name: &str) -> String {
        match event_name {
            "ForwardsSolve" => "Forwards Solve".to_string(),
            "BackwardsSolve" => "Backwards Solve".to_string(),
            "PrepareForExecution" => "Construction Event".to_string(),
            other => other.to_string(),
        }
    }
}

/// Snapshot view of a ControlRig subject provided to validation passes.
pub trait IControlRigValidationSubject {
    /// Return the currently configured event queue names.
    fn event_queue(&self) -> &[String];

    /// Return all element keys and their current global transforms or curve values.
    fn pose_elements(&self) -> Vec<(FRigElementKey, ue_core::transform::FTransform, f32)>;

    /// Query the current global transform for an element key.
    fn global_transform(&self, key: &FRigElementKey) -> Option<ue_core::transform::FTransform>;

    /// Query the current curve value for a curve element key.
    fn curve_value(&self, key: &FRigElementKey) -> Option<f32>;

    /// Return true when the given element key is selected.
    fn is_selected(&self, key: &FRigElementKey) -> bool;
}

/// Abstract validation pass interface matching UE 6 UControlRigValidationPass.
pub trait IControlRigValidationPass {
    /// Return the unique pass type name.
    fn pass_name(&self) -> &'static str;

    /// Called whenever the validated ControlRig subject changes.
    fn on_subject_changed(
        &mut self,
        _subject: &dyn IControlRigValidationSubject,
        _context: &mut FControlRigValidationContext,
    ) {
    }

    /// Called whenever the validated ControlRig initializes.
    fn on_initialize(
        &mut self,
        _subject: &dyn IControlRigValidationSubject,
        _context: &mut FControlRigValidationContext,
    ) {
    }

    /// Called whenever the validated ControlRig executes an event.
    fn on_event(
        &mut self,
        _subject: &dyn IControlRigValidationSubject,
        _event_name: &str,
        _context: &mut FControlRigValidationContext,
    ) {
    }
}

/// Coordinator executing registered validation passes matching UE 6 UControlRigValidator.
#[derive(Default)]
pub struct UControlRigValidator {
    passes: Vec<Box<dyn IControlRigValidationPass>>,
    pub context: FControlRigValidationContext,
}

impl UControlRigValidator {
    /// Register a validation pass if no pass with the same name is already present.
    pub fn add_pass(
        &mut self,
        mut pass: Box<dyn IControlRigValidationPass>,
        subject: Option<&dyn IControlRigValidationSubject>,
    ) -> bool {
        if self
            .passes
            .iter()
            .any(|p| p.pass_name() == pass.pass_name())
        {
            return false;
        }
        if let Some(rig) = subject {
            pass.on_subject_changed(rig, &mut self.context);
            pass.on_initialize(rig, &mut self.context);
        }
        self.passes.push(pass);
        true
    }

    /// Remove a validation pass by its pass name.
    pub fn remove_pass(&mut self, pass_name: &str) -> bool {
        let before = self.passes.len();
        self.passes.retain(|p| p.pass_name() != pass_name);
        self.passes.len() != before
    }

    /// Return the number of registered validation passes.
    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }

    /// Notify all passes that the ControlRig subject initialized.
    pub fn on_control_rig_initialized(&mut self, subject: &dyn IControlRigValidationSubject) {
        self.context.clear();
        for pass in &mut self.passes {
            pass.on_initialize(subject, &mut self.context);
        }
    }

    /// Notify all passes that the ControlRig executed an event.
    pub fn on_control_rig_executed(
        &mut self,
        subject: &dyn IControlRigValidationSubject,
        event_name: &str,
    ) {
        for pass in &mut self.passes {
            pass.on_event(subject, event_name, &mut self.context);
        }
    }
}

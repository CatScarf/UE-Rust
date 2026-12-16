/// Per-project ControlRig pose asset save directory settings matching UE 6 UControlRigPoseProjectSettings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UControlRigPoseProjectSettings {
    pub root_save_dirs: Vec<String>,
}

impl Default for UControlRigPoseProjectSettings {
    /// Initialize with UE 6's default `ControlRig/Pose` content directory.
    fn default() -> Self {
        Self {
            root_save_dirs: vec!["ControlRig/Pose".to_string()],
        }
    }
}

impl UControlRigPoseProjectSettings {
    /// Return all configured pose asset directory paths.
    pub fn asset_paths(&self) -> &[String] {
        &self.root_save_dirs
    }
}

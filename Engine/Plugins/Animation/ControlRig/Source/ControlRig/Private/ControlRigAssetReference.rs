use crate::rig_hierarchy_defines::persistent_name_hash;

/// Strong reference to either a legacy Blueprint ControlRig class or a runtime ControlRig asset matching UE 6 FControlRigAssetStrongReference.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FControlRigAssetStrongReference {
    blueprint_rig_class: Option<String>,
    control_rig_asset: Option<String>,
}

impl FControlRigAssetStrongReference {
    /// Construct a strong reference to a legacy ControlRig Blueprint class path.
    pub fn from_blueprint_class(class_path: impl Into<String>) -> Self {
        let p = class_path.into();
        Self {
            blueprint_rig_class: (!p.is_empty()).then_some(p),
            control_rig_asset: None,
        }
    }

    /// Construct a strong reference to a Blueprint-independent UControlRigRuntimeAsset path.
    pub fn from_runtime_asset(asset_path: impl Into<String>) -> Self {
        let p = asset_path.into();
        Self {
            blueprint_rig_class: None,
            control_rig_asset: (!p.is_empty()).then_some(p),
        }
    }

    /// Clear both branches to an invalid empty reference.
    pub fn reset(&mut self) {
        self.blueprint_rig_class = None;
        self.control_rig_asset = None;
    }

    /// Return true when either a Blueprint class or runtime asset is populated.
    pub fn is_valid(&self) -> bool {
        self.blueprint_rig_class.is_some() || self.control_rig_asset.is_some()
    }

    /// Return the Blueprint class path if populated.
    pub fn blueprint_class(&self) -> Option<&str> {
        self.blueprint_rig_class.as_deref()
    }

    /// Return the runtime asset path if populated.
    pub fn control_rig_asset(&self) -> Option<&str> {
        self.control_rig_asset.as_deref()
    }

    /// Return the full path name of whichever branch is set, or empty string if invalid.
    pub fn path_name(&self) -> &str {
        self.control_rig_asset
            .as_deref()
            .or(self.blueprint_rig_class.as_deref())
            .unwrap_or("")
    }

    /// Return the short asset/class name extracted from the path.
    pub fn name(&self) -> &str {
        let path = self.path_name();
        path.rsplit(['/', '.']).next().unwrap_or("")
    }

    /// Return the override root prefix (`"Variables->"` for runtime assets, `""` for Blueprint classes).
    pub fn override_root_path(&self) -> &'static str {
        if self.control_rig_asset.is_some() {
            "Variables->"
        } else {
            ""
        }
    }

    /// Compute a persistent hash over the active reference path.
    pub fn hash_value(&self) -> u32 {
        persistent_name_hash(self.path_name())
    }

    /// Convert to a non-owning soft reference without I/O.
    pub fn to_soft_reference(&self) -> FControlRigAssetSoftReference {
        FControlRigAssetSoftReference {
            blueprint_rig_class: self.blueprint_rig_class.clone(),
            control_rig_asset: self.control_rig_asset.clone(),
        }
    }
}

/// Soft asset/class path reference matching UE 6 FControlRigAssetSoftReference.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FControlRigAssetSoftReference {
    blueprint_rig_class: Option<String>,
    control_rig_asset: Option<String>,
}

impl FControlRigAssetSoftReference {
    /// Classify a soft object path (`_C` or `/Script/` -> class; otherwise runtime asset).
    pub fn from_asset_path(asset_path: impl Into<String>) -> Self {
        let path = asset_path.into();
        if path.is_empty() {
            return Self::default();
        }
        if path.ends_with("_C") || path.starts_with("/Script/") {
            Self {
                blueprint_rig_class: Some(path),
                control_rig_asset: None,
            }
        } else {
            Self {
                blueprint_rig_class: None,
                control_rig_asset: Some(path),
            }
        }
    }

    /// Return true when either soft reference path is populated.
    pub fn is_valid(&self) -> bool {
        self.blueprint_rig_class.is_some() || self.control_rig_asset.is_some()
    }

    /// Return the path name of whichever branch is set.
    pub fn path_name(&self) -> &str {
        self.control_rig_asset
            .as_deref()
            .or(self.blueprint_rig_class.as_deref())
            .unwrap_or("")
    }

    /// Resolve into a strong reference carrying the same path branch.
    pub fn load_strong_reference(&self) -> FControlRigAssetStrongReference {
        FControlRigAssetStrongReference {
            blueprint_rig_class: self.blueprint_rig_class.clone(),
            control_rig_asset: self.control_rig_asset.clone(),
        }
    }
}

use crate::control_rig_asset_reference::{
    FControlRigAssetSoftReference, FControlRigAssetStrongReference,
};

/// Blueprint conversion and inspection helpers matching UE 6 UControlRigAssetReferenceLibrary.
pub struct UControlRigAssetReferenceLibrary;

impl UControlRigAssetReferenceLibrary {
    /// Return true when a strong reference holds a class or runtime asset.
    pub fn is_strong_reference_valid(reference: &FControlRigAssetStrongReference) -> bool {
        reference.is_valid()
    }

    /// Return true when a soft reference holds a class or runtime asset path.
    pub fn is_soft_reference_valid(reference: &FControlRigAssetSoftReference) -> bool {
        reference.is_valid()
    }

    /// Resolve a soft reference into a strong reference.
    pub fn strong_reference_from_soft_reference(
        reference: &FControlRigAssetSoftReference,
    ) -> FControlRigAssetStrongReference {
        reference.load_strong_reference()
    }

    /// Convert a strong reference into a soft reference without I/O.
    pub fn soft_reference_from_strong_reference(
        reference: &FControlRigAssetStrongReference,
    ) -> FControlRigAssetSoftReference {
        reference.to_soft_reference()
    }

    /// Wrap a class path into a strong reference.
    pub fn conv_class_to_strong_reference(class_path: &str) -> FControlRigAssetStrongReference {
        FControlRigAssetStrongReference::from_blueprint_class(class_path)
    }

    /// Wrap a runtime asset path into a strong reference.
    pub fn conv_runtime_asset_to_strong_reference(
        asset_path: &str,
    ) -> FControlRigAssetStrongReference {
        FControlRigAssetStrongReference::from_runtime_asset(asset_path)
    }

    /// Return the path name of a strong reference.
    pub fn strong_reference_path_name(reference: &FControlRigAssetStrongReference) -> String {
        reference.path_name().to_string()
    }

    /// Return the path name of a soft reference.
    pub fn soft_reference_path_name(reference: &FControlRigAssetSoftReference) -> String {
        reference.path_name().to_string()
    }
}

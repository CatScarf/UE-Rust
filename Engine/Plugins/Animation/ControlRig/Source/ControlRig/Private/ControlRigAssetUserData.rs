use crate::control_rig_gizmo_library::UControlRigShapeLibrary;

/// Namespaced user data exposing a linked ControlRig shape library matching UE 6 UControlRigShapeLibraryLink.
#[derive(Debug, Default, Clone)]
pub struct UControlRigShapeLibraryLink {
    pub namespace: String,
    pub shape_library_path: String,
    pub shape_library_cached: Option<UControlRigShapeLibrary>,
    shape_names: Vec<String>,
}

impl UControlRigShapeLibraryLink {
    pub const DEFAULT_SHAPE_PATH: &'static str = "DefaultShape";
    pub const SHAPE_NAMES_PATH: &'static str = "ShapeNames";

    /// Assign a shape library and refresh cached shape names.
    pub fn set_shape_library(
        &mut self,
        path: impl Into<String>,
        library: Option<UControlRigShapeLibrary>,
    ) {
        self.shape_library_path = path.into();
        self.shape_library_cached = library;
        self.update_shape_library_cache();
    }

    /// Refresh cached shape names from the loaded shape library.
    pub fn update_shape_library_cache(&mut self) {
        self.shape_names = self
            .shape_library_cached
            .as_ref()
            .map_or_else(Vec::new, UControlRigShapeLibrary::sorted_shape_names);
    }

    /// Query `"DefaultShape"` or `"ShapeNames"` user data paths.
    pub fn query_user_data(&self, path: &str) -> Result<Vec<String>, String> {
        let Some(lib) = &self.shape_library_cached else {
            return Err(format!(
                "User data path '{path}' could not be found (ShapeLibrary not provided)"
            ));
        };
        if path.eq_ignore_ascii_case(Self::DEFAULT_SHAPE_PATH) {
            Ok(vec![lib.default_shape.shape_name.clone()])
        } else if path.eq_ignore_ascii_case(Self::SHAPE_NAMES_PATH) {
            Ok(self.shape_names.clone())
        } else {
            Err(format!("Unknown shape library user data path '{path}'"))
        }
    }
}

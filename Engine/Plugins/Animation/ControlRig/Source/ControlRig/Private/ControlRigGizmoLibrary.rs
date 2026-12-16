use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use rig_vm::rig_vm_math_library as math_lib;
use std::collections::BTreeMap;
use ue_core::transform::{FQuat, FTransform};

/// Control shape mesh/transform descriptor matching UE 6 FControlRigShapeDefinition.
#[derive(Debug, Clone, PartialEq)]
pub struct FControlRigShapeDefinition {
    pub shape_name: String,
    pub transform: FTransform,
    pub shape_proxy_path: String,
}

impl Default for FControlRigShapeDefinition {
    /// Initialize default shape named `"Default"` at identity transform.
    fn default() -> Self {
        Self {
            shape_name: "Default".to_string(),
            transform: FTransform::identity(),
            shape_proxy_path: String::new(),
        }
    }
}

/// Control shape library asset matching UE 6 UControlRigShapeLibrary.
#[derive(Debug, Clone, PartialEq)]
pub struct UControlRigShapeLibrary {
    pub library_name: String,
    pub default_shape: FControlRigShapeDefinition,
    pub default_material_path: String,
    pub xray_material_path: String,
    pub material_color_parameter: String,
    pub material_hovered_parameter: String,
    pub material_hovered_color_parameter: String,
    pub shapes: Vec<FControlRigShapeDefinition>,
}

impl Default for UControlRigShapeLibrary {
    /// Construct an empty shape library with default shape definition.
    fn default() -> Self {
        Self {
            library_name: String::new(),
            default_shape: FControlRigShapeDefinition::default(),
            default_material_path: String::new(),
            xray_material_path: String::new(),
            material_color_parameter: "Color".to_string(),
            material_hovered_parameter: String::new(),
            material_hovered_color_parameter: String::new(),
            shapes: Vec::new(),
        }
    }
}

impl UControlRigShapeLibrary {
    /// Look up a shape by case-insensitive name, optionally falling back to `default_shape`.
    pub fn shape_by_name(
        &self,
        name: &str,
        use_default_if_not_found: bool,
    ) -> Option<&FControlRigShapeDefinition> {
        if self.default_shape.shape_name.eq_ignore_ascii_case(name) {
            return Some(&self.default_shape);
        }
        if let Some(found) = self
            .shapes
            .iter()
            .find(|s| s.shape_name.eq_ignore_ascii_case(name))
        {
            return Some(found);
        }
        use_default_if_not_found.then_some(&self.default_shape)
    }

    /// Format a shape name with optional library namespace prefix matching GetShapeName.
    pub fn format_shape_name(
        &self,
        use_namespace: bool,
        library_name_map: &BTreeMap<String, String>,
        shape: &FControlRigShapeDefinition,
    ) -> String {
        if !use_namespace {
            return shape.shape_name.clone();
        }
        let lib_name = library_name_map
            .get(&self.library_name)
            .map_or(self.library_name.as_str(), String::as_str);
        format!("{lib_name}.{}", shape.shape_name)
    }

    /// Return sorted shape names across the library.
    pub fn sorted_shape_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.shapes.iter().map(|s| s.shape_name.clone()).collect();
        names.sort_by_key(|a| a.to_ascii_lowercase());
        names
    }

    /// Compose a shape transform under a possibly non-uniformly scaled parent matching UE 6 ComposeShapeTransform.
    pub fn compose_shape_transform(
        shape_transform: &FTransform,
        parent_transform: &FTransform,
    ) -> FTransform {
        let mut result = FRigVMFunctionMathTransformOps::mul(shape_transform, parent_transform);
        let ps = parent_transform.scale;
        let uniform = (ps[0] - ps[1]).abs() <= 1.0e-6 && (ps[1] - ps[2]).abs() <= 1.0e-6;
        let sr = shape_transform.rotation;
        let rot_id = sr.0[0].abs() <= 1.0e-6
            && sr.0[1].abs() <= 1.0e-6
            && sr.0[2].abs() <= 1.0e-6
            && (sr.0[3].abs() - 1.0).abs() <= 1.0e-6;
        if uniform || rot_id {
            return result;
        }
        let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
        let parent_signs = [sign(ps[0]), sign(ps[1]), sign(ps[2])];
        let mirror = parent_signs[0] * parent_signs[1] * parent_signs[2];
        let d = [
            parent_signs[0] * mirror,
            parent_signs[1] * mirror,
            parent_signs[2] * mirror,
        ];
        let half_turn = if d[0] < 0.0 && d[1] < 0.0 {
            FQuat([0.0, 0.0, 1.0, 0.0])
        } else if d[0] < 0.0 && d[2] < 0.0 {
            FQuat([0.0, 1.0, 0.0, 0.0])
        } else if d[1] < 0.0 && d[2] < 0.0 {
            FQuat([1.0, 0.0, 0.0, 0.0])
        } else {
            FQuat([0.0, 0.0, 0.0, 1.0])
        };
        let (ax, ay, az) = math_lib::quat_axes(sr);
        let shape_axes = [ax, ay, az];
        let mut scale = shape_transform.scale;
        for axis in 0..3 {
            let stretched = math_lib::vec3_mul(shape_axes[axis], ps);
            scale[axis] *= math_lib::vec3_len(stretched) * mirror;
        }
        result.rotation = math_lib::quat_normalize(math_lib::quat_mul(
            math_lib::quat_mul(parent_transform.rotation, half_turn),
            sr,
        ));
        result.scale = scale;
        result
    }
}

/// Registry mapping shape proxy class names to component class names matching UE 6 FShapeProxyComponentProviderRegistry.
#[derive(Debug, Default, Clone)]
pub struct FShapeProxyComponentProviderRegistry {
    proxy_to_component: BTreeMap<String, String>,
}

impl FShapeProxyComponentProviderRegistry {
    /// Register default StaticMesh and SkeletalMesh shape proxy providers.
    pub fn register_default_providers(&mut self) {
        self.register_provider("StaticMesh", "StaticMeshComponent");
        self.register_provider("SkeletalMesh", "SkeletalMeshComponent");
    }

    /// Register a proxy class name to component class name mapping.
    pub fn register_provider(
        &mut self,
        proxy_class: impl Into<String>,
        component_class: impl Into<String>,
    ) {
        self.proxy_to_component
            .insert(proxy_class.into(), component_class.into());
    }

    /// Return whether `proxy_class` is supported as a control shape proxy.
    pub fn is_shape_proxy_supported(&self, proxy_class: &str) -> bool {
        self.proxy_to_component.contains_key(proxy_class)
    }

    /// Look up the component class name for `proxy_class`.
    pub fn proxy_component_class(&self, proxy_class: &str) -> Option<&str> {
        self.proxy_to_component.get(proxy_class).map(String::as_str)
    }
}

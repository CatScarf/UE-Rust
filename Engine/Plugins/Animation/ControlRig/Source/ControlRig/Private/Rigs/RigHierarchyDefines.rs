use rig_vm::rig_vm_function_math_quaternion::{FRigVMRotator, quat_from_ue_euler, quat_to_rotator};
use rig_vm::rig_vm_function_math_transform::FRigVMEulerTransform;
use rig_vm::rig_vm_math_library as math_lib;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use ue_core::transform::{FQuat, FTransform};

/// Bitmask enum identifying rig hierarchy element types matching UE 6 ERigElementType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ERigElementType {
    #[default]
    None = 0,
    Bone = 0x01,
    Null = 0x02,
    Control = 0x04,
    Curve = 0x08,
    Physics = 0x10,
    Reference = 0x20,
    Connector = 0x40,
    Socket = 0x80,
}

impl ERigElementType {
    pub const ALL_MASK: u8 = 0x01 | 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80;
    pub const TRANSFORM_TYPES_MASK: u8 = 0x01 | 0x02 | 0x04 | 0x20 | 0x80;
    pub const TO_RESET_AFTER_CONSTRUCTION_MASK: u8 = 0x01 | 0x04 | 0x08 | 0x80;
    pub const SINGLE_PARENT_MASK: u8 = 0x01 | 0x20 | 0x80;
    pub const MULTI_PARENT_MASK: u8 = 0x02 | 0x04;

    /// Parse an element type name such as "Bone" or "Control".
    pub fn from_type_str(text: &str) -> Self {
        match text.trim() {
            "Bone" => Self::Bone,
            "Null" | "Space" => Self::Null,
            "Control" => Self::Control,
            "Curve" => Self::Curve,
            "Physics" => Self::Physics,
            "Reference" => Self::Reference,
            "Connector" => Self::Connector,
            "Socket" => Self::Socket,
            _ => Self::None,
        }
    }

    /// Return the UE 6 display name of this element type.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Bone => "Bone",
            Self::Null => "Null",
            Self::Control => "Control",
            Self::Curve => "Curve",
            Self::Physics => "Physics",
            Self::Reference => "Reference",
            Self::Connector => "Connector",
            Self::Socket => "Socket",
        }
    }

    /// Return true when this element type is included in the given bitmask.
    pub fn in_mask(self, mask: u8) -> bool {
        let bits = self as u8;
        bits != 0 && (mask & bits) == bits
    }
}

/// Imported versus user-created bone origin matching UE 6 ERigBoneType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigBoneType {
    #[default]
    Imported = 0,
    User = 1,
}

/// Metadata payload type stored on a hierarchy element matching UE 6 ERigMetadataType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigMetadataType {
    Bool,
    BoolArray,
    Float,
    FloatArray,
    Int32,
    Int32Array,
    Name,
    NameArray,
    Vector,
    VectorArray,
    Rotator,
    RotatorArray,
    Quat,
    QuatArray,
    Transform,
    TransformArray,
    LinearColor,
    LinearColorArray,
    RigElementKey,
    RigElementKeyArray,
    #[default]
    Invalid,
}

/// Hierarchy mutation notification type matching UE 6 ERigHierarchyNotification.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigHierarchyNotification {
    ElementAdded,
    ElementRemoved,
    ElementRenamed,
    ElementSelected,
    ElementDeselected,
    ParentChanged,
    HierarchyReset,
    ControlSettingChanged,
    ControlVisibilityChanged,
    ControlDrivenListChanged,
    ControlShapeTransformChanged,
    ParentWeightsChanged,
    InteractionBracketOpened,
    InteractionBracketClosed,
    ElementReordered,
    ConnectorSettingChanged,
    SocketColorChanged,
    SocketDescriptionChanged,
    SocketDesiredParentChanged,
    HierarchyCopied,
    ComponentAdded,
    ComponentRemoved,
    ComponentContentChanged,
    ComponentSelected,
    ComponentDeselected,
    ComponentRenamed,
    ComponentReparented,
    ShortNameChanged,
    #[default]
    Max,
}

/// Rig event kind dispatched from a hierarchy matching UE 6 ERigEvent.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigEvent {
    #[default]
    None,
    RequestAutoKey,
    OpenUndoBracket,
    CloseUndoBracket,
    Max,
}

/// Keying behavior when modifying a control value matching UE 6 EControlRigSetKey.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigSetKey {
    #[default]
    DoNotCare = 0,
    Always = 1,
    Never = 2,
}

/// Control value kind matching UE 6 ERigControlType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigControlType {
    Bool,
    Float,
    Integer,
    Vector2D,
    Position,
    Scale,
    Rotator,
    Transform,
    TransformNoScale,
    #[default]
    EulerTransform,
    ScaleFloat,
    Invalid,
}

/// Animation role of a control element matching UE 6 ERigControlAnimationType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigControlAnimationType {
    #[default]
    AnimationControl,
    AnimationChannel,
    ProxyControl,
    VisualCue,
}

/// Layered additive rig combine mode matching UE 6 ERigControlLayeredCombineMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigControlLayeredCombineMode {
    #[default]
    Default,
    Override,
}

/// Value slot selector on a control element matching UE 6 ERigControlValueType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigControlValueType {
    Initial,
    #[default]
    Current,
    Minimum,
    Maximum,
}

/// Visibility mode for a control element matching UE 6 ERigControlVisibility.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigControlVisibility {
    #[default]
    UserDefined,
    BasedOnSelection,
}

/// Primary axis for scalar and 2D controls matching UE 6 ERigControlAxis.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigControlAxis {
    #[default]
    X,
    Y,
    Z,
}

/// UI element name display mode matching UE 6 EElementNameDisplayMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EElementNameDisplayMode {
    #[default]
    AssetDefault,
    Auto,
    ForceShort,
    ForceLong,
}

/// Min/max limit enable pair matching UE 6 FRigControlLimitEnabled.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRigControlLimitEnabled {
    pub minimum: bool,
    pub maximum: bool,
}

impl FRigControlLimitEnabled {
    /// Create a limit enable pair with explicit minimum and maximum flags.
    pub const fn new(minimum: bool, maximum: bool) -> Self {
        Self { minimum, maximum }
    }

    /// Return true if either minimum or maximum limit is enabled.
    pub const fn is_on(&self) -> bool {
        self.minimum || self.maximum
    }

    /// Return the flag matching Minimum or Maximum control value type.
    pub const fn get_for_value_type(&self, value_type: ERigControlValueType) -> bool {
        matches!(value_type, ERigControlValueType::Minimum) && self.minimum
            || !matches!(value_type, ERigControlValueType::Minimum) && self.maximum
    }

    /// Set the flag matching Minimum or Maximum control value type.
    pub fn set_for_value_type(&mut self, value_type: ERigControlValueType, value: bool) {
        if matches!(value_type, ERigControlValueType::Minimum) {
            self.minimum = value;
        } else {
            self.maximum = value;
        }
    }

    /// Clamp a scalar value against enabled minimum and maximum bounds.
    pub fn apply_f32(&self, value: f32, minimum: f32, maximum: f32) -> f32 {
        match (self.minimum, self.maximum) {
            (false, false) => value,
            (true, true) => value.clamp(minimum.min(maximum), minimum.max(maximum)),
            (true, false) => value.max(minimum),
            (false, true) => value.min(maximum),
        }
    }

    /// Clamp an integer value against enabled minimum and maximum bounds.
    pub fn apply_i32(&self, value: i32, minimum: i32, maximum: i32) -> i32 {
        match (self.minimum, self.maximum) {
            (false, false) => value,
            (true, true) => value.clamp(minimum.min(maximum), minimum.max(maximum)),
            (true, false) => value.max(minimum),
            (false, true) => value.min(maximum),
        }
    }
}

/// Safe typed control value matching UE 6 FRigControlValue semantics.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum FRigControlValue {
    #[default]
    Invalid,
    Bool(bool),
    Float(f32),
    Integer(i32),
    Vector2D([f32; 2]),
    Vector3([f32; 3]),
    Transform(FTransform),
    TransformNoScale {
        translation: [f64; 3],
        rotation: FQuat,
    },
    EulerTransform(FRigVMEulerTransform),
}

impl FRigControlValue {
    /// Return true when this control value holds valid data.
    pub fn is_valid(&self) -> bool {
        !matches!(self, Self::Invalid)
    }

    /// Place a scalar onto the chosen primary axis vector.
    fn axis_vec(v: f64, axis: ERigControlAxis) -> [f64; 3] {
        match axis {
            ERigControlAxis::X => [v, 0.0, 0.0],
            ERigControlAxis::Y => [0.0, v, 0.0],
            ERigControlAxis::Z => [0.0, 0.0, v],
        }
    }

    /// Extract the chosen primary axis component from a 3D vector.
    fn pick_axis(v: [f64; 3], axis: ERigControlAxis) -> f64 {
        match axis {
            ERigControlAxis::X => v[0],
            ERigControlAxis::Y => v[1],
            ERigControlAxis::Z => v[2],
        }
    }

    /// Convert this control value into an FTransform matching FRigControlValue::GetAsTransform.
    pub fn get_as_transform(
        &self,
        control_type: ERigControlType,
        primary_axis: ERigControlAxis,
    ) -> FTransform {
        let mut t = FTransform::identity();
        match (control_type, *self) {
            (ERigControlType::Bool, Self::Bool(b)) => t.translation[0] = if b { 1.0 } else { 0.0 },
            (ERigControlType::Float, Self::Float(v)) => {
                t.translation = Self::axis_vec(f64::from(v), primary_axis)
            }
            (ERigControlType::ScaleFloat, Self::Float(v)) => t.scale = [f64::from(v); 3],
            (ERigControlType::Integer, Self::Integer(v)) => {
                t.translation = Self::axis_vec(f64::from(v), primary_axis)
            }
            (ERigControlType::Vector2D, Self::Vector2D([x, y])) => {
                let (x, y) = (f64::from(x), f64::from(y));
                t.translation = match primary_axis {
                    ERigControlAxis::X => [0.0, x, y],
                    ERigControlAxis::Y => [x, 0.0, y],
                    ERigControlAxis::Z => [x, y, 0.0],
                };
            }
            (ERigControlType::Position, Self::Vector3(v)) => {
                t.translation = [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]
            }
            (ERigControlType::Scale, Self::Vector3(v)) => {
                t.scale = [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]
            }
            (ERigControlType::Rotator, Self::Vector3(e)) => {
                t.rotation = quat_from_ue_euler([f64::from(e[0]), f64::from(e[1]), f64::from(e[2])])
            }
            (ERigControlType::Transform, Self::Transform(x)) => {
                t = x;
                t.rotation = math_lib::quat_normalize(t.rotation);
            }
            (
                ERigControlType::TransformNoScale,
                Self::TransformNoScale {
                    translation,
                    rotation,
                },
            ) => {
                t.translation = translation;
                t.rotation = math_lib::quat_normalize(rotation);
            }
            (ERigControlType::EulerTransform, Self::EulerTransform(e)) => {
                t.translation = e.location;
                t.rotation = math_lib::quat_normalize(e.rotation.to_quat());
                t.scale = e.scale;
            }
            _ => {}
        }
        t
    }

    /// Accumulate a shortest-arc rotator delta onto a previous unwound rotator.
    fn unwind_step(current: FRigVMRotator, target: FRigVMRotator) -> FRigVMRotator {
        FRigVMRotator::new(
            current.pitch + math_lib::unwind_degrees(target.pitch - current.pitch),
            current.yaw + math_lib::unwind_degrees(target.yaw - current.yaw),
            current.roll + math_lib::unwind_degrees(target.roll - current.roll),
        )
    }

    /// Populate this control value from an FTransform matching FRigControlValue::SetFromTransform.
    pub fn set_from_transform(
        &mut self,
        transform: &FTransform,
        control_type: ERigControlType,
        primary_axis: ERigControlAxis,
    ) {
        let loc = transform.translation;
        let scl = transform.scale;
        match control_type {
            ERigControlType::Bool => *self = Self::Bool(loc[0] > 1.0e-8),
            ERigControlType::Float => {
                *self = Self::Float(Self::pick_axis(loc, primary_axis) as f32)
            }
            ERigControlType::ScaleFloat => *self = Self::Float(scl[0] as f32),
            ERigControlType::Integer => {
                *self = Self::Integer(Self::pick_axis(loc, primary_axis) as i32)
            }
            ERigControlType::Vector2D => {
                *self = Self::Vector2D(match primary_axis {
                    ERigControlAxis::X => [loc[1] as f32, loc[2] as f32],
                    ERigControlAxis::Y => [loc[0] as f32, loc[2] as f32],
                    ERigControlAxis::Z => [loc[0] as f32, loc[1] as f32],
                });
            }
            ERigControlType::Position => {
                *self = Self::Vector3([loc[0] as f32, loc[1] as f32, loc[2] as f32])
            }
            ERigControlType::Scale => {
                *self = Self::Vector3([scl[0] as f32, scl[1] as f32, scl[2] as f32])
            }
            ERigControlType::Rotator => {
                let prev = match *self {
                    Self::Vector3(v) => {
                        FRigVMRotator::new(f64::from(v[1]), f64::from(v[2]), f64::from(v[0]))
                    }
                    _ => FRigVMRotator::default(),
                };
                let e = Self::unwind_step(prev, quat_to_rotator(transform.rotation)).to_euler();
                *self = Self::Vector3([e[0] as f32, e[1] as f32, e[2] as f32]);
            }
            ERigControlType::Transform => *self = Self::Transform(*transform),
            ERigControlType::TransformNoScale => {
                *self = Self::TransformNoScale {
                    translation: loc,
                    rotation: transform.rotation,
                };
            }
            ERigControlType::EulerTransform => {
                let prev = match *self {
                    Self::EulerTransform(e) => e.rotation,
                    _ => FRigVMRotator::default(),
                };
                *self = Self::EulerTransform(FRigVMEulerTransform {
                    location: loc,
                    rotation: Self::unwind_step(prev, quat_to_rotator(transform.rotation)),
                    scale: scl,
                });
            }
            ERigControlType::Invalid => {}
        }
    }

    /// Apply per-channel min/max limits to this control value.
    pub fn apply_limits(
        &mut self,
        limits: &[FRigControlLimitEnabled],
        control_type: ERigControlType,
        min_val: &Self,
        max_val: &Self,
    ) {
        if limits.is_empty() {
            return;
        }
        match (control_type, self, *min_val, *max_val) {
            (
                ERigControlType::Float | ERigControlType::ScaleFloat,
                Self::Float(v),
                Self::Float(lo),
                Self::Float(hi),
            ) => *v = limits[0].apply_f32(*v, lo, hi),
            (ERigControlType::Integer, Self::Integer(v), Self::Integer(lo), Self::Integer(hi)) => {
                *v = limits[0].apply_i32(*v, lo, hi)
            }
            (
                ERigControlType::Vector2D,
                Self::Vector2D(v),
                Self::Vector2D(lo),
                Self::Vector2D(hi),
            ) if limits.len() >= 2 => {
                v[0] = limits[0].apply_f32(v[0], lo[0], hi[0]);
                v[1] = limits[1].apply_f32(v[1], lo[1], hi[1]);
            }
            (
                ERigControlType::Position | ERigControlType::Scale | ERigControlType::Rotator,
                Self::Vector3(v),
                Self::Vector3(lo),
                Self::Vector3(hi),
            ) if limits.len() >= 3 => {
                for i in 0..3 {
                    v[i] = limits[i].apply_f32(v[i], lo[i], hi[i]);
                }
            }
            _ => {}
        }
    }
}

/// Bitflags selecting channels to key when modifying a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EControlRigContextChannelToKey(pub u32);

impl EControlRigContextChannelToKey {
    pub const NONE: Self = Self(0x000);
    pub const TRANSLATION: Self = Self(0x007);
    pub const ROTATION: Self = Self(0x038);
    pub const SCALE: Self = Self(0x1C0);
    pub const ALL_TRANSFORM: Self = Self(0x1FF);
}

/// Context passed alongside control modification events matching UE 6 FRigControlModifiedContext.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigControlModifiedContext {
    pub set_key: EControlRigSetKey,
    pub key_mask: u32,
    pub local_time: f32,
    pub event_name: String,
    pub constraint_update: bool,
    pub settings_or_shape_change: bool,
}

impl Default for FRigControlModifiedContext {
    /// Construct a default control modification context.
    fn default() -> Self {
        Self {
            set_key: EControlRigSetKey::DoNotCare,
            key_mask: EControlRigContextChannelToKey::ALL_TRANSFORM.0,
            local_time: f32::MAX,
            event_name: String::new(),
            constraint_update: false,
            settings_or_shape_change: false,
        }
    }
}

/// Compute a deterministic case-insensitive FNV-1a hash for persistent topology hashing.
pub fn persistent_name_hash(name: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for b in name.bytes() {
        hash = (hash ^ u32::from(b.to_ascii_lowercase())).wrapping_mul(16_777_619);
    }
    hash
}

/// Module-qualified element path matching UE 6 FRigHierarchyModulePath.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigHierarchyModulePath {
    pub module_path: String,
}

impl FRigHierarchyModulePath {
    pub const NAMESPACE_SEPARATOR_DEPRECATED: char = ':';
    pub const MODULE_NAME_SUFFIX: char = '/';

    /// Construct a module path from an existing string.
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            module_path: path.into(),
        }
    }

    /// Join a module name and element name using UE 6's `/` separator.
    pub fn join(module_name: &str, element_name: &str) -> Self {
        if module_name.is_empty() {
            Self::new(element_name)
        } else {
            Self::new(format!("{module_name}/{element_name}"))
        }
    }

    /// Return true when the path uses legacy `:` namespace format.
    pub fn uses_namespace_format(&self) -> bool {
        let len = self.module_path.len();
        len >= 3
            && self
                .module_path
                .rfind(':')
                .is_some_and(|i| i > 0 && i < len - 1)
    }

    /// Return true when the path uses modern `/` module-name format.
    pub fn uses_module_name_format(&self) -> bool {
        let len = self.module_path.len();
        len >= 3
            && self
                .module_path
                .rfind('/')
                .is_some_and(|i| i > 0 && i < len - 1)
    }

    /// Return true when the path is non-empty and uses a valid module separator format.
    pub fn is_valid(&self) -> bool {
        !self.module_path.is_empty()
            && (self.uses_namespace_format() || self.uses_module_name_format())
    }

    /// Split the path into `(module_name, element_name)` slices.
    pub fn split(&self) -> Option<(&str, &str)> {
        let sep = if self.uses_module_name_format() {
            '/'
        } else if self.uses_namespace_format() {
            ':'
        } else {
            return None;
        };
        let idx = self.module_path.rfind(sep)?;
        Some((&self.module_path[..idx], &self.module_path[idx + 1..]))
    }

    /// Return the module name segment, or empty string if unqualified.
    pub fn module_name(&self) -> &str {
        self.split().map_or("", |(m, _)| m)
    }

    /// Return the element name segment, or the whole string if unqualified.
    pub fn element_name(&self) -> &str {
        self.split().map_or(self.module_path.as_str(), |(_, e)| e)
    }

    /// Convert legacy `:` paths into modern `/` format, optionally mapping module names.
    pub fn convert_to_module_name_format(&self, map: Option<&BTreeMap<String, String>>) -> Self {
        if let Some((mod_name, elem_name)) = self.split() {
            let mapped = map
                .and_then(|m| m.get(&mod_name.to_ascii_lowercase()))
                .map_or(mod_name, String::as_str);
            return Self::join(mapped, elem_name);
        }
        self.clone()
    }
}

/// Unique key identifying a rig element by type and name matching UE 6 FRigElementKey.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FRigElementKey {
    pub element_type: ERigElementType,
    pub name: String,
}

impl Hash for FRigElementKey {
    /// Hash element key using UE 6's persistent case-insensitive name hash.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.persistent_hash().hash(state);
    }
}

impl FRigElementKey {
    /// Create a rig element key from name and element type.
    pub fn new(name: impl Into<String>, element_type: ERigElementType) -> Self {
        Self {
            element_type,
            name: name.into(),
        }
    }

    /// Parse a key formatted as `Type(Name)`.
    pub fn from_key_string(key_string: &str) -> Option<Self> {
        let (type_str, rest) = key_string.split_once('(')?;
        let name = rest.strip_suffix(')')?;
        let element_type = ERigElementType::from_type_str(type_str);
        (element_type != ERigElementType::None).then(|| Self::new(name, element_type))
    }

    /// Return true when both name and element type are valid.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
            && !self.name.eq_ignore_ascii_case("None")
            && self.element_type != ERigElementType::None
    }

    /// Return true when this element type matches the provided bitmask.
    pub fn is_type_of(&self, mask: u8) -> bool {
        self.element_type.in_mask(mask)
    }

    /// Compute the deterministic persistent hash matching UE 6 GetTypeHash(FRigElementKey).
    pub fn persistent_hash(&self) -> u32 {
        persistent_name_hash(&self.name)
            .wrapping_mul(10)
            .wrapping_add(u32::from(self.element_type as u8))
    }

    /// Format this key as `Type(Name)` matching UE 6 FRigElementKey::ToString().
    pub fn to_key_string(&self) -> String {
        if self.element_type == ERigElementType::None {
            String::new()
        } else {
            format!("{}({})", self.element_type.as_str(), self.name)
        }
    }
}

/// Unique key identifying a component attached to an element matching UE 6 FRigComponentKey.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigComponentKey {
    pub element_key: FRigElementKey,
    pub name: String,
}

impl FRigComponentKey {
    /// Construct a component key from owning element key and component name.
    pub fn new(element_key: FRigElementKey, name: impl Into<String>) -> Self {
        Self {
            element_key,
            name: name.into(),
        }
    }

    /// Return true when the component name is valid.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty() && !self.name.eq_ignore_ascii_case("None")
    }

    /// Format as `Component(Name,Type(Element))`.
    pub fn to_key_string(&self) -> String {
        format!(
            "Component({},{})",
            self.name,
            self.element_key.to_key_string()
        )
    }
}

/// Subject payload for hierarchy notifications matching UE 6 FRigNotificationSubject.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigNotificationSubject {
    pub element_key: FRigElementKey,
    pub component_key: FRigComponentKey,
}

/// Discriminated key referencing either an element or a component matching UE 6 FRigHierarchyKey.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FRigHierarchyKey {
    #[default]
    Invalid,
    Component(FRigComponentKey),
    Element(FRigElementKey),
}

impl FRigHierarchyKey {
    /// Construct a hierarchy key wrapping a valid element key.
    pub fn from_element(key: FRigElementKey) -> Self {
        if key.is_valid() {
            Self::Element(key)
        } else {
            Self::Invalid
        }
    }

    /// Construct a hierarchy key wrapping a valid component key.
    pub fn from_component(key: FRigComponentKey) -> Self {
        if key.is_valid() {
            Self::Component(key)
        } else {
            Self::Invalid
        }
    }

    /// Return true if this key is valid.
    pub fn is_valid(&self) -> bool {
        !matches!(self, Self::Invalid)
    }

    /// Return the name of the referenced element or component.
    pub fn name(&self) -> &str {
        match self {
            Self::Element(e) => &e.name,
            Self::Component(c) => &c.name,
            Self::Invalid => "",
        }
    }
}

/// Ordered collection of element keys with set operations matching UE 6 FRigElementKeyCollection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigElementKeyCollection {
    pub keys: Vec<FRigElementKey>,
}

impl FRigElementKeyCollection {
    /// Append a key if it is not already present.
    pub fn add_unique(&mut self, key: FRigElementKey) -> bool {
        if self.keys.contains(&key) {
            return false;
        }
        self.keys.push(key);
        true
    }

    /// Build the union of two collections.
    pub fn make_union(a: &Self, b: &Self, allow_duplicates: bool) -> Self {
        let mut out = Self::default();
        for key in a.keys.iter().chain(b.keys.iter()) {
            if allow_duplicates {
                out.keys.push(key.clone());
            } else {
                out.add_unique(key.clone());
            }
        }
        out
    }

    /// Build the intersection of two collections.
    pub fn make_intersection(a: &Self, b: &Self) -> Self {
        let mut out = Self::default();
        for key in &a.keys {
            if b.keys.contains(key) {
                out.add_unique(key.clone());
            }
        }
        out
    }

    /// Build the set difference `A \ B`.
    pub fn make_difference(a: &Self, b: &Self) -> Self {
        let mut out = Self::default();
        for key in &a.keys {
            if !b.keys.contains(key) {
                out.add_unique(key.clone());
            }
        }
        out
    }

    /// Return a filtered collection keeping only keys matching the element type mask.
    pub fn filter_by_type(&self, type_mask: u8) -> Self {
        Self {
            keys: self
                .keys
                .iter()
                .filter(|k| k.is_type_of(type_mask))
                .cloned()
                .collect(),
        }
    }

    /// Return a filtered collection keeping only keys whose name contains the substring.
    pub fn filter_by_name(&self, partial_name: &str) -> Self {
        let needle = partial_name.to_ascii_lowercase();
        Self {
            keys: self
                .keys
                .iter()
                .filter(|k| k.name.to_ascii_lowercase().contains(&needle))
                .cloned()
                .collect(),
        }
    }
}

/// Resolution outcome for a single candidate element matching UE 6 ERigElementResolveState.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigElementResolveState {
    #[default]
    Unknown,
    InvalidTarget,
    PossibleTarget,
    DefaultTarget,
    Max,
}

/// Resolution state and message for one candidate element matching UE 6 FRigElementResolveResult.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigElementResolveResult {
    pub key: FRigElementKey,
    pub state: ERigElementResolveState,
    pub message: String,
}

impl FRigElementResolveResult {
    /// Return true when this candidate resolved to a possible or default target.
    pub fn is_valid(&self) -> bool {
        matches!(
            self.state,
            ERigElementResolveState::PossibleTarget | ERigElementResolveState::DefaultTarget
        )
    }
}

/// Aggregate connector resolution status matching UE 6 EModularRigResolveState.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EModularRigResolveState {
    #[default]
    Success,
    Error,
    Max,
}

/// Aggregate connector resolution result matching UE 6 FModularRigResolveResult.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigResolveResult {
    pub connector: FRigElementKey,
    pub matches: Vec<FRigElementResolveResult>,
    pub excluded: Vec<FRigElementResolveResult>,
    pub state: EModularRigResolveState,
    pub message: String,
}

impl FModularRigResolveResult {
    /// Return true when resolution succeeded with at least one match.
    pub fn is_valid(&self) -> bool {
        self.state == EModularRigResolveState::Success && !self.matches.is_empty()
    }

    /// Return the default match if one was designated.
    pub fn default_match(&self) -> Option<&FRigElementResolveResult> {
        self.matches
            .iter()
            .find(|m| m.state == ERigElementResolveState::DefaultTarget)
    }
}

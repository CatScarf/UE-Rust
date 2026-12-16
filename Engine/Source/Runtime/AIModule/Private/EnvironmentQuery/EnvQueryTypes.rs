use ue_core::transform::FVector;

/// Euler rotation `[pitch, yaw, roll]` in degrees for EQS items.
pub type FEnvRotator = [f64; 3];

/// Query execution run mode matching UE 6 EEnvQueryRunMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvQueryRunMode {
    #[default]
    SingleResult = 0,
    RandomBest5Pct = 1,
    RandomBest25Pct = 2,
    AllMatching = 3,
}

/// Query execution lifecycle status matching UE 6 EEnvQueryStatus.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvQueryStatus {
    #[default]
    Processing = 0,
    Success = 1,
    Failed = 2,
    Aborted = 3,
    OwnerLost = 4,
    MissingParam = 5,
}

/// EQS test purpose matching UE 6 EEnvTestPurpose.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTestPurpose {
    Filter = 0,
    Score = 1,
    #[default]
    FilterAndScore = 2,
}

/// EQS test filter comparison mode matching UE 6 EEnvTestFilterType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTestFilterType {
    Minimum = 0,
    Maximum = 1,
    #[default]
    Range = 2,
    Match = 3,
}

/// EQS score equation curve matching UE 6 EEnvTestScoreEquation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTestScoreEquation {
    #[default]
    Linear = 0,
    Square = 1,
    InverseLinear = 2,
    SquareRoot = 3,
    Constant = 4,
}

/// EQS score normalization mode matching UE 6 EEQSNormalizationType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEQSNormalizationType {
    #[default]
    Absolute = 0,
    RelativeToScores = 1,
}

/// EQS clamping source matching UE 6 EEnvQueryTestClamping.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvQueryTestClamping {
    #[default]
    None = 0,
    SpecifiedValue = 1,
    FilterThreshold = 2,
}

/// EQS test evaluation cost tier matching UE 6 EEnvTestCost.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum EEnvTestCost {
    #[default]
    Low = 0,
    Medium = 1,
    High = 2,
}

/// EQS trace shape matching UE 6 EEnvTraceShape.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTraceShape {
    #[default]
    Line = 0,
    Box = 1,
    Sphere = 2,
    Capsule = 3,
}

/// EQS trace backend mode matching UE 6 EEnvQueryTrace.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvQueryTrace {
    None = 0,
    #[default]
    Navigation = 1,
    GeometryByChannel = 2,
    NavigationOverLedges = 3,
    GeometryByProfile = 4,
}

/// EQS direction mode matching UE 6 EEnvDirection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvDirection {
    #[default]
    TwoPoints = 0,
    Rotation = 1,
}

/// EQS trace configuration matching UE 6 FEnvTraceData.
#[derive(Debug, Clone, PartialEq)]
pub struct FEnvTraceData {
    pub project_down: f32,
    pub project_up: f32,
    pub extent_x: f32,
    pub extent_y: f32,
    pub extent_z: f32,
    pub post_projection_vertical_offset: f32,
    pub trace_shape: EEnvTraceShape,
    pub trace_mode: EEnvQueryTrace,
    pub trace_complex: bool,
    pub only_blocking_hits: bool,
    pub can_project_down: bool,
    pub can_disable_trace: bool,
}

impl Default for FEnvTraceData {
    /// Initialize default EQS navigation trace configuration.
    fn default() -> Self {
        Self {
            project_down: 1024.0,
            project_up: 1024.0,
            extent_x: 10.0,
            extent_y: 10.0,
            extent_z: 10.0,
            post_projection_vertical_offset: 0.0,
            trace_shape: EEnvTraceShape::Line,
            trace_mode: EEnvQueryTrace::Navigation,
            trace_complex: false,
            only_blocking_hits: true,
            can_project_down: false,
            can_disable_trace: false,
        }
    }
}

/// Single evaluated EQS item matching UE 6 FEnvQueryItem.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEnvQueryItem {
    pub score: f32,
    pub location: FVector,
    pub rotation: FEnvRotator,
    pub actor_id: u64,
    pub is_discarded: bool,
}

impl FEnvQueryItem {
    /// Construct a point item at `location`.
    pub fn from_location(location: FVector) -> Self {
        Self {
            score: 0.0,
            location,
            rotation: [0.0; 3],
            actor_id: 0,
            is_discarded: false,
        }
    }

    /// Construct an actor item with location and actor ID.
    pub fn from_actor(actor_id: u64, location: FVector, rotation: FEnvRotator) -> Self {
        Self {
            score: 0.0,
            location,
            rotation,
            actor_id,
            is_discarded: false,
        }
    }

    /// Mark this item discarded during filtering.
    pub fn discard(&mut self) {
        self.is_discarded = true;
    }
}

/// Named query parameter matching UE 6 FAIDynamicParam.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEnvNamedValue {
    pub param_name: String,
    pub value: f32,
}

/// Context resolution bundle passed to EQS generators and tests matching UE 6 FEnvQueryContextData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEnvQueryContextData {
    pub locations: Vec<FVector>,
    pub rotations: Vec<FEnvRotator>,
    pub actor_ids: Vec<u64>,
}

/// Completed query output matching UE 6 FEnvQueryResult.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEnvQueryResult {
    pub query_id: i32,
    pub option_index: i32,
    pub status: EEnvQueryStatus,
    pub items: Vec<FEnvQueryItem>,
}

impl FEnvQueryResult {
    /// Return true when the query succeeded and produced at least one item.
    pub fn is_successful(&self) -> bool {
        self.status == EEnvQueryStatus::Success && !self.items.is_empty()
    }

    /// Return the best item location, if available.
    pub fn get_item_as_location(&self, index: usize) -> Option<FVector> {
        self.items.get(index).map(|item| item.location)
    }

    /// Return the best item actor ID, if available.
    pub fn get_item_as_actor(&self, index: usize) -> Option<u64> {
        self.items
            .get(index)
            .filter(|item| item.actor_id != 0)
            .map(|item| item.actor_id)
    }
}

use ue_core::transform::FVector;

/// Basic key comparison operator matching UE 6 EBasicKeyOperation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBasicKeyOperation {
    #[default]
    Set = 0,
    NotSet = 1,
}

/// Arithmetic comparison operator matching UE 6 EArithmeticKeyOperation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EArithmeticKeyOperation {
    #[default]
    Equal = 0,
    NotEqual = 1,
    Less = 2,
    LessOrEqual = 3,
    Greater = 4,
    GreaterOrEqual = 5,
}

/// Text comparison operator matching UE 6 ETextKeyOperation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ETextKeyOperation {
    #[default]
    Equal = 0,
    NotEqual = 1,
    Contain = 2,
    NotContain = 3,
}

/// Filter operation category supported by a key type matching UE 6 EBlackboardKeyOperation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBlackboardKeyOperation {
    #[default]
    Basic = 0,
    Arithmetic = 1,
    Text = 2,
}

/// Pairwise value comparison outcome matching UE 6 EBlackboardCompare.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBlackboardCompare {
    Less = 0,
    #[default]
    Equal = 1,
    Greater = 2,
    NotEqual = 3,
}

/// Tagged runtime value stored in a blackboard slot.
#[derive(Debug, Default, Clone, PartialEq)]
pub enum FBlackboardValue {
    #[default]
    Unset,
    Bool(bool),
    Int(i32),
    Float(f32),
    Enum(u8),
    Name(String),
    String(String),
    Object(u64),
    Class(String),
    Vector(FVector),
    Rotator([f64; 3]),
    Struct(Vec<u8>),
}

impl FBlackboardValue {
    /// Return true when this value slot holds a set value.
    pub fn is_set(&self) -> bool {
        !matches!(self, Self::Unset)
    }

    /// Evaluate a basic Set/NotSet comparison against this value.
    pub fn test_basic(&self, op: EBasicKeyOperation) -> bool {
        match op {
            EBasicKeyOperation::Set => self.is_set(),
            EBasicKeyOperation::NotSet => !self.is_set(),
        }
    }

    /// Compare two blackboard values according to UE 6 EBlackboardCompare semantics.
    pub fn compare(&self, other: &Self) -> EBlackboardCompare {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => match a.cmp(b) {
                std::cmp::Ordering::Less => EBlackboardCompare::Less,
                std::cmp::Ordering::Equal => EBlackboardCompare::Equal,
                std::cmp::Ordering::Greater => EBlackboardCompare::Greater,
            },
            (Self::Float(a), Self::Float(b)) => match a.total_cmp(b) {
                std::cmp::Ordering::Less => EBlackboardCompare::Less,
                std::cmp::Ordering::Equal => EBlackboardCompare::Equal,
                std::cmp::Ordering::Greater => EBlackboardCompare::Greater,
            },
            (Self::Enum(a), Self::Enum(b)) => match a.cmp(b) {
                std::cmp::Ordering::Less => EBlackboardCompare::Less,
                std::cmp::Ordering::Equal => EBlackboardCompare::Equal,
                std::cmp::Ordering::Greater => EBlackboardCompare::Greater,
            },
            _ if self == other => EBlackboardCompare::Equal,
            _ => EBlackboardCompare::NotEqual,
        }
    }
}

/// Key type descriptor metadata matching UE 6 UBlackboardKeyType.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType {
    pub value_size: u16,
    pub supported_op: EBlackboardKeyOperation,
    pub is_instanced: bool,
}

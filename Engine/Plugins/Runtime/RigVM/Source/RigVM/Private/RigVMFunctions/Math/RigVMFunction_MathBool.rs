/// Bool constant wrapper matching UE 6 FRigVMFunction_MathBoolMake.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolMake {
    pub value: bool,
}

impl FRigVMFunctionMathBoolMake {
    /// Execute pass-through bool constant.
    pub fn execute(&mut self) {}
}

/// Constant true node matching UE 6 FRigVMFunction_MathBoolConstTrue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolConstTrue {
    pub value: bool,
}

impl Default for FRigVMFunctionMathBoolConstTrue {
    /// Initialize constant value to true.
    fn default() -> Self {
        Self { value: true }
    }
}

/// Constant false node matching UE 6 FRigVMFunction_MathBoolConstFalse.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolConstFalse {
    pub value: bool,
}

/// Logical negation matching UE 6 FRigVMFunction_MathBoolNot.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolNot {
    pub value: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolNot {
    /// Compute Result = !Value.
    pub fn execute(&mut self) {
        self.result = !self.value;
    }
}

/// Logical AND matching UE 6 FRigVMFunction_MathBoolAnd.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolAnd {
    pub a: bool,
    pub b: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolAnd {
    /// Compute Result = A && B.
    pub fn execute(&mut self) {
        self.result = self.a && self.b;
    }
}

/// Legacy NOR/Nand matching UE 6 FRigVMFunction_MathBoolNand: (!A) && (!B).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolNand {
    pub a: bool,
    pub b: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolNand {
    /// Compute Result = (!A) && (!B) matching UE 6 MathBoolNand.
    pub fn execute(&mut self) {
        self.result = (!self.a) && (!self.b);
    }
}

/// Logical NAND matching UE 6 FRigVMFunction_MathBoolNand2: !(A && B).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolNand2 {
    pub a: bool,
    pub b: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolNand2 {
    /// Compute Result = !(A && B).
    pub fn execute(&mut self) {
        self.result = !(self.a && self.b);
    }
}

/// Logical OR matching UE 6 FRigVMFunction_MathBoolOr.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolOr {
    pub a: bool,
    pub b: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolOr {
    /// Compute Result = A || B.
    pub fn execute(&mut self) {
        self.result = self.a || self.b;
    }
}

/// Boolean equality matching UE 6 FRigVMFunction_MathBoolEquals.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolEquals {
    pub a: bool,
    pub b: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolEquals {
    /// Compute Result = A == B.
    pub fn execute(&mut self) {
        self.result = self.a == self.b;
    }
}

/// Boolean inequality matching UE 6 FRigVMFunction_MathBoolNotEquals.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolNotEquals {
    pub a: bool,
    pub b: bool,
    pub result: bool,
}

impl FRigVMFunctionMathBoolNotEquals {
    /// Compute Result = A != B.
    pub fn execute(&mut self) {
        self.result = self.a != self.b;
    }
}

/// Edge-change detector matching UE 6 FRigVMFunction_MathBoolToggled.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolToggled {
    pub value: bool,
    pub toggled: bool,
    pub initialized: bool,
    pub last_value: bool,
}

impl FRigVMFunctionMathBoolToggled {
    /// Set Toggled to true when Value changed since the previous execution.
    pub fn execute(&mut self) {
        if !self.initialized {
            self.initialized = true;
            self.toggled = false;
            self.last_value = self.value;
        } else {
            self.toggled = self.last_value != self.value;
        }
        self.last_value = self.value;
    }
}

/// Timed boolean oscillator matching UE 6 FRigVMFunction_MathBoolFlipFlop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionMathBoolFlipFlop {
    pub start_value: bool,
    pub duration: f32,
    pub result: bool,
    pub last_value: bool,
    pub time_left: f32,
}

impl Default for FRigVMFunctionMathBoolFlipFlop {
    /// Construct with UE 6 default Duration=1.
    fn default() -> Self {
        Self {
            start_value: false,
            duration: 1.0,
            result: false,
            last_value: false,
            time_left: 0.0,
        }
    }
}

impl FRigVMFunctionMathBoolFlipFlop {
    /// Toggle LastValue whenever TimeLeft reaches zero.
    pub fn execute(&mut self, delta_time: f32) {
        self.time_left -= delta_time;
        if self.time_left <= 0.0 {
            self.last_value = !self.last_value;
            self.time_left = self.duration;
        }
        self.result = self.last_value;
    }
}

/// One-shot timed boolean pulse matching UE 6 FRigVMFunction_MathBoolOnce.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionMathBoolOnce {
    pub duration: f32,
    pub result: bool,
    pub last_value: bool,
    pub time_left: f32,
}

impl Default for FRigVMFunctionMathBoolOnce {
    /// Construct with UE 6 default LastValue=true, Duration=0.
    fn default() -> Self {
        Self {
            duration: 0.0,
            result: false,
            last_value: true,
            time_left: 0.0,
        }
    }
}

impl FRigVMFunctionMathBoolOnce {
    /// Output true for Duration seconds once, then false thereafter.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.result && self.last_value {
            self.time_left = self.duration;
        }
        self.result = self.last_value;
        self.time_left -= delta_time;
        if self.time_left <= 0.0 {
            self.last_value = false;
        }
    }
}

/// Convert bool to float matching UE 6 FRigVMFunction_MathBoolToFloat.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionMathBoolToFloat {
    pub value: bool,
    pub result: f32,
}

impl FRigVMFunctionMathBoolToFloat {
    /// Convert true -> 1.0, false -> 0.0.
    pub fn execute(&mut self) {
        self.result = if self.value { 1.0 } else { 0.0 };
    }
}

/// Convert bool to i32 matching UE 6 FRigVMFunction_MathBoolToInteger.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolToInteger {
    pub value: bool,
    pub result: i32,
}

impl FRigVMFunctionMathBoolToInteger {
    /// Convert true -> 1, false -> 0.
    pub fn execute(&mut self) {
        self.result = i32::from(self.value);
    }
}

/// Boolean array disjunction matching UE 6 FRigVMFunction_MathBoolAny.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolAny {
    pub array: Vec<bool>,
    pub result: bool,
    pub is_empty: bool,
}

impl FRigVMFunctionMathBoolAny {
    /// Set Result to true if any entry in Array is true.
    pub fn execute(&mut self) {
        self.result = self.array.iter().any(|&item| item);
        self.is_empty = self.array.is_empty();
    }
}

/// Boolean array conjunction matching UE 6 FRigVMFunction_MathBoolAll.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionMathBoolAll {
    pub array: Vec<bool>,
    pub result: bool,
    pub is_empty: bool,
}

impl FRigVMFunctionMathBoolAll {
    /// Set Result to true if all entries in Array are true (vacuously true when empty).
    pub fn execute(&mut self) {
        self.result = self.array.iter().all(|&item| item);
        self.is_empty = self.array.is_empty();
    }
}

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f32 = 1.0e-8;

/// Accumulated playback timeline node matching UE 6 FRigVMFunction_Timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionTimeline {
    pub speed: f32,
    pub time: f32,
    pub accumulated_value: f32,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionTimeline {
    /// Construct a timeline with UE 6 default Speed=1.
    fn default() -> Self {
        Self {
            speed: 1.0,
            time: 0.0,
            accumulated_value: 0.0,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionTimeline {
    /// Reset initialization flag matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Accumulate DeltaTime * Speed into Time.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.is_initialized {
            self.time = 0.0;
            self.accumulated_value = 0.0;
            self.is_initialized = true;
        }
        self.accumulated_value += delta_time * self.speed;
        self.time = self.accumulated_value;
    }
}

/// Looping timeline node matching UE 6 FRigVMFunction_TimeLoop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionTimeLoop {
    pub speed: f32,
    pub duration: f32,
    pub normalize: bool,
    pub absolute: f32,
    pub relative: f32,
    pub flip_flop: f32,
    pub even: bool,
    pub accumulated_absolute: f32,
    pub accumulated_relative: f32,
    pub num_iterations: i32,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionTimeLoop {
    /// Construct a time loop with UE 6 defaults (Speed=1, Duration=1).
    fn default() -> Self {
        Self {
            speed: 1.0,
            duration: 1.0,
            normalize: false,
            absolute: 0.0,
            relative: 0.0,
            flip_flop: 0.0,
            even: false,
            accumulated_absolute: 0.0,
            accumulated_relative: 0.0,
            num_iterations: 0,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionTimeLoop {
    /// Reset initialization flag matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Step the loop timer and update Absolute, Relative, FlipFlop, and Even.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.is_initialized {
            self.absolute = 0.0;
            self.relative = 0.0;
            self.flip_flop = 0.0;
            self.accumulated_absolute = 0.0;
            self.accumulated_relative = 0.0;
            self.num_iterations = 0;
            self.even = false;
            self.is_initialized = true;
        }
        let duration_clamped = self.duration.max(0.0001);
        let increment = delta_time * self.speed;
        self.accumulated_absolute += increment;
        self.absolute = self.accumulated_absolute;
        self.accumulated_relative += increment;
        while self.accumulated_relative > duration_clamped {
            self.accumulated_relative -= duration_clamped;
            self.num_iterations += 1;
        }
        self.relative = self.accumulated_relative;
        self.even = (self.num_iterations & 1) == 0;
        self.flip_flop = if self.even {
            self.relative
        } else {
            self.duration - self.relative
        };
        if self.normalize {
            self.relative /= duration_clamped;
            self.flip_flop /= duration_clamped;
        }
    }
}

/// One-shot or repeating timer node matching UE 6 FRigVMFunction_TimerValue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionTimerValue {
    pub reset: bool,
    pub speed: f32,
    pub duration: f32,
    pub repeats: bool,
    pub just_started: bool,
    pub is_running: bool,
    pub just_finished: bool,
    pub time: f32,
    pub ratio: f32,
    pub accumulated_value: f32,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionTimerValue {
    /// Construct a timer with UE 6 defaults (Speed=1, Duration=1).
    fn default() -> Self {
        Self {
            reset: false,
            speed: 1.0,
            duration: 1.0,
            repeats: false,
            just_started: false,
            is_running: false,
            just_finished: false,
            time: 0.0,
            ratio: 0.0,
            accumulated_value: 0.0,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionTimerValue {
    /// Reset initialization flag matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Advance the timer value and edge-trigger flags matching UE 6 TimerValue_Execute.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.is_initialized || self.reset {
            self.accumulated_value = 0.0;
            self.is_initialized = true;
            self.is_running = true;
        }
        let abs_duration = self.duration.abs();
        if !self.is_running || abs_duration < SMALL_NUMBER {
            self.just_started = false;
            self.just_finished = false;
        } else {
            self.just_started = self.accumulated_value < SMALL_NUMBER;
            self.is_running = self.accumulated_value < abs_duration + SMALL_NUMBER;
            self.accumulated_value += delta_time * self.speed;
            self.just_finished = self.accumulated_value > abs_duration - SMALL_NUMBER;
            if self.just_finished {
                self.is_running = false;
            }
        }
        self.time = self.accumulated_value.clamp(0.0, abs_duration);
        self.ratio = if abs_duration < SMALL_NUMBER {
            0.0
        } else {
            (self.time / abs_duration).clamp(0.0, 1.0)
        };
        if self.just_finished {
            if self.repeats {
                self.accumulated_value = 0.0;
                self.is_running = true;
            } else {
                self.is_running = false;
            }
        }
    }
}

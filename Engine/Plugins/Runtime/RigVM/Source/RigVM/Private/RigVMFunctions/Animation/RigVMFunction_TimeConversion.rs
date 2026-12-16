/// Small epsilon matching UE_SMALL_NUMBER (1e-8).
const UE_SMALL_NUMBER: f32 = 1.0e-8;

/// Frame-to-seconds converter matching UE 6 FRigVMFunction_FramesToSeconds.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionFramesToSeconds {
    pub frames: f32,
    pub seconds: f32,
}

impl FRigVMFunctionFramesToSeconds {
    /// Convert Frames into Seconds using the context frame rate.
    pub fn execute(&mut self, frames_per_second: f32) {
        if frames_per_second > UE_SMALL_NUMBER {
            self.seconds = self.frames / frames_per_second;
        } else {
            self.seconds = 0.0;
        }
    }
}

/// Seconds-to-frames converter matching UE 6 FRigVMFunction_SecondsToFrames.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionSecondsToFrames {
    pub seconds: f32,
    pub frames: f32,
}

impl FRigVMFunctionSecondsToFrames {
    /// Convert Seconds into Frames using the context frame rate.
    pub fn execute(&mut self, frames_per_second: f32) {
        if frames_per_second > UE_SMALL_NUMBER {
            self.frames = self.seconds * frames_per_second;
        } else {
            self.frames = 0.0;
        }
    }
}

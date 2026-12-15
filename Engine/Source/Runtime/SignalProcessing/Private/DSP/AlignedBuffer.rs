/// Alignment in bytes used by audio buffer allocations.
pub const AUDIO_BUFFER_ALIGNMENT: usize = 16;
/// Alignment in bytes used by SIMD audio vectors.
pub const AUDIO_SIMD_BYTE_ALIGNMENT: usize = 16;
/// Number of floats in one SIMD vector register.
pub const AUDIO_NUM_FLOATS_PER_VECTOR_REGISTER: usize = 4;

/// Aligned float audio buffer.
pub type FAlignedFloatBuffer = Vec<f32>;
/// Aligned byte audio buffer.
pub type FAlignedByteBuffer = Vec<u8>;
/// Aligned signed 32-bit integer audio buffer.
pub type FAlignedInt32Buffer = Vec<i32>;
/// Legacy aligned byte buffer alias.
pub type AlignedByteBuffer = FAlignedByteBuffer;
/// Legacy aligned float buffer alias.
pub type AlignedFloatBuffer = FAlignedFloatBuffer;
/// Legacy aligned signed 32-bit integer buffer alias.
pub type AlignedInt32Buffer = FAlignedInt32Buffer;

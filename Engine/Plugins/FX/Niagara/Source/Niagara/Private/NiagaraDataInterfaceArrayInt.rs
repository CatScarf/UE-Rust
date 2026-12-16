/// Compile-time invariant matching `NiagaraDataInterfaceArrayInt.cpp` (`sizeof(bool) == sizeof(uint8)`).
pub const BOOL_GPU_ARRAY_ELEMENT_SIZE_BYTES: usize = std::mem::size_of::<bool>();

/// Verify that Rust `bool` matches 1-byte `u8` GPU array layout invariant.
pub const fn verify_bool_gpu_array_layout() -> bool {
    std::mem::size_of::<bool>() == std::mem::size_of::<u8>()
}

/// Pack a slice of `bool` values into 1-byte GPU array elements (`0u8` / `1u8`).
pub fn pack_bool_gpu_array(values: &[bool]) -> Vec<u8> {
    values.iter().map(|&v| u8::from(v)).collect()
}

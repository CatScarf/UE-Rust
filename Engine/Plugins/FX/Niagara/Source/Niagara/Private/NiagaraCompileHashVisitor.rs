/// Diagnostic scope log frame recorded by `FNiagaraCompileHashVisitor` when logging is active.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraCompileHashLogFrame {
    pub property_keys: Vec<String>,
    pub property_values: Vec<String>,
}

/// Incremental compile-ID hash visitor matching UE `FNiagaraCompileHashVisitor`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraCompileHashVisitor {
    pub hash_state: u64,
    pub log_compile_id_generation: bool,
    pub values: Vec<FNiagaraCompileHashLogFrame>,
}

impl Default for FNiagaraCompileHashVisitor {
    /// Construct hash visitor with FNV-1a 64-bit offset basis and one root log frame.
    fn default() -> Self {
        Self {
            hash_state: 0xcbf2_9ce4_8422_2325,
            log_compile_id_generation: false,
            values: vec![FNiagaraCompileHashLogFrame::default()],
        }
    }
}

impl FNiagaraCompileHashVisitor {
    /// Sanitize shader file path (`/` and `.` -> `_`) and hash its file hash string (`UpdateShaderFile`).
    pub fn update_shader_file(&mut self, shader_file_path: &str, shader_hash_hex: &str) -> bool {
        let sanitized: String = shader_file_path
            .chars()
            .map(|c| if c == '/' || c == '.' { '_' } else { c })
            .collect();
        self.update_string(&sanitized, shader_hash_hex)
    }

    /// Mix `data` bytes into rolling hash and optionally record `(debug_name, data)` (`UpdateString`).
    pub fn update_string(&mut self, debug_name: &str, data: &str) -> bool {
        for &b in data.as_bytes() {
            self.hash_state ^= u64::from(b);
            self.hash_state = self.hash_state.wrapping_mul(0x0100_0000_01b3);
        }
        if self.log_compile_id_generation
            && let Some(top) = self.values.last_mut()
        {
            top.property_keys.push(debug_name.to_string());
            top.property_values.push(data.to_string());
        }
        true
    }
}

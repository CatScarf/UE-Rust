/// Recorded GPU compute debug texture preview entry forwarded by `FNiagaraGpuComputeDebugInterface`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraGpuDebugTextureEntry {
    pub system_instance_id: u64,
    pub source_name: String,
    pub texture_name: String,
    pub num_texture_attributes: Option<[i32; 4]>,
    pub attribute_indices: Option<[i32; 4]>,
    pub preview_display_range: [f64; 2],
}

/// Backend sink receiving debug visualization textures (`FNiagaraGpuComputeDebug`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraGpuComputeDebugSink {
    pub entries: Vec<FNiagaraGpuDebugTextureEntry>,
}

/// Thin forwarding wrapper matching UE `FNiagaraGpuComputeDebugInterface`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGpuComputeDebugInterface {
    pub sink: Option<FNiagaraGpuComputeDebugSink>,
}

impl FNiagaraGpuComputeDebugInterface {
    /// Construct an interface bound to an active compute debug sink.
    pub fn new(enabled: bool) -> Self {
        Self {
            sink: enabled.then(FNiagaraGpuComputeDebugSink::default),
        }
    }

    /// Forward a plain texture visualization request (`AddTexture`).
    pub fn add_texture(
        &mut self,
        system_instance_id: u64,
        source_name: impl Into<String>,
        texture_name: impl Into<String>,
        preview_display_range: [f64; 2],
    ) {
        if let Some(sink) = self.sink.as_mut() {
            sink.entries.push(FNiagaraGpuDebugTextureEntry {
                system_instance_id,
                source_name: source_name.into(),
                texture_name: texture_name.into(),
                num_texture_attributes: None,
                attribute_indices: None,
                preview_display_range,
            });
        }
    }

    /// Forward a 2D-packed attribute texture visualization request (`AddAttributeTexture` 2D).
    pub fn add_attribute_texture_2d(
        &mut self,
        system_instance_id: u64,
        source_name: impl Into<String>,
        texture_name: impl Into<String>,
        num_texture_attributes: [i32; 2],
        attribute_indices: [i32; 4],
        preview_display_range: [f64; 2],
    ) {
        self.add_attribute_texture_4d(
            system_instance_id,
            source_name,
            texture_name,
            [num_texture_attributes[0], num_texture_attributes[1], 1, 1],
            attribute_indices,
            preview_display_range,
        );
    }

    /// Forward a 4D-packed attribute texture visualization request (`AddAttributeTexture` 4D).
    pub fn add_attribute_texture_4d(
        &mut self,
        system_instance_id: u64,
        source_name: impl Into<String>,
        texture_name: impl Into<String>,
        num_texture_attributes: [i32; 4],
        attribute_indices: [i32; 4],
        preview_display_range: [f64; 2],
    ) {
        if let Some(sink) = self.sink.as_mut() {
            sink.entries.push(FNiagaraGpuDebugTextureEntry {
                system_instance_id,
                source_name: source_name.into(),
                texture_name: texture_name.into(),
                num_texture_attributes: Some(num_texture_attributes),
                attribute_indices: Some(attribute_indices),
                preview_display_range,
            });
        }
    }
}

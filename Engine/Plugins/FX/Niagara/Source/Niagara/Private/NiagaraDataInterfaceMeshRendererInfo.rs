/// Function version enum matching `ENDIMeshRendererInfoVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ENDIMeshRendererInfoVersion {
    InitialVersion = 0,
    AddSizeToMeshLocalBounds = 1,
}

impl ENDIMeshRendererInfoVersion {
    /// Latest function signature version.
    pub const LATEST: Self = Self::AddSizeToMeshLocalBounds;
}

/// Cached scaled local bounds for one mesh slot matching `UNiagaraDataInterfaceMeshRendererInfo::FMeshData`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FMeshRendererMeshData {
    pub min_local_bounds: [f32; 3],
    pub max_local_bounds: [f32; 3],
}

/// Mesh renderer snapshot bound to `UNiagaraDataInterfaceMeshRendererInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct FMeshRendererPropertiesSnapshot {
    pub b_is_enabled: bool,
    pub b_contained_in_emitter: bool,
    pub b_sub_image_blend: bool,
    pub sub_image_size: [f32; 2],
    pub mesh_bounds_and_scales: Vec<([f32; 3], [f32; 3], [f32; 3])>,
}

impl Default for FMeshRendererPropertiesSnapshot {
    /// Construct an enabled empty mesh renderer snapshot with 1x1 sub-image size.
    fn default() -> Self {
        Self {
            b_is_enabled: true,
            b_contained_in_emitter: true,
            b_sub_image_blend: false,
            sub_image_size: [1.0, 1.0],
            mesh_bounds_and_scales: Vec::new(),
        }
    }
}

/// Render-thread proxy matching `FNDIMeshRendererInfoProxy`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIMeshRendererInfoProxy {
    pub b_sub_image_blend: bool,
    pub sub_image_size: [f32; 2],
    pub num_meshes: u32,
    pub gpu_mesh_data: Vec<f32>,
}

/// Mesh renderer metadata query data interface matching `UNiagaraDataInterfaceMeshRendererInfo`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceMeshRendererInfo {
    pub mesh_renderer: Option<FMeshRendererPropertiesSnapshot>,
    pub cached_mesh_data: Vec<FMeshRendererMeshData>,
    pub proxy: FNDIMeshRendererInfoProxy,
    pub b_render_data_dirty: bool,
}

impl UNiagaraDataInterfaceMeshRendererInfo {
    /// Supported GPU HLSL function names matching `GetFunctionHLSL`.
    pub const GPU_FUNCTIONS: [&'static str; 3] =
        ["GetNumMeshes", "GetMeshLocalBounds", "GetSubUVDetails"];

    /// Bind a new mesh renderer snapshot and refresh cached scaled bounds matching `OnMeshRendererChanged`.
    pub fn set_mesh_renderer(&mut self, renderer: Option<FMeshRendererPropertiesSnapshot>) {
        self.mesh_renderer = renderer;
        self.update_cached_data();
    }

    /// Recompute scaled local bounds for all meshes on the bound renderer matching `UpdateCachedData`.
    pub fn update_cached_data(&mut self) {
        self.cached_mesh_data.clear();
        if let Some(renderer) = &self.mesh_renderer {
            for &(min_b, max_b, scale) in &renderer.mesh_bounds_and_scales {
                self.cached_mesh_data.push(FMeshRendererMeshData {
                    min_local_bounds: [
                        min_b[0] * scale[0],
                        min_b[1] * scale[1],
                        min_b[2] * scale[2],
                    ],
                    max_local_bounds: [
                        max_b[0] * scale[0],
                        max_b[1] * scale[1],
                        max_b[2] * scale[2],
                    ],
                });
            }
        }
        self.b_render_data_dirty = true;
    }

    /// Pack 6 floats per mesh (`min.xyz`, `max.xyz`) and sub-UV info to RT proxy matching `PushToRenderThreadImpl`.
    pub fn push_to_render_thread(&mut self) {
        let default_snap = FMeshRendererPropertiesSnapshot::default();
        let props = self.mesh_renderer.as_ref().unwrap_or(&default_snap);
        self.proxy.b_sub_image_blend = props.b_sub_image_blend;
        self.proxy.sub_image_size = props.sub_image_size;
        self.proxy.num_meshes = self.cached_mesh_data.len() as u32;
        self.proxy.gpu_mesh_data.clear();
        self.proxy
            .gpu_mesh_data
            .reserve(self.cached_mesh_data.len() * 6);
        for m in &self.cached_mesh_data {
            self.proxy
                .gpu_mesh_data
                .extend_from_slice(&m.min_local_bounds);
            self.proxy
                .gpu_mesh_data
                .extend_from_slice(&m.max_local_bounds);
        }
        self.b_render_data_dirty = false;
    }

    /// Return mesh count matching `VMGetNumMeshes`.
    pub fn vm_get_num_meshes(&self) -> i32 {
        self.cached_mesh_data.len() as i32
    }

    /// Return clamped `(min_bounds, max_bounds, size)` matching `VMGetMeshLocalBounds`.
    pub fn vm_get_mesh_local_bounds(&self, mesh_index: i32) -> ([f32; 3], [f32; 3], [f32; 3]) {
        if self.cached_mesh_data.is_empty() {
            return ([0.0; 3], [0.0; 3], [0.0; 3]);
        }
        let idx = mesh_index.clamp(0, (self.cached_mesh_data.len() - 1) as i32) as usize;
        let m = self.cached_mesh_data[idx];
        let size = [
            m.max_local_bounds[0] - m.min_local_bounds[0],
            m.max_local_bounds[1] - m.min_local_bounds[1],
            m.max_local_bounds[2] - m.min_local_bounds[2],
        ];
        (m.min_local_bounds, m.max_local_bounds, size)
    }

    /// Return `(blend_enabled, sub_image_size)` matching `VMGetSubUVDetails`.
    pub fn vm_get_sub_uv_details(&self) -> (bool, [f32; 2]) {
        let default_snap = FMeshRendererPropertiesSnapshot::default();
        let props = self.mesh_renderer.as_ref().unwrap_or(&default_snap);
        (props.b_sub_image_blend, props.sub_image_size)
    }

    /// Upgrade legacy 2-output `GetMeshLocalBounds` call by appending `OutSize` matching `UpgradeFunctionCall`.
    pub fn upgrade_function_outputs(
        function_name: &str,
        version: &mut u32,
        outputs: &mut Vec<String>,
    ) -> bool {
        let mut changed = false;
        if function_name == "GetMeshLocalBounds" && outputs.len() == 2 {
            outputs.push("OutSize".to_string());
            changed = true;
        }
        *version = ENDIMeshRendererInfoVersion::LATEST as u32;
        changed
    }

    /// Collect editor feedback warnings for missing, disabled, or orphaned mesh renderer matching `GetFeedback`.
    pub fn get_feedback_warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        match &self.mesh_renderer {
            None => warnings.push("No Mesh Renderer selected".to_string()),
            Some(r) if !r.b_is_enabled => warnings.push("Mesh Renderer is disabled".to_string()),
            Some(r) if !r.b_contained_in_emitter => {
                warnings.push("Mesh Renderer is orphaned and no longer valid".to_string())
            }
            _ => {}
        }
        warnings
    }

    /// Return true when `function_name` is a supported GPU function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }
}

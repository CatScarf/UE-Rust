use crate::renderer_properties::ENiagaraRendererSourceDataMode;
use crate::sprite_props::{ENiagaraSpriteAlignment, ENiagaraSpriteFacingMode};

/// Sprite renderer snapshot bound to `UNiagaraDataInterfaceSpriteRendererInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSpriteRendererPropertiesSnapshot {
    pub b_is_enabled: bool,
    pub b_contained_in_emitter: bool,
    pub source_mode: ENiagaraRendererSourceDataMode,
    pub alignment: ENiagaraSpriteAlignment,
    pub facing_mode: ENiagaraSpriteFacingMode,
    pub b_sub_image_blend: bool,
    pub sub_image_size: [f32; 2],
}

impl Default for FSpriteRendererPropertiesSnapshot {
    /// Construct an enabled sprite renderer snapshot matching UE default settings.
    fn default() -> Self {
        Self {
            b_is_enabled: true,
            b_contained_in_emitter: true,
            source_mode: ENiagaraRendererSourceDataMode::Particles,
            alignment: ENiagaraSpriteAlignment::Unaligned,
            facing_mode: ENiagaraSpriteFacingMode::FaceCamera,
            b_sub_image_blend: false,
            sub_image_size: [1.0, 1.0],
        }
    }
}

/// Shader parameters matching `NDISpriteRendererInfoLocal::FShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDISpriteRendererInfoShaderParameters {
    pub b_is_valid: u32,
    pub source_mode: i32,
    pub alignment: i32,
    pub facing_mode: i32,
    pub b_sub_image_blend: u32,
    pub sub_image_size: [f32; 2],
}

/// Render-thread proxy matching `NDISpriteRendererInfoLocal::FNDIProxy`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDISpriteRendererInfoProxy {
    pub shader_parameters_rt: FNDISpriteRendererInfoShaderParameters,
}

/// Sprite renderer metadata query data interface matching `UNiagaraDataInterfaceSpriteRendererInfo`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceSpriteRendererInfo {
    pub sprite_renderer: Option<FSpriteRendererPropertiesSnapshot>,
    pub proxy: FNDISpriteRendererInfoProxy,
    pub b_render_data_dirty: bool,
}

impl UNiagaraDataInterfaceSpriteRendererInfo {
    /// Supported GPU HLSL function names matching `GetFunctionHLSL`.
    pub const GPU_FUNCTIONS: [&'static str; 5] = [
        "IsValid",
        "GetSourceMode",
        "GetAlignment",
        "GetFacingMode",
        "GetSubUVDetails",
    ];

    /// Bind a new sprite renderer snapshot and mark render data dirty matching `OnSpriteRendererChanged`.
    pub fn set_sprite_renderer(&mut self, renderer: Option<FSpriteRendererPropertiesSnapshot>) {
        self.sprite_renderer = renderer;
        self.b_render_data_dirty = true;
    }

    /// Push sprite renderer metadata to the render-thread proxy matching `PushToRenderThreadImpl`.
    pub fn push_to_render_thread(&mut self) {
        let default_snap = FSpriteRendererPropertiesSnapshot::default();
        let props = self.sprite_renderer.as_ref().unwrap_or(&default_snap);
        self.proxy.shader_parameters_rt = FNDISpriteRendererInfoShaderParameters {
            b_is_valid: u32::from(self.sprite_renderer.is_some()),
            source_mode: props.source_mode as i32,
            alignment: props.alignment as i32,
            facing_mode: props.facing_mode as i32,
            b_sub_image_blend: u32::from(props.b_sub_image_blend),
            sub_image_size: props.sub_image_size,
        };
        self.b_render_data_dirty = false;
    }

    /// Return whether a sprite renderer is bound matching `VMIsValid`.
    pub fn vm_is_valid(&self) -> bool {
        self.sprite_renderer.is_some()
    }

    /// Return renderer source mode matching `VMGetSourceMode`.
    pub fn vm_get_source_mode(&self) -> ENiagaraRendererSourceDataMode {
        self.sprite_renderer
            .map(|r| r.source_mode)
            .unwrap_or_default()
    }

    /// Return sprite alignment mode matching `VMGetAlignment`.
    pub fn vm_get_alignment(&self) -> ENiagaraSpriteAlignment {
        self.sprite_renderer
            .map(|r| r.alignment)
            .unwrap_or_default()
    }

    /// Return sprite facing mode matching `VMGetFacingMode`.
    pub fn vm_get_facing_mode(&self) -> ENiagaraSpriteFacingMode {
        self.sprite_renderer
            .map(|r| r.facing_mode)
            .unwrap_or_default()
    }

    /// Return `(blend_enabled, sub_image_size)` matching `VMGetSubUVDetails`.
    pub fn vm_get_sub_uv_details(&self) -> (bool, [f32; 2]) {
        let default_snap = FSpriteRendererPropertiesSnapshot::default();
        let props = self.sprite_renderer.as_ref().unwrap_or(&default_snap);
        (props.b_sub_image_blend, props.sub_image_size)
    }

    /// Collect editor feedback warnings matching `GetFeedback`.
    pub fn get_feedback_warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        match &self.sprite_renderer {
            None => warnings.push("No Sprite Renderer selected".to_string()),
            Some(r) if !r.b_is_enabled => warnings.push("Sprite Renderer is disabled".to_string()),
            Some(r) if !r.b_contained_in_emitter => {
                warnings.push("Sprite Renderer is orphaned and no longer valid".to_string())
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

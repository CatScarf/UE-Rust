/// Texture dimensionality requested from `FNiagaraGpuComputeDispatchInterface`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraGpuTextureDimension {
    #[default]
    Texture2D,
    Texture2DArray,
    Texture3D,
    TextureCube,
    TextureCubeArray,
}

/// System black fallback texture kind returned by `GetBlackTexture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraSystemBlackTexture {
    Black,
    BlackArray,
    VolumetricBlack,
    CubeBlack,
    CubeArrayBlack,
}

/// Descriptor for an RDG SRV/UAV resource synthesized by `FNiagaraGpuComputeDispatchInterface`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuDispatchResourceView {
    pub resource_name: String,
    pub pixel_format: String,
    pub dimension: Option<ENiagaraGpuTextureDimension>,
    pub is_uav: bool,
    pub is_buffer: bool,
}

/// Per-scene GPU compute dispatch interface matching UE `FNiagaraGpuComputeDispatchInterface`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuComputeDispatchInterface {
    pub shader_platform: u32,
    pub feature_level: u32,
    pub interface_name: &'static str,
    pub compute_debug_enabled: bool,
    pub empty_uav_pool_requests: u32,
    pub default_buffer_srv_requests: u32,
}

impl FNiagaraGpuComputeDispatchInterface {
    /// Construct a dispatch interface for `(shader_platform, feature_level)`.
    pub fn new(shader_platform: u32, feature_level: u32) -> Self {
        Self {
            shader_platform,
            feature_level,
            interface_name: "NiagaraGpuComputeDispatch",
            compute_debug_enabled: true,
            empty_uav_pool_requests: 0,
            default_buffer_srv_requests: 0,
        }
    }

    /// Resolve system black texture matching `GetBlackTexture`.
    pub fn get_black_texture(
        &self,
        dimension: ENiagaraGpuTextureDimension,
    ) -> ENiagaraSystemBlackTexture {
        match dimension {
            ENiagaraGpuTextureDimension::Texture2D => ENiagaraSystemBlackTexture::Black,
            ENiagaraGpuTextureDimension::Texture2DArray => ENiagaraSystemBlackTexture::BlackArray,
            ENiagaraGpuTextureDimension::Texture3D => ENiagaraSystemBlackTexture::VolumetricBlack,
            ENiagaraGpuTextureDimension::TextureCube => ENiagaraSystemBlackTexture::CubeBlack,
            ENiagaraGpuTextureDimension::TextureCubeArray => {
                ENiagaraSystemBlackTexture::CubeArrayBlack
            }
        }
    }

    /// Create an SRV descriptor referencing the system black texture (`GetBlackTextureSRV`).
    pub fn get_black_texture_srv(
        &self,
        dimension: ENiagaraGpuTextureDimension,
    ) -> FNiagaraGpuDispatchResourceView {
        let name = match self.get_black_texture(dimension) {
            ENiagaraSystemBlackTexture::Black => "SystemTextures.Black",
            ENiagaraSystemBlackTexture::BlackArray => "SystemTextures.BlackArray",
            ENiagaraSystemBlackTexture::VolumetricBlack => "SystemTextures.VolumetricBlack",
            ENiagaraSystemBlackTexture::CubeBlack => "SystemTextures.CubeBlack",
            ENiagaraSystemBlackTexture::CubeArrayBlack => "SystemTextures.CubeArrayBlack",
        };
        FNiagaraGpuDispatchResourceView {
            resource_name: name.to_string(),
            pixel_format: "PF_B8G8R8A8".to_string(),
            dimension: Some(dimension),
            is_uav: false,
            is_buffer: false,
        }
    }

    /// Request a pooled empty texture UAV descriptor matching `GetEmptyTextureUAV`.
    pub fn get_empty_texture_uav(
        &mut self,
        format: &str,
        dimension: ENiagaraGpuTextureDimension,
    ) -> FNiagaraGpuDispatchResourceView {
        self.empty_uav_pool_requests += 1;
        FNiagaraGpuDispatchResourceView {
            resource_name: format!("EmptyUAVPool.Texture.{format}"),
            pixel_format: format.to_string(),
            dimension: Some(dimension),
            is_uav: true,
            is_buffer: false,
        }
    }

    /// Request a pooled empty buffer UAV descriptor matching `GetEmptyBufferUAV`.
    pub fn get_empty_buffer_uav(&mut self, format: &str) -> FNiagaraGpuDispatchResourceView {
        self.empty_uav_pool_requests += 1;
        FNiagaraGpuDispatchResourceView {
            resource_name: format!("EmptyUAVPool.Buffer.{format}"),
            pixel_format: format.to_string(),
            dimension: None,
            is_uav: true,
            is_buffer: true,
        }
    }

    /// Create a zero-filled default buffer SRV descriptor matching `GetEmptyBufferSRV`.
    pub fn get_empty_buffer_srv(&mut self, format: &str) -> FNiagaraGpuDispatchResourceView {
        self.default_buffer_srv_requests += 1;
        FNiagaraGpuDispatchResourceView {
            resource_name: format!("SystemTextures.DefaultBuffer.{format}"),
            pixel_format: format.to_string(),
            dimension: None,
            is_uav: false,
            is_buffer: true,
        }
    }
}

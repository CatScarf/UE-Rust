use application_core::winit::window::Window;
use std::sync::Arc;

pub struct FRHIViewport {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pub adapter: wgpu::AdapterInfo,
}

impl FRHIViewport {
    /// Acquire a presentation device for the requested native backend.
    pub fn new(window: Arc<Window>, vulkan: bool) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: if vulkan {
                wgpu::Backends::VULKAN
            } else {
                wgpu::Backends::DX12
            },
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("Failed to create swap chain: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .ok_or("No compatible display adapter")?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
                .map_err(|e| format!("Failed to acquire GPU: {e}"))?;
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("Missing default presentation format")?;
        if !caps.usages.contains(wgpu::TextureUsages::COPY_DST)
            || !caps.formats.contains(&wgpu::TextureFormat::Bgra8Unorm)
        {
            return Err(format!("Adapter cannot present BGRA uploads: {caps:?}"));
        }
        config.format = wgpu::TextureFormat::Bgra8Unorm;
        config.usage |= wgpu::TextureUsages::COPY_DST;
        surface.configure(&device, &config);
        Ok(Self {
            surface,
            device,
            queue,
            config,
            adapter: adapter.get_info(),
        })
    }

    /// Reconfigure the swap chain after a client resize.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface.configure(&self.device, &self.config);
    }

    /// Present a complete BGRA draw buffer.
    pub fn present(&self, bytes: &[u8]) -> Result<(), String> {
        let width = self.config.width;
        let height = self.config.height;
        if bytes.len() != width as usize * height as usize * 4 {
            return Err("Invalid frame size".into());
        }
        let frame = self
            .surface
            .get_current_texture()
            .map_err(|e| format!("Failed to acquire frame: {e}"))?;
        self.queue.write_texture(
            frame.texture.as_image_copy(),
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([]);
        frame.present();
        Ok(())
    }
}

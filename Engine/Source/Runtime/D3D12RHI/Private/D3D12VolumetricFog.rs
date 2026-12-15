use super::*;
use rhi::{FRHIFogParameters, FRHIVolumetricFog};

struct FVolumeStorage {
    buffers: [ID3D12Resource; 2],
    capacity: usize,
}

pub(super) struct FVolumetricFogPass {
    material: ID3D12PipelineState,
    scattering: ID3D12PipelineState,
    integrate: ID3D12PipelineState,
    composite: ID3D12PipelineState,
    storage: Option<FVolumeStorage>,
    settings: Option<FRHIFogParameters>,
    extent: [u32; 2],
}

impl FVolumetricFogPass {
    /// Share the scene bindings and directional shadow atlas with deferred lighting.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let create = |code: &[u8], label: &str| {
            uav::compute_pso(device, root, code)
                .map_err(|e| format!("Create {label} pipeline: {e}"))
        };
        Ok(Self {
            material: create(&shaders.fog_material, "fog material")?,
            scattering: create(&shaders.fog_light, "light scattering")?,
            integrate: create(&shaders.fog_integrate, "fog integration")?,
            composite: create(&shaders.height_fog, "height fog")?,
            storage: None,
            settings: None,
            extent: [0; 2],
        })
    }

    /// Alternate two FP16 volumes and reuse storage across view changes.
    pub(super) fn configure(
        rhi: &mut FD3D12DynamicRHI,
        settings: Option<FRHIFogParameters>,
        extent: [u32; 2],
    ) -> Result<(), String> {
        rhi.fog.settings = settings;
        rhi.fog.extent = extent;
        let Some(grid) = settings.and_then(|s| s.volume) else {
            return Ok(());
        };
        let [w, h, d] = grid.grid;
        if grid.pixel_size == 0 || d == 0 || extent.map(|v| v.div_ceil(grid.pixel_size)) != [w, h] {
            return Err(format!("Invalid volume {:?} for {extent:?}", grid.grid));
        }
        let capacity = grid
            .grid
            .into_iter()
            .try_fold(8usize, |n, v| n.checked_mul(v as usize))
            .filter(|&v| v <= u32::MAX as usize)
            .ok_or("Fog allocation exceeds shader addressing")?;
        if rhi
            .fog
            .storage
            .as_ref()
            .is_none_or(|s| s.capacity < capacity)
        {
            let alloc = || {
                rhi.allocate_buffer(
                    capacity,
                    D3D12_HEAP_TYPE_DEFAULT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                )
                .map_err(|e| format!("Allocate fog volume of {capacity} bytes: {e}"))
            };
            rhi.fog.storage = Some(FVolumeStorage {
                capacity,
                buffers: [alloc()?, alloc()?],
            });
        }
        Ok(())
    }

    /// Encode the logarithmic grid transform and the global participating medium.
    fn constants(v: FRHIVolumetricFog) -> [[f32; 4]; 4] {
        let [b, o, s] = v.z_params;
        let [r, g, blue] = v.albedo;
        let [x, y, z] = v.emissive;
        let [w, h, d] = v.grid.map(|n| n as f32);
        [
            [b, o, s, v.pixel_size as f32],
            [r, g, blue, v.phase],
            [x, y, z, v.extinction],
            [w, h, d, v.fade_inverse],
        ]
    }

    /// Dispatch material, shadowed lighting and integration in producer order.
    fn volume(
        &self,
        list: &ID3D12GraphicsCommandList,
        grid: [u32; 3],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let storage = self.storage.as_ref().ok_or("Missing fog storage")?;
        let [a, b] = &storage.buffers;
        let [x, y, z] = grid.map(|v| v.div_ceil(4));
        let columns = [grid[0].div_ceil(8), grid[1].div_ceil(8), 1];
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let idle = D3D12_RESOURCE_STATE_COMMON;
        for (pipeline, label, destination, before, groups, inputs) in [
            (
                &self.material,
                "VBufferA",
                a,
                idle,
                [x, y, z],
                &["Scene"][..],
            ),
            (
                &self.scattering,
                "LightScattering",
                b,
                idle,
                [x, y, z],
                &[
                    "VolumetricFog.VBufferA",
                    "ShadowDepthAtlas",
                    "Scene",
                    "PreviousEyeAdaptationBuffer",
                ][..],
            ),
            (
                &self.integrate,
                "IntegratedLightScattering",
                a,
                read,
                columns,
                &["VolumetricFog.LightScattering"][..],
            ),
        ] {
            FD3D12DynamicRHI::transition(list, destination, before, write);
            let name = format!("VolumetricFog.{label}");
            dump.begin(&format!("Scene/VolumetricFog/{label}"), inputs);
            #[allow(unsafe_code)]
            // SAFETY: The two allocations remain resident and each dispatch writes a disjoint destination.
            unsafe {
                list.SetPipelineState(pipeline);
                list.SetComputeRootUnorderedAccessView(5, destination.GetGPUVirtualAddress());
                list.Dispatch(groups[0], groups[1], groups[2]);
            }
            dump.end();
            dump.volume(&name, destination, grid)
                .map_err(|e| format!("Capture {name}: {e}"))?;
            FD3D12DynamicRHI::transition(list, destination, write, read);
            #[allow(unsafe_code)]
            // SAFETY: Each preceding producer is now readable by the following compute stage.
            unsafe {
                list.SetComputeRootShaderResourceView(6, destination.GetGPUVirtualAddress());
            }
        }
        Ok(())
    }

    /// Blend fog in place before the eye adaptation histogram reads scene color.
    pub(super) fn apply(
        &self,
        list: &ID3D12GraphicsCommandList,
        scene: Option<&ID3D12Resource>,
        exposure: u64,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let Some(settings) = self.settings else {
            return Ok(());
        };
        let target = scene.ok_or("No linear target for fog composition")?;
        let constants = settings.volume.map(Self::constants).unwrap_or_default();
        dump.buffer("SceneColorBeforeFog", target, "PF_FloatRGBA", self.extent)
            .map_err(|e| format!("Capture opaque lighting: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: The producer and this in-place dispatch share a UAV, so order all outstanding writes.
        unsafe {
            list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                },
                ..Default::default()
            }]);
            list.SetComputeRoot32BitConstants(12, 16, constants.as_ptr().cast(), 0);
            list.SetComputeRootShaderResourceView(8, exposure);
        }
        let mut inputs = vec!["SceneColorBeforeFog", "SceneDepth", "Scene"];
        if let Some(volume) = settings.volume {
            self.volume(list, volume.grid, dump)
                .map_err(|e| format!("Render volumetric fog: {e}"))?;
            inputs.push("VolumetricFog.IntegratedLightScattering");
        }
        dump.begin("Scene/Fog", &inputs);
        #[allow(unsafe_code)]
        // SAFETY: Every thread reads and updates only its own scene pixel inside the view.
        unsafe {
            list.SetPipelineState(&self.composite);
            list.SetComputeRootUnorderedAccessView(5, target.GetGPUVirtualAddress());
            list.Dispatch(self.extent[0].div_ceil(8), self.extent[1].div_ceil(8), 1);
        }
        dump.end();
        Ok(())
    }
}

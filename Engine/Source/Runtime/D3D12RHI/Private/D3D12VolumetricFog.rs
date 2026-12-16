use super::*;
use rhi::{FRHIFogParameters, FRHIVolumetricFog};

use render_core::FShaderParameterStruct;
use render_core::render_graph_allocator::{FRDGAllocator, RenderThreadToken};
use render_core::render_graph_builder::FRDGBuilder;
use render_core::render_graph_definitions::{
    ERDGPassFlags as F, ERHIAccess as A, FRDGResourceHandle,
};
use render_core::render_graph_resources::FRDGBufferDesc;

#[repr(C, align(16))]
#[derive(
    Default, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
struct FFogGridParameters {
    z_params: [f32; 3],
    pixel_size: f32,
    albedo: [f32; 3],
    phase: f32,
    emissive: [f32; 3],
    extinction: f32,
    grid: [f32; 3],
    fade_inverse: f32,
}

#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters)]
struct FFogSamplingParameters {
    start_distance: f32,
    distance: f32,
    uv_max: [f32; 2],
    filtering_quality: u32,
    frame_number: u32,
    history_weight: f32,
    flags: u32,
    upsample_jitter: f32,
    reserved: [u32; 3],
}

#[derive(Clone, Copy)]
enum EFogStage {
    Material,
    Scattering,
    Integrate,
    Composite,
}

struct FFogCommand {
    stage: EFogStage,
    scene: FRDGResourceHandle,
    volume: Option<[FRDGResourceHandle; 3]>,
}

impl FFogCommand {
    /// Describe the scratch reuse and history dependency of the logarithmic grid.
    fn setup(
        graph: &mut FRDGBuilder<'_, Self>,
        extent: [u32; 2],
        grid: Option<[u32; 3]>,
        history_valid: bool,
    ) -> Result<(), String> {
        let elements = extent[0]
            .checked_mul(extent[1])
            .ok_or("Invalid fog output extent")?;
        let scene = graph.register_external_buffer(
            "SceneColor",
            FRDGBufferDesc {
                bytes_per_element: 8,
                elements,
            },
            A::UAV_COMPUTE,
        )?;
        let integrated = if let Some(size) = grid {
            let elements = size
                .into_iter()
                .try_fold(1u32, u32::checked_mul)
                .and_then(|n| n.checked_add(8))
                .ok_or("Fog view storage overflow")?;
            let desc = FRDGBufferDesc {
                bytes_per_element: 8,
                elements,
            };
            let medium = graph.create_buffer("VolumetricFog.VBufferA", desc)?;
            let radiance = graph.create_buffer("VolumetricFog.LightScattering", desc)?;
            let previous = graph.register_external_buffer(
                "VolumetricFog.LightScatteringHistory",
                desc,
                A::UNKNOWN,
            )?;
            let volume = [medium, radiance, previous].map(|v| v.handle());
            let command = |stage| Self {
                stage,
                scene: scene.handle(),
                volume: Some(volume),
            };
            graph.add_pass("VolumetricFog/MaterialSetup", F::COMPUTE, |p| {
                p.buffer_uav(medium, false)?;
                Ok(command(EFogStage::Material))
            })?;
            graph.add_pass("VolumetricFog/LightScattering", F::COMPUTE, |p| {
                p.buffer_srv(medium)?;
                if history_valid {
                    p.buffer_srv(previous)?;
                }
                p.buffer_uav(radiance, false)?;
                Ok(command(EFogStage::Scattering))
            })?;
            graph.add_pass("VolumetricFog/FinalIntegration", F::COMPUTE, |p| {
                p.buffer_srv(radiance)?;
                p.buffer_uav(medium, false)?;
                Ok(command(EFogStage::Integrate))
            })?;
            graph.queue_buffer_extraction(radiance);
            Some((medium, volume))
        } else {
            None
        };
        graph.add_pass("Fog", F::COMPUTE, |p| {
            if let Some((data, _)) = integrated {
                p.buffer_srv(data)?;
            }
            p.buffer_uav(scene, true)?;
            Ok(Self {
                stage: EFogStage::Composite,
                scene: scene.handle(),
                volume: integrated.map(|(_, handles)| handles),
            })
        })?;
        Ok(())
    }

    /// Resolve one graph plane without relying on registration order.
    fn resource<'a>(
        &self,
        id: FRDGResourceHandle,
        scene: &'a ID3D12Resource,
        storage: Option<&'a FVolumeStorage>,
    ) -> Result<&'a ID3D12Resource, String> {
        if id == self.scene {
            return Ok(scene);
        }
        let ids = self.volume.ok_or("Volume access in an analytic fog pass")?;
        let buffers = &storage.ok_or("Missing fog storage")?.buffers;
        ids.iter()
            .zip(buffers)
            .find_map(|(key, resource)| (*key == id).then_some(resource))
            .ok_or_else(|| format!("Unknown fog resource {id:?}"))
    }
}

struct FVolumeStorage {
    buffers: [ID3D12Resource; 3],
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
    frame_number: u32,
    history_valid: bool,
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
            frame_number: 0,
            history_valid: false,
        })
    }

    /// Promote the current scattering volume only after the command list completed.
    pub(super) fn complete(&mut self) {
        self.history_valid = false;
        if let Some(volume) = self.settings.and_then(|s| s.volume)
            && volume.temporal_reprojection
            && let Some(storage) = self.storage.as_mut()
        {
            storage.buffers.swap(1, 2);
            self.history_valid = true;
        }
    }

    /// Keep material and integration storage separate from both scattering frames.
    pub(super) fn configure(
        rhi: &mut FD3D12DynamicRHI,
        settings: Option<FRHIFogParameters>,
        extent: [u32; 2],
        preserve_history: bool,
    ) -> Result<(), String> {
        let old = rhi.fog.settings.and_then(|s| s.volume);
        let current = settings.and_then(|s| s.volume);
        rhi.fog.history_valid &= preserve_history
            && rhi.fog.extent == extent
            && old.zip(current).is_some_and(|(old, new)| {
                old.grid == new.grid
                    && old.pixel_size == new.pixel_size
                    && old.z_params == new.z_params
                    && new.temporal_reprojection
            });
        rhi.fog.frame_number = rhi.view_frame_index;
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
            .and_then(|bytes| bytes.checked_add(64))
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
            let buffers = [alloc()?, alloc()?, alloc()?];
            rhi.fog.history_valid = false;
            rhi.fog.storage = Some(FVolumeStorage { capacity, buffers });
        }
        Ok(())
    }

    /// Encode the grid transform and participating medium in four shader registers.
    fn constants(volume: FRHIVolumetricFog) -> FFogGridParameters {
        FFogGridParameters {
            z_params: volume.z_params,
            pixel_size: volume.pixel_size as f32,
            albedo: volume.albedo,
            phase: volume.phase,
            emissive: volume.emissive,
            extinction: volume.extinction,
            grid: volume.grid.map(|n| n as f32),
            fade_inverse: volume.fade_inverse,
        }
    }

    /// Populate the shared root range used before histogram metering.
    fn sampling_controls(&self, volume: FRHIVolumetricFog) -> FFogSamplingParameters {
        FFogSamplingParameters {
            start_distance: volume.start_distance,
            distance: volume.distance,
            uv_max: volume.uv_max,
            filtering_quality: volume.filtering_quality,
            frame_number: self.frame_number,
            history_weight: if self.history_valid {
                volume.history_weight
            } else {
                0.
            },
            flags: volume.history_miss_supersample_count
                | (u32::from(volume.jitter) << 8)
                | (u32::from(volume.temporal_reprojection) << 9),
            upsample_jitter: volume.upsample_jitter,
            reserved: [0; 3],
        }
    }

    /// Issue one volume kernel after its input and output barriers have completed.
    fn dispatch(
        &self,
        list: &ID3D12GraphicsCommandList,
        grid: [u32; 3],
        stage: EFogStage,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let storage = self.storage.as_ref().ok_or("Missing fog storage")?;
        let [a, b, previous] = &storage.buffers;
        let cells = grid.map(|n| n.div_ceil(4));
        let columns = [grid[0].div_ceil(8), grid[1].div_ceil(8), 1];
        let (pipeline, label, source, destination, groups, inputs) = match stage {
            EFogStage::Material => (&self.material, "VBufferA", None, a, cells, &["Scene"][..]),
            EFogStage::Scattering => (
                &self.scattering,
                "LightScattering",
                Some(a),
                b,
                cells,
                &[
                    "VolumetricFog.VBufferA",
                    "ShadowDepthAtlas",
                    "Scene",
                    "PreviousEyeAdaptationBuffer",
                ][..],
            ),
            EFogStage::Integrate => (
                &self.integrate,
                "IntegratedLightScattering",
                Some(b),
                a,
                columns,
                &["VolumetricFog.LightScattering"][..],
            ),
            EFogStage::Composite => {
                return Err("Unexpected 2D composition in a volume kernel".into());
            }
        };
        if dump.active() {
            dump.begin(&format!("Scene/VolumetricFog/{label}"), inputs);
        }
        #[allow(unsafe_code)]
        // SAFETY: RDG validated the input order and the three physical buffers survive the direct fence.
        unsafe {
            list.SetPipelineState(pipeline);
            if let Some(input) = source {
                list.SetComputeRootShaderResourceView(6, input.GetGPUVirtualAddress());
            }
            if matches!(stage, EFogStage::Scattering) {
                list.SetComputeRootShaderResourceView(11, previous.GetGPUVirtualAddress());
            }
            list.SetComputeRootUnorderedAccessView(5, destination.GetGPUVirtualAddress());
            list.Dispatch(groups[0], groups[1], groups[2]);
        }
        if dump.active() {
            dump.end();
            dump.volume(&format!("VolumetricFog.{label}"), destination, grid)
                .map_err(|e| format!("Capture {label}: {e}"))?;
        }
        Ok(())
    }

    /// Composite the integrated medium and the remaining analytical layer in place.
    fn composite(
        &self,
        list: &ID3D12GraphicsCommandList,
        scene: &ID3D12Resource,
        volume: bool,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let inputs = [
            "SceneColorBeforeFog",
            "SceneDepth",
            "Scene",
            "VolumetricFog.IntegratedLightScattering",
        ];
        dump.begin("Scene/Fog", &inputs[..3 + usize::from(volume)]);
        #[allow(unsafe_code)]
        // SAFETY: Only active grids bind the integrated SRV and each thread owns a single output pixel.
        unsafe {
            if volume {
                let data = self
                    .storage
                    .as_ref()
                    .ok_or("Missing integrated scattering")?;
                list.SetComputeRootShaderResourceView(6, data.buffers[0].GetGPUVirtualAddress());
            }
            list.SetPipelineState(&self.composite);
            list.SetComputeRootUnorderedAccessView(5, scene.GetGPUVirtualAddress());
            list.Dispatch(self.extent[0].div_ceil(8), self.extent[1].div_ceil(8), 1);
        }
        dump.end();
        dump.buffer("SceneColorAfterFog", scene, "PF_FloatRGBA", self.extent)
            .map_err(|e| format!("Capture integrated fog: {e}"))
    }

    /// Compile the active fog permutation before the exposure graph reuses the arena.
    pub(super) fn apply(
        &self,
        list: &ID3D12GraphicsCommandList,
        allocator: &mut FRDGAllocator,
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
        // SAFETY: The register blocks are fully initialized and copied by the native root setters.
        unsafe {
            list.SetComputeRoot32BitConstants(
                12,
                16,
                constants.parameter_bytes().as_ptr().cast(),
                0,
            );
            if let Some(volume) = settings.volume {
                let controls = self.sampling_controls(volume);
                list.SetComputeRoot32BitConstants(
                    14,
                    9,
                    controls.parameter_bytes().as_ptr().cast(),
                    0,
                );
            }
            list.SetComputeRootShaderResourceView(8, exposure);
        }
        let grid = settings.volume.map(|v| v.grid);
        RenderThreadToken::scope(|owner| {
            FRDGBuilder::execute(
                allocator,
                owner,
                |g| FFogCommand::setup(g, self.extent, grid, self.history_valid),
                |context, command| {
                    dump.graph_pass("Fog", &context);
                    for barrier in context.transitions {
                        let buffer = command
                            .resource(barrier.resource, target, self.storage.as_ref())
                            .map_err(|e| format!("Bind {}: {e}", context.name))?;
                        FD3D12DynamicRHI::compute_barrier(list, buffer, barrier)
                            .map_err(|e| format!("Transition {}: {e}", context.name))?;
                    }
                    match command.stage {
                        EFogStage::Composite => self.composite(list, target, grid.is_some(), dump),
                        stage => self.dispatch(list, grid.ok_or("No froxel grid")?, stage, dump),
                    }
                },
            )
        })
        .map_err(|e| format!("Execute fog graph: {e}"))?;
        Ok(())
    }
}

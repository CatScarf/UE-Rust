use super::*;

#[path = "D3D12RayTracingGeometry.rs"]
mod geometry;
use geometry::{FBuildGeometry, FGeometryKey};

type Inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS;
type Addresses = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0;
type Resource = ID3D12Resource;

pub(super) struct FRayTracingPipeline {
    device: ID3D12Device5,
    pub radiance_cache: ID3D12PipelineState,
    pub radiosity: Option<FRadiosityPipelines>,
    pub card_direct_lighting: Option<[ID3D12PipelineState; 2]>,
    pub probes: ID3D12PipelineState,
    pub reflections: ID3D12PipelineState,
    scene: Option<FScene>,
}

struct FScene {
    keys: Vec<FGeometryKey>,
    count: u32,
    bottom: Resource,
    top: Resource,
    triangles: Resource,
    pending: Option<FBuild>,
}

struct FBuild {
    vertices: Resource,
    instances: Resource,
    staging: Resource,
    scratch: Resource,
}

/// Query the address of a live buffer retained through command submission.
fn address(resource: &Resource) -> u64 {
    #[allow(unsafe_code)]
    // SAFETY: Only committed D3D12 buffers are passed here.
    unsafe {
        resource.GetGPUVirtualAddress()
    }
}

/// Stage immutable host data for an acceleration structure build.
fn upload(rhi: &FD3D12DynamicRHI, bytes: &[u8]) -> Result<Resource, String> {
    let resource = rhi
        .buffer(bytes.len(), D3D12_HEAP_TYPE_UPLOAD)
        .map_err(|e| format!("DXR staging buffer: {e}"))?;
    FD3D12DynamicRHI::upload(&resource, bytes, std::slice::from_ref(&(0..bytes.len())))
        .map_err(|e| format!("DXR upload: {e}"))?;
    Ok(resource)
}

/// Select a non-opaque triangle list so inline candidates can evaluate material masks.
fn triangles(vertices: &Resource, count: u32) -> D3D12_RAYTRACING_GEOMETRY_DESC {
    D3D12_RAYTRACING_GEOMETRY_DESC {
        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
        Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_NONE,
        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                VertexCount: count * 3,
                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE {
                    StartAddress: address(vertices),
                    StrideInBytes: 12,
                },
                ..Default::default()
            },
        },
    }
}

/// Construct the common array layout for the single packed scene and its identity instance.
fn inputs(kind: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE, addresses: Addresses) -> Inputs {
    Inputs {
        Type: kind,
        Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
        NumDescs: 1,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        Anonymous: addresses,
    }
}

/// Allocate result storage in its permanent acceleration structure state.
fn allocate(
    rhi: &FD3D12DynamicRHI,
    device: &ID3D12Device5,
    build: Inputs,
) -> Result<(Resource, u64), String> {
    let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
    #[allow(unsafe_code)]
    // SAFETY: The input descriptor arrays live through this synchronous prebuild query.
    unsafe {
        device.GetRaytracingAccelerationStructurePrebuildInfo(&build, &mut info);
    }
    if info.ResultDataMaxSizeInBytes == 0 || info.ScratchDataSizeInBytes == 0 {
        return Err("Unsupported acceleration structure layout".into());
    }
    let result = rhi
        .default_buffer_in_state(
            info.ResultDataMaxSizeInBytes as usize,
            D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE,
        )
        .map_err(|e| format!("DXR result allocation: {e}"))?;
    Ok((result, info.ScratchDataSizeInBytes))
}

impl FScene {
    /// Build one immutable world-space triangle stream and a top-level identity instance.
    fn new(
        rhi: &FD3D12DynamicRHI,
        device: &ID3D12Device5,
        sources: &[rhi::FRHIRayTracingGeometry<'_>],
    ) -> Result<Self, String> {
        let data =
            FBuildGeometry::collect(sources).map_err(|e| format!("Collect DXR leaves: {e}"))?;
        let count = u32::try_from(data.triangles.len() / 8)
            .map_err(|e| format!("DXR triangle count: {e}"))?;
        if count > u32::MAX / 3 {
            return Err("DXR vertex span exceeds 32 bits".into());
        }
        let vertices =
            upload(rhi, &data.positions).map_err(|e| format!("Stage triangle positions: {e}"))?;
        let geometry = triangles(&vertices, count);
        let (bottom, blas_scratch) = allocate(
            rhi,
            device,
            inputs(
                D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
                Addresses {
                    pGeometryDescs: &geometry,
                },
            ),
        )
        .map_err(|e| format!("Build BLAS: {e}"))?;
        let mut instance = [0u8; 64];
        for i in [0, 20, 40] {
            instance[i..i + 4].copy_from_slice(&1f32.to_le_bytes());
        }
        instance[51] = 255;
        // The merged geometry uses the engine's default counterclockwise front winding.
        instance[55] = (D3D12_RAYTRACING_INSTANCE_FLAG_TRIANGLE_CULL_DISABLE
            | D3D12_RAYTRACING_INSTANCE_FLAG_TRIANGLE_FRONT_COUNTERCLOCKWISE)
            .0 as u8;
        instance[56..].copy_from_slice(&address(&bottom).to_le_bytes());
        let instances =
            upload(rhi, &instance).map_err(|e| format!("Stage identity instance: {e}"))?;
        let (top, tlas_scratch) = allocate(
            rhi,
            device,
            inputs(
                D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
                Addresses {
                    InstanceDescs: address(&instances),
                },
            ),
        )
        .map_err(|e| format!("Build TLAS: {e}"))?;
        let scratch = rhi
            .default_buffer_in_state(
                blas_scratch.max(tlas_scratch) as usize,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Allocate DXR scratch: {e}"))?;
        let staging =
            upload(rhi, &data.triangles).map_err(|e| format!("Stage material references: {e}"))?;
        let triangles = rhi
            .buffer(data.triangles.len(), D3D12_HEAP_TYPE_DEFAULT)
            .map_err(|e| format!("Allocate DXR face table: {e}"))?;
        let pending = Some(FBuild {
            vertices,
            instances,
            staging,
            scratch,
        });
        tracing::info!(
            count,
            primitives = sources.len(),
            "Prepared D3D12 inline ray tracing scene"
        );
        Ok(Self {
            count,
            keys: data.keys,
            bottom,
            top,
            triangles,
            pending,
        })
    }

    /// Bind the hierarchy and face lookup in the last two slots of the deferred descriptor table.
    fn bind(&self, device: &ID3D12Device, mut slot: D3D12_CPU_DESCRIPTOR_HANDLE, stride: usize) {
        let mut desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            ViewDimension: D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                RaytracingAccelerationStructure: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_SRV {
                    Location: address(&self.top),
                },
            },
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The AS descriptor uses a GPU address with a null resource. The next slot covers count uint2 rows.
        unsafe {
            device.CreateShaderResourceView(None, Some(&desc), slot);
            slot.ptr += stride;
            desc.ViewDimension = D3D12_SRV_DIMENSION_BUFFER;
            desc.Anonymous.Buffer = D3D12_BUFFER_SRV {
                NumElements: self.count,
                StructureByteStride: 8,
                ..Default::default()
            };
            device.CreateShaderResourceView(&self.triangles, Some(&desc), slot);
        }
    }

    /// Order both builds on the graphics queue before either Lumen dispatch can access the TLAS.
    fn record(&self, list: &ID3D12GraphicsCommandList) -> Result<(), String> {
        let Some(build) = &self.pending else {
            return Ok(());
        };
        let commands: ID3D12GraphicsCommandList4 = list
            .cast()
            .map_err(|e| format!("DXR command interface: {e}"))?;
        let geometry = triangles(&build.vertices, self.count);
        let bottom = inputs(
            D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            Addresses {
                pGeometryDescs: &geometry,
            },
        );
        let top = inputs(
            D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
            Addresses {
                InstanceDescs: address(&build.instances),
            },
        );
        FD3D12DynamicRHI::transition(
            list,
            &self.triangles,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        #[allow(unsafe_code)]
        // SAFETY: Staging holds exactly one entry per triangle. Both resources survive the frame fence.
        unsafe {
            list.CopyBufferRegion(&self.triangles, 0, &build.staging, 0, self.count as u64 * 8);
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.triangles,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        for (desc, result) in [(bottom, &self.bottom), (top, &self.top)] {
            let request = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                Inputs: desc,
                DestAccelerationStructureData: address(result),
                ScratchAccelerationStructureData: address(&build.scratch),
                ..Default::default()
            };
            #[allow(unsafe_code)]
            // SAFETY: Prebuild sizes match these exact inputs. A UAV barrier orders scratch reuse and all subsequent traces.
            unsafe {
                commands.BuildRaytracingAccelerationStructure(&request, None);
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                    },
                    ..Default::default()
                }]);
            }
        }
        Ok(())
    }
}

pub(super) struct FRadiosityPipelines {
    pub stages: [ID3D12PipelineState; 7],
    pub temporal: bool,
}

impl FRadiosityPipelines {
    /// Verify both history formats before selecting the typed load permutation.
    fn temporal_support(device: &ID3D12Device) -> Result<bool, String> {
        for format in [DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R8_UNORM] {
            let mut info = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
                Format: format,
                ..Default::default()
            };
            #[allow(unsafe_code)]
            // SAFETY: The query points to a live format support record of exactly the supplied size.
            unsafe {
                device.CheckFeatureSupport(
                    D3D12_FEATURE_FORMAT_SUPPORT,
                    std::ptr::from_mut(&mut info).cast(),
                    std::mem::size_of_val(&info) as u32,
                )
            }
            .map_err(|e| format!("Query typed UAV support for {format:?}: {e}"))?;
            if !info.Support2.contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_LOAD) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Build the selected integration permutation alongside the common card and probe pipelines.
    fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        code: &[Vec<u8>; 8],
    ) -> Result<Self, String> {
        let temporal = Self::temporal_support(device)
            .map_err(|e| format!("Select radiosity accumulation: {e}"))?;
        let create = |slot: usize| {
            uav::compute_pso(device, root, &code[slot])
                .map_err(|e| format!("Create radiosity stage {slot}: {e}"))
        };
        let stages = [
            create(0).map_err(|e| format!("Trace radiosity: {e}"))?,
            create(1).map_err(|e| format!("Filter ray atlas: {e}"))?,
            create(2).map_err(|e| format!("Project probe SH: {e}"))?,
            create(if temporal { 3 } else { 7 })
                .map_err(|e| format!("Integrate probe lighting: {e}"))?,
            create(4).map_err(|e| format!("Clear tile allocator: {e}"))?,
            create(5).map_err(|e| format!("Build probe tiles: {e}"))?,
            create(6).map_err(|e| format!("Generate indirect arguments: {e}"))?,
        ];
        Ok(Self { stages, temporal })
    }
}

impl FRayTracingPipeline {
    /// Create SM 6.5 pipelines only on devices exposing inline ray queries.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
        tier: i32,
    ) -> Result<Option<Self>, String> {
        if tier < D3D12_RAYTRACING_TIER_1_1.0 {
            return Ok(None);
        }
        let radiance_cache = uav::compute_pso(device, root, &shaders.inline_radiance_cache)
            .map_err(|e| format!("Inline radiance cache: {e}"))?;
        let probes = uav::compute_pso(device, root, &shaders.inline_probes)
            .map_err(|e| format!("Inline Lumen probes: {e}"))?;
        let reflections = uav::compute_pso(device, root, &shaders.inline_reflections)
            .map_err(|e| format!("Inline Lumen reflections: {e}"))?;
        let device_as_base = device;
        let device = device
            .cast()
            .map_err(|e| format!("Query ID3D12Device5: {e}"))?;
        Ok(Some(Self {
            device,
            radiance_cache,
            radiosity: shaders
                .radiosity
                .as_ref()
                .map(|stages| FRadiosityPipelines::new(device_as_base, root, stages))
                .transpose()
                .map_err(|e| format!("Create radiosity pipelines: {e}"))?,
            card_direct_lighting: shaders
                .card_direct_lighting
                .as_ref()
                .map(|stages| -> Result<_, String> {
                    Ok([
                        uav::compute_pso(device_as_base, root, &stages[0])
                            .map_err(|e| format!("Create light queue: {e}"))?,
                        uav::compute_pso(device_as_base, root, &stages[1])
                            .map_err(|e| format!("Create attenuation mask: {e}"))?,
                    ])
                })
                .transpose()
                .map_err(|e| format!("Create Lumen direct lighting pipeline: {e}"))?,
            probes,
            reflections,
            scene: None,
        }))
    }

    /// Reuse the acceleration structures across camera motion and material-only edits.
    pub(super) fn prepare(
        &mut self,
        rhi: &FD3D12DynamicRHI,
        frame: &FRHIFrame<'_>,
    ) -> Result<bool, String> {
        let was = self.active();
        let sources = &frame.layout.ray_geometry;
        let textures = rhi
            .base_pass
            .as_ref()
            .and_then(base_pass::FBasePass::deferred);
        let active = frame.screen_probes
            || frame
                .reflections
                .is_some_and(|p| p.world_trace_distance > 0.);
        let Some(textures) = textures.filter(|_| active && !sources.is_empty()) else {
            self.scene = None;
            return Ok(was);
        };
        let reuse = self.scene.as_ref().is_some_and(|s| {
            s.keys.len() == sources.len() && s.keys.iter().zip(sources).all(|(k, g)| k.matches(g))
        });
        if !reuse {
            self.scene = None;
            self.scene = Some(
                FScene::new(rhi, &self.device, sources)
                    .map_err(|e| format!("Create static ray tracing scene: {e}"))?,
            );
        }
        let (slot, stride) = textures.ray_views();
        self.scene
            .as_ref()
            .ok_or("Missing inline scene")?
            .bind(&rhi.device, slot, stride);
        Ok(!reuse)
    }

    /// Dispatch the builds only while staging resources are pending.
    pub(super) fn record(&self, list: &ID3D12GraphicsCommandList) -> Result<(), String> {
        if let Some(scene) = &self.scene {
            scene
                .record(list)
                .map_err(|e| format!("Record acceleration structures: {e}"))?;
        }
        Ok(())
    }

    /// Expose build work separately from tracing in per-view GPU diagnostics.
    pub(super) fn building(&self) -> bool {
        self.scene.as_ref().is_some_and(|s| s.pending.is_some())
    }

    /// Discard scratch and upload resources once the graphics fence has passed.
    pub(super) fn complete(&mut self) {
        if let Some(scene) = &mut self.scene {
            scene.pending = None;
        }
    }

    /// Select inline permutations only while their descriptors are bound.
    pub(super) fn active(&self) -> bool {
        self.scene.is_some()
    }
}
